use std::collections::BTreeSet;
use std::fmt;

use eosio_abi::{AbiDef, AbiStruct};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Shape {
    Atomic(String),
    Array(Box<Shape>),
    FixedArray(Box<Shape>, usize),
    Optional(Box<Shape>),
    Extension(Box<Shape>),
    Struct(Vec<(String, Shape)>),
    Variant(Vec<Shape>),
    Recursive(String),
    Unknown(String),
}

impl fmt::Display for Shape {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Atomic(name) | Self::Recursive(name) | Self::Unknown(name) => f.write_str(name),
            Self::Array(inner) => write!(f, "{inner}[]"),
            Self::FixedArray(inner, len) => write!(f, "{inner}[{len}]"),
            Self::Optional(inner) => write!(f, "{inner}?"),
            Self::Extension(inner) => write!(f, "{inner}$"),
            Self::Struct(fields) => {
                f.write_str("{")?;
                for (index, (name, shape)) in fields.iter().enumerate() {
                    if index > 0 {
                        f.write_str(",")?;
                    }
                    write!(f, "{name}:{shape}")?;
                }
                f.write_str("}")
            }
            Self::Variant(types) => {
                f.write_str("variant<")?;
                for (index, shape) in types.iter().enumerate() {
                    if index > 0 {
                        f.write_str(",")?;
                    }
                    write!(f, "{shape}")?;
                }
                f.write_str(">")
            }
        }
    }
}

impl Shape {
    pub(super) fn is_resolved(&self) -> bool {
        match self {
            Self::Unknown(_) | Self::Recursive(_) => false,
            Self::Array(inner)
            | Self::FixedArray(inner, _)
            | Self::Optional(inner)
            | Self::Extension(inner) => inner.is_resolved(),
            Self::Struct(fields) => fields.iter().all(|(_, shape)| shape.is_resolved()),
            Self::Variant(types) => types.iter().all(Self::is_resolved),
            Self::Atomic(_) => true,
        }
    }
}

pub(super) fn shape(abi: &AbiDef, name: &str) -> Shape {
    shape_inner(abi, name.trim(), &mut BTreeSet::new(), 0)
}

fn shape_inner(abi: &AbiDef, name: &str, seen: &mut BTreeSet<String>, depth: usize) -> Shape {
    if depth > 64 {
        return Shape::Unknown(format!("!depth:{name}"));
    }
    if let Some(inner) = name.strip_suffix("[]") {
        return Shape::Array(Box::new(shape_inner(abi, inner, seen, depth + 1)));
    }
    if let Some((inner, len)) = fixed_array(name) {
        return Shape::FixedArray(Box::new(shape_inner(abi, inner, seen, depth + 1)), len);
    }
    if let Some(inner) = name.strip_suffix('?') {
        return Shape::Optional(Box::new(shape_inner(abi, inner, seen, depth + 1)));
    }
    if let Some(inner) = name.strip_suffix('$') {
        return Shape::Extension(Box::new(shape_inner(abi, inner, seen, depth + 1)));
    }
    if let Some(alias) = abi.types.iter().find(|item| item.new_type_name == name) {
        if !seen.insert(format!("alias:{name}")) {
            return Shape::Recursive(format!("@{name}"));
        }
        let result = shape_inner(abi, &alias.type_, seen, depth + 1);
        seen.remove(&format!("alias:{name}"));
        return result;
    }
    if let Some(atomic) = atomic_name(name) {
        return Shape::Atomic(atomic.into());
    }
    if let Some(def) = abi.structs.iter().find(|item| item.name == name) {
        return struct_shape(abi, def, seen, depth);
    }
    if let Some(def) = abi.variants.iter().find(|item| item.name == name) {
        if !seen.insert(format!("variant:{name}")) {
            return Shape::Recursive(format!("@{name}"));
        }
        let result = Shape::Variant(
            def.types
                .iter()
                .map(|ty| shape_inner(abi, ty, seen, depth + 1))
                .collect(),
        );
        seen.remove(&format!("variant:{name}"));
        return result;
    }
    Shape::Unknown(format!("!unknown:{name}"))
}

fn struct_shape(abi: &AbiDef, def: &AbiStruct, seen: &mut BTreeSet<String>, depth: usize) -> Shape {
    let marker = format!("struct:{}", def.name);
    if !seen.insert(marker.clone()) {
        return Shape::Recursive(format!("@{}", def.name));
    }
    let mut fields = match def.base.is_empty() {
        true => Vec::new(),
        false => match shape_inner(abi, &def.base, seen, depth + 1) {
            Shape::Struct(fields) => fields,
            other => vec![("<base>".into(), other)],
        },
    };
    fields.extend(def.fields.iter().map(|field| {
        (
            field.name.clone(),
            shape_inner(abi, &field.type_, seen, depth + 1),
        )
    }));
    seen.remove(&marker);
    Shape::Struct(fields)
}

fn fixed_array(name: &str) -> Option<(&str, usize)> {
    let without_close = name.strip_suffix(']')?;
    let open = without_close.rfind('[')?;
    Some((
        &without_close[..open],
        without_close[open + 1..].parse().ok()?,
    ))
}

fn atomic_name(name: &str) -> Option<&str> {
    match name {
        "account_name" | "action_name" | "table_name" | "permission_name" | "scope_name" => {
            Some("name")
        }
        "transaction_id_type" | "block_id_type" => Some("checksum256"),
        "microseconds" => Some("int64"),
        "bool"
        | "int8"
        | "int16"
        | "int32"
        | "int64"
        | "int128"
        | "uint8"
        | "uint16"
        | "uint32"
        | "uint64"
        | "uint128"
        | "float32"
        | "float64"
        | "float128"
        | "varuint32"
        | "varint32"
        | "name"
        | "string"
        | "bytes"
        | "checksum160"
        | "checksum256"
        | "checksum512"
        | "time_point"
        | "time_point_sec"
        | "block_timestamp_type"
        | "asset"
        | "extended_asset"
        | "symbol"
        | "extended_symbol"
        | "symbol_code"
        | "public_key"
        | "signature" => Some(name),
        _ => None,
    }
}
