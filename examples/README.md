# Examples — EOSIO/WAX Rust Smart Contracts

Five example contracts demonstrating how to build EOSIO/WAX smart contracts in Rust.

| Example | Description | Actions | Tables |
|---------|-------------|---------|--------|
| **example-hello** | Minimal hello-world with counter | `hi`, `clear` | `greetings` |
| **example-token** | Full eosio.token-style fungible token | `create`, `issue`, `transfer`, `retire`, `open`, `close` | `accounts`, `stat` |
| **example-nft** | Simple NFT (collections, minting, transfers) | `createcol`, `mint`, `transfer`, `burn` | `config`, `collections`, `assets` |
| **example-events** | Typed event emission | event actions | `config`, `logs` |
| **example-deferred** | Deferred calls, action aliases, ABI variants and `onerror` | `schedule.job`, `canceljob`, `runjob` | â€” |

---

## Building a Contract

### Install the CLI (one time)

```powershell
cargo install --path eosio-cli
```

### Build

```powershell
wax build example-hello
```

This produces **both** files in `target/wasm32v1-none/release/`:
- `example_hello.wasm` — the contract binary
- `example_hello.abi` — the ABI (copied from the crate directory)

### Deploy

```bash
wax deploy example-hello --account test.pasha
```

Or manually with cleos:
```bash
cleos -u https://testnet.waxsweden.org set contract test.pasha \
    ./target/wasm32v1-none/release/ \
    example_hello.wasm example_hello.abi
```

### Validate a migrated WAX-CDT contract

The `migration/parity` directory contains a reference WAX-CDT ABI and reusable
binary fixtures. Compare it with the ABI generated from the Rust skeleton:

```powershell
wax parity migration/parity/legacy-token.wax-cdt.abi `
  migration/generated-legacy-token/legacytoken_migration.abi `
  --fixtures migration/parity/legacy-token.fixtures.json
```

The command must report `EXACT` before the interface portion of a migration is
complete. Behavioral replay against C++ and Rust deployments is still required.

---

## Writing a Contract

Every contract follows the same pattern: **one dependency**, a contract struct, and action methods.

### 1. Create a new crate

```powershell
wax new my-contract
```

Or manually create `my-contract/Cargo.toml`:

```toml
[package]
name = "my-contract"
version = "0.1.0"
edition = "2021"

[lib]
crate-type = ["cdylib"]

[dependencies]
eosio-contract = { path = "../eosio-contract" }
```

Add the crate to the workspace `Cargo.toml` members list.

### 2. Contract skeleton

```rust
#![no_std]
#![no_main]

use eosio_contract::*;

pub struct MyContract {
    receiver: Name,
    _code: Name,
    _action: Name,
}

#[eosio_contract]
impl MyContract {
    pub fn new(receiver: Name, code: Name, action: Name) -> Self {
        Self { receiver, _code: code, _action: action }
    }

    #[eosio_action]
    pub fn hi(&self, user: Name) {
        require_auth_name(user);
        print("Hello, ");
        print_name(&user);
        print("!\n");
    }
}
```

**Required pieces:**
- `#![no_std]` and `#![no_main]` — EOSIO WASM has no OS
- `#[eosio_contract]` on the `impl` block — generates the `apply()` entry point
- `pub fn new(receiver, code, action)` — constructor called by the dispatcher
- `#[eosio_action]` on each public method — registers it as a callable action

---

## Creating Actions

Mark any method with `#[eosio_action]`:

```rust
#[eosio_action]
pub fn transfer(&self, from: Name, to: Name, quantity: Asset, memo: Name) {
    require_auth_name(from);
    // ... logic
}
```

**Rules:**
- The method must take `&self` as the first parameter
- All other parameters are automatically deserialized from the action data
- The action name defaults to the method name; use `#[eosio_action("chain.name")]` when Rust identifier rules differ
- Use `require_auth_name(account)` to check authorization

### Type mapping (Rust ↔ EOSIO ABI)

