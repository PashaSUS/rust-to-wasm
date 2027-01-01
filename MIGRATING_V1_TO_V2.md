# Migrating framework 1.x contracts to 2.0 (Phase 0)

Version 2.0 is a wire-compatibility release. It deliberately breaks behavior
that could not interoperate 1:1 with WAX-CDT.

## Required source changes

- `TimePoint` now wraps `i64`, matching CDT `time_point`.
- `EosioString` is dynamically sized and no longer silently truncates at 256
  bytes. Token contracts should enforce eosio.token's 256-byte memo policy at
  the action level, as the example does.
- `read_action()` and `read_current_transaction()` now return `Vec<u8>`.
- Use `Bytes`, `VarUint32`, and `VarInt32` for ABI `bytes`, `varuint32`, and
  `varint32` fields.
- WebAuthn public keys and signatures are structured variants. Replace the old
  opaque `len/body` constructors with the named CDT fields.
- Fixed Rust arrays generate ABI `T[N]`; they are not ABI `bytes`.
- Non-unit action returns are now serialized through
  `set_action_return_value`, matching generated `action_results`.

## Secondary-index storage migration

Framework 1.x used `primary_table + index + 1` for physical secondary table
names. CDT uses the primary table's low nibble and indexes `0..15`. New writes
therefore cannot safely mix with old writes.

Add a temporary, contract-authorized batched action after the new WASM is
deployed, before normal writes resume:

```rust
#[eosio_action]
pub fn migrateidx(&self, start: u64, limit: u32) -> u64 {
    require_auth_name(self.get_self());
    self.my_table()
        .migrate_legacy_secondary_indexes_batch(self.get_self(), start, limit as usize)
        .unwrap_or(0) // zero means complete
}
```

Start with `start = 0` and feed each nonzero return value into the next action.
For each primary row, the helper snapshots its secondary keys, removes all of
that row's legacy entries, and only then creates its CDT entries. This ordering
matters because legacy index 0 overlaps CDT index 1. Test the migration against
a copied state first. Small tables may use the one-shot
`migrate_legacy_secondary_indexes()` helper. `legacy_secondary_index()` remains
available for read-only transition tooling.

CDT-compatible indexed table names must be at most 12 characters and may have
at most 16 secondary indexes; version 2 enforces both rules.

## `Checksum256` secondary keys

CDT stores a 256-bit key as two big-endian 128-bit words. Releases up to
`f71a764` stored the raw bytes, so lookups by hash did not match C++ contracts
or RPC queries. Rows written by those releases must be erased with the old
contract and stored again with the new one. Other key types are not affected.

## eosio.token-style tables

The canonical `stat` table is scoped by `symbol.code().raw()`, not by the token
contract account. See `examples/contracts/example-token` for the compatible
scope, `same_payer` updates, precision checks, inline `issue -> transfer`, RAM
payer selection, and memo validation.
