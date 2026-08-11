# Phase 1 WAX-CDT compatibility (framework 2.1)

Phase 1 builds on the Phase 0 wire/storage fixes. Its goal is to let contracts
using CDT actions, transactions, deferred execution, authorization inspection,
and ABI variants move to Rust without redesigning their external behavior.

The implementation follows the WAX-CDT 4.1 `action.hpp`, `transaction.hpp`,
`permission.hpp`, and `system.hpp` layouts and intrinsic signatures.

## C++ to Rust mapping

| WAX-CDT C++ | Rust 2.1 |
|---|---|
| `eosio::action` | `Action` |
| `action.send()` | `action.send()` |
| `action.send_context_free()` | `action.send_context_free()` |
| `eosio::transaction_header` | `TransactionHeader` |
| `eosio::transaction` | `Transaction` |
| `transaction.send(id, payer, replace)` | `transaction.send(id, payer, replace)` |
| `eosio::cancel_deferred(id)` | `cancel_deferred(id)` |
| `eosio::onerror` | `OnError` |
| `eosio::get_action(type, index)` | `transaction_action(type, index)` |
| `eosio::get_context_free_data(...)` | `context_free_data(index)` |
| `eosio::check_transaction_authorization(...)` | `check_transaction_authorization(...)` |
| `eosio::check_permission_authorization(...)` | `check_permission_authorization(...)` |
| `eosio::get_permission_last_used(...)` | `permission_last_used(...)` |
| `eosio::get_account_creation_time(...)` | `account_creation_time(...)` |
| `eosio::get_sender()` | `sender()` |
| `eosio::current_block_number()` | `current_block_number()` |
| `eosio::is_feature_activated(...)` | `feature_activated(...)` |
| `eosio::get_code_hash(...)` | `code_hash_result(...)` / `code_hash(...)` |

`active_producers()` now returns `Vec<Name>` and queries the required host
buffer size. It no longer assumes exactly 21 producers.

## Owned actions and deferred transactions

`Action` now owns its authorization and data vectors and implements both
`Pack` and `Unpack`. It can therefore be retrieved from the current transaction
or embedded in another transaction.

```rust
let action = Action::from_value(
    self.get_self(),
    n!("runjob"),
    alloc::vec![PermissionLevel::active(self.get_self())],
    &(user, payload),
);

let mut transaction = Transaction::with_action(action);
transaction.header.delay_sec = VarUint32(30);
transaction.send(sender_id, user, true);
```

The sending contract must have the appropriate `eosio.code` authority. WAX-CDT
4.1 exposes deferred transactions but documents them as deprecated and does
not guarantee execution. Keep them only where behavioral compatibility with an
existing contract requires them; use an external scheduler for new designs.

## Action aliases

Rust identifiers cannot contain dots and cannot start with a digit. Preserve a
C++ contract's existing on-chain action name with an alias:

```rust
#[eosio_action("schedule.job")]
pub fn schedule_job(&self, payer: Name) {
    // ...
}
```

The dispatcher and generated ABI both use `schedule.job`; the ABI struct type
remains `schedule_job`. Names are validated at compile time, duplicate aliases
are rejected, and invalid names are no longer silently truncated.

## ABI variants

One-field Rust enum alternatives map to CDT ABI variants. The wire format is a
`varuint32` alternative index followed by the selected value.

```rust
#[derive(Clone, Pack, Unpack)]
pub enum Payload {
    Number(u64),
    Message(EosioString),
}
```

`wax build` emits the matching ABI `variants` definition. Tuple structs are
also supported by `Pack` and `Unpack`, and fixed arrays can now contain
non-`Copy` ABI values such as strings.

## Dependency simplification

Contracts now need only the facade crate:

```toml
[dependencies]
eosio-contract = { version = "2.1", registry = "nexus" }
```

Macro expansions resolve through `eosio-contract`, which re-exports the core
types and procedural macros. Remove direct `eosio-core` and `eosio-macros`
dependencies unless contract code intentionally uses those crates directly.

## Remaining later-phase surface

Phase 1 does not yet cover privileged producer/system setters, the newer
crypto-extension and BLS intrinsic families, native CDT tester parity, or a
source-to-source C++ migration tool. Those are separate, higher-risk surfaces
and should be added with chain-specific integration tests.

Framework 2.2 Phase 2 subsequently adds the privileged/crypto/BLS wrappers and
the safe `wax migrate` inventory/skeleton workflow. Native CDT tester parity and
live chain differential testing remain external validation work; see
`PHASE2_MIGRATION.md`.

See `examples/contracts/example-deferred` for a buildable reference containing
an action alias, ABI variant, deferred send/cancel, action return value, and
`eosio::onerror` decoding.
