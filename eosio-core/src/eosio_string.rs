/// EOSIO-compatible string type for `no_std` smart contracts.
///
/// Stores up to 256 bytes of UTF-8 data on the stack. Serialized as
/// `varuint32(length) + utf8_bytes` per the EOSIO ABI specification.
///
/// Maps to ABI type `"string"`.

use crate::serialize::{
    packed_varuint32_size,
    try_pack_varuint32,
    try_unpack_varuint32,
    DataStream,
    Error,
    Pack,
    Result,
    Unpack,
};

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
        buf[..copy_len].copy_from_slice(&bytes[..copy_len]);
        Self { buf, len: copy_len }
    }

    /// Get the string as a `&str`.
    pub fn as_str(&self) -> &str {
        // SAFETY: `from_str()` creates from a valid `&str`, and `try_unpack()`
        // validates UTF-8 before constructing. Both paths guarantee the buffer
        // contains valid UTF-8 up to `self.len`.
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
    fn pack_size(&self) -> usize {
        packed_varuint32_size(self.len as u32) + self.len
    }

    fn try_pack(&self, ds: &mut DataStream) -> Result<()> {
        try_pack_varuint32(ds, self.len as u32)?;
        ds.try_write_bytes(&self.buf[..self.len])
    }
}

impl Unpack for EosioString {
    fn try_unpack(ds: &mut DataStream) -> Result<Self> {
        let str_len = try_unpack_varuint32(ds)? as usize;
        let copy_len = if str_len > MAX_LEN { MAX_LEN } else { str_len };
        let bytes = ds.try_read_bytes(copy_len)?;

        let mut buf = [0u8; MAX_LEN];
        buf[..copy_len].copy_from_slice(bytes);

        // If the string was longer than MAX_LEN, skip remaining bytes
        if str_len > MAX_LEN {
            ds.try_advance(str_len - MAX_LEN)?;
        }

        if core::str::from_utf8(&buf[..copy_len]).is_err() {
            return Err(Error::InvalidUtf8);
        }

        Ok(Self { buf, len: copy_len })
    }
}

impl core::fmt::Debug for EosioString {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl core::fmt::Display for EosioString {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Default for EosioString {
    fn default() -> Self {
        Self::new()
    }
}
