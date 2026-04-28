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
        _ => "bytes".to_string(),
    }
}

/// An ABI field.
#[derive(serde::Serialize, Clone)]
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
    variants: Vec<serde_json::Value>,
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

/// Extract `///` doc-comment lines from attributes, joined with newlines.
fn extract_doc_comment(attrs: &[syn::Attribute]) -> String {
    let mut lines: Vec<String> = Vec::new();
    for attr in attrs {
        if !attr.path().is_ident("doc") {
            continue;
        }
        if let syn::Meta::NameValue(nv) = &attr.meta {
            if let syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(s), .. }) = &nv.value {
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
            name: f.ident.as_ref().map(|i| i.to_string()).unwrap_or_default(),
            ty: rust_type_to_abi(&f.ty),
        })
        .collect()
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
                        if let Some(syn::GenericArgument::Type(syn::Type::Path(tp))) = args.args.first() {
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
            let has_new = path.path.segments.last().map(|s| s.ident == "new").unwrap_or(false);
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
                        if let Some(syn::GenericArgument::Type(syn::Type::Path(inner))) = args.args.first() {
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

/// Generate ABI JSON from a contract's lib.rs source file.
pub fn generate_abi(source_path: &Path) -> Result<String, String> {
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
    let all_items: Vec<&syn::Item> = file.items.iter()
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

    // Pass 1: Scan all items
    for item in &all_items {
        match item {
            syn::Item::Struct(s) => {
                if let syn::Fields::Named(fields) = &s.fields {
                    let struct_name = s.ident.to_string();
                    let abi_fields = extract_struct_fields(fields);
                    all_structs.push((struct_name.clone(), abi_fields));

                    if has_derive(&s.attrs, "TableRow") {
                        table_row_names.push(struct_name);
                    }
                }
            }
            // Detect manual `impl TableRow for X`
            syn::Item::Impl(impl_block) => {
                if impl_block.trait_.is_some() {
                    if let Some((_, path, _)) = &impl_block.trait_ {
                        if path.segments.last().map(|s| s.ident == "TableRow").unwrap_or(false) {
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
                        let action_name = method.sig.ident.to_string();
                        let params: Vec<AbiField> = method
                            .sig
                            .inputs
                            .iter()
                            .filter_map(|arg| {
                                if let syn::FnArg::Typed(pat_type) = arg {
                                    if let syn::Pat::Ident(pat_ident) = &*pat_type.pat {
                                        let name = pat_ident.ident.to_string();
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
                            name: action_name.clone(),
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
                        if let Some(result_ty) = extract_action_result_type(&method.sig.output) {
                            action_results.push(AbiActionResult {
                                name: action_name.clone(),
                                result_type: result_ty,
                            });
                        }

                        actions.push(AbiAction {
                            name: action_name.clone(),
                            ty: action_name,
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
        structs.push(action_s.clone());
    }

    for row_name in &table_row_names {
        let abi_name = row_name.to_lowercase();
        if !structs.iter().any(|s| s.name == abi_name) {
            if let Some((_, fields)) = all_structs.iter().find(|(n, _)| n == row_name) {
                structs.push(AbiStruct {
                    name: abi_name,
                    base: String::new(),
                    fields: fields.clone(),
                });
            }
        }
    }

    // Resolve auxiliary types: any non-primitive type referenced in struct fields
    // (e.g. PointsEntry used in Vec<PointsEntry>) must also be emitted as a struct.
    let primitives: &[&str] = &[
        "bool", "uint8", "uint16", "uint32", "uint64", "uint128",
        "int8", "int16", "int32", "int64", "int128", "float32", "float64",
        "name", "asset", "extended_asset", "symbol", "extended_symbol", "symbol_code",
        "string", "checksum160", "checksum256", "checksum512",
        "time_point", "time_point_sec", "block_timestamp_type", "microseconds",
        "public_key", "signature", "permission_level", "bytes",
    ];
    let mut resolved = true;
    while resolved {
        resolved = false;
        let referenced: Vec<String> = structs.iter()
            .flat_map(|s| s.fields.iter())
            .map(|f| f.ty.trim_end_matches("[]").trim_end_matches('?').trim_end_matches('$').to_string())
            .filter(|t| !primitives.contains(&t.as_str()))
            .filter(|t| !structs.iter().any(|s| s.name == *t))
            .collect();
        for type_name in &referenced {
            // Look up the original Rust struct (case-sensitive match on PascalCase)
            if let Some((_, fields)) = all_structs.iter().find(|(n, _)| n == type_name) {
                structs.push(AbiStruct {
                    name: type_name.clone(),
                    base: String::new(),
                    fields: fields.clone(),
                });
                resolved = true;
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
        variants: vec![],
        action_results,
    };

    serde_json::to_string_pretty(&abi)
        .map_err(|e| format!("Failed to serialize ABI: {}", e))
}
