use crate::serialize::{Pack, Unpack, DataStream};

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
    fn pack(&self, ds: &mut DataStream) {
        for b in &self.0 {
            b.pack(ds);
        }
    }
    fn pack_size(&self) -> usize {
        32
    }
}

impl Unpack for Checksum256 {
    fn unpack(ds: &mut DataStream) -> Self {
        let mut data = [0u8; 32];
        for b in &mut data {
            *b = u8::unpack(ds);
        }
        Self(data)
    }
}
