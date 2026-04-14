//! # Simple NFT Contract
//!
//! A non-fungible token contract for EOSIO/WAX. Demonstrates:
//! - Multiple tables (collections + assets)
//! - Auto-incrementing IDs via `available_primary_key()`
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

/// A collection of NFTs. Created by the contract account.
#[derive(Pack, Unpack, TableRow)]
pub struct Collection {
    /// Collection name (also the primary key).
    #[primary]
    pub collection_name: Name,
    /// Who can mint into this collection.
    pub author: Name,
    /// Maximum number of NFTs (0 = unlimited).
    pub max_supply: u64,
    /// Current number of minted NFTs.
    pub issued_supply: u64,
}

/// A single NFT asset. Stored in a global table scoped by the contract,
/// so `available_primary_key()` provides safe auto-incrementing IDs.
///
/// Secondary indexes:
/// - Index 0: `owner` (idx64) — find all NFTs owned by an account
/// - Index 1: `collection_name` (idx64) — find all NFTs in a collection
#[derive(Pack, Unpack, TableRow)]
pub struct NftAsset {
    /// Unique asset ID (the primary key, auto-incremented).
    #[primary]
    pub asset_id: u64,
    /// Which collection this belongs to.
    #[secondary]
    pub collection_name: Name,
    /// Current owner.
    #[secondary]
    pub owner: Name,
    /// A numeric template or category ID.
    pub template_id: u64,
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

    fn assets_table(&self) -> PrimaryTable<NftAsset> {
        PrimaryTable::new(self.receiver, self.receiver, n!("assets"))
    }

    fn collections_table(&self) -> PrimaryTable<Collection> {
        PrimaryTable::new(self.receiver, self.receiver, n!("collections"))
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
        check(is_account_name(author), "author account does not exist");

        let table = self.collections_table();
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
        check(is_account_name(new_owner), "new_owner account does not exist");

        // Verify collection exists and minter is the author
        let col_table = self.collections_table();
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

        // Get next asset ID using available_primary_key — safe auto-increment
        let asset_table = self.assets_table();
        let asset_id = asset_table.available_primary_key();

        let nft = NftAsset {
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
        check(is_account_name(to), "to account does not exist");

        // Find the asset in the global table
        let asset_table = self.assets_table();
        let existing = asset_table.find(asset_id);
        check(existing.is_some(), "asset not found");
        let mut nft = existing.unwrap();
        check(nft.owner == from, "you do not own this asset");

        // Update owner in-place
        nft.owner = to;
        asset_table.modify(self.receiver, &nft);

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

        let asset_table = self.assets_table();
        let existing = asset_table.find(asset_id);
        check(existing.is_some(), "asset not found");
        let nft = existing.unwrap();
        check(nft.owner == owner, "you do not own this asset");

        // Update collection supply
        let col_table = self.collections_table();
        if let Some(mut col) = col_table.find(nft.collection_name.raw()) {
            col.issued_supply -= 1;
            col_table.modify(self.receiver, &col);
        }

        asset_table.erase_row(&nft);

        print("Burned asset #");
        print_u64(asset_id);
        print("\n");
    }

    #[eosio_action]
    pub fn cls(&self) {
        require_auth_name(self.receiver);
        let assets = self.assets_table();
        assets.clear_all();
        let cols = self.collections_table();
        cols.clear_all();
    }
}
