@echo off
REM publish.bat — Publish library crates to local Nexus cargo registry
REM
REM Prerequisites:
REM   1. Nexus running at https://nexus.pasha.ovh with a cargo-hosted repo
REM   2. Credentials stored in %USERPROFILE%\.cargo\credentials.toml:
REM
REM        [registries.nexus]
REM        token = "Basic <base64 of username:password>"
REM
REM      Generate the token:
REM        powershell -c "[Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes('user:pass'))"
REM
REM   3. Run from the workspace root: .\publish.bat
REM
REM Usage:
REM   publish.bat           — publish all crates
REM   publish.bat --dry-run — verify packaging without uploading

setlocal enabledelayedexpansion

set "REGISTRY=nexus"
set "FLAGS=--allow-dirty"
set "DRY_RUN="

if "%1"=="--dry-run" (
    set "DRY_RUN=--dry-run"
    echo [DRY RUN] Will verify packaging without uploading.
    echo.
)

REM Check for credentials
if not exist "%USERPROFILE%\.cargo\credentials.toml" (
    echo ERROR: No credentials file found at %USERPROFILE%\.cargo\credentials.toml
    echo.
    echo Create it with:
    echo   [registries.nexus]
    echo   token = "Basic ^<base64 of username:password^>"
    echo.
    echo Generate the base64 token with:
    echo   powershell -c "[Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes('user:pass'))"
    exit /b 1
)

echo ============================================
echo  Publishing to Nexus: %REGISTRY%
echo ============================================
echo.

REM Publish in strict dependency order:
REM   1. eosio-macros  (no internal deps)
REM   2. eosio-core    (no internal deps)
REM   3. eosio-contract (depends on core + macros)
REM   4. eosio-abi     (no internal deps)
REM   5. eosio-signer  (depends on abi)

set "CRATES=eosio-macros eosio-core eosio-contract eosio-abi eosio-signer"
set "FAILED=0"

for %%C in (%CRATES%) do (
    echo [%%C] Publishing...
    cargo publish -p %%C --registry %REGISTRY% %FLAGS% %DRY_RUN% 2>&1
    if !errorlevel! neq 0 (
        echo [%%C] WARNING: publish returned error — may already be published at this version
        set "FAILED=1"
    ) else (
        echo [%%C] OK
    )
    echo.
)

echo ============================================
if "%FAILED%"=="0" (
    echo  All crates published successfully!
) else (
    echo  Done with warnings — check output above.
    echo  Crates already at the same version will show errors.
)
echo ============================================
echo.
echo Consumers can now depend on these crates:
echo.
echo   [dependencies]
echo   eosio-contract = { version = "0.11.0", registry = "nexus" }
echo   eosio-core     = { version = "0.11.0", registry = "nexus" }
echo   eosio-macros   = { version = "0.11.0", registry = "nexus" }
echo.
echo Make sure consumers have this in .cargo/config.toml:
echo.
echo   [registries.nexus]
echo   index = "sparse+https://nexus.pasha.ovh/repository/cargo/"
echo.

endlocal
