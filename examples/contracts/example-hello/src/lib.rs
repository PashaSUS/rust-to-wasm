//! # Hello World Contract
//!
//! The simplest possible EOSIO/WAX contract. Demonstrates:
//! - Contract struct setup (receiver, code, action)
//! - `#[eosio_contract]` and `#[eosio_action]` macros
//! - Authorization with `require_auth_name`
//! - Printing to the blockchain console
//! - Storing and reading data with `PrimaryTable`
//! - `#[derive(Pack, Unpack)]` for table rows

#![no_std]
#![no_main]

use eosio_contract::*;

// ————————————————————————————————————————————
// Table: stores greetings per user
// ————————————————————————————————————————————

/// Each row stores a greeting count for one user.
#[derive(Pack, Unpack)]
pub struct Greeting {
    /// The user account (also the primary key).
    pub user: Name,
    /// How many times this user has called the `hi` action.
    pub count: u64,
}

impl TableRow for Greeting {
    fn primary_key(&self) -> u64 {
        self.user.raw()
    }
}

// ————————————————————————————————————————————
// Contract
// ————————————————————————————————————————————

pub struct Hello {
    receiver: Name,
    _code: Name,
    _action: Name,
}

#[eosio_contract]
impl Hello {
    pub fn new(receiver: Name, code: Name, action: Name) -> Self {
        Self {
            receiver,
            _code: code,
            _action: action,
        }
    }

    /// Say hello to `user`. Requires user's authorization.
    /// Increments a per-user greeting counter stored on-chain.
    #[eosio_action]
    pub fn hi(&self, user: Name) {
        require_auth_name(user);

        print("Hello, ");
        print_name(&user);
        print("!\n");

        // Store / update greeting count
        let table = PrimaryTable::<Greeting>::new(self.receiver, self.receiver, n!("greetings"));

        match table.find(user.raw()) {
            Some(mut row) => {
                row.count += 1;
                table.modify(user, &row);
                print("Visit #");
                print_u64(row.count);
                print("\n");
            }
            None => {
                let row = Greeting { user, count: 1 };
                table.emplace(user, &row);
                print("First visit!\n");
            }
        }
    }

    /// Clear a user's greeting record. Requires user's auth.
    #[eosio_action]
    pub fn clear(&self, user: Name) {
        require_auth_name(user);
        let table = PrimaryTable::<Greeting>::new(self.receiver, self.receiver, n!("greetings"));
        if table.exists(user.raw()) {
            table.erase(user.raw());
            print("Cleared record for ");
            print_name(&user);
            print("\n");
        }
    }

    #[eosio_action]
    pub fn cls(&self) {
        require_auth_name(self.receiver);
        let table = PrimaryTable::<Greeting>::new(self.receiver, self.receiver, n!("greetings"));
        table.clear_all();
    }
}
