/// EOSIO Name — a 64-bit encoded account/action name.
///
/// EOSIO names are up to 13 characters from the set `a-z`, `1-5`, and `.`.
/// The thirteenth character is restricted to `.`, `1-5`, or `a-j` because it
/// occupies four bits. Names are packed into a `u64` using CDT's encoding.
///
/// # Examples
/// ```ignore
/// use eosio_core::Name;
/// let n = Name::from_str("eosio.token");
/// assert_eq!(n.to_str().as_str(), "eosio.token");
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
        match Self::try_from_str(s) {
            Some(name) => name,
            None => panic!("invalid EOSIO name"),
        }
    }

    /// Fallible name encoding suitable for dynamic input.
    pub const fn try_from_str(s: &str) -> Option<Self> {
        let bytes = s.as_bytes();
        if bytes.len() > 13 {
            return None;
        }
        let mut value: u64 = 0;
        let len = if bytes.len() > 12 { 12 } else { bytes.len() };
        let mut i = 0;
        while i < len {
            let c = match char_to_value(bytes[i]) {
                Some(value) => value,
                None => return None,
            };
            value |= (c as u64 & 0x1f) << (64 - 5 * (i + 1));
            i += 1;
        }
        // 13th character occupies only 4 bits
        if bytes.len() > 12 {
            let c = match char_to_value(bytes[12]) {
                Some(value) if value <= 0x0f => value,
                _ => return None,
            };
            value |= (c as u64) & 0x0f;
        }
        Some(Self(value))
    }

    pub const fn is_valid_str(s: &str) -> bool {
        Self::try_from_str(s).is_some()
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

const fn char_to_value(c: u8) -> Option<u8> {
    match c {
        b'.' => Some(0),
        b'1'..=b'5' => Some((c - b'1') + 1),
        b'a'..=b'z' => Some((c - b'a') + 6),
        _ => None,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_full_cdt_name_domain_without_truncation() {
        assert!(Name::is_valid_str("abcdefghijkl1"));
        assert!(Name::is_valid_str("abcdefghijklj"));
        assert!(!Name::is_valid_str("abcdefghijklz"));
        assert!(!Name::is_valid_str("fourteencharsxx"));
        assert!(!Name::is_valid_str("invalid_name"));
        assert_eq!(Name::try_from_str("invalid_name"), None);
    }
}
