use std::ops::Bound;

use crate::error::{Error, Result};
use crate::internal::Scan;
use crate::internal::{index_table, rows_table};
use crate::key::scope_hash;
use crate::store::Reader;
use crate::store::raw::ReaderExt;
use crate::table::{Table, decode_row};

const FORMAT: u8 = 1;

pub use std::ops::ControlFlow;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CursorToken {
    raw: String,
    scope: u64,
    reverse: bool,
    key: Vec<u8>,
}

impl CursorToken {
    pub fn parse(raw: &str) -> Result<Self> {
        let bytes = decode_base64(raw).ok_or_else(|| Error::InvalidInput { reason: "cursor token is not valid base64url".to_owned() })?;
        if bytes.len() < 10 || bytes[0] != FORMAT {
            return Err(Error::InvalidInput { reason: "cursor token has an unknown format".to_owned() });
        }
        let scope =
            u64::from_be_bytes(bytes[1..9].try_into().map_err(|_| Error::InvalidInput { reason: "cursor token scope".to_owned() })?);
        let reverse = match bytes[9] {
            0 => false,
            1 => true,
            _ => return Err(Error::InvalidInput { reason: "cursor token direction is invalid".to_owned() }),
        };
        let key = bytes.get(10..).unwrap_or(&[]).to_vec();
        Ok(Self { raw: raw.to_owned(), scope, reverse, key })
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.raw
    }

