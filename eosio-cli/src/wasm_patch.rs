//! WASM post-link patcher that strips post-MVP bulk memory instructions.
//!
//! Rust/LLVM emits `memory.fill` and `memory.copy` (from the bulk-memory
//! proposal) for memset/memcpy patterns even when `-C target-feature=-bulk-memory`
//! is set. EOSIO eos-vm only supports MVP WebAssembly.
//!
//! This module rewrites the WASM binary in-place, replacing:
//!   `memory.fill` (0xFC 0x0B 0x00)       → `call $memset; drop`  (3 bytes)
//!   `memory.copy` (0xFC 0x0A 0x00 0x00)   → `call $memcpy; drop; nop` (4 bytes)
//!
//! The contract must export `memset` and `memcpy` functions (provided by
//! eosio-contract's mem_intrinsics module).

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
    let mut bytes = std::fs::read(wasm_path)
        .map_err(|e| format!("Failed to read WASM: {}", e))?;

    // Validate magic
    if bytes.len() < 8 || bytes[0..4] != [0x00, 0x61, 0x73, 0x6d] {
        return Err("Not a valid WASM file".to_string());
    }

    // Step 1: Parse export section to find memset/memcpy function indices
    let memset_idx = find_export_func_index(&bytes, "memset");
    let memcpy_idx = find_export_func_index(&bytes, "memcpy");

    if memset_idx.is_none() && memcpy_idx.is_none() {
        return Err("No memset/memcpy exports found. Add eosio-contract as a dependency.".to_string());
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
