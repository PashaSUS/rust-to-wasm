//! # Example Token Contract
//!
//! A full EOSIO/WAX token contract (similar to `eosio.token`) written in Rust.
//! Target deployment account: **test.pasha**
//!
//! ## Actions
//! - `create` — Create a new token with a max supply (auth: contract account `test.pasha`)
//! - `issue` — Issue tokens to an account (auth: token issuer)
//! - `transfer` — Transfer tokens between accounts (auth: sender)
//! - `open` — Open a zero-balance row for an account (auth: ram_payer)
//! - `close` — Close a zero-balance row (auth: owner)
//! - `retire` — Burn tokens from the issuer's supply (auth: issuer)

#![no_std]
#![no_main]

use eosio_contract::*;

// ————————————————————————————————————————————————————————
// Table Row Definitions
// ————————————————————————————————————————————————————————

/// `accounts` table row — one per (account, symbol) pair.
#[derive(Pack, Unpack)]
pub struct Account {
    pub balance: Asset,
}

impl TableRow for Account {
    fn primary_key(&self) -> u64 {
        self.balance.symbol.code_raw()
    }
}

/// `stat` table row — one per token symbol, scoped by symbol code.
#[derive(Pack, Unpack)]
pub struct CurrencyStat {
    pub supply: Asset,
    pub max_supply: Asset,
    pub issuer: Name,
}

impl TableRow for CurrencyStat {
    fn primary_key(&self) -> u64 {
        self.supply.symbol.code_raw()
    }
}

// ————————————————————————————————————————————————————————
// Contract
// ————————————————————————————————————————————————————————

pub struct Token {
    receiver: Name,
    _code: Name,
    _action: Name,
}

impl Token {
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

    // ——— Table helpers ———

    fn stat_table(&self, symbol_code: u64) -> PrimaryTable<CurrencyStat> {
        PrimaryTable::new(self.get_self(), Name(symbol_code), n!("stat"))
    }

    fn accounts_table(&self, owner: Name) -> PrimaryTable<Account> {
        PrimaryTable::new(self.get_self(), owner, n!("accounts"))
    }
}

// ————————————————————————————————————————————————————————
// Actions
// ————————————————————————————————————————————————————————

#[eosio_contract]
impl Token {
    /// Create a new token. Only the `issuer` can later issue tokens of this type.
    #[eosio_action]
    pub fn create(&self, issuer: Name, maximum_supply: Asset) {
        require_auth_name(self.get_self());
        check(is_account_name(issuer), "issuer account does not exist");

        let sym = maximum_supply.symbol;
        check(maximum_supply.is_valid(), "invalid supply");
        check(maximum_supply.amount > 0, "max-supply must be positive");

        let stat = self.stat_table(sym.code_raw());
        check(
            !stat.exists(sym.code_raw()),
            "token with symbol already exists",
        );

        let row = CurrencyStat {
            supply: Asset::new(0, sym),
            max_supply: maximum_supply,
            issuer,
        };
        stat.emplace(self.get_self(), &row);

        print("Token created: ");
        let code = sym.code();
        print(code.as_str());
        print("\n");
    }

    /// Issue `quantity` tokens to `to`. Must be authorized by the token issuer.
    #[eosio_action]
    pub fn issue(&self, to: Name, quantity: Asset, memo: EosioString) {
        check(is_account_name(to), "to account does not exist");
        check(memo.len() <= 256, "memo has more than 256 bytes");

        let sym = quantity.symbol;
        check(quantity.is_valid(), "invalid quantity");
        check(quantity.amount > 0, "must issue positive quantity");

        let stat = self.stat_table(sym.code_raw());
        let existing = stat.find(sym.code_raw());
        check(
            existing.is_some(),
            "token with symbol does not exist, create it first",
        );

        let mut st = existing.unwrap();
        require_auth_name(st.issuer);
        check(
            quantity.symbol == st.supply.symbol,
            "symbol precision mismatch",
        );

        check(
            quantity.amount <= st.max_supply.amount - st.supply.amount,
            "quantity exceeds available supply",
        );

        st.supply.amount += quantity.amount;
        stat.modify(SAME_PAYER, &st);

        self.add_balance(st.issuer, quantity, st.issuer);

        if to != st.issuer {
            let args = (st.issuer, to, quantity, memo);
            ActionWrapper::new(self.get_self(), n!("transfer"))
                .with_auth(PermissionLevel::active(st.issuer))
                .send(&args);
        }

        print("Issued ");
        print_i64(quantity.amount);
        print("\n");
    }

