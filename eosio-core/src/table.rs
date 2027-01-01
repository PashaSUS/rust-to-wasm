use crate::name::Name;
use crate::serialize::{DataStream, Pack, Unpack};

/// Preserve the current RAM payer when modifying an existing row, as in CDT's
/// `eosio::same_payer`.
pub const SAME_PAYER: Name = Name(0);

/// Calculate the physical secondary-table name used by WAX-CDT `multi_index`.
///
/// A CDT-compatible primary table name must use at most 12 characters, leaving
/// its low nibble free for one of up to 16 secondary indexes.
pub const fn secondary_table_name(primary_table: Name, index_num: usize) -> u64 {
    (primary_table.0 & 0xffff_ffff_ffff_fff0) | ((index_num as u64) & 0x0f)
}

/// CDT stores a 256-bit key as two big-endian 128-bit words. Using the same
/// layout keeps the sort order and RPC lookups identical to C++ contracts.
fn checksum_to_words(value: &crate::Checksum256) -> [u128; 2] {
    let mut words = [0u128; 2];
    for (index, byte) in value.0.iter().enumerate() {
        words[index / 16] = (words[index / 16] << 8) | *byte as u128;
    }
    words
}

fn words_to_checksum(words: &[u128; 2]) -> crate::Checksum256 {
    let mut bytes = [0u8; 32];
    bytes[..16].copy_from_slice(&words[0].to_be_bytes());
    bytes[16..].copy_from_slice(&words[1].to_be_bytes());
    crate::Checksum256(bytes)
}

/// Trait that table row types must implement.
pub trait TableRow: Pack + Unpack {
    /// Return the primary key for this row.
    fn primary_key(&self) -> u64;

    /// Number of secondary indexes this table has. Override when using secondary indexes.
    fn num_secondary_indexes() -> usize {
        0
    }

    /// Return the secondary key value for the given index number (0-based).
    /// Override this when using `#[secondary]` fields.
    fn secondary_key(&self, _index: usize) -> SecondaryValue {
        SecondaryValue::U64(0)
    }
}

/// A secondary key value.
///
/// Maps to the five EOSIO secondary index kinds:
/// - `U64`        → `idx64`           (`u64` key)
/// - `U128`       → `idx128`          (`u128` key)
/// - `F64`        → `idx_double`      (`f64` key)
/// - `F128`       → `idx_long_double` (opaque 16‑byte payload — caller stores its f128 bits in a `u128`)
/// - `Checksum256`→ `idx256`          (32‑byte key)
#[derive(Clone, Copy)]
pub enum SecondaryValue {
    U64(u64),
    U128(u128),
    F64(f64),
    /// Raw 16‑byte payload for `idx_long_double` (no native f128 in Rust).
    F128(u128),
    Checksum256(crate::Checksum256),
}

impl SecondaryValue {
    /// Return the corresponding `SecondaryKind` for this value.
    pub fn kind(&self) -> SecondaryKind {
        match self {
            Self::U64(_) => SecondaryKind::Idx64,
            Self::U128(_) => SecondaryKind::Idx128,
            Self::F64(_) => SecondaryKind::IdxDouble,
            Self::F128(_) => SecondaryKind::IdxLongDouble,
            Self::Checksum256(_) => SecondaryKind::Idx256,
        }
    }
}

// ————————————————————————————————————————————————————————
// SecondaryIndex — typed wrapper around idx64/idx128 intrinsics
// ————————————————————————————————————————————————————————

/// A secondary index handle for querying rows by a non-primary key.
///
/// The `index_num` is 0-based and maps to the low nibble reserved by CDT.
pub struct SecondaryIndex {
    code: Name,
    scope: Name,
    /// The physical CDT secondary table name.
    table: u64,
    /// Which kind of secondary key this index uses.
    kind: SecondaryKind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SecondaryKind {
    Idx64,
    Idx128,
    /// `f64`‑keyed secondary index (`idx_double`).
    IdxDouble,
    /// 128‑bit `long double`‑keyed secondary index (`idx_long_double`).
    IdxLongDouble,
    /// 256‑bit checksum‑keyed secondary index (`idx256`).
    Idx256,
}

/// Result of a secondary index lookup — the primary key of the matching row.
pub struct SecondaryResult {
    pub primary_key: u64,
    pub iterator: i32,
}

impl SecondaryIndex {
    /// Create a new secondary index handle.
    ///
    /// `index_num` is 0-based and must be smaller than 16. CDT requires the
    /// primary table name to fit in 12 characters so its low nibble is unused.
    pub fn new(
        code: Name,
        scope: Name,
        primary_table: Name,
        index_num: usize,
        kind: SecondaryKind,
    ) -> Self {
        crate::check(
            index_num < 16,
            "multi_index supports at most 16 secondary indexes",
        );
        crate::check(
            primary_table.0 & 0x0f == 0,
            "multi_index table name must be at most 12 characters",
        );
        Self {
            code,
            scope,
            table: secondary_table_name(primary_table, index_num),
            kind,
        }
    }

