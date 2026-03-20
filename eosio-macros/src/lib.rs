//! Procedural macros for the EOSIO/WAX Rust contract framework.
//!
//! Provides:
//! - `#[derive(Pack)]` — auto-implement EOSIO binary serialization
//! - `#[derive(Unpack)]` — auto-implement EOSIO binary deserialization
//! - `#[derive(TableRow)]` — auto-implement the `TableRow` trait (requires `primary_key` field or `#[primary]` attr)
//! - `#[eosio_contract]` — mark a struct as an EOSIO contract, generating the `apply` dispatcher
//! - `#[eosio_action]` — mark a method as a contract action

extern crate proc_macro;

use proc_macro::TokenStream;
use quote::quote;
use syn::{parse_macro_input, DeriveInput, Data, Fields, ItemImpl, ImplItem, FnArg, Pat, Meta};

/// Derive `Pack` for a struct — packs each field in order.
#[proc_macro_derive(Pack)]
pub fn derive_pack(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();

    let fields = match &input.data {
        Data::Struct(data) => match &data.fields {
            Fields::Named(fields) => &fields.named,
            _ => panic!("Pack can only be derived for structs with named fields"),
        },
        _ => panic!("Pack can only be derived for structs"),
    };

    let pack_stmts = fields.iter().map(|f| {
        let ident = &f.ident;
        quote! { self.#ident.pack(ds); }
    });

    let size_stmts = fields.iter().map(|f| {
        let ident = &f.ident;
        quote! { size += self.#ident.pack_size(); }
    });

    let expanded = quote! {
        impl #impl_generics eosio_core::Pack for #name #ty_generics #where_clause {
            fn pack(&self, ds: &mut eosio_core::DataStream) {
                #(#pack_stmts)*
            }
            fn pack_size(&self) -> usize {
                let mut size = 0usize;
                #(#size_stmts)*
                size
            }
        }
    };

    TokenStream::from(expanded)
}

/// Derive `Unpack` for a struct — unpacks each field in order.
#[proc_macro_derive(Unpack)]
pub fn derive_unpack(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();

    let fields = match &input.data {
        Data::Struct(data) => match &data.fields {
            Fields::Named(fields) => &fields.named,
            _ => panic!("Unpack can only be derived for structs with named fields"),
        },
        _ => panic!("Unpack can only be derived for structs"),
    };

    let unpack_stmts = fields.iter().map(|f| {
        let ident = &f.ident;
        let ty = &f.ty;
        quote! { #ident: <#ty as eosio_core::Unpack>::unpack(ds), }
    });

    let expanded = quote! {
        impl #impl_generics eosio_core::Unpack for #name #ty_generics #where_clause {
            fn unpack(ds: &mut eosio_core::DataStream) -> Self {
                Self {
                    #(#unpack_stmts)*
                }
            }
        }
    };

    TokenStream::from(expanded)
}

/// Derive `TableRow` for a struct. The first field is used as the primary key.
/// The field must be `u64` or a type with a `.raw() -> u64` method (like `Name`).
///
/// Optionally annotate a field with `#[primary]` to choose a different primary key field.
/// Annotate fields with `#[secondary]` to create secondary indexes for those fields.
///
/// # Example
/// ```ignore
/// #[derive(Pack, Unpack, TableRow)]
/// pub struct NftAsset {
///     #[primary]
///     pub asset_id: u64,
///     #[secondary]
///     pub owner: Name,       // secondary index 0 (idx64)
///     #[secondary]
///     pub collection: Name,  // secondary index 1 (idx64)
///     pub data: u64,
/// }
///
/// // Then query by secondary:
/// let table = PrimaryTable::<NftAsset>::new(code, scope, n!("assets"));
/// let row = table.find_by_secondary(0, SecondaryKind::Idx64, &SecondaryValue::U64(owner.raw()));
/// ```
#[proc_macro_derive(TableRow, attributes(primary, secondary))]
pub fn derive_table_row(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();

    let fields = match &input.data {
        Data::Struct(data) => match &data.fields {
            Fields::Named(fields) => &fields.named,
            _ => panic!("TableRow can only be derived for structs with named fields"),
        },
        _ => panic!("TableRow can only be derived for structs"),
    };

    // Find the primary key field — either tagged #[primary] or the first field.
    let pk_field = fields
        .iter()
        .find(|f| f.attrs.iter().any(|a| a.path().is_ident("primary")))
        .or_else(|| fields.iter().next())
        .expect("TableRow struct must have at least one field");

    let pk_ident = &pk_field.ident;
    let pk_ty = &pk_field.ty;

    let pk_expr = make_u64_expr(pk_ident.as_ref().unwrap(), pk_ty);

    // Collect secondary index fields in order
    let secondary_fields: Vec<_> = fields
        .iter()
        .filter(|f| f.attrs.iter().any(|a| a.path().is_ident("secondary")))
        .collect();

    let num_sec = secondary_fields.len();

    let secondary_arms: Vec<_> = secondary_fields
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let ident = f.ident.as_ref().unwrap();
            let ty = &f.ty;
            let sec_expr = make_secondary_expr(ident, ty);
            quote! { #i => #sec_expr, }
        })
        .collect();

    let secondary_key_fn = if num_sec > 0 {
        quote! {
            fn num_secondary_indexes() -> usize { #num_sec }

            fn secondary_key(&self, index: usize) -> eosio_core::SecondaryValue {
                match index {
                    #(#secondary_arms)*
                    _ => eosio_core::SecondaryValue::U64(0),
                }
            }
        }
    } else {
        quote! {}
    };

    let expanded = quote! {
        impl #impl_generics eosio_core::TableRow for #name #ty_generics #where_clause {
            fn primary_key(&self) -> u64 {
                #pk_expr
            }
            #secondary_key_fn
        }
    };

    TokenStream::from(expanded)
}

