use crate::diagnostic::{Diagnostic, Error};
use crate::schema::{
    Annotation, Backing, Bucket, DefaultValue, Enum, EnumVariant, Field, Import, Index, IndexKey, Item, Job, Method, Queue, Reference,
    RenameRule, Schema, Service, Struct, Table, Ty, Union, UnionVariant,
};
use crate::syntax::lexer::{Token, TokenKind, lex};

pub fn parse(source: &str) -> Result<Schema, Error> {
    Parser { tokens: lex(source)?, index: 0 }.parse_schema()
}

struct Parser {
    tokens: Vec<Token>,
    index: usize,
}

impl Parser {
    fn parse_schema(&mut self) -> Result<Schema, Error> {
        self.expect_ident("namespace")?;
        let position = self.peek().position;
        let namespace = self.parse_dotted_name()?;
        self.expect(TokenKind::Semicolon, "`;`")?;

        let mut imports = Vec::new();
        while self.at_ident("import") {
            self.bump();
            let position = self.peek().position;
            let path = self.expect_string()?;
            self.expect(TokenKind::Semicolon, "`;`")?;
            imports.push(Import { path, position });
        }

        let mut items = Vec::new();
        while !self.at(&TokenKind::Eof) {
            items.push(self.parse_item()?);
        }

        Ok(Schema { namespace, imports, items, position })
    }

    fn parse_item(&mut self) -> Result<Item, Error> {
        let doc = self.take_doc();
        let annotations = self.parse_annotations()?;
        let word = self.expect_any_ident()?;
        match word.as_str() {
            "struct" => Ok(Item::Struct(self.parse_struct(doc, annotations)?)),
            "table" => Ok(Item::Table(self.parse_table(doc, annotations)?)),
            "enum" => Ok(Item::Enum(self.parse_enum(doc, annotations)?)),
            "union" => Ok(Item::Union(self.parse_union(doc, annotations)?)),
            "service" => Ok(Item::Service(self.parse_service(doc, annotations)?)),
            "queue" => Ok(Item::Queue(self.parse_queue(doc, annotations)?)),
            other => self.error(format!("expected `struct`, `table`, `enum`, `union`, `service` or `queue`, found `{other}`")),
        }
    }

    fn parse_struct(&mut self, doc: Option<String>, annotations: Vec<Annotation>) -> Result<Struct, Error> {
        let position = self.peek().position;
        let name = self.expect_any_ident()?;
        self.expect(TokenKind::BraceOpen, "`{`")?;

        let mut fields = Vec::new();
        let mut reserved = Vec::new();
        loop {
            if self.eat(&TokenKind::BraceClose) {
                break;
            }
            let doc = self.take_doc();
            let annotations = self.parse_annotations()?;
            match self.peek().kind.clone() {
                TokenKind::Number(_) => fields.push(self.parse_field(doc, annotations)?),
                TokenKind::Ident(word) if word == "reserved" => {
                    self.reject_metadata(&word, doc, &annotations)?;
                    self.bump();
                    reserved.extend(self.parse_reserved()?);
                }
                _ => return self.error("expected a field or `reserved`"),
            }
        }

        Ok(Struct { name, fields, reserved, annotations, doc, position })
    }

    fn parse_table(&mut self, doc: Option<String>, annotations: Vec<Annotation>) -> Result<Table, Error> {
        let position = self.peek().position;
        let name = self.expect_any_ident()?;
        self.expect_ident("pk")?;
        self.expect(TokenKind::Equals, "`=`")?;
        let primary_key = self.expect_any_ident()?;
        self.expect(TokenKind::BraceOpen, "`{`")?;

        let mut fields = Vec::new();
        let mut reserved = Vec::new();
        let mut references = Vec::new();
        let mut indexes = Vec::new();
        let mut buckets = Vec::new();

        loop {
            if self.eat(&TokenKind::BraceClose) {
                break;
            }
            let doc = self.take_doc();
            let annotations = self.parse_annotations()?;
            match self.peek().kind.clone() {
                TokenKind::Number(_) => fields.push(self.parse_field(doc, annotations)?),
                TokenKind::Ident(word) => {
                    self.reject_metadata(&word, doc, &annotations)?;
                    self.bump();
                    match word.as_str() {
                        "reserved" => reserved.extend(self.parse_reserved()?),
                        "reference" => references.push(self.parse_reference()?),
                        "index" => indexes.push(self.parse_index()?),
                        "bucket" => buckets.push(self.parse_bucket()?),
                        other => {
                            return self.error(format!("expected `reserved`, `reference`, `index` or `bucket`, found `{other}`"));
                        }
                    }
                }
                _ => return self.error("expected a field id or a table member"),
            }
        }

        Ok(Table { name, primary_key, fields, reserved, references, indexes, buckets, annotations, doc, position })
    }

