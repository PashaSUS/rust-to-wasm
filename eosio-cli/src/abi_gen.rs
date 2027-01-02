//! ABI generator — parses Rust contract source to produce EOSIO ABI JSON.
//!
//! Scans for:
//! - `#[derive(... TableRow ...)]` structs → table row structs
//! - `#[eosio_action]` methods in `#[eosio_contract]` impl blocks → action structs
//! - `PrimaryTable::new(...)` calls → table names
//! - `#[derive(... Event ...)]` structs → (included as structs, not actions)

use std::path::Path;

/// Rust type → EOSIO ABI type string.
fn rust_type_to_abi(ty: &syn::Type) -> String {
    match ty {
        syn::Type::Path(tp) => {
            let seg = match tp.path.segments.last() {
                Some(s) => s,
                None => return "bytes".to_string(),
            };
            let ident = seg.ident.to_string();
            // Check for generic types first (Vec<T>, Option<T>, BinaryExtension<T>)
            if let syn::PathArguments::AngleBracketed(args) = &seg.arguments {
                if let Some(syn::GenericArgument::Type(inner)) = args.args.first() {
                    let inner_abi = rust_type_to_abi(inner);
                    return match ident.as_str() {
                        "Vec" => format!("{}[]", inner_abi),
                        "Option" => format!("{}?", inner_abi),
                        "BinaryExtension" => format!("{}$", inner_abi),
                        _ => ident,
                    };
                }
            }
            match ident.as_str() {
                "bool" => "bool",
                "u8" => "uint8",
                "u16" => "uint16",
                "u32" => "uint32",
                "u64" => "uint64",
                "u128" => "uint128",
                "i8" => "int8",
                "i16" => "int16",
                "i32" => "int32",
                "i64" => "int64",
                "i128" => "int128",
                "f32" => "float32",
                "f64" => "float64",
                "Name" => "name",
                "Asset" => "asset",
                "ExtendedAsset" => "extended_asset",
                "Symbol" => "symbol",
                "ExtendedSymbol" => "extended_symbol",
                "SymbolCode" => "symbol_code",
                "EosioString" => "string",
                "Bytes" => "bytes",
                "VarUint32" => "varuint32",
                "VarInt32" => "varint32",
                "Checksum160" => "checksum160",
                "Checksum256" => "checksum256",
                "Checksum512" => "checksum512",
                "TimePoint" => "time_point",
                "TimePointSec" => "time_point_sec",
                "BlockTimestamp" => "block_timestamp_type",
                "Microseconds" => "microseconds",
                "PublicKey" => "public_key",
                "Signature" => "signature",
                "PermissionLevel" => "permission_level",
                other => other,
            }
            .to_string()
        }
        syn::Type::Reference(r) => rust_type_to_abi(&r.elem),
        syn::Type::Array(array) => {
            let inner = rust_type_to_abi(&array.elem);
            match &array.len {
                syn::Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Int(len),
                    ..
                }) => format!("{}[{}]", inner, len.base10_digits()),
                _ => "bytes".to_string(),
            }
        }
        _ => "bytes".to_string(),
    }
}

/// Why an ABI could not be generated.
#[derive(Debug)]
pub enum AbiError {
    /// Two different structs need the same ABI name, so no correct ABI exists.
    NameClash(String),
    Other(String),
}

impl From<String> for AbiError {
    fn from(message: String) -> Self {
        AbiError::Other(message)
    }
}

impl std::fmt::Display for AbiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AbiError::NameClash(name) => write!(
                f,
                "two different structs are both called '{}' in the ABI; rename one of them \
                 (actions and lower-cased table rows share the same names)",
                name
            ),
            AbiError::Other(message) => f.write_str(message),
        }
    }
}

/// An ABI field.
#[derive(serde::Serialize, Clone, PartialEq)]
struct AbiField {
    name: String,
    #[serde(rename = "type")]
    ty: String,
}

/// An ABI struct.
#[derive(serde::Serialize, Clone)]
struct AbiStruct {
    name: String,
    base: String,
    fields: Vec<AbiField>,
}

