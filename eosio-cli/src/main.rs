use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{self, Command};

mod abi;
mod new_contract;
mod wasm_patch;

const WASM_TARGET: &str = "wasm32-unknown-unknown";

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
    clean                        Clean build artifacts
    help                         Show this help message

BUILD OPTIONS:
    --output <dir>               Copy WASM + ABI to this directory (default: current directory)
    --no-copy                    Don't copy files — leave them in target/

DEPLOY OPTIONS:
    --account <name>             Account to deploy to (default: test.pasha)
    --url <endpoint>             Chain API URL (default: testnet.waxsweden.org)

EXAMPLES:
    wax build example-token
    wax build example-token --output ./deploy
    wax build example-token --no-copy
    wax new my-nft
    wax deploy example-token --account test.pasha
    wax inspect example-token
    wax clean
"#
    );
}

// ————————————————————————————————————————————————————————
// BUILD
// ————————————————————————————————————————————————————————

fn cmd_build(args: &[String]) {
    if args.is_empty() {
        eprintln!("Error: Missing crate name.\nUsage: wax build <crate> [--output <dir>] [--no-copy]");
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
        Some(output_dir.unwrap_or_else(|| env::current_dir().expect("Failed to get current directory")))
    };

    println!("==> Building {} for EOSIO/WAX (wasm32-unknown-unknown, release)", crate_name);

    // Step 1: cargo build
    let status = Command::new("cargo")
        .args(["build", "--release", "--target", WASM_TARGET, "-p", crate_name])
        .status()
        .expect("Failed to run cargo. Is Rust installed?");

    if !status.success() {
        eprintln!("Error: cargo build failed.");
        process::exit(1);
    }

    // Resolve workspace target directory (handles running from subdirectories)
    let target_dir = find_workspace_target_dir()
        .unwrap_or_else(|| PathBuf::from("target"));
    let release_dir = target_dir.join(WASM_TARGET).join("release");
    let wasm_path = release_dir.join(format!("{}.wasm", underscored));

    if !wasm_path.exists() {
        eprintln!("Error: WASM file not found at {}", wasm_path.display());
        process::exit(1);
    }

    let wasm_size = fs::metadata(&wasm_path).map(|m| m.len()).unwrap_or(0);
    println!("    WASM: {} ({} bytes)", wasm_path.display(), wasm_size);

    // Step 2: Patch bulk memory instructions (memory.fill, memory.copy)
    // Rust/LLVM emits these even with -C target-feature=-bulk-memory.
    // EOSIO eos-vm only supports MVP, so we replace them with calls to
    // our custom memset/memcpy byte-loop implementations.
    match wasm_patch::patch_bulk_memory(&wasm_path) {
        Ok(0) => {},
        Ok(n) => println!("    Patched {} bulk-memory instruction(s) for MVP compliance", n),
        Err(e) => {
            eprintln!("    WARNING: Could not patch bulk-memory: {}", e);
        }
    }

    // Step 3: Validate MVP compliance
    print!("    Checking MVP compliance... ");
    match validate_wasm_mvp(&wasm_path) {
        Ok(()) => println!("OK"),
        Err(features) => {
            println!("FAILED");
            eprintln!("Error: WASM contains post-MVP features: {}", features.join(", "));
            eprintln!("       Your .cargo/config.toml may be missing target-feature flags.");
            process::exit(1);
        }
    }

    // Step 4: Optimize with wasm-opt if available
    if which("wasm-opt") {
        let opt_path = release_dir.join(format!("{}_optimized.wasm", underscored));
        println!("    Optimizing with wasm-opt...");
        let opt_status = Command::new("wasm-opt")
            .args(["-Oz", "--mvp-features", "-o",
                   &*opt_path.to_string_lossy(), &*wasm_path.to_string_lossy()])
            .status();
        if let Ok(s) = opt_status {
            if s.success() {
                let opt_size = fs::metadata(&opt_path).map(|m| m.len()).unwrap_or(0);
                let _ = fs::copy(&opt_path, &wasm_path);
                println!("    Optimized: {} bytes -> {} bytes", wasm_size, opt_size);
            }
        }
    }

    // Step 5: Find and copy ABI to release dir
    let abi_release = release_dir.join(format!("{}.abi", underscored));
    let abi_filename = format!("{}.abi", underscored);
    let mut abi_found = false;

    if let Some(dir) = find_crate_dir(crate_name) {
        let abi_source = dir.join(&abi_filename);
        if abi_source.exists() {
            let _ = fs::copy(&abi_source, &abi_release);
            println!("    ABI:  {}", abi_release.display());
            abi_found = true;
        }
    }

    if !abi_found {
        let legacy = PathBuf::from(crate_name).join(&abi_filename);
        if legacy.exists() {
            let _ = fs::copy(&legacy, &abi_release);
            println!("    ABI:  {}", abi_release.display());
            abi_found = true;
        }
    }

    if !abi_found {
        println!("    WARNING: No ABI found for '{}'. Create {}.abi in the crate directory.", crate_name, underscored);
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

    let mut found = Vec::new();

    // Scan for post-MVP feature names in custom sections
    let post_mvp_features = [
        "sign-ext", "bulk-memory", "mutable-globals",
        "multivalue", "reference-types", "nontrapping-fptoint",
    ];

    let text = String::from_utf8_lossy(&bytes);
    for feature in &post_mvp_features {
        if text.contains(feature) {
            found.push(feature.to_string());
        }
    }

    // Scan code section for bulk-memory opcodes (0xFC prefix + 0x0A/0x0B)
    let mut has_bulk_ops = false;
    let mut pos = 8;
    while pos < bytes.len() {
        let section_id = bytes[pos];
        pos += 1;
        let (section_size, leb_len) = read_leb128(&bytes[pos..]);
        pos += leb_len;
        let section_end = pos + section_size as usize;

        if section_id == 10 {
            // Code section — scan for 0xFC prefix
            for i in pos..section_end.saturating_sub(1) {
                if bytes[i] == 0xFC && (bytes[i + 1] == 0x0A || bytes[i + 1] == 0x0B) {
                    has_bulk_ops = true;
                    break;
                }
            }
        }
        pos = section_end;
    }

    if has_bulk_ops && !found.contains(&"bulk-memory (opcodes)".to_string()) {
        found.push("bulk-memory (opcodes)".to_string());
    }

    if found.is_empty() {
        Ok(())
    } else {
        Err(found)
    }
}

fn which(cmd: &str) -> bool {
    Command::new("where")
        .arg(cmd)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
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
    if name.len() > 12 || !name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.') {
        eprintln!("Warning: '{}' might not be a valid EOSIO name (max 12 chars, a-z 1-5 .)", name);
    }

    let crate_dir = PathBuf::from(name.as_str());
    if crate_dir.exists() {
        eprintln!("Error: Directory '{}' already exists.", name);
        process::exit(1);
    }

    println!("==> Creating new contract: {}", name);

    new_contract::create_contract_crate(name, &underscored, &crate_dir);

    // Add to workspace members
    println!("    Don't forget to add '{}' to workspace members in Cargo.toml", name);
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

    let target_dir = find_workspace_target_dir()
        .unwrap_or_else(|| PathBuf::from("target"));
    let release_dir = target_dir.join(WASM_TARGET).join("release");
    let wasm_file = format!("{}.wasm", underscored);
    let abi_file = format!("{}.abi", underscored);
    let wasm_path = release_dir.join(&wasm_file);
    let abi_path = release_dir.join(&abi_file);

    if !wasm_path.exists() {
        eprintln!("Error: WASM not found at {}. Run 'wax build {}' first.", wasm_path.display(), crate_name);
        process::exit(1);
    }
    if !abi_path.exists() {
        eprintln!("Error: ABI not found at {}. Create an ABI file.", abi_path.display());
        process::exit(1);
    }

    let release_str = release_dir.to_string_lossy().to_string();

    println!("==> Deploying {} to {} on {}", crate_name, account, url);

    // Check if cleos is available
    if !which("cleos") {
        eprintln!("Error: cleos not found. Install EOSIO/Leap tools.");
        eprintln!("       Or deploy manually:");
        eprintln!("       cleos -u {} set contract {} {} {} {}", url, account, release_str, wasm_file, abi_file);
        process::exit(1);
    }

    let status = Command::new("cleos")
        .args(["-u", &url, "set", "contract", &account, &release_str, &wasm_file, &abi_file])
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
    let target_dir = find_workspace_target_dir()
        .unwrap_or_else(|| PathBuf::from("target"));
    let wasm_path = target_dir.join(WASM_TARGET).join("release").join(format!("{}.wasm", underscored));

    if !wasm_path.exists() {
        eprintln!("Error: WASM not found at {}. Run 'wax build {}' first.", wasm_path.display(), crate_name);
        process::exit(1);
    }

    let bytes = fs::read(&wasm_path).expect("Failed to read WASM");
    let size = bytes.len();

    println!("==> WASM Inspection: {}", wasm_path.display());
    println!("    File size: {} bytes ({:.1} KiB)", size, size as f64 / 1024.0);

    // Check magic
    if bytes.len() >= 8 {
        let magic_ok = bytes[0..4] == [0x00, 0x61, 0x73, 0x6d];
        let version = bytes[4];
        println!("    Magic:    {} ({})", if magic_ok { "valid" } else { "INVALID" }, if magic_ok { "\\0asm" } else { "???" });
        println!("    Version:  {} {}", version, if version == 1 { "(MVP)" } else { "(unexpected)" });
    }

    // Count sections
    let mut pos = 8;
    let mut section_count = 0;
    let mut has_custom_sections = false;
    while pos < bytes.len() {
        if pos >= bytes.len() { break; }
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
    println!("    Sections: {}{}", section_count, if has_custom_sections { " (includes custom sections)" } else { "" });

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
    let abi_path = target_dir.join(WASM_TARGET).join("release").join(format!("{}.abi", underscored));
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
        if i >= bytes.len() { break; }
        let byte = bytes[i];
        result |= ((byte & 0x7f) as u32) << shift;
        i += 1;
        if byte & 0x80 == 0 { break; }
        shift += 7;
    }
    (result, i)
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
