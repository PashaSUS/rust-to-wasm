//! WASM post-link patcher that strips post-MVP instructions.
//!
//! **Bulk-memory** (`memory.fill`, `memory.copy`): in-place replacement with
//! calls to `memset`/`memcpy` exports (provided by eosio-contract).
//!
//! **Sign-extension** (`i32.extend8_s`, etc.): binary rebuild replacing each
//! 1-byte sign-ext opcode with a 6-byte MVP shl/shr_s sequence.

use std::path::Path;

const WASM_OP_CALL: u8 = 0x10;
const WASM_OP_DROP: u8 = 0x1A;
const WASM_OP_NOP: u8 = 0x01;
const WASM_PREFIX_FC: u8 = 0xFC;
const BULK_MEMORY_COPY: u8 = 0x0A;
const BULK_MEMORY_FILL: u8 = 0x0B;

const SECTION_EXPORT: u8 = 7;
const SECTION_CODE: u8 = 10;

/// Patch a WASM binary to remove bulk-memory instructions.
/// Returns the number of instructions patched, or an error message.
pub fn patch_bulk_memory(wasm_path: &Path) -> Result<usize, String> {
    let mut bytes = std::fs::read(wasm_path).map_err(|e| format!("Failed to read WASM: {}", e))?;

    // Validate magic
    if bytes.len() < 8 || bytes[0..4] != [0x00, 0x61, 0x73, 0x6d] {
        return Err("Not a valid WASM file".to_string());
    }

    // Step 1: Parse export section to find memset/memcpy function indices
    let memset_idx = find_export_func_index(&bytes, "memset");
    let memcpy_idx = find_export_func_index(&bytes, "memcpy");

    if memset_idx.is_none() && memcpy_idx.is_none() {
        return Err(
            "No memset/memcpy exports found. Add eosio-contract as a dependency.".to_string(),
        );
    }

    // Step 2: Find the code section and patch bulk memory instructions
    let mut patched = 0;
    let mut pos = 8; // skip magic + version

    while pos < bytes.len() {
        let section_id = bytes[pos];
        pos += 1;
        let (section_size, leb_len) = read_leb128(&bytes[pos..]);
        let section_start = pos + leb_len;
        let section_end = section_start + section_size as usize;
        pos = section_start;

        if section_id == SECTION_CODE {
            // Scan within the code section for bulk memory opcodes
            let mut i = pos;
            while i < section_end {
                if bytes[i] == WASM_PREFIX_FC {
                    // Check for memory.fill: 0xFC 0x0B 0x00
                    if i + 2 < section_end
                        && bytes[i + 1] == BULK_MEMORY_FILL
                        && bytes[i + 2] == 0x00
                    {
                        if let Some(idx) = memset_idx {
                            // Replace with: call $memset (0x10 idx), drop (0x1A)
                            bytes[i] = WASM_OP_CALL;
                            bytes[i + 1] = idx as u8; // works for idx < 128
                            bytes[i + 2] = WASM_OP_DROP;
                            patched += 1;
                            i += 3;
                            continue;
                        }
                    }
                    // Check for memory.copy: 0xFC 0x0A 0x00 0x00
                    if i + 3 < section_end
                        && bytes[i + 1] == BULK_MEMORY_COPY
                        && bytes[i + 2] == 0x00
                        && bytes[i + 3] == 0x00
                    {
                        if let Some(idx) = memcpy_idx {
                            // Replace with: call $memcpy (0x10 idx), drop (0x1A), nop (0x01)
                            bytes[i] = WASM_OP_CALL;
                            bytes[i + 1] = idx as u8;
                            bytes[i + 2] = WASM_OP_DROP;
                            bytes[i + 3] = WASM_OP_NOP;
                            patched += 1;
                            i += 4;
                            continue;
                        }
                    }
                }
                i += 1;
            }
        }

        pos = section_end;
    }

    if patched > 0 {
        std::fs::write(wasm_path, &bytes)
            .map_err(|e| format!("Failed to write patched WASM: {}", e))?;
    }

    Ok(patched)
}

