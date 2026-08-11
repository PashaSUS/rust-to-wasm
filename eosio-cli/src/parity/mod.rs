mod compare;
mod fixtures;
mod report;
mod schema;
mod shape;
mod validate;

use std::fs;
use std::path::{Path, PathBuf};

use eosio_abi::AbiDef;
use serde_json::Value;

pub use report::render;
use report::{FixtureSummary, ParityReport, ReportSummary};

pub struct RunSummary {
    pub report: ParityReport,
    pub json_path: Option<PathBuf>,
}

#[derive(Default)]
struct Options {
    reference: Option<PathBuf>,
    candidate: Option<PathBuf>,
    fixtures: Option<PathBuf>,
    json: Option<PathBuf>,
    allow_additive: bool,
}

pub fn run(args: &[String]) -> Result<RunSummary, String> {
    let options = parse_options(args)?;
    let reference_path = options.reference.as_ref().expect("validated reference");
    let candidate_path = options.candidate.as_ref().expect("validated candidate");
    let reference_json = read_text(reference_path, "reference ABI")?;
    let candidate_json = read_text(candidate_path, "candidate ABI")?;
    let reference_raw: Value = parse_json(&reference_json, reference_path, "reference ABI")?;
    let candidate_raw: Value = parse_json(&candidate_json, candidate_path, "candidate ABI")?;
    let reference: AbiDef = parse_json(&reference_json, reference_path, "reference ABI")?;
    let candidate: AbiDef = parse_json(&candidate_json, candidate_path, "candidate ABI")?;
    validate::abi(&reference).map_err(|error| {
        format!(
            "reference ABI '{}' is invalid: {error}",
            reference_path.display()
        )
    })?;
    validate::abi(&candidate).map_err(|error| {
        format!(
            "candidate ABI '{}' is invalid: {error}",
            candidate_path.display()
        )
    })?;
    let diagnostics = compare::compare_abis(&reference, &candidate, &reference_raw, &candidate_raw);
    let mut report = ParityReport {
        report_version: 1,
        reference: reference_path.display().to_string(),
        candidate: candidate_path.display().to_string(),
        exact: false,
        wire_compatible: false,
        accepted: false,
        allow_additive: options.allow_additive,
        summary: ReportSummary::default(),
        diagnostics,
        fixtures: FixtureSummary::default(),
    };
    if let Some(path) = &options.fixtures {
        let fixture_json = read_text(path, "parity fixtures")?;
        let (summary, mut fixture_diagnostics) = fixtures::run(
            &path.display().to_string(),
            &fixture_json,
            &reference_json,
            &candidate_json,
        )?;
        report.fixtures = summary;
        report.diagnostics.append(&mut fixture_diagnostics);
    }
    report.finish();
    if let Some(path) = &options.json {
        reject_input_overwrite(path, &options)?;
        let mut encoded = serde_json::to_string_pretty(&report)
            .map_err(|error| format!("failed to serialize parity report: {error}"))?;
        encoded.push('\n');
        fs::write(path, encoded).map_err(|error| {
            format!("failed to write JSON report '{}': {error}", path.display())
        })?;
    }
    Ok(RunSummary {
        report,
        json_path: options.json,
    })
}

fn parse_options(args: &[String]) -> Result<Options, String> {
    let mut options = Options::default();
    let mut positional = Vec::new();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--fixtures" => {
                index += 1;
                options.fixtures = Some(option_path(args, index, "--fixtures")?);
            }
            "--json" => {
                index += 1;
                options.json = Some(option_path(args, index, "--json")?);
            }
            "--allow-additive" => options.allow_additive = true,
            "--help" | "-h" => return Err(usage().into()),
            value if value.starts_with('-') => {
                return Err(format!("unknown parity option '{value}'\n\n{}", usage()));
            }
            value => positional.push(PathBuf::from(value)),
        }
        index += 1;
    }
    if positional.len() != 2 {
        return Err(format!(
            "parity requires a reference ABI and candidate ABI\n\n{}",
            usage()
        ));
    }
    options.reference = Some(positional.remove(0));
    options.candidate = Some(positional.remove(0));
    Ok(options)
}

fn option_path(args: &[String], index: usize, option: &str) -> Result<PathBuf, String> {
    args.get(index)
        .filter(|value| !value.starts_with('-'))
        .map(PathBuf::from)
        .ok_or_else(|| format!("{option} requires a path"))
}