    fn parse_field(&mut self, doc: Option<String>, annotations: Vec<Annotation>) -> Result<Field, Error> {
        let id = self.expect_u16()?;
        self.expect(TokenKind::Colon, "`:`")?;
        let position = self.peek().position;
        let name = self.expect_any_ident()?;
        self.expect(TokenKind::Colon, "`:`")?;
        let ty = self.parse_type()?;
        let default = if self.eat(&TokenKind::Equals) { Some(self.parse_default()?) } else { None };
        self.expect(TokenKind::Semicolon, "`;`")?;
        Ok(Field { id, name, ty, default, annotations, doc, position })
    }

    fn parse_reserved(&mut self) -> Result<Vec<u16>, Error> {
        let mut ids = vec![self.expect_u16()?];
        while self.eat(&TokenKind::Comma) {
            ids.push(self.expect_u16()?);
        }
        self.expect(TokenKind::Semicolon, "`;`")?;
        Ok(ids)
    }

    fn parse_reference(&mut self) -> Result<Reference, Error> {
        let position = self.peek().position;
        let field = self.expect_any_ident()?;
        self.expect_ident("to")?;
        let table = self.parse_dotted_name()?;
        self.expect(TokenKind::ParenOpen, "`(`")?;
        let key = self.expect_any_ident()?;
        self.expect(TokenKind::ParenClose, "`)`")?;
        let is_cascade = self.eat_ident("cascade");
        self.expect(TokenKind::Semicolon, "`;`")?;
        Ok(Reference { field, table, key, is_cascade, position })
    }

    fn parse_index(&mut self) -> Result<Index, Error> {
        let position = self.peek().position;
        let name = self.expect_any_ident()?;
        self.expect(TokenKind::ParenOpen, "`(`")?;
        let mut keys = vec![self.parse_index_key()?];
        while self.eat(&TokenKind::Comma) {
            keys.push(self.parse_index_key()?);
        }
        self.expect(TokenKind::ParenClose, "`)`")?;
        let is_unique = self.eat_ident("unique");
        self.expect(TokenKind::Semicolon, "`;`")?;
        Ok(Index { name, keys, is_unique, position })
    }

    fn parse_index_key(&mut self) -> Result<IndexKey, Error> {
        let field = self.expect_any_ident()?;
        let is_multi = if self.eat(&TokenKind::BracketOpen) {
            self.expect(TokenKind::BracketClose, "`]`")?;
            true
        } else {
            false
        };
        Ok(IndexKey { field, is_multi })
    }

    fn parse_bucket(&mut self) -> Result<Bucket, Error> {
        let position = self.peek().position;
        let name = self.expect_any_ident()?;
        self.expect_ident("key")?;
        self.expect(TokenKind::Equals, "`=`")?;
        let key = self.expect_any_ident()?;
        let max_bytes = if self.eat_ident("max") {
            self.expect(TokenKind::Equals, "`=`")?;
            Some(self.parse_size()?)
        } else {
            None
        };
        self.expect(TokenKind::Semicolon, "`;`")?;
        Ok(Bucket { name, key, max_bytes, position })
    }

