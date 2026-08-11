//! Procedural macros for the EOSIO/WAX Rust contract framework.
//!
//! Provides:
//! - `#[derive(Pack)]` — auto-implement EOSIO binary serialization
//! - `#[derive(Unpack)]` — auto-implement EOSIO binary deserialization
//! - `#[derive(TableRow)]` — auto-implement the `TableRow` trait (requires `primary_key` field or `#[primary]` attr)
//! - `#[derive(Event)]` — auto-implement on-chain event emission via `.emit()`
//! - `#[eosio_contract]` — mark a struct as an EOSIO contract, generating the `apply` dispatcher
//! - `#[eosio_action]` — mark a method as a contract action

extern crate proc_macro;

use proc_macro::TokenStream;
use quote::quote;
use syn::{
    parse_macro_input, punctuated::Punctuated, Data, DeriveInput, Fields, FnArg, ImplItem,
    ItemImpl, LitStr, Pat, Token,
};

fn is_valid_eosio_name(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() > 13 {
        return false;
    }
    bytes.iter().enumerate().all(|(index, byte)| {
        let encoded = match *byte {
            b'.' => 0,
            b'1'..=b'5' => (*byte - b'1') + 1,
            b'a'..=b'z' => (*byte - b'a') + 6,
            _ => return false,
        };
        index < 12 || encoded <= 0x0f
    })
}

fn action_name(method: &syn::ImplItemFn) -> syn::Result<String> {
    let default = method.sig.ident.to_string();
    let Some(attr) = method
        .attrs
        .iter()
        .find(|attr| attr.path().is_ident("eosio_action"))
    else {
        return Ok(default);
    };
    let value = match &attr.meta {
        syn::Meta::Path(_) => default,
        syn::Meta::List(_) => attr.parse_args::<LitStr>()?.value(),
        _ => {
            return Err(syn::Error::new_spanned(
                attr,
                "use #[eosio_action] or #[eosio_action(\"chain.name\")]",
            ))
        }
    };
    if !is_valid_eosio_name(&value) {
        return Err(syn::Error::new_spanned(
            attr,
            "action name is not a valid EOSIO name",
        ));
    }
    Ok(value)
}

