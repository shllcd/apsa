use std::collections::HashMap;

use apsa_idl::diagnostic::LineIndex;
use lsp_types::{
    CodeAction, CodeActionKind, CodeActionOrCommand, CodeActionParams, Diagnostic, DiagnosticRelatedInformation, DiagnosticSeverity,
    Location, NumberOrString, Position, Range, TextEdit, Uri, WorkspaceEdit,
};

pub fn diagnostics(source: &str, file: &str) -> Vec<Diagnostic> {
    let lines = LineIndex::new(source);
    apsa_idl::diagnose(source, file).iter().map(|diagnostic| to_lsp(diagnostic, source, &lines)).collect()
}

pub fn to_lsp(diagnostic: &apsa_idl::Diagnostic, source: &str, lines: &LineIndex) -> Diagnostic {
    let severity = match diagnostic.severity {
        apsa_idl::Severity::Error => DiagnosticSeverity::ERROR,
        apsa_idl::Severity::Warn => DiagnosticSeverity::WARNING,
        apsa_idl::Severity::Info => DiagnosticSeverity::INFORMATION,
    };
    Diagnostic {
        range: Range { start: position(diagnostic.start), end: position(diagnostic.end) },
        severity: Some(severity),
        code: Some(NumberOrString::String(diagnostic.code.name().to_owned())),
        code_description: diagnostic.docs.parse::<Uri>().ok().map(|href| lsp_types::CodeDescription { href }),
        source: Some("apsa".to_owned()),
        message: diagnostic.message.clone(),
        related_information: related(diagnostic, source, lines),
        tags: None,
        data: None,
    }
}

fn position(position: apsa_idl::Position) -> Position {
    Position { line: position.line.saturating_sub(1), character: position.column }
}

fn range(source: &str, lines: &LineIndex, start: u32, end: u32) -> Range {
    Range { start: position(lines.position(source, start)), end: position(lines.position(source, end)) }
}

fn related(diagnostic: &apsa_idl::Diagnostic, source: &str, lines: &LineIndex) -> Option<Vec<DiagnosticRelatedInformation>> {
    if diagnostic.labels.is_empty() {
        return None;
    }
    let uri = diagnostic.file.parse::<Uri>().ok()?;
    Some(
        diagnostic
            .labels
            .iter()
            .map(|label| DiagnosticRelatedInformation {
                location: Location { uri: uri.clone(), range: range(source, lines, label.start, label.end) },
                message: label.message.clone(),
            })
            .collect(),
    )
}

#[expect(
    clippy::mutable_key_type,
    reason = "lsp_types::Uri caches its parsed form in an interior cell; the key is inserted once and never mutated through"
)]
pub fn actions(params: &CodeActionParams, source: &str) -> Vec<CodeActionOrCommand> {
    let uri = &params.text_document.uri;
    let lines = LineIndex::new(source);
    apsa_idl::diagnose(source, uri.as_str())
        .into_iter()
        .filter(|diagnostic| !diagnostic.fixes.is_empty())
        .filter(|diagnostic| overlaps(&params.range, diagnostic))
        .flat_map(|diagnostic| {
            let lsp = to_lsp(&diagnostic, source, &lines);
            let mut actions = Vec::new();
            for fix in diagnostic.fixes {
                let edits: Vec<TextEdit> = fix
                    .edits
                    .iter()
                    .map(|edit| TextEdit { range: range(source, &lines, edit.start, edit.end), new_text: edit.text.clone() })
                    .collect();
                let mut changes = HashMap::new();
                changes.insert(uri.clone(), edits);
                actions.push(CodeActionOrCommand::CodeAction(CodeAction {
                    title: fix.title,
                    kind: Some(CodeActionKind::QUICKFIX),
                    diagnostics: Some(vec![lsp.clone()]),
                    edit: Some(WorkspaceEdit { changes: Some(changes), ..WorkspaceEdit::default() }),
                    ..CodeAction::default()
                }));
            }
            actions
        })
        .collect()
}

fn overlaps(range: &Range, diagnostic: &apsa_idl::Diagnostic) -> bool {
    let start = position(diagnostic.start);
    let end = position(diagnostic.end);
    (range.start.line < end.line || (range.start.line == end.line && range.start.character <= end.character))
        && (range.end.line > start.line || (range.end.line == start.line && range.end.character >= start.character))
}