/// Find a function index from the export section by name.
fn find_export_func_index(bytes: &[u8], name: &str) -> Option<u32> {
    let mut pos = 8;

    while pos < bytes.len() {
        let section_id = bytes[pos];
        pos += 1;
        let (section_size, leb_len) = read_leb128(&bytes[pos..]);
        let section_start = pos + leb_len;
        let section_end = section_start + section_size as usize;
        pos = section_start;

        if section_id == SECTION_EXPORT {
            // Parse export section
            let (num_exports, leb_len) = read_leb128(&bytes[pos..]);
            pos += leb_len;

            for _ in 0..num_exports {
                // Read export name
                let (name_len, leb_len) = read_leb128(&bytes[pos..]);
                pos += leb_len;
                let name_bytes = &bytes[pos..pos + name_len as usize];
                pos += name_len as usize;

                // Read export kind + index
                let kind = bytes[pos];
                pos += 1;
                let (index, leb_len) = read_leb128(&bytes[pos..]);
                pos += leb_len;

                // kind 0 = function export
                if kind == 0 && name_bytes == name.as_bytes() {
                    return Some(index);
                }
            }
            return None; // Parsed export section, name not found
        }

        pos = section_end;
    }

    None
}

fn read_leb128(bytes: &[u8]) -> (u32, usize) {
    let mut result: u32 = 0;
    let mut shift = 0;
    let mut i = 0;
    loop {
        if i >= bytes.len() {
            break;
        }
        let byte = bytes[i];
        result |= ((byte & 0x7f) as u32) << shift;
        i += 1;
        if byte & 0x80 == 0 {
            break;
        }
        shift += 7;
    }
    (result, i)
}

// ---------------------------------------------------------------------------
// Sign-extension patcher (binary rebuild)
// ---------------------------------------------------------------------------

/// Binary rebuild: patches sign-extension ops, bulk-memory instructions, and
/// normalizes call_indirect LEB128 encoding for MVP compliance.
///
/// Returns (sign_ext_patched, bulk_memory_patched, datacount_stripped).
pub fn patch_sign_ext(wasm_path: &Path) -> Result<(usize, usize, bool), String> {
    let bytes = std::fs::read(wasm_path).map_err(|e| format!("Failed to read WASM: {}", e))?;
    if bytes.len() < 8 || bytes[0..4] != [0x00, 0x61, 0x73, 0x6d] {
        return Err("Not a valid WASM file".to_string());
    }

    // Find memset/memcpy export indices for bulk-memory replacement
    let memset_idx = find_export_func_index(&bytes, "memset");
    let memcpy_idx = find_export_func_index(&bytes, "memcpy");

    let mut output = Vec::with_capacity(bytes.len() + 1024);
    output.extend_from_slice(&bytes[0..8]);

    let mut pos = 8;
    let mut sign_ext_patched = 0;
    let mut bulk_patched = 0;
    let mut datacount_stripped = false;

    while pos < bytes.len() {
        let section_id = bytes[pos];
        pos += 1;
        let (section_size, leb_len) = read_leb128(&bytes[pos..]);
        pos += leb_len;
        let section_end = pos + section_size as usize;
        if section_end > bytes.len() {
            break;
        }

        if section_id == SECTION_CODE {
            let mut new_section = Vec::new();
            let (se, bm) = rewrite_code_section(
                &bytes[pos..section_end],
                &mut new_section,
                memset_idx,
                memcpy_idx,
            )?;
            sign_ext_patched += se;
            bulk_patched += bm;
            output.push(section_id);
            encode_leb128(&mut output, new_section.len() as u32);
            output.extend_from_slice(&new_section);
        } else if section_id == 12 {
            // DataCount section (bulk-memory proposal) -- strip for MVP compliance.
            // eos-vm does not recognize section 12 and will reject the binary.
            datacount_stripped = true;
        } else {
            output.push(section_id);
            encode_leb128(&mut output, section_size);
            output.extend_from_slice(&bytes[pos..section_end]);
        }
        pos = section_end;
    }

    // Always write: the rebuild also normalizes call_indirect LEB128 encoding
    // (replaces padded table-index with minimal single-byte 0x00).
    std::fs::write(wasm_path, &output)
        .map_err(|e| format!("Failed to write patched WASM: {}", e))?;
    Ok((sign_ext_patched, bulk_patched, datacount_stripped))
}

