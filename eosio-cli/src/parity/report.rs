use serde::Serialize;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Breaking,
    Warning,
    Additive,
}

impl Severity {
    fn label(self) -> &'static str {
        match self {
            Self::Breaking => "BREAKING",
            Self::Warning => "WARNING",
            Self::Additive => "ADDITIVE",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: String,
    pub path: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual: Option<String>,
}

impl Diagnostic {
    pub fn new(
        severity: Severity,
        code: &str,
        path: impl Into<String>,
        message: impl Into<String>,
        expected: Option<String>,
        actual: Option<String>,
    ) -> Self {
        Self {
            severity,
            code: code.into(),
            path: path.into(),
            message: message.into(),
            expected,
            actual,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct FixtureSummary {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub golden: usize,
    pub cases: Vec<FixtureResult>,
}

#[derive(Clone, Debug, Serialize)]
pub struct FixtureResult {
    pub name: String,
    pub selector: String,
    pub passed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference_hex: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub candidate_hex: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected_hex: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct ReportSummary {
    pub breaking: usize,
    pub warnings: usize,
    pub additive: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct ParityReport {
    pub report_version: u32,
    pub reference: String,
    pub candidate: String,
    pub exact: bool,
    pub wire_compatible: bool,
    pub accepted: bool,
    pub allow_additive: bool,
    pub summary: ReportSummary,
    pub diagnostics: Vec<Diagnostic>,
    pub fixtures: FixtureSummary,
}

impl ParityReport {
    pub fn finish(&mut self) {
        self.diagnostics
            .sort_by(|a, b| (&a.severity, &a.path, &a.code).cmp(&(&b.severity, &b.path, &b.code)));
        self.summary.breaking = self
            .diagnostics
            .iter()
            .filter(|item| item.severity == Severity::Breaking)
            .count();
        self.summary.warnings = self
            .diagnostics
            .iter()
            .filter(|item| item.severity == Severity::Warning)
            .count();
        self.summary.additive = self
            .diagnostics
            .iter()
            .filter(|item| item.severity == Severity::Additive)
            .count();
        self.exact = self.diagnostics.is_empty();
        self.wire_compatible = self.summary.breaking == 0;
        self.accepted = self.wire_compatible
            && self.summary.warnings == 0
            && (self.allow_additive || self.summary.additive == 0);
    }
}

pub fn render(report: &ParityReport) -> String {
    let status = if report.exact {
        "EXACT"
    } else if report.accepted {
        "ACCEPTED"
    } else if report.wire_compatible {
        "DRIFT"
    } else {
        "INCOMPATIBLE"
    };
    let mut out = format!(
        "==> WAX-CDT parity: {status}\n    Reference: {}\n    Candidate: {}\n    Wire compatible: {} | exact: {} | accepted: {}\n    Diagnostics: {} breaking, {} warning, {} additive\n",
        report.reference,
        report.candidate,
        yes_no(report.wire_compatible),
        yes_no(report.exact),
        yes_no(report.accepted),
        report.summary.breaking,
        report.summary.warnings,
        report.summary.additive,
    );
    if report.fixtures.total > 0 {
        out.push_str(&format!(
            "    Fixtures: {}/{} passed ({} external golden)\n",
            report.fixtures.passed, report.fixtures.total, report.fixtures.golden
        ));
    }
    for item in &report.diagnostics {
        out.push_str(&format!(
            "\n[{}] {} at {}\n    {}",
            item.severity.label(),
            item.code,
            item.path,
            item.message
        ));
        if let Some(expected) = &item.expected {
            out.push_str(&format!("\n    expected: {expected}"));
        }
        if let Some(actual) = &item.actual {
            out.push_str(&format!("\n    actual:   {actual}"));
        }
        out.push('\n');
    }
    out
}

fn yes_no(value: bool) -> &'static str {
    if value {
        "yes"
    } else {
        "no"
    }
}