    /// Access the pre-2.0 Rust framework layout (`primary + index + 1`).
    ///
    /// Use only while migrating rows written by old releases. New contracts
    /// should always use [`SecondaryIndex::new`].
    pub fn new_legacy(
        code: Name,
        scope: Name,
        primary_table: Name,
        index_num: usize,
        kind: SecondaryKind,
    ) -> Self {
        Self {
            code,
            scope,
            table: primary_table.0.wrapping_add((index_num as u64) + 1),
            kind,
        }
    }

    pub const fn table_name_raw(&self) -> u64 {
        self.table
    }

    /// Store a secondary index entry for a row with `primary_key`.
    pub fn store(&self, scope: u64, payer: Name, primary_key: u64, value: &SecondaryValue) {
        unsafe {
            match (self.kind, value) {
                (SecondaryKind::Idx64, SecondaryValue::U64(v)) => {
                    crate::intrinsics::db_idx64_store(scope, self.table, payer.0, primary_key, v);
                }
                (SecondaryKind::Idx128, SecondaryValue::U128(v)) => {
                    crate::intrinsics::db_idx128_store(scope, self.table, payer.0, primary_key, v);
                }
                (SecondaryKind::IdxDouble, SecondaryValue::F64(v)) => {
                    crate::intrinsics::db_idx_double_store(
                        scope,
                        self.table,
                        payer.0,
                        primary_key,
                        v,
                    );
                }
                (SecondaryKind::IdxLongDouble, SecondaryValue::F128(v)) => {
                    crate::intrinsics::db_idx_long_double_store(
                        scope,
                        self.table,
                        payer.0,
                        primary_key,
                        v,
                    );
                }
                (SecondaryKind::Idx256, SecondaryValue::Checksum256(c)) => {
                    crate::intrinsics::db_idx256_store(
                        scope,
                        self.table,
                        payer.0,
                        primary_key,
                        checksum_to_words(c).as_ptr(),
                        2,
                    );
                }
                _ => {
                    crate::check(false, "secondary key type mismatch");
                }
            }
        }
    }

    /// Update the secondary index value for a row. Like CDT, an unchanged key is
    /// left alone, which saves CPU and keeps its RAM payer.
    pub fn update(&self, payer: Name, primary_key: u64, value: &SecondaryValue) {
        unsafe {
            match (self.kind, value) {
                (SecondaryKind::Idx64, SecondaryValue::U64(v)) => {
                    let mut current: u64 = 0;
                    let itr = crate::intrinsics::db_idx64_find_primary(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        &mut current,
                        primary_key,
                    );
                    if itr >= 0 && current != *v {
                        crate::intrinsics::db_idx64_update(itr, payer.0, v);
                    }
                }
                (SecondaryKind::Idx128, SecondaryValue::U128(v)) => {
                    let mut current: u128 = 0;
                    let itr = crate::intrinsics::db_idx128_find_primary(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        &mut current,
                        primary_key,
                    );
                    if itr >= 0 && current != *v {
                        crate::intrinsics::db_idx128_update(itr, payer.0, v);
                    }
                }
                (SecondaryKind::IdxDouble, SecondaryValue::F64(v)) => {
                    let mut current: f64 = 0.0;
                    let itr = crate::intrinsics::db_idx_double_find_primary(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        &mut current,
                        primary_key,
                    );
                    if itr >= 0 && current.to_bits() != v.to_bits() {
                        crate::intrinsics::db_idx_double_update(itr, payer.0, v);
                    }
                }
                (SecondaryKind::IdxLongDouble, SecondaryValue::F128(v)) => {
                    let mut current: u128 = 0;
                    let itr = crate::intrinsics::db_idx_long_double_find_primary(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        &mut current,
                        primary_key,
                    );
                    if itr >= 0 && current != *v {
                        crate::intrinsics::db_idx_long_double_update(itr, payer.0, v);
                    }
                }
                (SecondaryKind::Idx256, SecondaryValue::Checksum256(c)) => {
                    let words = checksum_to_words(c);
                    let mut current = [0u128; 2];
                    let itr = crate::intrinsics::db_idx256_find_primary(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        current.as_mut_ptr(),
                        2,
                        primary_key,
                    );
                    if itr >= 0 && current != words {
                        crate::intrinsics::db_idx256_update(itr, payer.0, words.as_ptr(), 2);
                    }
                }
                _ => {
                    crate::check(false, "secondary key type mismatch");
                }
            }
        }
    }

