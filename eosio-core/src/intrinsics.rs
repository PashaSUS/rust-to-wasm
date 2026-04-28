// FFI bindings to EOSIO/WAX blockchain intrinsics.
// These are the raw host functions provided by the EOSIO WASM runtime.
// Higher-level wrappers are provided elsewhere in this crate.

extern "C" {
    // —— Action API ——
    pub fn read_action_data(msg: *mut u8, len: u32) -> u32;
    pub fn action_data_size() -> u32;

    pub fn require_auth(name: u64);
    pub fn has_auth(name: u64) -> bool;
    pub fn require_auth2(name: u64, permission: u64);
    pub fn is_account(name: u64) -> bool;
    pub fn require_recipient(name: u64);

    pub fn send_inline(serialized_action: *const u8, size: u32);
    pub fn send_context_free_inline(serialized_action: *const u8, size: u32);

    // —— Print API ——
    pub fn prints(cstr: *const u8);
    pub fn prints_l(cstr: *const u8, len: u32);
    pub fn printi(value: i64);
    pub fn printui(value: u64);
    pub fn printhex(data: *const u8, datalen: u32);

    // —— Database (Multi-Index) API ——
    pub fn db_store_i64(scope: u64, table: u64, payer: u64, id: u64, data: *const u8, len: u32) -> i32;
    pub fn db_update_i64(iterator: i32, payer: u64, data: *const u8, len: u32);
    pub fn db_remove_i64(iterator: i32);
    pub fn db_get_i64(iterator: i32, data: *mut u8, len: u32) -> i32;
    pub fn db_find_i64(code: u64, scope: u64, table: u64, id: u64) -> i32;
    pub fn db_lowerbound_i64(code: u64, scope: u64, table: u64, id: u64) -> i32;
    pub fn db_upperbound_i64(code: u64, scope: u64, table: u64, id: u64) -> i32;
    pub fn db_end_i64(code: u64, scope: u64, table: u64) -> i32;
    pub fn db_next_i64(iterator: i32, primary: *mut u64) -> i32;
    pub fn db_previous_i64(iterator: i32, primary: *mut u64) -> i32;

    // —— Secondary Index: idx64 (u64 secondary keys) ——
    pub fn db_idx64_store(scope: u64, table: u64, payer: u64, id: u64, secondary: *const u64) -> i32;
    pub fn db_idx64_update(iterator: i32, payer: u64, secondary: *const u64);
    pub fn db_idx64_remove(iterator: i32);
    pub fn db_idx64_find_secondary(code: u64, scope: u64, table: u64, secondary: *const u64, primary: *mut u64) -> i32;
    pub fn db_idx64_find_primary(code: u64, scope: u64, table: u64, secondary: *mut u64, primary: u64) -> i32;
    pub fn db_idx64_lowerbound(code: u64, scope: u64, table: u64, secondary: *mut u64, primary: *mut u64) -> i32;
    pub fn db_idx64_upperbound(code: u64, scope: u64, table: u64, secondary: *mut u64, primary: *mut u64) -> i32;
    pub fn db_idx64_end(code: u64, scope: u64, table: u64) -> i32;
    pub fn db_idx64_next(iterator: i32, primary: *mut u64) -> i32;
    pub fn db_idx64_previous(iterator: i32, primary: *mut u64) -> i32;

    // —— Secondary Index: idx128 (u128 secondary keys) ——
    pub fn db_idx128_store(scope: u64, table: u64, payer: u64, id: u64, secondary: *const u128) -> i32;
    pub fn db_idx128_update(iterator: i32, payer: u64, secondary: *const u128);
    pub fn db_idx128_remove(iterator: i32);
    pub fn db_idx128_find_secondary(code: u64, scope: u64, table: u64, secondary: *const u128, primary: *mut u64) -> i32;
    pub fn db_idx128_find_primary(code: u64, scope: u64, table: u64, secondary: *mut u128, primary: u64) -> i32;
    pub fn db_idx128_lowerbound(code: u64, scope: u64, table: u64, secondary: *mut u128, primary: *mut u64) -> i32;
    pub fn db_idx128_upperbound(code: u64, scope: u64, table: u64, secondary: *mut u128, primary: *mut u64) -> i32;
    pub fn db_idx128_end(code: u64, scope: u64, table: u64) -> i32;
    pub fn db_idx128_next(iterator: i32, primary: *mut u64) -> i32;
    pub fn db_idx128_previous(iterator: i32, primary: *mut u64) -> i32;

    // —— Secondary Index: idx256 (256-bit / Checksum256 secondary keys) ——
    pub fn db_idx256_store(scope: u64, table: u64, payer: u64, id: u64, data: *const u128, data_len: u32) -> i32;
    pub fn db_idx256_update(iterator: i32, payer: u64, data: *const u128, data_len: u32);
    pub fn db_idx256_remove(iterator: i32);
    pub fn db_idx256_find_secondary(code: u64, scope: u64, table: u64, data: *const u128, data_len: u32, primary: *mut u64) -> i32;
    pub fn db_idx256_find_primary(code: u64, scope: u64, table: u64, data: *mut u128, data_len: u32, primary: u64) -> i32;
    pub fn db_idx256_lowerbound(code: u64, scope: u64, table: u64, data: *mut u128, data_len: u32, primary: *mut u64) -> i32;
    pub fn db_idx256_upperbound(code: u64, scope: u64, table: u64, data: *mut u128, data_len: u32, primary: *mut u64) -> i32;
    pub fn db_idx256_end(code: u64, scope: u64, table: u64) -> i32;
    pub fn db_idx256_next(iterator: i32, primary: *mut u64) -> i32;
    pub fn db_idx256_previous(iterator: i32, primary: *mut u64) -> i32;

    // —— Crypto API ——
    pub fn assert_sha256(data: *const u8, length: u32, hash: *const u8);
    pub fn assert_sha1(data: *const u8, length: u32, hash: *const u8);
    pub fn sha256(data: *const u8, length: u32, hash: *mut u8);
    pub fn sha1(data: *const u8, length: u32, hash: *mut u8);

    // —— Crypto API (extended) ——
    pub fn assert_sha512(data: *const u8, length: u32, hash: *const u8);
    pub fn assert_ripemd160(data: *const u8, length: u32, hash: *const u8);
    pub fn sha512(data: *const u8, length: u32, hash: *mut u8);
    pub fn ripemd160(data: *const u8, length: u32, hash: *mut u8);

    /// Recover the K1/R1 public key that signed `digest` with `sig`.
    /// Returns the number of bytes written to `pub_out`, or aborts the transaction.
    pub fn recover_key(
        digest: *const u8,
        sig: *const u8,
        sig_len: u32,
        pub_out: *mut u8,
        pub_len: u32,
    ) -> i32;

    /// Abort if `recover_key(digest, sig)` does not match `pub_in`.
    pub fn assert_recover_key(
        digest: *const u8,
        sig: *const u8,
        sig_len: u32,
        pub_in: *const u8,
        pub_len: u32,
    );

    // —— Secondary Index: idx_double (f64 secondary keys) ——
    pub fn db_idx_double_store(scope: u64, table: u64, payer: u64, id: u64, secondary: *const f64) -> i32;
    pub fn db_idx_double_update(iterator: i32, payer: u64, secondary: *const f64);
    pub fn db_idx_double_remove(iterator: i32);
    pub fn db_idx_double_find_secondary(code: u64, scope: u64, table: u64, secondary: *const f64, primary: *mut u64) -> i32;
    pub fn db_idx_double_find_primary(code: u64, scope: u64, table: u64, secondary: *mut f64, primary: u64) -> i32;
    pub fn db_idx_double_lowerbound(code: u64, scope: u64, table: u64, secondary: *mut f64, primary: *mut u64) -> i32;
    pub fn db_idx_double_upperbound(code: u64, scope: u64, table: u64, secondary: *mut f64, primary: *mut u64) -> i32;
    pub fn db_idx_double_end(code: u64, scope: u64, table: u64) -> i32;
    pub fn db_idx_double_next(iterator: i32, primary: *mut u64) -> i32;
    pub fn db_idx_double_previous(iterator: i32, primary: *mut u64) -> i32;

    // —— Secondary Index: idx_long_double (f128 secondary keys, opaque 16-byte payload) ——
    pub fn db_idx_long_double_store(scope: u64, table: u64, payer: u64, id: u64, secondary: *const u128) -> i32;
    pub fn db_idx_long_double_update(iterator: i32, payer: u64, secondary: *const u128);
    pub fn db_idx_long_double_remove(iterator: i32);
    pub fn db_idx_long_double_find_secondary(code: u64, scope: u64, table: u64, secondary: *const u128, primary: *mut u64) -> i32;
    pub fn db_idx_long_double_find_primary(code: u64, scope: u64, table: u64, secondary: *mut u128, primary: u64) -> i32;
    pub fn db_idx_long_double_lowerbound(code: u64, scope: u64, table: u64, secondary: *mut u128, primary: *mut u64) -> i32;
    pub fn db_idx_long_double_upperbound(code: u64, scope: u64, table: u64, secondary: *mut u128, primary: *mut u64) -> i32;
    pub fn db_idx_long_double_end(code: u64, scope: u64, table: u64) -> i32;
    pub fn db_idx_long_double_next(iterator: i32, primary: *mut u64) -> i32;
    pub fn db_idx_long_double_previous(iterator: i32, primary: *mut u64) -> i32;

    // —— Transaction context API ——
    pub fn read_transaction(buf: *mut u8, size: u32) -> u32;
    pub fn transaction_size() -> u32;
    pub fn tapos_block_num() -> i32;
    pub fn tapos_block_prefix() -> i32;
    pub fn expiration() -> u32;
    pub fn get_action(action_type: u32, index: u32, buf: *mut u8, size: u32) -> i32;
    pub fn get_context_free_data(index: u32, buf: *mut u8, size: u32) -> i32;
    pub fn get_active_producers(producers: *mut u64, len: u32) -> u32;

    // —— System API ——
    pub fn eosio_assert(test: u32, msg: *const u8);
    pub fn eosio_assert_message(test: u32, msg: *const u8, msg_len: u32);
    pub fn eosio_assert_code(test: u32, error_code: u64);
    pub fn eosio_exit(code: i32) -> !;
    pub fn current_time() -> u64;

    pub fn publication_time() -> u64;
    pub fn current_receiver() -> u64;

    // —— Token transfer notification helpers (not intrinsics, but useful) ——
    // These are sometimes needed by contract code
    pub fn set_action_return_value(data: *const u8, size: u32);
}

