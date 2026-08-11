//! CDT-compatible authorization introspection APIs.

use alloc::vec::Vec;

use crate::{DataStream, Microseconds, Name, Pack, PermissionLevel, PublicKey, TimePoint};

mod ffi {
    extern "C" {
        pub fn check_transaction_authorization(
            transaction: *const u8,
            transaction_size: u32,
            public_keys: *const u8,
            public_keys_size: u32,
            permissions: *const u8,
            permissions_size: u32,
        ) -> i32;
        pub fn check_permission_authorization(
            account: u64,
            permission: u64,
            public_keys: *const u8,
            public_keys_size: u32,
            permissions: *const u8,
            permissions_size: u32,
            delay_us: u64,
        ) -> i32;
        pub fn get_permission_last_used(account: u64, permission: u64) -> i64;
        pub fn get_account_creation_time(account: u64) -> i64;
    }
}

fn pack_value<T: Pack>(value: &T) -> Vec<u8> {
    let mut ds = DataStream::new(value.pack_size());
    value.pack(&mut ds);
    ds.into_bytes()
}

fn pack_slice<T: Pack>(values: &[T]) -> Vec<u8> {
    if values.is_empty() {
        return Vec::new();
    }
    let mut ds = DataStream::new(5 + values.iter().map(Pack::pack_size).sum::<usize>());
    crate::serialize::try_pack_varuint32(&mut ds, values.len() as u32)
        .unwrap_or_else(|error| error.abort());
    for value in values {
        value.pack(&mut ds);
    }
    ds.into_bytes()
}

fn optional_ptr(bytes: &[u8]) -> *const u8 {
    if bytes.is_empty() {
        core::ptr::null()
    } else {
        bytes.as_ptr()
    }
}

/// Check a packed transaction against explicitly provided keys and permissions.
pub fn check_transaction_authorization<T: Pack>(
    transaction: &T,
    provided_permissions: &[PermissionLevel],
    provided_keys: &[PublicKey],
) -> bool {
    let transaction = pack_value(transaction);
    let keys = pack_slice(provided_keys);
    let permissions = pack_slice(provided_permissions);
    unsafe {
        ffi::check_transaction_authorization(
            transaction.as_ptr(),
            transaction.len() as u32,
            optional_ptr(keys.as_slice()),
            keys.len() as u32,
            optional_ptr(permissions.as_slice()),
            permissions.len() as u32,
        ) > 0
    }
}

/// Check whether keys, permissions and delay satisfy one account permission.
pub fn check_permission_authorization(
    account: Name,
    permission: Name,
    provided_keys: &[PublicKey],
    provided_permissions: &[PermissionLevel],
    provided_delay: Microseconds,
) -> bool {
    crate::check(provided_delay.0 >= 0, "negative delay is not allowed");
    let keys = pack_slice(provided_keys);
    let permissions = pack_slice(provided_permissions);
    unsafe {
        ffi::check_permission_authorization(
            account.0,
            permission.0,
            optional_ptr(keys.as_slice()),
            keys.len() as u32,
            optional_ptr(permissions.as_slice()),
            permissions.len() as u32,
            provided_delay.0 as u64,
        ) > 0
    }
}

/// Last time a permission was used, in microseconds since Unix epoch.
pub fn permission_last_used(account: Name, permission: Name) -> TimePoint {
    TimePoint(unsafe { ffi::get_permission_last_used(account.0, permission.0) })
}

/// Account creation time, in microseconds since Unix epoch.
pub fn account_creation_time(account: Name) -> TimePoint {
    TimePoint(unsafe { ffi::get_account_creation_time(account.0) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authorization_vectors_use_cdt_varuint_prefixes() {
        let permissions = [PermissionLevel::active(Name::from_str("alice")); 130];
        let packed = pack_slice(&permissions);
        assert_eq!(&packed[..2], &[0x82, 0x01]);
        assert_eq!(packed.len(), 2 + permissions.len() * 16);
        assert!(pack_slice::<PermissionLevel>(&[]).is_empty());
    }
}