    /// Transfer tokens between accounts.
    #[eosio_action]
    pub fn transfer(&self, from: Name, to: Name, quantity: Asset, memo: EosioString) {
        check(from != to, "cannot transfer to self");
        require_auth_name(from);
        check(is_account_name(to), "to account does not exist");

        check(quantity.is_valid(), "invalid quantity");
        check(quantity.amount > 0, "must transfer positive quantity");
        check(memo.len() <= 256, "memo has more than 256 bytes");

        let sym = quantity.symbol;
        let stat = self.stat_table(sym.code_raw());
        let existing = stat.find(sym.code_raw());
        check(existing.is_some(), "token with symbol does not exist");
        check(
            existing.unwrap().supply.symbol == quantity.symbol,
            "symbol precision mismatch",
        );

        // Notify both parties
        unsafe {
            require_recipient(from.0);
            require_recipient(to.0);
        }

        self.sub_balance(from, quantity);
        let payer = if has_auth_name(to) { to } else { from };
        self.add_balance(to, quantity, payer);
    }

    /// Retire (burn) tokens — reduces supply.
    #[eosio_action]
    pub fn retire(&self, quantity: Asset, memo: EosioString) {
        let sym = quantity.symbol;
        check(quantity.is_valid(), "invalid quantity");
        check(quantity.amount > 0, "must retire positive quantity");
        check(memo.len() <= 256, "memo has more than 256 bytes");

        let stat = self.stat_table(sym.code_raw());
        let existing = stat.find(sym.code_raw());
        check(existing.is_some(), "token with symbol does not exist");

        let mut st = existing.unwrap();
        require_auth_name(st.issuer);
        check(
            quantity.symbol == st.supply.symbol,
            "symbol precision mismatch",
        );
        check(
            st.supply.amount >= quantity.amount,
            "quantity exceeds supply",
        );

        st.supply.amount -= quantity.amount;
        stat.modify(SAME_PAYER, &st);

        self.sub_balance(st.issuer, quantity);
    }

    /// Open a zero-balance entry for `owner`. `ram_payer` pays for the RAM.
    #[eosio_action]
    pub fn open(&self, owner: Name, symbol: Symbol, ram_payer: Name) {
        require_auth_name(ram_payer);
        check(is_account_name(owner), "owner account does not exist");

        let stat = self.stat_table(symbol.code_raw());
        let existing = stat.find(symbol.code_raw());
        check(existing.is_some(), "symbol does not exist");
        check(
            existing.unwrap().supply.symbol == symbol,
            "symbol precision mismatch",
        );

        let accounts = self.accounts_table(owner);
        if !accounts.exists(symbol.code_raw()) {
            let row = Account {
                balance: Asset::new(0, symbol),
            };
            accounts.emplace(ram_payer, &row);
        }
    }

    /// Close a zero-balance entry for the caller.
    #[eosio_action]
    pub fn close(&self, owner: Name, symbol: Symbol) {
        require_auth_name(owner);
        let accounts = self.accounts_table(owner);
        let existing = accounts.find(symbol.code_raw());
        check(existing.is_some(), "balance row not found");
        let acct = existing.unwrap();
        check(
            acct.balance.amount == 0,
            "cannot close: balance is not zero",
        );
        accounts.erase(symbol.code_raw());
    }
}

// ————————————————————————————————————————————————————————
// Internal helpers
// ————————————————————————————————————————————————————————

impl Token {
    fn sub_balance(&self, owner: Name, value: Asset) {
        let accounts = self.accounts_table(owner);
        let existing = accounts.find(value.symbol.code_raw());
        check(existing.is_some(), "no balance object found");
        let mut acct = existing.unwrap();
        check(acct.balance.amount >= value.amount, "overdrawn balance");
        acct.balance.amount -= value.amount;
        accounts.modify(SAME_PAYER, &acct);
    }

    fn add_balance(&self, owner: Name, value: Asset, ram_payer: Name) {
        let accounts = self.accounts_table(owner);
        let existing = accounts.find(value.symbol.code_raw());
        match existing {
            Some(mut acct) => {
                acct.balance.amount += value.amount;
                accounts.modify(SAME_PAYER, &acct);
            }
            None => {
                let row = Account { balance: value };
                accounts.emplace(ram_payer, &row);
            }
        }
    }
}
