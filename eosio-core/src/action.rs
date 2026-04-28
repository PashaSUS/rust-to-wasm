use crate::name::Name;
use crate::serialize::{DataStream, Pack, Result, Unpack};

/// An EOSIO permission level (actor + permission).
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct PermissionLevel {
    pub actor: Name,
    pub permission: Name,
}

impl PermissionLevel {
    pub const fn new(actor: Name, permission: Name) -> Self {
        Self { actor, permission }
    }

    /// Create a permission level with the standard `active` permission.
    pub const fn active(actor: Name) -> Self {
        Self {
            actor,
            permission: Name::from_str("active"),
        }
    }

    /// Create a permission level with the `eosio.code` permission.
    /// Required when sending inline actions on behalf of the contract.
    /// The deploying account must have `eosio.code` linked to `active`.
    pub const fn code(actor: Name) -> Self {
        Self {
            actor,
            permission: Name::from_str("eosio.code"),
        }
    }
}

impl Pack for PermissionLevel {
    fn pack_size(&self) -> usize {
        16
    }

    fn try_pack(&self, ds: &mut DataStream) -> Result<()> {
        self.actor.try_pack(ds)?;
        self.permission.try_pack(ds)
    }
}

impl Unpack for PermissionLevel {
    fn try_unpack(ds: &mut DataStream) -> Result<Self> {
        Ok(Self {
            actor: Name::try_unpack(ds)?,
            permission: Name::try_unpack(ds)?,
        })
    }
}

/// An EOSIO action to be dispatched inline.
pub struct Action {
    pub account: Name,
    pub name: Name,
    pub authorization: &'static [PermissionLevel],
    pub data: &'static [u8],
}

impl Action {
    /// Send this action inline (calls the EOSIO `send_inline` intrinsic).
    pub fn send(&self) {
        let mut ds = DataStream::new(512);
        self.account.pack(&mut ds);
        self.name.pack(&mut ds);

        // pack authorization as a vector
        let auth_len = self.authorization.len() as u32;
        auth_len.pack(&mut ds);
        for auth in self.authorization {
            auth.pack(&mut ds);
        }

        // pack data as a vector (length prefix + raw bytes)
        let data_len = self.data.len() as u32;
        data_len.pack(&mut ds);
        ds.write_bytes(self.data);

        let buf = ds.as_slice();
        // SAFETY: buf points to a valid stack buffer that outlives the FFI call.
        unsafe {
            crate::intrinsics::send_inline(buf.as_ptr(), buf.len() as u32);
        }
    }
}

/// Builder for sending inline actions with proper authorization.
///
/// Uses the contract's `eosio.code` permission by default, which is the
/// correct pattern for inline actions. The deploying account must have set:
/// ```sh
/// cleos set account permission <account> active \
///   '{"threshold":1,"keys":[{"key":"<KEY>","weight":1}],"accounts":[{"permission":{"actor":"<account>","permission":"eosio.code"},"weight":1}]}' \
///   owner -p <account>@active
/// ```
pub struct InlineAction {
    account: Name,
    action_name: Name,
    auth_ds: DataStream,
    auth_count: u32,
    data_ds: DataStream,
}

impl InlineAction {
    /// Create a new inline action targeting `account::action_name`.
    pub fn new(account: Name, action_name: Name) -> Self {
        Self {
            account,
            action_name,
            auth_ds: DataStream::new(64),
            auth_count: 0,
            data_ds: DataStream::new(256),
        }
    }

    /// Add an authorization entry.
    pub fn add_auth(mut self, perm: PermissionLevel) -> Self {
        perm.pack(&mut self.auth_ds);
        self.auth_count += 1;
        self
    }

    /// Authorize as `contract@active` (the standard for inline actions).
    ///
    /// The contract account must have the `eosio.code` virtual permission
    /// linked to `active` for this to work. See the `cleos set account
    /// permission` command in the struct-level docs.
    pub fn auth_self(self, contract: Name) -> Self {
        self.add_auth(PermissionLevel::active(contract))
    }

