use std::collections::BTreeSet;

use eosio_abi::AbiDef;

use super::shape::shape;

pub(super) fn abi(abi: &AbiDef) -> Result<(), String> {
    let mut errors = Vec::new();
    unique(
        abi.types.iter().map(|item| item.new_type_name.as_str()),
        "types",
        &mut errors,
    );
    unique(
        abi.structs.iter().map(|item| item.name.as_str()),
        "structs",
        &mut errors,
    );
    unique(
        abi.actions.iter().map(|item| item.name.as_str()),
        "actions",
        &mut errors,
    );
    unique(
        abi.tables.iter().map(|item| item.name.as_str()),
        "tables",
        &mut errors,
    );
    unique(
        abi.variants.iter().map(|item| item.name.as_str()),
        "variants",
        &mut errors,
    );
    unique(
        abi.action_results.iter().map(|item| item.name.as_str()),
        "action_results",
        &mut errors,
    );
    for item in &abi.types {
        resolved(
            abi,
            &item.type_,
            &format!("types.{}", item.new_type_name),
            &mut errors,
        );
    }
    for item in &abi.structs {
        let mut saw_extension = false;
        if !item.base.is_empty() {
            resolved(
                abi,
                &item.base,
                &format!("structs.{}.base", item.name),
                &mut errors,
            );
        }
        for field in &item.fields {
            if field.type_.trim().ends_with('$') {
                saw_extension = true;
            } else if saw_extension {
                errors.push(format!(
                    "non-extension field '{}' follows a binary extension in structs.{}",
                    field.name, item.name
                ));
            }
            resolved(
                abi,
                &field.type_,
                &format!("structs.{}.fields.{}", item.name, field.name),
                &mut errors,
            );
        }
    }
    for item in &abi.actions {
        resolved(
            abi,
            &item.type_,
            &format!("actions.{}", item.name),
            &mut errors,
        );
    }
    for item in &abi.tables {
        resolved(
            abi,
            &item.type_,
            &format!("tables.{}", item.name),
            &mut errors,
        );
    }
    for item in &abi.variants {
        for (index, type_name) in item.types.iter().enumerate() {
            resolved(
                abi,
                type_name,
                &format!("variants.{}.types.{index}", item.name),
                &mut errors,
            );
        }
    }
    for item in &abi.action_results {
        resolved(
            abi,
            &item.result_type,
            &format!("action_results.{}", item.name),
            &mut errors,
        );
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}

fn unique<'a>(names: impl Iterator<Item = &'a str>, section: &str, errors: &mut Vec<String>) {
    let mut seen = BTreeSet::new();
    for name in names {
        if !seen.insert(name) {
            errors.push(format!("duplicate name '{name}' in {section}"));
        }
    }
}

fn resolved(abi: &AbiDef, type_name: &str, path: &str, errors: &mut Vec<String>) {
    if !shape(abi, type_name).is_resolved() {
        errors.push(format!(
            "unresolved or recursive type '{type_name}' at {path}"
        ));
    }
}
