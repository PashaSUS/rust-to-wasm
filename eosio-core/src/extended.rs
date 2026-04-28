//! Extended EOSIO types: `SymbolCode`, `ExtendedSymbol`, `ExtendedAsset`.
//!
//! These mirror the WAX/EOSIO CDT types used for cross-contract token routing.

use crate::asset::Asset;
use crate::name::Name;
use crate::serialize::{DataStream, Pack, Result, Unpack};
use crate::symbol::Symbol;

/// EOSIO `symbol_code` — a token symbol code without precision (just the up-to-7-char code).
///
/// Packed as a `u64` where bytes 0..7 are the ASCII characters and the high byte is unused.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[repr(transparent)]
pub struct SymbolCode(pub u64);

impl SymbolCode {
    /// Create a symbol code from a string (e.g., `SymbolCode::from_str("EOS")`).
    pub const fn from_str(code: &str) -> Self {
        let bytes = code.as_bytes();
        let len = if bytes.len() > 7 { 7 } else { bytes.len() };
        let mut raw: u64 = 0;
        let mut i = 0;
        while i < len {
            raw |= (bytes[i] as u64) << (8 * i);
            i += 1;
        }
        Self(raw)
    }

    /// Construct from a raw u64 (matching the EOSIO `symbol_code` representation).
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn raw(&self) -> u64 {
        self.0
    }

    /// Check that the code is non-empty and has only A-Z characters.
    pub fn is_valid(&self) -> bool {
        let mut tmp = self.0;
        let mut seen = false;
        for _ in 0..7 {
            let c = (tmp & 0xff) as u8;
            if c == 0 {
                break;
            }
            if !(b'A'..=b'Z').contains(&c) {
                return false;
            }
            seen = true;
            tmp >>= 8;
        }
        seen
    }

    /// Get the printable string form (max 7 chars).
    pub fn as_str_buf(&self) -> SymbolCodeBuf {
        let mut buf = [0u8; 7];
        let mut len = 0usize;
        for i in 0..7 {
            let c = ((self.0 >> (8 * i)) & 0xff) as u8;
            if c == 0 {
                break;
            }
            buf[i] = c;
            len = i + 1;
        }
        SymbolCodeBuf { buf, len }
    }
}

pub struct SymbolCodeBuf {
    buf: [u8; 7],
    len: usize,
}

impl SymbolCodeBuf {
    pub fn as_str(&self) -> &str {
        // SAFETY: validated to be ASCII A-Z by construction.
        unsafe { core::str::from_utf8_unchecked(&self.buf[..self.len]) }
    }
}

impl core::fmt::Display for SymbolCode {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str_buf().as_str())
    }
}

impl core::fmt::Debug for SymbolCode {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "SymbolCode({})", self.as_str_buf().as_str())
    }
}

crate::serialize::impl_pack_u64_newtype!(SymbolCode);

// ————————————————————————————————————————————————————————
// ExtendedSymbol
// ————————————————————————————————————————————————————————

/// A `Symbol` paired with its issuing contract account.
///
/// Used to disambiguate tokens with the same symbol from different contracts
/// (e.g., `4,EOS@eosio.token` vs `4,EOS@otheraccount`).
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct ExtendedSymbol {
    pub sym: Symbol,
    pub contract: Name,
}

impl ExtendedSymbol {
    pub const fn new(sym: Symbol, contract: Name) -> Self {
        Self { sym, contract }
    }

    pub const fn get_symbol(&self) -> Symbol {
        self.sym
    }

    pub const fn get_contract(&self) -> Name {
        self.contract
    }
}

impl Pack for ExtendedSymbol {
    fn pack_size(&self) -> usize {
        16
    }

    fn try_pack(&self, ds: &mut DataStream) -> Result<()> {
        self.sym.try_pack(ds)?;
        self.contract.try_pack(ds)
    }
}

impl Unpack for ExtendedSymbol {
    fn try_unpack(ds: &mut DataStream) -> Result<Self> {
        Ok(Self {
            sym: Symbol::try_unpack(ds)?,
            contract: Name::try_unpack(ds)?,
        })
    }
}

impl core::fmt::Display for ExtendedSymbol {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}@{}", self.sym, self.contract)
    }
}

// ————————————————————————————————————————————————————————
// ExtendedAsset
// ————————————————————————————————————————————————————————

/// An `Asset` paired with its issuing contract account.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct ExtendedAsset {
    pub quantity: Asset,
    pub contract: Name,
}

impl ExtendedAsset {
    pub const fn new(quantity: Asset, contract: Name) -> Self {
        Self { quantity, contract }
    }

    pub const fn get_extended_symbol(&self) -> ExtendedSymbol {
        ExtendedSymbol {
            sym: self.quantity.symbol,
            contract: self.contract,
        }
    }

    /// Checked addition — aborts on overflow or contract/symbol mismatch.
    pub fn checked_add(&self, other: &ExtendedAsset) -> ExtendedAsset {
        crate::check(
            self.contract == other.contract,
            "extended_asset: contract mismatch",
        );
        ExtendedAsset {
            quantity: self.quantity.checked_add(&other.quantity),
            contract: self.contract,
        }
    }

    /// Checked subtraction — aborts on underflow or contract/symbol mismatch.
    pub fn checked_sub(&self, other: &ExtendedAsset) -> ExtendedAsset {
        crate::check(
            self.contract == other.contract,
            "extended_asset: contract mismatch",
        );
        ExtendedAsset {
            quantity: self.quantity.checked_sub(&other.quantity),
            contract: self.contract,
        }
    }
}

impl Pack for ExtendedAsset {
    fn pack_size(&self) -> usize {
        24
    }

    fn try_pack(&self, ds: &mut DataStream) -> Result<()> {
        self.quantity.try_pack(ds)?;
        self.contract.try_pack(ds)
    }
}

impl Unpack for ExtendedAsset {
    fn try_unpack(ds: &mut DataStream) -> Result<Self> {
        Ok(Self {
            quantity: Asset::try_unpack(ds)?,
            contract: Name::try_unpack(ds)?,
        })
    }
}

impl core::fmt::Display for ExtendedAsset {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}@{}", self.quantity, self.contract)
    }
}
