//! CDT-compatible transaction and deferred-transaction APIs.

use alloc::vec::Vec;

use crate::{
    Action, Bytes, DataStream, Name, Pack, SerializeResult, TimePointSec, Unpack, VarUint32,
};

mod ffi {
    extern "C" {
        pub fn send_deferred(
            sender_id: *const u128,
            payer: u64,
            transaction: *const u8,
            size: u32,
            replace_existing: u32,
        );
        pub fn cancel_deferred(sender_id: *const u128) -> i32;
        pub fn get_action(action_type: u32, index: u32, data: *mut u8, size: u32) -> i32;
        pub fn get_context_free_data(index: u32, data: *mut u8, size: u32) -> i32;
    }
}

/// One transaction extension (`type_id`, opaque bytes).
#[derive(Clone, Default, PartialEq, Eq)]
pub struct TransactionExtension {
    pub type_id: u16,
    pub data: Vec<u8>,
}

impl Pack for TransactionExtension {
    fn pack_size(&self) -> usize {
        self.type_id.pack_size() + self.data.pack_size()
    }

    fn try_pack(&self, ds: &mut DataStream) -> SerializeResult<()> {
        self.type_id.try_pack(ds)?;
        self.data.try_pack(ds)
    }
}

impl Unpack for TransactionExtension {
    fn try_unpack(ds: &mut DataStream) -> SerializeResult<Self> {
        Ok(Self {
            type_id: u16::try_unpack(ds)?,
            data: Vec::<u8>::try_unpack(ds)?,
        })
    }
}

/// The fields shared by every EOSIO transaction.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct TransactionHeader {
    pub expiration: TimePointSec,
    pub ref_block_num: u16,
    pub ref_block_prefix: u32,
    pub max_net_usage_words: VarUint32,
    pub max_cpu_usage_ms: u8,
    pub delay_sec: VarUint32,
}

impl TransactionHeader {
    /// A header expiring 60 seconds after the current block time, like CDT.
    pub fn new() -> Self {
        let now = TimePointSec::now().0;
        Self {
            expiration: TimePointSec(now.saturating_add(60)),
            ..Self::default()
        }
    }
}

impl Pack for TransactionHeader {
    fn pack_size(&self) -> usize {
        self.expiration.pack_size()
            + self.ref_block_num.pack_size()
            + self.ref_block_prefix.pack_size()
            + self.max_net_usage_words.pack_size()
            + self.max_cpu_usage_ms.pack_size()
            + self.delay_sec.pack_size()
    }

    fn try_pack(&self, ds: &mut DataStream) -> SerializeResult<()> {
        self.expiration.try_pack(ds)?;
        self.ref_block_num.try_pack(ds)?;
        self.ref_block_prefix.try_pack(ds)?;
        self.max_net_usage_words.try_pack(ds)?;
        self.max_cpu_usage_ms.try_pack(ds)?;
        self.delay_sec.try_pack(ds)
    }
}

impl Unpack for TransactionHeader {
    fn try_unpack(ds: &mut DataStream) -> SerializeResult<Self> {
        Ok(Self {
            expiration: TimePointSec::try_unpack(ds)?,
            ref_block_num: u16::try_unpack(ds)?,
            ref_block_prefix: u32::try_unpack(ds)?,
            max_net_usage_words: VarUint32::try_unpack(ds)?,
            max_cpu_usage_ms: u8::try_unpack(ds)?,
            delay_sec: VarUint32::try_unpack(ds)?,
        })
    }
}

/// A complete unpacked EOSIO transaction.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Transaction {
    pub header: TransactionHeader,
    pub context_free_actions: Vec<Action>,
    pub actions: Vec<Action>,
    pub transaction_extensions: Vec<TransactionExtension>,
}

impl Transaction {
    pub fn new() -> Self {
        Self {
            header: TransactionHeader::new(),
            ..Self::default()
        }
    }

    pub fn with_action(action: Action) -> Self {
        let mut transaction = Self::new();
        transaction.actions.push(action);
        transaction
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut ds = DataStream::new(self.pack_size());
        self.pack(&mut ds);
        ds.into_bytes()
    }

    /// Submit this transaction for deferred execution.
    pub fn send(&self, sender_id: u128, payer: Name, replace_existing: bool) {
        let bytes = self.to_bytes();
        unsafe {
            ffi::send_deferred(
                &sender_id,
                payer.0,
                bytes.as_ptr(),
                bytes.len() as u32,
                replace_existing as u32,
            );
        }
    }
}

impl Pack for Transaction {
    fn pack_size(&self) -> usize {
        self.header.pack_size()
            + self.context_free_actions.pack_size()
            + self.actions.pack_size()
            + self.transaction_extensions.pack_size()
    }

    fn try_pack(&self, ds: &mut DataStream) -> SerializeResult<()> {
        self.header.try_pack(ds)?;
        self.context_free_actions.try_pack(ds)?;
        self.actions.try_pack(ds)?;
        self.transaction_extensions.try_pack(ds)
    }
}

