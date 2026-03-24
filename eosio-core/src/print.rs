/// Print utilities for EOSIO contracts.
///
/// These write to the blockchain's console output (visible in `cleos` etc.).

/// Print a string to the blockchain console.
pub fn print(s: &str) {
    // SAFETY: s.as_ptr() is valid for s.len() bytes (guaranteed by &str).
    unsafe {
        crate::intrinsics::prints_l(s.as_ptr(), s.len() as u32);
    }
}

/// Print a signed integer.
pub fn print_i64(val: i64) {
    // SAFETY: no pointer arguments; pure value FFI call.
    unsafe {
        crate::intrinsics::printi(val);
    }
}

/// Print an unsigned integer.
pub fn print_u64(val: u64) {
    // SAFETY: no pointer arguments; pure value FFI call.
    unsafe {
        crate::intrinsics::printui(val);
    }
}

/// Print hex-encoded bytes.
pub fn print_hex(data: &[u8]) {
    // SAFETY: data.as_ptr() is valid for data.len() bytes (guaranteed by &[u8]).
    unsafe {
        crate::intrinsics::printhex(data.as_ptr(), data.len() as u32);
    }
}

/// Print a Name.
pub fn print_name(name: &crate::Name) {
    let buf = name.to_str();
    print(buf.as_str());
}
