//! # Simple NFT Contract
//!
//! A non-fungible token contract for EOSIO/WAX. Demonstrates:
//! - Multiple tables (collections + assets)
//! - Auto-incrementing IDs via a config singleton
//! - Authorization patterns (contract auth vs user auth)
//! - `PrimaryTable` CRUD operations
//!
//! ## Actions
//! - `createcol`  — Create a new collection (auth: contract)
//! - `mint`       — Mint an NFT into a collection (auth: collection owner)
//! - `transfer`   — Transfer an NFT to another account (auth: current owner)
//! - `burn`       — Burn an NFT (auth: current owner)

#![no_std]
#![no_main]

use eosio_contract::*;

// ————————————————————————————————————————————
// Tables
// ————————————————————————————————————————————

/// Global config — stores the next available asset ID.
#[derive(Pack, Unpack)]
pub struct Config {
    pub key: u64,
    pub next_asset_id: u64,
}

impl TableRow for Config {
    fn primary_key(&self) -> u64 {
        self.key
    }
}

/// A collection of NFTs. Created by the contract account.
#[derive(Pack, Unpack)]
pub struct Collection {
    /// Collection name (also the primary key).
    pub collection_name: Name,
    /// Who can mint into this collection.
    pub author: Name,
    /// Maximum number of NFTs (0 = unlimited).
    pub max_supply: u64,
    /// Current number of minted NFTs.
    pub issued_supply: u64,
}

impl TableRow for Collection {
    fn primary_key(&self) -> u64 {
        self.collection_name.raw()
    }
}

/// A single NFT asset.
#[derive(Pack, Unpack)]
pub struct Asset {
    /// Unique asset ID (the primary key).
    pub asset_id: u64,
    /// Which collection this belongs to.
    pub collection_name: Name,
    /// Current owner.
    pub owner: Name,
    /// A numeric template or category ID.
    pub template_id: u64,
}

impl TableRow for Asset {
    fn primary_key(&self) -> u64 {
        self.asset_id
    }
}

// ————————————————————————————————————————————
// Contract
// ————————————————————————————————————————————

pub struct SimpleNft {
    receiver: Name,
    _code: Name,
    _action: Name,
}

#[eosio_contract]
impl SimpleNft {
    pub fn new(receiver: Name, code: Name, action: Name) -> Self {
        Self {
            receiver,
            _code: code,
            _action: action,
        }
    }

    /// Create a new NFT collection. Requires contract authority.
    #[eosio_action]
    pub fn createcol(
        &self,
        collection_name: Name,
        author: Name,
        max_supply: u64,
    ) {
        require_auth_name(self.receiver);

        let table = PrimaryTable::<Collection>::new(
            self.receiver,
            self.receiver,
            n!("collections"),
        );
        check(
            !table.exists(collection_name.raw()),
            "collection already exists",
        );

        let row = Collection {
            collection_name,
            author,
            max_supply,
            issued_supply: 0,
        };
        table.emplace(self.receiver, &row);

        print("Collection created: ");
        print_name(&collection_name);
        print("\n");
    }

    /// Mint a new NFT into a collection. Requires the collection author's auth.
    #[eosio_action]
    pub fn mint(
        &self,
        authorized_minter: Name,
        collection_name: Name,
        new_owner: Name,
        template_id: u64,
    ) {
        require_auth_name(authorized_minter);

        // Verify collection exists and minter is the author
        let col_table = PrimaryTable::<Collection>::new(
            self.receiver,
            self.receiver,
            n!("collections"),
        );
        let col = col_table.find(collection_name.raw());
        check(col.is_some(), "collection does not exist");
        let mut col = col.unwrap();
        check(col.author == authorized_minter, "not authorized to mint");

        if col.max_supply > 0 {
            check(
                col.issued_supply < col.max_supply,
                "max supply reached",
            );
        }

        // Get next asset ID from config
        let config_table = PrimaryTable::<Config>::new(
            self.receiver,
            self.receiver,
            n!("config"),
        );
        let asset_id = match config_table.find(0) {
            Some(mut cfg) => {
                let id = cfg.next_asset_id;
                cfg.next_asset_id += 1;
                config_table.modify(self.receiver, &cfg);
                id
            }
            None => {
                let cfg = Config {
                    key: 0,
                    next_asset_id: 2,
                };
                config_table.emplace(self.receiver, &cfg);
                1 // first asset ID
            }
        };

        // Create the asset (scoped by owner)
        let asset_table = PrimaryTable::<Asset>::new(
            self.receiver,
            new_owner,
            n!("assets"),
        );
        let nft = Asset {
            asset_id,
            collection_name,
            owner: new_owner,
            template_id,
        };
        asset_table.emplace(self.receiver, &nft);

        // Update collection supply
        col.issued_supply += 1;
        col_table.modify(self.receiver, &col);

        print("Minted asset #");
        print_u64(asset_id);
        print(" to ");
        print_name(&new_owner);
        print("\n");
    }

    /// Transfer an NFT to another account. Requires current owner's auth.
    #[eosio_action]
    pub fn transfer(
        &self,
        from: Name,
        to: Name,
        asset_id: u64,
    ) {
        require_auth_name(from);
        check(from != to, "cannot transfer to self");

        // Find the asset in the sender's scope
        let from_table = PrimaryTable::<Asset>::new(
            self.receiver,
            from,
            n!("assets"),
        );
        let existing = from_table.find(asset_id);
        check(existing.is_some(), "asset not found in your account");
        let nft = existing.unwrap();
        check(nft.owner == from, "you do not own this asset");

        // Remove from sender's table
        from_table.erase(asset_id);

        // Add to receiver's table
        let to_table = PrimaryTable::<Asset>::new(
            self.receiver,
            to,
            n!("assets"),
        );
        let new_nft = Asset {
            asset_id: nft.asset_id,
            collection_name: nft.collection_name,
            owner: to,
            template_id: nft.template_id,
        };
        to_table.emplace(from, &new_nft);

        // Notify both parties
        unsafe {
            require_recipient(from.0);
            require_recipient(to.0);
        }
    }

    /// Burn an NFT. Requires owner's auth.
    #[eosio_action]
    pub fn burn(&self, owner: Name, asset_id: u64) {
        require_auth_name(owner);

        let table = PrimaryTable::<Asset>::new(
            self.receiver,
            owner,
            n!("assets"),
        );
        let existing = table.find(asset_id);
        check(existing.is_some(), "asset not found");
        let nft = existing.unwrap();
        check(nft.owner == owner, "you do not own this asset");

        table.erase(asset_id);

        print("Burned asset #");
        print_u64(asset_id);
        print("\n");
    }
}
