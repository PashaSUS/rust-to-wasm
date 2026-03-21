/// EOSIO-compatible string type for `no_std` smart contracts.
///
/// Stores up to 256 bytes of UTF-8 data on the stack. Serialized as
/// `varuint32(length) + utf8_bytes` per the EOSIO ABI specification.
///
/// Maps to ABI type `"string"`.

use crate::serialize::{Pack, Unpack, DataStream, pack_varuint32, unpack_varuint32};

const MAX_LEN: usize = 256;

#[derive(Clone)]
pub struct EosioString {
    buf: [u8; MAX_LEN],
    len: usize,
}

impl EosioString {
    /// Create an empty string.
    pub const fn new() -> Self {
        Self {
            buf: [0u8; MAX_LEN],
            len: 0,
        }
    }

    /// Create from a string literal / `&str`.
    pub fn from_str(s: &str) -> Self {
        let bytes = s.as_bytes();
        let copy_len = if bytes.len() > MAX_LEN { MAX_LEN } else { bytes.len() };
        let mut buf = [0u8; MAX_LEN];
        let mut i = 0;
        while i < copy_len {
            buf[i] = bytes[i];
            i += 1;
        }
        Self { buf, len: copy_len }
    }

    /// Get the string as a `&str`.
    pub fn as_str(&self) -> &str {
        // Safety: we only store valid UTF-8 from from_str or properly encoded data.
        // If from binary data, treat as best-effort.
        unsafe { core::str::from_utf8_unchecked(&self.buf[..self.len]) }
    }

    /// Get the raw bytes.
    pub fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }

    /// Get the byte length.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Check if empty.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

impl Pack for EosioString {
    fn pack(&self, ds: &mut DataStream) {
        pack_varuint32(ds, self.len as u32);
        ds.write_bytes(&self.buf[..self.len]);
    }
    fn pack_size(&self) -> usize {
        // varuint32 encoding: 1 byte for values < 128, 2 for < 16384, etc.
        let mut size = 0usize;
        let mut val = self.len as u32;
        loop {
            size += 1;
            val >>= 7;
            if val == 0 {
                break;
            }
        }
        size + self.len
    }
}

impl Unpack for EosioString {
    fn unpack(ds: &mut DataStream) -> Self {
        let str_len = unpack_varuint32(ds) as usize;
        let copy_len = if str_len > MAX_LEN { MAX_LEN } else { str_len };
        let bytes = ds.read_bytes(copy_len);

        let mut buf = [0u8; MAX_LEN];
        let mut i = 0;
        while i < copy_len {
            buf[i] = bytes[i];
            i += 1;
        }

        // If the string was longer than MAX_LEN, skip remaining bytes
        if str_len > MAX_LEN {
            ds.read_bytes(str_len - MAX_LEN);
        }

        Self { buf, len: copy_len }
    }
}

impl core::fmt::Debug for EosioString {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}