    /// Remove the secondary index entry for a row.
    pub fn remove(&self, primary_key: u64) {
        unsafe {
            match self.kind {
                SecondaryKind::Idx64 => {
                    let mut current: u64 = 0;
                    let itr = crate::intrinsics::db_idx64_find_primary(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        &mut current,
                        primary_key,
                    );
                    if itr >= 0 {
                        crate::intrinsics::db_idx64_remove(itr);
                    }
                }
                SecondaryKind::Idx128 => {
                    let mut current: u128 = 0;
                    let itr = crate::intrinsics::db_idx128_find_primary(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        &mut current,
                        primary_key,
                    );
                    if itr >= 0 {
                        crate::intrinsics::db_idx128_remove(itr);
                    }
                }
                SecondaryKind::IdxDouble => {
                    let mut current: f64 = 0.0;
                    let itr = crate::intrinsics::db_idx_double_find_primary(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        &mut current,
                        primary_key,
                    );
                    if itr >= 0 {
                        crate::intrinsics::db_idx_double_remove(itr);
                    }
                }
                SecondaryKind::IdxLongDouble => {
                    let mut current: u128 = 0;
                    let itr = crate::intrinsics::db_idx_long_double_find_primary(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        &mut current,
                        primary_key,
                    );
                    if itr >= 0 {
                        crate::intrinsics::db_idx_long_double_remove(itr);
                    }
                }
                SecondaryKind::Idx256 => {
                    let mut current = [0u128; 2];
                    let itr = crate::intrinsics::db_idx256_find_primary(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        current.as_mut_ptr(),
                        2,
                        primary_key,
                    );
                    if itr >= 0 {
                        crate::intrinsics::db_idx256_remove(itr);
                    }
                }
            }
        }
    }

    /// Find a row by secondary key value. Returns the primary key if found.
    pub fn find(&self, value: &SecondaryValue) -> Option<u64> {
        let mut primary: u64 = 0;
        let itr = unsafe {
            match (self.kind, value) {
                (SecondaryKind::Idx64, SecondaryValue::U64(v)) => {
                    crate::intrinsics::db_idx64_find_secondary(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        v,
                        &mut primary,
                    )
                }
                (SecondaryKind::Idx128, SecondaryValue::U128(v)) => {
                    crate::intrinsics::db_idx128_find_secondary(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        v,
                        &mut primary,
                    )
                }
                (SecondaryKind::IdxDouble, SecondaryValue::F64(v)) => {
                    crate::intrinsics::db_idx_double_find_secondary(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        v,
                        &mut primary,
                    )
                }
                (SecondaryKind::IdxLongDouble, SecondaryValue::F128(v)) => {
                    crate::intrinsics::db_idx_long_double_find_secondary(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        v,
                        &mut primary,
                    )
                }
                (SecondaryKind::Idx256, SecondaryValue::Checksum256(c)) => {
                    crate::intrinsics::db_idx256_find_secondary(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        checksum_to_words(c).as_ptr(),
                        2,
                        &mut primary,
                    )
                }
                _ => -1,
            }
        };
        if itr < 0 {
            None
        } else {
            Some(primary)
        }
    }

    /// Lower-bound search on the secondary key. Returns the primary key of the
    /// first row whose secondary value >= the given value.
    pub fn lower_bound(&self, value: &mut SecondaryValue) -> Option<u64> {
        let mut primary: u64 = 0;
        let itr = unsafe {
            match (self.kind, value) {
                (SecondaryKind::Idx64, SecondaryValue::U64(v)) => {
                    crate::intrinsics::db_idx64_lowerbound(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        v,
                        &mut primary,
                    )
                }
                (SecondaryKind::Idx128, SecondaryValue::U128(v)) => {
                    crate::intrinsics::db_idx128_lowerbound(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        v,
                        &mut primary,
                    )
                }
                (SecondaryKind::IdxDouble, SecondaryValue::F64(v)) => {
                    crate::intrinsics::db_idx_double_lowerbound(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        v,
                        &mut primary,
                    )
                }
                (SecondaryKind::IdxLongDouble, SecondaryValue::F128(v)) => {
                    crate::intrinsics::db_idx_long_double_lowerbound(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        v,
                        &mut primary,
                    )
                }
                (SecondaryKind::Idx256, SecondaryValue::Checksum256(c)) => {
                    let mut words = checksum_to_words(c);
                    let itr = crate::intrinsics::db_idx256_lowerbound(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        words.as_mut_ptr(),
                        2,
                        &mut primary,
                    );
                    *c = words_to_checksum(&words);
                    itr
                }
                _ => -1,
            }
        };
        if itr < 0 {
            None
        } else {
            Some(primary)
        }
    }