/// Abort the WASM execution with a message if the condition is false.
pub fn check(condition: bool, msg: &str) {
    if !condition {
        unsafe {
            eosio_assert_message(0, msg.as_ptr(), msg.len() as u32);
        }
    }
}

/// Maximum action data size we accept. Actions larger than this abort
/// the transaction to prevent buffer-overflow exploits.
const MAX_ACTION_DATA: u32 = 1024;

/// Read the full action data from the blockchain into a buffer.
/// Aborts the transaction if the action data exceeds the internal buffer
/// size to prevent silent truncation and corrupt deserialization.
pub fn read_action() -> [u8; 1024] {
    let mut buf = [0u8; 1024];
    unsafe {
        let size = action_data_size();
        crate::check(
            size <= MAX_ACTION_DATA,
            "action data too large",
        );
        read_action_data(buf.as_mut_ptr(), size);
    }
    buf
}

/// Get the size of the current action data.
pub fn get_action_data_size() -> u32 {
    unsafe { action_data_size() }
}

/// Require that `account` has authorized this action.
pub fn require_auth_name(account: crate::Name) {
    unsafe {
        require_auth(account.0);
    }
}

/// Get the current block time in microseconds since epoch.
pub fn now() -> u64 {
    unsafe { current_time() }
}

/// Get the receiver (contract account) of the current action.
pub fn get_self() -> crate::Name {
    crate::Name(unsafe { current_receiver() })
}

