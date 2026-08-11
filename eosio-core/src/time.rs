/// EOSIO time point in microseconds since Unix epoch.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[repr(transparent)]
pub struct TimePoint(pub i64);

impl TimePoint {
    pub const fn new(microseconds: i64) -> Self {
        Self(microseconds)
    }

    pub fn now() -> Self {
        Self(crate::now() as i64)
    }

    /// Integer division — returns whole seconds (truncates sub-second microseconds).
    pub const fn as_seconds(&self) -> i64 {
        self.0 / 1_000_000
    }
}

impl core::fmt::Debug for TimePoint {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "TimePoint({}us)", self.0)
    }
}

impl crate::serialize::Pack for TimePoint {
    fn pack_size(&self) -> usize {
        8
    }

    fn try_pack(&self, ds: &mut crate::serialize::DataStream) -> crate::serialize::Result<()> {
        <i64 as crate::serialize::Pack>::try_pack(&self.0, ds)
    }
}

impl crate::serialize::Unpack for TimePoint {
    fn try_unpack(ds: &mut crate::serialize::DataStream) -> crate::serialize::Result<Self> {
        Ok(Self(<i64 as crate::serialize::Unpack>::try_unpack(ds)?))
    }
}

/// EOSIO time point with second precision (used by ABI type `time_point_sec`).
///
/// Stored as a `u32` count of seconds since the Unix epoch.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[repr(transparent)]
pub struct TimePointSec(pub u32);

impl TimePointSec {
    pub const fn new(seconds: u32) -> Self {
        Self(seconds)
    }

    pub fn now() -> Self {
        Self((crate::now() / 1_000_000) as u32)
    }

    pub const fn sec_since_epoch(&self) -> u32 {
        self.0
    }
}

impl core::fmt::Debug for TimePointSec {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "TimePointSec({}s)", self.0)
    }
}

impl crate::serialize::Pack for TimePointSec {
    fn pack_size(&self) -> usize {
        4
    }
    fn try_pack(&self, ds: &mut crate::serialize::DataStream) -> crate::serialize::Result<()> {
        self.0.try_pack(ds)
    }
}

impl crate::serialize::Unpack for TimePointSec {
    fn try_unpack(ds: &mut crate::serialize::DataStream) -> crate::serialize::Result<Self> {
        Ok(Self(u32::try_unpack(ds)?))
    }
}

/// EOSIO `block_timestamp_type` — half-second slots since the EOSIO epoch.
///
/// Epoch reference: 2000-01-01T00:00:00 (in milliseconds: 946684800000).
/// Each tick is 500ms.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[repr(transparent)]
pub struct BlockTimestamp(pub u32);

impl BlockTimestamp {
    /// EOSIO block-timestamp epoch, milliseconds since Unix epoch.
    pub const EPOCH_MS: u64 = 946_684_800_000;
    /// Block interval in milliseconds (half a second).
    pub const INTERVAL_MS: u64 = 500;

    pub const fn new(slot: u32) -> Self {
        Self(slot)
    }

    /// Build from milliseconds since the Unix epoch.
    pub const fn from_unix_ms(ms: u64) -> Self {
        let slot = (ms.saturating_sub(Self::EPOCH_MS)) / Self::INTERVAL_MS;
        Self(slot as u32)
    }

    /// Convert back to milliseconds since the Unix epoch.
    pub const fn to_unix_ms(&self) -> u64 {
        Self::EPOCH_MS + (self.0 as u64) * Self::INTERVAL_MS
    }

    pub const fn slot(&self) -> u32 {
        self.0
    }
}

impl core::fmt::Debug for BlockTimestamp {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "BlockTimestamp(slot={})", self.0)
    }
}

impl crate::serialize::Pack for BlockTimestamp {
    fn pack_size(&self) -> usize {
        4
    }
    fn try_pack(&self, ds: &mut crate::serialize::DataStream) -> crate::serialize::Result<()> {
        self.0.try_pack(ds)
    }
}

impl crate::serialize::Unpack for BlockTimestamp {
    fn try_unpack(ds: &mut crate::serialize::DataStream) -> crate::serialize::Result<Self> {
        Ok(Self(u32::try_unpack(ds)?))
    }
}

/// EOSIO `microseconds` — signed duration in microseconds.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[repr(transparent)]
pub struct Microseconds(pub i64);

impl Microseconds {
    pub const fn new(us: i64) -> Self {
        Self(us)
    }

    pub const fn count(&self) -> i64 {
        self.0
    }

    pub const fn from_seconds(s: i64) -> Self {
        Self(s.saturating_mul(1_000_000))
    }

    pub const fn from_milliseconds(ms: i64) -> Self {
        Self(ms.saturating_mul(1_000))
    }

    pub const fn to_seconds(&self) -> i64 {
        self.0 / 1_000_000
    }
}

impl core::fmt::Debug for Microseconds {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Microseconds({}us)", self.0)
    }
}

impl crate::serialize::Pack for Microseconds {
    fn pack_size(&self) -> usize {
        8
    }
    fn try_pack(&self, ds: &mut crate::serialize::DataStream) -> crate::serialize::Result<()> {
        self.0.try_pack(ds)
    }
}

impl crate::serialize::Unpack for Microseconds {
    fn try_unpack(ds: &mut crate::serialize::DataStream) -> crate::serialize::Result<Self> {
        Ok(Self(i64::try_unpack(ds)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DataStream, Pack, Unpack};

    #[test]
    fn time_point_uses_cdts_signed_int64_wire_type() {
        let value = TimePoint(-1);
        let mut ds = DataStream::new(8);
        value.try_pack(&mut ds).unwrap();
        assert_eq!(ds.as_slice(), &[0xff; 8]);
        ds.reset();
        assert_eq!(TimePoint::try_unpack(&mut ds).unwrap(), value);
    }
}