/// An ABI action.
#[derive(serde::Serialize)]
struct AbiAction {
    name: String,
    #[serde(rename = "type")]
    ty: String,
    ricardian_contract: String,
}

/// An ABI action result entry.
#[derive(serde::Serialize)]
struct AbiActionResult {
    name: String,
    result_type: String,
}

#[derive(serde::Serialize)]
struct AbiVariant {
    name: String,
    types: Vec<String>,
}

/// A ricardian clause entry (top-level, separate from per-action contracts).
#[derive(serde::Serialize)]
struct AbiRicardianClause {
    id: String,
    body: String,
}

/// An ABI table.
#[derive(serde::Serialize)]
struct AbiTable {
    name: String,
    index_type: String,
    key_names: Vec<String>,
    key_types: Vec<String>,
    #[serde(rename = "type")]
    ty: String,
}

/// Full ABI definition.
#[derive(serde::Serialize)]
struct AbiDef {
    #[serde(rename = "____comment")]
    comment: String,
    version: String,
    types: Vec<serde_json::Value>,
    structs: Vec<AbiStruct>,
    actions: Vec<AbiAction>,
    tables: Vec<AbiTable>,
    ricardian_clauses: Vec<AbiRicardianClause>,
    error_messages: Vec<serde_json::Value>,
    abi_extensions: Vec<serde_json::Value>,
    variants: Vec<AbiVariant>,
    action_results: Vec<AbiActionResult>,
}

