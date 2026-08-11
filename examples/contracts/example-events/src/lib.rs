//! # Example Events Contract
//!
//! Demonstrates on-chain event emission for off-chain subscription.
//!
//! ## How it works
//!
//! Events are emitted as inline actions to self. They appear in the
//! transaction's action traces, where off-chain indexers can filter by
//! `(contract_account, event_name)`:
//!
//! - **Hyperion**: `GET /v2/history/get_actions?account=<contract>&filter=<contract>:eventname`
//! - **dfuse/Streaming**: GraphQL subscription on `receiver` + `action`
//! - **Chronicle**: WASM filter matching `receiver` + `action` in traces
//!
//! ## Events emitted
//!
//! | Event name     | When                      | Fields                          |
//! |----------------|---------------------------|---------------------------------|
//! | `itemcreated`  | `create` action           | id, owner, title                |
//! | `itemupdated`  | `update` action           | id, owner, new_title            |
//! | `itemremoved`  | `remove` action           | id, owner                       |
//! | `ownerchanged` | `transfer` action         | id, from, to                    |

#![no_std]
#![no_main]

use eosio_contract::*;

// ————————————————————————————————————————————
// Table
// ————————————————————————————————————————————

#[derive(Pack, Unpack, TableRow)]
pub struct Item {
    #[primary]
    pub id: u64,
    #[secondary]
    pub owner: Name,
    pub title: EosioString,
}

// ————————————————————————————————————————————
// Events
// ————————————————————————————————————————————

#[derive(Pack, Event)]
pub struct ItemCreated {
    pub id: u64,
    pub owner: Name,
    pub title: EosioString,
}

#[derive(Pack, Event)]
pub struct ItemUpdated {
    pub id: u64,
    pub owner: Name,
    pub new_title: EosioString,
}

#[derive(Pack, Event)]
pub struct ItemRemoved {
    pub id: u64,
    pub owner: Name,
}

#[derive(Pack, Event)]
pub struct OwnerChanged {
    pub id: u64,
    pub from: Name,
    pub to: Name,
}

// ————————————————————————————————————————————
// Contract
// ————————————————————————————————————————————

pub struct Events {
    receiver: Name,
    _code: Name,
    _action: Name,
}

impl Events {
    pub fn new(receiver: Name, code: Name, action: Name) -> Self {
        Self {
            receiver,
            _code: code,
            _action: action,
        }
    }

    fn get_self(&self) -> Name {
        self.receiver
    }

    fn items_table(&self) -> PrimaryTable<Item> {
        PrimaryTable::new(self.get_self(), self.get_self(), n!("items"))
    }
}

#[eosio_contract]
impl Events {
    /// Create a new item. Emits `itemcreated`.
    #[eosio_action]
    pub fn create(&self, owner: Name, title: EosioString) {
        require_auth_name(owner);

        let table = self.items_table();
        let id = table.available_primary_key();

        let item = Item {
            id,
            owner,
            title: title.clone(),
        };
        table.emplace(owner, &item);

        // Emit a single event
        ItemCreated { id, owner, title }.emit();
    }

    /// Update an item's title. Emits `itemupdated`.
    #[eosio_action]
    pub fn update(&self, id: u64, new_title: EosioString) {
        let table = self.items_table();
        let mut item = table.find(id).unwrap();
        require_auth_name(item.owner);

        item.title = new_title.clone();
        table.modify(item.owner, &item);

        ItemUpdated {
            id,
            owner: item.owner,
            new_title,
        }
        .emit();
    }

    /// Remove an item. Emits `itemremoved`.
    #[eosio_action]
    pub fn remove(&self, id: u64) {
        let table = self.items_table();
        let item = table.find(id).unwrap();
        require_auth_name(item.owner);

        table.erase(id);

        ItemRemoved {
            id,
            owner: item.owner,
        }
        .emit();
    }

    /// Transfer item ownership. Emits multiple events at once:
    /// `ownerchanged` and `itemupdated`.
    #[eosio_action]
    pub fn transfer(&self, id: u64, to: Name) {
        let table = self.items_table();
        let mut item = table.find(id).unwrap();
        let from = item.owner;
        require_auth_name(from);
        check(is_account_name(to), "destination account does not exist");
        check(from != to, "cannot transfer to self");

        item.owner = to;
        table.modify(from, &item);

        // Emit multiple heterogeneous events via trait objects
        let events: &[&dyn EmitEvent] = &[
            &OwnerChanged { id, from, to },
            &ItemUpdated {
                id,
                owner: to,
                new_title: item.title,
            },
        ];
        emit_events(events);
    }

    #[eosio_action]
    pub fn cls(&self) {
        require_auth_name(self.get_self());
        let table = self.items_table();
        table.clear_all();
    }
}
