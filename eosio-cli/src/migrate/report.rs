use super::ContractModel;

pub fn render(model: &ContractModel, framework_path: &str) -> String {
    let mut out = format!(
        "# WAX-CDT migration report: `{}`\n\n> **Deployment gate:** the generated Rust compiles as a migration skeleton, but every action/notification intentionally aborts. Do not deploy it until all TODOs are ported and tested against the original contract.\n\n## Inventory\n\n- Source files: {}\n- Actions: {}\n- Notifications: {}\n- ABI structs: {}\n- Tables: {}\n- Framework path: `{}`\n\n",
        model.name,
        model.source_files.len(),
        model.actions.iter().filter(|action| action.notification.is_none()).count(),
        model.actions.iter().filter(|action| action.notification.is_some()).count(),
        model.structs.len(),
        model.tables.len(),
        framework_path
    );
    out.push_str("## Entry points\n\n| C++ entry point | Kind | Parameters | Migration status |\n|---|---|---:|---|\n");
    for action in &model.actions {
        let kind = action.notification.as_deref().unwrap_or("action");
        let status = if action.dispatch_only {
            "signature missing"
        } else {
            "signature mapped; body TODO"
        };
        out.push_str(&format!(
            "| `{}` | `{kind}` | {} | {status} |\n",
            action.name,
            action.parameters.len()
        ));
    }
    out.push_str(
        "\n## Tables\n\n| Table | Row | Primary field | Secondary indexes |\n|---|---|---|---:|\n",
    );
    for table in &model.tables {
        out.push_str(&format!(
            "| `{}` | `{}` | `{}` | {} |\n",
            table.name,
            table.row_type,
            table.primary_field.as_deref().unwrap_or("TODO"),
            table.secondary.len()
        ));
    }
    out.push_str("\n## Runtime API map\n\n| WAX-CDT API | Rust API | Status |\n|---|---|---|\n");
    for api in &model.api_uses {
        let status = if api.supported {
            "available"
        } else {
            "manual port required"
        };
        out.push_str(&format!("| `{}` | `{}` | {status} |\n", api.cpp, api.rust));
    }
    render_type_review(model, &mut out);
    if !model.warnings.is_empty() {
        out.push_str("\n## Parser warnings\n\n");
        for warning in &model.warnings {
            out.push_str(&format!("- {warning}\n"));
        }
    }
    out.push_str("\n## Required parity checks\n\n- Port authorization, validation, RAM payer, notification, and inline/deferred action behavior action by action.\n- Recreate each table's exact `code`, `scope`, primary-key expression, and secondary-index order.\n- Compare the generated ABI with the deployed C++ ABI field-for-field and type-for-type.\n- Replay representative transactions against both implementations and compare state rows, console output, return values, and failure messages.\n- Confirm protocol-feature availability before using crypto-extension, BLS, privileged, or deferred APIs.\n");
    out
}

fn render_type_review(model: &ContractModel, out: &mut String) {
    let mut gaps = Vec::new();
    for parameter in model.actions.iter().flat_map(|action| &action.parameters) {
        if !parameter.exact && !gaps.contains(&parameter.cpp_type) {
            gaps.push(parameter.cpp_type.clone());
        }
    }
    for field in model.tables.iter().flat_map(|table| &table.fields) {
        if !field.exact && !gaps.contains(&field.cpp_type) {
            gaps.push(field.cpp_type.clone());
        }
    }
    for field in model.structs.iter().flat_map(|value| &value.fields) {
        if !field.exact && !gaps.contains(&field.cpp_type) {
            gaps.push(field.cpp_type.clone());
        }
    }
    out.push_str("\n## Type review\n\n");
    if gaps.is_empty() {
        out.push_str(
            "All discovered parameter and row field types have direct framework mappings.\n",
        );
    } else {
        out.push_str("These C++ types were emitted as `Bytes` placeholders and must be replaced without changing their ABI wire layout:\n\n");
        for gap in gaps {
            out.push_str(&format!("- `{gap}`\n"));
        }
    }
}