    fn parse_enum(&mut self, doc: Option<String>, annotations: Vec<Annotation>) -> Result<Enum, Error> {
        let position = self.peek().position;
        let name = self.expect_any_ident()?;
        self.expect(TokenKind::Colon, "`:`")?;
        let backing = match self.expect_any_ident()?.as_str() {
            "u8" => Backing::U8,
            "u16" => Backing::U16,
            "u32" => Backing::U32,
            other => return self.error(format!("expected `u8`, `u16` or `u32`, found `{other}`")),
        };
        self.expect(TokenKind::BraceOpen, "`{`")?;

        let mut variants = Vec::new();
        while !self.eat(&TokenKind::BraceClose) {
            let doc = self.take_doc();
            let annotations = self.parse_annotations()?;
            let position = self.peek().position;
            let name = self.expect_any_ident()?;
            self.expect(TokenKind::Equals, "`=`")?;
            let value = self.expect_u32()?;
            variants.push(EnumVariant { name, value, annotations, doc, position });
            if !self.eat(&TokenKind::Comma) {
                self.expect(TokenKind::BraceClose, "`}`")?;
                break;
            }
        }

        Ok(Enum { name, backing, variants, annotations, doc, position })
    }

    fn parse_union(&mut self, doc: Option<String>, annotations: Vec<Annotation>) -> Result<Union, Error> {
        let position = self.peek().position;
        let name = self.expect_any_ident()?;
        self.expect(TokenKind::BraceOpen, "`{`")?;

        let mut variants = Vec::new();
        while !self.eat(&TokenKind::BraceClose) {
            let doc = self.take_doc();
            let annotations = self.parse_annotations()?;
            let position = self.peek().position;
            let id = self.expect_u16()?;
            self.expect(TokenKind::Colon, "`:`")?;
            let name = self.expect_any_ident()?;
            self.expect(TokenKind::BraceOpen, "`{`")?;
            let mut fields = Vec::new();
            while !self.eat(&TokenKind::BraceClose) {
                let doc = self.take_doc();
                let annotations = self.parse_annotations()?;
                fields.push(self.parse_field(doc, annotations)?);
            }
            variants.push(UnionVariant { id, name, fields, annotations, doc, position });
            self.eat(&TokenKind::Semicolon);
            self.eat(&TokenKind::Comma);
        }

        Ok(Union { name, variants, annotations, doc, position })
    }

    fn parse_service(&mut self, doc: Option<String>, annotations: Vec<Annotation>) -> Result<Service, Error> {
        let position = self.peek().position;
        let name = self.expect_any_ident()?;
        self.expect(TokenKind::BraceOpen, "`{`")?;

        let mut methods = Vec::new();
        while !self.eat(&TokenKind::BraceClose) {
            let doc = self.take_doc();
            let annotations = self.parse_annotations()?;
            self.expect_ident("rpc")?;
            let position = self.peek().position;
            let name = self.expect_any_ident()?;
            self.expect(TokenKind::At, "`@`")?;
            let ordinal = self.expect_u16()?;
            self.expect(TokenKind::ParenOpen, "`(`")?;
            let input = self.parse_type()?;
            self.expect(TokenKind::ParenClose, "`)`")?;
            self.expect(TokenKind::Arrow, "`->`")?;
            let output = self.parse_type()?;
            let throws = if self.eat_ident("throws") { Some(self.parse_type()?) } else { None };
            self.expect(TokenKind::Semicolon, "`;`")?;
            methods.push(Method { name, ordinal, input, output, throws, annotations, doc, position });
        }

        Ok(Service { name, methods, annotations, doc, position })
    }

    fn parse_queue(&mut self, doc: Option<String>, annotations: Vec<Annotation>) -> Result<Queue, Error> {
        let position = self.peek().position;
        let name = self.expect_any_ident()?;
        self.expect(TokenKind::BraceOpen, "`{`")?;

        let mut jobs = Vec::new();
        while !self.eat(&TokenKind::BraceClose) {
            let doc = self.take_doc();
            let annotations = self.parse_annotations()?;
            self.expect_ident("job")?;
            let position = self.peek().position;
            let name = self.expect_any_ident()?;
            self.expect(TokenKind::At, "`@`")?;
            let ordinal = self.expect_u16()?;
            self.expect(TokenKind::BraceOpen, "`{`")?;
            let mut fields = Vec::new();
            while !self.eat(&TokenKind::BraceClose) {
                let doc = self.take_doc();
                let annotations = self.parse_annotations()?;
                fields.push(self.parse_field(doc, annotations)?);
            }
            self.eat(&TokenKind::Semicolon);
            jobs.push(Job { name, ordinal, fields, annotations, doc, position });
        }

        Ok(Queue { name, jobs, annotations, doc, position })
    }

