use crate::action::InlineAction;
use crate::intrinsics::current_receiver;
use crate::name::Name;
use crate::serialize::{try_pack_varuint32, DataStream, Pack};

/// Trait for types that can be emitted as on-chain events.
///
/// Implemented automatically by `#[derive(Event)]`. Enables heterogeneous
/// batch emission via `emit_events()` — different event types can be
/// collected as `&dyn EmitEvent` and emitted together.
pub trait EmitEvent {
    /// The EOSIO name used as the inline action name for this event.
    fn event_name(&self) -> Name;

    /// Pack the event data into the given `DataStream`.
    fn pack_event(&self, ds: &mut DataStream);

    /// Emit this single event as an inline action to self.
    fn emit(&self) {
        emit_event_raw(self.event_name(), |ds| self.pack_event(ds));
    }
}

/// Emit a typed event as an inline action to self.
///
/// Events appear in the transaction's action traces, allowing off-chain
/// services (Hyperion, dfuse/Streaming, Chronicle) to subscribe and filter
/// by `(contract_account, event_name)`.
///
/// # How off-chain subscription works
///
/// 1. **Hyperion**: `GET /v2/history/get_actions?account=<contract>&filter=<contract>:eventname`
/// 2. **dfuse/Streaming**: GraphQL subscription filtering `receiver` + `action`
/// 3. **Chronicle**: WASM filter matching `receiver` + `action` in action traces
///
/// # Example
///
/// ```ignore
/// use eosio_contract::*;
///
/// #[derive(Pack, Event)]
/// #[event_name("transfer")]
/// pub struct TransferEvent {
///     pub from: Name,
///     pub to: Name,
///     pub quantity: Asset,
/// }
///
/// // In your action handler:
/// TransferEvent { from, to, quantity }.emit();
///
/// // Or manually:
/// emit_event(n!("transfer"), &TransferEvent { from, to, quantity });
/// ```
pub fn emit_event<T: Pack>(event_name: Name, data: &T) {
    let self_account = Name(unsafe { current_receiver() });
    InlineAction::new(self_account, event_name)
        .auth_self(self_account)
        .pack_data(data)
        .send();
}

/// Internal helper — emit an event using a closure that writes to a DataStream.
fn emit_event_raw<F: FnOnce(&mut DataStream)>(event_name: Name, pack_fn: F) {
    let self_account = Name(unsafe { current_receiver() });
    let mut data_ds = DataStream::new(256);
    pack_fn(&mut data_ds);

    // Build and send the inline action manually to avoid double-packing
    let mut ds = DataStream::new(512);
    self_account.pack(&mut ds);
    event_name.pack(&mut ds);

    // Authorization: [self@active]
    try_pack_varuint32(&mut ds, 1).unwrap_or_else(|err| err.abort());
    self_account.pack(&mut ds);
    Name::from_str("active").pack(&mut ds);

    // Data
    let data_bytes = data_ds.as_slice();
    try_pack_varuint32(&mut ds, data_bytes.len() as u32)
        .unwrap_or_else(|err| err.abort());
    ds.write_bytes(data_bytes);

    let buf = ds.as_slice();
    unsafe {
        crate::intrinsics::send_inline(buf.as_ptr(), buf.len() as u32);
    }
}

/// Emit multiple events at once. Accepts a slice of trait objects so
/// different event types can be mixed in a single call.
///
/// # Example
///
/// ```ignore
/// let events: &[&dyn EmitEvent] = &[
///     &TransferLog { from, to, quantity },
///     &BalanceUpdate { account: to, new_balance },
/// ];
/// emit_events(events);
/// ```
pub fn emit_events(events: &[&dyn EmitEvent]) {
    for event in events {
        event.emit();
    }
}

/// Convenience macro to emit multiple events of potentially different types.
///
/// # Example
///
/// ```ignore
/// emit_all!(
///     TransferLog { from, to, quantity },
///     BalanceUpdate { account: to, new_balance },
/// );
/// ```
#[macro_export]
macro_rules! emit_all {
    ($($event:expr),+ $(,)?) => {{
        $( eosio_core::EmitEvent::emit(&$event); )+
    }};
}
