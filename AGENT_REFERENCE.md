# EOSIO/WAX Rust-to-WASM Framework — Agent Reference

> **Purpose**: Give AI coding agents enough context to write, modify, and debug smart contracts using this framework without access to the source code.

## Architecture Overview

A Rust-based framework for writing EOSIO/WAX smart contracts that compile to WASM. Contracts are `no_std`, `no_main` — no standard library, custom bump allocator, WASM MVP target.

### Crate Map

| Crate | Role |
|-------|------|
| `eosio-core` | Core types (`Name`, `Asset`, `Symbol`, etc.), serialization (`Pack`/`Unpack`), intrinsics (FFI to blockchain), tables, events |
| `eosio-macros` | Proc macros: `#[derive(Pack, Unpack, TableRow, Event)]`, `#[eosio_contract]`, `#[eosio_action]`, `#[eosio_notify]` |
| `eosio-contract` | Glue crate — re-exports `eosio_core::*` + `eosio_macros::*`, provides panic handler and WASM allocator |
| `eosio-abi` | Dynamic ABI JSON/binary codec (off-chain tooling) |
| `eosio-signer` | Transaction signing (off-chain tooling) |
| `eosio-cli` | CLI build, inspection, scaffolding, and WAX-CDT migration tool |

**Contracts only depend on**: `eosio-contract`. The facade re-exports the core
API and macros, and macro expansions resolve through it.

Phase 2 provides `wax migrate <cpp-file-or-directory> --out <new-directory>`.
Treat its output as an ABI/storage inventory and safety skeleton, never as a
behaviorally complete port: generated entry points abort until manually ported.

Phase 3 provides `wax parity <wax-cdt.abi> <rust.abi>`. Use it as the strict
interface gate after every migration change; add `--fixtures` with C++ golden
bytes and `--json` in CI. A passing parity report does not replace live
behavioral replay of state, traces, authorization, RAM payer, and failures.

---

## Contract Template

Every contract follows this exact pattern:

```rust
#![no_std]
#![no_main]

use eosio_contract::*;

// 1. Define table row structs
#[derive(Pack, Unpack, TableRow)]
pub struct MyRow {
    #[primary]
    pub id: u64,
    #[secondary]        // optional secondary index
    pub owner: Name,
    pub data: u64,
}

// 2. Define the contract struct
pub struct MyContract {
    receiver: Name,
    _code: Name,
    _action: Name,
}

impl MyContract {
    pub fn new(receiver: Name, code: Name, action: Name) -> Self {
        Self { receiver, _code: code, _action: action }
    }

    fn get_self(&self) -> Name { self.receiver }

    fn my_table(&self) -> PrimaryTable<MyRow> {
        PrimaryTable::new(self.get_self(), self.get_self(), n!("mytable"))
    }
}

// 3. Implement actions
#[eosio_contract]
impl MyContract {
    #[eosio_action]
    pub fn dosomething(&self, user: Name, value: u64) {
        require_auth_name(user);
        // ...
    }
}
```

### Cargo.toml for contracts

```toml
[package]
name = "my-contract"
version = "0.1.0"
edition = "2021"

[lib]
crate-type = ["cdylib"]

# Using local path (within the workspace):
[dependencies]
eosio-contract = { path = "../../../eosio-contract" }

# Or pulling from Nexus registry (external projects):
# [dependencies]
# eosio-contract = { version = "2.2", registry = "nexus" }
```

### Pulling crates from Nexus

The library crates are published to a private Nexus cargo registry. To use them from an external project:

1. Add to your `.cargo/config.toml`:
```toml
[registries.nexus]
index = "sparse+https://nexus.pasha.ovh/repository/cargo/"
```

2. Add credentials to `%USERPROFILE%\.cargo\credentials.toml` (or `~/.cargo/credentials.toml`):
```toml
[registries.nexus]
token = "Basic <base64 of username:password>"
```

3. Use `registry = "nexus"` in your `Cargo.toml` dependencies (see above).

### Build command

```sh
cargo build --release --target wasm32v1-none -p my-contract
# Output: target/wasm32v1-none/release/my_contract.wasm
```

---

## Core Types

