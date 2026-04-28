//! `Singleton` — a one-row table helper.
//!
//! Mirrors the EOSIO CDT `eosio::singleton<table_name, T>` pattern: a fixed
//! singleton row stored under a known primary key (the table name itself), used
//! for global contract config / state.

use crate::name::Name;
use crate::serialize::{Pack, Unpack};
use crate::table::{PrimaryTable, TableRow};

/// A typed singleton table — exactly zero or one row, keyed by the table name.
///
/// Internally stores the value as a single row whose primary key is the
/// table name's `u64` value.
pub struct Singleton<T: Pack + Unpack + Clone> {
    table: PrimaryTable<SingletonRow<T>>,
    pk: u64,
}

/// Wrapper row used by `Singleton<T>`. The on-chain layout is just the inner
/// `T` packed with a fixed primary key, identical to how the C++ singleton
/// stores its value.
#[derive(Clone)]
pub struct SingletonRow<T: Pack + Unpack + Clone> {
    pub pk: u64,
    pub value: T,
}

impl<T: Pack + Unpack + Clone> Pack for SingletonRow<T> {
    fn pack_size(&self) -> usize {
        // Singleton stores only the value — the primary key is implicit (the
        // table name). This matches CDT `eosio::singleton`.
        self.value.pack_size()
    }

    fn try_pack(&self, ds: &mut crate::serialize::DataStream) -> crate::serialize::Result<()> {
        self.value.try_pack(ds)
    }
}

impl<T: Pack + Unpack + Clone> Unpack for SingletonRow<T> {
    fn try_unpack(ds: &mut crate::serialize::DataStream) -> crate::serialize::Result<Self> {
        Ok(Self {
            pk: 0,
            value: T::try_unpack(ds)?,
        })
    }
}

impl<T: Pack + Unpack + Clone> TableRow for SingletonRow<T> {
    fn primary_key(&self) -> u64 {
        self.pk
    }
}

impl<T: Pack + Unpack + Clone> Singleton<T> {
    /// Create a singleton handle. `code` is the contract account, `scope` is
    /// the table scope, and `table` is the table name (also serves as the
    /// primary key).
    pub const fn new(code: Name, scope: Name, table: Name) -> Self {
        Self {
            table: PrimaryTable::<SingletonRow<T>>::new(code, scope, table),
            pk: table.0,
        }
    }

    /// Returns true if the singleton has been written.
    pub fn exists(&self) -> bool {
        self.table.exists(self.pk)
    }

    /// Read the current value, or `None` if the singleton has never been set.
    pub fn get(&self) -> Option<T> {
        self.table.find(self.pk).map(|row| row.value)
    }

    /// Read the current value, aborting the transaction if absent.
    pub fn get_or_abort(&self, msg: &str) -> T {
        match self.get() {
            Some(v) => v,
            None => {
                crate::check(false, msg);
                // SAFETY: `crate::check(false, ...)` aborts the transaction.
                unsafe { core::hint::unreachable_unchecked() }
            }
        }
    }

    /// Write the value (creates or updates). `payer` pays for RAM.
    pub fn set(&self, value: T, payer: Name) {
        let row = SingletonRow {
            pk: self.pk,
            value,
        };
        if self.table.exists(self.pk) {
            self.table.modify(payer, &row);
        } else {
            self.table.emplace(payer, &row);
        }
    }

    /// Delete the singleton row.
    pub fn remove(&self) {
        if self.table.exists(self.pk) {
            self.table.erase(self.pk);
        }
    }
}
