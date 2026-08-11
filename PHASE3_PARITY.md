# Phase 3 WAX-CDT parity validation (framework 2.3)

Phase 3 turns the ABI comparison and binary replay steps from the Phase 2
migration checklist into a deterministic local gate. It compares a reference
WAX-CDT ABI with the ABI generated from the migrated Rust contract, then can
encode the same JSON fixtures through both ABIs and compare the resulting
bytes with an independently captured golden value.

This gate proves interface and serialization parity. It does not prove that
the two action bodies have the same authorization, state transitions, inline
actions, notifications, console output, return values, or failure behavior.

## Command

```text
wax parity <wax-cdt.abi> <rust.abi> \
  [--fixtures <cases.json>] \
  [--json <report.json>] \
  [--allow-additive]
```

The default policy is strict: any breaking, warning, or additive diagnostic
exits with status 2. `--allow-additive` permits candidate-only ABI entries but
continues to reject removals, wire changes, and metadata drift. Invalid input
or an I/O failure exits with status 1; an accepted report exits with status 0.

The report exposes three separate decisions:

- `exact`: no semantic or metadata diagnostics;
- `wire_compatible`: no action, table, variant, result, or binary fixture has
  a breaking wire difference;
- `accepted`: the selected strict/additive policy passed.

`--json` writes the same result as a stable, versioned JSON document suitable
for CI artifacts and migration dashboards.

## Semantic comparison

The comparator is independent of JSON array ordering for named ABI entries.
It resolves typedef chains and legacy name aliases, flattens struct
inheritance, and recursively preserves all wire-relevant structure:

- field names, declaration order, and nested struct layout;
- dynamic arrays, fixed arrays, optional (`?`), and binary extension (`$`)
  suffixes;
- action names, payloads, and Ricardian contracts;
- table names, row layouts, index type, and key metadata;
- variants and their alternative order;
- action result types;
- Ricardian clauses, error messages, ABI extensions, and key-value tables.

A renamed but otherwise identical action payload type remains wire compatible,
but is reported as schema drift. Removing an action/table or changing any
reachable field name, order, type, wrapper, or variant position is breaking.

## Differential fixture format

Fixture files use version 1 and select exactly one action, table, or arbitrary
ABI type per case:

```json
{
  "version": 1,
  "cases": [
    {
      "name": "create alice",
      "action": "create",
      "value": {
        "issuer": "alice",
        "maximum_supply": "1000.0000 WAX"
      },
      "expected_hex": "0000000000855c3480969800000000000457415800000000"
    },
    {
      "name": "account row",
      "table": "accounts",
      "value": { "id": 1, "owner": "alice" }
    },
    {
      "name": "custom payload",
      "type": "config_payload",
      "value": { "manager": "alice", "quotas": [1, 2] }
    }
  ]
}
```

Every case is encoded with both ABIs. If `expected_hex` is present, both byte
streams must also match that external golden value. Whitespace and an optional
`0x` prefix are accepted in golden hex. A case without `expected_hex` still
detects reference/candidate ABI disagreement, but is not independent evidence
against a shared encoder defect.

Capture action goldens from the deployed legacy contract before replacing it:

```text
cleos -u <endpoint> get abi <legacy-account> -f legacy.wax-cdt.abi
cleos -u <endpoint> convert pack_action_data \
  <legacy-account> <action> '<json-value>'
```

For table rows and custom types, capture serialized bytes from an existing C++
test harness or a local node trace. Keep success cases, boundary values,
missing/trailing extensions, every variant alternative, and representative
failures in source control.

## Checked migration fixture

The repository contains a reference ABI and five cases covering names, assets,
strings, optionals, binary extensions, nested structs, vectors, checksums, and
table rows:

```powershell
cargo run --offline -q -p eosio-cli -- parity `
  examples/migration/parity/legacy-token.wax-cdt.abi `
  examples/migration/generated-legacy-token/legacytoken_migration.abi `
  --fixtures examples/migration/parity/legacy-token.fixtures.json
```

After this gate passes, finish the live differential work from Phase 2: replay
transactions against both deployed builds and compare table bytes, traces,
notifications, return values, console output, resource behavior, and errors.
