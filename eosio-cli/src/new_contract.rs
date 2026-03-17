use std::fs;
use std::path::Path;

pub fn create_contract_crate(name: &str, underscored: &str, crate_dir: &Path) {
    let src_dir = crate_dir.join("src");
    fs::create_dir_all(&src_dir).expect("Failed to create crate directory");

    // Cargo.toml
    let cargo_toml = format!(
r#"[package]
name = "{name}"
version = "0.1.0"
edition = "2021"

[lib]
crate-type = ["cdylib"]

[dependencies]
eosio-contract = {{ path = "../eosio-contract" }}
eosio-core = {{ path = "../eosio-core" }}
eosio-macros = {{ path = "../eosio-macros" }}
"#
    );
    fs::write(crate_dir.join("Cargo.toml"), cargo_toml).expect("Failed to write Cargo.toml");
    println!("    Created {}/Cargo.toml", name);

    // src/lib.rs
    let lib_rs = format!(
r#"//! # {name} — EOSIO/WAX Smart Contract
//!
//! Deploy account: test.pasha

#![no_std]
#![no_main]

use eosio_contract::*;

// ————————————————————————————————————————————
// Table Definitions
// ————————————————————————————————————————————

// #[derive(Pack, Unpack)]
// pub struct MyRow {{
//     pub key: u64,
//     pub value: u64,
// }}
//
// impl TableRow for MyRow {{
//     fn primary_key(&self) -> u64 {{ self.key }}
// }}

// ————————————————————————————————————————————
// Contract
// ————————————————————————————————————————————

pub struct {struct_name} {{
    receiver: Name,
    _code: Name,
    _action: Name,
}}

#[eosio_contract]
impl {struct_name} {{
    pub fn new(receiver: Name, code: Name, action: Name) -> Self {{
        Self {{ receiver, _code: code, _action: action }}
    }}

    #[eosio_action]
    pub fn hi(&self, user: Name) {{
        require_auth_name(user);
        print("Hello, ");
        print_name(&user);
        print("!\\n");
    }}
}}
"#,
        struct_name = to_pascal_case(name),
    );
    fs::write(src_dir.join("lib.rs"), lib_rs).expect("Failed to write lib.rs");
    println!("    Created {}/src/lib.rs", name);

    // ABI file
    let abi_json = format!(
r#"{{
    "____comment": "ABI for {name} contract",
    "version": "eosio::abi/1.2",
    "types": [],
    "structs": [
        {{
            "name": "hi",
            "base": "",
            "fields": [
                {{ "name": "user", "type": "name" }}
            ]
        }}
    ],
    "actions": [
        {{
            "name": "hi",
            "type": "hi",
            "ricardian_contract": ""
        }}
    ],
    "tables": [],
    "ricardian_clauses": [],
    "error_messages": [],
    "abi_extensions": [],
    "variants": [],
    "action_results": []
}}
"#
    );
    fs::write(crate_dir.join(format!("{}.abi", underscored)), abi_json)
        .expect("Failed to write ABI");
    println!("    Created {}/{}.abi", name, underscored);
}

fn to_pascal_case(s: &str) -> String {
    s.split(|c: char| c == '-' || c == '_' || c == '.')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => {
                    let upper: String = first.to_uppercase().collect();
                    upper + chars.as_str()
                }
            }
        })
        .collect()
}
