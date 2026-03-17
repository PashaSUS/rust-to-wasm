#!/bin/bash
# build.sh — Build an EOSIO/WAX contract from Rust to WASM
#
# Usage:
#   ./build.sh <crate-name>
#   ./build.sh example-token
#
# Output: target/wasm32-unknown-unknown/release/<crate_name>.wasm

set -e

CRATE="$1"

if [ -z "$CRATE" ]; then
    echo "Usage: ./build.sh <crate-name>"
    echo "  e.g. ./build.sh example-token"
    exit 1
fi

echo "==> Building $CRATE for wasm32-unknown-unknown (release)..."

cargo build --release --target wasm32-unknown-unknown -p "$CRATE"

UNDERSCORED_NAME=$(echo "$CRATE" | tr '-' '_')
WASM_PATH="target/wasm32-unknown-unknown/release/${UNDERSCORED_NAME}.wasm"

if [ -f "$WASM_PATH" ]; then
    SIZE=$(stat -f%z "$WASM_PATH" 2>/dev/null || stat --printf="%s" "$WASM_PATH" 2>/dev/null)
    echo "==> Build successful!"
    echo "    Output: $WASM_PATH ($SIZE bytes)"

    # Optimize with wasm-opt if available
    if command -v wasm-opt &> /dev/null; then
        OPT_PATH="target/wasm32-unknown-unknown/release/${UNDERSCORED_NAME}_optimized.wasm"
        echo "==> Optimizing with wasm-opt..."
        wasm-opt -Oz -o "$OPT_PATH" "$WASM_PATH"
        OPT_SIZE=$(stat -f%z "$OPT_PATH" 2>/dev/null || stat --printf="%s" "$OPT_PATH" 2>/dev/null)
        echo "    Optimized: $OPT_PATH ($OPT_SIZE bytes)"
    else
        echo "    (Install wasm-opt from binaryen for smaller WASM output)"
    fi

    # Strip with wasm-strip if available
    if command -v wasm-strip &> /dev/null; then
        echo "==> Stripping with wasm-strip..."
        cp "$WASM_PATH" "${WASM_PATH}.bak"
        wasm-strip "$WASM_PATH"
        STRIPPED_SIZE=$(stat -f%z "$WASM_PATH" 2>/dev/null || stat --printf="%s" "$WASM_PATH" 2>/dev/null)
        echo "    Stripped: $WASM_PATH ($STRIPPED_SIZE bytes)"
    fi

    # Copy ABI file if it exists in the crate directory
    ABI_SOURCE="$CRATE/${UNDERSCORED_NAME}.abi"
    ABI_DEST="target/wasm32-unknown-unknown/release/${UNDERSCORED_NAME}.abi"
    if [ -f "$ABI_SOURCE" ]; then
        cp "$ABI_SOURCE" "$ABI_DEST"
        echo "==> ABI copied: $ABI_DEST"
    else
        echo "==> WARNING: No ABI file found at $ABI_SOURCE"
        echo "    Create $ABI_SOURCE to deploy with cleos set contract"
    fi

    echo ""
    echo "==> Deploy to WAX testnet:"
    echo "    cleos -u https://testnet.waxsweden.org set contract test.pasha ./target/wasm32-unknown-unknown/release/ ${UNDERSCORED_NAME}.wasm ${UNDERSCORED_NAME}.abi"
else
    echo "==> Build failed! WASM file not found at $WASM_PATH"
    exit 1
fi
