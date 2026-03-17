#!/usr/bin/env pwsh
# build.ps1 — Build an EOSIO/WAX contract from Rust to WASM
#
# Usage:
#   .\build.ps1 <crate-name>
#   .\build.ps1 example-token
#
# Output: target/wasm32-unknown-unknown/release/<crate_name>.wasm

param(
    [Parameter(Mandatory=$true)]
    [string]$Crate
)

$ErrorActionPreference = "Stop"

Write-Host "==> Building $Crate for wasm32-unknown-unknown (release)..." -ForegroundColor Cyan

cargo build --release --target wasm32-unknown-unknown -p $Crate

$underscoredName = $Crate -replace '-', '_'
$wasmPath = "target/wasm32-unknown-unknown/release/$underscoredName.wasm"

if (Test-Path $wasmPath) {
    $size = (Get-Item $wasmPath).Length
    Write-Host "==> Build successful!" -ForegroundColor Green
    Write-Host "    Output: $wasmPath ($size bytes)"

    # Optionally strip with wasm-opt if available
    $wasmOpt = Get-Command wasm-opt -ErrorAction SilentlyContinue
    if ($wasmOpt) {
        $optimizedPath = "target/wasm32-unknown-unknown/release/${underscoredName}_optimized.wasm"
        Write-Host "==> Optimizing with wasm-opt..." -ForegroundColor Cyan
        wasm-opt -Oz -o $optimizedPath $wasmPath
        $optSize = (Get-Item $optimizedPath).Length
        Write-Host "    Optimized: $optimizedPath ($optSize bytes)" -ForegroundColor Green
    } else {
        Write-Host "    (Install wasm-opt from binaryen for smaller WASM output)" -ForegroundColor Yellow
    }

    # Optionally strip with wasm-strip if available
    $wasmStrip = Get-Command wasm-strip -ErrorAction SilentlyContinue
    if ($wasmStrip) {
        Write-Host "==> Stripping with wasm-strip..." -ForegroundColor Cyan
        Copy-Item $wasmPath "${wasmPath}.bak"
        wasm-strip $wasmPath
        $strippedSize = (Get-Item $wasmPath).Length
        Write-Host "    Stripped: $wasmPath ($strippedSize bytes)" -ForegroundColor Green
    }

    # Copy ABI file if it exists in the crate directory
    $abiSource = "$Crate/${underscoredName}.abi"
    $abiDest = "target/wasm32-unknown-unknown/release/${underscoredName}.abi"
    if (Test-Path $abiSource) {
        Copy-Item $abiSource $abiDest -Force
        Write-Host "==> ABI copied: $abiDest" -ForegroundColor Green
    } else {
        Write-Host "==> WARNING: No ABI file found at $abiSource" -ForegroundColor Yellow
        Write-Host "    Create $abiSource to deploy with cleos set contract" -ForegroundColor Yellow
    }

    Write-Host ""
    Write-Host "==> Deploy to WAX testnet:" -ForegroundColor Cyan
    Write-Host "    cleos -u https://testnet.waxsweden.org set contract test.pasha ./target/wasm32-unknown-unknown/release/ ${underscoredName}.wasm ${underscoredName}.abi" -ForegroundColor White
} else {
    Write-Host "==> Build failed! WASM file not found at $wasmPath" -ForegroundColor Red
    exit 1
}
