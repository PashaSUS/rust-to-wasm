use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{self, Command};

mod abi;
mod abi_gen;
mod migrate;
mod new_contract;
mod parity;
mod wasm_patch;

const WASM_TARGET: &str = "wasm32v1-none";

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() < 2 {
        print_usage();
        process::exit(1);
    }

    match args[1].as_str() {
        "build" => cmd_build(&args[2..]),
        "new" => cmd_new(&args[2..]),
        "deploy" => cmd_deploy(&args[2..]),
        "inspect" => cmd_inspect(&args[2..]),
        "migrate" => cmd_migrate(&args[2..]),
        "parity" => cmd_parity(&args[2..]),
        "clean" => cmd_clean(),
        "help" | "--help" | "-h" => print_usage(),
        other => {
            eprintln!("Error: Unknown command '{}'\n", other);
            print_usage();
            process::exit(1);
        }
    }
}

fn print_usage() {
    println!(
        r#"wax — EOSIO/WAX Smart Contract CLI

USAGE:
    wax <COMMAND> [OPTIONS]

COMMANDS:
    build   <crate> [OPTIONS]    Build a contract to WASM + ABI
    new     <name>               Scaffold a new contract crate
    deploy  <crate> [OPTIONS]    Deploy a contract to chain
    inspect <crate>              Inspect the WASM for post-MVP features
    migrate <file-or-dir>        Generate a safe Rust migration skeleton and report
    parity  <cdt.abi> <rust.abi> Compare ABIs and replay binary fixtures
    clean                        Clean build artifacts
    help                         Show this help message

BUILD OPTIONS:
    --output <dir>               Copy WASM + ABI to this directory (default: current directory)
    --no-copy                    Don't copy files — leave them in target/

DEPLOY OPTIONS:
    --account <name>             Account to deploy to (default: test.pasha)
    --url <endpoint>             Chain API URL (default: testnet.waxsweden.org)

MIGRATE OPTIONS:
    --out <dir>                  New output directory (existing paths are rejected)
    --contract <name>            Override the discovered contract name
    --framework-path <path>      Path used for the eosio-contract dependency

PARITY OPTIONS:
    --fixtures <file>            Replay JSON values against both ABIs and golden bytes
    --json <file>                Write a machine-readable parity report
    --allow-additive             Accept candidate-only ABI additions

EXAMPLES:
    wax build example-token
    wax build example-token --output ./deploy
    wax build example-token --no-copy
    wax new my-nft
    wax deploy example-token --account test.pasha
    wax inspect example-token
    wax migrate ./legacy-token --out ./legacy-token-rust
    wax parity ./legacy.abi ./rust.abi --fixtures ./parity.json
    wax clean
"#
    );
}

fn cmd_parity(args: &[String]) {
    match parity::run(args) {
        Ok(summary) => {
            print!("{}", parity::render(&summary.report));
            if let Some(path) = summary.json_path {
                println!("    JSON report: {}", path.display());
            }
            if !summary.report.accepted {
                process::exit(2);
            }
        }
        Err(error) => {
            eprintln!("Error: {error}");
            process::exit(1);
        }
    }
}

fn cmd_migrate(args: &[String]) {
    match migrate::run(args) {
        Ok(summary) => {
            println!(
                "==> Migration skeleton created at {}/",
                summary.output.display()
            );
            println!(
                "    Contract: {} | actions: {} | notifications: {} | tables: {}",
                summary.contract, summary.actions, summary.notifications, summary.tables
            );
            println!(
                "    Review {} migration TODO(s) before deployment.",
                summary.todos
            );
            println!(
                "    Report: {}/MIGRATION_REPORT.md",
                summary.output.display()
            );
        }
        Err(error) => {
            eprintln!("Error: {error}");
            process::exit(1);
        }
    }
}

// ————————————————————————————————————————————————————————
// BUILD
// ————————————————————————————————————————————————————————