| Rust type | ABI type | Description |
|-----------|----------|-------------|
| `Name` | `name` | EOSIO name (up to 13 characters, with a restricted 13th) |
| `Asset` | `asset` | Amount + symbol (e.g. `"1.0000 WAX"`) |
| `Symbol` | `symbol` | Token symbol + precision |
| `u64` | `uint64` | Unsigned 64-bit integer |
| `u32` | `uint32` | Unsigned 32-bit integer |
| `u8` | `uint8` | Unsigned byte |
| `i64` | `int64` | Signed 64-bit integer |
| `bool` | `bool` | Boolean |

### Name literals

Use the `n!()` macro to create compile-time `Name` values:

```rust
let token = n!("eosio.token");
let table = n!("accounts");
```

### Authorization

```rust
require_auth_name(user);           // Require specific account's auth
// For contract-level auth:
require_auth_name(self.receiver);  // Require the contract's own auth
```

### Notifications

```rust
unsafe {
    require_recipient(from.0);     // Notify an account
    require_recipient(to.0);
}
```

---

## Creating Tables

Tables store persistent data on-chain. Three steps:

### 1. Define the row struct

```rust
#[derive(Pack, Unpack)]
pub struct Balance {
    pub owner: Name,
    pub amount: u64,
}
```

`#[derive(Pack, Unpack)]` auto-generates EOSIO binary serialization for all fields.

### 2. Implement `TableRow`

```rust
impl TableRow for Balance {
    fn primary_key(&self) -> u64 {
        self.owner.raw()  // Name → u64
    }
}
```

The primary key must be `u64`. For `Name` fields, call `.raw()`. For `u64` fields, return directly.

### 3. Use `PrimaryTable<T>` for CRUD operations

```rust
// Open the table (code, scope, table_name)
let table = PrimaryTable::<Balance>::new(
    self.receiver,   // code — the contract account
    self.receiver,   // scope — partition key (often receiver or a user)
    n!("balances"),  // table name
);

// CREATE — store a new row (payer pays for RAM)
let row = Balance { owner: user, amount: 100 };
table.emplace(user, &row);

// READ — find by primary key
if let Some(row) = table.find(user.raw()) {
    print_u64(row.amount);
}

// UPDATE — modify an existing row
if let Some(mut row) = table.find(user.raw()) {
    row.amount += 50;
    table.modify(user, &row);
}

// DELETE — erase by primary key
table.erase(user.raw());

// EXISTS — check without loading
if table.exists(user.raw()) {
    // ...
}
```

### Table scoping

The **scope** parameter partitions the table. Common patterns:
- `self.receiver` — one global table for the whole contract
- `user` — per-user table (like `assets` scoped by owner in the NFT example)
- `symbol.raw()` — per-token table (like `stat` in the token example)

---

## Creating the ABI File

Each contract needs a `.abi` JSON file that describes its actions and tables for the blockchain. Place it in the crate root as `<crate_name>.abi`.

```json
{
    "version": "eosio::abi/1.2",
    "types": [],
    "structs": [
        {
            "name": "hi",
            "base": "",
            "fields": [
                { "name": "user", "type": "name" }
            ]
        }
    ],
    "actions": [
        { "name": "hi", "type": "hi", "ricardian_contract": "" }
    ],
    "tables": [
        {
            "name": "balances",
            "type": "balance",
            "index_type": "i64",
            "key_names": ["owner"],
            "key_types": ["name"]
        }
    ],
    "ricardian_clauses": [],
    "error_messages": [],
    "abi_extensions": [],
    "variants": []
}
```

**Rules:**
- Each action gets a struct in `"structs"` with matching field names/types
- Each table gets an entry in `"tables"` with `index_type: "i64"`
- The struct field types use ABI type names (see type mapping above)
- `wax build` automatically copies the ABI to the release output directory

---

## Inspecting a Built Contract

```powershell
wax inspect example-token
```

Output:
```
==> WASM Inspection: target/wasm32v1-none/release/example_token.wasm
    File size: 6074 bytes (5.9 KiB)
    Magic:    valid (\0asm)
    Version:  1 (MVP)
    Sections: 11 (includes custom sections)
    MVP:      COMPLIANT (safe for EOSIO/WAX)
    ABI:      target/wasm32v1-none/release/example_token.abi (1234 bytes)
    Actions:  create, issue, transfer, retire, open, close
    Tables:   accounts, stat
```
