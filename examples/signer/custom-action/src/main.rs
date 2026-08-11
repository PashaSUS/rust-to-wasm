//! # Custom Action Example
//!
//! Demonstrates how to build, sign, and push a custom contract action
//! using `eosio-signer` + `eosio-abi` for dynamic data serialization.
//!
//! This example shows the full flow:
//! 1. Fetch the contract ABI from chain
//! 2. Encode action data dynamically using the ABI
//! 3. Build, sign, and push the transaction
//!
//! ## Configuration
//!
//! Uses `config.json` for `private_key`, `chain_url`, `actor`, and `permission`
//! (see `examples/signer/config.example.json`).
//!
//! ## Usage
//!
//! ```sh
//! cargo run -p custom-action -- \
//!   --contract "mycontract" \
//!   --action "dosomething" \
//!   --data '{"param1": "value1", "param2": 42}'
//!
//! # Override config values via CLI:
//! cargo run -p custom-action -- \
//!   --config path/to/config.json \
//!   --key "5K..." \
//!   --contract "mycontract" \
//!   --action "dosomething" \
//!   --actor "myaccount" \
//!   --data '{"param1": "value1", "param2": 42}' \
//!   --url "https://testnet.waxsweden.org"
//! ```

use eosio_abi::AbiCodec;
use eosio_signer::{Action, ChainApi, PermissionLevel, PrivateKey};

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
    let mut key_wif = String::new();
    let mut contract = String::new();
    let mut action_name = String::new();
    let mut actor = String::new();
    let mut permission = String::new();
    let mut data_json = String::new();
    let mut url = String::new();
    let mut abi_json: Option<String> = None;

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
            "--contract" => {
                i += 1;
                contract = args[i].clone();
            }
            "--action" => {
                i += 1;
                action_name = args[i].clone();
            }
            "--actor" => {
                i += 1;
                actor = args[i].clone();
            }
            "--permission" => {
                i += 1;
                permission = args[i].clone();
            }
            "--data" => {
                i += 1;
                data_json = args[i].clone();
            }
            "--url" => {
                i += 1;
                url = args[i].clone();
            }
            "--abi-file" => {
                i += 1;
                let contents = std::fs::read_to_string(&args[i]).expect("Failed to read ABI file");
                abi_json = Some(contents);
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
        if actor.is_empty() {
            if let Some(v) = cfg.get("actor").and_then(|v| v.as_str()) {
                actor = v.to_string();
            }
        }
        if permission.is_empty() {
            if let Some(v) = cfg.get("permission").and_then(|v| v.as_str()) {
                permission = v.to_string();
            }
        }
    }
    if url.is_empty() {
        url = "https://testnet.waxsweden.org".to_string();
    }
    if permission.is_empty() {
        permission = "active".to_string();
    }

    if key_wif.is_empty() || contract.is_empty() || action_name.is_empty() || actor.is_empty() {
        print_usage();
        std::process::exit(1);
    }

    // 1. Import private key
    let private_key = PrivateKey::from_wif(&key_wif).expect("Invalid WIF private key");
    println!(
        "Public key: {}",
        private_key.public_key().to_legacy_string()
    );

    // 2. Connect to chain
    let api = ChainApi::new(&url);
    println!("Connecting to {}...", url);

    // 3. Get ABI — either from file or from chain
    let abi_str = if let Some(local_abi) = abi_json {
        println!("Using local ABI file");
        local_abi
    } else {
        println!("Fetching ABI for '{}' from chain...", contract);
        let abi_response = api.get_abi(&contract).expect("Failed to fetch ABI");

        let abi_obj = abi_response
            .get("abi")
            .expect("ABI not found in response — is the contract deployed?");
        serde_json::to_string(abi_obj).unwrap()
    };

    let codec = AbiCodec::from_json(&abi_str).expect("Failed to parse ABI");
    println!(
        "ABI loaded: {} structs, {} actions, {} tables",
        codec.abi().structs.len(),
        codec.abi().actions.len(),
        codec.abi().tables.len()
    );

    // 4. Parse and encode action data
    let data_value: serde_json::Value = if data_json.is_empty() {
        serde_json::json!({})
    } else {
        serde_json::from_str(&data_json).expect("Invalid JSON in --data")
    };

    let encoded = codec
        .encode_action(&action_name, &data_value)
        .expect("Failed to encode action data");
    println!("Encoded {} bytes of action data", encoded.len());

    // 5. Build the action
    let mut action = Action::new(
        &contract,
        &action_name,
        vec![PermissionLevel::new(&actor, &permission)],
    );
    action.set_data_bytes(encoded);

    // 6. Sign and push
    match api.transact(vec![action], &private_key, 120) {
        Ok(result) => {
            println!("\nTransaction successful!");
            println!("Transaction ID: {}", result.transaction_id);
        }
        Err(e) => {
            eprintln!("\nTransaction failed: {}", e);
            std::process::exit(1);
        }
    }
}

fn print_usage() {
    eprintln!(
        r#"custom-action — Build, sign, and push a custom contract action

USAGE:
    custom-action --contract <account> --action <name> [OPTIONS]

    Values for --key, --actor, --permission, and --url are loaded from
    config.json if not provided on the command line.

REQUIRED:
    --contract <account>  Contract account to call
    --action <name>       Action name

OPTIONS:
    --config <path>       Path to config.json (auto-discovered if omitted)
    --key <WIF>           Private key in WIF format (overrides config)
    --actor <account>     Account signing the transaction (overrides config)
    --permission <name>   Permission level (overrides config, default: active)
    --data <json>         Action data as JSON (default: {{}})
    --abi-file <path>     Local ABI JSON file (skips chain fetch)
    --url <endpoint>      Chain API URL (overrides config chain_url)

EXAMPLES:
    # Call a custom action on your contract
    custom-action --contract "mycontract" --action "init"

    # With action data
    custom-action --contract "mycontract" --action "setvalue" \
      --data '{{"key": "greeting", "value": "hello world"}}'

    # Using a local ABI file
    custom-action --contract "mycontract" --action "transfer" \
      --abi-file ./mycontract.abi \
      --data '{{"from": "alice", "to": "bob", "quantity": "1.0000 WAX", "memo": ""}}'
"#
    );
}