    fn parse_type(&mut self) -> Result<Ty, Error> {
        let ty = match self.peek().kind.clone() {
            TokenKind::BraceOpen => {
                self.bump();
                let key = self.parse_type()?;
                self.expect(TokenKind::Colon, "`:`")?;
                let value = self.parse_type()?;
                self.expect(TokenKind::BraceClose, "`}`")?;
                Ty::Map { key: Box::new(key), value: Box::new(value) }
            }
            TokenKind::BracketOpen => {
                self.bump();
                let item = self.parse_type()?;
                self.expect(TokenKind::BracketClose, "`]`")?;
                Ty::List(Box::new(item))
            }
            TokenKind::Ident(word) => {
                self.bump();
                self.parse_named_type(word)?
            }
            _ => return self.error("expected a type"),
        };
        if self.eat(&TokenKind::Question) {
            return Ok(Ty::Optional(Box::new(ty)));
        }
        Ok(ty)
    }

    fn parse_named_type(&mut self, word: String) -> Result<Ty, Error> {
        let ty = match word.as_str() {
            "bool" => Ty::Bool,
            "u8" => Ty::U8,
            "u16" => Ty::U16,
            "u32" => Ty::U32,
            "u64" => Ty::U64,
            "i8" => Ty::I8,
            "i16" => Ty::I16,
            "i32" => Ty::I32,
            "i64" => Ty::I64,
            "f32" => Ty::F32,
            "f64" => Ty::F64,
            "uuid" => Ty::Uuid,
            "time" => Ty::Time,
            "bytes" => Ty::Bytes,
            "string" => Ty::Str { max: None },
            "str" => {
                let max = if self.eat(&TokenKind::ParenOpen) {
                    self.expect_ident("max")?;
                    self.expect(TokenKind::Equals, "`=`")?;
                    let max = self.parse_size()?;
                    self.expect(TokenKind::ParenClose, "`)`")?;
                    Some(max)
                } else {
                    None
                };
                Ty::Str { max }
            }
            "vec" => {
                self.expect(TokenKind::AngleOpen, "`<`")?;
                let item = self.parse_type()?;
                self.expect(TokenKind::Comma, "`,`")?;
                self.expect_ident("max")?;
                self.expect(TokenKind::Equals, "`=`")?;
                let max = self.parse_size()?;
                self.expect(TokenKind::AngleClose, "`>`")?;
                Ty::Vec { item: Box::new(item), max: Some(max) }
            }
            _ => {
                let mut name = word;
                while self.eat(&TokenKind::Dot) {
                    name.push('.');
                    name.push_str(&self.expect_any_ident()?);
                }
                let mut args = Vec::new();
                if self.eat(&TokenKind::AngleOpen) {
                    args.push(self.parse_type()?);
                    while self.eat(&TokenKind::Comma) {
                        args.push(self.parse_type()?);
                    }
                    self.expect(TokenKind::AngleClose, "`>`")?;
                }
                Ty::Named { name, args }
            }
        };
        Ok(ty)
    }

    fn parse_default(&mut self) -> Result<DefaultValue, Error> {
        match self.peek().kind.clone() {
            TokenKind::Minus => {
                self.bump();
                let text = self.expect_number()?;
                self.default_number(&format!("-{text}"))
            }
            TokenKind::Number(text) => {
                self.bump();
                self.default_number(&text)
            }
            TokenKind::Str(text) => {
                self.bump();
                Ok(DefaultValue::String(text))
            }
            TokenKind::Ident(word) => {
                self.bump();
                match word.as_str() {
                    "true" => Ok(DefaultValue::Bool(true)),
                    "false" => Ok(DefaultValue::Bool(false)),
                    "default" => Ok(DefaultValue::Default),
                    _ => {
                        let mut path = word;
                        while self.eat(&TokenKind::Dot) {
                            path.push('.');
                            path.push_str(&self.expect_any_ident()?);
                        }
                        Ok(DefaultValue::Enum(path))
                    }
                }
            }
            _ => self.error("expected a default value"),
        }
    }

