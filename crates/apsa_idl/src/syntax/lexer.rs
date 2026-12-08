use crate::diagnostic::catalog::Code;
use crate::diagnostic::{Error, Report, Span};

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TokenKind {
    Ident(String),
    Number(String),
    Str(String),
    Doc(String),
    BraceOpen,
    BraceClose,
    ParenOpen,
    ParenClose,
    BracketOpen,
    BracketClose,
    AngleOpen,
    AngleClose,
    Comma,
    Semicolon,
    Colon,
    Equals,
    Question,
    At,
    Dot,
    Minus,
    Arrow,
    Eof,
}

pub fn lex(source: &str) -> Result<Vec<Token>, Error> {
    run(source).map_err(|report| Error::one(report, source))
}

pub(crate) fn run(source: &str) -> Result<Vec<Token>, Report> {
    Lexer { chars: source.char_indices().peekable(), offset: 0 }.run(source.len())
}

struct Lexer<'a> {
    chars: std::iter::Peekable<std::str::CharIndices<'a>>,
    offset: usize,
}

impl Lexer<'_> {
    fn run(&mut self, end: usize) -> Result<Vec<Token>, Report> {
        let mut tokens = Vec::new();
        loop {
            let start = self.offset;
            let Some(character) = self.bump() else {
                break;
            };
            match character {
                character if character.is_whitespace() => {}
                '/' => match self.peek_char() {
                    Some('/') => {
                        self.bump();
                        let is_doc = self.peek_char() == Some('/');
                        if is_doc {
                            self.bump();
                        }
                        let text = self.take_until_newline();
                        if is_doc {
                            tokens.push(self.token(TokenKind::Doc(trim_doc(&text)), start));
                        }
                    }
                    Some('*') => {
                        self.bump();
                        self.skip_block_comment(start)?;
                    }
                    _ => return Err(Report::new(Code::StraySlash, Span::new(start, self.offset))),
                },
                '{' => tokens.push(self.token(TokenKind::BraceOpen, start)),
                '}' => tokens.push(self.token(TokenKind::BraceClose, start)),
                '(' => tokens.push(self.token(TokenKind::ParenOpen, start)),
                ')' => tokens.push(self.token(TokenKind::ParenClose, start)),
                '[' => tokens.push(self.token(TokenKind::BracketOpen, start)),
                ']' => tokens.push(self.token(TokenKind::BracketClose, start)),
                '<' => tokens.push(self.token(TokenKind::AngleOpen, start)),
                '>' => tokens.push(self.token(TokenKind::AngleClose, start)),
                ',' => tokens.push(self.token(TokenKind::Comma, start)),
                ';' => tokens.push(self.token(TokenKind::Semicolon, start)),
                ':' => tokens.push(self.token(TokenKind::Colon, start)),
                '=' => tokens.push(self.token(TokenKind::Equals, start)),
                '?' => tokens.push(self.token(TokenKind::Question, start)),
                '@' => tokens.push(self.token(TokenKind::At, start)),
                '.' => tokens.push(self.token(TokenKind::Dot, start)),
                '-' => {
                    if self.peek_char() == Some('>') {
                        self.bump();
                        tokens.push(self.token(TokenKind::Arrow, start));
                    } else {
                        tokens.push(self.token(TokenKind::Minus, start));
                    }
                }
                '"' => {
                    let text = self.take_string(start)?;
                    tokens.push(self.token(TokenKind::Str(text), start));
                }
                character if character.is_ascii_digit() => {
                    let text = self.take_number(character);
                    tokens.push(self.token(TokenKind::Number(text), start));
                }
                character if is_ident_start(character) => {
                    let text = self.take_ident(character);
                    tokens.push(self.token(TokenKind::Ident(text), start));
                }
                character => {
                    return Err(
                        Report::new(Code::UnexpectedCharacter, Span::new(start, self.offset)).arg("character", character.to_string())
                    );
                }
            }
        }
        tokens.push(Token { kind: TokenKind::Eof, span: Span::new(end, end) });
        Ok(tokens)
    }

    fn token(&self, kind: TokenKind, start: usize) -> Token {
        Token { kind, span: Span::new(start, self.offset) }
    }

    fn peek_char(&mut self) -> Option<char> {
        self.chars.peek().map(|(_, character)| *character)
    }

    fn bump(&mut self) -> Option<char> {
        let (_, character) = self.chars.next()?;
        self.offset += character.len_utf8();
        Some(character)
    }

    fn take_until_newline(&mut self) -> String {
        let mut text = String::new();
        while let Some(character) = self.peek_char() {
            if character == '\n' {
                break;
            }
            if let Some(character) = self.bump() {
                text.push(character);
            }
        }
        text
    }

    fn skip_block_comment(&mut self, start: usize) -> Result<(), Report> {
        loop {
            match self.bump() {
                Some('*') if self.peek_char() == Some('/') => {
                    self.bump();
                    return Ok(());
                }
                Some(_) => {}
                None => return Err(Report::new(Code::UnterminatedComment, Span::new(start, self.offset))),
            }
        }
    }

    fn take_string(&mut self, start: usize) -> Result<String, Report> {
        let mut text = String::new();
        loop {
            match self.bump() {
                Some('"') => return Ok(text),
                Some('\\') => {
                    let escape_start = self.offset.saturating_sub(1);
                    let escaped = match self.bump() {
                        Some('"') => '"',
                        Some('\\') => '\\',
                        Some('n') => '\n',
                        Some('t') => '\t',
                        Some('r') => '\r',
                        Some(other) => {
                            return Err(
                                Report::new(Code::UnknownEscape, Span::new(escape_start, self.offset)).arg("escape", other.to_string())
                            );
                        }
                        None => return Err(Report::new(Code::UnterminatedString, Span::new(start, self.offset))),
                    };
                    text.push(escaped);
                }
                Some(character) => text.push(character),
                None => return Err(Report::new(Code::UnterminatedString, Span::new(start, self.offset))),
            }
        }
    }

    fn take_number(&mut self, first: char) -> String {
        let mut text = String::from(first);
        while let Some(character) = self.peek_char() {
            if character.is_ascii_digit() {
                text.push(character);
                self.bump();
            } else {
                break;
            }
        }
        if self.peek_char() == Some('.') && self.chars.clone().nth(1).is_some_and(|(_, character)| character.is_ascii_digit()) {
            text.push('.');
            self.bump();
            while let Some(character) = self.peek_char() {
                if character.is_ascii_digit() {
                    text.push(character);
                    self.bump();
                } else {
                    break;
                }
            }
        }
        while let Some(character) = self.peek_char() {
            if character.is_ascii_alphanumeric() {
                text.push(character);
                self.bump();
            } else {
                break;
            }
        }
        text
    }

    fn take_ident(&mut self, first: char) -> String {
        let mut text = String::from(first);
        while let Some(character) = self.peek_char() {
            if character.is_ascii_alphanumeric() || character == '_' {
                text.push(character);
                self.bump();
            } else {
                break;
            }
        }
        text
    }
}

fn is_ident_start(character: char) -> bool {
    character.is_ascii_alphabetic() || character == '_'
}

fn trim_doc(raw: &str) -> String {
    raw.strip_prefix(' ').unwrap_or(raw).trim_end().to_owned()
}