### `Name` — 64-bit encoded EOSIO name
- Max 13 chars from `a-z`, `1-5`, `.`; the 13th is restricted to `.`, `1-5`, or `a-j`
- Create at compile time: `n!("myaccount")` or `Name::from_str("myaccount")`
- Create at runtime: `Name::new(raw_u64)`
- Get raw value: `name.raw()` → `u64`
- Compare: `Name` implements `PartialEq`, `Eq`, `Ord`

### `Asset` — token amount + symbol
- `Asset::new(amount_i64, symbol)` — amount in smallest unit (e.g., 10000 = "1.0000 WAX")
- `asset.amount` → `i64`
- `asset.symbol` → `Symbol`
- `asset.is_valid()` → `bool`

### `Symbol` — token symbol (precision + name)
- `Symbol::new(precision, name_str)` — e.g., `Symbol::new(4, "WAX")` for "4,WAX"
- `symbol.code_raw()` → `u64` (used as table key)
- `symbol.code()` → printable code
- `symbol.precision()` → `u8`

### `EosioString` — EOSIO-compatible variable-length string
- Serializes as varuint32 length + UTF-8 bytes
- `EosioString::new("hello")`
- `string.as_str()` → `&str`
- `string.clone()` for copies
- Implements `Pack`/`Unpack`

### `Checksum256` — SHA-256 hash (32 bytes)

### `TimePoint` — microsecond timestamp

### `PermissionLevel` — actor + permission pair
- `PermissionLevel::active(name)` → `name@active`
- `PermissionLevel::code(name)` → `name@eosio.code`

---

## Serialization

### Derive macros

```rust
#[derive(Pack)]     // Serialize to EOSIO binary (little-endian)
#[derive(Unpack)]   // Deserialize from EOSIO binary
```

- Fields are packed/unpacked in declaration order
- Supported field types: `bool`, `u8`-`u128`, `i8`-`i128`, `f32`, `f64`, `Name`, `Asset`, `Symbol`, `Checksum256`, `EosioString`, and any type implementing `Pack`/`Unpack`
- Vectors/slices use varuint32 length prefix

### Manual serialization

```rust
let mut ds = DataStream::new(256);    // Dynamic buffer; 256 is a capacity hint
value.pack(&mut ds);                   // Write
let bytes = ds.as_slice();             // Get bytes

let mut ds = DataStream::from_bytes(data);  // From bytes
let val = MyType::unpack(&mut ds);          // Read
ds.ensure_finished()?;                      // Check no trailing bytes
```

---

## Tables (On-Chain Storage)

### TableRow trait

```rust
// Auto-derive (preferred):
#[derive(Pack, Unpack, TableRow)]
pub struct MyRow {
    #[primary]           // Primary key field (default: first field)
    pub id: u64,
    #[secondary]         // Secondary index (0-based, multiple allowed)
    pub owner: Name,
    #[secondary]         // Secondary index 1
    pub category: u64,
    pub data: EosioString,
}

// Manual implementation:
impl TableRow for MyRow {
    fn primary_key(&self) -> u64 { self.id }
    fn num_secondary_indexes() -> usize { 2 }
    fn secondary_key(&self, index: usize) -> SecondaryValue {
        match index {
            0 => SecondaryValue::U64(self.owner.raw()),
            1 => SecondaryValue::U64(self.category),
            _ => SecondaryValue::U64(0),
        }
    }
}
```

Primary key field types: `u64` directly, or anything with `.raw() -> u64` (`Name`, `Symbol`).

Secondary index field types: `u64`, `u128`, `i64`, `f64`, `Name`, `Symbol`, `Checksum256`.

### PrimaryTable API

```rust
// Create table handle — (code, scope, table_name)
let table = PrimaryTable::<MyRow>::new(self.get_self(), self.get_self(), n!("mytable"));

// CRUD
table.emplace(payer, &row);                    // Insert (payer pays RAM)
table.modify(payer, &row);                     // Update (matches by primary key)
table.erase(primary_key);                      // Delete by primary key

// Query
table.find(primary_key) -> Option<MyRow>       // Lookup
table.exists(primary_key) -> bool              // Check existence
table.first() -> Option<MyRow>                 // Lowest primary key
table.lower_bound(key) -> Option<MyRow>        // First key >= key
table.upper_bound(key) -> Option<MyRow>        // First key > key

// Iteration
table.for_each(|row| { /* visit every row */ });

// Auto-increment
table.available_primary_key() -> u64           // Next safe unique ID

// Secondary index query
table.find_by_secondary(
    index_num,                                  // 0-based
    SecondaryKind::Idx64,                       // or Idx128
    &SecondaryValue::U64(owner.raw()),
) -> Option<MyRow>
```

