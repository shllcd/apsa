use crate::diagnostic::catalog::Code;
use crate::diagnostic::{Report, Span};
use crate::schema::{
    Annotation, AnnotationKind, Backing, Bucket, DefaultValue, Enum, EnumVariant, Field, Import, Index, IndexKey, Item, Job, Method, Queue,
    Reference, RenameRule, ReservedId, Schema, Service, Struct, Table, Ty, Union, UnionVariant,
};
use crate::syntax::lexer::{Token, TokenKind, run};

pub fn parse(source: &str) -> Result<Schema, Report> {
    Parser { tokens: run(source)?, index: 0, last: Span::EMPTY, doc_span: None }.parse_schema()
}

struct Parser {
    tokens: Vec<Token>,
    index: usize,
    last: Span,
    doc_span: Option<Span>,
}

impl Parser {
    fn parse_schema(&mut self) -> Result<Schema, Report> {
        self.expect_ident("namespace")?;
        let (namespace, namespace_span) = self.parse_dotted_name()?;
        self.expect(TokenKind::Semicolon, "`;`")?;

        let mut imports = Vec::new();
        while self.at_ident("import") {
            self.bump();
            let (path, span) = self.expect_string()?;
            self.expect(TokenKind::Semicolon, "`;`")?;
            imports.push(Import { path, span });
        }

        let mut items = Vec::new();
        while !self.at(&TokenKind::Eof) {
            items.push(self.parse_item()?);
        }

        Ok(Schema { namespace, namespace_span, imports, items })
    }

    fn parse_item(&mut self) -> Result<Item, Report> {
        let doc = self.take_doc();
        let annotations = self.parse_annotations()?;
        let (word, keyword) = self.expect_any_ident()?;
        match word.as_str() {
            "struct" => Ok(Item::Struct(self.parse_struct(doc, annotations, keyword)?)),
            "table" => Ok(Item::Table(self.parse_table(doc, annotations, keyword)?)),
            "enum" => Ok(Item::Enum(self.parse_enum(doc, annotations, keyword)?)),
            "union" => Ok(Item::Union(self.parse_union(doc, annotations, keyword)?)),
            "service" => Ok(Item::Service(self.parse_service(doc, annotations, keyword)?)),
            "queue" => Ok(Item::Queue(self.parse_queue(doc, annotations, keyword)?)),
            _ => Err(self.found(Code::ExpectedItem)),
        }
    }

