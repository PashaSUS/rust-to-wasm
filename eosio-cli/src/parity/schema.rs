use std::collections::BTreeMap;
use std::fmt;

use eosio_abi::AbiDef;
use serde_json::Value;

use super::report::{Diagnostic, Severity};
use super::shape::shape;

pub(super) fn compare(
    reference: &AbiDef,
    candidate: &AbiDef,
    reference_raw: &Value,
    candidate_raw: &Value,
    out: &mut Vec<Diagnostic>,
) {
    compare_aliases(reference, candidate, out);
    compare_structs(reference, candidate, out);
    compare_variants(reference, candidate, out);
    compare_results(reference, candidate, out);
    compare_raw_sections(reference_raw, candidate_raw, out);
}

fn compare_aliases(reference: &AbiDef, candidate: &AbiDef, out: &mut Vec<Diagnostic>) {
    let expected: BTreeMap<_, _> = reference
        .types
        .iter()
        .map(|item| (item.new_type_name.as_str(), item.type_.as_str()))
        .collect();
    let actual: BTreeMap<_, _> = candidate
        .types
        .iter()
        .map(|item| (item.new_type_name.as_str(), item.type_.as_str()))
        .collect();
    inventory(
        &expected,
        &actual,
        "types",
        "type alias",
        Severity::Warning,
        out,
    );
    for (name, expected_type) in expected {
        let Some(actual_type) = actual.get(name) else {
            continue;
        };
        let left = shape(reference, expected_type);
        let right = shape(candidate, actual_type);
        if left != right {
            drift(
                out,
                Severity::Breaking,
                "type.target",
                format!("types.{name}"),
                "type alias resolves to a different wire type",
                &left,
                &right,
            );
        }
    }
}

fn compare_structs(reference: &AbiDef, candidate: &AbiDef, out: &mut Vec<Diagnostic>) {
    let expected: BTreeMap<_, _> = reference
        .structs
        .iter()
        .map(|item| (item.name.as_str(), item))
        .collect();
    let actual: BTreeMap<_, _> = candidate
        .structs
        .iter()
        .map(|item| (item.name.as_str(), item))
        .collect();
    inventory(
        &expected,
        &actual,
        "structs",
        "struct",
        Severity::Warning,
        out,
    );
    for (name, _) in expected {
        if actual.contains_key(name) {
            compare_shape(
                reference,
                candidate,
                name,
                name,
                format!("structs.{name}"),
                out,
            );
        }
    }
}

fn compare_variants(reference: &AbiDef, candidate: &AbiDef, out: &mut Vec<Diagnostic>) {
    let expected: BTreeMap<_, _> = reference
        .variants
        .iter()
        .map(|item| (item.name.as_str(), item))
        .collect();
    let actual: BTreeMap<_, _> = candidate
        .variants
        .iter()
        .map(|item| (item.name.as_str(), item))
        .collect();
    inventory(
        &expected,
        &actual,
        "variants",
        "variant",
        Severity::Breaking,
        out,
    );
    for (name, _) in expected {
        if actual.contains_key(name) {
            compare_shape(
                reference,
                candidate,
                name,
                name,
                format!("variants.{name}"),
                out,
            );
        }
    }
}

fn compare_results(reference: &AbiDef, candidate: &AbiDef, out: &mut Vec<Diagnostic>) {
    let expected: BTreeMap<_, _> = reference
        .action_results
        .iter()
        .map(|item| (item.name.as_str(), item))
        .collect();
    let actual: BTreeMap<_, _> = candidate
        .action_results
        .iter()
        .map(|item| (item.name.as_str(), item))
        .collect();
    inventory(
        &expected,
        &actual,
        "action_results",
        "action result",
        Severity::Breaking,
        out,
    );
    for (name, left) in expected {
        if let Some(right) = actual.get(name) {
            compare_shape(
                reference,
                candidate,
                &left.result_type,
                &right.result_type,
                format!("action_results.{name}"),
                out,
            );
        }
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

fn compare_raw_sections(reference: &Value, candidate: &Value, out: &mut Vec<Diagnostic>) {
    let sections = [
        ("ricardian_clauses", Severity::Warning),
        ("error_messages", Severity::Warning),
        ("abi_extensions", Severity::Warning),
        ("kv_tables", Severity::Breaking),
    ];
    for (name, severity) in sections {
        let empty = if name == "kv_tables" {
            Value::Object(serde_json::Map::new())
        } else {
            Value::Array(Vec::new())
        };
        let left = reference.get(name).unwrap_or(&empty);
        let right = candidate.get(name).unwrap_or(&empty);
        if left != right {
            drift(
                out,
                severity,
                &format!("section.{name}"),
                name,
                "top-level ABI section differs",
                &left,
                &right,
            );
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
