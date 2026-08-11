//! # eosio-core
//!
//! Core types and serialization primitives for EOSIO/WAX smart contracts.
//!
//! Provides `Name`, `Symbol`, `Asset`, `Checksum256`, and `Action` types,
//! plus `Pack`/`Unpack` traits for EOSIO binary serialization.

#![no_std]

extern crate alloc;

mod name;
mod symbol;
mod asset;
mod checksum;
mod action;
mod serialize;
mod intrinsics;
mod print;
mod time;
mod table;
mod eosio_string;
mod event;
mod extended;
mod crypto;
mod singleton;
mod transaction;
mod system;
mod permission;
mod privileged;
mod crypto_ext;
mod crypto_bls_ext;

pub use name::Name;
pub use symbol::Symbol;
pub use asset::Asset;
pub use checksum::{Checksum160, Checksum256, Checksum512};
pub use action::{
    set_action_return, Action, ActionReturn, ActionWrapper, InlineAction, PermissionLevel,
};
pub use serialize::{
    BinaryExtension, Bytes, DataStream, Error as SerializeError, Pack,
    Result as SerializeResult, Unpack, VarInt32, VarUint32,
};
pub use intrinsics::*;
pub use print::*;
pub use time::{BlockTimestamp, Microseconds, TimePoint, TimePointSec};
pub use eosio_string::EosioString;
pub use table::{
    raw_clear_table, secondary_table_name, PrimaryTable, SecondaryIndex, SecondaryKind,
    SecondaryResult, SecondaryValue, TableRow, SAME_PAYER,
};
pub use event::{emit_event, emit_events, EmitEvent};
pub use extended::{ExtendedAsset, ExtendedSymbol, SymbolCode, SymbolCodeBuf as ExtendedSymbolCodeBuf};
pub use crypto::{
    assert_recover_key, assert_ripemd160, assert_sha1, assert_sha256, assert_sha512,
    recover_key, ripemd160, sha1, sha256, sha512, PublicKey, Signature,
};
pub use singleton::{Singleton, SingletonRow};
pub use transaction::{
    cancel_deferred, context_free_data, current_transaction, transaction_action, OnError,
    Transaction, TransactionActionType, TransactionExtension, TransactionHeader,
};
pub use system::{
    code_hash, code_hash_result, current_block_number, current_block_time,
    current_receiver_name, exit, feature_activated, publication_time_point, sender,
    CodeHashResult,
};
pub use permission::{
    account_creation_time, check_permission_authorization, check_transaction_authorization,
    permission_last_used,
};
pub use privileged::{
    blockchain_parameters_packed, is_privileged, preactivate_feature, resource_limits,
    set_blockchain_parameters_packed, set_privileged, set_proposed_producers_ex_packed,
    set_proposed_producers_packed, set_resource_limits, ResourceLimits,
};
pub use crypto_ext::{
    alt_bn128_add, alt_bn128_mul, alt_bn128_pair, assert_keccak, assert_sha3, blake2_f,
    k1_recover, keccak, mod_exp, sha3,
};
pub use crypto_bls_ext::{
    bls_fp_exp, bls_fp_mod, bls_fp_mul, bls_g1_add, bls_g1_map, bls_g1_weighted_sum,
    bls_g2_add, bls_g2_map, bls_g2_weighted_sum, bls_pairing, BlsFp, BlsFp2, BlsG1,
    BlsG2, BlsGt, BlsScalar, BlsWideScalar,
};
