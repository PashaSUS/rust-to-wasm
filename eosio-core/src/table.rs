use crate::name::Name;
use crate::serialize::{Pack, Unpack, DataStream};

/// Trait that table row types must implement.
pub trait TableRow: Pack + Unpack {
    /// Return the primary key for this row.
    fn primary_key(&self) -> u64;
}

/// A typed multi-index table backed by the EOSIO `db_*_i64` intrinsics.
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

    /// Store a new row. `payer` pays for the RAM.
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

    /// Update an existing row found by primary key.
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
    }

    /// Erase a row by primary key.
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
    ///
    /// Uses `db_end_i64` + `db_previous_i64` to find the highest existing key,
    /// then returns `highest + 1`. Returns `0` for an empty table.
    ///
    /// This mirrors the C++ `multi_index::available_primary_key()` behavior.
    pub fn available_primary_key(&self) -> u64 {
        let end_itr = unsafe {
            crate::intrinsics::db_end_i64(
                self.code.0,
                self.scope.0,
                self.table.0,
            )
        };
        // If end_itr < 0, the table is empty — start at 0
        if end_itr < 0 {
            return 0;
        }
        // db_previous from end gives us the last (highest) row
        let mut primary: u64 = 0;
        let prev_itr = unsafe {
            crate::intrinsics::db_previous_i64(end_itr, &mut primary)
        };
        if prev_itr < 0 {
            // Table exists but is empty
            return 0;
        }
        // Next available key is one past the highest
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
        // First call with 0 length to get the actual size
        let size = unsafe {
            crate::intrinsics::db_get_i64(itr, core::ptr::null_mut(), 0)
        };
        if size <= 0 {
            return None;
        }
        // Abort if row is too large for our buffer
        crate::check(size <= 1024, "table row too large");
        let mut buf = [0u8; 1024];
        unsafe {
            crate::intrinsics::db_get_i64(itr, buf.as_mut_ptr(), size as u32);
        }
        let mut ds = DataStream::from_bytes(&buf[..size as usize]);
        Some(T::unpack(&mut ds))
    }
}
