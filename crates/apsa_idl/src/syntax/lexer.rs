use crate::diagnostic::{Error, Position};

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub position: Position,
    pub offset: usize,
    pub length: usize,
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
    let mut lexer = Lexer { chars: source.char_indices().peekable(), line: 1, column: 1, offset: 0 };
    lexer.run()
}

struct Lexer<'a> {
    chars: std::iter::Peekable<std::str::CharIndices<'a>>,
    line: u32,
    column: u32,
    offset: usize,
}

impl Lexer<'_> {
    fn run(&mut self) -> Result<Vec<Token>, Error> {
        let mut tokens = Vec::new();
        loop {
            let position = self.position();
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
                            tokens.push(Token {
                                kind: TokenKind::Doc(trim_doc(&text)),
                                position,
                                offset: start,
                                length: self.offset - start,
                            });
                        }
                    }
                    Some('*') => {
                        self.bump();
                        self.skip_block_comment(position)?;
                    }
                    _ => {
                        return Err(Error::at(position, "expected `//` or `/*` after `/`"));
                    }
                },
                '{' => tokens.push(self.token(TokenKind::BraceOpen, position, start)),
                '}' => tokens.push(self.token(TokenKind::BraceClose, position, start)),
                '(' => tokens.push(self.token(TokenKind::ParenOpen, position, start)),
                ')' => tokens.push(self.token(TokenKind::ParenClose, position, start)),
                '[' => tokens.push(self.token(TokenKind::BracketOpen, position, start)),
                ']' => tokens.push(self.token(TokenKind::BracketClose, position, start)),
                '<' => tokens.push(self.token(TokenKind::AngleOpen, position, start)),
                '>' => tokens.push(self.token(TokenKind::AngleClose, position, start)),
                ',' => tokens.push(self.token(TokenKind::Comma, position, start)),
                ';' => tokens.push(self.token(TokenKind::Semicolon, position, start)),
                ':' => tokens.push(self.token(TokenKind::Colon, position, start)),
                '=' => tokens.push(self.token(TokenKind::Equals, position, start)),
                '?' => tokens.push(self.token(TokenKind::Question, position, start)),
                '@' => tokens.push(self.token(TokenKind::At, position, start)),
                '.' => tokens.push(self.token(TokenKind::Dot, position, start)),
                '-' => {
                    if self.peek_char() == Some('>') {
                        self.bump();
                        tokens.push(self.token(TokenKind::Arrow, position, start));
                    } else {
                        tokens.push(self.token(TokenKind::Minus, position, start));
                    }
                }
                '"' => {
                    let text = self.take_string(position)?;
                    tokens.push(Token { kind: TokenKind::Str(text), position, offset: start, length: self.offset - start });
                }
                character if character.is_ascii_digit() => {
                    let text = self.take_number(character);
                    tokens.push(Token { kind: TokenKind::Number(text), position, offset: start, length: self.offset - start });
                }
                character if is_ident_start(character) => {
                    let text = self.take_ident(character);
                    tokens.push(Token { kind: TokenKind::Ident(text), position, offset: start, length: self.offset - start });
                }
                character => {
                    return Err(Error::at(position, format!("unexpected character `{character}`")));
                }
            }
        }
        tokens.push(Token { kind: TokenKind::Eof, position: self.position(), offset: self.offset, length: 0 });
        Ok(tokens)
    }

    fn token(&self, kind: TokenKind, position: Position, start: usize) -> Token {
        Token { kind, position, offset: start, length: self.offset - start }
    }

    fn position(&self) -> Position {
        Position { line: self.line, column: self.column }
    }

    fn peek_char(&mut self) -> Option<char> {
        self.chars.peek().map(|(_, character)| *character)
    }

    fn bump(&mut self) -> Option<char> {
        let (_, character) = self.chars.next()?;
        self.offset += character.len_utf8();
        self.newline(character);
        Some(character)
    }

    fn newline(&mut self, character: char) {
        if character == '\n' {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }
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

    fn skip_block_comment(&mut self, start: Position) -> Result<(), Error> {
        loop {
            match self.bump() {
                Some('*') if self.peek_char() == Some('/') => {
                    self.bump();
                    return Ok(());
                }
                Some(_) => {}
                None => return Err(Error::at(start, "unterminated block comment")),
            }
        }
    }

    fn take_string(&mut self, start: Position) -> Result<String, Error> {
        let mut text = String::new();
        loop {
            match self.bump() {
                Some('"') => return Ok(text),
                Some('\\') => {
                    let escaped = match self.bump() {
                        Some('"') => '"',
                        Some('\\') => '\\',
                        Some('n') => '\n',
                        Some('t') => '\t',
                        Some('r') => '\r',
                        Some(other) => {
                            return Err(Error::at(self.position(), format!("unknown escape `\\{other}`")));
                        }
                        None => return Err(Error::at(start, "unterminated string literal")),
                    };
                    text.push(escaped);
                }
                Some(character) => text.push(character),
                None => return Err(Error::at(start, "unterminated string literal")),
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
