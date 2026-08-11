//! WAX-CDT privileged host APIs.
//!
//! These calls succeed only for contracts authorized by chain governance. The
//! packed helpers preserve forward compatibility with parameter/schedule types
//! without baking a particular node version's structures into this crate.

use alloc::vec::Vec;

use crate::{Checksum256, Name};

mod ffi {
    extern "C" {
        pub fn is_privileged(account: u64) -> bool;
        pub fn get_resource_limits(
            account: u64,
            ram_bytes: *mut i64,
            net_weight: *mut i64,
            cpu_weight: *mut i64,
        );
        pub fn set_resource_limits(account: u64, ram_bytes: i64, net_weight: i64, cpu_weight: i64);
        pub fn set_privileged(account: u64, is_privileged: bool);
        pub fn set_blockchain_parameters_packed(data: *const u8, data_len: u32);
        pub fn get_blockchain_parameters_packed(data: *mut u8, data_len: u32) -> u32;
        pub fn set_proposed_producers(data: *const u8, data_len: u32) -> i64;
        pub fn set_proposed_producers_ex(format: u64, data: *const u8, data_len: u32) -> i64;
        pub fn preactivate_feature(feature_digest: *const u8);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResourceLimits {
    pub ram_bytes: i64,
    pub net_weight: i64,
    pub cpu_weight: i64,
}

pub fn is_privileged(account: Name) -> bool {
    unsafe { ffi::is_privileged(account.raw()) }
}

pub fn resource_limits(account: Name) -> ResourceLimits {
    let mut limits = ResourceLimits::default();
    unsafe {
        ffi::get_resource_limits(
            account.raw(),
            &mut limits.ram_bytes,
            &mut limits.net_weight,
            &mut limits.cpu_weight,
        );
    }
    limits
}

pub fn set_resource_limits(account: Name, limits: ResourceLimits) {
    unsafe {
        ffi::set_resource_limits(
            account.raw(),
            limits.ram_bytes,
            limits.net_weight,
            limits.cpu_weight,
        );
    }
}

pub fn set_privileged(account: Name, privileged: bool) {
    unsafe { ffi::set_privileged(account.raw(), privileged) }
}

/// Set the wire-packed `blockchain_parameters` value expected by the node.
pub fn set_blockchain_parameters_packed(data: &[u8]) {
    unsafe { ffi::set_blockchain_parameters_packed(data.as_ptr(), data.len() as u32) }
}

/// Retrieve the node's wire-packed `blockchain_parameters` value.
pub fn blockchain_parameters_packed() -> Vec<u8> {
    let required = unsafe { ffi::get_blockchain_parameters_packed(core::ptr::null_mut(), 0) };
    let mut data = alloc::vec![0u8; required as usize];
    let written = unsafe { ffi::get_blockchain_parameters_packed(data.as_mut_ptr(), required) };
    crate::check(written <= required, "invalid blockchain parameters size");
    data.truncate(written as usize);
    data
}

/// Propose legacy producer-key data already encoded in CDT wire format.
pub fn set_proposed_producers_packed(data: &[u8]) -> Option<u64> {
    proposal_result(unsafe { ffi::set_proposed_producers(data.as_ptr(), data.len() as u32) })
}

/// Propose producer data in a node-defined format (`1` is producer authorities in CDT 4.1).
pub fn set_proposed_producers_ex_packed(format: u64, data: &[u8]) -> Option<u64> {
    proposal_result(unsafe {
        ffi::set_proposed_producers_ex(format, data.as_ptr(), data.len() as u32)
    })
}

pub fn preactivate_feature(feature_digest: &Checksum256) {
    #[repr(C, align(16))]
    struct AlignedChecksum([u8; 32]);

    let aligned = AlignedChecksum(feature_digest.0);
    unsafe { ffi::preactivate_feature(aligned.0.as_ptr()) }
}

fn proposal_result(value: i64) -> Option<u64> {
    if value < 0 {
        None
    } else {
        Some(value as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proposal_versions_match_cdt_optional_semantics() {
        assert_eq!(proposal_result(-1), None);
        assert_eq!(proposal_result(0), Some(0));
        assert_eq!(proposal_result(9), Some(9));
    }
}
