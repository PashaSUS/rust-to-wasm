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
//! ## Usage
//!
//! ```sh
//! cargo run -p custom-action -- \
//!   --key "5K..." \
//!   --contract "mycontract" \
//!   --action "dosomething" \
//!   --actor "myaccount" \
//!   --data '{"param1": "value1", "param2": 42}' \
//!   --url "https://testnet.waxsweden.org"
//! ```

use eosio_abi::AbiCodec;
use eosio_signer::{Action, ChainApi, PermissionLevel, PrivateKey};

fn main() {
    let args: Vec<String> = std::env::args().collect();

    let mut key_wif = String::new();
    let mut contract = String::new();
    let mut action_name = String::new();
    let mut actor = String::new();
    let mut data_json = String::new();
    let mut url = "https://testnet.waxsweden.org".to_string();
    let mut abi_json: Option<String> = None;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--key" => { i += 1; key_wif = args[i].clone(); }
            "--contract" => { i += 1; contract = args[i].clone(); }
            "--action" => { i += 1; action_name = args[i].clone(); }
            "--actor" => { i += 1; actor = args[i].clone(); }
            "--data" => { i += 1; data_json = args[i].clone(); }
            "--url" => { i += 1; url = args[i].clone(); }
            "--abi-file" => {
                i += 1;
                let contents = std::fs::read_to_string(&args[i])
                    .expect("Failed to read ABI file");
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

    if key_wif.is_empty() || contract.is_empty() || action_name.is_empty() || actor.is_empty() {
        print_usage();
        std::process::exit(1);
    }

    // 1. Import private key
    let private_key = PrivateKey::from_wif(&key_wif).expect("Invalid WIF private key");
    println!("Public key: {}", private_key.public_key().to_legacy_string());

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
    println!("ABI loaded: {} structs, {} actions, {} tables",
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

    let encoded = codec.encode_action(&action_name, &data_value)
        .expect("Failed to encode action data");
    println!("Encoded {} bytes of action data", encoded.len());

    // 5. Build the action
    let mut action = Action::new(
        &contract,
        &action_name,
        vec![PermissionLevel::active(&actor)],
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
    custom-action --key <WIF> --contract <account> --action <name> --actor <account> [OPTIONS]

REQUIRED:
    --key <WIF>           Private key in WIF format (5K...)
    --contract <account>  Contract account to call
    --action <name>       Action name
    --actor <account>     Account signing the transaction

OPTIONS:
    --data <json>         Action data as JSON (default: {{}})
    --abi-file <path>     Local ABI JSON file (skips chain fetch)
    --url <endpoint>      Chain API URL (default: https://testnet.waxsweden.org)

EXAMPLES:
    # Call a custom action on your contract
    custom-action --key "5K..." --contract "mycontract" --action "init" --actor "myaccount"

    # With action data
    custom-action --key "5K..." --contract "mycontract" --action "setvalue" \
      --actor "myaccount" --data '{{"key": "greeting", "value": "hello world"}}'

    # Using a local ABI file
    custom-action --key "5K..." --contract "mycontract" --action "transfer" \
      --actor "myaccount" --abi-file ./mycontract.abi \
      --data '{{"from": "alice", "to": "bob", "quantity": "1.0000 WAX", "memo": ""}}'
"#);
}