    /// Upper-bound search on the secondary key.
    pub fn upper_bound(&self, value: &mut SecondaryValue) -> Option<u64> {
        let mut primary: u64 = 0;
        let itr = unsafe {
            match (self.kind, value) {
                (SecondaryKind::Idx64, SecondaryValue::U64(v)) => {
                    crate::intrinsics::db_idx64_upperbound(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        v,
                        &mut primary,
                    )
                }
                (SecondaryKind::Idx128, SecondaryValue::U128(v)) => {
                    crate::intrinsics::db_idx128_upperbound(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        v,
                        &mut primary,
                    )
                }
                (SecondaryKind::IdxDouble, SecondaryValue::F64(v)) => {
                    crate::intrinsics::db_idx_double_upperbound(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        v,
                        &mut primary,
                    )
                }
                (SecondaryKind::IdxLongDouble, SecondaryValue::F128(v)) => {
                    crate::intrinsics::db_idx_long_double_upperbound(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        v,
                        &mut primary,
                    )
                }
                (SecondaryKind::Idx256, SecondaryValue::Checksum256(c)) => {
                    let mut words = checksum_to_words(c);
                    let itr = crate::intrinsics::db_idx256_upperbound(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        words.as_mut_ptr(),
                        2,
                        &mut primary,
                    );
                    *c = words_to_checksum(&words);
                    itr
                }
                _ => -1,
            }
        };
        if itr < 0 {
            None
        } else {
            Some(primary)
        }
    }

    /// End-iterator sentinel for this secondary index. Negative values mean
    /// “the iterator just past the last row” (used to detect end of iteration).
    pub fn end_iterator(&self) -> i32 {
        unsafe {
            match self.kind {
                SecondaryKind::Idx64 => {
                    crate::intrinsics::db_idx64_end(self.code.0, self.scope.0, self.table)
                }
                SecondaryKind::Idx128 => {
                    crate::intrinsics::db_idx128_end(self.code.0, self.scope.0, self.table)
                }
                SecondaryKind::IdxDouble => {
                    crate::intrinsics::db_idx_double_end(self.code.0, self.scope.0, self.table)
                }
                SecondaryKind::IdxLongDouble => {
                    crate::intrinsics::db_idx_long_double_end(self.code.0, self.scope.0, self.table)
                }
                SecondaryKind::Idx256 => {
                    crate::intrinsics::db_idx256_end(self.code.0, self.scope.0, self.table)
                }
            }
        }
    }

    /// Advance an iterator forward by one. Returns the next iterator and writes
    /// the next primary key into `primary_out`.
    pub fn next(&self, iterator: i32, primary_out: &mut u64) -> i32 {
        unsafe {
            match self.kind {
                SecondaryKind::Idx64 => crate::intrinsics::db_idx64_next(iterator, primary_out),
                SecondaryKind::Idx128 => crate::intrinsics::db_idx128_next(iterator, primary_out),
                SecondaryKind::IdxDouble => {
                    crate::intrinsics::db_idx_double_next(iterator, primary_out)
                }
                SecondaryKind::IdxLongDouble => {
                    crate::intrinsics::db_idx_long_double_next(iterator, primary_out)
                }
                SecondaryKind::Idx256 => crate::intrinsics::db_idx256_next(iterator, primary_out),
            }
        }
    }

    /// Step an iterator backward by one.
    pub fn previous(&self, iterator: i32, primary_out: &mut u64) -> i32 {
        unsafe {
            match self.kind {
                SecondaryKind::Idx64 => crate::intrinsics::db_idx64_previous(iterator, primary_out),
                SecondaryKind::Idx128 => {
                    crate::intrinsics::db_idx128_previous(iterator, primary_out)
                }
                SecondaryKind::IdxDouble => {
                    crate::intrinsics::db_idx_double_previous(iterator, primary_out)
                }
                SecondaryKind::IdxLongDouble => {
                    crate::intrinsics::db_idx_long_double_previous(iterator, primary_out)
                }
                SecondaryKind::Idx256 => {
                    crate::intrinsics::db_idx256_previous(iterator, primary_out)
                }
            }
        }
    }

