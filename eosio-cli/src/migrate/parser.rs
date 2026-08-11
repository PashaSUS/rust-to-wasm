use super::scan::{
    contains_identifier, first_quoted, last_identifier, matching, next_attribute, next_identifier,
    replace_macro, strip_comments,
};
use super::types::{map_type_known, split_top_level};
use super::{Action, ContractModel, Field, Parameter, SecondaryIndex, Table};

pub fn parse_contract(input: &str, fallback: &str) -> ContractModel {
    let stripped = strip_comments(input);
    let source = replace_macro(
        &replace_macro(
            &replace_macro(&stripped, "ACTION", "[[eosio::action]] void"),
            "TABLE",
            "struct [[eosio::table]]",
        ),
        "CONTRACT",
        "class [[eosio::contract]]",
    );
    let mut model = ContractModel {
        name: contract_name(&source).unwrap_or_else(|| fallback.to_string()),
        ..ContractModel::default()
    };
    let (structs, custom_types) = super::structs::parse_plain(&source);
    model.structs = structs;
    model.actions = parse_actions(&source, &custom_types);
    model.tables = parse_tables(&source, &custom_types);
    add_dispatch_actions(&source, &mut model.actions);
    model.api_uses = super::apis::detect(&source);

    if contract_name(&source).is_none() {
        model.warnings.push(
            "No CONTRACT/[[eosio::contract]] declaration was found; the source name was used."
                .into(),
        );
    }
    for value in &model.structs {
        model.warnings.push(format!(
            "Custom struct '{}' uses declaration field order; verify its EOSLIB_SERIALIZE/custom operator layout.",
            value.name
        ));
    }
    for action in &model.actions {
        if action.dispatch_only {
            model.warnings.push(format!(
                "Action '{}' came only from EOSIO_DISPATCH; its parameters need to be declared manually.",
                action.name
            ));
        }
    }
    for table in &model.tables {
        if table.primary_field.is_none() {
            model.warnings.push(format!(
                "Table '{}' has no recognized primary_key() field; the generated row uses a placeholder key.",
                table.name
            ));
        }
    }
    model
}

fn contract_name(source: &str) -> Option<String> {
    let (_, end, contents) = next_attribute(source, "eosio::contract", 0)?;
    first_quoted(contents)
        .or_else(|| next_identifier(source, end).map(|(_, _, value)| value.to_string()))
}

fn parse_actions(source: &str, custom_types: &[String]) -> Vec<Action> {
    let mut actions = Vec::new();
    for (attribute, notification) in [
        ("eosio::action", None),
        ("eosio::on_notify", Some("notify")),
    ] {
        let mut cursor = 0;
        while let Some((start, end, contents)) = next_attribute(source, attribute, cursor) {
            if let Some((method_name, parameters)) = parse_signature(source, end, custom_types) {
                let notification = notification.and_then(|_| first_quoted(contents));
                let name = if notification.is_some() {
                    method_name
                } else {
                    first_quoted(contents).unwrap_or(method_name)
                };
                if !actions
                    .iter()
                    .any(|item: &Action| item.name == name && item.notification == notification)
                {
                    actions.push(Action {
                        name,
                        parameters,
                        notification,
                        dispatch_only: false,
                    });
                }
            }
            cursor = start + 2;
        }
    }
    actions
}

fn parse_signature(
    source: &str,
    start: usize,
    custom_types: &[String],
) -> Option<(String, Vec<Parameter>)> {
    let tail = &source[start..];
    let open = tail.find('(')?;
    let boundary = tail.find([';', '{']).unwrap_or(usize::MAX);
    if open > boundary {
        return None;
    }
    let prefix = tail[..open].trim();
    let (_, _, name) = last_identifier(prefix)?;
    let close = matching(tail, open, '(', ')')?;
    let parameters = split_top_level(&tail[open + 1..close], ',')
        .into_iter()
        .enumerate()
        .filter_map(|(index, value)| parse_parameter(value, index, custom_types))
        .collect();
    Some((name.to_string(), parameters))
}

fn parse_parameter(value: &str, index: usize, custom_types: &[String]) -> Option<Parameter> {
    let declaration = split_top_level(value, '=')[0].trim();
    if declaration.is_empty() || declaration == "void" {
        return None;
    }
    let (name_start, _, candidate) = last_identifier(declaration)?;
    let (name, cpp_type) = if declaration[..name_start].trim().is_empty() {
        (format!("arg{index}"), declaration.to_string())
    } else {
        (
            candidate.to_string(),
            declaration[..name_start].trim().to_string(),
        )
    };
    let (rust_type, exact) = map_type_known(&cpp_type, custom_types);
    Some(Parameter {
        name,
        cpp_type,
        rust_type,
        exact,
    })
}