fn cmd_build(args: &[String]) {
    if args.is_empty() {
        eprintln!(
            "Error: Missing crate name.\nUsage: wax build <crate> [--output <dir>] [--no-copy]"
        );
        process::exit(1);
    }
    let crate_name = &args[0];
    let underscored = crate_name.replace('-', "_");

    // Parse options
    let mut output_dir: Option<PathBuf> = None;
    let mut no_copy = false;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--output" | "-o" => {
                i += 1;
                if i < args.len() {
                    output_dir = Some(PathBuf::from(&args[i]));
                } else {
                    eprintln!("Error: --output requires a directory path.");
                    process::exit(1);
                }
            }
            "--no-copy" => {
                no_copy = true;
            }
            _ => {
                eprintln!("Warning: Unknown option '{}'", args[i]);
            }
        }
        i += 1;
    }

    // Default output dir is current working directory
    let copy_dir = if no_copy {
        None
    } else {
        Some(
            output_dir
                .unwrap_or_else(|| env::current_dir().expect("Failed to get current directory")),
        )
    };

    println!(
        "==> Building {} for EOSIO/WAX (wasm32v1-none, release)",
        crate_name
    );

    // Step 1: cargo build
    let status = Command::new("cargo")
        .args([
            "build",
            "--release",
            "--target",
            WASM_TARGET,
            "-p",
            crate_name,
        ])
        .status()
        .expect("Failed to run cargo. Is Rust installed?");

    if !status.success() {
        eprintln!("Error: cargo build failed.");
        process::exit(1);
    }

    // Resolve workspace target directory (handles running from subdirectories)
    let target_dir = find_workspace_target_dir().unwrap_or_else(|| PathBuf::from("target"));
    let release_dir = target_dir.join(WASM_TARGET).join("release");
    let wasm_path = release_dir.join(format!("{}.wasm", underscored));

    if !wasm_path.exists() {
        eprintln!("Error: WASM file not found at {}", wasm_path.display());
        process::exit(1);
    }

    let wasm_size = fs::metadata(&wasm_path).map(|m| m.len()).unwrap_or(0);
    println!("    WASM: {} ({} bytes)", wasm_path.display(), wasm_size);

    // Step 2: Binary rebuild — patches bulk-memory, sign-ext instructions &
    // normalizes call_indirect LEB128 encoding for MVP compliance.
    // Bulk-memory (memory.fill/memory.copy) are replaced with calls to the
    // memset/memmove exports provided by eosio-contract, using proper LEB128
    // encoding for function indices of any size.
    let pre_rebuild_size = fs::metadata(&wasm_path).map(|m| m.len()).unwrap_or(0);
    match wasm_patch::patch_sign_ext(&wasm_path) {
        Ok((se, bm, dc_stripped)) => {
            let post_size = fs::metadata(&wasm_path).map(|m| m.len()).unwrap_or(0);
            if bm > 0 {
                println!(
                    "    Patched {} bulk-memory instruction(s) for MVP compliance",
                    bm
                );
            }
            if se > 0 {
                println!(
                    "    Patched {} sign-ext instruction(s) for MVP compliance",
                    se
                );
            }
            if post_size != pre_rebuild_size {
                println!(
                    "    Binary rebuild: {} -> {} bytes",
                    pre_rebuild_size, post_size
                );
            }
            if dc_stripped {
                println!("    Stripped DataCount section for MVP compliance");
            }
        }
        Err(e) => {
            eprintln!("    WARNING: Could not run binary rebuild: {}", e);
        }
    }

    // Step 2c: Strip mutable global exports (__stack_pointer etc.)
    // WASM MVP does not allow exporting mutable globals; eos-vm rejects them.
    match wasm_patch::patch_mutable_global_exports(&wasm_path) {
        Ok(0) => {}
        Ok(n) => println!(
            "    Stripped {} mutable global export(s) for MVP compliance",
            n
        ),
        Err(e) => {
            eprintln!("    WARNING: Could not strip mutable global exports: {}", e);
        }
    }

    // Step 2d: Strip custom sections (target_features, producers, etc.)
    // The target_features section declares post-MVP features that we've patched
    // out — some WASM runtimes check this section and reject the binary.
    match wasm_patch::strip_custom_sections(&wasm_path) {
        Ok(0) => {}
        Ok(n) => {
            let stripped_size = fs::metadata(&wasm_path).map(|m| m.len()).unwrap_or(0);
            println!(
                "    Stripped {} custom section(s) ({} bytes)",
                n, stripped_size
            );
        }
        Err(e) => {
            eprintln!("    WARNING: Could not strip custom sections: {}", e);
        }
    }

    // Step 3: Validate MVP compliance
    print!("    Checking MVP compliance... ");
    match validate_wasm_mvp(&wasm_path) {
        Ok(()) => println!("OK"),
        Err(features) => {
            println!("FAILED");
            eprintln!(
                "Error: WASM contains post-MVP features: {}",
                features.join(", ")
            );
            eprintln!("       Your .cargo/config.toml may be missing target-feature flags.");
            process::exit(1);
        }
    }

    // Step 3b: Validate data section bounds (eos-vm rejects out-of-bounds data segments)
    if let Err(e) = validate_data_bounds(&wasm_path) {
        eprintln!("Error: {}", e);
        process::exit(1);
    }

    // Step 4: Optimize with wasm-opt if available
    if which("wasm-opt") {
        let opt_path = release_dir.join(format!("{}_optimized.wasm", underscored));
        println!("    Optimizing with wasm-opt...");
        let opt_status = Command::new("wasm-opt")
            .args([
                "-Oz",
                "--mvp-features",
                "-o",
                &*opt_path.to_string_lossy(),
                &*wasm_path.to_string_lossy(),
            ])
            .status();
        if let Ok(s) = opt_status {
            if s.success() {
                let opt_size = fs::metadata(&opt_path).map(|m| m.len()).unwrap_or(0);
                let _ = fs::copy(&opt_path, &wasm_path);
                println!("    Optimized: {} bytes -> {} bytes", wasm_size, opt_size);
            }
        }
    }

    // Step 5: Generate ABI from Rust source
    let abi_release = release_dir.join(format!("{}.abi", underscored));
    let mut abi_found = false;

    if let Some(dir) = find_crate_dir(crate_name) {
        let source_path = dir.join("src").join("lib.rs");
        if source_path.exists() {
            match abi_gen::generate_abi(&source_path) {
                Ok(abi_json) => {
                    fs::write(&abi_release, &abi_json).expect("Failed to write ABI");
                    // Also write back to the crate source directory
                    let abi_filename = format!("{}.abi", underscored);
                    let abi_source = dir.join(&abi_filename);
                    let _ = fs::write(&abi_source, &abi_json);
                    println!("    ABI:  {} (generated)", abi_release.display());
                    abi_found = true;
                }
                Err(e @ abi_gen::AbiError::NameClash(_)) => {
                    eprintln!("Error: ABI generation failed: {}", e);
                    process::exit(1);
                }
                Err(e) => {
                    eprintln!("    WARNING: ABI generation failed: {}", e);
                }
            }
        }
    }

    if !abi_found {
        println!(
            "    WARNING: Could not generate ABI for '{}'. Ensure src/lib.rs exists.",
            crate_name
        );
    }

    // Step 6: Copy to output directory
    let final_size = fs::metadata(&wasm_path).map(|m| m.len()).unwrap_or(0);

    if let Some(ref dir) = copy_dir {
        let _ = fs::create_dir_all(dir);
        let dest_wasm = dir.join(format!("{}.wasm", underscored));
        let dest_abi = dir.join(format!("{}.abi", underscored));

        let _ = fs::copy(&wasm_path, &dest_wasm);
        println!();
        println!("    Copied: {}", dest_wasm.display());

        if abi_found {
            let _ = fs::copy(&abi_release, &dest_abi);
            println!("    Copied: {}", dest_abi.display());
        }
    }

    println!();
    println!("==> Build successful! ({} bytes)", final_size);
    println!("    Deploy: wax deploy {} --account test.pasha", crate_name);
}

