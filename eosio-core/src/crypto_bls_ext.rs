//! Fixed-size BLS12-381 host wrappers matching WAX-CDT 4.1.

pub type BlsScalar = [u8; 32];
pub type BlsFp = [u8; 48];
pub type BlsWideScalar = [u8; 64];
pub type BlsFp2 = [BlsFp; 2];
pub type BlsG1 = [u8; 96];
pub type BlsG2 = [u8; 192];
pub type BlsGt = [u8; 576];

mod ffi {
    extern "C" {
        pub fn bls_g1_add(
            op1: *const u8,
            op1_len: u32,
            op2: *const u8,
            op2_len: u32,
            result: *mut u8,
            result_len: u32,
        ) -> i32;
        pub fn bls_g2_add(
            op1: *const u8,
            op1_len: u32,
            op2: *const u8,
            op2_len: u32,
            result: *mut u8,
            result_len: u32,
        ) -> i32;
        pub fn bls_g1_weighted_sum(
            points: *const u8,
            points_len: u32,
            scalars: *const u8,
            scalars_len: u32,
            count: u32,
            result: *mut u8,
            result_len: u32,
        ) -> i32;
        pub fn bls_g2_weighted_sum(
            points: *const u8,
            points_len: u32,
            scalars: *const u8,
            scalars_len: u32,
            count: u32,
            result: *mut u8,
            result_len: u32,
        ) -> i32;
        pub fn bls_pairing(
            g1_points: *const u8,
            g1_len: u32,
            g2_points: *const u8,
            g2_len: u32,
            count: u32,
            result: *mut u8,
            result_len: u32,
        ) -> i32;
        pub fn bls_g1_map(
            element: *const u8,
            element_len: u32,
            result: *mut u8,
            result_len: u32,
        ) -> i32;
        pub fn bls_g2_map(
            element: *const u8,
            element_len: u32,
            result: *mut u8,
            result_len: u32,
        ) -> i32;
        pub fn bls_fp_mod(
            value: *const u8,
            value_len: u32,
            result: *mut u8,
            result_len: u32,
        ) -> i32;
        pub fn bls_fp_mul(
            op1: *const u8,
            op1_len: u32,
            op2: *const u8,
            op2_len: u32,
            result: *mut u8,
            result_len: u32,
        ) -> i32;
        pub fn bls_fp_exp(
            base: *const u8,
            base_len: u32,
            exponent: *const u8,
            exponent_len: u32,
            result: *mut u8,
            result_len: u32,
        ) -> i32;
    }
}

pub fn bls_g1_add(op1: &BlsG1, op2: &BlsG1, result: &mut BlsG1) -> i32 {
    unsafe { ffi::bls_g1_add(op1.as_ptr(), 96, op2.as_ptr(), 96, result.as_mut_ptr(), 96) }
}

pub fn bls_g2_add(op1: &BlsG2, op2: &BlsG2, result: &mut BlsG2) -> i32 {
    unsafe {
        ffi::bls_g2_add(
            op1.as_ptr(),
            192,
            op2.as_ptr(),
            192,
            result.as_mut_ptr(),
            192,
        )
    }
}

pub fn bls_g1_weighted_sum(points: &[BlsG1], scalars: &[BlsScalar], result: &mut BlsG1) -> i32 {
    if points.is_empty() || points.len() != scalars.len() {
        return -1;
    }
    unsafe {
        ffi::bls_g1_weighted_sum(
            points.as_ptr().cast(),
            bytes(points),
            scalars.as_ptr().cast(),
            bytes(scalars),
            points.len() as u32,
            result.as_mut_ptr(),
            96,
        )
    }
}

pub fn bls_g2_weighted_sum(points: &[BlsG2], scalars: &[BlsScalar], result: &mut BlsG2) -> i32 {
    if points.is_empty() || points.len() != scalars.len() {
        return -1;
    }
    unsafe {
        ffi::bls_g2_weighted_sum(
            points.as_ptr().cast(),
            bytes(points),
            scalars.as_ptr().cast(),
            bytes(scalars),
            points.len() as u32,
            result.as_mut_ptr(),
            192,
        )
    }
}

pub fn bls_pairing(g1: &[BlsG1], g2: &[BlsG2], result: &mut BlsGt) -> i32 {
    if g1.is_empty() || g1.len() != g2.len() {
        return -1;
    }
    unsafe {
        ffi::bls_pairing(
            g1.as_ptr().cast(),
            bytes(g1),
            g2.as_ptr().cast(),
            bytes(g2),
            g1.len() as u32,
            result.as_mut_ptr(),
            576,
        )
    }
}

pub fn bls_g1_map(element: &BlsFp, result: &mut BlsG1) -> i32 {
    unsafe { ffi::bls_g1_map(element.as_ptr(), 48, result.as_mut_ptr(), 96) }
}

pub fn bls_g2_map(element: &BlsFp2, result: &mut BlsG2) -> i32 {
    unsafe { ffi::bls_g2_map(element.as_ptr().cast(), 96, result.as_mut_ptr(), 192) }
}

pub fn bls_fp_mod(value: &BlsWideScalar, result: &mut BlsFp) -> i32 {
    unsafe { ffi::bls_fp_mod(value.as_ptr(), 64, result.as_mut_ptr(), 48) }
}

pub fn bls_fp_mul(op1: &BlsFp, op2: &BlsFp, result: &mut BlsFp) -> i32 {
    unsafe { ffi::bls_fp_mul(op1.as_ptr(), 48, op2.as_ptr(), 48, result.as_mut_ptr(), 48) }
}

pub fn bls_fp_exp(base: &BlsFp, exponent: &BlsWideScalar, result: &mut BlsFp) -> i32 {
    unsafe {
        ffi::bls_fp_exp(
            base.as_ptr(),
            48,
            exponent.as_ptr(),
            64,
            result.as_mut_ptr(),
            48,
        )
    }
}

fn bytes<T>(values: &[T]) -> u32 {
    (core::mem::size_of_val(values)) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cdt_bls_sizes_are_preserved() {
        assert_eq!(core::mem::size_of::<BlsScalar>(), 32);
        assert_eq!(core::mem::size_of::<BlsFp>(), 48);
        assert_eq!(core::mem::size_of::<BlsG1>(), 96);
        assert_eq!(core::mem::size_of::<BlsG2>(), 192);
        assert_eq!(core::mem::size_of::<BlsGt>(), 576);
    }
}