/// Derive `Pack` for a struct — packs each field in order.
#[proc_macro_derive(Pack)]
pub fn derive_pack(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();

    let (size_body, pack_body) = match &input.data {
        Data::Struct(data) => {
            let accesses: Vec<proc_macro2::TokenStream> = match &data.fields {
                Fields::Named(fields) => fields
                    .named
                    .iter()
                    .map(|field| {
                        let ident = field.ident.as_ref().unwrap();
                        quote! { #ident }
                    })
                    .collect(),
                Fields::Unnamed(fields) => fields
                    .unnamed
                    .iter()
                    .enumerate()
                    .map(|(index, _)| {
                        let index = syn::Index::from(index);
                        quote! { #index }
                    })
                    .collect(),
                Fields::Unit => Vec::new(),
            };
            let size_stmts = accesses.iter().map(|field| {
                quote! {
                    size += self.#field.pack_size();
                }
            });
            let pack_stmts = accesses.iter().map(|field| {
                quote! {
                    self.#field.try_pack(ds)?;
                }
            });
            (
                quote! { let mut size = 0usize; #(#size_stmts)* size },
                quote! { #(#pack_stmts)* Ok(()) },
            )
        }
        Data::Enum(data) => {
            let mut size_arms = Vec::new();
            let mut pack_arms = Vec::new();
            for (index, variant) in data.variants.iter().enumerate() {
                let variant_name = &variant.ident;
                let field = match &variant.fields {
                    Fields::Unnamed(fields) if fields.unnamed.len() == 1 => &fields.unnamed[0],
                    _ => {
                        return syn::Error::new_spanned(
                            variant,
                            "ABI variant alternatives must contain exactly one unnamed field",
                        )
                        .to_compile_error()
                        .into()
                    }
                };
                let _ = field;
                let tag = index as u32;
                size_arms.push(quote! {
                    Self::#variant_name(value) => {
                        eosio_contract::VarUint32(#tag).pack_size() + value.pack_size()
                    }
                });
                pack_arms.push(quote! {
                    Self::#variant_name(value) => {
                        eosio_contract::VarUint32(#tag).try_pack(ds)?;
                        value.try_pack(ds)
                    }
                });
            }
            (
                quote! { match self { #(#size_arms,)* } },
                quote! { match self { #(#pack_arms,)* } },
            )
        }
        Data::Union(_) => {
            return syn::Error::new_spanned(name, "Pack cannot be derived for unions")
                .to_compile_error()
                .into()
        }
    };

    let expanded = quote! {
        impl #impl_generics eosio_contract::Pack for #name #ty_generics #where_clause {
            fn pack_size(&self) -> usize {
                #size_body
            }

            fn try_pack(&self, ds: &mut eosio_contract::DataStream) -> eosio_contract::SerializeResult<()> {
                #pack_body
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

    let unpack_body = match &input.data {
        Data::Struct(data) => match &data.fields {
            Fields::Named(fields) => {
                let fields = fields.named.iter().map(|field| {
                    let ident = field.ident.as_ref().unwrap();
                    let ty = &field.ty;
                    quote! { #ident: <#ty as eosio_contract::Unpack>::try_unpack(ds)?, }
                });
                quote! { Ok(Self { #(#fields)* }) }
            }
            Fields::Unnamed(fields) => {
                let fields = fields.unnamed.iter().map(|field| {
                    let ty = &field.ty;
                    quote! { <#ty as eosio_contract::Unpack>::try_unpack(ds)?, }
                });
                quote! { Ok(Self(#(#fields)*)) }
            }
            Fields::Unit => quote! { Ok(Self) },
        },
        Data::Enum(data) => {
            let mut arms = Vec::new();
            for (index, variant) in data.variants.iter().enumerate() {
                let variant_name = &variant.ident;
                let ty = match &variant.fields {
                    Fields::Unnamed(fields) if fields.unnamed.len() == 1 => &fields.unnamed[0].ty,
                    _ => {
                        return syn::Error::new_spanned(
                            variant,
                            "ABI variant alternatives must contain exactly one unnamed field",
                        )
                        .to_compile_error()
                        .into()
                    }
                };
                let tag = index as u32;
                arms.push(quote! {
                    #tag => Ok(Self::#variant_name(<#ty as eosio_contract::Unpack>::try_unpack(ds)?))
                });
            }
            quote! {
                match eosio_contract::VarUint32::try_unpack(ds)?.0 {
                    #(#arms,)*
                    tag => Err(eosio_contract::SerializeError::InvalidVariantIndex(tag)),
                }
            }
        }
        Data::Union(_) => {
            return syn::Error::new_spanned(name, "Unpack cannot be derived for unions")
                .to_compile_error()
                .into()
        }
    };

    let expanded = quote! {
        impl #impl_generics eosio_contract::Unpack for #name #ty_generics #where_clause {
            fn try_unpack(ds: &mut eosio_contract::DataStream) -> eosio_contract::SerializeResult<Self> {
                #unpack_body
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
            _ => {
                return syn::Error::new_spanned(
                    name,
                    "TableRow can only be derived for structs with named fields",
                )
                .to_compile_error()
                .into()
            }
        },
        _ => {
            return syn::Error::new_spanned(name, "TableRow can only be derived for structs")
                .to_compile_error()
                .into()
        }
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
    if num_sec > 16 {
        return syn::Error::new_spanned(
            name,
            "WAX-CDT multi_index supports at most 16 secondary indexes",
        )
        .to_compile_error()
        .into();
    }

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

            fn secondary_key(&self, index: usize) -> eosio_contract::SecondaryValue {
                match index {
                    #(#secondary_arms)*
                    _ => eosio_contract::SecondaryValue::U64(0),
                }
            }
        }
    } else {
        quote! {}
    };

    let expanded = quote! {
        impl #impl_generics eosio_contract::TableRow for #name #ty_generics #where_clause {
            fn primary_key(&self) -> u64 {
                #pk_expr
            }
            #secondary_key_fn
        }
    };

    TokenStream::from(expanded)
}

/// Derive `Event` for a struct — generates an `.emit()` method that sends the
/// event as an inline action to self. Off-chain services (Hyperion, dfuse,
/// Chronicle) can subscribe to these by filtering action traces for the
/// contract account + event name.
///
/// The event name defaults to the struct name lowercased (max 12 chars, EOSIO
/// name rules). Override with `#[event_name("myevent")]`.
///
/// Requires `#[derive(Pack)]` on the same struct.
///
/// # Example
/// ```ignore
/// #[derive(Pack, Event)]
/// pub struct TransferLog {
///     pub from: Name,
///     pub to: Name,
///     pub quantity: Asset,
/// }
///
/// // Emits an inline action named "transferlog" with packed data:
/// TransferLog { from, to, quantity }.emit();
///
/// // Or with a custom name:
/// #[derive(Pack, Event)]
/// #[event_name("xferlog")]
/// pub struct TransferLog { ... }
/// ```
#[proc_macro_derive(Event, attributes(event_name))]
pub fn derive_event(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();

    // Check for #[event_name("...")] attribute, otherwise lowercase the struct name
    let event_name_str = input
        .attrs
        .iter()
        .find(|a| a.path().is_ident("event_name"))
        .and_then(|a| a.parse_args::<LitStr>().ok())
        .map(|lit| lit.value())
        .unwrap_or_else(|| name.to_string().to_lowercase());

    if !is_valid_eosio_name(&event_name_str) {
        return syn::Error::new_spanned(
            name,
            "event name is not a valid EOSIO name; set #[event_name(\"valid.name\")]",
        )
        .to_compile_error()
        .into();
    }

    let expanded = quote! {
        impl #impl_generics eosio_contract::EmitEvent for #name #ty_generics #where_clause {
            fn event_name(&self) -> eosio_contract::Name {
                eosio_contract::Name::from_str(#event_name_str)
            }

            fn pack_event(&self, ds: &mut eosio_contract::DataStream) {
                eosio_contract::Pack::pack(self, ds);
            }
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
        Some("u64") => quote! { eosio_contract::SecondaryValue::U64(self.#ident) },
        Some("u128") => quote! { eosio_contract::SecondaryValue::U128(self.#ident) },
        Some("f64") => quote! { eosio_contract::SecondaryValue::F64(self.#ident) },
        Some("Checksum256") => quote! { eosio_contract::SecondaryValue::Checksum256(self.#ident) },
        Some("i64") => quote! { eosio_contract::SecondaryValue::U64(self.#ident as u64) },
        Some("Name") => quote! { eosio_contract::SecondaryValue::U64(self.#ident.raw()) },
        Some("Symbol") => quote! { eosio_contract::SecondaryValue::U64(self.#ident.raw()) },
        // Default: assume .raw() -> u64
        _ => quote! { eosio_contract::SecondaryValue::U64(self.#ident.raw()) },
    }
}

/// Extract typed parameters from a method signature, skipping `&self`.
fn extract_params(method: &syn::ImplItemFn) -> Vec<(syn::Ident, Box<syn::Type>)> {
    method
        .sig
        .inputs
        .iter()
        .filter_map(|arg| {
            if let FnArg::Typed(pat_type) = arg {
                if let Pat::Ident(pat_ident) = &*pat_type.pat {
                    return Some((pat_ident.ident.clone(), pat_type.ty.clone()));
                }
            }
            None
        })
        .collect()
}

/// Generate the dispatch body that reads action data, unpacks parameters,
/// checks for trailing bytes, and calls the method on `contract`.
fn dispatch_body(
    method_name: &syn::Ident,
    params: &[(syn::Ident, Box<syn::Type>)],
) -> proc_macro2::TokenStream {
    let unpack_stmts: Vec<_> = params
        .iter()
        .map(|(name, ty)| {
            quote! {
                let #name = <#ty as eosio_contract::Unpack>::try_unpack(&mut ds)?;
            }
        })
        .collect();

    let param_names: Vec<_> = params.iter().map(|(name, _)| name).collect();

    if params.is_empty() {
        quote! {
            let dispatch_result: eosio_contract::SerializeResult<()> = (|| {
                let mut ds = eosio_contract::DataStream::from_action_data();
                ds.ensure_finished()?;
                let action_result = contract.#method_name();
                eosio_contract::set_action_return(&action_result);
                Ok(())
            })();
            if let Err(err) = dispatch_result {
                err.abort();
            }
        }
    } else {
        quote! {
            let dispatch_result: eosio_contract::SerializeResult<()> = (|| {
                let (#(#param_names,)*) = {
                    let mut ds = eosio_contract::DataStream::from_action_data();
                    #(#unpack_stmts)*
                    ds.ensure_finished()?;
                    (#(#param_names,)*)
                };
                let action_result = contract.#method_name(#(#param_names),*);
                eosio_contract::set_action_return(&action_result);
                Ok(())
            })();
            if let Err(err) = dispatch_result {
                err.abort();
            }
        }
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
///
///     // Or from multiple token contracts at once:
///     #[eosio_notify("eosio.token::transfer", "mytoken::transfer")]
///     fn on_any_transfer(&self, from: Name, to: Name, quantity: Asset, memo: Name) { ... }
/// }
/// ```
#[proc_macro_attribute]
pub fn eosio_contract(_attr: TokenStream, item: TokenStream) -> TokenStream {
    let input = parse_macro_input!(item as ItemImpl);
    let struct_ty = &input.self_ty;

    // Collect all methods marked with #[eosio_action]
    let mut action_arms = Vec::new();
    // Collect all methods marked with #[eosio_notify("contract::action")]
    // Specific (non-wildcard) handlers are placed before wildcard handlers in the
    // generated match so that e.g. "atomicassets::transfer" takes priority over "*::transfer".
    let mut specific_notify_arms = Vec::new();
    let mut wildcard_notify_arms = Vec::new();
    let mut cleaned_items = Vec::new();
    let mut registered_action_names = Vec::<String>::new();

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
                    let action_name_str = match action_name(method) {
                        Ok(name) => name,
                        Err(error) => return error.to_compile_error().into(),
                    };
                    if registered_action_names
                        .iter()
                        .any(|name| name == &action_name_str)
                    {
                        return syn::Error::new_spanned(
                            method_name,
                            "duplicate on-chain action name in contract",
                        )
                        .to_compile_error()
                        .into();
                    }
                    registered_action_names.push(action_name_str.clone());
                    let params = extract_params(method);
                    let body = dispatch_body(method_name, &params);

                    action_arms.push(quote! {
                        x if x == eosio_contract::Name::from_str(#action_name_str).raw() => {
                            #body
                        }
                    });

                    // Remove the #[eosio_action] attribute from the method
                    let mut clean_method = method.clone();
                    clean_method
                        .attrs
                        .retain(|a| !a.path().is_ident("eosio_action"));
                    cleaned_items.push(ImplItem::Fn(clean_method));
                } else if let Some(attr) = notify_attr {
                    // Parse #[eosio_notify("contract::action")] or
                    //       #[eosio_notify("contract1::action1", "contract2::action2", ...)]
                    let specs: Punctuated<LitStr, Token![,]> = match attr
                        .parse_args_with(Punctuated::<LitStr, Token![,]>::parse_terminated)
                    {
                        Ok(p) => p,
                        Err(err) => return err.to_compile_error().into(),
                    };

                    if specs.is_empty() {
                        return syn::Error::new_spanned(
                            attr,
                            "expected at least one \"contract::action\" spec",
                        )
                        .to_compile_error()
                        .into();
                    }

                    // Parse and validate each spec
                    let mut conditions = Vec::new();
                    for spec in &specs {
                        let spec_str = spec.value();
                        let (source_contract, notify_action) = match spec_str.split_once("::") {
                            Some((c, a)) if !c.is_empty() && !a.is_empty() => {
                                (c.to_string(), a.to_string())
                            }
                            _ => {
                                return syn::Error::new_spanned(
                                    spec,
                                    "expected format \"contract::action\"",
                                )
                                .to_compile_error()
                                .into()
                            }
                        };
                        if source_contract != "*" && !is_valid_eosio_name(&source_contract) {
                            return syn::Error::new_spanned(
                                spec,
                                "notification source is not a valid EOSIO name",
                            )
                            .to_compile_error()
                            .into();
                        }
                        if !is_valid_eosio_name(&notify_action) {
                            return syn::Error::new_spanned(
                                spec,
                                "notification action is not a valid EOSIO name",
                            )
                            .to_compile_error()
                            .into();
                        }
                        conditions.push((source_contract, notify_action));
                    }

                    let method_name = &method.sig.ident;
                    let params = extract_params(method);
                    let body = dispatch_body(method_name, &params);

                    // Generate a match arm with OR-ed conditions for all specs.
                    // A contract name of "*" is a wildcard — matches any source contract.
                    let has_wildcard = conditions.iter().any(|(sc, _)| sc == "*");
                    let guard_parts: Vec<_> = conditions
                        .iter()
                        .map(|(sc, na)| {
                            if sc == "*" {
                                // Wildcard: match any source contract for this action
                                quote! {
                                    notify_action == eosio_contract::Name::from_str(#na).raw()
                                }
                            } else {
                                quote! {
                                    (source_code == eosio_contract::Name::from_str(#sc).raw()
                                     && notify_action == eosio_contract::Name::from_str(#na).raw())
                                }
                            }
                        })
                        .collect();

                    let arm = quote! {
                        (source_code, notify_action)
                            if #(#guard_parts)||* =>
                        {
                            #body
                        }
                    };

                    // Wildcard arms go after specific arms so specific handlers
                    // take priority in the generated match statement.
                    if has_wildcard {
                        wildcard_notify_arms.push(arm);
                    } else {
                        specific_notify_arms.push(arm);
                    }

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

    // Combine notify arms: specific handlers first, then wildcard handlers.
    // This ensures e.g. "atomicassets::transfer" matches before "*::transfer".
    let notify_arms: Vec<_> = specific_notify_arms
        .into_iter()
        .chain(wildcard_notify_arms.into_iter())
        .collect();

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
            // Notification dispatch — specific contract::action pairs are checked first,
            // followed by wildcard (*::action) handlers as catch-alls.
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
                eosio_contract::Name::new(receiver),
                eosio_contract::Name::new(code),
                eosio_contract::Name::new(action),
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
/// Accepts one or more `"contract::action"` specs, comma-separated.
/// Use `"*"` as the contract name to match ANY source contract for that action (wildcard).
///
/// The generated `apply()` will ONLY dispatch to this handler when the notification
/// comes from one of the specified contract+action pairs (or any contract if wildcard).
/// Specific handlers are ordered before wildcard handlers, so exact matches take priority.
///
/// ## Examples
/// ```ignore
/// // Single source:
/// #[eosio_notify("eosio.token::transfer")]
/// fn on_transfer(&self, from: Name, to: Name, quantity: Asset, memo: Name) { ... }
///
/// // Multiple sources — same handler for transfers from different token contracts:
/// #[eosio_notify("eosio.token::transfer", "mytoken::transfer", "wax.token::transfer")]
/// fn on_any_transfer(&self, from: Name, to: Name, quantity: Asset, memo: Name) { ... }
///
/// // Wildcard — catch transfers from ANY contract (validate in handler!):
/// #[eosio_notify("*::transfer")]
/// fn on_any_transfer(&self, from: Name, to: Name, quantity: Asset, memo: Name) { ... }
/// ```
#[proc_macro_attribute]
pub fn eosio_notify(_attr: TokenStream, item: TokenStream) -> TokenStream {
    // Just pass through — the real work happens in eosio_contract
    item
}
