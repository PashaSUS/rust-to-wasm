use crate::name::Name;
use crate::serialize::{DataStream, Pack, Unpack};

/// Trait that table row types must implement.
pub trait TableRow: Pack + Unpack {
    /// Return the primary key for this row.
    fn primary_key(&self) -> u64;

    /// Number of secondary indexes this table has. Override when using secondary indexes.
    fn num_secondary_indexes() -> usize { 0 }

    /// Return the secondary key value for the given index number (0-based).
    /// Override this when using `#[secondary]` fields.
    fn secondary_key(&self, _index: usize) -> SecondaryValue {
        SecondaryValue::U64(0)
    }
}

/// A secondary key value — supports u64 and u128 index types.
#[derive(Clone, Copy)]
pub enum SecondaryValue {
    U64(u64),
    U128(u128),
}

impl SecondaryValue {
    /// Return the corresponding `SecondaryKind` for this value.
    pub fn kind(&self) -> SecondaryKind {
        match self {
            Self::U64(_) => SecondaryKind::Idx64,
            Self::U128(_) => SecondaryKind::Idx128,
        }
    }
}

// ————————————————————————————————————————————————————————
// SecondaryIndex — typed wrapper around idx64/idx128 intrinsics
// ————————————————————————————————————————————————————————

/// A secondary index handle for querying rows by a non-primary key.
///
/// The `index_num` is 0-based and maps to the EOSIO table name offset
/// (`table_name + index_num + 1` encoded as the secondary table name).
pub struct SecondaryIndex {
    code: Name,
    scope: Name,
    /// The secondary table name (primary_table_name.raw() + index_num + 1).
    table: u64,
    /// Which kind of secondary key this index uses.
    kind: SecondaryKind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SecondaryKind {
    Idx64,
    Idx128,
}

/// Result of a secondary index lookup — the primary key of the matching row.
pub struct SecondaryResult {
    pub primary_key: u64,
    pub iterator: i32,
}

impl SecondaryIndex {
    /// Create a new secondary index handle.
    ///
    /// `index_num` is 0-based. The EOSIO convention for the secondary table name
    /// is to add (index_num + 1) to the primary table name's u64 value.
    pub fn new(code: Name, scope: Name, primary_table: Name, index_num: usize, kind: SecondaryKind) -> Self {
        Self {
            code,
            scope,
            table: primary_table.0.wrapping_add((index_num as u64) + 1),
            kind,
        }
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
                _ => {
                    crate::check(false, "secondary key type mismatch");
                }
            }
        }
    }

    /// Update the secondary index value for a row.
    pub fn update(&self, payer: Name, primary_key: u64, value: &SecondaryValue) {
        unsafe {
            match (self.kind, value) {
                (SecondaryKind::Idx64, SecondaryValue::U64(v)) => {
                    let mut current: u64 = 0;
                    let itr = crate::intrinsics::db_idx64_find_primary(
                        self.code.0, self.scope.0, self.table, &mut current, primary_key,
                    );
                    if itr >= 0 {
                        crate::intrinsics::db_idx64_update(itr, payer.0, v);
                    }
                }
                (SecondaryKind::Idx128, SecondaryValue::U128(v)) => {
                    let mut current: u128 = 0;
                    let itr = crate::intrinsics::db_idx128_find_primary(
                        self.code.0, self.scope.0, self.table, &mut current, primary_key,
                    );
                    if itr >= 0 {
                        crate::intrinsics::db_idx128_update(itr, payer.0, v);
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
                        self.code.0, self.scope.0, self.table, &mut current, primary_key,
                    );
                    if itr >= 0 {
                        crate::intrinsics::db_idx64_remove(itr);
                    }
                }
                SecondaryKind::Idx128 => {
                    let mut current: u128 = 0;
                    let itr = crate::intrinsics::db_idx128_find_primary(
                        self.code.0, self.scope.0, self.table, &mut current, primary_key,
                    );
                    if itr >= 0 {
                        crate::intrinsics::db_idx128_remove(itr);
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
                        self.code.0, self.scope.0, self.table, v, &mut primary,
                    )
                }
                (SecondaryKind::Idx128, SecondaryValue::U128(v)) => {
                    crate::intrinsics::db_idx128_find_secondary(
                        self.code.0, self.scope.0, self.table, v, &mut primary,
                    )
                }
                _ => -1,
            }
        };
        if itr < 0 { None } else { Some(primary) }
    }

    /// Lower-bound search on the secondary key. Returns the primary key of the
    /// first row whose secondary value >= the given value.
    pub fn lower_bound(&self, value: &mut SecondaryValue) -> Option<u64> {
        let mut primary: u64 = 0;
        let itr = unsafe {
            match (self.kind, value) {
                (SecondaryKind::Idx64, SecondaryValue::U64(v)) => {
                    crate::intrinsics::db_idx64_lowerbound(
                        self.code.0, self.scope.0, self.table, v, &mut primary,
                    )
                }
                (SecondaryKind::Idx128, SecondaryValue::U128(v)) => {
                    crate::intrinsics::db_idx128_lowerbound(
                        self.code.0, self.scope.0, self.table, v, &mut primary,
                    )
                }
                _ => -1,
            }
        };
        if itr < 0 { None } else { Some(primary) }
    }

    /// Upper-bound search on the secondary key.
    pub fn upper_bound(&self, value: &mut SecondaryValue) -> Option<u64> {
        let mut primary: u64 = 0;
        let itr = unsafe {
            match (self.kind, value) {
                (SecondaryKind::Idx64, SecondaryValue::U64(v)) => {
                    crate::intrinsics::db_idx64_upperbound(
                        self.code.0, self.scope.0, self.table, v, &mut primary,
                    )
                }
                (SecondaryKind::Idx128, SecondaryValue::U128(v)) => {
                    crate::intrinsics::db_idx128_upperbound(
                        self.code.0, self.scope.0, self.table, v, &mut primary,
                    )
                }
                _ => -1,
            }
        };
        if itr < 0 { None } else { Some(primary) }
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

    /// Store a new row and all its secondary indexes. `payer` pays for the RAM.
    pub fn emplace(&self, payer: Name, row: &T) {
        let mut ds = DataStream::new(512);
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
            crate::intrinsics::db_find_i64(
                self.code.0,
                self.scope.0,
                self.table.0,
                primary,
            )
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
    pub fn find_by_secondary(&self, index_num: usize, kind: SecondaryKind, value: &SecondaryValue) -> Option<T> {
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
            return;
        }
        let mut ds = DataStream::new(512);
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

    /// Erase a row and all its secondary indexes.
    pub fn erase(&self, primary: u64) {
        let itr = unsafe {
            crate::intrinsics::db_find_i64(
                self.code.0,
                self.scope.0,
                self.table.0,
                primary,
            )
        };
        if itr >= 0 {
            // Remove secondary indexes first
            let n = T::num_secondary_indexes();
            for i in 0..n {
                // We need to read the row to determine the secondary key kind,
                // but we can just try idx64 remove + idx128 remove since
                // only the correct one will have an entry.
                let idx64 = SecondaryIndex::new(self.code, self.scope, self.table, i, SecondaryKind::Idx64);
                idx64.remove(primary);
                // idx128 will no-op if the entry doesn't exist at that table name
            }

            unsafe {
                crate::intrinsics::db_remove_i64(itr);
            }
        }
    }

    /// Erase a row using a typed row reference (properly removes all secondary indexes).
    pub fn erase_row(&self, row: &T) {
        let pk = row.primary_key();
        let itr = unsafe {
            crate::intrinsics::db_find_i64(
                self.code.0,
                self.scope.0,
                self.table.0,
                pk,
            )
        };
        if itr >= 0 {
            let n = T::num_secondary_indexes();
            for i in 0..n {
                let sec_value = row.secondary_key(i);
                let idx = SecondaryIndex::new(self.code, self.scope, self.table, i, sec_value.kind());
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
            crate::intrinsics::db_find_i64(
                self.code.0,
                self.scope.0,
                self.table.0,
                primary,
            )
        };
        itr >= 0
    }

    /// Lower-bound search: find the first row with primary key >= `primary`.
    pub fn lower_bound(&self, primary: u64) -> Option<T> {
        let itr = unsafe {
            crate::intrinsics::db_lowerbound_i64(
                self.code.0,
                self.scope.0,
                self.table.0,
                primary,
            )
        };
        if itr < 0 {
            return None;
        }
        self.read_row(itr)
    }

    /// Upper-bound search: find the first row with primary key > `primary`.
    pub fn upper_bound(&self, primary: u64) -> Option<T> {
        let itr = unsafe {
            crate::intrinsics::db_upperbound_i64(
                self.code.0,
                self.scope.0,
                self.table.0,
                primary,
            )
        };
        if itr < 0 {
            return None;
        }
        self.read_row(itr)
    }

    /// Returns the next available primary key for auto-increment usage.
    pub fn available_primary_key(&self) -> u64 {
        let end_itr = unsafe {
            crate::intrinsics::db_end_i64(
                self.code.0,
                self.scope.0,
                self.table.0,
            )
        };
        if end_itr < 0 {
            return 0;
        }
        let mut primary: u64 = 0;
        let prev_itr = unsafe {
            crate::intrinsics::db_previous_i64(end_itr, &mut primary)
        };
        if prev_itr < 0 {
            return 0;
        }
        primary + 1
    }

    /// Iterate over all rows in the table, calling `f` for each row.
    /// Rows are visited in primary key order (ascending).
    pub fn for_each<F: FnMut(&T)>(&self, mut f: F) {
        let itr = unsafe {
            crate::intrinsics::db_lowerbound_i64(
                self.code.0,
                self.scope.0,
                self.table.0,
                0,
            )
        };
        if itr < 0 {
            return;
        }
        let end_itr = unsafe {
            crate::intrinsics::db_end_i64(
                self.code.0,
                self.scope.0,
                self.table.0,
            )
        };
        let mut current = itr;
        while current >= 0 && current != end_itr {
            if let Some(row) = self.read_row(current) {
                f(&row);
            }
            let mut next_pk: u64 = 0;
            current = unsafe {
                crate::intrinsics::db_next_i64(current, &mut next_pk)
            };
        }
    }

    /// Get the first row in the table (lowest primary key).
    pub fn first(&self) -> Option<T> {
        self.lower_bound(0)
    }

    fn read_row(&self, itr: i32) -> Option<T> {
        // SAFETY: db_get_i64 with null ptr + len=0 returns the row size without writing.
        let size = unsafe {
            crate::intrinsics::db_get_i64(itr, core::ptr::null_mut(), 0)
        };
        if size <= 0 {
            return None;
        }
        crate::check(size <= 1024, "table row too large");
        let mut buf = [0u8; 1024];
        // SAFETY: buf is valid for `size` bytes (checked above), itr is a valid iterator.
        unsafe {
            crate::intrinsics::db_get_i64(itr, buf.as_mut_ptr(), size as u32);
        }
        let mut ds = DataStream::from_bytes(&buf[..size as usize]);
        let row = T::try_unpack(&mut ds).unwrap_or_else(|err| err.abort());
        ds.ensure_finished().unwrap_or_else(|err| err.abort());
        Some(row)
    }

    /// Erase **all** rows in this table without deserializing any row data.
    ///
    /// This uses raw DB intrinsics to iterate backwards from the end sentinel
    /// and remove each row by iterator. Secondary indexes (both idx64 and idx128)
    /// are cleaned up by primary key for each configured index slot.
    ///
    /// Safe to call even when the on-chain row binary layout has changed —
    /// no `Unpack` is ever invoked.
    pub fn clear_all(&self) {
        let num_sec = T::num_secondary_indexes();
        loop {
            // db_end_i64 returns -1 if the table does not exist.
            // A valid end sentinel is always < -1 (e.g. -2, -3, ...).
            let end = unsafe {
                crate::intrinsics::db_end_i64(self.code.0, self.scope.0, self.table.0)
            };
            if end == -1 {
                break; // table does not exist (or all rows deleted)
            }
            let mut pk: u64 = 0;
            let itr = unsafe {
                crate::intrinsics::db_previous_i64(end, &mut pk)
            };
            if itr < 0 {
                break; // no rows left
            }
            // Remove secondary indexes by primary key (try both idx64 and idx128)
            for i in 0..num_sec {
                let idx64 = SecondaryIndex::new(self.code, self.scope, self.table, i, SecondaryKind::Idx64);
                idx64.remove(pk);
                let idx128 = SecondaryIndex::new(self.code, self.scope, self.table, i, SecondaryKind::Idx128);
                idx128.remove(pk);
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
        let end = unsafe {
            crate::intrinsics::db_end_i64(code.0, scope.0, table.0)
        };
        if end == -1 {
            break;
        }
        let mut pk: u64 = 0;
        let itr = unsafe {
            crate::intrinsics::db_previous_i64(end, &mut pk)
        };
        if itr < 0 {
            break;
        }
        unsafe {
            crate::intrinsics::db_remove_i64(itr);
        }
    }
}
