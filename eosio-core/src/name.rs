/// EOSIO Name — a 64-bit encoded account/action name.
///
/// EOSIO names are up to 12 characters from the set `a-z`, `1-5`, and `.`.
/// They are packed into a `u64` using base-32 encoding.
///
/// # Examples
/// ```
/// use eosio_core::Name;
/// let n = Name::from_str("eosio.token");
/// assert_eq!(n.to_str(), "eosio.token");
/// ```
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[repr(transparent)]
pub struct Name(pub u64);

impl Name {
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// Encode a string into an EOSIO name.
    pub const fn from_str(s: &str) -> Self {
        let bytes = s.as_bytes();
        let mut value: u64 = 0;
        let len = if bytes.len() > 12 { 12 } else { bytes.len() };
        let mut i = 0;
        while i < len {
            let c = char_to_value(bytes[i]);
            if i < 12 {
                value |= (c as u64 & 0x1f) << (64 - 5 * (i + 1));
            }
            i += 1;
        }
        // 13th character occupies only 4 bits
        if bytes.len() > 12 {
            let c = char_to_value(bytes[12]);
            value |= (c as u64) & 0x0f;
        }
        Self(value)
    }

    /// Decode back to a string buffer (max 13 chars).
    pub fn to_str(&self) -> NameBuf {
        let mut buf = [0u8; 13];
        let mut tmp = self.0;
        let mut len = 0usize;
        for i in 0..13usize {
            let shift = if i < 12 { 64 - 5 * (i + 1) } else { 0 };
            let bits = if i < 12 { 5 } else { 4 };
            let mask = (1u64 << bits) - 1;
            let c = (tmp >> shift) & mask;
            tmp &= !(mask << shift);
            let ch = value_to_char(c as u8);
            if ch != b'.' {
                len = i + 1;
            }
            buf[i] = ch;
        }
        NameBuf { buf, len }
    }

    pub const fn raw(&self) -> u64 {
        self.0
    }
}

const fn char_to_value(c: u8) -> u8 {
    match c {
        b'.' => 0,
        b'1'..=b'5' => (c - b'1') + 1,
        b'a'..=b'z' => (c - b'a') + 6,
        _ => 0,
    }
}

fn value_to_char(v: u8) -> u8 {
    match v {
        0 => b'.',
        1..=5 => b'1' + (v - 1),
        6..=31 => b'a' + (v - 6),
        _ => b'.',
    }
}

/// A stack-allocated buffer holding a decoded EOSIO name string.
pub struct NameBuf {
    buf: [u8; 13],
    len: usize,
}

impl NameBuf {
    pub fn as_str(&self) -> &str {
        // SAFETY: `value_to_char` only returns ASCII bytes (b'.', b'1'..=b'5', b'a'..=b'z'),
        // so the buffer is always valid UTF-8.
        unsafe { core::str::from_utf8_unchecked(&self.buf[..self.len]) }
    }
}

impl core::fmt::Display for Name {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.to_str().as_str())
    }
}

impl core::fmt::Debug for Name {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Name(")?;
        f.write_str(self.to_str().as_str())?;
        f.write_str(")")
    }
}

crate::serialize::impl_pack_u64_newtype!(Name);

/// Compile-time name literal. Usage: `n!("eosio.token")`
#[macro_export]
macro_rules! n {
    ($s:expr) => {
        $crate::Name::from_str($s)
    };
}