    fn parse_struct(&mut self, doc: Option<String>, annotations: Vec<Annotation>, keyword: Span) -> Result<Struct, Report> {
        let (name, name_span) = self.expect_any_ident()?;
        let mut type_params = Vec::new();
        if self.eat(&TokenKind::AngleOpen) {
            type_params.push(self.expect_any_ident()?.0);
            while self.eat(&TokenKind::Comma) {
                type_params.push(self.expect_any_ident()?.0);
            }
            self.expect(TokenKind::AngleClose, "`>`")?;
        }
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
                    self.reject_metadata("reserved", self.doc_span, &annotations)?;
                    self.bump();
                    reserved.extend(self.parse_reserved()?);
                }
                _ => return Err(self.found(Code::ExpectedStructMember)),
            }
        }
        Ok(Struct {
            name,
            type_params,
            fields,
            reserved,
            annotations,
            doc,
            span: self.span_from(keyword),
            keyword_span: keyword,
            name_span,
        })
    }

    fn parse_table(&mut self, doc: Option<String>, annotations: Vec<Annotation>, keyword: Span) -> Result<Table, Report> {
        let (name, name_span) = self.expect_any_ident()?;
        self.expect_ident("pk")?;
        self.expect(TokenKind::Equals, "`=`")?;
        let (primary_key, primary_key_span) = self.expect_any_ident()?;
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
                TokenKind::Ident(word) if matches!(word.as_str(), "reserved" | "reference" | "index" | "bucket") => {
                    self.reject_metadata(&word, self.doc_span, &annotations)?;
                    let member = self.bump().span;
                    match word.as_str() {
                        "reserved" => reserved.extend(self.parse_reserved()?),
                        "reference" => references.push(self.parse_reference(member)?),
                        "index" => indexes.push(self.parse_index(member)?),
                        _ => buckets.push(self.parse_bucket(member)?),
                    }
                }
                _ => return Err(self.found(Code::ExpectedTableMember)),
            }
        }

        Ok(Table {
            name,
            primary_key,
            fields,
            reserved,
            references,
            indexes,
            buckets,
            annotations,
            doc,
            span: self.span_from(keyword),
            keyword_span: keyword,
            name_span,
            primary_key_span,
        })
    }

    fn parse_field(&mut self, doc: Option<String>, annotations: Vec<Annotation>) -> Result<Field, Report> {
        let (id, id_span) = self.expect_u16()?;
        self.expect(TokenKind::Colon, "`:`")?;
        let (name, name_span) = self.expect_any_ident()?;
        self.expect(TokenKind::Colon, "`:`")?;
        let ty_start = self.peek().span;
        let ty = self.parse_type()?;
        let ty_span = self.span_from(ty_start);
        let default = if self.eat(&TokenKind::Equals) {
            let default_span = self.peek().span;
            Some((self.parse_default()?, self.span_from(default_span)))
        } else {
            None
        };
        self.expect(TokenKind::Semicolon, "`;`")?;
        Ok(Field {
            id,
            name,
            ty,
            default: default.as_ref().map(|(value, _)| value.clone()),
            annotations,
            doc,
            span: Span::new(id_span.start, self.last.end),
            id_span,
            name_span,
            ty_span,
            default_span: default.map(|(_, span)| span),
        })
    }

    fn parse_reserved(&mut self) -> Result<Vec<ReservedId>, Report> {
        let mut ids = vec![self.reserved_id()?];
        while self.eat(&TokenKind::Comma) {
            ids.push(self.reserved_id()?);
        }
        self.expect(TokenKind::Semicolon, "`;`")?;
        Ok(ids)
    }

    fn reserved_id(&mut self) -> Result<ReservedId, Report> {
        let (value, span) = self.expect_u16()?;
        Ok(ReservedId { value, span })
    }

    fn parse_reference(&mut self, keyword: Span) -> Result<Reference, Report> {
        let (field, field_span) = self.expect_any_ident()?;
        self.expect_ident("to")?;
        let (table, table_span) = self.parse_dotted_name()?;
        self.expect(TokenKind::ParenOpen, "`(`")?;
        let (key, key_span) = self.expect_any_ident()?;
        self.expect(TokenKind::ParenClose, "`)`")?;
        let is_cascade = self.eat_ident("cascade");
        self.expect(TokenKind::Semicolon, "`;`")?;
        Ok(Reference { field, table, key, is_cascade, span: Span::new(keyword.start, self.last.end), field_span, table_span, key_span })
    }

    fn parse_index(&mut self, keyword: Span) -> Result<Index, Report> {
        let (name, name_span) = self.expect_any_ident()?;
        self.expect(TokenKind::ParenOpen, "`(`")?;
        let mut keys = vec![self.parse_index_key()?];
        while self.eat(&TokenKind::Comma) {
            keys.push(self.parse_index_key()?);
        }
        self.expect(TokenKind::ParenClose, "`)`")?;
        let is_unique = self.eat_ident("unique");
        self.expect(TokenKind::Semicolon, "`;`")?;
        Ok(Index { name, keys, is_unique, span: Span::new(keyword.start, self.last.end), name_span })
    }

    fn parse_index_key(&mut self) -> Result<IndexKey, Report> {
        let (field, field_span) = self.expect_any_ident()?;
        let is_multi = if self.eat(&TokenKind::BracketOpen) {
            self.expect(TokenKind::BracketClose, "`]`")?;
            true
        } else {
            false
        };
        Ok(IndexKey { field, is_multi, span: Span::new(field_span.start, self.last.end) })
    }

    fn parse_bucket(&mut self, keyword: Span) -> Result<Bucket, Report> {
        let (name, name_span) = self.expect_any_ident()?;
        self.expect_ident("key")?;
        self.expect(TokenKind::Equals, "`=`")?;
        let (key, key_span) = self.expect_any_ident()?;
        let mut max_span = None;
        let max_bytes = if self.eat_ident("max") {
            self.expect(TokenKind::Equals, "`=`")?;
            let start = self.peek().span;
            let value = self.parse_size()?;
            max_span = Some(self.span_from(start));
            Some(value)
        } else {
            None
        };
        self.expect(TokenKind::Semicolon, "`;`")?;
        Ok(Bucket { name, key, max_bytes, span: Span::new(keyword.start, self.last.end), name_span, key_span, max_span })
    }

    fn parse_enum(&mut self, doc: Option<String>, annotations: Vec<Annotation>, keyword: Span) -> Result<Enum, Report> {
        let (name, name_span) = self.expect_any_ident()?;
        self.expect(TokenKind::Colon, "`:`")?;
        let (backing_word, _) = self.expect_any_ident()?;
        let backing = match backing_word.as_str() {
            "u8" => Backing::U8,
            "u16" => Backing::U16,
            "u32" => Backing::U32,
            _ => return Err(self.found(Code::ExpectedEnumBacking)),
        };
        self.expect(TokenKind::BraceOpen, "`{`")?;

        let mut variants = Vec::new();
        while !self.eat(&TokenKind::BraceClose) {
            let doc = self.take_doc();
            let annotations = self.parse_annotations()?;
            let start = self.peek().span;
            let (variant, name_span) = self.expect_any_ident()?;
            self.expect(TokenKind::Equals, "`=`")?;
            let value_start = self.peek().span;
            let (value, _) = self.expect_u32()?;
            variants.push(EnumVariant {
                name: variant,
                value,
                annotations,
                doc,
                span: Span::new(start.start, self.last.end),
                name_span,
                value_span: self.span_from(value_start),
            });
            if !self.eat(&TokenKind::Comma) {
                self.expect(TokenKind::BraceClose, "`}`")?;
                break;
            }
        }

        Ok(Enum { name, backing, variants, annotations, doc, span: self.span_from(keyword), keyword_span: keyword, name_span })
    }

    fn parse_union(&mut self, doc: Option<String>, annotations: Vec<Annotation>, keyword: Span) -> Result<Union, Report> {
        let (name, name_span) = self.expect_any_ident()?;
        self.expect(TokenKind::BraceOpen, "`{`")?;

        let mut variants = Vec::new();
        while !self.eat(&TokenKind::BraceClose) {
            let doc = self.take_doc();
            let annotations = self.parse_annotations()?;
            let start = self.peek().span;
            let (id, id_span) = self.expect_u16()?;
            self.expect(TokenKind::Colon, "`:`")?;
            let (variant, name_span) = self.expect_any_ident()?;
            self.expect(TokenKind::BraceOpen, "`{`")?;
            let mut fields = Vec::new();
            while !self.eat(&TokenKind::BraceClose) {
                let doc = self.take_doc();
                let annotations = self.parse_annotations()?;
                fields.push(self.parse_field(doc, annotations)?);
            }
            variants.push(UnionVariant {
                id,
                name: variant,
                fields,
                annotations,
                doc,
                span: Span::new(start.start, self.last.end),
                id_span,
                name_span,
            });
            self.eat(&TokenKind::Semicolon);
            self.eat(&TokenKind::Comma);
        }

        Ok(Union { name, variants, annotations, doc, span: self.span_from(keyword), keyword_span: keyword, name_span })
    }

    fn parse_service(&mut self, doc: Option<String>, annotations: Vec<Annotation>, keyword: Span) -> Result<Service, Report> {
        let (name, name_span) = self.expect_any_ident()?;
        self.expect(TokenKind::BraceOpen, "`{`")?;

        let mut methods = Vec::new();
        while !self.eat(&TokenKind::BraceClose) {
            let doc = self.take_doc();
            let annotations = self.parse_annotations()?;
            self.expect_ident("rpc")?;
            let start = self.peek().span;
            let (method, name_span) = self.expect_any_ident()?;
            self.expect(TokenKind::At, "`@`")?;
            let (ordinal, ordinal_span) = self.expect_u16()?;
            self.expect(TokenKind::ParenOpen, "`(`")?;
            let input = self.parse_type()?;
            self.expect(TokenKind::ParenClose, "`)`")?;
            self.expect(TokenKind::Arrow, "`->`")?;
            let output = self.parse_type()?;
            let throws = if self.eat_ident("throws") { Some(self.parse_type()?) } else { None };
            self.expect(TokenKind::Semicolon, "`;`")?;
            methods.push(Method {
                name: method,
                ordinal,
                input,
                output,
                throws,
                annotations,
                doc,
                span: Span::new(start.start, self.last.end),
                name_span,
                ordinal_span,
            });
        }

        Ok(Service { name, methods, annotations, doc, span: self.span_from(keyword), keyword_span: keyword, name_span })
    }

    fn parse_queue(&mut self, doc: Option<String>, annotations: Vec<Annotation>, keyword: Span) -> Result<Queue, Report> {
        let (name, name_span) = self.expect_any_ident()?;
        self.expect(TokenKind::BraceOpen, "`{`")?;

        let mut jobs = Vec::new();
        while !self.eat(&TokenKind::BraceClose) {
            let doc = self.take_doc();
            let annotations = self.parse_annotations()?;
            self.expect_ident("job")?;
            let start = self.peek().span;
            let (job, name_span) = self.expect_any_ident()?;
            self.expect(TokenKind::At, "`@`")?;
            let (ordinal, ordinal_span) = self.expect_u16()?;
            self.expect(TokenKind::BraceOpen, "`{`")?;
            let mut fields = Vec::new();
            while !self.eat(&TokenKind::BraceClose) {
                let doc = self.take_doc();
                let annotations = self.parse_annotations()?;
                fields.push(self.parse_field(doc, annotations)?);
            }
            self.eat(&TokenKind::Semicolon);
            jobs.push(Job {
                name: job,
                ordinal,
                fields,
                annotations,
                doc,
                span: Span::new(start.start, self.last.end),
                name_span,
                ordinal_span,
            });
        }

        Ok(Queue { name, jobs, annotations, doc, span: self.span_from(keyword), keyword_span: keyword, name_span })
    }

    fn parse_type(&mut self) -> Result<Ty, Report> {
        let start = self.peek().span;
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
                self.parse_named_type(word, start)?
            }
            _ => return Err(self.found(Code::ExpectedType)),
        };
        if self.eat(&TokenKind::Question) {
            return Ok(Ty::Optional { inner: Box::new(ty), span: self.span_from(start) });
        }
        Ok(ty)
    }

    fn parse_named_type(&mut self, word: String, start: Span) -> Result<Ty, Report> {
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
            "string" => Ty::Str { max: None, span: Span::new(start.start, self.last.end) },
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
                Ty::Str { max, span: Span::new(start.start, self.last.end) }
            }
            "vec" => {
                self.expect(TokenKind::AngleOpen, "`<`")?;
                let item = self.parse_type()?;
                self.expect(TokenKind::Comma, "`,`")?;
                self.expect_ident("max")?;
                self.expect(TokenKind::Equals, "`=`")?;
                let max = self.parse_size()?;
                self.expect(TokenKind::AngleClose, "`>`")?;
                Ty::Vec { item: Box::new(item), max: Some(max), span: Span::new(start.start, self.last.end) }
            }
            _ => {
                let mut name = word;
                while self.eat(&TokenKind::Dot) {
                    name.push('.');
                    name.push_str(&self.expect_any_ident()?.0);
                }
                let mut args = Vec::new();
                if self.eat(&TokenKind::AngleOpen) {
                    args.push(self.parse_type()?);
                    while self.eat(&TokenKind::Comma) {
                        args.push(self.parse_type()?);
                    }
                    self.expect(TokenKind::AngleClose, "`>`")?;
                }
                Ty::Named { name, args, span: Span::new(start.start, self.last.end) }
            }
        };
        Ok(ty)
    }

    fn parse_default(&mut self) -> Result<DefaultValue, Report> {
        let start = self.peek().span;
        match self.peek().kind.clone() {
            TokenKind::Minus => {
                self.bump();
                let text = self.expect_number()?.0;
                self.default_number(&format!("-{text}"), start)
            }
            TokenKind::Number(text) => {
                self.bump();
                self.default_number(&text, start)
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
                            path.push_str(&self.expect_any_ident()?.0);
                        }
                        Ok(DefaultValue::Enum(path))
                    }
                }
            }
            _ => Err(self.found(Code::ExpectedDefault)),
        }
    }

    fn default_number(&self, text: &str, span: Span) -> Result<DefaultValue, Report> {
        if text.contains('.') {
            let value = text
                .parse::<f64>()
                .map_err(|_| Report::new(Code::InvalidNumber, span).arg("text", text.to_owned()).arg("kind", "float".to_owned()))?;
            return Ok(DefaultValue::Float(value));
        }
        let value = text
            .parse::<i64>()
            .map_err(|_| Report::new(Code::InvalidNumber, span).arg("text", text.to_owned()).arg("kind", "integer".to_owned()))?;
        Ok(DefaultValue::Integer(value))
    }

    fn parse_annotations(&mut self) -> Result<Vec<Annotation>, Report> {
        let mut annotations = Vec::new();
        while self.at(&TokenKind::At) {
            let start = self.bump().span;
            let (name, _) = self.expect_any_ident()?;
            let kind = match name.as_str() {
                "idempotent" => AnnotationKind::Idempotent,
                "deprecated" => {
                    let reason = if self.eat(&TokenKind::ParenOpen) {
                        let reason = self.expect_string()?.0;
                        self.expect(TokenKind::ParenClose, "`)`")?;
                        Some(reason)
                    } else {
                        None
                    };
                    AnnotationKind::Deprecated { reason }
                }
                "rename_all" => {
                    self.expect(TokenKind::ParenOpen, "`(`")?;
                    let mut rule = self.expect_any_ident()?.0;
                    while self.eat(&TokenKind::Minus) {
                        rule.push('-');
                        rule.push_str(&self.expect_any_ident()?.0);
                    }
                    self.expect(TokenKind::ParenClose, "`)`")?;
                    match RenameRule::parse(&rule) {
                        Some(rule) => AnnotationKind::RenameAll { rule },
                        None => return Err(Report::new(Code::UnknownRenameRule, start).arg("rule", rule)),
                    }
                }
                "retries" => {
                    self.expect(TokenKind::ParenOpen, "`(`")?;
                    let max_retries = self.expect_u32()?.0;
                    self.expect(TokenKind::ParenClose, "`)`")?;
                    AnnotationKind::Retries { max_retries }
                }
                "dedup" => {
                    self.expect(TokenKind::ParenOpen, "`(`")?;
                    let field = self.expect_any_ident()?.0;
                    self.expect(TokenKind::ParenClose, "`)`")?;
                    AnnotationKind::Dedup { field }
                }
                "lease" => {
                    self.expect(TokenKind::ParenOpen, "`(`")?;
                    let lease_ms = self.parse_duration_ms()?;
                    self.expect(TokenKind::ParenClose, "`)`")?;
                    AnnotationKind::Lease { lease_ms }
                }
                other => return Err(Report::new(Code::UnknownAnnotation, start).arg("name", other.to_owned())),
            };
            annotations.push(Annotation { kind, span: Span::new(start.start, self.last.end) });
        }
        Ok(annotations)
    }

    fn parse_dotted_name(&mut self) -> Result<(String, Span), Report> {
        let (mut name, first) = self.expect_any_ident()?;
        let mut span = first;
        while self.eat(&TokenKind::Dot) {
            let (segment, segment_span) = self.expect_any_ident()?;
            name.push('.');
            name.push_str(&segment);
            span = span.merge(segment_span);
        }
        Ok((name, span))
    }

    fn parse_size(&mut self) -> Result<u64, Report> {
        let span = self.peek().span;
        let text = self.expect_number()?.0;
        let (digits, suffix) = split_suffix(&text);
        let value = digits.parse::<u64>().map_err(|_| Report::new(Code::InvalidSize, span).arg("text", text.clone()))?;
        let multiplier = match suffix {
            "" | "B" => 1,
            "Ki" | "KiB" => 1024,
            "Mi" | "MiB" => 1024 * 1024,
            "Gi" | "GiB" => 1024 * 1024 * 1024,
            _ => return Err(Report::new(Code::UnknownSizeUnit, span).arg("text", text.clone())),
        };
        value.checked_mul(multiplier).ok_or_else(|| Report::new(Code::SizeTooLarge, span).arg("text", text.clone()))
    }

    fn parse_duration_ms(&mut self) -> Result<u64, Report> {
        let span = self.peek().span;
        let text = self.expect_number()?.0;
        let (digits, suffix) = split_suffix(&text);
        let value = digits.parse::<u64>().map_err(|_| Report::new(Code::InvalidDuration, span).arg("text", text.clone()))?;
        let multiplier = match suffix {
            "ms" => 1,
            "s" => 1000,
            "m" => 60 * 1000,
            "h" => 60 * 60 * 1000,
            _ => return Err(Report::new(Code::UnknownDurationUnit, span).arg("text", text.clone())),
        };
        value.checked_mul(multiplier).ok_or_else(|| Report::new(Code::DurationTooLarge, span).arg("text", text.clone()))
    }

    fn take_doc(&mut self) -> Option<String> {
        let mut lines = Vec::new();
        let mut span = None;
        while let TokenKind::Doc(line) = self.peek().kind.clone() {
            let token = self.bump();
            lines.push(line);
            span = Some(span.map_or(token.span, |span: Span| span.merge(token.span)));
        }
        self.doc_span = span;
        if lines.is_empty() { None } else { Some(lines.join("\n")) }
    }

    fn reject_metadata(&self, member: &str, doc: Option<Span>, annotations: &[Annotation]) -> Result<(), Report> {
        let span = annotations.first().map(|annotation| annotation.span).or(doc);
        match span {
            Some(span) => Err(Report::new(Code::MetadataNotAllowed, span).arg("member", member.to_owned())),
            None => Ok(()),
        }
    }

    fn span_from(&self, start: Span) -> Span {
        Span::new(start.start, self.last.end.max(start.end))
    }

    fn peek(&self) -> &Token {
        &self.tokens[self.index]
    }

    fn bump(&mut self) -> Token {
        let token = self.tokens[self.index].clone();
        if !matches!(token.kind, TokenKind::Eof) {
            self.index += 1;
        }
        if token.span.start != token.span.end {
            self.last = token.span;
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

    fn expect_ident(&mut self, word: &str) -> Result<(), Report> {
        if self.eat_ident(word) { Ok(()) } else { Err(self.found(Code::ExpectedKeyword).arg("keyword", word.to_owned())) }
    }

    fn expect_any_ident(&mut self) -> Result<(String, Span), Report> {
        match self.peek().kind.clone() {
            TokenKind::Ident(word) => {
                let span = self.bump().span;
                Ok((word, span))
            }
            _ => Err(self.found(Code::ExpectedIdentifier)),
        }
    }

    fn expect_string(&mut self) -> Result<(String, Span), Report> {
        match self.peek().kind.clone() {
            TokenKind::Str(text) => {
                let span = self.bump().span;
                Ok((text, span))
            }
            _ => Err(self.found(Code::ExpectedString)),
        }
    }

    fn expect_number(&mut self) -> Result<(String, Span), Report> {
        match self.peek().kind.clone() {
            TokenKind::Number(text) => {
                let span = self.bump().span;
                Ok((text, span))
            }
            _ => Err(self.found(Code::ExpectedNumber)),
        }
    }

    fn expect_u16(&mut self) -> Result<(u16, Span), Report> {
        let (text, span) = self.expect_number()?;
        let digits = self.digits(&text, span)?;
        let value = digits.parse::<u16>().map_err(|_| Report::new(Code::NumberRange, span).arg("text", text.clone()).arg("kind", "u16"))?;
        Ok((value, span))
    }

    fn expect_u32(&mut self) -> Result<(u32, Span), Report> {
        let (text, span) = self.expect_number()?;
        let digits = self.digits(&text, span)?;
        let value = digits.parse::<u32>().map_err(|_| Report::new(Code::NumberRange, span).arg("text", text.clone()).arg("kind", "u32"))?;
        Ok((value, span))
    }

    fn digits<'text>(&self, text: &'text str, span: Span) -> Result<&'text str, Report> {
        if text.bytes().all(|byte| byte.is_ascii_digit()) {
            Ok(text)
        } else {
            Err(Report::new(Code::ExpectedInteger, span).arg("text", text.to_owned()))
        }
    }

    fn expect(&mut self, kind: TokenKind, expected: &str) -> Result<(), Report> {
        if self.eat(&kind) { Ok(()) } else { Err(self.found(Code::ExpectedToken).arg("token", expected.to_owned())) }
    }

    fn found(&self, code: Code) -> Report {
        let token = self.peek();
        let span = if token.span.start == token.span.end && token.span.start > 0 {
            Span::new(token.span.start - 1, token.span.start)
        } else {
            token.span
        };
        Report::new(code, span).arg("found", describe(&token.kind))
    }
}

