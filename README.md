# Rust to WASM — EOSIO & WAX Smart Contracts

Write **EOSIO** and **WAX** smart contracts in Rust, compiled to WebAssembly.

Version 2.3 Phase 3 adds an automated WAX-CDT parity gate. `wax parity`
semantically compares the legacy and Rust ABIs, replays binary fixtures through
both, verifies external golden bytes, and emits text or JSON diagnostics. It
builds on the safe Phase 2 `wax migrate` workflow. See the
[Phase 3 parity guide](PHASE3_PARITY.md), [Phase 2 migration guide](PHASE2_MIGRATION.md),
[Phase 1 compatibility guide](PHASE1_COMPATIBILITY.md), and
[Phase 0 migration guide](MIGRATING_V1_TO_V2.md).

## Project Structure

```
rust-to-wasm/
├── eosio-core/          # Core types: Name, Asset, Symbol, serialization, DB intrinsics
├── eosio-macros/        # Proc macros: #[derive(Pack, Unpack, TableRow)], #[eosio_contract]
├── eosio-contract/      # Facade crate — one dependency to rule them all
├── eosio-cli/           # CLI tool (wax) — build, deploy, inspect, scaffold contracts
├── examples/
│   ├── example-token/   # Full eosio.token-style contract
│   ├── example-hello/   # Minimal hello-world with table storage
│   └── example-nft/     # Simple NFT contract (collections, mint, transfer, burn)
├── build.ps1            # Windows build script
├── build.sh             # Linux/macOS build script
└── README.md
```

## Prerequisites