/// Helper: generate a u64 expression from a field for primary keys.
fn make_u64_expr(ident: &syn::Ident, ty: &syn::Type) -> proc_macro2::TokenStream {
    let is_u64 = if let syn::Type::Path(tp) = ty {
        tp.path.is_ident("u64")
    } else {
        false
    };

    if is_u64 {
        quote! { self.#ident }
    } else {
        // Assume it has a `.raw()` method (like Name, Symbol)
        quote! { self.#ident.raw() }
    }
}

/// Helper: generate a SecondaryValue expression for a secondary index field.
fn make_secondary_expr(ident: &syn::Ident, ty: &syn::Type) -> proc_macro2::TokenStream {
    let type_name = if let syn::Type::Path(tp) = ty {
        tp.path.segments.last().map(|s| s.ident.to_string())
    } else {
        None
    };

    match type_name.as_deref() {
        Some("u64") => quote! { eosio_core::SecondaryValue::U64(self.#ident) },
        Some("u128") => quote! { eosio_core::SecondaryValue::U128(self.#ident) },
        Some("i64") => quote! { eosio_core::SecondaryValue::U64(self.#ident as u64) },
        Some("Name") => quote! { eosio_core::SecondaryValue::U64(self.#ident.raw()) },
        Some("Symbol") => quote! { eosio_core::SecondaryValue::U64(self.#ident.raw()) },
        // Default: assume .raw() -> u64
        _ => quote! { eosio_core::SecondaryValue::U64(self.#ident.raw()) },
    }
}

/// Attribute macro for contract `impl` blocks. Generates the WASM `apply` entry point
/// with built-in anti-hijacking protection.
///
/// ## Security model
///
/// The generated `apply()` function:
/// 1. **Only dispatches contract actions when `code == receiver`** — prevents external
///    contracts from invoking your actions via notifications.
/// 2. **Only dispatches notifications for explicitly registered `#[eosio_notify]` handlers**
///    with **source contract verification** — prevents fake token deposit attacks.
/// 3. **Ignores all unrecognized actions and notifications** — no wildcard dispatch.
///
/// ## Usage
///
/// ```ignore
/// #[eosio_contract]
/// impl MyContract {
///     #[eosio_action]
///     fn transfer(&self, from: Name, to: Name, quantity: Asset, memo: Name) { ... }
///
///     // Handle transfer notifications ONLY from eosio.token
///     #[eosio_notify("eosio.token::transfer")]
///     fn on_transfer(&self, from: Name, to: Name, quantity: Asset, memo: Name) { ... }
/// }
/// ```
#[proc_macro_attribute]
pub fn eosio_contract(_attr: TokenStream, item: TokenStream) -> TokenStream {
    let input = parse_macro_input!(item as ItemImpl);
    let struct_ty = &input.self_ty;

    // Collect all methods marked with #[eosio_action]
    let mut action_arms = Vec::new();
    // Collect all methods marked with #[eosio_notify("contract::action")]
    let mut notify_arms = Vec::new();
    let mut cleaned_items = Vec::new();

    for impl_item in &input.items {
        match impl_item {
            ImplItem::Fn(method) => {
                let is_action = method
                    .attrs
                    .iter()
                    .any(|a| a.path().is_ident("eosio_action"));

                let notify_attr = method
                    .attrs
                    .iter()
                    .find(|a| a.path().is_ident("eosio_notify"));

                if is_action {
                    let method_name = &method.sig.ident;
                    let action_name_str = method_name.to_string();

                    // Collect parameters (skip &self)
                    let params: Vec<_> = method
                        .sig
                        .inputs
                        .iter()
                        .filter_map(|arg| {
                            if let FnArg::Typed(pat_type) = arg {
                                if let Pat::Ident(pat_ident) = &*pat_type.pat {
                                    let param_name = &pat_ident.ident;
                                    let param_ty = &pat_type.ty;
                                    return Some((param_name.clone(), param_ty.clone()));
                                }
                            }
                            None
                        })
                        .collect();

                    let unpack_stmts: Vec<_> = params
                        .iter()
                        .map(|(name, ty)| {
                            quote! {
                                let #name = <#ty as eosio_core::Unpack>::unpack(&mut ds);
                            }
                        })
                        .collect();

                    let param_names: Vec<_> = params.iter().map(|(name, _)| name).collect();

                    action_arms.push(quote! {
                        x if x == eosio_core::Name::from_str(#action_name_str).raw() => {
                            let action_data = eosio_core::read_action();
                            let size = eosio_core::get_action_data_size() as usize;
                            let mut ds = eosio_core::DataStream::from_bytes(&action_data[..size]);
                            #(#unpack_stmts)*
                            contract.#method_name(#(#param_names),*);
                        }
                    });

                    // Remove the #[eosio_action] attribute from the method
                    let mut clean_method = method.clone();
                    clean_method
                        .attrs
                        .retain(|a| !a.path().is_ident("eosio_action"));
                    cleaned_items.push(ImplItem::Fn(clean_method));
                } else if let Some(attr) = notify_attr {
                    // Parse #[eosio_notify("contract::action")]
                    let notify_spec = match &attr.meta {
                        Meta::List(list) => {
                            let tokens = list.tokens.to_string();
                            let tokens = tokens.trim_matches('"').to_string();
                            tokens
                        }
                        _ => panic!("#[eosio_notify] requires format: #[eosio_notify(\"contract::action\")]"),
                    };

                    let parts: Vec<&str> = notify_spec.split("::").collect();
                    if parts.len() != 2 {
                        panic!("#[eosio_notify] format must be \"contract::action\", got: {}", notify_spec);
                    }
                    let source_contract = parts[0].to_string();
                    let notify_action = parts[1].to_string();

                    let method_name = &method.sig.ident;

                    // Collect parameters (skip &self)
                    let params: Vec<_> = method
                        .sig
                        .inputs
                        .iter()
                        .filter_map(|arg| {
                            if let FnArg::Typed(pat_type) = arg {
                                if let Pat::Ident(pat_ident) = &*pat_type.pat {
                                    let param_name = &pat_ident.ident;
                                    let param_ty = &pat_type.ty;
                                    return Some((param_name.clone(), param_ty.clone()));
                                }
                            }
                            None
                        })
                        .collect();

                    let unpack_stmts: Vec<_> = params
                        .iter()
                        .map(|(name, ty)| {
                            quote! {
                                let #name = <#ty as eosio_core::Unpack>::unpack(&mut ds);
                            }
                        })
                        .collect();

                    let param_names: Vec<_> = params.iter().map(|(name, _)| name).collect();

                    // Generate a notify arm that verifies the source contract
                    notify_arms.push(quote! {
                        (source_code, notify_action)
                            if source_code == eosio_core::Name::from_str(#source_contract).raw()
                            && notify_action == eosio_core::Name::from_str(#notify_action).raw() =>
                        {
                            let action_data = eosio_core::read_action();
                            let size = eosio_core::get_action_data_size() as usize;
                            let mut ds = eosio_core::DataStream::from_bytes(&action_data[..size]);
                            #(#unpack_stmts)*
                            contract.#method_name(#(#param_names),*);
                        }
                    });

                    // Remove the #[eosio_notify] attribute from the method
                    let mut clean_method = method.clone();
                    clean_method
                        .attrs
                        .retain(|a| !a.path().is_ident("eosio_notify"));
                    cleaned_items.push(ImplItem::Fn(clean_method));
                } else {
                    cleaned_items.push(impl_item.clone());
                }
            }
            other => {
                cleaned_items.push(other.clone());
            }
        }
    }

    let mut clean_impl = input.clone();
    clean_impl.items = cleaned_items;

    // Build the notification dispatch block
    let notify_dispatch = if notify_arms.is_empty() {
        // No notification handlers registered — ignore all notifications
        quote! {
            // No notification handlers registered — all notifications are ignored.
            // This prevents any external contract from triggering code in this contract
            // via require_recipient().
        }
    } else {
        quote! {
            // Notification dispatch — only handles explicitly registered contract::action pairs.
            // Each handler verifies the source contract (code) to prevent spoofed notifications.
            match (code, action) {
                #(#notify_arms)*
                _ => {
                    // Unrecognized notification source or action — silently ignore.
                    // This prevents attackers from triggering unintended behavior.
                }
            }
        }
    };

    let expanded = quote! {
        #clean_impl

        #[no_mangle]
        pub extern "C" fn apply(receiver: u64, code: u64, action: u64) {
            let contract = <#struct_ty>::new(
                eosio_core::Name::new(receiver),
                eosio_core::Name::new(code),
                eosio_core::Name::new(action),
            );

            if code == receiver {
                // Direct action call — only the contract itself can trigger these.
                // This is the primary anti-hijacking guard: no external contract can
                // invoke our actions through notifications or inline actions that set
                // code != receiver.
                match action {
                    #(#action_arms)*
                    _ => {
                        // Unknown action — silently ignore.
                    }
                }
            } else {
                // code != receiver: this is a notification from another contract.
                // SECURITY: We only dispatch to explicitly registered #[eosio_notify]
                // handlers that verify the exact source contract. This prevents:
                //   - Fake token deposit attacks (attacker deploys fake eosio.token)
                //   - Notification replay from untrusted contracts
                //   - Action spoofing via require_recipient()
                #notify_dispatch
            }
        }
    };

    TokenStream::from(expanded)
}

/// Marker attribute for action methods inside `#[eosio_contract]` impl blocks.
/// This attribute is consumed by `#[eosio_contract]` and does not modify the function itself.
#[proc_macro_attribute]
pub fn eosio_action(_attr: TokenStream, item: TokenStream) -> TokenStream {
    // Just pass through — the real work happens in eosio_contract
    item
}

/// Marker attribute for notification handlers inside `#[eosio_contract]` impl blocks.
///
/// Format: `#[eosio_notify("contract_name::action_name")]`
///
/// The generated `apply()` will ONLY dispatch to this handler when the notification
/// comes from the exact specified contract. This prevents fake notification attacks.
///
/// ## Example
/// ```ignore
/// #[eosio_notify("eosio.token::transfer")]
/// fn on_transfer(&self, from: Name, to: Name, quantity: Asset, memo: Name) {
///     // This is ONLY called for real eosio.token transfers.
///     // A fake token contract sending a transfer notification will be ignored.
/// }
/// ```
#[proc_macro_attribute]
pub fn eosio_notify(_attr: TokenStream, item: TokenStream) -> TokenStream {
    // Just pass through — the real work happens in eosio_contract
    item
}
