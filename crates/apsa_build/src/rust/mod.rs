pub(crate) mod codec;
pub(crate) mod data;
mod service;

use std::path::PathBuf;

use apsa_idl::{Item, Ty};

use crate::error::{BuildError, source_error_at};
use crate::graph::Program;
use crate::naming::rust_ident;
use crate::output::{FileKind, GeneratedFile};
use crate::resolve::Resolved;

pub(crate) struct Renderer<'a> {
    pub program: &'a Program,
    pub module: usize,
    pub depth: usize,
    pub out: String,
    pub indent: usize,
}

impl<'a> Renderer<'a> {
    pub fn new(program: &'a Program, module: usize, depth: usize) -> Self {
        Self { program, module, depth, out: String::new(), indent: 0 }
    }

    pub fn line(&mut self, text: impl AsRef<str>) {
        for _ in 0..self.indent {
            self.out.push_str("    ");
        }
        self.out.push_str(text.as_ref());
        self.out.push('\n');
    }

    pub fn blank(&mut self) {
        self.out.push('\n');
    }

    pub fn open(&mut self, text: impl AsRef<str>) {
        self.line(text);
        self.indent += 1;
    }

    pub fn close(&mut self, text: impl AsRef<str>) {
        self.indent = self.indent.saturating_sub(1);
        self.line(text);
    }

    pub fn finish(self) -> String {
        self.out
    }

    pub fn item_ref(&self, target: usize, name: &str) -> Result<String, BuildError> {
        let ident = rust_ident(name).map_err(|reason| BuildError::InvalidIdentifier(self.error(0, reason)))?;
        if self.depth >= 2 {
            if target == self.module {
                Ok(format!("{}{ident}", super_prefix(self.depth - 1)))
            } else {
                let module = self
                    .program
                    .module(target)
                    .ok_or_else(|| BuildError::InvalidConfig { message: "generated module is missing from the program".to_owned() })?;
                let stem = rust_ident(&module.name).map_err(|reason| BuildError::InvalidIdentifier(self.error(0, reason)))?;
                Ok(format!("{}{stem}::{ident}", super_prefix(self.depth)))
            }
        } else if target == self.module {
            Ok(ident)
        } else {
            let module = self
                .program
                .module(target)
                .ok_or_else(|| BuildError::InvalidConfig { message: "generated module is missing from the program".to_owned() })?;
            let stem = rust_ident(&module.name).map_err(|reason| BuildError::InvalidIdentifier(self.error(0, reason)))?;
            Ok(format!("{}{stem}::{ident}", super_prefix(self.depth)))
        }
    }

    pub fn ty(&self, ty: &Ty, params: &[String]) -> Result<String, BuildError> {
        Ok(match ty {
            Ty::Bool => "bool".to_owned(),
            Ty::U8 => "u8".to_owned(),
            Ty::U16 => "u16".to_owned(),
            Ty::U32 => "u32".to_owned(),
            Ty::U64 => "u64".to_owned(),
            Ty::I8 => "i8".to_owned(),
            Ty::I16 => "i16".to_owned(),
            Ty::I32 => "i32".to_owned(),
            Ty::I64 => "i64".to_owned(),
            Ty::F32 => "f32".to_owned(),
            Ty::F64 => "f64".to_owned(),
            Ty::Uuid => "apsa::Uuid".to_owned(),
            Ty::Time => "apsa::Timestamp".to_owned(),
            Ty::Bytes => "apsa::Bytes".to_owned(),
            Ty::Str { .. } => "::std::string::String".to_owned(),
            Ty::List(item) | Ty::Vec { item, .. } => format!("::std::vec::Vec<{}>", self.ty(item, params)?),
            Ty::Map { key, value } => {
                if !self.is_ordered_key(key, params) {
                    return Err(BuildError::UnsupportedMapKey(source_error_at(
                        self.path(),
                        self.text(),
                        ty.span().map_or(0, |span| span.start),
                        format!("map key `{key}` is not an ordered primitive or enum"),
                    )));
                }
                format!("::std::collections::BTreeMap<{}, {}>", self.ty(key, params)?, self.ty(value, params)?)
            }
            Ty::Optional { inner, .. } => format!("::core::option::Option<{}>", self.ty(inner, params)?),
            Ty::Named { name, args, span } => match self.program.resolve(self.module, name, params) {
                Some(Resolved::Param) => {
                    rust_ident(name).map_err(|reason| BuildError::InvalidIdentifier(self.error(span.start, reason)))?
                }
                Some(Resolved::Item { module, item }) => {
                    let base = self.item_ref(module, item.name())?;
                    if args.is_empty() {
                        base
                    } else {
                        let mut rendered = Vec::new();
                        for arg in args {
                            rendered.push(self.ty(arg, params)?);
                        }
                        format!("{base}<{}>", rendered.join(", "))
                    }
                }
                None => {
                    return Err(BuildError::UnresolvedType(self.error(span.start, format!("`{name}` does not resolve to an item"))));
                }
            },
        })
    }

    fn is_ordered_key(&self, key: &Ty, params: &[String]) -> bool {
        match key {
            Ty::Bool | Ty::U8 | Ty::U16 | Ty::U32 | Ty::U64 | Ty::I8 | Ty::I16 | Ty::I32 | Ty::I64 | Ty::Uuid | Ty::Time => true,
            Ty::Str { .. } => true,
            Ty::Named { name, args, .. } => {
                args.is_empty()
                    && !params.iter().any(|param| param == name)
                    && matches!(self.program.resolve(self.module, name, params), Some(Resolved::Item { item: Item::Enum(_), .. }))
            }
            _ => false,
        }
    }

    pub fn path(&self) -> &std::path::Path {
        self.program.module(self.module).map_or_else(|| std::path::Path::new("?"), |module| module.path.as_path())
    }

    pub fn text(&self) -> &str {
        self.program.module(self.module).map_or("", |module| module.text.as_str())
    }

    pub fn error(&self, offset: usize, message: impl std::fmt::Display) -> crate::error::SourceError {
        source_error_at(self.path(), self.text(), offset, message)
    }
}

pub(crate) fn super_prefix(depth: usize) -> String {
    "super::".repeat(depth)
}

pub(crate) fn module_file(
    program: &Program,
    module: usize,
    crate_path: &str,
    emit_database: bool,
    latest_migration: u64,
) -> Result<GeneratedFile, BuildError> {
    let Some(source) = program.module(module) else {
        return Err(BuildError::InvalidConfig { message: "generated module is missing from the program".to_owned() });
    };
    let mut renderer = Renderer::new(program, module, 1);
    for item in &source.schema.items {
        match item {
            Item::Struct(structure) => data::structure(&mut renderer, structure)?,
            Item::Enum(enumeration) => data::enumeration(&mut renderer, enumeration)?,
            Item::Union(union) => data::union_type(&mut renderer, union)?,
            Item::Service(service) => service::service(&mut renderer, service)?,
            Item::Table(_) | Item::Queue(_) => {}
        }
    }
    if emit_database && program.db_host == Some(module) {
        crate::db::emit(&mut renderer, latest_migration)?;
    }
    let contents = renderer.finish();
    let contents = if crate_path == "apsa" { contents } else { contents.replace("apsa::", &format!("{crate_path}::")) };
    Ok(GeneratedFile { root: PathBuf::new(), path: PathBuf::from(format!("{}.rs", source.name)), contents, kind: FileKind::Rust })
}
