pub mod catalog;
mod render;
mod skill;

use std::collections::BTreeMap;

use serde::Serialize;

pub use catalog::{CATALOG, Code, Entry, Example};
pub use render::LineIndex;
pub use skill::render_skill;

pub const DOCS_BASE: &str = "https://github.com/shllcd/apsa/blob/main/skills/apsa-idl-diagnostics/SKILL.md";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Default for Span {
    fn default() -> Self {
        Self::EMPTY
    }
}

impl Span {
    pub const EMPTY: Self = Self { start: 0, end: 0 };

    pub fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    pub fn at(offset: usize, length: usize) -> Self {
        Self { start: offset, end: offset + length }
    }

    pub fn merge(self, other: Self) -> Self {
        Self { start: self.start.min(other.start), end: self.end.max(other.end) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warn,
    Info,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warn => "warn",
            Self::Info => "info",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Position {
    pub offset: u32,
    pub line: u32,
    pub column: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Label {
    pub start: u32,
    pub end: u32,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Edit {
    pub start: u32,
    pub end: u32,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Fix {
    pub title: String,
    pub edits: Vec<Edit>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Diagnostic {
    pub code: Code,
    pub severity: Severity,
    pub message: String,
    pub file: String,
    pub start: Position,
    pub end: Position,
    pub labels: Vec<Label>,
    pub fixes: Vec<Fix>,
    pub data: BTreeMap<String, String>,
    pub docs: String,
    pub rendered: String,
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.rendered)
    }
}

pub struct Report {
    pub code: Code,
    pub span: Span,
    args: Vec<(&'static str, String)>,
    data: Vec<(&'static str, String)>,
    labels: Vec<Label>,
    fixes: Vec<Vec<Edit>>,
}

impl Report {
    pub fn new(code: Code, span: Span) -> Self {
        Self { code, span, args: Vec::new(), data: Vec::new(), labels: Vec::new(), fixes: Vec::new() }
    }

    pub fn arg(mut self, key: &'static str, value: impl Into<String>) -> Self {
        self.args.push((key, value.into()));
        self
    }

    pub fn data(mut self, key: &'static str, value: impl Into<String>) -> Self {
        self.data.push((key, value.into()));
        self
    }

    pub fn label(mut self, span: Span, message: impl Into<String>) -> Self {
        self.labels.push(Label { start: span.start as u32, end: span.end as u32, message: message.into() });
        self
    }

    pub fn fix(mut self, edits: Vec<Edit>) -> Self {
        self.fixes.push(edits);
        self
    }
}

pub fn docs_url(code: Code) -> String {
    format!("{DOCS_BASE}#{}", code.name().to_ascii_lowercase())
}

pub fn resolve(mut reports: Vec<Report>, source: &str, file: &str) -> Vec<Diagnostic> {
    reports.sort_by_key(|report| report.span.start);
    let lines = LineIndex::new(source);
    reports.into_iter().map(|report| resolve_one(report, source, file, &lines)).collect()
}

fn resolve_one(report: Report, source: &str, file: &str, lines: &LineIndex) -> Diagnostic {
    let entry = report.code.entry();
    #[cfg(debug_assertions)]
    render::assert_args(entry, &report.args);
    let message = render::fill(entry.message, &report.args);
    let fixes: Vec<Fix> =
        report.fixes.into_iter().map(|edits| Fix { title: render::fill(entry.fix.unwrap_or_default(), &report.args), edits }).collect();
    let start = lines.position(source, report.span.start as u32);
    let end = lines.position(source, report.span.end.max(report.span.start) as u32);
    let rendered = render::text(&message, &report.labels, &fixes, file, source, lines, report.span);
    Diagnostic {
        code: report.code,
        severity: entry.severity,
        message,
        file: file.to_owned(),
        start,
        end,
        labels: report.labels,
        fixes,
        data: report.args.into_iter().chain(report.data).map(|(key, value)| (key.to_owned(), value)).collect(),
        docs: docs_url(report.code),
        rendered,
    }
}

#[derive(Debug, thiserror::Error)]
#[error("{}", self.render())]
pub struct Error {
    diagnostics: Vec<Diagnostic>,
}

impl Error {
    pub(crate) fn one(report: Report, source: &str) -> Self {
        Self { diagnostics: resolve(vec![report], source, "") }
    }

    pub(crate) fn new(reports: Vec<Report>, source: &str) -> Self {
        Self { diagnostics: resolve(reports, source, "") }
    }

    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    fn render(&self) -> String {
        self.diagnostics.iter().map(|diagnostic| diagnostic.rendered.clone()).collect::<Vec<_>>().join("\n")
    }
}

pub fn utf16_len(text: &str) -> u32 {
    if text.is_ascii() { text.len() as u32 } else { text.encode_utf16().count() as u32 }
}