    fn default_number(&self, text: &str) -> Result<DefaultValue, Error> {
        if text.contains('.') {
            let value = text.parse::<f64>().map_err(|_| Error::at(self.peek().position, format!("invalid float `{text}`")))?;
            return Ok(DefaultValue::Float(value));
        }
        let value = text.parse::<i64>().map_err(|_| Error::at(self.peek().position, format!("invalid integer `{text}`")))?;
        Ok(DefaultValue::Integer(value))
    }

    fn parse_annotations(&mut self) -> Result<Vec<Annotation>, Error> {
        let mut annotations = Vec::new();
        while self.at(&TokenKind::At) {
            self.bump();
            let name = self.expect_any_ident()?;
            let annotation = match name.as_str() {
                "idempotent" => Annotation::Idempotent,
                "deprecated" => {
                    let reason = if self.eat(&TokenKind::ParenOpen) {
                        let reason = self.expect_string()?;
                        self.expect(TokenKind::ParenClose, "`)`")?;
                        Some(reason)
                    } else {
                        None
                    };
                    Annotation::Deprecated { reason }
                }
                "rename_all" => {
                    self.expect(TokenKind::ParenOpen, "`(`")?;
                    let mut rule = self.expect_any_ident()?;
                    while self.eat(&TokenKind::Minus) {
                        rule.push('-');
                        rule.push_str(&self.expect_any_ident()?);
                    }
                    self.expect(TokenKind::ParenClose, "`)`")?;
                    let rule =
                        RenameRule::parse(&rule).ok_or_else(|| Error::at(self.peek().position, format!("unknown rename rule `{rule}`")))?;
                    Annotation::RenameAll { rule }
                }
                "retries" => {
                    self.expect(TokenKind::ParenOpen, "`(`")?;
                    let max_retries = self.expect_u32()?;
                    self.expect(TokenKind::ParenClose, "`)`")?;
                    Annotation::Retries { max_retries }
                }
                "dedup" => {
                    self.expect(TokenKind::ParenOpen, "`(`")?;
                    let field = self.expect_any_ident()?;
                    self.expect(TokenKind::ParenClose, "`)`")?;
                    Annotation::Dedup { field }
                }
                "lease" => {
                    self.expect(TokenKind::ParenOpen, "`(`")?;
                    let lease_ms = self.parse_duration_ms()?;
                    self.expect(TokenKind::ParenClose, "`)`")?;
                    Annotation::Lease { lease_ms }
                }
                other => {
                    return self.error(format!("unknown annotation `@{other}`"));
                }
            };
            annotations.push(annotation);
        }
        Ok(annotations)
    }

    fn parse_dotted_name(&mut self) -> Result<String, Error> {
        let mut name = self.expect_any_ident()?;
        while self.eat(&TokenKind::Dot) {
            name.push('.');
            name.push_str(&self.expect_any_ident()?);
        }
        Ok(name)
    }

    fn parse_size(&mut self) -> Result<u64, Error> {
        let position = self.peek().position;
        let text = self.expect_number()?;
        let (digits, suffix) = split_suffix(&text);
        let value = digits.parse::<u64>().map_err(|_| Error::at(position, format!("invalid size `{text}`")))?;
        let multiplier = match suffix {
            "" | "B" => 1,
            "Ki" | "KiB" => 1024,
            "Mi" | "MiB" => 1024 * 1024,
            "Gi" | "GiB" => 1024 * 1024 * 1024,
            _ => return Err(Error::at(position, format!("unknown size unit in `{text}`"))),
        };
        value.checked_mul(multiplier).ok_or_else(|| Error::at(position, format!("size `{text}` is too large")))
    }

    fn parse_duration_ms(&mut self) -> Result<u64, Error> {
        let position = self.peek().position;
        let text = self.expect_number()?;
        let (digits, suffix) = split_suffix(&text);
        let value = digits.parse::<u64>().map_err(|_| Error::at(position, format!("invalid duration `{text}`")))?;
        let multiplier = match suffix {
            "ms" => 1,
            "s" => 1000,
            "m" => 60 * 1000,
            "h" => 60 * 60 * 1000,
            _ => {
                return Err(Error::at(position, format!("unknown duration unit in `{text}`")));
            }
        };
        value.checked_mul(multiplier).ok_or_else(|| Error::at(position, format!("duration `{text}` is too large")))
    }