fn rewrite_code_section(
    data: &[u8],
    out: &mut Vec<u8>,
    memset_idx: Option<u32>,
    memcpy_idx: Option<u32>,
) -> Result<(usize, usize), String> {
    let mut pos = 0;
    let (func_count, cl) = read_leb128(&data[pos..]);
    pos += cl;
    encode_leb128(out, func_count);

    let mut total_se = 0;
    let mut total_bm = 0;
    for _ in 0..func_count {
        if pos >= data.len() {
            break;
        }
        let (body_size, cl) = read_leb128(&data[pos..]);
        pos += cl;
        let body_end = (pos + body_size as usize).min(data.len());

        let mut new_body = Vec::new();
        let (se, bm) =
            rewrite_func_body(&data[pos..body_end], &mut new_body, memset_idx, memcpy_idx);
        total_se += se;
        total_bm += bm;
        encode_leb128(out, new_body.len() as u32);
        out.extend_from_slice(&new_body);
        pos = body_end;
    }
    Ok((total_se, total_bm))
}

fn rewrite_func_body(
    data: &[u8],
    out: &mut Vec<u8>,
    memset_idx: Option<u32>,
    memcpy_idx: Option<u32>,
) -> (usize, usize) {
    let mut pos = 0;
    let mut sign_ext = 0;
    let mut bulk_mem = 0;

    // Copy local declarations verbatim
    let (local_count, _) = read_leb128(&data[pos..]);
    copy_leb(data, &mut pos, out);
    for _ in 0..local_count {
        copy_leb(data, &mut pos, out); // count
        if pos < data.len() {
            out.push(data[pos]);
            pos += 1;
        } // valtype
    }

    // Walk instructions with boundary-aware parsing
    while pos < data.len() {
        let op = data[pos];
        pos += 1;
        match op {
            // Sign-ext -> MVP shl/shr_s replacements
            //                    const N   shl   const N   shr_s
            0xC0 => {
                out.extend_from_slice(&[0x41, 24, 0x74, 0x41, 24, 0x75]);
                sign_ext += 1;
            }
            0xC1 => {
                out.extend_from_slice(&[0x41, 16, 0x74, 0x41, 16, 0x75]);
                sign_ext += 1;
            }
            0xC2 => {
                out.extend_from_slice(&[0x42, 56, 0x86, 0x42, 56, 0x87]);
                sign_ext += 1;
            }
            0xC3 => {
                out.extend_from_slice(&[0x42, 48, 0x86, 0x42, 48, 0x87]);
                sign_ext += 1;
            }
            0xC4 => {
                out.extend_from_slice(&[0x42, 32, 0x86, 0x42, 32, 0x87]);
                sign_ext += 1;
            }
            // 0xFC prefix: check for bulk-memory instructions
            0xFC => {
                let (sub, sub_len) = read_leb128(&data[pos..]);
                if sub == 0x0B && memset_idx.is_some() {
                    // memory.fill -> call $memset; drop
                    pos += sub_len + 1; // skip sub-opcode + reserved byte
                    out.push(WASM_OP_CALL);
                    encode_leb128(out, memset_idx.unwrap());
                    out.push(WASM_OP_DROP);
                    bulk_mem += 1;
                } else if sub == 0x0A && memcpy_idx.is_some() {
                    // memory.copy -> call $memcpy; drop
                    pos += sub_len + 2; // skip sub-opcode + 2 reserved bytes
                    out.push(WASM_OP_CALL);
                    encode_leb128(out, memcpy_idx.unwrap());
                    out.push(WASM_OP_DROP);
                    bulk_mem += 1;
                } else {
                    // Other 0xFC sub-opcodes: copy as-is
                    out.push(op);
                    copy_instr_imm(data, &mut pos, op, out);
                }
            }
            // All other instructions: copy opcode then skip/copy immediates
            _ => {
                out.push(op);
                copy_instr_imm(data, &mut pos, op, out);
            }
        }
    }
    (sign_ext, bulk_mem)
}

