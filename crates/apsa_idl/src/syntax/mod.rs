pub(crate) mod lexer;
mod parser;

pub(crate) use parser::parse;

pub const KEYWORDS: &[&str] = &[
    "namespace",
    "import",
    "struct",
    "table",
    "pk",
    "enum",
    "union",
    "service",
    "queue",
    "reserved",
    "reference",
    "to",
    "cascade",
    "index",
    "unique",
    "bucket",
    "key",
    "max",
    "rpc",
    "job",
    "throws",
    "default",
    "true",
    "false",
];

pub const PRIMITIVES: &[&str] =
    &["bool", "u8", "u16", "u32", "u64", "i8", "i16", "i32", "i64", "f32", "f64", "string", "str", "bytes", "uuid", "time", "vec"];

pub fn is_keyword(word: &str) -> bool {
    KEYWORDS.contains(&word)
}

pub fn is_primitive(word: &str) -> bool {
    PRIMITIVES.contains(&word)
}
