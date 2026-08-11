//! # Get Table Rows Example
//!
//! Demonstrates how to read on-chain table data using the `eosio-signer` API client.
//! No private key needed — this is a read-only operation.
//!
//! ## Configuration
//!
//! Uses `chain_url` from `config.json` (see `examples/signer/config.example.json`).
//!
//! ## Usage
//!
//! ```sh
//! # Read eosio.token accounts table for a specific user
//! cargo run -p get-table-rows -- \
//!   --code "eosio.token" \
//!   --scope "test.pasha" \
//!   --table "accounts"
//!
//! # Read contract stat table with explicit URL
//! cargo run -p get-table-rows -- \
//!   --code "eosio.token" \
//!   --scope "WAX" \
//!   --table "stat" \
//!   --url "https://testnet.waxsweden.org"
//! ```

use eosio_signer::ChainApi;

/// Search for config.json in standard locations.
fn find_config() -> Option<String> {
    let candidates = [
        "config.json",
        "../config.json",
        "examples/signer/config.json",
    ];
    for path in &candidates {
        if std::path::Path::new(path).exists() {
            return Some(path.to_string());
        }
    }
    None
}

fn load_config(path: &str) -> serde_json::Value {
    let contents = std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("Failed to read config '{}': {}", path, e);
        std::process::exit(1);
    });
    serde_json::from_str(&contents).unwrap_or_else(|e| {
        eprintln!("Failed to parse config '{}': {}", path, e);
        std::process::exit(1);
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();

    let mut config_path: Option<String> = None;
    let mut code = String::new();
    let mut scope = String::new();
    let mut table = String::new();
    let mut url = String::new();
    let mut limit: u32 = 10;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--config" => {
                i += 1;
                config_path = Some(args[i].clone());
            }
            "--code" => {
                i += 1;
                code = args[i].clone();
            }
            "--scope" => {
                i += 1;
                scope = args[i].clone();
            }
            "--table" => {
                i += 1;
                table = args[i].clone();
            }
            "--url" => {
                i += 1;
                url = args[i].clone();
            }
            "--limit" => {
                i += 1;
                limit = args[i].parse().expect("invalid limit");
            }
            _ => {
                eprintln!("Unknown argument: {}", args[i]);
                print_usage();
                std::process::exit(1);
            }
        }
        i += 1;
    }

    // Load config file (explicit path or auto-discover)
    let config_file = config_path.or_else(find_config);
    if let Some(ref p) = config_file {
        println!("Loading config from: {}", p);
        let cfg = load_config(p);
        if url.is_empty() {
            if let Some(v) = cfg.get("chain_url").and_then(|v| v.as_str()) {
                url = v.to_string();
            }
        }
    }
    if url.is_empty() {
        url = "https://testnet.waxsweden.org".to_string();
    }

    if code.is_empty() || scope.is_empty() || table.is_empty() {
        print_usage();
        std::process::exit(1);
    }

    let api = ChainApi::new(&url);

    // 1. Get chain info
    println!("Connecting to {}...", url);
    let info = api.get_info().expect("Failed to get chain info");
    println!("Chain ID: {}", info.chain_id);
    println!(
        "Head block: {} ({})",
        info.head_block_num, info.head_block_time
    );
    println!();

    // 2. Read table rows
    println!(
        "Reading table: {}::{}::{} (limit {})",
        code, scope, table, limit
    );
    println!("─────────────────────────────────────────────");

    match api.get_table_rows(&code, &scope, &table, limit) {
        Ok(result) => {
            if result.rows.is_empty() {
                println!("(no rows found)");
            } else {
                for (idx, row) in result.rows.iter().enumerate() {
                    println!("[{}] {}", idx, serde_json::to_string_pretty(row).unwrap());
                }
            }
            if result.more {
                println!("\n... more rows available (increase --limit to see more)");
            }
        }
        Err(e) => {
            eprintln!("Failed to read table: {}", e);
            std::process::exit(1);
        }
    }
}

fn print_usage() {
    eprintln!(
        r#"get-table-rows — Read on-chain table data

USAGE:
    get-table-rows --code <contract> --scope <scope> --table <table> [OPTIONS]

    The chain URL is loaded from config.json if not provided via --url.

REQUIRED:
    --code <contract>    Contract account (e.g., "eosio.token")
    --scope <scope>      Table scope (e.g., account name or symbol)
    --table <table>      Table name (e.g., "accounts", "stat")

OPTIONS:
    --config <path>      Path to config.json (auto-discovered if omitted)
    --limit <n>          Max rows to fetch (default: 10)
    --url <endpoint>     Chain API URL (overrides config chain_url)
"#
    );
}
