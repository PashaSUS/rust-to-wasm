# Phase 2 WAX-CDT migration (framework 2.2)

Phase 2 turns the Phase 0 wire/storage compatibility and Phase 1 contract API
surface into a repeatable C++ migration workflow. It does not claim that C++
behavior can be translated mechanically. Instead, `wax migrate` preserves the
discoverable ABI and storage shape, generates a compiling Rust safety skeleton,
and produces a review report for everything that still needs semantic work.

## Command

```text
wax migrate <cpp-file-or-directory> \
  [--out <new-directory>] \
  [--contract <on-chain-name>] \
  [--framework-path <path-to-eosio-contract>]
```

The input may be a single `.h`, `.hpp`, `.hh`, `.cc`, `.cpp`, or `.cxx` file,
or a directory containing those files. The output directory must not exist;
the migrator never overwrites an existing migration.

It emits:

- `Cargo.toml` with the single `eosio-contract` facade dependency;
- `src/lib.rs` containing the discovered contract, entry points, and table rows;
- `MIGRATION_REPORT.md` with API mappings, ambiguous types, parser warnings,
  and the parity checklist.

The generated manifest contains an empty `[workspace]` so it can be checked
even when emitted under another Cargo workspace. Remove that section before
adding the migrated crate to the parent workspace's `members` list.

Every generated action and notification calls `check(false, "TODO ...")`.
This makes the output buildable and inspectable without creating a contract
that can silently execute incomplete business logic.

## Source constructs recognized

| WAX-CDT C++ construct | Generated Rust |
|---|---|
| `CONTRACT` or `[[eosio::contract]]` | contract struct + `#[eosio_contract]` |
| `ACTION` or `[[eosio::action]]` | `#[eosio_action]` method |
| `[[eosio::on_notify("code::action")]]` | `#[eosio_notify("code::action")]` |
| `EOSIO_DISPATCH` | missing action inventory fallback |
| plain `struct` action payloads | derived `Pack`/`Unpack` Rust structs |
| `TABLE` or `[[eosio::table]]` | `Pack`/`Unpack` row + `TableRow` |
| `primary_key()` | direct field key where safely inferable; otherwise TODO |
| `multi_index` + `indexed_by`/`const_mem_fun` | table name and ordered secondary accessors |

The parser understands nested templates and balanced parentheses/braces; it is
not a C++ compiler. Preprocessor-generated declarations, inheritance-heavy data
models, custom serializers, macro metaprogramming, and accessor expressions that
do not resolve to one row field remain explicit TODOs.

## Direct ABI type mappings

Primitive integers/floats, `name`, `asset`, `symbol`, `symbol_code`, extended
asset/symbol, checksums, keys/signatures, all CDT time types, `string`,
`unsigned_int`, `signed_int`, `vector<T>`, `optional<T>`, `array<T, N>`,
`binary_extension<T>`, and `pair<A, B>` map recursively to their Rust wire
equivalents. CDT's special `vector<char>` maps to ABI `Bytes`, while
`vector<uint8_t>` remains `Vec<u8>` / ABI `uint8[]`.

Discovered plain C++ structs can be used recursively by action parameters and
other structs. Their declaration field order is generated, but any
`EOSLIB_SERIALIZE` list or custom stream operator must still be verified.

An unknown or unsafe type maps to `Bytes` so the generated Rust remains valid,
but the report marks it as a wire-compatibility blocker. `Bytes` is a placeholder
in that case, not a claim of ABI equivalence.

## Runtime surface added in 2.2

The facade now also exports the remaining WAX-CDT 4.1 extension families most
likely to appear in larger contracts:

- privileged account/resource calls and feature preactivation;
- packed blockchain-parameter and producer-schedule calls;
- SHA3/Keccak, alt_bn128, modular exponentiation, BLAKE2 F, and raw K1 recovery;
- fixed-size BLS12-381 field, group, weighted-sum, mapping, and pairing calls.

Crypto-extension, BLS, privileged, and deferred imports depend on chain support
or protocol-feature activation. Their presence in the Rust API does not make
them portable to a node that does not expose the corresponding host function.

## What “1:1” requires after generation

1. Compare the generated ABI against the deployed C++ ABI, including action
   aliases, field order, option/extension suffixes, table names, and variants.
2. Port each body with the same authorization, recipient, RAM-payer, inline or
   deferred action, return-value, failure-message, and event behavior.
3. Recreate every table's exact code/scope expression, primary-key expression,
   and secondary-index order. Storage compatibility depends on all three.
4. Differentially replay successful and failing transaction fixtures against
   C++ and Rust builds, then compare table bytes, action traces, console output,
   return values, and errors.
5. Build with `wax build` and require `wax inspect` to report MVP compliance.

The checked-in fixture at `examples/migration/legacy-token` and its generated
Rust skeleton at `examples/migration/generated-legacy-token` demonstrate the
workflow without pretending the action bodies have already been migrated.

Framework 2.3 automates checklist item 1 and the binary portion of item 4 with
`wax parity`; see [`PHASE3_PARITY.md`](PHASE3_PARITY.md). Live behavioral and
state replay remains required after that local gate passes.

## WAX-CDT 4.1 reference surface

- [`privileged.hpp`](https://github.com/worldwide-asset-exchange/wax-cdt/blob/release/4.1/libraries/eosiolib/contracts/eosio/privileged.hpp)
- [`crypto_ext.hpp`](https://github.com/worldwide-asset-exchange/wax-cdt/blob/release/4.1/libraries/eosiolib/core/eosio/crypto_ext.hpp)
- [`crypto_bls_ext.hpp`](https://github.com/worldwide-asset-exchange/wax-cdt/blob/release/4.1/libraries/eosiolib/core/eosio/crypto_bls_ext.hpp)
- [`multi_index.hpp`](https://github.com/worldwide-asset-exchange/wax-cdt/blob/release/4.1/libraries/eosiolib/contracts/eosio/multi_index.hpp)
