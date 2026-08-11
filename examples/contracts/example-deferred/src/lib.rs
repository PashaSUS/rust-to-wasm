#![no_std]
#![no_main]

extern crate alloc;

use alloc::vec;
use eosio_contract::*;

/// Rust enum encoded as an EOSIO ABI variant (varuint32 index + value).
#[derive(Clone, Pack, Unpack)]
pub enum DeferredPayload {
    Number(u64),
    Message(EosioString),
}

pub struct DeferredContract {
    receiver: Name,
    _code: Name,
    _action: Name,
}

impl DeferredContract {
    pub fn new(receiver: Name, code: Name, action: Name) -> Self {
        Self {
            receiver,
            _code: code,
            _action: action,
        }
    }
}

#[eosio_contract]
impl DeferredContract {
    /// Schedule or replace a deferred call authorized by this contract.
    #[eosio_action("schedule.job")]
    pub fn schedule_job(
        &self,
        payer: Name,
        sender_id: u128,
        delay_sec: u32,
        payload: DeferredPayload,
    ) {
        require_auth_name(payer);
        let action = Action::from_value(
            self.receiver,
            n!("runjob"),
            vec![PermissionLevel::active(self.receiver)],
            &(payer, payload),
        );
        let mut transaction = Transaction::with_action(action);
        transaction.header.delay_sec = VarUint32(delay_sec);
        transaction.send(sender_id, payer, true);
    }

    /// Cancel an in-flight deferred transaction and return whether it existed.
    #[eosio_action]
    pub fn canceljob(&self, payer: Name, sender_id: u128) -> bool {
        require_auth_name(payer);
        cancel_deferred(sender_id)
    }

    /// Deferred target. Production contracts would perform their work here.
    #[eosio_action]
    pub fn runjob(&self, payer: Name, _payload: DeferredPayload) {
        require_auth_name(self.receiver);
        print("deferred job executed for ");
        print_name(&payer);
    }

    /// Decode the canonical failure payload sent by `eosio::onerror`.
    #[eosio_notify("eosio::onerror")]
    pub fn on_error(&self, sender_id: u128, sent_trx: Bytes) {
        let error = OnError {
            sender_id,
            sent_trx,
        };
        let transaction = error.unpack_sent_transaction();
        print("deferred transaction failed; action count: ");
        print_u64(transaction.actions.len() as u64);
    }
}
