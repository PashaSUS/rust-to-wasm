use crate::name::Name;
use alloc::vec::Vec;

use crate::serialize::{DataStream, Pack, Result, Unpack};

/// An EOSIO permission level (actor + permission).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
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

/// An owned EOSIO action.
///
/// This matches CDT's `eosio::action`: it can be packed into an inline or
/// deferred transaction and unpacked from the currently executing transaction.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Action {
    pub account: Name,
    pub name: Name,
    pub authorization: Vec<PermissionLevel>,
    pub data: Vec<u8>,
}

impl Action {
    pub fn new(
        account: Name,
        name: Name,
        authorization: Vec<PermissionLevel>,
        data: Vec<u8>,
    ) -> Self {
        Self {
            account,
            name,
            authorization,
            data,
        }
    }

    /// Construct an action by packing a typed argument value.
    pub fn from_value<T: Pack>(
        account: Name,
        name: Name,
        authorization: Vec<PermissionLevel>,
        value: &T,
    ) -> Self {
        let mut ds = DataStream::new(value.pack_size());
        value.pack(&mut ds);
        Self::new(account, name, authorization, ds.into_bytes())
    }

    /// Serialize this action with the same layout as `eosio::action::send()`.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut ds = DataStream::new(self.pack_size());
        self.pack(&mut ds);
        ds.into_bytes()
    }

    /// Send this action inline (calls the EOSIO `send_inline` intrinsic).
    pub fn send(&self) {
        let buf = self.to_bytes();
        // SAFETY: `buf` remains alive for the duration of the host call.
        unsafe {
            crate::intrinsics::send_inline(buf.as_ptr(), buf.len() as u32);
        }
    }

    /// Send this action as a context-free inline action.
    pub fn send_context_free(&self) {
        let buf = self.to_bytes();
        // SAFETY: `buf` remains alive for the duration of the host call.
        unsafe {
            crate::intrinsics::send_context_free_inline(buf.as_ptr(), buf.len() as u32);
        }
    }
}

impl Pack for Action {
    fn pack_size(&self) -> usize {
        self.account.pack_size()
            + self.name.pack_size()
            + self.authorization.pack_size()
            + self.data.pack_size()
    }

    fn try_pack(&self, ds: &mut DataStream) -> Result<()> {
        self.account.try_pack(ds)?;
        self.name.try_pack(ds)?;
        self.authorization.try_pack(ds)?;
        self.data.try_pack(ds)
    }
}

impl Unpack for Action {
    fn try_unpack(ds: &mut DataStream) -> Result<Self> {
        Ok(Self {
            account: Name::try_unpack(ds)?,
            name: Name::try_unpack(ds)?,
            authorization: Vec::<PermissionLevel>::try_unpack(ds)?,
            data: Vec::<u8>::try_unpack(ds)?,
        })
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
    auths: Vec<PermissionLevel>,
    data_ds: DataStream,
}

impl InlineAction {
    /// Create a new inline action targeting `account::action_name`.
    pub fn new(account: Name, action_name: Name) -> Self {
        Self {
            account,
            action_name,
            auths: Vec::new(),
            data_ds: DataStream::new(256),
        }
    }

    /// Add an authorization entry.
    pub fn add_auth(mut self, perm: PermissionLevel) -> Self {
        self.auths.push(perm);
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

    /// Convert the builder into the owned CDT-compatible action type.
    pub fn into_action(self) -> Action {
        Action::new(
            self.account,
            self.action_name,
            self.auths,
            self.data_ds.into_bytes(),
        )
    }

    /// Serialize the inline action using CDT-compatible vector prefixes.
    pub fn into_bytes(self) -> Vec<u8> {
        self.into_action().to_bytes()
    }

    /// Send the inline action.
    pub fn send(self) {
        self.into_action().send();
    }

    /// Send a context-free inline action.
    pub fn send_context_free(self) {
        self.into_action().send_context_free();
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
    auths: Vec<PermissionLevel>,
}

impl ActionWrapper {
    /// Create a new wrapper without any authorizations.
    pub fn new(account: Name, action_name: Name) -> Self {
        Self {
            account,
            action_name,
            auths: Vec::new(),
        }
    }

    /// Replace the authorization list with a single entry.
    pub fn with_auth(mut self, auth: PermissionLevel) -> Self {
        self.auths.clear();
        self.auths.push(auth);
        self
    }

    /// Append an additional authorization.
    pub fn add_auth(mut self, auth: PermissionLevel) -> Self {
        self.auths.push(auth);
        self
    }

    /// Convenience: authorize as `contract@active`.
    pub fn with_auth_self(self, contract: Name) -> Self {
        self.with_auth(PermissionLevel::active(contract))
    }

    /// Build an owned action with the given args.
    pub fn to_action<T: Pack>(&self, args: &T) -> Action {
        let mut data_ds = DataStream::new(crate::serialize::DATASTREAM_STACK_CAPACITY);
        args.pack(&mut data_ds);
        Action::new(
            self.account,
            self.action_name,
            self.auths.clone(),
            data_ds.into_bytes(),
        )
    }

    /// Send the action with the given args (any `Pack` value, typically a tuple).
    pub fn send<T: Pack>(&self, args: &T) {
        self.to_action(args).send();
    }

    /// Send the action as context-free inline.
    pub fn send_context_free<T: Pack>(&self, args: &T) {
        self.to_action(args).send_context_free();
    }
}

/// Dispatch-time handling for WAX action return values.
///
/// `()` intentionally performs no host call. Every serializable non-unit type
/// is packed and passed to `set_action_return_value`, keeping generated ABI
/// `action_results` and runtime behavior in sync.
pub trait ActionReturn {
    fn set_action_return_value(&self);
}

impl ActionReturn for () {
    fn set_action_return_value(&self) {}
}

impl<T: Pack> ActionReturn for T {
    fn set_action_return_value(&self) {
        let mut ds = DataStream::new(self.pack_size());
        self.pack(&mut ds);
        let bytes = ds.as_slice();
        unsafe {
            crate::intrinsics::set_action_return_value(bytes.as_ptr(), bytes.len() as u32);
        }
    }
}

pub fn set_action_return<T: ActionReturn>(value: &T) {
    value.set_action_return_value();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_vectors_use_varuint32_like_wax_cdt() {
        let action = Action {
            account: Name::from_str("eosio.token"),
            name: Name::from_str("transfer"),
            authorization: alloc::vec![PermissionLevel::active(Name::from_str("alice"))],
            data: alloc::vec![0x5a; 130],
        };
        let bytes = action.to_bytes();

        assert_eq!(bytes[16], 1);
        assert_eq!(&bytes[33..35], &[0x82, 0x01]);
        assert_eq!(bytes.len(), 16 + 1 + 16 + 2 + action.data.len());

        let mut ds = DataStream::from_bytes(bytes.as_slice());
        let unpacked = Action::try_unpack(&mut ds).unwrap();
        assert_eq!(unpacked.account, action.account);
        assert_eq!(unpacked.authorization, action.authorization);
        assert_eq!(unpacked.data, action.data);
    }
}