    fn take_doc(&mut self) -> Option<String> {
        let mut lines = Vec::new();
        while let TokenKind::Doc(line) = self.peek().kind.clone() {
            self.bump();
            lines.push(line);
        }
        if lines.is_empty() { None } else { Some(lines.join("\n")) }
    }

    fn reject_metadata(&self, member: &str, doc: Option<String>, annotations: &[Annotation]) -> Result<(), Error> {
        if !annotations.is_empty() {
            return self.error(format!("annotations are not allowed on `{member}`"));
        }
        if doc.is_some() {
            return self.error(format!("doc comments are not allowed on `{member}`"));
        }
        Ok(())
    }

    fn peek(&self) -> &Token {
        &self.tokens[self.index]
    }

    fn bump(&mut self) -> Token {
        let token = self.tokens[self.index].clone();
        if !matches!(token.kind, TokenKind::Eof) {
            self.index += 1;
        }
        token
    }

    fn at(&self, kind: &TokenKind) -> bool {
        std::mem::discriminant(&self.peek().kind) == std::mem::discriminant(kind)
    }

    fn eat(&mut self, kind: &TokenKind) -> bool {
        if self.at(kind) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn at_ident(&self, word: &str) -> bool {
        matches!(&self.peek().kind, TokenKind::Ident(found) if found == word)
    }

    fn eat_ident(&mut self, word: &str) -> bool {
        if self.at_ident(word) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn expect_ident(&mut self, word: &str) -> Result<(), Error> {
        if self.eat_ident(word) { Ok(()) } else { self.error(format!("expected `{word}`")) }
    }

    fn expect_any_ident(&mut self) -> Result<String, Error> {
        match self.peek().kind.clone() {
            TokenKind::Ident(word) => {
                self.bump();
                Ok(word)
            }
            _ => self.error("expected an identifier"),
        }
    }

    fn expect_string(&mut self) -> Result<String, Error> {
        match self.peek().kind.clone() {
            TokenKind::Str(text) => {
                self.bump();
                Ok(text)
            }
            _ => self.error("expected a string literal"),
        }
    }

    fn expect_number(&mut self) -> Result<String, Error> {
        match self.peek().kind.clone() {
            TokenKind::Number(text) => {
                self.bump();
                Ok(text)
            }
            _ => self.error("expected a number"),
        }
    }

    fn expect_u16(&mut self) -> Result<u16, Error> {
        let position = self.peek().position;
        let text = self.expect_number()?;
        if !text.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(Error::at(position, format!("expected an integer, found `{text}`")));
        }
        text.parse::<u16>().map_err(|_| Error::at(position, format!("`{text}` does not fit in u16")))
    }

    fn expect_u32(&mut self) -> Result<u32, Error> {
        let position = self.peek().position;
        let text = self.expect_number()?;
        if !text.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(Error::at(position, format!("expected an integer, found `{text}`")));
        }
        text.parse::<u32>().map_err(|_| Error::at(position, format!("`{text}` does not fit in u32")))
    }

    fn expect(&mut self, kind: TokenKind, expected: &str) -> Result<(), Error> {
        if self.eat(&kind) { Ok(()) } else { self.error(format!("expected {expected}")) }
    }

    fn error<T>(&self, message: impl Into<String>) -> Result<T, Error> {
        let token = self.peek();
        let message = message.into();
        let diagnostic = if matches!(token.kind, TokenKind::Eof) {
            Diagnostic::new(Some(token.position), format!("{message}, found end of file"))
        } else {
            Diagnostic::new(Some(token.position), message)
        };
        Err(Error::many(vec![diagnostic]))
    }
}

fn split_suffix(text: &str) -> (&str, &str) {
    let boundary = text.find(|character: char| !character.is_ascii_digit()).unwrap_or(text.len());
    text.split_at(boundary)
}
