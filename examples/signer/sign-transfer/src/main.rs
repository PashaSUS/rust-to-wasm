//! # Sign Transfer Example
//!
//! Demonstrates how to sign and push an `eosio.token::transfer` transaction
//! using `eosio-signer` and `eosio-abi`.
//!
//! ## Configuration
//!
//! Create a `config.json` (see `examples/signer/config.example.json`):
//!
//! ```json
//! {
//!     "chain_url": "https://testnet.waxsweden.org",
//!     "chain_id": "f16b1833c747c43682f4386fca9cbb327929334a762755ebec17f6f23c9b8a12",
//!     "private_key": "5K...",
//!     "actor": "myaccount",
//!     "permission": "active"
//! }
//! ```
//!
//! ## Usage
//!
//! ```sh
//! cargo run -p sign-transfer -- \
//!   --to "recipient" \
//!   --quantity "1.00000000 WAX" \
//!   --memo "hello from rust"
//!
//! # Override config values via CLI:
//! cargo run -p sign-transfer -- \
//!   --config path/to/config.json \
//!   --key "5K..." \
//!   --from "otheraccount" \
//!   --to "recipient" \
//!   --quantity "1.00000000 WAX"
//! ```

use eosio_abi::AbiCodec;
use eosio_signer::{Action, ChainApi, PermissionLevel, PrivateKey};

const TOKEN_ABI: &str = r#"{
    "version": "eosio::abi/1.2",
    "structs": [{
        "name": "transfer",
        "base": "",
        "fields": [
            {"name": "from", "type": "name"},
            {"name": "to", "type": "name"},
            {"name": "quantity", "type": "asset"},
            {"name": "memo", "type": "string"}
        ]
    }],
    "actions": [{"name": "transfer", "type": "transfer", "ricardian_contract": ""}],
    "tables": [],
    "types": [],
    "variants": []
}"#;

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

/// Load config values from a JSON file, returning (chain_url, private_key, actor, permission).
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
    let mut key_wif = String::new();
    let mut from = String::new();
    let mut to = String::new();
    let mut quantity = String::new();
    let mut memo = String::new();
    let mut url = String::new();
    let mut contract = String::new();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--config" => {
                i += 1;
                config_path = Some(args[i].clone());
            }
            "--key" => {
                i += 1;
                key_wif = args[i].clone();
            }
            "--from" => {
                i += 1;
                from = args[i].clone();
            }
            "--to" => {
                i += 1;
                to = args[i].clone();
            }
            "--quantity" => {
                i += 1;
                quantity = args[i].clone();
            }
            "--memo" => {
                i += 1;
                memo = args[i].clone();
            }
            "--url" => {
                i += 1;
                url = args[i].clone();
            }
            "--contract" => {
                i += 1;
                contract = args[i].clone();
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
    let cfg = config_file.as_ref().map(|p| {
        println!("Loading config from: {}", p);
        load_config(p)
    });

    // Apply config defaults — CLI args take priority
    if let Some(ref cfg) = cfg {
        if url.is_empty() {
            if let Some(v) = cfg.get("chain_url").and_then(|v| v.as_str()) {
                url = v.to_string();
            }
        }
        if key_wif.is_empty() {
            if let Some(v) = cfg.get("private_key").and_then(|v| v.as_str()) {
                key_wif = v.to_string();
            }
        }
        if from.is_empty() {
            if let Some(v) = cfg.get("actor").and_then(|v| v.as_str()) {
                from = v.to_string();
            }
        }
        if contract.is_empty() {
            if let Some(v) = cfg.get("token_contract").and_then(|v| v.as_str()) {
                contract = v.to_string();
            }
        }
    }
    if url.is_empty() {
        url = "https://testnet.waxsweden.org".to_string();
    }
    if contract.is_empty() {
        contract = "eosio.token".to_string();
    }

    if key_wif.is_empty() || from.is_empty() || to.is_empty() || quantity.is_empty() {
        print_usage();
        std::process::exit(1);
    }

    // 1. Import private key
    let private_key = PrivateKey::from_wif(&key_wif).expect("Invalid WIF private key");
    let public_key = private_key.public_key();
    println!("Public key: {}", public_key.to_string());

    // 2. Encode transfer action data using ABI
    let codec = AbiCodec::from_json(TOKEN_ABI).expect("Invalid ABI");
    let action_data = serde_json::json!({
        "from": from,
        "to": to,
        "quantity": quantity,
        "memo": memo
    });
    let encoded = codec
        .encode_action("transfer", &action_data)
        .expect("Failed to encode action");

    // 3. Build the action
    let mut action = Action::new(&contract, "transfer", vec![PermissionLevel::active(&from)]);
    action.set_data_bytes(encoded);

    // 4. Connect to chain, sign, and push
    let api = ChainApi::new(&url);
    println!("Connecting to {} (contract: {})...", url, contract);

    match api.transact(vec![action], &private_key, 120) {
        Ok(result) => {
            println!("Transaction successful!");
            println!("Transaction ID: {}", result.transaction_id);
        }
        Err(e) => {
            eprintln!("Transaction failed: {}", e);
            std::process::exit(1);
        }
    }
}

fn print_usage() {
    eprintln!(
        r#"sign-transfer — Sign and push a token transfer

USAGE:
    sign-transfer --to <account> --quantity <asset> [OPTIONS]

    Values for --key, --from (actor), --contract, and --url are loaded from
    config.json if not provided on the command line.

REQUIRED:
    --to <account>       Receiver account name
    --quantity <asset>   Amount to transfer (e.g., "1.00000000 WAX")

OPTIONS:
    --config <path>      Path to config.json (auto-discovered if omitted)
    --contract <account> Token contract (overrides config token_contract, default: eosio.token)
    --key <WIF>          Private key in WIF format (overrides config)
    --from <account>     Sender account name (overrides config actor)
    --memo <string>      Transfer memo (default: "")
    --url <endpoint>     Chain API URL (overrides config chain_url)
"#
    );
}