/// Copy the immediate operands of a single WASM instruction.
fn copy_instr_imm(data: &[u8], pos: &mut usize, op: u8, out: &mut Vec<u8>) {
    match op {
        // No immediates
        0x00 | 0x01 | 0x05 | 0x0B | 0x0F | 0x1A | 0x1B => {}
        0x45..=0xBF => {}
        // Block type (block, loop, if)
        0x02 | 0x03 | 0x04 => {
            if *pos < data.len() {
                let b = data[*pos];
                if b == 0x40 || (0x7C..=0x7F).contains(&b) {
                    out.push(b);
                    *pos += 1;
                } else {
                    copy_leb(data, pos, out); // s33 type index
                }
            }
        }
        // Single LEB128
        0x0C | 0x0D | 0x10 | 0x20..=0x24 | 0x41 | 0x42 => copy_leb(data, pos, out),
        // Two LEB128s (memory load/store: align + offset)
        0x28..=0x3E => {
            copy_leb(data, pos, out);
            copy_leb(data, pos, out);
        }
        // Single fixed byte (memory.size / memory.grow reserved byte)
        0x3F | 0x40 => {
            if *pos < data.len() {
                out.push(data[*pos]);
                *pos += 1;
            }
        }
        // call_indirect: typeidx (LEB128) + tableidx (LEB128)
        // eos-vm requires tableidx to be exactly 0x00 (single byte).
        // LLVM may emit padded LEB128 (e.g. 0x80 0x80 0x80 0x80 0x00).
        // We consume the full LEB128 but always emit a single 0x00.
        0x11 => {
            copy_leb(data, pos, out); // typeidx — copy as-is
            skip_leb_only(data, pos); // tableidx — consume but discard
            out.push(0x00); // always emit single 0x00
        }
        // f32.const / f64.const
        0x43 => copy_n(data, pos, out, 4),
        0x44 => copy_n(data, pos, out, 8),
        // br_table: count + labels + default
        0x0E => {
            let (count, _) = read_leb128(&data[*pos..]);
            copy_leb(data, pos, out);
            for _ in 0..=count {
                copy_leb(data, pos, out);
            }
        }
        // 0xFC prefix: sub-opcode + its immediates
        0xFC => {
            let (sub, _) = read_leb128(&data[*pos..]);
            copy_leb(data, pos, out);
            match sub {
                0x00..=0x07 => {} // saturating truncation — no extra immediates
                0x08 => {
                    copy_leb(data, pos, out);
                    copy_n(data, pos, out, 1);
                } // memory.init
                0x09 | 0x0D => copy_leb(data, pos, out), // data.drop / elem.drop
                0x0A => copy_n(data, pos, out, 2), // memory.copy: 0x00 0x00
                0x0B => copy_n(data, pos, out, 1), // memory.fill: 0x00
                0x0C | 0x0E => {
                    copy_leb(data, pos, out);
                    copy_leb(data, pos, out);
                }
                _ => {}
            }
        }
        _ => {} // unknown — best effort, no immediates
    }
}

// --- Helpers ---

fn copy_leb(data: &[u8], pos: &mut usize, out: &mut Vec<u8>) {
    while *pos < data.len() {
        let b = data[*pos];
        out.push(b);
        *pos += 1;
        if b & 0x80 == 0 {
            return;
        }
    }
}

fn copy_n(data: &[u8], pos: &mut usize, out: &mut Vec<u8>, n: usize) {
    let end = (*pos + n).min(data.len());
    out.extend_from_slice(&data[*pos..end]);
    *pos = end;
}

fn skip_leb_only(data: &[u8], pos: &mut usize) {
    while *pos < data.len() {
        let b = data[*pos];
        *pos += 1;
        if b & 0x80 == 0 {
            return;
        }
    }
}

fn encode_leb128(out: &mut Vec<u8>, mut value: u32) {
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if value == 0 {
            break;
        }
    }
}

// ---------------------------------------------------------------------------
// Mutable-global export stripper
// ---------------------------------------------------------------------------

const SECTION_IMPORT: u8 = 2;
const SECTION_GLOBAL: u8 = 6;