### Scoping pattern

```rust
// Global scope — one table for the whole contract:
PrimaryTable::new(self.get_self(), self.get_self(), n!("items"))

// Per-account scope — separate table partition per user:
PrimaryTable::new(self.get_self(), owner, n!("balances"))
```

---

## Actions

### Defining actions

```rust
#[eosio_contract]
impl MyContract {
    // Action name defaults to the method name.
    #[eosio_action]
    pub fn transfer(&self, from: Name, to: Name, quantity: Asset, memo: EosioString) {
        require_auth_name(from);
        // ... business logic ...
    }
}
```

When the original C++ action name is not a Rust identifier, preserve it with
an explicit alias:

```rust
#[eosio_action("schedule.job")]
pub fn schedule_job(&self, user: Name) { /* ... */ }
```

One-field enums deriving `Pack` and `Unpack` are emitted as ABI variants and
serialize as `varuint32 index + selected value`.

The macro generates the `apply(receiver, code, action)` WASM entry point that:
- Deserializes action parameters from binary
- Dispatches to the matching method
- Only dispatches when `code == receiver` (anti-hijacking)

### Sending inline actions

```rust
InlineAction::new(n!("eosio.token"), n!("transfer"))
    .auth_self(self.get_self())       // Authorize as contract@active
    .pack_data(&from)
    .pack_data(&to)
    .pack_data(&quantity)
    .pack_data(&memo)
    .send();
```

**Requirement**: The contract account must have `eosio.code` permission linked to `active`.

---

## Notifications (Subscribing to On-Chain Actions)

When another contract calls `require_recipient(your_account)`, your contract receives a notification. Use `#[eosio_notify]` to handle it.

### Single source

```rust
#[eosio_contract]
impl MyContract {
    #[eosio_notify("eosio.token::transfer")]
    pub fn on_transfer(&self, from: Name, to: Name, quantity: Asset, memo: EosioString) {
        if to != self.get_self() { return; }  // Ignore outgoing
        // React to incoming tokens...
    }
}
```

### Multiple sources (same handler)

```rust
#[eosio_notify("eosio.token::transfer", "mytoken::transfer", "wax.token::transfer")]
pub fn on_any_transfer(&self, from: Name, to: Name, quantity: Asset, memo: EosioString) {
    // Fires for transfers from any of the listed contracts
}
```

### Security model

- Only explicitly registered `contract::action` pairs are dispatched
- Each source contract is verified by the generated code — **fake notifications are silently ignored**
- Unregistered notifications are dropped (no wildcard dispatch)
- Multiple `#[eosio_notify]` handlers can coexist on the same contract

---

## Events (Emitting On-Chain Events for Off-Chain Subscription)

Events are inline actions sent to self. They appear in transaction action traces, where off-chain indexers can filter by `(contract_account, event_name)`.

### Defining events

```rust
#[derive(Pack, Event)]
pub struct TransferLog {
    pub from: Name,
    pub to: Name,
    pub quantity: Asset,
}
// Event name defaults to "transferlog" (struct name lowercased and validated)

// Custom event name:
#[derive(Pack, Event)]
#[event_name("xferlog")]
pub struct TransferLog { ... }
```

### Emitting events

```rust
// Single event:
TransferLog { from, to, quantity }.emit();

// Manual (without derive):
emit_event(n!("transferlog"), &TransferLog { from, to, quantity });

// Multiple heterogeneous events (trait objects):
let events: &[&dyn EmitEvent] = &[
    &TransferLog { from, to, quantity },
    &BalanceUpdate { account: to, new_balance },
];
emit_events(events);

// Convenience macro:
emit_all!(
    TransferLog { from, to, quantity },
    BalanceUpdate { account: to, new_balance },
);
```

### Off-chain subscription

