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

pub use name::Name;
pub use symbol::Symbol;
pub use asset::Asset;
pub use checksum::Checksum256;
pub use action::{Action, PermissionLevel, InlineAction};
pub use serialize::{DataStream, Error as SerializeError, Pack, Result as SerializeResult, Unpack};
pub use intrinsics::*;
pub use print::*;
pub use time::TimePoint;
pub use eosio_string::EosioString;
pub use table::{TableRow, PrimaryTable, SecondaryIndex, SecondaryKind, SecondaryValue, SecondaryResult, raw_clear_table};
pub use event::{emit_event, emit_events, EmitEvent};
