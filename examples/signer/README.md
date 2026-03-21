# Signer Examples

Off-chain tools for signing and pushing EOSIO/WAX transactions from Rust using `eosio-signer` and `eosio-abi`.

## Setup

### 1. Create your config file

Copy the template and fill in your values:

```sh
cp config.example.json config.json
```

Edit `config.json`:

```json
{
    "chain_url": "https://testnet.waxsweden.org",
    "chain_id": "f16b1833c747c43682f4386fca9cbb327929334a762755ebec17f6f23c9b8a12",
    "private_key": "5K...",
    "actor": "myaccount",
    "permission": "active"
}
```

| Field | Description |
|---|---|
| `chain_url` | Chain API endpoint (e.g. `https://testnet.waxsweden.org` for WAX testnet, `https://api.waxsweden.org` for mainnet) |
| `chain_id` | Chain ID hex string — testnet: `f16b1833c747c43682f4386fca9cbb327929334a762755ebec17f6f23c9b8a12`, mainnet: `1064487b3cd1a897ce03ae5b6a865651747e2e152090f99c1d19d44e01aea5a4` |
| `private_key` | Your private key in WIF format (starts with `5K`, `5J`, `5H`, `K`, or `L`) |
| `actor` | Account name that signs transactions |
| `permission` | Permission level (usually `active`) |

> **Security:** `config.json` is gitignored — your private key will not be committed. Only `config.example.json` is tracked.

### 2. Config auto-discovery

All examples search for `config.json` automatically in this order:

1. `./config.json` (current working directory)
2. `../config.json` (parent directory)
3. `examples/signer/config.json` (from workspace root)

You can also pass `--config path/to/config.json` explicitly. CLI arguments always override config values.

---

## Examples

All commands below assume you're in the **workspace root** (`rust-to-wasm/`).

### sign-transfer

Sign and push an `eosio.token::transfer` transaction.

```sh
# Uses private_key, actor (as "from"), and chain_url from config.json
cargo run -p sign-transfer -- \
  --to "recipient" \
  --quantity "1.00000000 WAX" \
  --memo "hello from rust"
```

Override config values via CLI:

```sh
cargo run -p sign-transfer -- \
  --key "5K..." \
  --from "otheraccount" \
  --to "recipient" \
  --quantity "1.00000000 WAX" \
  --memo "test" \
  --url "https://testnet.waxsweden.org"
```

**Arguments:**

| Arg | Required | Source | Description |
|---|---|---|---|
| `--to` | Yes | CLI only | Receiver account |
| `--quantity` | Yes | CLI only | Amount (e.g. `"1.00000000 WAX"`) |
| `--memo` | No | CLI only | Transfer memo (default: empty) |
| `--key` | No | config `private_key` | WIF private key |
| `--from` | No | config `actor` | Sender account |
| `--url` | No | config `chain_url` | Chain API endpoint |
| `--config` | No | auto | Path to config.json |

---

### get-table-rows

Read on-chain table data. No private key needed.

```sh
# Read token balances for an account
cargo run -p get-table-rows -- \
  --code "eosio.token" \
  --scope "test.pasha" \
  --table "accounts"

# Read token stat table
cargo run -p get-table-rows -- \
  --code "eosio.token" \
  --scope "WAX" \
  --table "stat"

# Custom limit
cargo run -p get-table-rows -- \
  --code "eosio.token" \
  --scope "WAX" \
  --table "stat" \
  --limit 50
```

**Arguments:**

| Arg | Required | Source | Description |
|---|---|---|---|
| `--code` | Yes | CLI only | Contract account |
| `--scope` | Yes | CLI only | Table scope |
| `--table` | Yes | CLI only | Table name |
| `--limit` | No | CLI only | Max rows (default: 10) |
| `--url` | No | config `chain_url` | Chain API endpoint |
| `--config` | No | auto | Path to config.json |

---

### custom-action

Build, sign, and push any contract action. Fetches the contract ABI from chain automatically (or from a local file).

```sh
# Call a contract action — ABI is fetched from chain
cargo run -p custom-action -- \
  --contract "mycontract" \
  --action "init"

# With action data as JSON
cargo run -p custom-action -- \
  --contract "eosio.token" \
  --action "transfer" \
  --data '{"from": "test.pasha", "to": "recipient", "quantity": "1.00000000 WAX", "memo": "hi"}'

# Use a local ABI file instead of fetching from chain
cargo run -p custom-action -- \
  --contract "mycontract" \
  --action "create" \
  --abi-file ./mycontract.abi \
  --data '{"issuer": "test.pasha", "asset": "1000 TOKEN"}'

# Override actor and permission
cargo run -p custom-action -- \
  --contract "mycontract" \
  --action "dosomething" \
  --actor "otheraccount" \
  --permission "owner"
```

**Arguments:**

| Arg | Required | Source | Description |
|---|---|---|---|
| `--contract` | Yes | CLI only | Contract account to call |
| `--action` | Yes | CLI only | Action name |
| `--data` | No | CLI only | Action data as JSON (default: `{}`) |
| `--abi-file` | No | CLI only | Path to local ABI file (skips chain fetch) |
| `--key` | No | config `private_key` | WIF private key |
| `--actor` | No | config `actor` | Signing account |
| `--permission` | No | config `permission` | Permission level (default: `active`) |
| `--url` | No | config `chain_url` | Chain API endpoint |
| `--config` | No | auto | Path to config.json |

---

## Troubleshooting

**"Failed to read config"** — Make sure `config.json` exists. Run from the workspace root or pass `--config`.

**"Invalid WIF private key"** — Check the key format. EOSIO WIF keys start with `5K`, `5J`, `5H` (uncompressed) or `K`/`L` (compressed).

**"Transaction failed: chain error"** — The chain rejected the transaction. Common causes:
- Wrong chain ID for the endpoint
- Account doesn't exist
- Insufficient permissions or CPU/NET/RAM
- Action data doesn't match the ABI

**"ABI not found in response"** — The contract doesn't have an ABI deployed. Use `--abi-file` to provide one locally.

**Windows PowerShell JSON quoting** — Single quotes don't work for JSON in PowerShell. Use escaped double quotes:
```powershell
cargo run -p custom-action -- --contract "mycontract" --action "create" --data "{`"issuer`":`"test.pasha`"}"
```
