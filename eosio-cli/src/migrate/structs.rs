use super::scan::{last_identifier, matching, next_identifier};
use super::types::map_type_known;
use super::{AbiStruct, Field};

pub fn parse_plain(source: &str) -> (Vec<AbiStruct>, Vec<String>) {
    let mut bodies = Vec::new();
    let mut cursor = 0;
    while let Some((_, end, token)) = next_identifier(source, cursor) {
        cursor = end;
        if token != "struct" {
            continue;
        }
        let after = source[end..].trim_start();
        if after.starts_with("[[") {
            continue;
        }
        let Some((_, name_end, name)) = next_identifier(source, end) else {
            continue;
        };
        let tail = &source[name_end..];
        let Some(open_offset) = tail.find('{') else {
            continue;
        };
        if tail
            .find(';')
            .is_some_and(|semicolon| semicolon < open_offset)
        {
            continue;
        }
        let open = name_end + open_offset;
        let Some(close) = matching(source, open, '{', '}') else {
            continue;
        };
        if !bodies.iter().any(|(existing, _)| existing == name) {
            bodies.push((name.to_string(), source[open + 1..close].to_string()));
        }
        cursor = close + 1;
    }

    let names = bodies
        .iter()
        .map(|(name, _)| name.clone())
        .collect::<Vec<_>>();
    let structs = bodies
        .into_iter()
        .map(|(name, body)| AbiStruct {
            name,
            fields: parse_fields(&body, &names),
        })
        .collect();
    (structs, names)
}

pub fn parse_fields(body: &str, custom_types: &[String]) -> Vec<Field> {
    let mut fields = Vec::new();
    let mut start = 0;
    let mut depth = 0i32;
    for (index, ch) in body.char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    start = index + 1;
                }
            }
            ';' if depth == 0 => {
                let mut statement = body[start..index].trim();
                for access in ["public:", "private:", "protected:"] {
                    statement = statement.strip_prefix(access).unwrap_or(statement).trim();
                }
                if !statement.contains('(')
                    && !statement.starts_with("using ")
                    && !statement.starts_with("typedef ")
                    && !statement.starts_with("static ")
                {
                    if let Some((name_start, name_end, name)) = last_identifier(statement) {
                        let mut cpp_type = statement[..name_start].trim().to_string();
                        let suffix = statement[name_end..].trim();
                        if suffix.starts_with('[') && suffix.ends_with(']') {
                            cpp_type =
                                format!("array<{},{}>", cpp_type, &suffix[1..suffix.len() - 1]);
                        }
                        if !cpp_type.is_empty() {
                            let (rust_type, exact) = map_type_known(&cpp_type, custom_types);
                            fields.push(Field {
                                name: name.to_string(),
                                cpp_type,
                                rust_type,
                                exact,
                            });
                        }
                    }
                }
                start = index + 1;
            }
            _ => {}
        }
    }
    fields
}
