use eosio_abi::{bytes_to_hex, hex_to_bytes, AbiCodec};
use serde::Deserialize;
use serde_json::Value;

use super::report::{Diagnostic, FixtureResult, FixtureSummary, Severity};

#[derive(Debug, Deserialize)]
struct FixtureFile {
    version: u32,
    #[serde(default)]
    cases: Vec<FixtureCase>,
}

#[derive(Debug, Deserialize)]
struct FixtureCase {
    name: String,
    #[serde(default)]
    action: Option<String>,
    #[serde(default)]
    table: Option<String>,
    #[serde(default, rename = "type")]
    type_name: Option<String>,
    value: Value,
    #[serde(default)]
    expected_hex: Option<String>,
}

enum Selector<'a> {
    Action(&'a str),
    Table(&'a str),
    Type(&'a str),
}

impl Selector<'_> {
    fn label(&self) -> String {
        match self {
            Self::Action(name) => format!("action:{name}"),
            Self::Table(name) => format!("table:{name}"),
            Self::Type(name) => format!("type:{name}"),
        }
    }

    fn encode(&self, codec: &AbiCodec, value: &Value) -> Result<Vec<u8>, String> {
        match self {
            Self::Action(name) => codec.encode_action(name, value),
            Self::Table(name) => codec.encode_table_row(name, value),
            Self::Type(name) => codec.encode_type(name, value),
        }
        .map_err(|error| error.to_string())
    }
}

pub fn run(
    source: &str,
    fixture_json: &str,
    reference_abi: &str,
    candidate_abi: &str,
) -> Result<(FixtureSummary, Vec<Diagnostic>), String> {
    let fixtures: FixtureFile = serde_json::from_str(fixture_json)
        .map_err(|error| format!("failed to parse fixture file '{source}': {error}"))?;
    if fixtures.version != 1 {
        return Err(format!(
            "unsupported parity fixture version {} in '{source}' (expected 1)",
            fixtures.version
        ));
    }
    let reference = AbiCodec::from_json(reference_abi)
        .map_err(|error| format!("reference ABI cannot encode fixtures: {error}"))?;
    let candidate = AbiCodec::from_json(candidate_abi)
        .map_err(|error| format!("candidate ABI cannot encode fixtures: {error}"))?;
    let mut summary = FixtureSummary {
        source: Some(source.into()),
        ..FixtureSummary::default()
    };
    let mut diagnostics = Vec::new();
    for (index, case) in fixtures.cases.iter().enumerate() {
        let (result, mut case_diagnostics) = run_case(index, case, &reference, &candidate);
        summary.total += 1;
        summary.golden += usize::from(case.expected_hex.is_some());
        if result.passed {
            summary.passed += 1;
        } else {
            summary.failed += 1;
        }
        summary.cases.push(result);
        diagnostics.append(&mut case_diagnostics);
    }
    Ok((summary, diagnostics))
}

fn run_case(
    index: usize,
    case: &FixtureCase,
    reference: &AbiCodec,
    candidate: &AbiCodec,
) -> (FixtureResult, Vec<Diagnostic>) {
    let path = format!("fixtures.{index}");
    let mut diagnostics = Vec::new();
    let selector = match selector(case) {
        Ok(selector) => selector,
        Err(error) => {
            diagnostics.push(failure("fixture.selector", &path, &error, None, None));
            return (failed_result(case, "invalid", error), diagnostics);
        }
    };
    let label = selector.label();
    let reference_bytes = selector.encode(reference, &case.value);
    let candidate_bytes = selector.encode(candidate, &case.value);
    let expected = case.expected_hex.as_deref().map(normalize_hex);
    let expected = match expected.transpose() {
        Ok(value) => value,
        Err(error) => {
            diagnostics.push(failure("fixture.golden.invalid", &path, &error, None, None));
            return (failed_result(case, &label, error), diagnostics);
        }
    };
    let mut errors = Vec::new();
    let reference_hex = encode_result(
        "reference",
        reference_bytes,
        &path,
        &mut errors,
        &mut diagnostics,
    );
    let candidate_hex = encode_result(
        "candidate",
        candidate_bytes,
        &path,
        &mut errors,
        &mut diagnostics,
    );
    if let (Some(left), Some(right)) = (&reference_hex, &candidate_hex) {
        if left != right {
            errors.push("reference and candidate bytes differ".into());
            diagnostics.push(failure(
                "fixture.bytes.mismatch",
                &path,
                "reference and candidate encode the same fixture differently",
                Some(left.clone()),
                Some(right.clone()),
            ));
        }
    }
    if let Some(golden) = &expected {
        check_golden(
            "reference",
            &reference_hex,
            golden,
            &path,
            &mut errors,
            &mut diagnostics,
        );
        check_golden(
            "candidate",
            &candidate_hex,
            golden,
            &path,
            &mut errors,
            &mut diagnostics,
        );
    }
    let passed = errors.is_empty();
    (
        FixtureResult {
            name: case.name.clone(),
            selector: label,
            passed,
            reference_hex,
            candidate_hex,
            expected_hex: expected,
            errors,
        },
        diagnostics,
    )
}

fn selector(case: &FixtureCase) -> Result<Selector<'_>, String> {
    let count = usize::from(case.action.is_some())
        + usize::from(case.table.is_some())
        + usize::from(case.type_name.is_some());
    if count != 1 {
        return Err("fixture must set exactly one of 'action', 'table', or 'type'".into());
    }
    if let Some(name) = &case.action {
        Ok(Selector::Action(name))
    } else if let Some(name) = &case.table {
        Ok(Selector::Table(name))
    } else {
        Ok(Selector::Type(
            case.type_name.as_deref().unwrap_or_default(),
        ))
    }
}

fn normalize_hex(value: &str) -> Result<String, String> {
    let compact: String = value
        .chars()
        .filter(|ch| !ch.is_ascii_whitespace())
        .collect();
    hex_to_bytes(&compact)
        .map(|bytes| bytes_to_hex(&bytes))
        .map_err(|error| format!("invalid expected_hex: {error}"))
}

fn encode_result(
    side: &str,
    result: Result<Vec<u8>, String>,
    path: &str,
    errors: &mut Vec<String>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<String> {
    match result {
        Ok(bytes) => Some(bytes_to_hex(&bytes)),
        Err(error) => {
            errors.push(format!("{side} encode failed: {error}"));
            diagnostics.push(failure(
                &format!("fixture.{side}.encode"),
                path,
                &format!("{side} ABI failed to encode fixture: {error}"),
                None,
                None,
            ));
            None
        }
    }
}

fn check_golden(
    side: &str,
    value: &Option<String>,
    golden: &str,
    path: &str,
    errors: &mut Vec<String>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if let Some(actual) = value {
        if actual != golden {
            errors.push(format!("{side} bytes do not match expected_hex"));
            diagnostics.push(failure(
                &format!("fixture.{side}.golden"),
                path,
                &format!("{side} bytes differ from the captured C++ golden bytes"),
                Some(golden.into()),
                Some(actual.clone()),
            ));
        }
    }
}

fn failed_result(case: &FixtureCase, selector: &str, error: String) -> FixtureResult {
    FixtureResult {
        name: case.name.clone(),
        selector: selector.into(),
        passed: false,
        reference_hex: None,
        candidate_hex: None,
        expected_hex: case.expected_hex.clone(),
        errors: vec![error],
    }
}

fn failure(
    code: &str,
    path: &str,
    message: &str,
    expected: Option<String>,
    actual: Option<String>,
) -> Diagnostic {
    Diagnostic::new(Severity::Breaking, code, path, message, expected, actual)
}