/// Check if `account` has authorized this action (non-failing).
pub fn has_auth_name(account: crate::Name) -> bool {
    unsafe { has_auth(account.0) }
}

/// Check if `account` exists on-chain.
pub fn is_account_name(account: crate::Name) -> bool {
    unsafe { is_account(account.0) }
}

/// Require that `account` has authorized with specific `permission`.
/// Use `n!("active")` or `n!("eosio.code")` for the permission parameter.
pub fn require_auth2_name(account: crate::Name, permission: crate::Name) {
    unsafe {
        require_auth2(account.0, permission.0);
    }
}

/// Notify another account of the current action (so its `#[eosio_notify]`
/// handlers fire).
pub fn require_recipient_name(account: crate::Name) {
    unsafe {
        require_recipient(account.0);
    }
}

// ————————————————————————————————————————————————————————
// Transaction context wrappers
// ————————————————————————————————————————————————————————

/// Get the TAPoS reference block number of the enclosing transaction.
pub fn tapos_block_num_value() -> i32 {
    unsafe { tapos_block_num() }
}

/// Get the TAPoS reference block prefix of the enclosing transaction.
pub fn tapos_block_prefix_value() -> i32 {
    unsafe { tapos_block_prefix() }
}

/// Get the expiration of the enclosing transaction (seconds since Unix epoch).
pub fn transaction_expiration() -> crate::TimePointSec {
    crate::TimePointSec(unsafe { expiration() })
}

/// Get the size of the enclosing transaction's serialized form.
pub fn current_transaction_size() -> u32 {
    unsafe { transaction_size() }
}

/// Read the enclosing transaction into a fixed-size buffer.
///
/// Aborts if the transaction is larger than 1024 bytes (framework cap to keep
/// the buffer stack-allocated and to mirror the action-data limit).
pub fn read_current_transaction() -> ([u8; 1024], usize) {
    let size = current_transaction_size();
    crate::check(size <= 1024, "transaction too large to read");
    let mut buf = [0u8; 1024];
    unsafe {
        read_transaction(buf.as_mut_ptr(), size);
    }
    (buf, size as usize)
}

/// Get the active producers (up to 21).
pub fn active_producers() -> ([crate::Name; 21], usize) {
    let mut raw = [0u64; 21];
    let written = unsafe { get_active_producers(raw.as_mut_ptr(), 21 * 8) };
    let count = (written as usize) / 8;
    let count = if count > 21 { 21 } else { count };
    let mut out = [crate::Name(0); 21];
    let mut i = 0;
    while i < count {
        out[i] = crate::Name(raw[i]);
        i += 1;
    }
    (out, count)
}