    /// Find the iterator and primary key for the first row whose secondary
    /// value is `>= value`. Returns the iterator (negative if past‑end) and the
    /// matched primary key.
    pub fn lower_bound_iter(&self, value: &mut SecondaryValue) -> (i32, u64) {
        let mut primary: u64 = 0;
        let itr = unsafe {
            match (self.kind, value) {
                (SecondaryKind::Idx64, SecondaryValue::U64(v)) => {
                    crate::intrinsics::db_idx64_lowerbound(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        v,
                        &mut primary,
                    )
                }
                (SecondaryKind::Idx128, SecondaryValue::U128(v)) => {
                    crate::intrinsics::db_idx128_lowerbound(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        v,
                        &mut primary,
                    )
                }
                (SecondaryKind::IdxDouble, SecondaryValue::F64(v)) => {
                    crate::intrinsics::db_idx_double_lowerbound(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        v,
                        &mut primary,
                    )
                }
                (SecondaryKind::IdxLongDouble, SecondaryValue::F128(v)) => {
                    crate::intrinsics::db_idx_long_double_lowerbound(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        v,
                        &mut primary,
                    )
                }
                (SecondaryKind::Idx256, SecondaryValue::Checksum256(c)) => {
                    let mut words = checksum_to_words(c);
                    let itr = crate::intrinsics::db_idx256_lowerbound(
                        self.code.0,
                        self.scope.0,
                        self.table,
                        words.as_mut_ptr(),
                        2,
                        &mut primary,
                    );
                    *c = words_to_checksum(&words);
                    itr
                }
                _ => -1,
            }
        };
        (itr, primary)
    }

    /// Iterate over every row in this secondary index in ascending key order,
    /// yielding the primary key for each entry.
    pub fn for_each_primary<F: FnMut(u64)>(&self, mut f: F) {
        let mut start_value = match self.kind {
            SecondaryKind::Idx64 => SecondaryValue::U64(0),
            SecondaryKind::Idx128 => SecondaryValue::U128(0),
            SecondaryKind::IdxDouble => SecondaryValue::F64(f64::MIN),
            SecondaryKind::IdxLongDouble => SecondaryValue::F128(0),
            SecondaryKind::Idx256 => SecondaryValue::Checksum256(crate::Checksum256::zero()),
        };
        let (mut itr, mut pk) = self.lower_bound_iter(&mut start_value);
        let end = self.end_iterator();
        while itr >= 0 && itr != end {
            f(pk);
            itr = self.next(itr, &mut pk);
        }
    }
}

// ————————————————————————————————————————————————————————
// PrimaryTable — multi-index table with secondary index support
// ————————————————————————————————————————————————————————

/// A typed multi-index table backed by the EOSIO `db_*_i64` intrinsics,
/// with support for secondary indexes.
///
/// # Type Parameters
/// - `T`: The row type (must implement `TableRow`).
pub struct PrimaryTable<T: TableRow> {
    /// The contract account (code).
    pub code: Name,
    /// The scope for this table.
    pub scope: Name,
    /// The table name.
    pub table: Name,
    _marker: core::marker::PhantomData<T>,
}

impl<T: TableRow> PrimaryTable<T> {
    pub const fn new(code: Name, scope: Name, table: Name) -> Self {
        Self {
            code,
            scope,
            table,
            _marker: core::marker::PhantomData,
        }
    }

    /// Get a secondary index handle for this table.
    ///
    /// - `index_num`: 0-based index number (first `#[secondary]` field = 0, second = 1, etc.)
    /// - `kind`: The secondary key type (`SecondaryKind::Idx64` or `SecondaryKind::Idx128`)
    pub fn secondary_index(&self, index_num: usize, kind: SecondaryKind) -> SecondaryIndex {
        SecondaryIndex::new(self.code, self.scope, self.table, index_num, kind)
    }

    /// Open a secondary index written by framework versions before the CDT
    /// layout fix. This is a migration-only escape hatch.
    pub fn legacy_secondary_index(&self, index_num: usize, kind: SecondaryKind) -> SecondaryIndex {
        SecondaryIndex::new_legacy(self.code, self.scope, self.table, index_num, kind)
    }