fn parse_tables(source: &str, custom_types: &[String]) -> Vec<Table> {
    let mut tables = Vec::new();
    let mut cursor = 0;
    while let Some((start, end, contents)) = next_attribute(source, "eosio::table", cursor) {
        let Some((_, name_end, row_type)) = next_identifier(source, end) else {
            break;
        };
        let Some(open_offset) = source[name_end..].find('{') else {
            break;
        };
        let open = name_end + open_offset;
        let Some(close) = matching(source, open, '{', '}') else {
            break;
        };
        let body = &source[open + 1..close];
        let fields = super::structs::parse_fields(body, custom_types);
        let primary_field = accessor_field(body, "primary_key", &fields);
        let mut table = Table {
            name: first_quoted(contents).unwrap_or_else(|| row_type.to_ascii_lowercase()),
            row_type: row_type.to_string(),
            fields,
            primary_field,
            secondary: Vec::new(),
        };
        apply_multi_index(source, body, &mut table);
        tables.push(table);
        cursor = start + 2;
    }
    tables
}

fn apply_multi_index(source: &str, body: &str, table: &mut Table) {
    let mut cursor = 0;
    while let Some(offset) = source[cursor..].find("multi_index<") {
        let open = cursor + offset + "multi_index".len();
        let Some(close) = matching(source, open, '<', '>') else {
            break;
        };
        let parts = split_top_level(&source[open + 1..close], ',');
        if parts.len() >= 2
            && last_identifier(parts[1]).map(|v| v.2) == Some(table.row_type.as_str())
        {
            if let Some(name) = first_quoted(parts[0]) {
                table.name = name;
            }
            for part in &parts[2..] {
                let Some(name) = first_quoted(part) else {
                    continue;
                };
                let accessor = part.rsplit("::").next().and_then(|value| {
                    next_identifier(value, 0).map(|(_, _, name)| name.to_string())
                });
                if let Some(accessor) = accessor {
                    table.secondary.push(SecondaryIndex {
                        name,
                        field: accessor_field(body, &accessor, &table.fields),
                        accessor,
                    });
                }
            }
        }
        cursor = close + 1;
    }
}

fn accessor_field(body: &str, accessor: &str, fields: &[Field]) -> Option<String> {
    let at = body.find(accessor)?;
    let open = body[at..].find('{')? + at;
    let close = matching(body, open, '{', '}')?;
    let returned = body[open + 1..close].split_once("return")?.1;
    fields
        .iter()
        .find(|field| contains_identifier(returned, &field.name))
        .map(|field| field.name.clone())
}

fn add_dispatch_actions(source: &str, actions: &mut Vec<Action>) {
    let mut cursor = 0;
    while let Some(offset) = source[cursor..].find("EOSIO_DISPATCH") {
        let at = cursor + offset;
        let Some(open) = source[at..].find('(').map(|value| at + value) else {
            break;
        };
        let Some(close) = matching(source, open, '(', ')') else {
            break;
        };
        let contents = &source[open + 1..close];
        for group in contents.split('(').skip(2) {
            if let Some((_, _, name)) = next_identifier(group, 0) {
                if !actions.iter().any(|action| action.name == name) {
                    actions.push(Action {
                        name: name.to_string(),
                        parameters: Vec::new(),
                        notification: None,
                        dispatch_only: true,
                    });
                }
            }
        }
        cursor = close + 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cdt_macros_actions_notifications_and_indexes() {
        let cpp = r#"
            CONTRACT legacy : public eosio::contract {
              ACTION transfer(eosio::name from, name to, asset quantity, std::string memo);
              [[eosio::on_notify("eosio.token::transfer")]]
              void receive(name from, name to, asset quantity, string memo) {}
              TABLE balance { uint64_t id; name owner; asset funds;
                uint64_t primary_key() const { return id; }
                uint64_t by_owner() const { return owner.value; }
              };
              using balances = eosio::multi_index<"balances"_n, balance,
                indexed_by<"byowner"_n, const_mem_fun<balance, uint64_t, &balance::by_owner>>>;
            };
            EOSIO_DISPATCH(legacy, (transfer)(close))
        "#;
        let model = parse_contract(cpp, "fallback");
        assert_eq!(model.name, "legacy");
        assert_eq!(model.actions.len(), 3);
        assert_eq!(model.actions[0].parameters[0].rust_type, "Name");
        assert_eq!(
            model.actions[1].notification.as_deref(),
            Some("eosio.token::transfer")
        );
        assert!(model.actions[2].dispatch_only);
        assert_eq!(model.tables[0].name, "balances");
        assert_eq!(model.tables[0].primary_field.as_deref(), Some("id"));
        assert_eq!(model.tables[0].secondary[0].field.as_deref(), Some("owner"));
    }
}
