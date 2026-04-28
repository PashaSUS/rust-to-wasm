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

/// RIPEMD-160 / SHA-1 checksum (20 bytes).
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Checksum160(pub [u8; 20]);

impl Default for Checksum160 {
    fn default() -> Self {
        Self([0u8; 20])
    }
}

impl Checksum160 {
    pub const fn new(data: [u8; 20]) -> Self {
        Self(data)
    }
    pub const fn zero() -> Self {
        Self([0u8; 20])
    }
    pub fn as_bytes(&self) -> &[u8; 20] {
        &self.0
    }
}

impl Pack for Checksum160 {
    fn pack_size(&self) -> usize {
        20
    }
    fn try_pack(&self, ds: &mut DataStream) -> Result<()> {
        ds.try_write_bytes(&self.0)
    }
}

impl Unpack for Checksum160 {
    fn try_unpack(ds: &mut DataStream) -> Result<Self> {
        Ok(Self(ds.try_read_array::<20>()?))
    }
}

impl core::fmt::Debug for Checksum160 {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        for byte in &self.0 {
            write!(f, "{:02x}", byte)?;
        }
        Ok(())
    }
}

impl core::fmt::Display for Checksum160 {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Debug::fmt(self, f)
    }
}

/// SHA-512 checksum (64 bytes).
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Checksum512(pub [u8; 64]);

impl Default for Checksum512 {
    fn default() -> Self {
        Self([0u8; 64])
    }
}

impl Checksum512 {
    pub const fn new(data: [u8; 64]) -> Self {
        Self(data)
    }
    pub const fn zero() -> Self {
        Self([0u8; 64])
    }
    pub fn as_bytes(&self) -> &[u8; 64] {
        &self.0
    }
}

impl Pack for Checksum512 {
    fn pack_size(&self) -> usize {
        64
    }
    fn try_pack(&self, ds: &mut DataStream) -> Result<()> {
        ds.try_write_bytes(&self.0)
    }
}

impl Unpack for Checksum512 {
    fn try_unpack(ds: &mut DataStream) -> Result<Self> {
        Ok(Self(ds.try_read_array::<64>()?))
    }
}

impl core::fmt::Debug for Checksum512 {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        for byte in self.0.iter() {
            write!(f, "{:02x}", byte)?;
        }
        Ok(())
    }
}

impl core::fmt::Display for Checksum512 {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Debug::fmt(self, f)
    }
}
