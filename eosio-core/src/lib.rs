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

pub use name::Name;
pub use symbol::Symbol;
pub use asset::Asset;
pub use checksum::{Checksum160, Checksum256, Checksum512};
pub use action::{Action, ActionWrapper, PermissionLevel, InlineAction};
pub use serialize::{BinaryExtension, DataStream, Error as SerializeError, Pack, Result as SerializeResult, Unpack};
pub use intrinsics::*;
pub use print::*;
pub use time::{BlockTimestamp, Microseconds, TimePoint, TimePointSec};
pub use eosio_string::EosioString;
pub use table::{TableRow, PrimaryTable, SecondaryIndex, SecondaryKind, SecondaryValue, SecondaryResult, raw_clear_table};
pub use event::{emit_event, emit_events, EmitEvent};
pub use extended::{ExtendedAsset, ExtendedSymbol, SymbolCode, SymbolCodeBuf as ExtendedSymbolCodeBuf};
pub use crypto::{
    assert_recover_key, assert_ripemd160, assert_sha1, assert_sha256, assert_sha512,
    recover_key, ripemd160, sha1, sha256, sha512, PublicKey, Signature,
};
pub use singleton::{Singleton, SingletonRow};