/// Remove exports of mutable globals from a WASM binary.
///
/// WASM MVP does not allow exporting mutable globals; eos-vm rejects them.
/// Rust/LLVM exports `__stack_pointer` as a mutable i32 global. This
/// function rebuilds the export section with those entries removed.
///
/// Returns the number of exports stripped, or an error.
pub fn patch_mutable_global_exports(wasm_path: &Path) -> Result<usize, String> {
    let bytes = std::fs::read(wasm_path).map_err(|e| format!("Failed to read WASM: {}", e))?;
    if bytes.len() < 8 || bytes[0..4] != [0x00, 0x61, 0x73, 0x6d] {
        return Err("Not a valid WASM file".to_string());
    }

    // Step 1: Collect mutability of all globals (imported + defined).
    // Imported globals come first in the global index space.
    let mut global_mutability: Vec<bool> = Vec::new();

    // Parse import section for imported globals
    if let Some((start, end)) = find_section(&bytes, SECTION_IMPORT) {
        let mut p = start;
        let (count, cl) = read_leb128(&bytes[p..]);
        p += cl;
        for _ in 0..count {
            if p >= end {
                break;
            }
            let (mod_len, cl) = read_leb128(&bytes[p..]);
            p += cl;
            p += mod_len as usize;
            let (fld_len, cl) = read_leb128(&bytes[p..]);
            p += cl;
            p += fld_len as usize;
            if p >= end {
                break;
            }
            let kind = bytes[p];
            p += 1;
            match kind {
                0x00 => {
                    let (_, cl) = read_leb128(&bytes[p..]);
                    p += cl;
                } // func
                0x01 => {
                    // table
                    p += 1;
                    let flags = bytes[p];
                    p += 1;
                    let (_, cl) = read_leb128(&bytes[p..]);
                    p += cl;
                    if flags & 1 != 0 {
                        let (_, cl) = read_leb128(&bytes[p..]);
                        p += cl;
                    }
                }
                0x02 => {
                    // memory
                    let flags = bytes[p];
                    p += 1;
                    let (_, cl) = read_leb128(&bytes[p..]);
                    p += cl;
                    if flags & 1 != 0 {
                        let (_, cl) = read_leb128(&bytes[p..]);
                        p += cl;
                    }
                }
                0x03 => {
                    // global: valtype + mutability
                    p += 1; // valtype
                    let m = bytes[p];
                    p += 1;
                    global_mutability.push(m == 1);
                }
                _ => break,
            }
        }
    }

    // Parse global section for defined globals
    if let Some((start, end)) = find_section(&bytes, SECTION_GLOBAL) {
        let mut p = start;
        let (count, cl) = read_leb128(&bytes[p..]);
        p += cl;
        for _ in 0..count {
            if p >= end {
                break;
            }
            p += 1; // valtype
            let m = bytes[p];
            p += 1; // mutability
            global_mutability.push(m == 1);
            // Skip init expr (ends with 0x0B)
            while p < end && bytes[p] != 0x0B {
                p += 1;
            }
            if p < end {
                p += 1;
            } // skip 0x0B
        }
    }

    // Step 2: Find the export section and rebuild it without mutable global exports
    let export_bounds = find_section_raw(&bytes, SECTION_EXPORT);
    if export_bounds.is_none() {
        return Ok(0); // no export section
    }
    let (export_section_header_pos, export_data_start, export_data_end) = export_bounds.unwrap();

    let mut p = export_data_start;
    let (export_count, cl) = read_leb128(&bytes[p..]);
    p += cl;

    // Collect all exports, filtering out mutable global exports
    struct ExportEntry {
        name: Vec<u8>,
        kind: u8,
        index: u32,
    }
    let mut kept: Vec<ExportEntry> = Vec::new();
    let mut stripped = 0usize;

    for _ in 0..export_count {
        if p >= export_data_end {
            break;
        }
        let (name_len, cl) = read_leb128(&bytes[p..]);
        p += cl;
        let name = bytes[p..p + name_len as usize].to_vec();
        p += name_len as usize;
        let kind = bytes[p];
        p += 1;
        let (index, cl) = read_leb128(&bytes[p..]);
        p += cl;

        if kind == 0x03 {
            // global export
            let is_mutable = global_mutability
                .get(index as usize)
                .copied()
                .unwrap_or(false);
            if is_mutable {
                stripped += 1;
                continue; // drop this export
            }
        }
        kept.push(ExportEntry { name, kind, index });
    }

    if stripped == 0 {
        return Ok(0);
    }

    // Step 3: Rebuild the binary with the new export section
    let mut new_export = Vec::new();
    encode_leb128(&mut new_export, kept.len() as u32);
    for entry in &kept {
        encode_leb128(&mut new_export, entry.name.len() as u32);
        new_export.extend_from_slice(&entry.name);
        new_export.push(entry.kind);
        encode_leb128(&mut new_export, entry.index);
    }

    let mut output = Vec::with_capacity(bytes.len());
    output.extend_from_slice(&bytes[..export_section_header_pos]);
    output.push(SECTION_EXPORT);
    encode_leb128(&mut output, new_export.len() as u32);
    output.extend_from_slice(&new_export);
    output.extend_from_slice(&bytes[export_data_end..]);

    std::fs::write(wasm_path, &output)
        .map_err(|e| format!("Failed to write patched WASM: {}", e))?;
    Ok(stripped)
}

