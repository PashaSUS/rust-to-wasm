use std::fs;
use std::path::{Path, PathBuf};

mod apis;
mod naming;
mod parser;
mod render;
mod report;
mod scan;
mod structs;
mod types;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parameter {
    pub name: String,
    pub cpp_type: String,
    pub rust_type: String,
    pub exact: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub name: String,
    pub parameters: Vec<Parameter>,
    pub notification: Option<String>,
    pub dispatch_only: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub name: String,
    pub cpp_type: String,
    pub rust_type: String,
    pub exact: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecondaryIndex {
    pub name: String,
    pub accessor: String,
    pub field: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    pub name: String,
    pub row_type: String,
    pub fields: Vec<Field>,
    pub primary_field: Option<String>,
    pub secondary: Vec<SecondaryIndex>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AbiStruct {
    pub name: String,
    pub fields: Vec<Field>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiUse {
    pub cpp: &'static str,
    pub rust: &'static str,
    pub supported: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContractModel {
    pub name: String,
    pub source_files: Vec<String>,
    pub actions: Vec<Action>,
    pub structs: Vec<AbiStruct>,
    pub tables: Vec<Table>,
    pub api_uses: Vec<ApiUse>,
    pub warnings: Vec<String>,
}

pub struct MigrationSummary {
    pub output: PathBuf,
    pub contract: String,
    pub actions: usize,
    pub notifications: usize,
    pub tables: usize,
    pub todos: usize,
}

pub fn run(args: &[String]) -> Result<MigrationSummary, String> {
    if args.is_empty() {
        return Err(
            "missing C++ source path\nUsage: wax migrate <file-or-dir> [--out <dir>] [--contract <name>] [--framework-path <path>]"
                .into(),
        );
    }

    let source = PathBuf::from(&args[0]);
    let mut output = None;
    let mut contract_override = None;
    let mut framework_path = "../eosio-contract".to_string();
    let mut i = 1;
    while i < args.len() {
        let target = match args[i].as_str() {
            "--out" => &mut output,
            "--contract" => &mut contract_override,
            "--framework-path" => {
                i += 1;
                framework_path = args
                    .get(i)
                    .ok_or_else(|| "--framework-path requires a value".to_string())?
                    .clone();
                i += 1;
                continue;
            }
            option => return Err(format!("unknown migrate option '{option}'")),
        };
        i += 1;
        *target = Some(
            args.get(i)
                .ok_or_else(|| format!("{} requires a value", args[i - 1]))?
                .clone(),
        );
        i += 1;
    }

    let files = collect_cpp_files(&source)?;
    let mut combined = String::new();
    let mut names = Vec::new();
    for file in files {
        let text = fs::read_to_string(&file)
            .map_err(|error| format!("failed to read {}: {error}", file.display()))?;
        names.push(file.display().to_string());
        combined.push_str("\n// wax-migrate-source: ");
        combined.push_str(&file.display().to_string());
        combined.push('\n');
        combined.push_str(&text);
    }

    let fallback = source
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("migrated_contract");
    let mut model = parser::parse_contract(&combined, fallback);
    model.source_files = names;
    if let Some(name) = contract_override {
        model.name = name;
    }
    let output = output
        .map(PathBuf::from)
        .unwrap_or_else(|| source.with_file_name(format!("{}-rust", crate_name(&model.name))));
    if output.exists() {
        return Err(format!(
            "output path '{}' already exists; migration never overwrites files",
            output.display()
        ));
    }

    let cargo = render::render_cargo(&model, &framework_path);
    let rust = render::render_rust(&model);
    let report = report::render(&model, &framework_path);
    fs::create_dir_all(output.join("src"))
        .map_err(|error| format!("failed to create {}: {error}", output.display()))?;
    write(&output.join("Cargo.toml"), &cargo)?;
    write(&output.join("src/lib.rs"), &rust)?;
    write(&output.join("MIGRATION_REPORT.md"), &report)?;

    Ok(MigrationSummary {
        output,
        contract: model.name,
        actions: model
            .actions
            .iter()
            .filter(|a| a.notification.is_none())
            .count(),
        notifications: model
            .actions
            .iter()
            .filter(|a| a.notification.is_some())
            .count(),
        tables: model.tables.len(),
        todos: model.actions.len()
            + model.warnings.len()
            + model
                .actions
                .iter()
                .flat_map(|action| &action.parameters)
                .filter(|parameter| !parameter.exact)
                .count()
            + model
                .tables
                .iter()
                .flat_map(|table| &table.fields)
                .filter(|field| !field.exact)
                .count()
            + model
                .structs
                .iter()
                .flat_map(|value| &value.fields)
                .filter(|field| !field.exact)
                .count(),
    })
}

fn collect_cpp_files(path: &Path) -> Result<Vec<PathBuf>, String> {
    if path.is_file() {
        return Ok(vec![path.to_path_buf()]);
    }
    if !path.is_dir() {
        return Err(format!("source path '{}' does not exist", path.display()));
    }
    let mut files = Vec::new();
    collect_directory(path, &mut files)?;
    files.sort();
    if files.is_empty() {
        return Err(format!(
            "no .h/.hpp/.cc/.cpp files found in {}",
            path.display()
        ));
    }
    Ok(files)
}

fn collect_directory(path: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in
        fs::read_dir(path).map_err(|error| format!("failed to read {}: {error}", path.display()))?
    {
        let entry = entry.map_err(|error| format!("failed to read directory entry: {error}"))?;
        let path = entry.path();
        if path.is_dir() {
            collect_directory(&path, files)?;
        } else if matches!(
            path.extension().and_then(|value| value.to_str()),
            Some("h" | "hpp" | "hh" | "cc" | "cpp" | "cxx")
        ) {
            files.push(path);
        }
    }
    Ok(())
}

fn write(path: &Path, contents: &str) -> Result<(), String> {
    fs::write(path, contents)
        .map_err(|error| format!("failed to write {}: {error}", path.display()))
}

pub(super) fn crate_name(value: &str) -> String {
    value
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() {
                ch.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn representative_cdt_contract_has_a_parseable_rust_skeleton() {
        let cpp = r#"
            CONTRACT legacytoken : public contract {
            public:
                struct config_payload {
                    name manager;
                    std::vector<uint64_t> quotas;
                };

                ACTION create(name issuer, asset maximum_supply);
                ACTION transfer(name from, name to, asset quantity, std::string memo);
                ACTION setconfig(uint64_t id, std::optional<name> manager,
                                 eosio::binary_extension<std::vector<uint8_t>> metadata);
                ACTION configure(config_payload payload);

                [[eosio::on_notify("eosio.token::transfer")]]
                void ontransfer(name from, name to, asset quantity, std::string memo);

                TABLE account {
                    uint64_t id;
                    name owner;
                    checksum256 digest;
                    uint64_t primary_key() const { return id; }
                    uint64_t by_owner() const { return owner.value; }
                    checksum256 by_digest() const { return digest; }
                };
                using accounts = eosio::multi_index<"accounts"_n, account,
                    indexed_by<"byowner"_n,
                               const_mem_fun<account, uint64_t, &account::by_owner>>,
                    indexed_by<"bydigest"_n,
                               const_mem_fun<account, checksum256, &account::by_digest>>>;
            };
        "#;
        let model = parser::parse_contract(cpp, "legacy-token");
        assert_eq!(model.name, "legacytoken");
        assert_eq!(model.actions.len(), 5);
        assert_eq!(model.structs.len(), 1);
        assert_eq!(model.structs[0].name, "config_payload");
        assert_eq!(model.tables.len(), 1);
        assert_eq!(model.tables[0].secondary.len(), 2);
        assert!(model
            .actions
            .iter()
            .flat_map(|action| &action.parameters)
            .all(|parameter| parameter.exact));

        let rust = render::render_rust(&model);
        syn::parse_file(&rust).expect("generated skeleton must be valid Rust syntax");
        assert!(rust.contains("BinaryExtension<Vec<u8>>"));
        assert!(rust.contains("pub fn configure(&self, payload: config_payload)"));
        assert!(rust.contains("SecondaryValue::Checksum256(self.digest)"));

        let path =
            std::env::temp_dir().join(format!("wax-phase2-migration-{}.rs", std::process::id()));
        std::fs::write(&path, rust).unwrap();
        let generated_abi = crate::abi_gen::generate_abi(&path).unwrap();
        let _ = std::fs::remove_file(path);
        let abi: serde_json::Value = serde_json::from_str(&generated_abi).unwrap();
        assert_eq!(abi["actions"].as_array().unwrap().len(), 4);
        assert_eq!(abi["tables"][0]["name"], "accounts");
        let config = abi["structs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|value| value["name"] == "config_payload")
            .unwrap();
        assert_eq!(config["fields"][1]["type"], "uint64[]");
    }

    #[test]
    fn cdt_attribute_aliases_survive_generation() {
        let cpp = r#"
            class [[eosio::contract("alias.cntr")]] implementation {
                [[eosio::action("do.thing")]] void do_thing(eosio::name user);
            };
        "#;
        let model = parser::parse_contract(cpp, "fallback");
        assert_eq!(model.name, "alias.cntr");
        assert_eq!(model.actions[0].name, "do.thing");
        assert!(render::render_rust(&model).contains("#[eosio_action(\"do.thing\")]"));
    }
}
