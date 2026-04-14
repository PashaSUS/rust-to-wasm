//! # eosio-contract
//!
//! High-level framework for writing EOSIO and WAX smart contracts in Rust.
//!
//! This crate is the single dependency you need. It re-exports everything from
//! `eosio-core` (types, serialization, intrinsics) and `eosio-macros`
//! (derive macros, contract/action attributes).
//!
//! ## Quick Start
//!
//! ```ignore
//! #![no_std]
//! #![no_main]
//!
//! use eosio_contract::*;
//!
//! pub struct MyContract {
//!     receiver: Name,
//!     code: Name,
//!     action: Name,
//! }
//!
//! #[eosio_contract]
//! impl MyContract {
//!     pub fn new(receiver: Name, code: Name, action: Name) -> Self {
//!         Self { receiver, code, action }
//!     }
//!
//!     #[eosio_action]
//!     pub fn greet(&self, user: Name) {
//!         print("Hello, ");
//!         print_name(&user);
//!         print("!\n");
//!     }
//! }
//! ```

#![no_std]

extern crate alloc;

// Re-export all core types and functions
pub use eosio_core::*;

// Re-export all macros
pub use eosio_macros::*;

/// Panic handler required for no_std WASM targets.
/// Calls eosio_assert(0, ...) which aborts the transaction immediately.
#[cfg(all(target_arch = "wasm32", not(test)))]
#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    unsafe {
        eosio_core::eosio_assert_message(0, b"panic".as_ptr(), 5);
        // eosio_assert with test=0 always aborts, but the compiler needs a
        // diverging expression. wasm32 unreachable is MVP-safe.
        core::arch::wasm32::unreachable()
    }
}

/// Simple bump allocator for WASM. EOSIO contracts are short-lived so
/// we never need to free.
///
/// Includes a memory bounds check — if an allocation would exceed the
/// available WASM linear memory, the transaction is aborted rather than
/// silently corrupting memory.
#[cfg(target_arch = "wasm32")]
mod allocator {
    // Use a fixed heap start address. The linker places __heap_base but
    // referencing an extern static can produce mutable-globals. Instead
    // we start at a safe offset (64 KiB into linear memory).
    static mut HEAP_POS: usize = 65536;

    /// Maximum heap size: 512 KiB. EOSIO contracts have limited memory and
    /// this prevents runaway allocations from corrupting memory.
    const MAX_HEAP: usize = 512 * 1024;

    #[no_mangle]
    pub unsafe extern "C" fn malloc(size: usize) -> *mut u8 {
        let ptr = HEAP_POS;
        // Align to 8 bytes
        let aligned_size = (size + 7) & !7;
        let new_pos = HEAP_POS + aligned_size;

        // Bounds check: abort if we would exceed the max heap
        if new_pos > MAX_HEAP || new_pos < HEAP_POS {
            eosio_core::eosio_assert_message(
                0,
                b"out of memory".as_ptr(),
                13,
            );
            core::arch::wasm32::unreachable()
        }

        HEAP_POS = new_pos;
        ptr as *mut u8
    }

    #[no_mangle]
    pub unsafe extern "C" fn free(_ptr: *mut u8) {
        // No-op — bump allocator doesn't free
    }

    /// GlobalAlloc wrapper so `extern crate alloc` (Vec, etc.) works.
    struct BumpAllocator;

    unsafe impl core::alloc::GlobalAlloc for BumpAllocator {
        unsafe fn alloc(&self, layout: core::alloc::Layout) -> *mut u8 {
            malloc(layout.size())
        }

        unsafe fn dealloc(&self, _ptr: *mut u8, _layout: core::alloc::Layout) {
            // No-op — bump allocator doesn't free
        }
    }

    #[global_allocator]
    static ALLOCATOR: BumpAllocator = BumpAllocator;
}

/// MVP-safe memory intrinsics. Rust/LLVM emits `memory.fill` and `memory.copy`
/// (bulk-memory proposal) for memset/memcpy/memmove even when `-bulk-memory` is
/// set, because compiler_builtins lowers to them. EOSIO eos-vm only supports MVP
/// WebAssembly, so we override with byte-loop implementations.
#[cfg(target_arch = "wasm32")]
mod mem_intrinsics {
    #[no_mangle]
    pub unsafe extern "C" fn memset(dest: *mut u8, c: i32, n: usize) -> *mut u8 {
        let byte = c as u8;
        let mut i = 0;
        while i < n {
            *dest.add(i) = byte;
            i += 1;
        }
        dest
    }

    #[no_mangle]
    pub unsafe extern "C" fn memcpy(dest: *mut u8, src: *const u8, n: usize) -> *mut u8 {
        let mut i = 0;
        while i < n {
            *dest.add(i) = *src.add(i);
            i += 1;
        }
        dest
    }

    #[no_mangle]
    pub unsafe extern "C" fn memmove(dest: *mut u8, src: *const u8, n: usize) -> *mut u8 {
        if (dest as usize) < (src as usize) {
            // Copy forward
            let mut i = 0;
            while i < n {
                *dest.add(i) = *src.add(i);
                i += 1;
            }
        } else if (dest as usize) > (src as usize) {
            // Copy backward
            let mut i = n;
            while i > 0 {
                i -= 1;
                *dest.add(i) = *src.add(i);
            }
        }
        dest
    }
}
