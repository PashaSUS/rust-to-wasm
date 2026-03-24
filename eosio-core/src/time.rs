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

    /// Integer division — returns whole seconds (truncates sub-second microseconds).
    pub const fn as_seconds(&self) -> u64 {
        self.0 / 1_000_000
    }
}

impl core::fmt::Debug for TimePoint {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "TimePoint({}us)", self.0)
    }
}

crate::serialize::impl_pack_u64_newtype!(TimePoint);
