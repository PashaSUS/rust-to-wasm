use crate::serialize::{DataStream, Pack, Result, Unpack};

/// SHA-256 checksum used by EOSIO for transaction/block IDs.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Checksum256(pub [u8; 32]);

impl Checksum256 {
    pub const fn new(data: [u8; 32]) -> Self {
        Self(data)
    }

    pub const fn zero() -> Self {
        Self([0u8; 32])
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl Pack for Checksum256 {
    fn pack_size(&self) -> usize {
        32
    }

    fn try_pack(&self, ds: &mut DataStream) -> Result<()> {
        ds.try_write_bytes(&self.0)
    }
}

impl Unpack for Checksum256 {
    fn try_unpack(ds: &mut DataStream) -> Result<Self> {
        Ok(Self(ds.try_read_array::<32>()?))
    }
}

impl core::fmt::Debug for Checksum256 {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        for byte in &self.0 {
            write!(f, "{:02x}", byte)?;
        }
        Ok(())
    }
}

impl core::fmt::Display for Checksum256 {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Debug::fmt(self, f)
    }
}
