/// EOSIO Symbol — a precision + symbol code pair packed into a `u64`.
///
/// Format: lower 8 bits = precision, upper 56 bits = symbol code (up to 7 chars).
#[derive(Clone, Copy, PartialEq, Eq, Default)]
#[repr(transparent)]
pub struct Symbol(pub u64);

impl Symbol {
    /// Create a symbol from precision and a code string (e.g., `Symbol::new(4, "EOS")`).
    pub const fn new(precision: u8, code: &str) -> Self {
        let bytes = code.as_bytes();
        let mut raw = precision as u64;
        let len = if bytes.len() > 7 { 7 } else { bytes.len() };
        let mut i = 0;
        while i < len {
            raw |= (bytes[i] as u64) << (8 * (i + 1));
            i += 1;
        }
        Self(raw)
    }

    pub const fn precision(&self) -> u8 {
        (self.0 & 0xff) as u8
    }

    pub const fn code_raw(&self) -> u64 {
        self.0 >> 8
    }

    pub fn code(&self) -> SymbolCodeBuf {
        let mut buf = [0u8; 7];
        let mut len = 0;
        for i in 0..7 {
            let c = ((self.0 >> (8 * (i + 1))) & 0xff) as u8;
            if c == 0 {
                break;
            }
            buf[i] = c;
            len = i + 1;
        }
        SymbolCodeBuf { buf, len }
    }

    pub const fn raw(&self) -> u64 {
        self.0
    }
}

pub struct SymbolCodeBuf {
    buf: [u8; 7],
    len: usize,
}

impl SymbolCodeBuf {
    pub fn as_str(&self) -> &str {
        // SAFETY: Symbol codes are constructed from ASCII bytes only (A-Z),
        // so the buffer is always valid UTF-8.
        unsafe { core::str::from_utf8_unchecked(&self.buf[..self.len]) }
    }
}

impl core::fmt::Display for Symbol {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{},{}", self.precision(), self.code().as_str())
    }
}

impl core::fmt::Debug for Symbol {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Symbol({},{})", self.precision(), self.code().as_str())
    }
}

crate::serialize::impl_pack_u64_newtype!(Symbol);

/// Compile-time symbol literal. Usage: `sym!(4, "WAX")`
#[macro_export]
macro_rules! sym {
    ($prec:expr, $code:expr) => {
        $crate::Symbol::new($prec, $code)
    };
}