    /// Store a new row and all its secondary indexes. `payer` pays for the RAM.
    pub fn emplace(&self, payer: Name, row: &T) {
        let mut ds = DataStream::new(row.pack_size());
        row.pack(&mut ds);
        let data = ds.as_slice();
        unsafe {
            crate::intrinsics::db_store_i64(
                self.scope.0,
                self.table.0,
                payer.0,
                row.primary_key(),
                data.as_ptr(),
                data.len() as u32,
            );
        }
        // Store all secondary indexes
        let n = T::num_secondary_indexes();
        let pk = row.primary_key();
        for i in 0..n {
            let sec_value = row.secondary_key(i);
            let idx = SecondaryIndex::new(self.code, self.scope, self.table, i, sec_value.kind());
            idx.store(self.scope.0, payer, pk, &sec_value);
        }
    }

    /// Find a row by primary key. Returns `Some(row)` if found.
    pub fn find(&self, primary: u64) -> Option<T> {
        let itr = unsafe {
            crate::intrinsics::db_find_i64(self.code.0, self.scope.0, self.table.0, primary)
        };
        if itr < 0 {
            return None;
        }
        self.read_row(itr)
    }

    /// Find a row by a secondary index value.
    ///
    /// - `index_num`: 0-based secondary index number
    /// - `kind`: The key type for that index
    /// - `value`: The secondary key value to search for
    pub fn find_by_secondary(
        &self,
        index_num: usize,
        kind: SecondaryKind,
        value: &SecondaryValue,
    ) -> Option<T> {
        let idx = self.secondary_index(index_num, kind);
        let pk = idx.find(value)?;
        self.find(pk)
    }

    /// Update an existing row and all its secondary indexes.
    pub fn modify(&self, payer: Name, row: &T) {
        let itr = unsafe {
            crate::intrinsics::db_find_i64(
                self.code.0,
                self.scope.0,
                self.table.0,
                row.primary_key(),
            )
        };
        if itr < 0 {
            crate::check(false, "cannot modify missing multi_index row");
            return;
        }
        let mut ds = DataStream::new(row.pack_size());
        row.pack(&mut ds);
        let data = ds.as_slice();
        unsafe {
            crate::intrinsics::db_update_i64(itr, payer.0, data.as_ptr(), data.len() as u32);
        }
        // Update all secondary indexes
        let n = T::num_secondary_indexes();
        let pk = row.primary_key();
        for i in 0..n {
            let sec_value = row.secondary_key(i);
            let idx = SecondaryIndex::new(self.code, self.scope, self.table, i, sec_value.kind());
            idx.update(payer, pk, &sec_value);
        }
    }

    /// Erase a row and all its secondary indexes. Does nothing if it is missing.
    pub fn erase(&self, primary: u64) {
        if let Some(row) = self.find(primary) {
            self.erase_row(&row);
        }
    }

    /// Erase a row using a typed row reference (properly removes all secondary indexes).
    pub fn erase_row(&self, row: &T) {
        let pk = row.primary_key();
        let itr =
            unsafe { crate::intrinsics::db_find_i64(self.code.0, self.scope.0, self.table.0, pk) };
        if itr >= 0 {
            let n = T::num_secondary_indexes();
            for i in 0..n {
                let sec_value = row.secondary_key(i);
                let idx =
                    SecondaryIndex::new(self.code, self.scope, self.table, i, sec_value.kind());
                idx.remove(pk);
            }
            unsafe {
                crate::intrinsics::db_remove_i64(itr);
            }
        }
    }

    /// Check if a row with the given primary key exists.
    pub fn exists(&self, primary: u64) -> bool {
        let itr = unsafe {
            crate::intrinsics::db_find_i64(self.code.0, self.scope.0, self.table.0, primary)
        };
        itr >= 0
    }

    /// Lower-bound search: find the first row with primary key >= `primary`.
    pub fn lower_bound(&self, primary: u64) -> Option<T> {
        let itr = unsafe {
            crate::intrinsics::db_lowerbound_i64(self.code.0, self.scope.0, self.table.0, primary)
        };
        if itr < 0 {
            return None;
        }
        self.read_row(itr)
    }

    /// Upper-bound search: find the first row with primary key > `primary`.
    pub fn upper_bound(&self, primary: u64) -> Option<T> {
        let itr = unsafe {
            crate::intrinsics::db_upperbound_i64(self.code.0, self.scope.0, self.table.0, primary)
        };
        if itr < 0 {
            return None;
        }
        self.read_row(itr)
    }

