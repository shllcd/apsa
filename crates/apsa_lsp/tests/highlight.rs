use apsa_lsp::{diagnostics, highlight};

fn render(source: &str, highlights: &[apsa_lsp::Highlight]) -> String {
    highlights
        .iter()
        .map(|highlight| {
            let line = source.lines().nth(highlight.line as usize).unwrap_or("");
            let text: String = line.chars().skip(highlight.column as usize).take(highlight.length as usize).collect();
            format!("{}:{} {:<10} `{text}`", highlight.line, highlight.column, highlight.kind.name())
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn notes_highlights() {
    let source = include_str!("../../apsa_idl/tests/fixtures/notes.apsa");
    let highlights = highlight(source);
    insta::assert_snapshot!(render(source, &highlights));
}

#[test]
fn blog_highlights() {
    let source = include_str!("../../apsa_idl/tests/fixtures/blog.apsa");
    let highlights = highlight(source);
    insta::assert_snapshot!(render(source, &highlights));
}

#[test]
fn invalid_annotations_diagnostics() {
    let source = include_str!("../../apsa_idl/tests/fixtures/invalid/annotations.apsa");
    let diagnostics = diagnostics(source, "annotations.apsa");
    let rendered = diagnostics
        .iter()
        .map(|diagnostic| {
            let code = match &diagnostic.code {
                Some(lsp_types::NumberOrString::String(code)) => code.as_str(),
                _ => "",
            };
            format!(
                "{code} {}:{}-{}:{} {}",
                diagnostic.range.start.line,
                diagnostic.range.start.character,
                diagnostic.range.end.line,
                diagnostic.range.end.character,
                diagnostic.message
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    insta::assert_snapshot!(rendered);
}

#[test]
fn valid_schema_has_no_diagnostics() {
    let source = include_str!("../../apsa_idl/tests/fixtures/notes.apsa");
    assert!(diagnostics(source, "notes.apsa").is_empty());
}