| Service | How to subscribe |
|---------|-----------------|
| **Hyperion** | `GET /v2/history/get_actions?account=<contract>&filter=<contract>:eventname` |
| **dfuse/Streaming** | GraphQL subscription filtering `receiver` + `action` |
| **Chronicle** | WASM filter matching `receiver` + `action` in action traces |

---

## Intrinsics (Blockchain API)

### Transactions and system context

```rust
Transaction::with_action(action)             // Build an owned transaction
transaction.send(sender_id, payer, true)     // Send/replace deferred transaction
cancel_deferred(sender_id) -> bool            // Cancel deferred transaction
transaction_action(kind, index) -> Action     // Read action from current transaction
context_free_data(index) -> Option<Vec<u8>>   // Read context-free data
sender() -> Name                              // Sender of current inline action
current_block_number() -> u32                 // Current block number
feature_activated(&digest) -> bool             // Protocol feature check
code_hash(account) -> Checksum256              // Deployed code hash
```

Deferred transactions exist for C++ behavior parity but WAX-CDT marks them
deprecated. Prefer external scheduling for new contracts.

### Authorization

```rust
require_auth_name(account)              // Abort if account didn't sign
has_auth_name(account) -> bool          // Non-failing check
require_auth2_name(account, permission) // Require specific permission
is_account_name(account) -> bool        // Check account exists
```

### Assertions

```rust
check(condition, "error message");      // Abort with message if false
```

### Printing (blockchain console, visible in block explorers)

```rust
print("hello");
print_name(&name);
print_i64(value);
print_u64(value);
print_hex(bytes);
```

### Time

```rust
now() -> u64               // Block time in microseconds since epoch
get_self() -> Name         // Contract account (receiver)
```

### Notifications

```rust
unsafe { require_recipient(account.0); }  // Notify another account
```

---

## Common Patterns

### Payment receiver

```rust
#[eosio_contract]
impl PaymentReceiver {
    #[eosio_notify("eosio.token::transfer")]
    pub fn on_deposit(&self, from: Name, to: Name, quantity: Asset, memo: EosioString) {
        if to != self.get_self() { return; }
        check(quantity.amount > 0, "must send positive amount");

        // Record the deposit
        let table = PrimaryTable::<Deposit>::new(self.get_self(), self.get_self(), n!("deposits"));
        table.emplace(self.get_self(), &Deposit {
            id: table.available_primary_key(),
            depositor: from,
            amount: quantity,
        });

        DepositEvent { from, quantity }.emit();
    }
}
```

### Token transfer (inline action)

```rust
fn send_tokens(&self, from: Name, to: Name, quantity: Asset, memo: EosioString) {
    InlineAction::new(n!("eosio.token"), n!("transfer"))
        .auth_self(self.get_self())
        .pack_data(&from)
        .pack_data(&to)
        .pack_data(&quantity)
        .pack_data(&memo)
        .send();
}
```

### Scoped per-user balance

```rust
fn add_balance(&self, owner: Name, value: Asset, payer: Name) {
    let table = PrimaryTable::<Account>::new(self.get_self(), owner, n!("accounts"));
    match table.find(value.symbol.code_raw()) {
        Some(mut row) => {
            row.balance.amount += value.amount;
            table.modify(self.get_self(), &row);
        }
        None => {
            table.emplace(payer, &Account { balance: value });
        }
    }
}
```

---

## Rules & Constraints

1. **Action names**: EOSIO names are at most 13 characters; the 13th is limited to `.`, `1-5`, or `a-j`
2. **Row size**: dynamically allocated and bounded by chain resources
3. **Action data**: dynamically allocated; no framework-specific 1024-byte cap
4. **DataStream buffer**: dynamically sized; constructor capacity is only a hint
5. **Heap**: bump allocator with no `free()`; growth is bounded by the chain's WASM memory limit
6. **No `std`**: all contract code is `#![no_std]`; framework wire types may use the `alloc` crate
7. **Strings**: use `EosioString` (serializable) or `&str` (temporary)
8. **RAM payer**: every `emplace` requires a `payer: Name` who pays for storage
9. **Auth**: always `require_auth_name()` before mutating state for that account
10. **Inline actions**: contract must have `eosio.code` permission linked to `active`
11. **File size**: keep files under 300 lines; split into modules if needed
