/// EOSIO-compatible dynamically-sized UTF-8 string.
///
/// Serialized as `varuint32(length) + utf8_bytes`, exactly like
/// `std::string`/`eosio::string` in WAX-CDT. Input is never truncated.

use alloc::string::{String, ToString};

use crate::serialize::{
    packed_varuint32_size, try_pack_varuint32, try_unpack_varuint32, DataStream, Error, Pack,
    Result, Unpack,
};

#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct EosioString(String);

impl EosioString {
    /// Create an empty string.
    pub fn new() -> Self {
        Self(String::new())
    }

    /// Copy a UTF-8 string without imposing a framework-specific length cap.
    pub fn from_str(value: &str) -> Self {
        Self(value.to_string())
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn into_string(self) -> String {
        self.0
    }
}

impl From<&str> for EosioString {
    fn from(value: &str) -> Self {
        Self::from_str(value)
    }
}

impl From<String> for EosioString {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl Pack for EosioString {
    fn pack_size(&self) -> usize {
        packed_varuint32_size(self.len() as u32) + self.len()
    }

    fn try_pack(&self, ds: &mut DataStream) -> Result<()> {
        try_pack_varuint32(ds, self.len() as u32)?;
        ds.try_write_bytes(self.as_bytes())
    }
}

impl Unpack for EosioString {
    fn try_unpack(ds: &mut DataStream) -> Result<Self> {
        let len = try_unpack_varuint32(ds)? as usize;
        let bytes = ds.try_read_bytes(len)?;
        let value = core::str::from_utf8(bytes).map_err(|_| Error::InvalidUtf8)?;
        Ok(Self::from_str(value))
    }
}

impl core::fmt::Debug for EosioString {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        self.0.fmt(f)
    }
}

impl core::fmt::Display for EosioString {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_larger_than_the_old_limit_round_trip_without_truncation() {
        let source = alloc::string::String::from_utf8(alloc::vec![b'x'; 4096]).unwrap();
        let value = EosioString::from_str(source.as_str());
        let mut packed = DataStream::new(value.pack_size());
        value.try_pack(&mut packed).unwrap();

        let mut input = DataStream::from_bytes(packed.as_slice());
        let decoded = EosioString::try_unpack(&mut input).unwrap();
        assert_eq!(decoded.as_str(), source.as_str());
        input.ensure_finished().unwrap();
    }
}
