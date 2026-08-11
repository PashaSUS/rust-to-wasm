use std::collections::BTreeMap;
use std::fmt;

use eosio_abi::{AbiAction, AbiDef, AbiTable};
use serde_json::Value;

use super::report::{Diagnostic, Severity};
use super::shape::shape;

pub fn compare_abis(
    reference: &AbiDef,
    candidate: &AbiDef,
    reference_raw: &Value,
    candidate_raw: &Value,
) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    if reference.version != candidate.version {
        drift(
            &mut out,
            Severity::Warning,
            "abi.version",
            "version",
            "ABI version differs",
            &reference.version,
            &candidate.version,
        );
    }
    compare_actions(reference, candidate, &mut out);
    compare_tables(reference, candidate, &mut out);
    super::schema::compare(reference, candidate, reference_raw, candidate_raw, &mut out);
    out
}

fn compare_actions(reference: &AbiDef, candidate: &AbiDef, out: &mut Vec<Diagnostic>) {
    let expected: BTreeMap<_, _> = reference
        .actions
        .iter()
        .map(|item| (item.name.as_str(), item))
        .collect();
    let actual: BTreeMap<_, _> = candidate
        .actions
        .iter()
        .map(|item| (item.name.as_str(), item))
        .collect();
    inventory(
        &expected,
        &actual,
        "actions",
        "action",
        Severity::Breaking,
        out,
    );
    for (name, left) in expected {
        let Some(right) = actual.get(name) else {
            continue;
        };
        compare_action(reference, candidate, name, left, right, out);
    }
}

fn compare_action(
    reference: &AbiDef,
    candidate: &AbiDef,
    name: &str,
    left: &AbiAction,
    right: &AbiAction,
    out: &mut Vec<Diagnostic>,
) {
    let path = format!("actions.{name}");
    compare_shape(reference, candidate, &left.type_, &right.type_, &path, out);
    if left.type_ != right.type_ && shape(reference, &left.type_) == shape(candidate, &right.type_)
    {
        drift(
            out,
            Severity::Warning,
            "action.type_name",
            format!("{path}.type"),
            "action payload type name differs although its semantic shape matches",
            &left.type_,
            &right.type_,
        );
    }
    if left.ricardian_contract != right.ricardian_contract {
        drift(
            out,
            Severity::Warning,
            "action.ricardian",
            format!("{path}.ricardian_contract"),
            "Ricardian contract differs",
            &left.ricardian_contract,
            &right.ricardian_contract,
        );
    }
}

fn compare_tables(reference: &AbiDef, candidate: &AbiDef, out: &mut Vec<Diagnostic>) {
    let expected: BTreeMap<_, _> = reference
        .tables
        .iter()
        .map(|item| (item.name.as_str(), item))
        .collect();
    let actual: BTreeMap<_, _> = candidate
        .tables
        .iter()
        .map(|item| (item.name.as_str(), item))
        .collect();
    inventory(
        &expected,
        &actual,
        "tables",
        "table",
        Severity::Breaking,
        out,
    );
    for (name, left) in expected {
        let Some(right) = actual.get(name) else {
            continue;
        };
        compare_table(reference, candidate, name, left, right, out);
    }
}

fn compare_table(
    reference: &AbiDef,
    candidate: &AbiDef,
    name: &str,
    left: &AbiTable,
    right: &AbiTable,
    out: &mut Vec<Diagnostic>,
) {
    let path = format!("tables.{name}");
    compare_shape(reference, candidate, &left.type_, &right.type_, &path, out);
    if left.index_type != right.index_type {
        drift(
            out,
            Severity::Breaking,
            "table.index_type",
            format!("{path}.index_type"),
            "table index type differs",
            &left.index_type,
            &right.index_type,
        );
    }
    if left.key_names != right.key_names || left.key_types != right.key_types {
        drift(
            out,
            Severity::Warning,
            "table.keys",
            format!("{path}.keys"),
            "table ABI key metadata differs",
            &format!("{:?}:{:?}", left.key_names, left.key_types),
            &format!("{:?}:{:?}", right.key_names, right.key_types),
        );
    }
}

fn compare_shape(
    reference: &AbiDef,
    candidate: &AbiDef,
    left: &str,
    right: &str,
    path: impl Into<String>,
    out: &mut Vec<Diagnostic>,
) {
    let expected = shape(reference, left);
    let actual = shape(candidate, right);
    if expected != actual {
        drift(
            out,
            Severity::Breaking,
            "wire.shape",
            path,
            "semantic wire shape differs",
            &expected,
            &actual,
        );
    }
}

fn inventory<T>(
    expected: &BTreeMap<&str, T>,
    actual: &BTreeMap<&str, T>,
    section: &str,
    noun: &str,
    missing: Severity,
    out: &mut Vec<Diagnostic>,
) {
    for name in expected.keys() {
        if !actual.contains_key(name) {
            out.push(Diagnostic::new(
                missing,
                &format!("{section}.missing"),
                format!("{section}.{name}"),
                format!("candidate is missing {noun} '{name}'"),
                Some((*name).into()),
                None,
            ));
        }
    }
    for name in actual.keys() {
        if !expected.contains_key(name) {
            out.push(Diagnostic::new(
                Severity::Additive,
                &format!("{section}.extra"),
                format!("{section}.{name}"),
                format!("candidate adds {noun} '{name}'"),
                None,
                Some((*name).into()),
            ));
        }
    }
}

fn drift(
    out: &mut Vec<Diagnostic>,
    severity: Severity,
    code: &str,
    path: impl Into<String>,
    message: &str,
    expected: &impl fmt::Display,
    actual: &impl fmt::Display,
) {
    out.push(Diagnostic::new(
        severity,
        code,
        path,
        message,
        Some(expected.to_string()),
        Some(actual.to_string()),
    ));
}