fn validate_wasm_mvp(wasm_path: impl AsRef<Path>) -> Result<(), Vec<String>> {
    let bytes = fs::read(wasm_path.as_ref()).expect("Failed to read WASM file");

    // Check magic and version
    if bytes.len() < 8 || bytes[0..4] != [0x00, 0x61, 0x73, 0x6d] {
        return Err(vec!["Invalid WASM file".to_string()]);
    }
    if bytes[4] != 1 {
        return Err(vec![format!("WASM version {} (expected 1)", bytes[4])]);
    }

    let mut has_sign_ext = false;
    let mut has_bulk_memory = false;
    let mut has_ref_types = false;
    let mut has_nontrapping_fptoint = false;
    let mut has_multivalue = false;
    let mut has_mutable_globals = false;

    // Parse sections
    let mut pos = 8;
    while pos < bytes.len() {
        if pos >= bytes.len() {
            break;
        }
        let section_id = bytes[pos];
        pos += 1;
        let (section_size, leb_len) = read_leb128(&bytes[pos..]);
        pos += leb_len;
        let section_end = pos + section_size as usize;
        if section_end > bytes.len() {
            break;
        }

        match section_id {
            // Import/Export sections: check for mutable globals
            2 | 7 => {
                // Scan import section for mutable global imports
                if section_id == 2 {
                    let mut spos = pos;
                    let (import_count, cl) = read_leb128(&bytes[spos..]);
                    spos += cl;
                    for _ in 0..import_count {
                        if spos >= section_end {
                            break;
                        }
                        // skip module name
                        let (mod_len, cl) = read_leb128(&bytes[spos..]);
                        spos += cl + mod_len as usize;
                        // skip field name
                        let (fld_len, cl) = read_leb128(&bytes[spos..]);
                        spos += cl + fld_len as usize;
                        if spos >= section_end {
                            break;
                        }
                        let kind = bytes[spos];
                        spos += 1;
                        match kind {
                            0x00 => {
                                // function
                                let (_, cl) = read_leb128(&bytes[spos..]);
                                spos += cl;
                            }
                            0x01 => {
                                // table
                                spos += 1; // elemtype
                                let flags = bytes[spos];
                                spos += 1;
                                let (_, cl) = read_leb128(&bytes[spos..]);
                                spos += cl;
                                if flags & 0x01 != 0 {
                                    let (_, cl) = read_leb128(&bytes[spos..]);
                                    spos += cl;
                                }
                            }
                            0x02 => {
                                // memory
                                let flags = bytes[spos];
                                spos += 1;
                                let (_, cl) = read_leb128(&bytes[spos..]);
                                spos += cl;
                                if flags & 0x01 != 0 {
                                    let (_, cl) = read_leb128(&bytes[spos..]);
                                    spos += cl;
                                }
                            }
                            0x03 => {
                                // global
                                spos += 1; // valtype
                                if spos < section_end {
                                    let mutability = bytes[spos];
                                    spos += 1;
                                    if mutability == 1 {
                                        has_mutable_globals = true;
                                    }
                                }
                            }
                            _ => break,
                        }
                    }
                }
            }
            // Function section: check for multivalue returns
            1 => {
                // Type section — scan for function types with multiple returns
                let mut spos = pos;
                let (type_count, cl) = read_leb128(&bytes[spos..]);
                spos += cl;
                for _ in 0..type_count {
                    if spos >= section_end {
                        break;
                    }
                    let form = bytes[spos];
                    spos += 1;
                    if form != 0x60 {
                        break;
                    } // functype
                      // param count + params
                    let (param_count, cl) = read_leb128(&bytes[spos..]);
                    spos += cl;
                    spos += param_count as usize;
                    // result count + results
                    let (result_count, cl) = read_leb128(&bytes[spos..]);
                    spos += cl;
                    if result_count > 1 {
                        has_multivalue = true;
                    }
                    spos += result_count as usize;
                }
            }
            // Code section — parse each function body, stepping over immediates
            10 => {
                let mut spos = pos;
                let (func_count, cl) = read_leb128(&bytes[spos..]);
                spos += cl;
                for _ in 0..func_count {
                    if spos >= section_end {
                        break;
                    }
                    let (body_size, cl) = read_leb128(&bytes[spos..]);
                    spos += cl;
                    let body_end = (spos + body_size as usize).min(section_end);
                    // Skip locals declarations
                    let (local_count, cl) = read_leb128(&bytes[spos..]);
                    spos += cl;
                    for _ in 0..local_count {
                        let (_, cl) = read_leb128(&bytes[spos..]); // count
                        spos += cl;
                        spos += 1; // valtype
                    }
                    // Now spos points at the first instruction byte
                    while spos < body_end {
                        let op = bytes[spos];
                        spos += 1;
                        match op {
                            // --- Post-MVP detection ---
                            0xC0..=0xC4 => {
                                has_sign_ext = true;
                            }
                            0xD0 => {
                                has_ref_types = true;
                                spos += 1;
                            } // ref.null: heaptype
                            0xD1 => {
                                has_ref_types = true;
                            } // ref.is_null: no imm
                            0xD2 => {
                                has_ref_types = true;
                                skip_leb(&bytes, &mut spos);
                            } // ref.func: funcidx

                            0xFC => {
                                // multi-byte prefix — read LEB128 sub-opcode
                                let (sub, cl) = read_leb128(&bytes[spos..]);
                                spos += cl;
                                match sub {
                                    0x00..=0x07 => {
                                        has_nontrapping_fptoint = true;
                                    }
                                    0x08 => {
                                        // memory.init: dataidx + 0x00
                                        has_bulk_memory = true;
                                        skip_leb(&bytes, &mut spos);
                                        spos += 1;
                                    }
                                    0x09 => {
                                        // data.drop: dataidx
                                        has_bulk_memory = true;
                                        skip_leb(&bytes, &mut spos);
                                    }
                                    0x0A => {
                                        // memory.copy: 0x00 0x00
                                        has_bulk_memory = true;
                                        spos += 2;
                                    }
                                    0x0B => {
                                        // memory.fill: 0x00
                                        has_bulk_memory = true;
                                        spos += 1;
                                    }
                                    0x0C => {
                                        // table.init: elemidx + tableidx
                                        has_bulk_memory = true;
                                        skip_leb(&bytes, &mut spos);
                                        skip_leb(&bytes, &mut spos);
                                    }
                                    0x0D => {
                                        // elem.drop: elemidx
                                        has_bulk_memory = true;
                                        skip_leb(&bytes, &mut spos);
                                    }
                                    0x0E => {
                                        // table.copy: tableidx tableidx
                                        has_bulk_memory = true;
                                        skip_leb(&bytes, &mut spos);
                                        skip_leb(&bytes, &mut spos);
                                    }
                                    _ => {}
                                }
                            }

                            // --- MVP instructions: skip their immediates ---
                            0x00 | 0x01 => {} // unreachable, nop
                            0x02 | 0x03 | 0x04 => {
                                // block, loop, if: blocktype
                                skip_blocktype(&bytes, &mut spos);
                            }
                            0x05 => {} // else
                            0x0B => {} // end
                            0x0C | 0x0D => {
                                skip_leb(&bytes, &mut spos);
                            } // br, br_if: labelidx
                            0x0E => {
                                // br_table
                                let (count, cl) = read_leb128(&bytes[spos..]);
                                spos += cl;
                                for _ in 0..=count {
                                    // count + default
                                    skip_leb(&bytes, &mut spos);
                                }
                            }
                            0x0F => {} // return
                            0x10 => {
                                skip_leb(&bytes, &mut spos);
                            } // call: funcidx
                            0x11 => {
                                // call_indirect: typeidx + tableidx (both LEB128)
                                skip_leb(&bytes, &mut spos);
                                skip_leb(&bytes, &mut spos);
                            }

                            // parametric
                            0x1A | 0x1B => {} // drop, select

                            // variable access
                            0x20..=0x24 => {
                                skip_leb(&bytes, &mut spos);
                            } // local.get/set/tee, global.get/set

                            // memory load/store: align + offset (2 LEB128s)
                            0x28..=0x3E => {
                                skip_leb(&bytes, &mut spos);
                                skip_leb(&bytes, &mut spos);
                            }
                            // memory.size, memory.grow: 0x00
                            0x3F | 0x40 => {
                                spos += 1;
                            }

                            // i32.const: signed LEB128
                            0x41 => {
                                skip_leb(&bytes, &mut spos);
                            }
                            // i64.const: signed LEB128
                            0x42 => {
                                skip_leb(&bytes, &mut spos);
                            }
                            // f32.const: 4 bytes
                            0x43 => {
                                spos += 4;
                            }
                            // f64.const: 8 bytes
                            0x44 => {
                                spos += 8;
                            }

                            // All remaining MVP opcodes (0x45–0xBF) have no immediates:
                            // comparisons, arithmetic, conversions
                            0x45..=0xBF => {}

                            // Unknown opcode — skip it (best effort)
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }

        pos = section_end;
    }

    let mut found = Vec::new();
    if has_sign_ext {
        found.push("sign-ext".to_string());
    }
    if has_bulk_memory {
        found.push("bulk-memory".to_string());
    }
    if has_mutable_globals {
        found.push("mutable-globals".to_string());
    }
    if has_multivalue {
        found.push("multivalue".to_string());
    }
    if has_ref_types {
        found.push("reference-types".to_string());
    }
    if has_nontrapping_fptoint {
        found.push("nontrapping-fptoint".to_string());
    }

    if found.is_empty() {
        Ok(())
    } else {
        Err(found)
    }
}

/// Validate that all data segments fit within the declared memory.
/// eos-vm checks this at setcode time and rejects with "out of bounds data section".
fn validate_data_bounds(wasm_path: impl AsRef<Path>) -> Result<(), String> {
    let bytes = fs::read(wasm_path.as_ref()).expect("Failed to read WASM file");
    if bytes.len() < 8 {
        return Ok(());
    }

    // Parse memory section (5) to get min_pages
    let mut memory_min_pages: u64 = 0;
    let mut pos = 8;
    while pos < bytes.len() {
        let section_id = bytes[pos];
        pos += 1;
        let (section_size, cl) = read_leb128(&bytes[pos..]);
        pos += cl;
        let section_end = pos + section_size as usize;
        if section_end > bytes.len() {
            break;
        }

        if section_id == 5 {
            // Memory section: count + (flags + min [+ max])*
            let mut sp = pos;
            let (count, cl) = read_leb128(&bytes[sp..]);
            sp += cl;
            if count >= 1 {
                let flags = bytes[sp];
                sp += 1;
                let (min_p, _) = read_leb128(&bytes[sp..]);
                memory_min_pages = min_p as u64;
                let _ = flags; // max is irrelevant for this check
            }
        }
        pos = section_end;
    }

    // Also check imported memories
    pos = 8;
    while pos < bytes.len() {
        let section_id = bytes[pos];
        pos += 1;
        let (section_size, cl) = read_leb128(&bytes[pos..]);
        pos += cl;
        let section_end = pos + section_size as usize;
        if section_end > bytes.len() {
            break;
        }

        if section_id == 2 {
            let mut sp = pos;
            let (import_count, cl) = read_leb128(&bytes[sp..]);
            sp += cl;
            for _ in 0..import_count {
                if sp >= section_end {
                    break;
                }
                let (mod_len, cl) = read_leb128(&bytes[sp..]);
                sp += cl;
                sp += mod_len as usize;
                let (fld_len, cl) = read_leb128(&bytes[sp..]);
                sp += cl;
                sp += fld_len as usize;
                if sp >= section_end {
                    break;
                }
                let kind = bytes[sp];
                sp += 1;
                match kind {
                    0x00 => {
                        let (_, cl) = read_leb128(&bytes[sp..]);
                        sp += cl;
                    }
                    0x01 => {
                        sp += 1;
                        let f = bytes[sp];
                        sp += 1;
                        let (_, cl) = read_leb128(&bytes[sp..]);
                        sp += cl;
                        if f & 1 != 0 {
                            let (_, cl) = read_leb128(&bytes[sp..]);
                            sp += cl;
                        }
                    }
                    0x02 => {
                        let f = bytes[sp];
                        sp += 1;
                        let (min_p, cl) = read_leb128(&bytes[sp..]);
                        sp += cl;
                        if memory_min_pages == 0 {
                            memory_min_pages = min_p as u64;
                        }
                        if f & 1 != 0 {
                            let (_, cl) = read_leb128(&bytes[sp..]);
                            sp += cl;
                        }
                    }
                    0x03 => {
                        sp += 2;
                    } // global: valtype + mutability
                    _ => break,
                }
            }
        }
        pos = section_end;
    }

    let memory_size = memory_min_pages * 65536;

    // Parse data section (11) and validate each segment
    pos = 8;
    while pos < bytes.len() {
        let section_id = bytes[pos];
        pos += 1;
        let (section_size, cl) = read_leb128(&bytes[pos..]);
        pos += cl;
        let section_end = pos + section_size as usize;
        if section_end > bytes.len() {
            break;
        }

        if section_id == 11 {
            let mut sp = pos;
            let (seg_count, cl) = read_leb128(&bytes[sp..]);
            sp += cl;
            for seg_idx in 0..seg_count {
                if sp >= section_end {
                    break;
                }
                // Read flags/memidx — in MVP this is the memory index (always 0)
                let (flags, cl) = read_leb128(&bytes[sp..]);
                sp += cl;
                if flags == 1 {
                    // Passive data segment (bulk-memory) — skip data bytes
                    let (data_len, cl) = read_leb128(&bytes[sp..]);
                    sp += cl;
                    sp += data_len as usize;
                    continue;
                }
                if flags == 2 {
                    // Active with explicit memidx
                    let (_, cl) = read_leb128(&bytes[sp..]);
                    sp += cl; // memidx
                }
                // Parse offset init_expr: expect i32.const <value> end
                let mut offset: u64 = 0;
                if sp < section_end && bytes[sp] == 0x41 {
                    sp += 1; // skip i32.const opcode
                             // Read signed LEB128 (i32)
                    let mut result: i64 = 0;
                    let mut shift = 0u32;
                    let mut last_byte = 0u8;
                    while sp < section_end {
                        let b = bytes[sp];
                        sp += 1;
                        last_byte = b;
                        result |= ((b & 0x7f) as i64) << shift;
                        shift += 7;
                        if b & 0x80 == 0 {
                            break;
                        }
                    }
                    if shift < 64 && (last_byte & 0x40) != 0 {
                        result |= -(1i64 << shift); // sign extend
                    }
                    offset = result as u32 as u64; // treat as unsigned for bounds check
                } else {
                    // Non-const init expr — skip to end marker
                    while sp < section_end && bytes[sp] != 0x0B {
                        sp += 1;
                    }
                }
                // Skip end opcode (0x0B)
                if sp < section_end && bytes[sp] == 0x0B {
                    sp += 1;
                }
                // Read data bytes
                let (data_len, cl) = read_leb128(&bytes[sp..]);
                sp += cl;
                let end_byte = offset + data_len as u64;
                if end_byte > memory_size {
                    return Err(format!(
                        "data segment {} is out of bounds: offset {} + length {} = {} exceeds memory ({} pages = {} bytes).\n\
                         Ensure your .cargo/config.toml has:\n  \
                         [target.wasm32v1-none]\n  \
                         rustflags = [\"-C\", \"link-arg=-zstack-size=8192\", ...]\n\
                         See AGENT_REFERENCE.md for the full config.",
                        seg_idx, offset, data_len, end_byte, memory_min_pages, memory_size
                    ));
                }
                sp += data_len as usize;
            }
        }
        pos = section_end;
    }

    Ok(())
}

fn which(cmd: &str) -> bool {
    Command::new(cmd).arg("--version").output().is_ok()
}

/// Locate a crate's directory using `cargo metadata`.
fn find_crate_dir(crate_name: &str) -> Option<PathBuf> {
    let output = Command::new("cargo")
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .output()
        .ok()?;

    if !output.status.success() {
        return None;
    }

    let metadata: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
    let packages = metadata["packages"].as_array()?;

    for pkg in packages {
        if pkg["name"].as_str() == Some(crate_name) {
            let manifest_path = pkg["manifest_path"].as_str()?;
            let path = Path::new(manifest_path).parent()?;
            return Some(path.to_path_buf());
        }
    }

    None
}

/// Locate the workspace target directory using `cargo metadata`.
/// This resolves correctly even when running from a subdirectory.
fn find_workspace_target_dir() -> Option<PathBuf> {
    let output = Command::new("cargo")
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .output()
        .ok()?;

    if !output.status.success() {
        return None;
    }

    let metadata: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
    let target_dir = metadata["target_directory"].as_str()?;
    Some(PathBuf::from(target_dir))
}

// ————————————————————————————————————————————————————————
// NEW
// ————————————————————————————————————————————————————————

fn cmd_new(args: &[String]) {
    if args.is_empty() {
        eprintln!("Error: Missing contract name.\nUsage: wax new <name>");
        process::exit(1);
    }
    let name = &args[0];
    let underscored = name.replace('-', "_");

    // Validate EOSIO name
    if name.len() > 12
        || !name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.')
    {
        eprintln!(
            "Warning: '{}' might not be a valid EOSIO name (max 12 chars, a-z 1-5 .)",
            name
        );
    }

    let crate_dir = PathBuf::from(name.as_str());
    if crate_dir.exists() {
        eprintln!("Error: Directory '{}' already exists.", name);
        process::exit(1);
    }

    println!("==> Creating new contract: {}", name);

    new_contract::create_contract_crate(name, &underscored, &crate_dir);

    // Add to workspace members
    println!(
        "    Don't forget to add '{}' to workspace members in Cargo.toml",
        name
    );
    println!();
    println!("==> Contract created at {}/", name);
    println!("    Next: wax build {}", name);
}

// ————————————————————————————————————————————————————————
// DEPLOY
// ————————————————————————————————————————————————————————

fn cmd_deploy(args: &[String]) {
    if args.is_empty() {
        eprintln!("Error: Missing crate name.\nUsage: wax deploy <crate> [--account <name>] [--url <endpoint>]");
        process::exit(1);
    }

    let crate_name = &args[0];
    let underscored = crate_name.replace('-', "_");

    // Parse optional flags
    let mut account = "test.pasha".to_string();
    let mut url = "https://testnet.waxsweden.org".to_string();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--account" => {
                i += 1;
                if i < args.len() {
                    account = args[i].clone();
                }
            }
            "--url" => {
                i += 1;
                if i < args.len() {
                    url = args[i].clone();
                }
            }
            _ => {}
        }
        i += 1;
    }

    let target_dir = find_workspace_target_dir().unwrap_or_else(|| PathBuf::from("target"));
    let release_dir = target_dir.join(WASM_TARGET).join("release");
    let wasm_file = format!("{}.wasm", underscored);
    let abi_file = format!("{}.abi", underscored);
    let wasm_path = release_dir.join(&wasm_file);
    let abi_path = release_dir.join(&abi_file);

    if !wasm_path.exists() {
        eprintln!(
            "Error: WASM not found at {}. Run 'wax build {}' first.",
            wasm_path.display(),
            crate_name
        );
        process::exit(1);
    }
    if !abi_path.exists() {
        eprintln!(
            "Error: ABI not found at {}. Create an ABI file.",
            abi_path.display()
        );
        process::exit(1);
    }

    let release_str = release_dir.to_string_lossy().to_string();

    println!("==> Deploying {} to {} on {}", crate_name, account, url);

    // Check if cleos is available
    if !which("cleos") {
        eprintln!("Error: cleos not found. Install EOSIO/Leap tools.");
        eprintln!("       Or deploy manually:");
        eprintln!(
            "       cleos -u {} set contract {} {} {} {}",
            url, account, release_str, wasm_file, abi_file
        );
        process::exit(1);
    }

    let status = Command::new("cleos")
        .args([
            "-u",
            &url,
            "set",
            "contract",
            &account,
            &release_str,
            &wasm_file,
            &abi_file,
        ])
        .status()
        .expect("Failed to run cleos");

    if status.success() {
        println!("==> Deployed successfully to {}", account);
    } else {
        eprintln!("Error: cleos set contract failed.");
        process::exit(1);
    }
}

// ————————————————————————————————————————————————————————
// INSPECT
// ————————————————————————————————————————————————————————

fn cmd_inspect(args: &[String]) {
    if args.is_empty() {
        eprintln!("Error: Missing crate name.\nUsage: wax inspect <crate>");
        process::exit(1);
    }

    let crate_name = &args[0];
    let underscored = crate_name.replace('-', "_");
    let target_dir = find_workspace_target_dir().unwrap_or_else(|| PathBuf::from("target"));
    let wasm_path = target_dir
        .join(WASM_TARGET)
        .join("release")
        .join(format!("{}.wasm", underscored));

    if !wasm_path.exists() {
        eprintln!(
            "Error: WASM not found at {}. Run 'wax build {}' first.",
            wasm_path.display(),
            crate_name
        );
        process::exit(1);
    }

    let bytes = fs::read(&wasm_path).expect("Failed to read WASM");
    let size = bytes.len();

    println!("==> WASM Inspection: {}", wasm_path.display());
    println!(
        "    File size: {} bytes ({:.1} KiB)",
        size,
        size as f64 / 1024.0
    );

    // Check magic
    if bytes.len() >= 8 {
        let magic_ok = bytes[0..4] == [0x00, 0x61, 0x73, 0x6d];
        let version = bytes[4];
        println!(
            "    Magic:    {} ({})",
            if magic_ok { "valid" } else { "INVALID" },
            if magic_ok { "\\0asm" } else { "???" }
        );
        println!(
            "    Version:  {} {}",
            version,
            if version == 1 {
                "(MVP)"
            } else {
                "(unexpected)"
            }
        );
    }

    // Count sections
    let mut pos = 8;
    let mut section_count = 0;
    let mut has_custom_sections = false;
    while pos < bytes.len() {
        if pos >= bytes.len() {
            break;
        }
        let section_id = bytes[pos];
        pos += 1;
        // Read section size (LEB128)
        let (section_size, consumed) = read_leb128(&bytes[pos..]);
        pos += consumed;
        if section_id == 0 {
            has_custom_sections = true;
        }
        pos += section_size as usize;
        section_count += 1;
    }
    println!(
        "    Sections: {}{}",
        section_count,
        if has_custom_sections {
            " (includes custom sections)"
        } else {
            ""
        }
    );

    // Check for post-MVP features
    match validate_wasm_mvp(&wasm_path) {
        Ok(()) => println!("    MVP:      COMPLIANT (safe for EOSIO/WAX)"),
        Err(features) => {
            println!("    MVP:      NON-COMPLIANT!");
            println!("    Post-MVP features found: {}", features.join(", "));
            println!("    This WILL cause 'illegal instruction' on WAX/EOSIO.");
        }
    }

    // ABI check
    let abi_path = target_dir
        .join(WASM_TARGET)
        .join("release")
        .join(format!("{}.abi", underscored));
    if abi_path.exists() {
        let abi_size = fs::metadata(&abi_path).map(|m| m.len()).unwrap_or(0);
        println!("    ABI:      {} ({} bytes)", abi_path.display(), abi_size);

        // Parse and show summary
        if let Ok(contents) = fs::read_to_string(&abi_path) {
            if let Ok(abi) = serde_json::from_str::<abi::AbiDef>(&contents) {
                let actions: Vec<&str> = abi.actions.iter().map(|a| a.name.as_str()).collect();
                let tables: Vec<&str> = abi.tables.iter().map(|t| t.name.as_str()).collect();
                println!("    Actions:  {}", actions.join(", "));
                println!("    Tables:   {}", tables.join(", "));
            }
        }
    } else {
        println!("    ABI:      NOT FOUND");
    }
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

/// Advance `pos` past one LEB128 value (unsigned or signed — same wire format).
fn skip_leb(bytes: &[u8], pos: &mut usize) {
    while *pos < bytes.len() {
        let b = bytes[*pos];
        *pos += 1;
        if b & 0x80 == 0 {
            return;
        }
    }
}

/// Skip a block type immediate: either 0x40 (empty), a valtype byte, or a
/// signed LEB128 type index (positive s33).
fn skip_blocktype(bytes: &[u8], pos: &mut usize) {
    if *pos >= bytes.len() {
        return;
    }
    let b = bytes[*pos];
    // 0x40 = empty, 0x7F/0x7E/0x7D/0x7C = i32/i64/f32/f64
    if b == 0x40 || (b >= 0x7C && b <= 0x7F) {
        *pos += 1;
    } else {
        // s33 type index encoded as signed LEB128
        skip_leb(bytes, pos);
    }
}

// ————————————————————————————————————————————————————————
// CLEAN
// ————————————————————————————————————————————————————————

fn cmd_clean() {
    println!("==> Cleaning build artifacts...");
    let status = Command::new("cargo")
        .arg("clean")
        .status()
        .expect("Failed to run cargo clean");

    if status.success() {
        println!("==> Clean complete.");
    } else {
        eprintln!("Error: cargo clean failed.");
        process::exit(1);
    }
}