    /// Returns the next available primary key for auto-increment usage.
    pub fn available_primary_key(&self) -> u64 {
        let end_itr =
            unsafe { crate::intrinsics::db_end_i64(self.code.0, self.scope.0, self.table.0) };
        // -1 means the table does not exist. An existing table has an end
        // iterator of -2 or lower, so `< 0` would always restart at key 0.
        if end_itr == -1 {
            return 0;
        }
        let mut primary: u64 = 0;
        let prev_itr = unsafe { crate::intrinsics::db_previous_i64(end_itr, &mut primary) };
        if prev_itr < 0 {
            return 0;
        }
        crate::check(
            primary < u64::MAX - 1,
            "next primary key in table is at autoincrement limit",
        );
        primary + 1
    }

    /// Iterate over all rows in the table, calling `f` for each row.
    /// Rows are visited in primary key order (ascending).
    pub fn for_each<F: FnMut(&T)>(&self, mut f: F) {
        let itr = unsafe {
            crate::intrinsics::db_lowerbound_i64(self.code.0, self.scope.0, self.table.0, 0)
        };
        if itr < 0 {
            return;
        }
        let end_itr =
            unsafe { crate::intrinsics::db_end_i64(self.code.0, self.scope.0, self.table.0) };
        let mut current = itr;
        while current >= 0 && current != end_itr {
            if let Some(row) = self.read_row(current) {
                f(&row);
            }
            let mut next_pk: u64 = 0;
            current = unsafe { crate::intrinsics::db_next_i64(current, &mut next_pk) };
        }
    }

    /// Get the first row in the table (lowest primary key).
    pub fn first(&self) -> Option<T> {
        self.lower_bound(0)
    }

    fn read_row(&self, itr: i32) -> Option<T> {
        // SAFETY: db_get_i64 with null ptr + len=0 returns the row size without writing.
        let size = unsafe { crate::intrinsics::db_get_i64(itr, core::ptr::null_mut(), 0) };
        if size <= 0 {
            return None;
        }
        let mut buf = alloc::vec![0u8; size as usize];
        // SAFETY: buf is valid for `size` bytes (checked above), itr is a valid iterator.
        unsafe {
            crate::intrinsics::db_get_i64(itr, buf.as_mut_ptr(), size as u32);
        }
        let mut ds = DataStream::from_bytes(buf.as_slice());
        let row = T::try_unpack(&mut ds).unwrap_or_else(|err| err.abort());
        ds.ensure_finished().unwrap_or_else(|err| err.abort());
        Some(row)
    }

    /// Rebuild all secondary entries from the pre-2.0 layout into CDT layout.
    ///
    /// Call this once, in an authorized migration action, before any writes are
    /// made with the new layout. Primary rows are not changed. For each row,
    /// all legacy entries are removed before any CDT entries are created so
    /// overlapping physical table numbers are migrated safely. Large tables
    /// should use [`Self::migrate_legacy_secondary_indexes_batch`].
    pub fn migrate_legacy_secondary_indexes(&self, payer: Name) {
        let _ = self.migrate_legacy_secondary_indexes_batch(payer, 0, usize::MAX);
    }

    /// Migrate at most `max_rows` legacy secondary-index entries, starting at
    /// the first primary key `>= start_primary`. Returns the next primary key
    /// to pass on a subsequent action, or `None` when migration is complete.
    pub fn migrate_legacy_secondary_indexes_batch(
        &self,
        payer: Name,
        start_primary: u64,
        max_rows: usize,
    ) -> Option<u64> {
        let count = T::num_secondary_indexes();
        crate::check(
            count <= 16,
            "multi_index supports at most 16 secondary indexes",
        );
        crate::check(
            max_rows > 0,
            "secondary index migration batch must not be empty",
        );
        if count == 0 {
            return None;
        }

        let mut iterator = unsafe {
            crate::intrinsics::db_lowerbound_i64(
                self.code.0,
                self.scope.0,
                self.table.0,
                start_primary,
            )
        };
        if iterator < 0 {
            return None;
        }
        let end = unsafe { crate::intrinsics::db_end_i64(self.code.0, self.scope.0, self.table.0) };
        let mut processed = 0usize;

        while iterator >= 0 && iterator != end && processed < max_rows {
            let row = match self.read_row(iterator) {
                Some(row) => row,
                None => {
                    crate::check(false, "failed to read row during index migration");
                    return None;
                }
            };
            let primary = row.primary_key();
            let mut keys = alloc::vec::Vec::with_capacity(count);
            for index_num in 0..count {
                keys.push(row.secondary_key(index_num));
            }

            for (index_num, key) in keys.iter().enumerate() {
                SecondaryIndex::new_legacy(
                    self.code,
                    self.scope,
                    self.table,
                    index_num,
                    key.kind(),
                )
                .remove(primary);
            }
            for (index_num, key) in keys.iter().enumerate() {
                SecondaryIndex::new(self.code, self.scope, self.table, index_num, key.kind())
                    .store(self.scope.0, payer, primary, key);
            }

            processed += 1;
            let mut next_primary = 0u64;
            iterator = unsafe { crate::intrinsics::db_next_i64(iterator, &mut next_primary) };
            if iterator < 0 || iterator == end {
                return None;
            }
            if processed == max_rows {
                return Some(next_primary);
            }
        }
        None
    }