    /// Pack a value into the action data.
    pub fn pack_data<T: Pack>(mut self, value: &T) -> Self {
        value.pack(&mut self.data_ds);
        self
    }

    /// Send the inline action.
    pub fn send(self) {
        let mut ds = DataStream::new(512);

        // Pack header
        self.account.pack(&mut ds);
        self.action_name.pack(&mut ds);

        // Pack authorization vector (count + raw pre-packed bytes)
        self.auth_count.pack(&mut ds);
        ds.write_bytes(self.auth_ds.as_slice());

        // Pack data vector (length prefix + raw pre-packed bytes)
        let data_bytes = self.data_ds.as_slice();
        (data_bytes.len() as u32).pack(&mut ds);
        ds.write_bytes(data_bytes);

        let buf = ds.as_slice();
        // SAFETY: buf points to a valid stack buffer that outlives the FFI call.
        unsafe {
            crate::intrinsics::send_inline(buf.as_ptr(), buf.len() as u32);
        }
    }
}

// ————————————————————————————————————————————————————————
// ActionWrapper — type-safe inline action invoker
// ————————————————————————————————————————————————————————

/// Type-safe wrapper for sending an inline action with a known argument tuple.
///
/// Mirrors the CDT `eosio::action_wrapper` template — bind the target
/// `(account, action_name)` and the auths once, then call `.send(&args)` with
/// a tuple matching the action's signature.
///
/// # Example
/// ```ignore
/// use eosio_contract::*;
///
/// // Bind eosio.token::transfer(from, to, qty, memo) as a typed wrapper.
/// let transfer = ActionWrapper::new(n!("eosio.token"), n!("transfer"))
///     .with_auth_self(self.get_self());
///
/// transfer.send(&(from, to, qty, EosioString::from_str("memo")));
/// ```
pub struct ActionWrapper {
    account: Name,
    action_name: Name,
    auths: [PermissionLevel; 4],
    auth_count: usize,
}

impl ActionWrapper {
    /// Create a new wrapper without any authorizations.
    pub const fn new(account: Name, action_name: Name) -> Self {
        Self {
            account,
            action_name,
            auths: [PermissionLevel {
                actor: Name(0),
                permission: Name(0),
            }; 4],
            auth_count: 0,
        }
    }

    /// Replace the authorization list with a single entry.
    pub fn with_auth(mut self, auth: PermissionLevel) -> Self {
        self.auths[0] = auth;
        self.auth_count = 1;
        self
    }

    /// Append an additional authorization (up to 4 total).
    pub fn add_auth(mut self, auth: PermissionLevel) -> Self {
        crate::check(self.auth_count < 4, "ActionWrapper: max 4 authorizations");
        self.auths[self.auth_count] = auth;
        self.auth_count += 1;
        self
    }

    /// Convenience: authorize as `contract@active`.
    pub fn with_auth_self(self, contract: Name) -> Self {
        self.with_auth(PermissionLevel::active(contract))
    }

    /// Send the action with the given args (any `Pack` value, typically a tuple).
    pub fn send<T: Pack>(&self, args: &T) {
        let mut data_ds = DataStream::new(crate::serialize::DATASTREAM_STACK_CAPACITY);
        args.pack(&mut data_ds);
        let data = data_ds.as_slice();

        let mut ds = DataStream::new(crate::serialize::DATASTREAM_STACK_CAPACITY);
        self.account.pack(&mut ds);
        self.action_name.pack(&mut ds);

        // authorization vector
        (self.auth_count as u32).pack(&mut ds);
        for i in 0..self.auth_count {
            self.auths[i].pack(&mut ds);
        }

        // data vector (length prefix + raw bytes)
        (data.len() as u32).pack(&mut ds);
        ds.write_bytes(data);

        let buf = ds.as_slice();
        // SAFETY: buf points to a stack buffer that outlives the FFI call.
        unsafe {
            crate::intrinsics::send_inline(buf.as_ptr(), buf.len() as u32);
        }
    }
}
