//! # Sign Transfer Example
//!
//! Demonstrates how to sign and push an `eosio.token::transfer` transaction
//! using `eosio-signer` and `eosio-abi`.
//!
//! ## Usage
//!
//! ```sh
//! cargo run -p sign-transfer -- \
//!   --key "5K..." \
//!   --from "myaccount" \
//!   --to "recipient" \
//!   --quantity "1.00000000 WAX" \
//!   --memo "hello from rust" \
//!   --url "https://testnet.waxsweden.org"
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

fn main() {
    let args: Vec<String> = std::env::args().collect();

    let mut key_wif = String::new();
    let mut from = String::new();
    let mut to = String::new();
    let mut quantity = String::new();
    let mut memo = String::new();
    let mut url = "https://testnet.waxsweden.org".to_string();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--key" => { i += 1; key_wif = args[i].clone(); }
            "--from" => { i += 1; from = args[i].clone(); }
            "--to" => { i += 1; to = args[i].clone(); }
            "--quantity" => { i += 1; quantity = args[i].clone(); }
            "--memo" => { i += 1; memo = args[i].clone(); }
            "--url" => { i += 1; url = args[i].clone(); }
            _ => {
                eprintln!("Unknown argument: {}", args[i]);
                print_usage();
                std::process::exit(1);
            }
        }
        i += 1;
    }

    if key_wif.is_empty() || from.is_empty() || to.is_empty() || quantity.is_empty() {
        print_usage();
        std::process::exit(1);
    }

    // 1. Import private key
    let private_key = PrivateKey::from_wif(&key_wif).expect("Invalid WIF private key");
    let public_key = private_key.public_key();
    println!("Public key: {}", public_key.to_legacy_string());

    // 2. Encode transfer action data using ABI
    let codec = AbiCodec::from_json(TOKEN_ABI).expect("Invalid ABI");
    let action_data = serde_json::json!({
        "from": from,
        "to": to,
        "quantity": quantity,
        "memo": memo
    });
    let encoded = codec.encode_action("transfer", &action_data).expect("Failed to encode action");

    // 3. Build the action
    let mut action = Action::new(
        "eosio.token",
        "transfer",
        vec![PermissionLevel::active(&from)],
    );
    action.set_data_bytes(encoded);

    // 4. Connect to chain, sign, and push
    let api = ChainApi::new(&url);
    println!("Connecting to {}...", url);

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
r#"sign-transfer — Sign and push an eosio.token transfer

USAGE:
    sign-transfer --key <WIF> --from <account> --to <account> --quantity <asset> [OPTIONS]

REQUIRED:
    --key <WIF>          Private key in WIF format (5K...)
    --from <account>     Sender account name
    --to <account>       Receiver account name
    --quantity <asset>   Amount to transfer (e.g., "1.00000000 WAX")

OPTIONS:
    --memo <string>      Transfer memo (default: "")
    --url <endpoint>     Chain API URL (default: https://testnet.waxsweden.org)
"#);
}
