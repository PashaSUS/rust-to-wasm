//! Safe wrappers for CDT action/system context APIs.

use crate::{
    BlockTimestamp, Checksum256, DataStream, Name, Pack, SerializeResult, TimePoint, Unpack,
    VarUint32,
};

mod ffi {
    extern "C" {
        pub fn is_feature_activated(feature_digest: *const u8) -> bool;
        pub fn get_sender() -> u64;
        pub fn get_block_num() -> u32;
        pub fn get_code_hash(
            account: u64,
            struct_version: u32,
            result_buffer: *mut u8,
            buffer_size: u32,
        ) -> u32;
    }
}

/// Full version-0 result returned by WAX's `get_code_hash` intrinsic.
#[derive(Clone, PartialEq, Eq)]
pub struct CodeHashResult {
    pub struct_version: VarUint32,
    pub code_sequence: u64,
    pub code_hash: Checksum256,
    pub vm_type: u8,
    pub vm_version: u8,
}

impl Pack for CodeHashResult {
    fn pack_size(&self) -> usize {
        self.struct_version.pack_size()
            + self.code_sequence.pack_size()
            + self.code_hash.pack_size()
            + self.vm_type.pack_size()
            + self.vm_version.pack_size()
    }

    fn try_pack(&self, ds: &mut DataStream) -> SerializeResult<()> {
        self.struct_version.try_pack(ds)?;
        self.code_sequence.try_pack(ds)?;
        self.code_hash.try_pack(ds)?;
        self.vm_type.try_pack(ds)?;
        self.vm_version.try_pack(ds)
    }
}

impl Unpack for CodeHashResult {
    fn try_unpack(ds: &mut DataStream) -> SerializeResult<Self> {
        Ok(Self {
            struct_version: VarUint32::try_unpack(ds)?,
            code_sequence: u64::try_unpack(ds)?,
            code_hash: Checksum256::try_unpack(ds)?,
            vm_type: u8::try_unpack(ds)?,
            vm_version: u8::try_unpack(ds)?,
        })
    }
}

/// Current action publication time in microseconds.
pub fn publication_time_point() -> TimePoint {
    TimePoint(unsafe { crate::intrinsics::publication_time() } as i64)
}

/// Account currently receiving this action.
pub fn current_receiver_name() -> Name {
    Name(unsafe { crate::intrinsics::current_receiver() })
}

/// Account that sent the current inline action, or the empty name for a top-level action.
pub fn sender() -> Name {
    Name(unsafe { ffi::get_sender() })
}

/// Current block number.
pub fn current_block_number() -> u32 {
    unsafe { ffi::get_block_num() }
}

/// Current block time represented as EOSIO half-second slots.
pub fn current_block_time() -> BlockTimestamp {
    BlockTimestamp::from_unix_ms(crate::now() / 1_000)
}

/// Check whether a protocol feature digest is activated.
pub fn feature_activated(feature_digest: &Checksum256) -> bool {
    #[repr(C, align(16))]
    struct AlignedChecksum([u8; 32]);

    let aligned = AlignedChecksum(feature_digest.0);
    unsafe { ffi::is_feature_activated(aligned.0.as_ptr()) }
}

/// Retrieve the complete version-0 code hash result for an account.
pub fn code_hash_result(account: Name) -> CodeHashResult {
    const VERSION: u32 = 0;
    let mut bytes = alloc::vec![0u8; 64];
    let mut size =
        unsafe { ffi::get_code_hash(account.0, VERSION, bytes.as_mut_ptr(), bytes.len() as u32) }
            as usize;
    if size > bytes.len() {
        bytes.resize(size, 0);
        size = unsafe {
            ffi::get_code_hash(account.0, VERSION, bytes.as_mut_ptr(), bytes.len() as u32)
        } as usize;
    }
    crate::check(
        size <= bytes.len(),
        "get_code_hash returned an invalid size",
    );
    bytes.truncate(size);

    let mut ds = DataStream::from_bytes(bytes.as_slice());
    let result = CodeHashResult::try_unpack(&mut ds).unwrap_or_else(|error| error.abort());
    ds.ensure_finished().unwrap_or_else(|error| error.abort());
    crate::check(
        result.struct_version.0 == VERSION,
        "unexpected code hash result version",
    );
    result
}

pub fn code_hash(account: Name) -> Checksum256 {
    code_hash_result(account).code_hash
}

/// Abort WASM execution immediately without marking the transaction failed.
pub fn exit(code: i32) -> ! {
    unsafe { crate::intrinsics::eosio_exit(code) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_hash_result_matches_cdt_field_order() {
        let value = CodeHashResult {
            struct_version: VarUint32(0),
            code_sequence: 7,
            code_hash: Checksum256([0xab; 32]),
            vm_type: 1,
            vm_version: 2,
        };
        let mut ds = DataStream::new(value.pack_size());
        value.try_pack(&mut ds).unwrap();
        assert_eq!(ds.len(), 43);
        assert_eq!(ds.as_slice()[0], 0);
        assert_eq!(&ds.as_slice()[1..9], &7u64.to_le_bytes());
        assert_eq!(&ds.as_slice()[9..41], &[0xab; 32]);
        assert_eq!(&ds.as_slice()[41..], &[1, 2]);
    }
}
