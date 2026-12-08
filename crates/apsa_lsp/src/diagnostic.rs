#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub line: u32,
    pub column: u32,
    pub length: u32,
    pub message: String,
}

pub fn diagnostics(source: &str) -> Vec<Diagnostic> {
    match apsa_idl::parse(source) {
        Ok(_) => Vec::new(),
        Err(error) => error.diagnostics().iter().map(|diagnostic| locate(source, diagnostic)).collect(),
    }
}

fn locate(source: &str, diagnostic: &apsa_idl::Diagnostic) -> Diagnostic {
    let Some(position) = diagnostic.position else {
        return Diagnostic { line: 0, column: 0, length: 0, message: diagnostic.message.clone() };
    };
    let line = usize::try_from(position.line.saturating_sub(1)).unwrap_or(0);
    let column = usize::try_from(position.column.saturating_sub(1)).unwrap_or(0);
    let line_start = source.split('\n').take(line).map(|segment| segment.len() + 1).sum::<usize>();
    let rest = source.get(line_start..).unwrap_or_default();
    let column_utf16 = rest.chars().take(column).map(char::len_utf16).sum::<usize>() as u32;
    let length = rest.chars().nth(column).map(|character| character.len_utf16() as u32).unwrap_or(0);
    Diagnostic { line: line as u32, column: column_utf16, length, message: diagnostic.message.clone() }
}