fn describe(kind: &TokenKind) -> String {
    match kind {
        TokenKind::Ident(word) => format!("`{word}`"),
        TokenKind::Number(text) => format!("`{text}`"),
        TokenKind::Str(_) => "a string literal".to_owned(),
        TokenKind::Doc(_) => "a doc comment".to_owned(),
        TokenKind::BraceOpen => "`{`".to_owned(),
        TokenKind::BraceClose => "`}`".to_owned(),
        TokenKind::ParenOpen => "`(`".to_owned(),
        TokenKind::ParenClose => "`)`".to_owned(),
        TokenKind::BracketOpen => "`[`".to_owned(),
        TokenKind::BracketClose => "`]`".to_owned(),
        TokenKind::AngleOpen => "`<`".to_owned(),
        TokenKind::AngleClose => "`>`".to_owned(),
        TokenKind::Comma => "`,`".to_owned(),
        TokenKind::Semicolon => "`;`".to_owned(),
        TokenKind::Colon => "`:`".to_owned(),
        TokenKind::Equals => "`=`".to_owned(),
        TokenKind::Question => "`?`".to_owned(),
        TokenKind::At => "`@`".to_owned(),
        TokenKind::Dot => "`.`".to_owned(),
        TokenKind::Minus => "`-`".to_owned(),
        TokenKind::Arrow => "`->`".to_owned(),
        TokenKind::Eof => "end of file".to_owned(),
    }
}

fn split_suffix(text: &str) -> (&str, &str) {
    let boundary = text.find(|character: char| !character.is_ascii_digit()).unwrap_or(text.len());
    text.split_at(boundary)
}