1. **Rust** (stable) — [Install](https://rustup.rs)
2. **wasm32v1-none target** — WebAssembly MVP with no OS, installed automatically via `rust-toolchain.toml`, or manually:
   ```
    rustup target add wasm32v1-none
   ```
3. **(Optional)** [binaryen](https://github.com/WebAssembly/binaryen) for `wasm-opt` / `wasm-strip` to reduce WASM size.

## Install the CLI

Install the `wax` command globally so you can run it from anywhere:

```powershell
cargo install --path eosio-cli
```

This places `wax.exe` in `~/.cargo/bin/` (which is on your PATH after installing Rust).

Verify:
```powershell
wax help
```

## Migrate a WAX-CDT C++ contract

```powershell
wax migrate .\legacy-contract --out .\legacy-contract-rust `
  --framework-path ..\eosio-contract
```

The command scans C++ headers and sources for contract actions, notifications,
tables, indexes, ABI types, and runtime calls. It creates a Rust crate plus
`MIGRATION_REPORT.md` without overwriting existing output. Generated entry
points intentionally abort until their C++ behavior is ported and reviewed.

## Validate WAX-CDT parity

```powershell
wax parity .\legacy.wax-cdt.abi .\legacy-rust.abi `
  --fixtures .\parity-fixtures.json `
  --json .\parity-report.json
```

The command normalizes typedefs and inherited structs, then checks actions,
tables, variants, results, metadata, and fixture bytes. It exits nonzero on ABI
drift, making it suitable for CI. Add `expected_hex` to fixtures captured from
the C++ contract for an independent serialization golden.

## Quick Start

### 1. Build the example token contract

```powershell
# Windows
.\build.ps1 example-token

# Linux / macOS
./build.sh example-token
```

Output: `target/wasm32v1-none/release/example_token.wasm`

### 2. Deploy to WAX / EOSIO

```bash
cleos set contract myaccount ./target/wasm32v1-none/release/ example_token.wasm example_token.abi
```

## Writing Your Own Contract

### 1. Create a new crate in the workspace

Add to `Cargo.toml`:
```toml
[workspace]
members = ["eosio-core", "eosio-macros", "eosio-contract", "my-contract"]
```

Create `my-contract/Cargo.toml`:
```toml
[package]
name = "my-contract"
version = "0.1.0"
edition = "2021"

[lib]
crate-type = ["cdylib"]

[dependencies]
eosio-contract = { path = "../eosio-contract" }

[profile.release]
opt-level = "z"
lto = true
codegen-units = 1
strip = true
```

### 2. Write your contract

```rust
#![no_std]
#![no_main]

use eosio_contract::*;

// Define table rows
#[derive(Pack, Unpack)]
pub struct Greeting {
    pub user: Name,
    pub message_id: u64,
}

impl TableRow for Greeting {
    fn primary_key(&self) -> u64 {
        self.user.raw()
    }
}

// Define the contract
pub struct HelloContract {
    receiver: Name,
    code: Name,
    action: Name,
}

#[eosio_contract]
impl HelloContract {
    pub fn new(receiver: Name, code: Name, action: Name) -> Self {
        Self { receiver, code, action }
    }

    #[eosio_action]
    pub fn greet(&self, user: Name) {
        require_auth_name(user);
        print("Hello, ");
        print_name(&user);
        print("!\n");
    }

    #[eosio_action]
    pub fn store(&self, user: Name, message_id: u64) {
        require_auth_name(user);
        let table = PrimaryTable::<Greeting>::new(self.receiver, self.receiver, n!("greetings"));
        let row = Greeting { user, message_id };

        if table.exists(user.raw()) {
            table.modify(user, &row);
        } else {
            table.emplace(user, &row);
        }
    }
}
```

### 3. Build

```powershell
.\build.ps1 my-contract
```

## API Reference

### Core Types

| Type | Description |
|------|-------------|
| `Name` | 64-bit EOSIO name (up to 13 chars; restricted 13th character) |
| `Symbol` | Token symbol with precision (e.g., `4,WAX`) |
| `Asset` | Amount + Symbol (e.g., `1.0000 WAX`) |
| `Checksum256` | SHA-256 hash |
| `TimePoint` | Microsecond timestamp |
| `PermissionLevel` | Actor + permission pair |

### Macros

| Macro | Description |
|-------|-------------|
| `n!("name")` | Compile-time EOSIO name literal |
| `sym!(4, "WAX")` | Compile-time symbol literal |
| `#[derive(Pack)]` | Auto-implement EOSIO binary serialization |
| `#[derive(Unpack)]` | Auto-implement EOSIO binary deserialization |
| `#[derive(TableRow)]` | Auto-implement primary key for DB table rows |
| `#[eosio_contract]` | Generate the `apply()` WASM entry point |
| `#[eosio_action]` | Mark a method as a dispatchable action |
| `#[eosio_action("chain.name")]` | Give a Rust method an explicit on-chain action name |

### Database (Multi-Index Tables)

```rust
let table = PrimaryTable::<MyRow>::new(code, scope, n!("tablename"));

table.emplace(payer, &row);        // Insert
table.find(primary_key);           // Find by PK → Option<T>
table.modify(payer, &row);         // Update
table.erase(primary_key);          // Delete
table.exists(primary_key);         // Check existence
table.lower_bound(primary_key);    // Lower bound search
```

### Helper Functions

```rust
require_auth_name(account);     // Require authorization
check(condition, "error msg");  // Assert with message
get_self();                     // Get the contract's own Name
sender();                       // Sender of the current inline action
current_block_number();         // Current block number
feature_activated(&digest);     // Protocol feature status
code_hash(account);             // Deployed code hash
now();                          // Current block time (µs)
print("hello");                 // Print to console
print_name(&name);              // Print a Name to console
print_i64(42);                  // Print signed integer
print_u64(42);                  // Print unsigned integer
```

### Deferred transactions

```rust
let action = Action::from_value(
    get_self(),
    n!("runjob"),
    alloc::vec![PermissionLevel::active(get_self())],
    &(user, payload),
);
let mut transaction = Transaction::with_action(action);
transaction.header.delay_sec = VarUint32(30);
transaction.send(sender_id, user, true);
```

WAX-CDT exposes deferred transactions but marks them deprecated; prefer an
external scheduler for new designs. The API is included so existing contracts
can be ported without changing behavior.

## WAX-Specific Notes

- WAX uses the same EOSIO runtime — all contracts compile identically.
- The native WAX token symbol is `Symbol::new(8, "WAX")`.
- Deploy via WAX Cloud Wallet, Anchor, or `cleos` pointed at a WAX API endpoint.
- For WAX-specific features (e.g., AtomicAssets), extend with additional table definitions for the AtomicAssets contract ABIs.

## Architecture

```
┌─────────────────────────────────────────────┐
│  Your Contract (my-contract)                │
│  #![no_std] + #![no_main]                   │
│  Uses: eosio_contract::*                    │
├─────────────────────────────────────────────┤
│  eosio-contract (facade)                    │
│  Re-exports everything + panic handler      │
├─────────────────┬───────────────────────────┤
│  eosio-core     │  eosio-macros             │
│  Types, FFI,    │  #[derive(Pack/Unpack)]   │
│  Serialization, │  #[eosio_contract]        │
│  DB, Print      │  #[eosio_action]          │
├─────────────────┴───────────────────────────┤
│  EOSIO WASM Runtime (blockchain host)       │
│  Intrinsics: db_*, print*, action*, crypto* │
└─────────────────────────────────────────────┘
```

## License

MIT