    /// Erase **all** rows in this table without deserializing any row data.
    ///
    /// This uses raw DB intrinsics to iterate backwards from the end sentinel
    /// and remove each row by iterator. All supported secondary-index kinds are
    /// cleaned up by primary key for each configured index slot.
    ///
    /// Safe to call even when the on-chain row binary layout has changed —
    /// no `Unpack` is ever invoked.
    pub fn clear_all(&self) {
        let num_sec = T::num_secondary_indexes();
        loop {
            // db_end_i64 returns -1 if the table does not exist.
            // A valid end sentinel is always < -1 (e.g. -2, -3, ...).
            let end =
                unsafe { crate::intrinsics::db_end_i64(self.code.0, self.scope.0, self.table.0) };
            if end == -1 {
                break; // table does not exist (or all rows deleted)
            }
            let mut pk: u64 = 0;
            let itr = unsafe { crate::intrinsics::db_previous_i64(end, &mut pk) };
            if itr < 0 {
                break; // no rows left
            }
            // Remove secondary indexes by primary key (try all kinds)
            for i in 0..num_sec {
                let idx64 =
                    SecondaryIndex::new(self.code, self.scope, self.table, i, SecondaryKind::Idx64);
                idx64.remove(pk);
                let idx128 = SecondaryIndex::new(
                    self.code,
                    self.scope,
                    self.table,
                    i,
                    SecondaryKind::Idx128,
                );
                idx128.remove(pk);
                let idxd = SecondaryIndex::new(
                    self.code,
                    self.scope,
                    self.table,
                    i,
                    SecondaryKind::IdxDouble,
                );
                idxd.remove(pk);
                let idxld = SecondaryIndex::new(
                    self.code,
                    self.scope,
                    self.table,
                    i,
                    SecondaryKind::IdxLongDouble,
                );
                idxld.remove(pk);
                let idx256 = SecondaryIndex::new(
                    self.code,
                    self.scope,
                    self.table,
                    i,
                    SecondaryKind::Idx256,
                );
                idx256.remove(pk);
            }
            unsafe {
                crate::intrinsics::db_remove_i64(itr);
            }
        }
    }
}

/// Erase **all** primary rows in a table without needing any type information.
///
/// This is a raw, type-agnostic version of `PrimaryTable::clear_all()`.
/// It does **not** clean up secondary index entries — use this only for
/// admin / debug deletion where orphaned secondaries are acceptable.
pub fn raw_clear_table(code: Name, scope: Name, table: Name) {
    loop {
        let end = unsafe { crate::intrinsics::db_end_i64(code.0, scope.0, table.0) };
        if end == -1 {
            break;
        }
        let mut pk: u64 = 0;
        let itr = unsafe { crate::intrinsics::db_previous_i64(end, &mut pk) };
        if itr < 0 {
            break;
        }
        unsafe {
            crate::intrinsics::db_remove_i64(itr);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksum_keys_use_cdt_big_endian_words() {
        let mut bytes = [0u8; 32];
        for (index, byte) in bytes.iter_mut().enumerate() {
            *byte = index as u8;
        }
        let words = checksum_to_words(&crate::Checksum256(bytes));
        assert_eq!(words[0], 0x000102030405060708090a0b0c0d0e0f);
        assert_eq!(words[1], 0x101112131415161718191a1b1c1d1e1f);
        assert!(words_to_checksum(&words).0 == bytes);
    }

    #[test]
    fn secondary_table_names_match_cdt_low_nibble_layout() {
        let primary = Name::from_str("accounts");
        assert_eq!(primary.raw() & 0x0f, 0);
        assert_eq!(secondary_table_name(primary, 0), primary.raw());
        assert_eq!(secondary_table_name(primary, 1), primary.raw() | 1);
        assert_eq!(secondary_table_name(primary, 15), primary.raw() | 15);
    }
}