/// Check if a derive list contains a specific derive name.
fn has_derive(attrs: &[syn::Attribute], name: &str) -> bool {
    for attr in attrs {
        if attr.path().is_ident("derive") {
            if let Ok(nested) = attr.parse_args_with(
                syn::punctuated::Punctuated::<syn::Path, syn::Token![,]>::parse_terminated,
            ) {
                for p in &nested {
                    if p.is_ident(name) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// Check if attrs contain a specific attribute by name.
fn has_attr(attrs: &[syn::Attribute], name: &str) -> bool {
    attrs.iter().any(|a| a.path().is_ident(name))
}

fn action_name(method: &syn::ImplItemFn) -> Result<String, String> {
    let default = method.sig.ident.to_string();
    let Some(attr) = method
        .attrs
        .iter()
        .find(|attr| attr.path().is_ident("eosio_action"))
    else {
        return Ok(default);
    };
    match &attr.meta {
        syn::Meta::Path(_) => Ok(default),
        syn::Meta::List(_) => attr
            .parse_args::<syn::LitStr>()
            .map(|literal| literal.value())
            .map_err(|_| "eosio_action alias must be a string literal".to_string()),
        _ => Err("use #[eosio_action] or #[eosio_action(\"chain.name\")]".to_string()),
    }
}

/// Extract `///` doc-comment lines from attributes, joined with newlines.
fn extract_doc_comment(attrs: &[syn::Attribute]) -> String {
    let mut lines: Vec<String> = Vec::new();
    for attr in attrs {
        if !attr.path().is_ident("doc") {
            continue;
        }
        if let syn::Meta::NameValue(nv) = &attr.meta {
            if let syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(s),
                ..
            }) = &nv.value
            {
                let raw = s.value();
                // Strip leading single space that rustfmt inserts after ///
                let trimmed = raw.strip_prefix(' ').unwrap_or(&raw).to_string();
                lines.push(trimmed);
            }
        }
    }
    lines.join("\n")
}

/// Extract the return type of an action method as an ABI type string.
/// Returns `None` for unit (`()`), missing return, or `Result<...>`/`Option<()>` patterns
/// that don't represent a meaningful action result.
fn extract_action_result_type(ret: &syn::ReturnType) -> Option<String> {
    let ty = match ret {
        syn::ReturnType::Default => return None,
        syn::ReturnType::Type(_, t) => t.as_ref(),
    };
    // Skip unit return
    if let syn::Type::Tuple(tup) = ty {
        if tup.elems.is_empty() {
            return None;
        }
    }
    Some(rust_type_to_abi(ty))
}

/// Extract struct fields as ABI fields.
fn extract_struct_fields(fields: &syn::FieldsNamed) -> Vec<AbiField> {
    fields
        .named
        .iter()
        .map(|f| AbiField {
            name: f.ident.as_ref().map(abi_identifier).unwrap_or_default(),
            ty: rust_type_to_abi(&f.ty),
        })
        .collect()
}

fn abi_identifier(ident: &syn::Ident) -> String {
    let value = ident.to_string();
    value.strip_prefix("r#").unwrap_or(&value).to_string()
}

fn extract_any_struct_fields(fields: &syn::Fields) -> Vec<AbiField> {
    match fields {
        syn::Fields::Named(named) => extract_struct_fields(named),
        syn::Fields::Unnamed(unnamed) => unnamed
            .unnamed
            .iter()
            .enumerate()
            .map(|(index, field)| AbiField {
                name: if unnamed.unnamed.len() == 1 {
                    "value".to_string()
                } else {
                    format!("field{}", index)
                },
                ty: rust_type_to_abi(&field.ty),
            })
            .collect(),
        syn::Fields::Unit => Vec::new(),
    }
}

fn abi_base_type(type_name: &str) -> String {
    let mut current = type_name.trim();
    loop {
        if let Some(inner) = current.strip_suffix("[]") {
            current = inner;
            continue;
        }
        if let Some(inner) = current.strip_suffix('?') {
            current = inner;
            continue;
        }
        if let Some(inner) = current.strip_suffix('$') {
            current = inner;
            continue;
        }
        if let Some(without_close) = current.strip_suffix(']') {
            if let Some(open) = without_close.rfind('[') {
                if without_close[open + 1..]
                    .chars()
                    .all(|ch| ch.is_ascii_digit())
                {
                    current = &without_close[..open];
                    continue;
                }
            }
        }
        return current.to_string();
    }
}

/// Information about a detected table (from PrimaryTable::new calls).
struct TableInfo {
    table_name: String,
    row_type: String,
}

/// Extract table name from a `n!("...")` macro call expression.
fn extract_name_macro(expr: &syn::Expr) -> Option<String> {
    if let syn::Expr::Macro(m) = expr {
        let path = &m.mac.path;
        if path.is_ident("n") {
            let tokens = m.mac.tokens.to_string();
            let trimmed = tokens.trim().trim_matches('"');
            return Some(trimmed.to_string());
        }
    }
    None
}

/// Extract the row type from a PrimaryTable::<Type>::new(...) turbofish call.
fn extract_turbofish_type(expr: &syn::Expr) -> Option<String> {
    if let syn::Expr::Call(call) = expr {
        if let syn::Expr::Path(path) = &*call.func {
            for seg in &path.path.segments {
                if seg.ident == "PrimaryTable" {
                    if let syn::PathArguments::AngleBracketed(args) = &seg.arguments {
                        if let Some(syn::GenericArgument::Type(syn::Type::Path(tp))) =
                            args.args.first()
                        {
                            return tp.path.segments.last().map(|s| s.ident.to_string());
                        }
                    }
                }
            }
        }
    }
    None
}

/// Extract the table name (3rd arg) from a PrimaryTable::new(_, _, n!("name")) call.
fn extract_new_table_name(expr: &syn::Expr) -> Option<String> {
    if let syn::Expr::Call(call) = expr {
        if let syn::Expr::Path(path) = &*call.func {
            let has_primary_table = path.path.segments.iter().any(|s| s.ident == "PrimaryTable");
            let has_new = path
                .path
                .segments
                .last()
                .map(|s| s.ident == "new")
                .unwrap_or(false);
            if has_primary_table && has_new && call.args.len() >= 3 {
                return extract_name_macro(&call.args[2]);
            }
        }
    }
    None
}

/// Extract PrimaryTable<T> type parameter from a return type.
fn extract_return_type_param(ret: &syn::ReturnType) -> Option<String> {
    if let syn::ReturnType::Type(_, ty) = ret {
        if let syn::Type::Path(tp) = ty.as_ref() {
            for seg in &tp.path.segments {
                if seg.ident == "PrimaryTable" {
                    if let syn::PathArguments::AngleBracketed(args) = &seg.arguments {
                        if let Some(syn::GenericArgument::Type(syn::Type::Path(inner))) =
                            args.args.first()
                        {
                            return inner.path.segments.last().map(|s| s.ident.to_string());
                        }
                    }
                }
            }
        }
    }
    None
}

/// Recursively scan an expression for PrimaryTable::new calls.
/// Returns (table_name, turbofish_type) pairs found.
fn scan_expr_for_new_calls(expr: &syn::Expr, results: &mut Vec<(String, Option<String>)>) {
    match expr {
        syn::Expr::Call(call) => {
            let table_name = extract_new_table_name(expr);
            let turbofish = extract_turbofish_type(expr);
            if let Some(tn) = table_name {
                results.push((tn, turbofish));
            }
            // Recurse into call args
            for arg in &call.args {
                scan_expr_for_new_calls(arg, results);
            }
        }
        syn::Expr::Block(b) => {
            for stmt in &b.block.stmts {
                scan_stmt_for_new_calls(stmt, results);
            }
        }
        syn::Expr::MethodCall(m) => {
            scan_expr_for_new_calls(&m.receiver, results);
            for arg in &m.args {
                scan_expr_for_new_calls(arg, results);
            }
        }
        syn::Expr::Return(r) => {
            if let Some(e) = &r.expr {
                scan_expr_for_new_calls(e, results);
            }
        }
        syn::Expr::Let(l) => {
            scan_expr_for_new_calls(&l.expr, results);
        }
        syn::Expr::If(i) => {
            scan_expr_for_new_calls(&i.cond, results);
            for stmt in &i.then_branch.stmts {
                scan_stmt_for_new_calls(stmt, results);
            }
            if let Some((_, else_branch)) = &i.else_branch {
                scan_expr_for_new_calls(else_branch, results);
            }
        }
        syn::Expr::Match(m) => {
            scan_expr_for_new_calls(&m.expr, results);
            for arm in &m.arms {
                scan_expr_for_new_calls(&arm.body, results);
            }
        }
        _ => {}
    }
}

fn scan_stmt_for_new_calls(stmt: &syn::Stmt, results: &mut Vec<(String, Option<String>)>) {
    match stmt {
        syn::Stmt::Local(local) => {
            if let Some(init) = &local.init {
                scan_expr_for_new_calls(&init.expr, results);
            }
        }
        syn::Stmt::Expr(expr, _) => scan_expr_for_new_calls(expr, results),
        _ => {}
    }
}

/// Add a struct unless an identical one is already there. Nodes reject an ABI
/// that lists a struct name twice. Returns whether the struct was added.
fn add_struct(
    structs: &mut Vec<AbiStruct>,
    name: &str,
    fields: &[AbiField],
) -> Result<bool, AbiError> {
    match structs.iter().find(|s| s.name == name) {
        Some(known) if known.fields == fields => Ok(false),
        Some(_) => Err(AbiError::NameClash(name.to_string())),
        None => {
            structs.push(AbiStruct {
                name: name.to_string(),
                base: String::new(),
                fields: fields.to_vec(),
            });
            Ok(true)
        }
    }
}

/// Find the fields of a Rust struct, failing when modules define it differently.
fn find_struct<'a>(
    all_structs: &'a [(String, Vec<AbiField>)],
    name: &str,
) -> Result<Option<&'a [AbiField]>, AbiError> {
    let mut matches = all_structs.iter().filter(|(n, _)| n == name);
    let Some((_, fields)) = matches.next() else {
        return Ok(None);
    };
    if matches.any(|(_, other)| other != fields) {
        return Err(AbiError::NameClash(name.to_string()));
    }
    Ok(Some(fields))
}

/// Generate ABI JSON from a contract's lib.rs source file.
pub fn generate_abi(source_path: &Path) -> Result<String, AbiError> {
    let source = std::fs::read_to_string(source_path)
        .map_err(|e| format!("Failed to read {}: {}", source_path.display(), e))?;

    let file = syn::parse_file(&source)
        .map_err(|e| format!("Failed to parse {}: {}", source_path.display(), e))?;

    // Resolve module files so we can scan them for structs and table constructors
    let src_dir = source_path.parent().unwrap_or(Path::new("."));
    let mut module_files: Vec<syn::File> = Vec::new();
    for item in &file.items {
        if let syn::Item::Mod(m) = item {
            if m.content.is_none() {
                // External module — look for src/<mod>.rs
                let mod_name = m.ident.to_string();
                let mod_path = src_dir.join(format!("{}.rs", mod_name));
                if mod_path.exists() {
                    if let Ok(mod_source) = std::fs::read_to_string(&mod_path) {
                        if let Ok(mod_file) = syn::parse_file(&mod_source) {
                            module_files.push(mod_file);
                        }
                    }
                }
            }
        }
    }

    // Collect all items from lib.rs + module files
    let all_items: Vec<&syn::Item> = file
        .items
        .iter()
        .chain(module_files.iter().flat_map(|f| f.items.iter()))
        .collect();

    // Collect ALL struct definitions (name → fields)
    let mut all_structs: Vec<(String, Vec<AbiField>)> = Vec::new();
    // Track which structs are table rows (by derive or manual impl)
    let mut table_row_names: Vec<String> = Vec::new();
    let mut action_structs: Vec<AbiStruct> = Vec::new();
    let mut actions: Vec<AbiAction> = Vec::new();
    let mut action_results: Vec<AbiActionResult> = Vec::new();
    let mut ricardian_clauses: Vec<AbiRicardianClause> = Vec::new();
    let mut table_infos: Vec<TableInfo> = Vec::new();
    let mut variant_defs: Vec<AbiVariant> = Vec::new();

    // Pass 1: Scan all items
    for item in &all_items {
        match item {
            syn::Item::Struct(s) => {
                let struct_name = s.ident.to_string();
                let abi_fields = extract_any_struct_fields(&s.fields);
                all_structs.push((struct_name.clone(), abi_fields));

                if has_derive(&s.attrs, "TableRow") {
                    table_row_names.push(struct_name);
                }
            }
            syn::Item::Enum(e)
                if has_derive(&e.attrs, "Pack") || has_derive(&e.attrs, "Unpack") =>
            {
                let mut types = Vec::new();
                for variant in &e.variants {
                    match &variant.fields {
                        syn::Fields::Unnamed(fields) if fields.unnamed.len() == 1 => {
                            types.push(rust_type_to_abi(&fields.unnamed[0].ty));
                        }
                        _ => {
                            return Err(format!(
                                "ABI variant {}::{} must contain exactly one unnamed field",
                                e.ident, variant.ident
                            )
                            .into())
                        }
                    }
                }
                variant_defs.push(AbiVariant {
                    name: e.ident.to_string(),
                    types,
                });
            }
            // Detect manual `impl TableRow for X`
            syn::Item::Impl(impl_block) => {
                if impl_block.trait_.is_some() {
                    if let Some((_, path, _)) = &impl_block.trait_ {
                        if path
                            .segments
                            .last()
                            .map(|s| s.ident == "TableRow")
                            .unwrap_or(false)
                        {
                            if let syn::Type::Path(tp) = &*impl_block.self_ty {
                                if let Some(seg) = tp.path.segments.last() {
                                    let name = seg.ident.to_string();
                                    if !table_row_names.contains(&name) {
                                        table_row_names.push(name);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    // Pass 2: Scan impl blocks for actions and table usage,
    //         AND scan free functions for PrimaryTable::new calls
    for item in &all_items {
        match item {
            syn::Item::Impl(impl_block) => {
                let is_contract = has_attr(&impl_block.attrs, "eosio_contract");

                for impl_item in &impl_block.items {
                    if let syn::ImplItem::Fn(method) = impl_item {
                        // Detect tables from methods returning PrimaryTable<T>
                        let return_type = extract_return_type_param(&method.sig.output);

                        // Scan method body for PrimaryTable::new calls
                        let mut new_calls = Vec::new();
                        for stmt in &method.block.stmts {
                            scan_stmt_for_new_calls(stmt, &mut new_calls);
                        }

                        for (table_name, turbofish_type) in &new_calls {
                            // Prefer turbofish type, fall back to return type
                            let row_type = turbofish_type.as_ref().or(return_type.as_ref());
                            if let Some(row_type) = row_type {
                                if !table_infos.iter().any(|t| t.table_name == *table_name) {
                                    table_infos.push(TableInfo {
                                        table_name: table_name.clone(),
                                        row_type: row_type.clone(),
                                    });
                                }
                            }
                        }

                        // Collect eosio_action methods
                        if is_contract && has_attr(&method.attrs, "eosio_action") {
                            let method_type = method.sig.ident.to_string();
                            let action_name = action_name(method)?;
                            let params: Vec<AbiField> = method
                                .sig
                                .inputs
                                .iter()
                                .filter_map(|arg| {
                                    if let syn::FnArg::Typed(pat_type) = arg {
                                        if let syn::Pat::Ident(pat_ident) = &*pat_type.pat {
                                            let name = abi_identifier(&pat_ident.ident);
                                            // Skip params starting with _ (memo conventions)
                                            if name.starts_with('_') {
                                                let clean = name.trim_start_matches('_');
                                                if clean.is_empty() {
                                                    return None;
                                                }
                                                return Some(AbiField {
                                                    name: clean.to_string(),
                                                    ty: rust_type_to_abi(&pat_type.ty),
                                                });
                                            }
                                            return Some(AbiField {
                                                name,
                                                ty: rust_type_to_abi(&pat_type.ty),
                                            });
                                        }
                                    }
                                    None
                                })
                                .collect();

                            action_structs.push(AbiStruct {
                                name: method_type.clone(),
                                base: String::new(),
                                fields: params,
                            });

                            // Doc-comment becomes the per-action ricardian_contract.
                            // Also emitted as a top-level ricardian_clauses entry
                            // keyed by `<action>::contract` for compatibility with
                            // legacy WAX/EOS tooling that expects both forms.
                            let doc = extract_doc_comment(&method.attrs);
                            if !doc.is_empty() {
                                ricardian_clauses.push(AbiRicardianClause {
                                    id: format!("{}::contract", action_name),
                                    body: doc.clone(),
                                });
                            }

                            // Non-unit return types are emitted as action_results.
                            if let Some(result_ty) = extract_action_result_type(&method.sig.output)
                            {
                                action_results.push(AbiActionResult {
                                    name: action_name.clone(),
                                    result_type: result_ty,
                                });
                            }

                            actions.push(AbiAction {
                                name: action_name.clone(),
                                ty: method_type,
                                ricardian_contract: doc,
                            });
                        }
                    }
                }
            }
            // Scan free functions for PrimaryTable::new calls (e.g. table constructors)
            syn::Item::Fn(func) => {
                let return_type = extract_return_type_param(&func.sig.output);
                let mut new_calls = Vec::new();
                for stmt in &func.block.stmts {
                    scan_stmt_for_new_calls(stmt, &mut new_calls);
                }
                for (table_name, turbofish_type) in &new_calls {
                    let row_type = turbofish_type.as_ref().or(return_type.as_ref());
                    if let Some(row_type) = row_type {
                        if !table_infos.iter().any(|t| t.table_name == *table_name) {
                            table_infos.push(TableInfo {
                                table_name: table_name.clone(),
                                row_type: row_type.clone(),
                            });
                        }
                    }
                }
            }
            _ => {}
        }
    }

    // Build struct list: action structs + table row structs
    let mut structs: Vec<AbiStruct> = Vec::new();

    for action_s in &action_structs {
        add_struct(&mut structs, &action_s.name, &action_s.fields)?;
    }

    for row_name in &table_row_names {
        if let Some(fields) = find_struct(&all_structs, row_name)? {
            add_struct(&mut structs, &row_name.to_lowercase(), fields)?;
        }
    }

    // Resolve auxiliary types: any non-primitive type referenced in struct fields
    // (e.g. PointsEntry used in Vec<PointsEntry>) must also be emitted as a struct.
    let primitives: &[&str] = &[
        "bool",
        "uint8",
        "uint16",
        "uint32",
        "uint64",
        "uint128",
        "int8",
        "int16",
        "int32",
        "int64",
        "int128",
        "float32",
        "float64",
        "name",
        "asset",
        "extended_asset",
        "symbol",
        "extended_symbol",
        "symbol_code",
        "string",
        "checksum160",
        "checksum256",
        "checksum512",
        "time_point",
        "time_point_sec",
        "block_timestamp_type",
        "microseconds",
        "public_key",
        "signature",
        "permission_level",
        "bytes",
    ];
    let mut resolved = true;
    while resolved {
        resolved = false;
        let referenced: Vec<String> = structs
            .iter()
            .flat_map(|s| s.fields.iter().map(|f| &f.ty))
            .chain(variant_defs.iter().flat_map(|variant| &variant.types))
            .map(|type_name| abi_base_type(type_name))
            .filter(|t| !primitives.contains(&t.as_str()))
            .filter(|t| !variant_defs.iter().any(|variant| variant.name == *t))
            .collect();
        for type_name in &referenced {
            // Look up the original Rust struct (case-sensitive match on PascalCase)
            if let Some(fields) = find_struct(&all_structs, type_name)? {
                resolved |= add_struct(&mut structs, type_name, fields)?;
            }
        }
    }

    // Build tables from detected PrimaryTable::new calls
    let mut tables: Vec<AbiTable> = Vec::new();
    for ti in &table_infos {
        let row_lower = ti.row_type.to_lowercase();
        if table_row_names.iter().any(|n| n == &ti.row_type) {
            tables.push(AbiTable {
                name: ti.table_name.clone(),
                index_type: "i64".to_string(),
                key_names: vec![],
                key_types: vec![],
                ty: row_lower,
            });
        }
    }

    let abi = AbiDef {
        comment: "This file was generated by wax build. DO NOT EDIT".to_string(),
        version: "eosio::abi/1.2".to_string(),
        types: vec![],
        structs,
        actions,
        tables,
        ricardian_clauses,
        error_messages: vec![],
        abi_extensions: vec![],
        variants: variant_defs,
        action_results,
    };

    serde_json::to_string_pretty(&abi)
        .map_err(|e| AbiError::Other(format!("Failed to serialize ABI: {}", e)))
}

#[cfg(test)]
mod tests {
    use super::{generate_abi, rust_type_to_abi};

    fn map(source: &str) -> String {
        let ty: syn::Type = syn::parse_str(source).unwrap();
        rust_type_to_abi(&ty)
    }

    #[test]
    fn maps_phase_zero_wire_types() {
        assert_eq!(map("[u8; 33]"), "uint8[33]");
        assert_eq!(map("Vec<Name>"), "name[]");
        assert_eq!(map("Bytes"), "bytes");
        assert_eq!(map("VarUint32"), "varuint32");
        assert_eq!(map("VarInt32"), "varint32");
    }

    #[test]
    fn emits_action_aliases_and_rust_abi_variants() {
        let source = r#"
            #[derive(Pack, Unpack)]
            pub struct Counter(u64);

            #[derive(Pack, Unpack)]
            pub enum Choice {
                Account(Name),
                Quantity(Asset),
                Counter(Counter),
            }

            pub struct Contract;

            #[eosio_contract]
            impl Contract {
                #[eosio_action("do.thing")]
                pub fn do_thing(&self, choice: Choice, r#type: Name) {}
            }
        "#;
        let path = std::env::temp_dir().join(format!("wax-phase1-abi-{}.rs", std::process::id()));
        std::fs::write(&path, source).unwrap();
        let generated = generate_abi(&path).unwrap();
        let _ = std::fs::remove_file(path);
        let abi: serde_json::Value = serde_json::from_str(&generated).unwrap();

        assert_eq!(abi["actions"][0]["name"], "do.thing");
        assert_eq!(abi["actions"][0]["type"], "do_thing");
        let action_struct = abi["structs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|value| value["name"] == "do_thing")
            .unwrap();
        assert_eq!(action_struct["fields"][1]["name"], "type");
        assert_eq!(abi["variants"][0]["name"], "Choice");
        assert_eq!(
            abi["variants"][0]["types"],
            serde_json::json!(["name", "asset", "Counter"])
        );
        let counter = abi["structs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|value| value["name"] == "Counter")
            .unwrap();
        assert_eq!(
            counter["fields"][0],
            serde_json::json!({"name": "value", "type": "uint64"})
        );
    }

    fn abi_of(label: &str, source: &str) -> Result<serde_json::Value, String> {
        let path =
            std::env::temp_dir().join(format!("wax-abi-{}-{}.rs", label, std::process::id()));
        std::fs::write(&path, source).unwrap();
        let generated = generate_abi(&path);
        let _ = std::fs::remove_file(path);
        generated
            .map(|json| serde_json::from_str(&json).unwrap())
            .map_err(|error| error.to_string())
    }

    fn struct_names(abi: &serde_json::Value) -> Vec<&str> {
        abi["structs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value["name"].as_str().unwrap())
            .collect()
    }

    #[test]
    fn emits_a_struct_once_however_often_it_is_used() {
        let abi = abi_of(
            "once",
            r#"
            pub struct Part { pub id: u64 }
            pub struct Entry { pub part: Part, pub spare: Option<Part> }

            #[derive(TableRow)]
            pub struct Deck { pub entries: Vec<Entry>, pub extra: Entry }

            #[derive(Pack, Unpack)]
            pub enum Choice { One(Entry), Many(Vec<Entry>) }

            #[eosio_contract]
            impl Contract {
                #[eosio_action]
                pub fn first(&self, a: Entry, b: Vec<Entry>, c: Choice) {}
                #[eosio_action]
                pub fn second(&self, a: Entry, b: Part) {}
            }
            "#,
        )
        .unwrap();
        let mut names = struct_names(&abi);
        names.sort();
        assert_eq!(names, ["Entry", "Part", "deck", "first", "second"]);
    }

    #[test]
    fn shares_an_identical_action_and_row_struct() {
        let abi = abi_of(
            "shared",
            r#"
            #[derive(TableRow)]
            pub struct Config { pub owner: Name }

            #[eosio_contract]
            impl Contract {
                #[eosio_action]
                pub fn config(&self, owner: Name) {}
            }
            "#,
        )
        .unwrap();
        assert_eq!(struct_names(&abi), ["config"]);
    }

    #[test]
    fn rejects_different_structs_with_one_name() {
        // A table row is emitted in lower case, so it can meet an action's struct.
        let row_and_action = r#"
            #[derive(TableRow)]
            pub struct Config { pub owner: Name, pub fee: u64 }

            #[eosio_contract]
            impl Contract {
                #[eosio_action]
                pub fn config(&self, owner: Name) {}
            }
        "#;
        let two_rows = r#"
            #[derive(TableRow)]
            pub struct Config { pub owner: Name }
            #[derive(TableRow)]
            pub struct CONFIG { pub fee: u64 }
        "#;
        let field_and_action = r#"
            pub struct config { pub fee: u64 }

            #[eosio_contract]
            impl Contract {
                #[eosio_action]
                pub fn config(&self, owner: Name) {}
                #[eosio_action]
                pub fn apply(&self, value: config) {}
            }
        "#;
        for (label, source) in [
            ("row-action", row_and_action),
            ("two-rows", two_rows),
            ("field-action", field_and_action),
        ] {
            let error = abi_of(label, source).expect_err(label);
            assert!(error.contains("'config'"), "{}: {}", label, error);
        }
    }

    #[test]
    fn rejects_same_named_structs_from_two_modules() {
        let dir = std::env::temp_dir().join(format!("wax-abi-modules-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("other.rs"), "pub struct Entry { pub b: Name }").unwrap();
        let lib = dir.join("lib.rs");
        std::fs::write(
            &lib,
            r#"
            mod other;
            pub struct Entry { pub a: u64 }

            #[eosio_contract]
            impl Contract {
                #[eosio_action]
                pub fn first(&self, a: Entry, b: other::Entry) {}
            }
            "#,
        )
        .unwrap();
        let generated = generate_abi(&lib);
        let _ = std::fs::remove_dir_all(dir);
        assert!(generated.unwrap_err().to_string().contains("'Entry'"));
    }
}
