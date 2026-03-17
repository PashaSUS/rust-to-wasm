use crate::serialize::{Pack, Unpack, DataStream};

/// EOSIO time point in microseconds since Unix epoch.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[repr(transparent)]
pub struct TimePoint(pub u64);

impl TimePoint {
    pub const fn new(microseconds: u64) -> Self {
        Self(microseconds)
    }

    pub fn now() -> Self {
        Self(crate::now())
    }

    pub const fn as_seconds(&self) -> u64 {
        self.0 / 1_000_000
    }
}

impl Pack for TimePoint {
    fn pack(&self, ds: &mut DataStream) {
        self.0.pack(ds);
    }
    fn pack_size(&self) -> usize { 8 }
}

impl Unpack for TimePoint {
    fn unpack(ds: &mut DataStream) -> Self {
        Self(u64::unpack(ds))
    }
}
