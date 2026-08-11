//! Crypto-extension intrinsics exposed by WAX-CDT 4.1.
//!
//! Chain protocol features must be active before a contract imports these host
//! functions. Status-returning operations preserve CDT's `0` success / `-1`
//! failure convention.

use crate::Checksum256;

mod ffi {
    extern "C" {
        pub fn alt_bn128_add(
            op1: *const u8,
            op1_len: u32,
            op2: *const u8,
            op2_len: u32,
            result: *mut u8,
            result_len: u32,
        ) -> i32;
        pub fn alt_bn128_mul(
            point: *const u8,
            point_len: u32,
            scalar: *const u8,
            scalar_len: u32,
            result: *mut u8,
            result_len: u32,
        ) -> i32;
        pub fn alt_bn128_pair(pairs: *const u8, pairs_len: u32) -> i32;
        pub fn mod_exp(
            base: *const u8,
            base_len: u32,
            exponent: *const u8,
            exponent_len: u32,
            modulus: *const u8,
            modulus_len: u32,
            result: *mut u8,
            result_len: u32,
        ) -> i32;
        pub fn blake2_f(
            rounds: u32,
            state: *const u8,
            state_len: u32,
            message: *const u8,
            message_len: u32,
            t0: *const u8,
            t0_len: u32,
            t1: *const u8,
            t1_len: u32,
            final_block: i32,
            result: *mut u8,
            result_len: u32,
        ) -> i32;
        pub fn k1_recover(
            signature: *const u8,
            signature_len: u32,
            digest: *const u8,
            digest_len: u32,
            public_key: *mut u8,
            public_key_len: u32,
        ) -> i32;
        pub fn sha3(data: *const u8, data_len: u32, hash: *mut u8, hash_len: u32, keccak: i32);
    }
}

pub fn sha3(data: &[u8]) -> Checksum256 {
    sha3_variant(data, false)
}

pub fn keccak(data: &[u8]) -> Checksum256 {
    sha3_variant(data, true)
}

pub fn assert_sha3(data: &[u8], expected: &Checksum256) {
    crate::check(sha3(data) == *expected, "SHA3 hash does not match");
}

pub fn assert_keccak(data: &[u8], expected: &Checksum256) {
    crate::check(keccak(data) == *expected, "Keccak hash does not match");
}

pub fn alt_bn128_add(op1: &[u8], op2: &[u8], result: &mut [u8]) -> i32 {
    unsafe {
        ffi::alt_bn128_add(
            op1.as_ptr(),
            len(op1),
            op2.as_ptr(),
            len(op2),
            result.as_mut_ptr(),
            len(result),
        )
    }
}

pub fn alt_bn128_mul(point: &[u8], scalar: &[u8], result: &mut [u8]) -> i32 {
    unsafe {
        ffi::alt_bn128_mul(
            point.as_ptr(),
            len(point),
            scalar.as_ptr(),
            len(scalar),
            result.as_mut_ptr(),
            len(result),
        )
    }
}

/// Returns `-1` for malformed input, `1` for false, and `0` for true.
pub fn alt_bn128_pair(pairs: &[u8]) -> i32 {
    unsafe { ffi::alt_bn128_pair(pairs.as_ptr(), len(pairs)) }
}

pub fn mod_exp(base: &[u8], exponent: &[u8], modulus: &[u8], result: &mut [u8]) -> i32 {
    unsafe {
        ffi::mod_exp(
            base.as_ptr(),
            len(base),
            exponent.as_ptr(),
            len(exponent),
            modulus.as_ptr(),
            len(modulus),
            result.as_mut_ptr(),
            len(result),
        )
    }
}

#[allow(clippy::too_many_arguments)]
pub fn blake2_f(
    rounds: u32,
    state: &[u8],
    message: &[u8],
    t0: &[u8],
    t1: &[u8],
    final_block: bool,
    result: &mut [u8],
) -> i32 {
    unsafe {
        ffi::blake2_f(
            rounds,
            state.as_ptr(),
            len(state),
            message.as_ptr(),
            len(message),
            t0.as_ptr(),
            len(t0),
            t1.as_ptr(),
            len(t1),
            i32::from(final_block),
            result.as_mut_ptr(),
            len(result),
        )
    }
}

pub fn k1_recover(signature: &[u8], digest: &[u8], public_key: &mut [u8]) -> i32 {
    unsafe {
        ffi::k1_recover(
            signature.as_ptr(),
            len(signature),
            digest.as_ptr(),
            len(digest),
            public_key.as_mut_ptr(),
            len(public_key),
        )
    }
}

fn sha3_variant(data: &[u8], keccak: bool) -> Checksum256 {
    #[repr(C, align(16))]
    struct AlignedChecksum([u8; 32]);

    let mut hash = AlignedChecksum([0u8; 32]);
    unsafe {
        ffi::sha3(
            data.as_ptr(),
            len(data),
            hash.0.as_mut_ptr(),
            hash.0.len() as u32,
            i32::from(keccak),
        );
    }
    Checksum256(hash.0)
}

fn len(value: &[u8]) -> u32 {
    value.len() as u32
}
