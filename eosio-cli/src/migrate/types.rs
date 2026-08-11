#[cfg(test)]
pub fn map_type(cpp: &str) -> (String, bool) {
    map_type_known(cpp, &[])
}

pub fn map_type_known(cpp: &str, custom_types: &[String]) -> (String, bool) {
    let clean = clean_type(cpp);
    if let Some((outer, inner)) = template(&clean) {
        let parts = split_top_level(inner, ',');
        return match outer {
            "vector" if parts.len() == 1 => {
                let element = clean_type(parts[0]);
                if element == "char" {
                    ("Bytes".into(), true)
                } else {
                    let (mapped, exact) = map_type_known(parts[0], custom_types);
                    (format!("Vec<{mapped}>"), exact)
                }
            }
            "optional" if parts.len() == 1 => {
                let (mapped, exact) = map_type_known(parts[0], custom_types);
                (format!("Option<{mapped}>"), exact)
            }
            "binary_extension" if parts.len() == 1 => {
                let (mapped, exact) = map_type_known(parts[0], custom_types);
                (format!("BinaryExtension<{mapped}>"), exact)
            }
            "array"
                if parts.len() == 2 && parts[1].trim().chars().all(|ch| ch.is_ascii_digit()) =>
            {
                let (mapped, exact) = map_type_known(parts[0], custom_types);
                (format!("[{mapped}; {}]", parts[1].trim()), exact)
            }
            "pair" if parts.len() == 2 => {
                let (left, left_exact) = map_type_known(parts[0], custom_types);
                let (right, right_exact) = map_type_known(parts[1], custom_types);
                (format!("({left}, {right})"), left_exact && right_exact)
            }
            "ignore" if parts.len() == 1 => {
                let (mapped, _) = map_type_known(parts[0], custom_types);
                (mapped, false)
            }
            _ => ("Bytes".into(), false),
        };
    }

    let mapped = match clean.as_str() {
        "bool" => "bool",
        "char" | "signed char" | "int8_t" => "i8",
        "unsigned char" | "uint8_t" | "byte" => "u8",
        "short" | "short int" | "int16_t" => "i16",
        "unsigned short" | "unsigned short int" | "uint16_t" => "u16",
        "int" | "int32_t" => "i32",
        "unsigned" | "unsigned int" | "uint32_t" => "u32",
        "long" | "long long" | "int64_t" => "i64",
        "unsigned long" | "unsigned long long" | "uint64_t" => "u64",
        "int128_t" | "__int128" => "i128",
        "uint128_t" | "unsigned __int128" => "u128",
        "float" => "f32",
        "double" => "f64",
        "float128_t" => "u128",
        "name" => "Name",
        "asset" => "Asset",
        "symbol" => "Symbol",
        "symbol_code" => "SymbolCode",
        "extended_asset" => "ExtendedAsset",
        "extended_symbol" => "ExtendedSymbol",
        "checksum160" => "Checksum160",
        "checksum256" => "Checksum256",
        "checksum512" => "Checksum512",
        "public_key" => "PublicKey",
        "signature" => "Signature",
        "time_point" => "TimePoint",
        "time_point_sec" => "TimePointSec",
        "block_timestamp" => "BlockTimestamp",
        "microseconds" => "Microseconds",
        "unsigned_int" => "VarUint32",
        "signed_int" => "VarInt32",
        "string" => "EosioString",
        _ => {
            let leaf = clean.rsplit("::").next().unwrap_or(&clean);
            if custom_types.iter().any(|name| name == leaf) {
                return (leaf.to_string(), true);
            }
            return ("Bytes".into(), false);
        }
    };
    (mapped.into(), clean != "float128_t")
}

pub fn split_top_level(value: &str, separator: char) -> Vec<&str> {
    let mut result = Vec::new();
    let mut start = 0;
    let mut angle = 0i32;
    let mut paren = 0i32;
    let mut bracket = 0i32;
    for (index, ch) in value.char_indices() {
        match ch {
            '<' => angle += 1,
            '>' => angle -= 1,
            '(' => paren += 1,
            ')' => paren -= 1,
            '[' => bracket += 1,
            ']' => bracket -= 1,
            _ => {}
        }
        if ch == separator && angle == 0 && paren == 0 && bracket == 0 {
            result.push(value[start..index].trim());
            start = index + ch.len_utf8();
        }
    }
    result.push(value[start..].trim());
    result
}

fn clean_type(value: &str) -> String {
    let mut value = value
        .replace("eosio::", "")
        .replace("std::", "")
        .replace("const ", "")
        .replace("volatile ", "")
        .replace(['&', '*'], " ");
    value = value.split_whitespace().collect::<Vec<_>>().join(" ");
    value
        .replace("< ", "<")
        .replace(" >", ">")
        .replace(" ,", ",")
}

fn template(value: &str) -> Option<(&str, &str)> {
    let open = value.find('<')?;
    if !value.ends_with('>') {
        return None;
    }
    Some((value[..open].trim(), &value[open + 1..value.len() - 1]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_nested_cdt_types() {
        assert_eq!(
            map_type("const std::optional<std::vector<eosio::name>>&"),
            ("Option<Vec<Name>>".into(), true)
        );
        assert_eq!(map_type("std::vector<char>"), ("Bytes".into(), true));
        assert_eq!(map_type("std::vector<uint8_t>"), ("Vec<u8>".into(), true));
        assert_eq!(
            map_type("eosio::binary_extension<std::array<uint8_t, 32>>"),
            ("BinaryExtension<[u8; 32]>".into(), true)
        );
        assert_eq!(map_type("custom_payload"), ("Bytes".into(), false));
    }
}