/// Find the data range (after section id + size LEB) for a given section.
fn find_section(bytes: &[u8], target_id: u8) -> Option<(usize, usize)> {
    let mut pos = 8;
    while pos < bytes.len() {
        let id = bytes[pos];
        pos += 1;
        let (size, cl) = read_leb128(&bytes[pos..]);
        pos += cl;
        let data_start = pos;
        let data_end = pos + size as usize;
        if id == target_id {
            return Some((data_start, data_end));
        }
        pos = data_end;
    }
    None
}

/// Find the raw positions for a section: (header_pos, data_start, data_end).
/// `header_pos` is the byte offset of the section id byte.
fn find_section_raw(bytes: &[u8], target_id: u8) -> Option<(usize, usize, usize)> {
    let mut pos = 8;
    while pos < bytes.len() {
        let header_pos = pos;
        let id = bytes[pos];
        pos += 1;
        let (size, cl) = read_leb128(&bytes[pos..]);
        pos += cl;
        let data_start = pos;
        let data_end = pos + size as usize;
        if id == target_id {
            return Some((header_pos, data_start, data_end));
        }
        pos = data_end;
    }
    None
}

// ---------------------------------------------------------------------------
// Custom section stripper
// ---------------------------------------------------------------------------

const SECTION_CUSTOM: u8 = 0;

/// Remove all custom sections (section ID 0) from a WASM binary.
///
/// Custom sections include `target_features`, `producers`, debug names, etc.
/// These are not needed at runtime and some WASM runtimes (eos-vm) may
/// misinterpret feature declarations in `target_features`.
///
/// Returns the number of custom sections stripped, or an error.
pub fn strip_custom_sections(wasm_path: &Path) -> Result<usize, String> {
    let bytes = std::fs::read(wasm_path).map_err(|e| format!("Failed to read WASM: {}", e))?;
    if bytes.len() < 8 || bytes[0..4] != [0x00, 0x61, 0x73, 0x6d] {
        return Err("Not a valid WASM file".to_string());
    }

    let mut output = Vec::with_capacity(bytes.len());
    output.extend_from_slice(&bytes[0..8]); // magic + version

    let mut pos = 8;
    let mut stripped = 0;

    while pos < bytes.len() {
        let section_id = bytes[pos];
        let header_pos = pos;
        pos += 1;
        let (section_size, leb_len) = read_leb128(&bytes[pos..]);
        pos += leb_len;
        let section_end = pos + section_size as usize;
        if section_end > bytes.len() {
            break;
        }

        if section_id == SECTION_CUSTOM {
            stripped += 1;
            // Skip — don't copy to output
        } else {
            // Copy the entire section including original header bytes
            output.extend_from_slice(&bytes[header_pos..section_end]);
        }

        pos = section_end;
    }

    if stripped > 0 {
        std::fs::write(wasm_path, &output)
            .map_err(|e| format!("Failed to write stripped WASM: {}", e))?;
    }

    Ok(stripped)
}