    fn encode(scope: u64, reverse: bool, key: &[u8]) -> Self {
        let mut bytes = Vec::with_capacity(10 + key.len());
        bytes.push(FORMAT);
        bytes.extend_from_slice(&scope.to_be_bytes());
        bytes.push(u8::from(reverse));
        bytes.extend_from_slice(key);
        let raw = encode_base64(&bytes);
        Self { raw, scope, reverse, key: key.to_vec() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CursorKind {
    Rows,
    Index { prefix_len: usize },
}

pub struct Page<R> {
    pub items: Vec<R>,
    pub next: Option<CursorToken>,
}

pub struct Cursor<'a, R> {
    source: &'a dyn ReaderExt,
    scan_table: String,
    rows_table: String,
    kind: CursorKind,
    remaining: Vec<crate::layout::LayoutKind>,
    scope: u64,
    reverse: bool,
    prefix: Option<Vec<u8>>,
    after: Option<Vec<u8>>,
    scan: Option<Scan<'a>>,
    exhausted: bool,
    token_error: bool,
    _marker: std::marker::PhantomData<fn() -> R>,
}

impl<'a, R: Table> Cursor<'a, R> {
    pub(crate) fn rows(reader: &'a impl Reader, table: &'static str) -> Result<Self> {
        let source: &'a dyn ReaderExt = reader;
        Ok(Self {
            source,
            scan_table: rows_table(table),
            rows_table: rows_table(table),
            kind: CursorKind::Rows,
            remaining: Vec::new(),
            scope: scope_hash([table, "rows"]),
            reverse: false,
            prefix: None,
            after: None,
            scan: None,
            exhausted: false,
            token_error: false,
            _marker: std::marker::PhantomData,
        })
    }

    pub(crate) fn index(
        reader: &'a impl Reader,
        table: &'static str,
        index_position: u32,
        prefix: Vec<u8>,
        remaining: Vec<crate::layout::LayoutKind>,
    ) -> Result<Self> {
        let source: &'a dyn ReaderExt = reader;
        let descriptor = R::DESCRIPTOR;
        let index = descriptor.indexes.get(index_position as usize);
        let scope = match index {
            Some(index) => scope_hash([table, index.name]),
            None => scope_hash([table, "index"]),
        };
        let prefix_len = prefix.len();
        Ok(Self {
            source,
            scan_table: index_table(table, index.map_or("missing", |index| index.name)),
            rows_table: rows_table(table),
            kind: CursorKind::Index { prefix_len },
            remaining,
            scope,
            reverse: false,
            prefix: Some(prefix),
            after: None,
            scan: None,
            exhausted: false,
            token_error: false,
            _marker: std::marker::PhantomData,
        })
    }

    #[must_use]
    pub fn after(mut self, token: &CursorToken) -> Self {
        if token.scope != self.scope || token.reverse != self.reverse {
            self.token_error = true;
            return self;
        }
        self.after = Some(token.key.clone());
        self.scan = None;
        self
    }

    #[must_use]
    pub fn reverse(mut self) -> Self {
        self.reverse = !self.reverse;
        self.scan = None;
        self.after = None;
        self
    }

    pub fn page(mut self, limit: usize) -> Result<Page<R>> {
        if limit == 0 {
            return Err(Error::InvalidInput { reason: "page limit must be greater than zero".to_owned() });
        }
        let mut items = Vec::new();
        let mut last_key = None;
        while items.len() < limit {
            match self.next_item()? {
                Some((key, item)) => {
                    last_key = Some(key);
                    items.push(item);
                }
                None => return Ok(Page { items, next: None }),
            }
        }
        let next = match self.next_key()? {
            Some(_) => last_key.map(|key| CursorToken::encode(self.scope, self.reverse, &key)),
            None => None,
        };
        Ok(Page { items, next })
    }

    pub fn collect(mut self, limit: usize) -> Result<Vec<R>> {
        if limit == 0 {
            return Err(Error::InvalidInput { reason: "collect limit must be greater than zero".to_owned() });
        }
        let mut items = Vec::new();
        while items.len() < limit {
            match self.next_item()? {
                Some((_key, item)) => items.push(item),
                None => break,
            }
        }
        Ok(items)
    }

    pub fn for_each(mut self, mut run: impl FnMut(R) -> Result<ControlFlow<()>>) -> Result<()> {
        while let Some((_key, item)) = self.next_item()? {
            if matches!(run(item)?, ControlFlow::Break(())) {
                break;
            }
        }
        Ok(())
    }

    fn next_key(&mut self) -> Result<Option<Vec<u8>>> {
        if self.scan.is_none() {
            self.build()?;
        }
        loop {
            let Some(scan) = self.scan.as_mut() else {
                return Ok(None);
            };
            let item = match scan.next() {
                Some(item) => item?,
                None => return Ok(None),
            };
            let key = item.0;
            if !self.in_scope(&key) {
                self.exhausted = true;
                return Ok(None);
            }
            if self.skip(&key) {
                continue;
            }
            return Ok(Some(key));
        }
    }

    fn next_item(&mut self) -> Result<Option<(Vec<u8>, R)>> {
        if self.token_error {
            return Err(Error::InvalidInput { reason: "cursor token belongs to another cursor scope".to_owned() });
        }
        if self.exhausted {
            return Ok(None);
        }
        if self.scan.is_none() {
            self.build()?;
        }
        loop {
            let Some(scan) = self.scan.as_mut() else {
                return Ok(None);
            };
            let Some(item) = scan.next() else {
                return Ok(None);
            };
            let (key, value) = item?;
            if !self.in_scope(&key) {
                self.exhausted = true;
                return Ok(None);
            }
            if self.skip(&key) {
                continue;
            }
            self.after = None;
            let row_bytes = match self.kind {
                CursorKind::Rows => value,
                CursorKind::Index { prefix_len } => {
                    let suffix = key.get(prefix_len..).ok_or_else(|| {
                        Error::Storage(crate::error::StorageError::Corruption { reason: "index key is shorter than its prefix".to_owned() })
                    })?;
                    let mut cursor = crate::key::Slice::new(suffix);
                    for kind in &self.remaining {
                        crate::key::skip_key_part(kind, &mut cursor)?;
                    }
                    let primary = cursor.remaining();
                    match self.source.lookup_bytes(&self.rows_table, primary)? {
                        Some(bytes) => bytes,
                        None => continue,
                    }
                }
            };
            let row = decode_row::<R>(&row_bytes)?;
            return Ok(Some((key, row)));
        }
    }

    fn build(&mut self) -> Result<()> {
        let mut lower = Bound::Unbounded;
        let mut upper = Bound::Unbounded;
        if let Some(prefix) = &self.prefix {
            lower = Bound::Included(prefix.clone());
            upper = match prefix_end(prefix) {
                Some(end) => Bound::Excluded(end),
                None => Bound::Unbounded,
            };
        }
        if let Some(after) = &self.after {
            if self.reverse {
                upper = Bound::Excluded(after.clone());
            } else {
                lower = Bound::Excluded(after.clone());
            }
        }
        let scan = self.source.scan_bytes(&self.scan_table, lower, upper, self.reverse)?;
        self.scan = Some(scan);
        Ok(())
    }

    fn in_scope(&self, key: &[u8]) -> bool {
        match &self.prefix {
            Some(prefix) => key.starts_with(prefix),
            None => true,
        }
    }

    fn skip(&self, key: &[u8]) -> bool {
        match &self.after {
            Some(after) => {
                if self.reverse {
                    key >= after.as_slice()
                } else {
                    key <= after.as_slice()
                }
            }
            None => false,
        }
    }
}

fn prefix_end(prefix: &[u8]) -> Option<Vec<u8>> {
    let mut end = prefix.to_vec();
    while let Some(last) = end.last_mut() {
        if *last == 0xFF {
            end.pop();
        } else {
            *last += 1;
            return Some(end);
        }
    }
    None
}

fn encode_base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = chunk.get(1).copied().map(u32::from);
        let b2 = chunk.get(2).copied().map(u32::from);
        let triple = (b0 << 16) | (b1.unwrap_or(0) << 8) | b2.unwrap_or(0);
        out.push(ALPHABET[((triple >> 18) & 0x3F) as usize] as char);
        out.push(ALPHABET[((triple >> 12) & 0x3F) as usize] as char);
        match b1 {
            Some(_) => out.push(ALPHABET[((triple >> 6) & 0x3F) as usize] as char),
            None => out.push('='),
        }
        match b2 {
            Some(_) => out.push(ALPHABET[(triple & 0x3F) as usize] as char),
            None => out.push('='),
        }
    }
    out
}

fn decode_base64(raw: &str) -> Option<Vec<u8>> {
    let mut values = Vec::with_capacity(raw.len());
    for byte in raw.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            b'=' => continue,
            _ => return None,
        };
        values.push(value);
    }
    let mut out = Vec::with_capacity(values.len() * 3 / 4);
    for chunk in values.chunks(4) {
        let mut triple = 0u32;
        for (index, value) in chunk.iter().enumerate() {
            triple |= u32::from(*value) << (18 - index * 6);
        }
        out.push((triple >> 16) as u8);
        if chunk.len() > 2 {
            out.push((triple >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(triple as u8);
        }
    }
    Some(out)
}
