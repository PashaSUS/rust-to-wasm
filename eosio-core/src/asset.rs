use crate::serialize::{DataStream, Pack, Result, Unpack};
use crate::symbol::Symbol;

/// EOSIO Asset — a quantity with a symbol (e.g., `"1.0000 EOS"`).
///
/// `checked_add` and `checked_sub` abort the WASM transaction on
/// overflow/underflow, which is the correct behavior for on-chain
/// token math (same as the C++ CDT `asset` type).
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Asset {
    /// Amount in the smallest unit (e.g., 10000 = 1.0000 EOS with precision 4).
    pub amount: i64,
    pub symbol: Symbol,
}

impl Asset {
    pub const fn new(amount: i64, symbol: Symbol) -> Self {
        Self { amount, symbol }
    }

    /// Check that an asset is valid (positive precision, valid symbol, in-range amount).
    pub fn is_valid(&self) -> bool {
        self.symbol.is_valid() && self.amount >= Self::MIN_AMOUNT && self.amount <= Self::MAX_AMOUNT
    }

    pub fn is_zero(&self) -> bool {
        self.amount == 0
    }

    /// Maximum token amount (same as eosio.token C++ — 2^62 - 1).
    pub const MAX_AMOUNT: i64 = (1i64 << 62) - 1;
    /// Minimum token amount.
    pub const MIN_AMOUNT: i64 = -Self::MAX_AMOUNT;

    /// Checked addition — aborts the transaction on overflow.
    pub fn checked_add(&self, other: &Asset) -> Asset {
        crate::check(
            self.symbol == other.symbol,
            "asset symbol mismatch in addition",
        );
        let result = self.amount + other.amount;
        crate::check(
            result >= Self::MIN_AMOUNT && result <= Self::MAX_AMOUNT,
            "asset addition overflow",
        );
        Asset::new(result, self.symbol)
    }

    /// Checked subtraction — aborts the transaction on underflow.
    pub fn checked_sub(&self, other: &Asset) -> Asset {
        crate::check(
            self.symbol == other.symbol,
            "asset symbol mismatch in subtraction",
        );
        let result = self.amount - other.amount;
        crate::check(
            result >= Self::MIN_AMOUNT && result <= Self::MAX_AMOUNT,
            "asset subtraction overflow",
        );
        Asset::new(result, self.symbol)
    }
}

impl Pack for Asset {
    fn pack_size(&self) -> usize {
        16
    }

    fn try_pack(&self, ds: &mut DataStream) -> Result<()> {
        self.amount.try_pack(ds)?;
        self.symbol.try_pack(ds)
    }
}

impl Unpack for Asset {
    fn try_unpack(ds: &mut DataStream) -> Result<Self> {
        Ok(Self {
            amount: i64::try_unpack(ds)?,
            symbol: Symbol::try_unpack(ds)?,
        })
    }
}

impl core::fmt::Display for Asset {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let precision = self.symbol.precision() as u32;
        if precision == 0 {
            write!(f, "{} {}", self.amount, self.symbol.code().as_str())
        } else {
            let divisor = 10i64.pow(precision);
            let whole = self.amount / divisor;
            let frac = (self.amount % divisor).unsigned_abs();
            if self.amount < 0 && whole == 0 {
                f.write_str("-")?;
            }
            write!(
                f,
                "{}.{:0>width$} {}",
                whole,
                frac,
                self.symbol.code().as_str(),
                width = precision as usize
            )
        }
    }
}

impl core::fmt::Debug for Asset {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Asset({})", self)
    }
}