impl Unpack for Transaction {
    fn try_unpack(ds: &mut DataStream) -> SerializeResult<Self> {
        Ok(Self {
            header: TransactionHeader::try_unpack(ds)?,
            context_free_actions: Vec::<Action>::try_unpack(ds)?,
            actions: Vec::<Action>::try_unpack(ds)?,
            transaction_extensions: Vec::<TransactionExtension>::try_unpack(ds)?,
        })
    }
}

/// Payload delivered by `eosio::onerror` when deferred execution fails.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct OnError {
    pub sender_id: u128,
    pub sent_trx: Bytes,
}

impl OnError {
    pub fn from_current_action() -> Self {
        let mut ds = DataStream::from_action_data();
        let value = Self::try_unpack(&mut ds).unwrap_or_else(|error| error.abort());
        ds.ensure_finished().unwrap_or_else(|error| error.abort());
        value
    }

    pub fn unpack_sent_transaction(&self) -> Transaction {
        let mut ds = DataStream::from_bytes(self.sent_trx.as_slice());
        let value = Transaction::try_unpack(&mut ds).unwrap_or_else(|error| error.abort());
        ds.ensure_finished().unwrap_or_else(|error| error.abort());
        value
    }
}

impl Pack for OnError {
    fn pack_size(&self) -> usize {
        self.sender_id.pack_size() + self.sent_trx.pack_size()
    }

    fn try_pack(&self, ds: &mut DataStream) -> SerializeResult<()> {
        self.sender_id.try_pack(ds)?;
        self.sent_trx.try_pack(ds)
    }
}

impl Unpack for OnError {
    fn try_unpack(ds: &mut DataStream) -> SerializeResult<Self> {
        Ok(Self {
            sender_id: u128::try_unpack(ds)?,
            sent_trx: Bytes::try_unpack(ds)?,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum TransactionActionType {
    ContextFree = 0,
    Normal = 1,
}

/// Retrieve and unpack an action from the currently executing transaction.
pub fn transaction_action(action_type: TransactionActionType, index: u32) -> Action {
    let size = unsafe { ffi::get_action(action_type as u32, index, core::ptr::null_mut(), 0) };
    crate::check(size > 0, "get_action size failed");
    let mut bytes = alloc::vec![0u8; size as usize];
    let written = unsafe {
        ffi::get_action(
            action_type as u32,
            index,
            bytes.as_mut_ptr(),
            bytes.len() as u32,
        )
    };
    crate::check(written == size, "get_action failed");
    let mut ds = DataStream::from_bytes(bytes.as_slice());
    let action = Action::try_unpack(&mut ds).unwrap_or_else(|error| error.abort());
    ds.ensure_finished().unwrap_or_else(|error| error.abort());
    action
}

/// Retrieve one context-free-data entry, or `None` when `index` is absent.
pub fn context_free_data(index: u32) -> Option<Vec<u8>> {
    let size = unsafe { ffi::get_context_free_data(index, core::ptr::null_mut(), 0) };
    if size < 0 {
        return None;
    }
    let mut bytes = alloc::vec![0u8; size as usize];
    let written =
        unsafe { ffi::get_context_free_data(index, bytes.as_mut_ptr(), bytes.len() as u32) };
    crate::check(written == size, "get_context_free_data failed");
    Some(bytes)
}

/// Cancel a deferred transaction. Returns whether an in-flight transaction existed.
pub fn cancel_deferred(sender_id: u128) -> bool {
    unsafe { ffi::cancel_deferred(&sender_id) != 0 }
}

/// Unpack the complete currently executing transaction.
pub fn current_transaction() -> Transaction {
    let bytes = crate::read_current_transaction();
    let mut ds = DataStream::from_bytes(bytes.as_slice());
    let transaction = Transaction::try_unpack(&mut ds).unwrap_or_else(|error| error.abort());
    ds.ensure_finished().unwrap_or_else(|error| error.abort());
    transaction
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transaction_layout_matches_cdt_golden_vector() {
        let transaction = Transaction {
            header: TransactionHeader {
                expiration: TimePointSec(0x0102_0304),
                ref_block_num: 0x0506,
                ref_block_prefix: 0x0708_090a,
                max_net_usage_words: VarUint32(300),
                max_cpu_usage_ms: 0x0b,
                delay_sec: VarUint32(130),
            },
            context_free_actions: Vec::new(),
            actions: alloc::vec![Action::new(
                Name(0),
                Name(0),
                Vec::<crate::PermissionLevel>::new(),
                alloc::vec![0xaa, 0xbb],
            )],
            transaction_extensions: alloc::vec![TransactionExtension {
                type_id: 0x1234,
                data: alloc::vec![1, 2, 3],
            }],
        };

        let expected = alloc::vec![
            0x04, 0x03, 0x02, 0x01, 0x06, 0x05, 0x0a, 0x09, 0x08, 0x07, 0xac, 0x02, 0x0b, 0x82,
            0x01, 0x00, 0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x00, 0x02, 0xaa,
            0xbb, 0x01, 0x34, 0x12, 0x03, 0x01, 0x02, 0x03,
        ];
        let bytes = transaction.to_bytes();
        assert_eq!(bytes, expected);

        let mut ds = DataStream::from_bytes(bytes.as_slice());
        let decoded = Transaction::try_unpack(&mut ds).unwrap();
        assert!(decoded == transaction);
        assert!(ds.is_finished());
    }
}
