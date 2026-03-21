//! # Get Table Rows Example
//!
//! Demonstrates how to read on-chain table data using the `eosio-signer` API client.
//! No private key needed — this is a read-only operation.
//!
//! ## Usage
//!
//! ```sh
//! # Read eosio.token accounts table for a specific user
//! cargo run -p get-table-rows -- \
//!   --code "eosio.token" \
//!   --scope "test.pasha" \
//!   --table "accounts" \
//!   --url "https://testnet.waxsweden.org"
//!
//! # Read contract stat table
//! cargo run -p get-table-rows -- \
//!   --code "eosio.token" \
//!   --scope "WAX" \
//!   --table "stat"
//! ```

use eosio_signer::ChainApi;

fn main() {
    let args: Vec<String> = std::env::args().collect();

    let mut code = String::new();
    let mut scope = String::new();
    let mut table = String::new();
    let mut url = "https://testnet.waxsweden.org".to_string();
    let mut limit: u32 = 10;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--code" => { i += 1; code = args[i].clone(); }
            "--scope" => { i += 1; scope = args[i].clone(); }
            "--table" => { i += 1; table = args[i].clone(); }
            "--url" => { i += 1; url = args[i].clone(); }
            "--limit" => { i += 1; limit = args[i].parse().expect("invalid limit"); }
            _ => {
                eprintln!("Unknown argument: {}", args[i]);
                print_usage();
                std::process::exit(1);
            }
        }
        i += 1;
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
    println!("Head block: {} ({})", info.head_block_num, info.head_block_time);
    println!();

    // 2. Read table rows
    println!("Reading table: {}::{}::{} (limit {})", code, scope, table, limit);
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

REQUIRED:
    --code <contract>    Contract account (e.g., "eosio.token")
    --scope <scope>      Table scope (e.g., account name or symbol)
    --table <table>      Table name (e.g., "accounts", "stat")

OPTIONS:
    --limit <n>          Max rows to fetch (default: 10)
    --url <endpoint>     Chain API URL (default: https://testnet.waxsweden.org)
"#);
}