fn read_text(path: &Path, description: &str) -> Result<String, String> {
    fs::read_to_string(path)
        .map_err(|error| format!("failed to read {description} '{}': {error}", path.display()))
}

fn parse_json<T: serde::de::DeserializeOwned>(
    json: &str,
    path: &Path,
    description: &str,
) -> Result<T, String> {
    serde_json::from_str(json).map_err(|error| {
        format!(
            "failed to parse {description} '{}': {error}",
            path.display()
        )
    })
}

fn reject_input_overwrite(output: &Path, options: &Options) -> Result<(), String> {
    let resolved_output = match fs::canonicalize(output) {
        Ok(path) => path,
        Err(_) if !output.exists() => return Ok(()),
        Err(error) => {
            return Err(format!(
                "failed to resolve JSON report path '{}': {error}",
                output.display()
            ));
        }
    };
    let conflicts = [
        options.reference.as_ref(),
        options.candidate.as_ref(),
        options.fixtures.as_ref(),
    ];
    if conflicts
        .into_iter()
        .flatten()
        .filter_map(|input| fs::canonicalize(input).ok())
        .any(|input| input == resolved_output)
    {
        return Err(format!(
            "JSON report path '{}' would overwrite an input file",
            output.display()
        ));
    }
    Ok(())
}

pub fn usage() -> &'static str {
    "Usage: wax parity <wax-cdt.abi> <rust.abi> [--fixtures <cases.json>] [--json <report.json>] [--allow-additive]"
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABI: &str = r#"{
      "version":"eosio::abi/1.2","types":[],
      "structs":[{"name":"ping","base":"","fields":[{"name":"user","type":"name"}]}],
      "actions":[{"name":"ping","type":"ping","ricardian_contract":""}],
      "tables":[],"variants":[],"action_results":[]
    }"#;

    #[test]
    fn exact_abi_has_no_diagnostics() {
        let abi: AbiDef = serde_json::from_str(ABI).unwrap();
        let raw: Value = serde_json::from_str(ABI).unwrap();
        assert!(compare::compare_abis(&abi, &abi, &raw, &raw).is_empty());
    }

    #[test]
    fn changed_action_field_is_breaking() {
        let candidate = ABI.replace("\"name\"}", "\"uint64\"}");
        let left: AbiDef = serde_json::from_str(ABI).unwrap();
        let right: AbiDef = serde_json::from_str(&candidate).unwrap();
        let left_raw: Value = serde_json::from_str(ABI).unwrap();
        let right_raw: Value = serde_json::from_str(&candidate).unwrap();
        let diagnostics = compare::compare_abis(&left, &right, &left_raw, &right_raw);
        assert!(diagnostics.iter().any(|item| item.code == "wire.shape"));
    }

    #[test]
    fn fixtures_compare_both_abis_and_golden_bytes() {
        let fixtures = r#"{"version":1,"cases":[{"name":"ping alice","action":"ping","value":{"user":"alice"},"expected_hex":"0000000000855c34"}]}"#;
        let (summary, diagnostics) = fixtures::run("inline", fixtures, ABI, ABI).unwrap();
        assert_eq!(summary.passed, 1);
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn invalid_abi_types_are_rejected_before_comparison() {
        let invalid = ABI.replace("\"name\"}", "\"not_a_cdt_type\"}");
        let abi: AbiDef = serde_json::from_str(&invalid).unwrap();
        assert!(validate::abi(&abi).unwrap_err().contains("not_a_cdt_type"));
    }

    #[test]
    fn additive_policy_is_explicit() {
        let mut report = ParityReport {
            report_version: 1,
            reference: "reference.abi".into(),
            candidate: "candidate.abi".into(),
            exact: false,
            wire_compatible: false,
            accepted: false,
            allow_additive: false,
            summary: ReportSummary::default(),
            diagnostics: vec![report::Diagnostic::new(
                report::Severity::Additive,
                "actions.extra",
                "actions.extra",
                "candidate adds an action",
                None,
                Some("extra".into()),
            )],
            fixtures: FixtureSummary::default(),
        };
        report.finish();
        assert!(report.wire_compatible);
        assert!(!report.accepted);
        report.allow_additive = true;
        report.finish();
        assert!(report.accepted);
    }
}
