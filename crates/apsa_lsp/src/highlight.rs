use apsa_idl::token::{TokenKind, is_keyword, is_primitive, lex};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HighlightKind {
    Namespace,
    Type,
    EnumMember,
    Keyword,
    Comment,
    String,
    Number,
    Decorator,
    Property,
    Variable,
    Function,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Highlight {
    pub line: u32,
    pub column: u32,
    pub length: u32,
    pub kind: HighlightKind,
}

impl HighlightKind {
    pub const ALL: [Self; 11] = [
        Self::Namespace,
        Self::Type,
        Self::EnumMember,
        Self::Keyword,
        Self::Comment,
        Self::String,
        Self::Number,
        Self::Decorator,
        Self::Property,
        Self::Variable,
        Self::Function,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Namespace => "namespace",
            Self::Type => "type",
            Self::EnumMember => "enumMember",
            Self::Keyword => "keyword",
            Self::Comment => "comment",
            Self::String => "string",
            Self::Number => "number",
            Self::Decorator => "decorator",
            Self::Property => "property",
            Self::Variable => "variable",
            Self::Function => "function",
        }
    }

    pub fn legend_index(self) -> u32 {
        match self {
            Self::Namespace => 0,
            Self::Type => 1,
            Self::EnumMember => 2,
            Self::Keyword => 3,
            Self::Comment => 4,
            Self::String => 5,
            Self::Number => 6,
            Self::Decorator => 7,
            Self::Property => 8,
            Self::Variable => 9,
            Self::Function => 10,
        }
    }
}

pub fn highlight(source: &str) -> Vec<Highlight> {
    let Ok(tokens) = lex(source) else {
        return Vec::new();
    };
    let line_starts = line_starts(source);
    let mut highlights = Vec::new();
    let mut previous_word: Option<&str> = None;
    let mut pending_declaration: Option<HighlightKind> = None;

    for (index, token) in tokens.iter().enumerate() {
        let next = tokens.get(index + 1).map(|token| &token.kind);
        let previous = index.checked_sub(1).and_then(|index| tokens.get(index)).map(|token| &token.kind);
        let kind = match &token.kind {
            TokenKind::Doc(_) => Some(HighlightKind::Comment),
            TokenKind::Str(_) => Some(HighlightKind::String),
            TokenKind::Number(_) => Some(HighlightKind::Number),
            TokenKind::Ident(word) => {
                let kind = classify(word, next, previous, previous_word, &mut pending_declaration);
                previous_word = Some(word);
                match word.as_str() {
                    "namespace" => pending_declaration = Some(HighlightKind::Namespace),
                    "table" | "enum" | "union" | "service" | "queue" => {
                        pending_declaration = Some(HighlightKind::Type);
                    }
                    _ => {}
                }
                Some(kind)
            }
            _ => None,
        };

        let Some(kind) = kind else {
            continue;
        };
        let length = token.span.end.saturating_sub(token.span.start);
        if length == 0 {
            continue;
        }
        let (line, column, length) = locate(source, &line_starts, token.span.start, length);
        if length > 0 {
            highlights.push(Highlight { line, column, length, kind });
        }
    }

    highlights
}

fn classify(
    word: &str,
    next: Option<&TokenKind>,
    previous: Option<&TokenKind>,
    previous_word: Option<&str>,
    pending_declaration: &mut Option<HighlightKind>,
) -> HighlightKind {
    let next_is_colon = matches!(next, Some(TokenKind::Colon));
    let next_is_dot = matches!(next, Some(TokenKind::Dot));
    let next_is_equals = matches!(next, Some(TokenKind::Equals));
    let previous_is_dot = matches!(previous, Some(TokenKind::Dot));
    let previous_is_at = matches!(previous, Some(TokenKind::At));
    let previous_is_colon = matches!(previous, Some(TokenKind::Colon));
    let follows_rpc = previous_word.is_some_and(|word| word == "rpc" || word == "job");

    if previous_is_at {
        HighlightKind::Decorator
    } else if is_keyword(word) {
        HighlightKind::Keyword
    } else if is_primitive(word) {
        HighlightKind::Type
    } else if follows_rpc {
        HighlightKind::Function
    } else if let Some(declared) = pending_declaration.take() {
        declared
    } else if word.chars().next().is_some_and(char::is_uppercase) {
        if next_is_equals && !previous_is_colon { HighlightKind::EnumMember } else { HighlightKind::Type }
    } else if next_is_colon {
        HighlightKind::Property
    } else if next_is_dot || previous_is_dot {
        HighlightKind::Namespace
    } else {
        HighlightKind::Variable
    }
}

fn line_starts(source: &str) -> Vec<usize> {
    std::iter::once(0).chain(source.match_indices('\n').map(|(index, _)| index + 1)).collect()
}

fn locate(source: &str, line_starts: &[usize], offset: usize, length: usize) -> (u32, u32, u32) {
    let line = line_starts.partition_point(|start| *start <= offset).saturating_sub(1);
    let line_start = line_starts[line];
    let column = source[line_start..offset].encode_utf16().count() as u32;
    let end = offset + length;
    let end = source[offset..end].find('\n').map(|index| offset + index).unwrap_or(end);
    let length = source[offset..end].encode_utf16().count() as u32;
    (line as u32, column, length)
}
