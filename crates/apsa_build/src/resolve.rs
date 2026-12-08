use std::collections::BTreeSet;

use apsa_idl::{DefaultValue, Field, Item, Ty};

use crate::config::Config;
use crate::error::{BuildError, source_error_at};
use crate::graph::{Module, Program};
use crate::naming::{is_reserved_item, rust_ident, snake_case, upper_snake};

#[derive(Clone, Copy)]
pub(crate) enum Layer {
    Rpc,
    Database,
}

pub(crate) enum Resolved<'a> {
    Param,
    Item { module: usize, item: &'a Item },
}

impl Program {
    pub fn module(&self, index: usize) -> Option<&Module> {
        self.modules.get(index)
    }

    pub fn resolve<'a>(&'a self, module: usize, name: &str, params: &[String]) -> Option<Resolved<'a>> {
        if let Some((alias, item_name)) = name.split_once('.') {
            let module = self.modules.get(module)?;
            let target = *module.imports.get(alias)?;
            let item = self.modules.get(target)?.schema.item(item_name)?;
            Some(Resolved::Item { module: target, item })
        } else if params.iter().any(|param| param == name) {
            Some(Resolved::Param)
        } else {
            let item = self.modules.get(module)?.schema.item(name)?;
            Some(Resolved::Item { module, item })
        }
    }
}

pub(crate) fn resolve(mut program: Program, config: &Config) -> Result<Program, BuildError> {
    let mut errors = Vec::new();

    for index in 0..program.modules.len() {
        check_naming(&program, index, &mut errors);
    }
    for index in 0..program.modules.len() {
        let module = program.modules.get(index);
        if let Some(module) = module {
            for item in &module.schema.items {
                validate_item(&program, index, item, &mut errors);
            }
        }
    }
    for index in 0..program.modules.len() {
        let module = program.modules.get(index);
        if let Some(module) = module {
            for item in &module.schema.items {
                check_boundary(&program, index, item, &mut errors);
            }
        }
    }

    let db_modules: Vec<usize> = program
        .modules
        .iter()
        .enumerate()
        .filter(|(_, module)| module.schema.items.iter().any(|item| matches!(item, Item::Table(_) | Item::Queue(_))))
        .map(|(index, _)| index)
        .collect();
    program.db_host = match config.db_host.as_deref() {
        Some(name) => match program.modules.iter().position(|module| module.name == name) {
            Some(index) if db_modules.contains(&index) => Some(index),
            Some(index) => {
                let module = program.modules.get(index);
                if let Some(module) = module {
                    errors.push(BuildError::InvalidConfig { message: format!("db_host `{}` declares no tables or queues", module.name) });
                }
                None
            }
            None => {
                errors.push(BuildError::InvalidConfig { message: format!("db_host `{name}` is not a compiled schema module") });
                None
            }
        },
        None => match db_modules.as_slice() {
            [] => None,
            [index] => Some(*index),
            many => {
                let names: Vec<&str> =
                    many.iter().filter_map(|index| program.modules.get(*index).map(|module| module.name.as_str())).collect();
                errors.push(BuildError::InvalidConfig {
                    message: format!("several schema modules declare tables or queues ({}); set db_host explicitly", names.join(", ")),
                });
                None
            }
        },
    };

    if let Some(host) = program.db_host {
        check_database_names(&program, host, &mut errors);
    }

    if errors.is_empty() { Ok(program) } else { Err(BuildError::multiple(errors)) }
}

fn check_naming(program: &Program, index: usize, errors: &mut Vec<BuildError>) {
    let Some(module) = program.modules.get(index) else {
        return;
    };
    let mut item_names: BTreeSet<&str> = BTreeSet::new();
    for item in &module.schema.items {
        let name = item.name();
        if rust_ident(name).is_err() || is_reserved_item(name) {
            errors.push(BuildError::InvalidIdentifier(source_error_at(
                &module.path,
                &module.text,
                item.name_span().start,
                format!("`{name}` is reserved or cannot be generated as a Rust identifier"),
            )));
        }
        if !item_names.insert(name) {
            continue;
        }
        match item {
            Item::Struct(structure) => {
                for param in &structure.type_params {
                    if let Err(reason) = rust_ident(param) {
                        errors.push(BuildError::InvalidIdentifier(source_error_at(
                            &module.path,
                            &module.text,
                            structure.name_span.start,
                            reason,
                        )));
                    }
                }
                for field in &structure.fields {
                    check_field_name(module, field, errors);
                }
            }
            Item::Table(table) => {
                for field in &table.fields {
                    check_field_name(module, field, errors);
                }
            }
            Item::Union(union) => {
                for variant in &union.variants {
                    if variant.name == "Unknown" {
                        errors.push(BuildError::InvalidIdentifier(source_error_at(
                            &module.path,
                            &module.text,
                            variant.name_span.start,
                            format!("union `{name}` declares a variant named `Unknown`, which is reserved for forward compatibility"),
                        )));
                    }
                    for field in &variant.fields {
                        check_field_name(module, field, errors);
                    }
                }
            }
            Item::Enum(enumeration) => {
                for variant in &enumeration.variants {
                    if variant.name == "Unknown" {
                        errors.push(BuildError::InvalidIdentifier(source_error_at(
                            &module.path,
                            &module.text,
                            variant.name_span.start,
                            format!("enum `{name}` declares a variant named `Unknown`, which is reserved for forward compatibility"),
                        )));
                    }
                }
            }
            Item::Service(service) => {
                let constant = format!("{}_SERVICE", upper_snake(name));
                if module.schema.items.iter().any(|other| other.name() == constant) {
                    errors.push(BuildError::InvalidIdentifier(source_error_at(
                        &module.path,
                        &module.text,
                        service.name_span.start,
                        format!("service `{name}` generates constant `{constant}`, which collides with a schema item"),
                    )));
                }
                let mut lowered: BTreeSet<String> = BTreeSet::new();
                for method in &service.methods {
                    if let Err(reason) = rust_ident(&snake_case(&method.name)) {
                        errors.push(BuildError::InvalidIdentifier(source_error_at(
                            &module.path,
                            &module.text,
                            method.name_span.start,
                            reason,
                        )));
                    }
                    if !lowered.insert(snake_case(&method.name)) {
                        errors.push(BuildError::InvalidIdentifier(source_error_at(
                            &module.path,
                            &module.text,
                            method.name_span.start,
                            format!("method `{}` collides with another method after lowering to snake case", method.name),
                        )));
                    }
                }
            }
            Item::Queue(queue) => {
                for job in &queue.jobs {
                    for field in &job.fields {
                        check_field_name(module, field, errors);
                    }
                }
            }
        }
    }
}

fn check_field_name(module: &Module, field: &Field, errors: &mut Vec<BuildError>) {
    if let Err(reason) = rust_ident(&field.name) {
        errors.push(BuildError::InvalidIdentifier(source_error_at(&module.path, &module.text, field.name_span.start, reason)));
    }
}

fn validate_item(program: &Program, index: usize, item: &Item, errors: &mut Vec<BuildError>) {
    let Some(module) = program.modules.get(index) else {
        return;
    };
    match item {
        Item::Struct(structure) => {
            for field in &structure.fields {
                validate_type(program, index, &module.path, &module.text, &field.ty, &structure.type_params, errors);
                validate_default(program, index, module, field, &structure.type_params, errors);
            }
        }
        Item::Table(table) => {
            for field in &table.fields {
                validate_type(program, index, &module.path, &module.text, &field.ty, &[], errors);
                validate_default(program, index, module, field, &[], errors);
            }
        }
        Item::Union(union) => {
            for variant in &union.variants {
                for field in &variant.fields {
                    validate_type(program, index, &module.path, &module.text, &field.ty, &[], errors);
                    validate_default(program, index, module, field, &[], errors);
                }
            }
        }
        Item::Service(service) => {
            for method in &service.methods {
                validate_type(program, index, &module.path, &module.text, &method.input, &[], errors);
                validate_type(program, index, &module.path, &module.text, &method.output, &[], errors);
                if let Some(throws) = &method.throws {
                    validate_type(program, index, &module.path, &module.text, throws, &[], errors);
                    let is_union = matches!(resolve_ty(program, index, throws, &[]), Some(Resolved::Item { item: Item::Union(_), .. }));
                    if !is_union {
                        errors.push(BuildError::UnresolvedType(source_error_at(
                            &module.path,
                            &module.text,
                            throws.span().map_or(method.span.start, |span| span.start),
                            format!("`throws {throws}` must name a union"),
                        )));
                    }
                }
            }
        }
        Item::Queue(queue) => {
            for job in &queue.jobs {
                for field in &job.fields {
                    validate_type(program, index, &module.path, &module.text, &field.ty, &[], errors);
                    validate_default(program, index, module, field, &[], errors);
                }
            }
        }
        Item::Enum(_) => {}
    }
}

fn resolve_ty<'a>(program: &'a Program, index: usize, ty: &Ty, params: &[String]) -> Option<Resolved<'a>> {
    match ty {
        Ty::Named { name, .. } => program.resolve(index, name, params),
        _ => None,
    }
}

fn validate_type(
    program: &Program,
    index: usize,
    path: &std::path::Path,
    text: &str,
    ty: &Ty,
    params: &[String],
    errors: &mut Vec<BuildError>,
) {
    match ty {
        Ty::Named { name, args, .. } => match program.resolve(index, name, params) {
            None => errors.push(BuildError::UnresolvedType(source_error_at(
                path,
                text,
                ty.span().map_or(0, |span| span.start),
                format!("`{name}` does not name an item of this file or an imported module"),
            ))),
            Some(Resolved::Param) if !args.is_empty() => errors.push(BuildError::UnresolvedType(source_error_at(
                path,
                text,
                ty.span().map_or(0, |span| span.start),
                format!("type parameter `{name}` cannot take type arguments"),
            ))),
            Some(Resolved::Item { item, .. }) => {
                let expected = match item {
                    Item::Struct(structure) => structure.type_params.len(),
                    _ => 0,
                };
                if expected != args.len() {
                    errors.push(BuildError::UnresolvedType(source_error_at(
                        path,
                        text,
                        ty.span().map_or(0, |span| span.start),
                        format!("`{name}` expects {expected} type arguments but {} were given", args.len()),
                    )));
                }
            }
            Some(Resolved::Param) => {}
        },
        Ty::Optional { inner, .. } | Ty::List(inner) => validate_type(program, index, path, text, inner, params, errors),
        Ty::Vec { item, .. } => validate_type(program, index, path, text, item, params, errors),
        Ty::Map { key, value } => {
            if !is_ordered_key(program, index, key, params) {
                errors.push(BuildError::UnsupportedMapKey(source_error_at(
                    path,
                    text,
                    ty.span().map_or(0, |span| span.start),
                    format!("map key `{key}` is not an ordered primitive or enum"),
                )));
            }
            validate_type(program, index, path, text, key, params, errors);
            validate_type(program, index, path, text, value, params, errors);
        }
        _ => {}
    }
}

fn is_ordered_key(program: &Program, index: usize, key: &Ty, params: &[String]) -> bool {
    match key {
        Ty::Bool | Ty::U8 | Ty::U16 | Ty::U32 | Ty::U64 | Ty::I8 | Ty::I16 | Ty::I32 | Ty::I64 | Ty::Uuid | Ty::Time => true,
        Ty::Str { .. } => true,
        Ty::Named { name, args, .. } => match program.resolve(index, name, params) {
            Some(Resolved::Item { item: Item::Enum(_), .. }) => args.is_empty(),
            Some(Resolved::Param) => false,
            _ => false,
        },
        _ => false,
    }
}

fn validate_default(program: &Program, index: usize, module: &Module, field: &Field, params: &[String], errors: &mut Vec<BuildError>) {
    let Some(DefaultValue::Enum(path)) = &field.default else {
        return;
    };
    let Some((enumeration, variant)) = path.rsplit_once('.') else {
        errors.push(BuildError::UnsupportedLayout(source_error_at(
            &module.path,
            &module.text,
            field.default_span.map_or(field.span.start, |span| span.start),
            format!("default `{path}` does not name an enum variant"),
        )));
        return;
    };
    let valid = match program.resolve(index, enumeration, params) {
        Some(Resolved::Item { item: Item::Enum(enumeration), .. }) => {
            enumeration.variants.iter().any(|candidate| candidate.name == variant)
        }
        _ => false,
    };
    if !valid {
        errors.push(BuildError::UnsupportedLayout(source_error_at(
            &module.path,
            &module.text,
            field.default_span.map_or(field.span.start, |span| span.start),
            format!("default `{path}` does not name an enum variant"),
        )));
    }
}

fn check_boundary(program: &Program, index: usize, item: &Item, errors: &mut Vec<BuildError>) {
    let Some(module) = program.modules.get(index) else {
        return;
    };
    match item {
        Item::Service(service) => {
            for method in &service.methods {
                let mut seen = BTreeSet::new();
                walk(program, index, &method.input, &[], Layer::Rpc, method.span.start, module, &mut seen, errors);
                walk(program, index, &method.output, &[], Layer::Rpc, method.span.start, module, &mut seen, errors);
                if let Some(throws) = &method.throws {
                    walk(program, index, throws, &[], Layer::Rpc, method.span.start, module, &mut seen, errors);
                }
            }
        }
        Item::Table(table) => {
            let mut seen = BTreeSet::new();
            for field in &table.fields {
                walk(program, index, &field.ty, &[], Layer::Database, field.ty_span.start, module, &mut seen, errors);
            }
        }
        Item::Queue(queue) => {
            let mut seen = BTreeSet::new();
            for job in &queue.jobs {
                for field in &job.fields {
                    walk(program, index, &field.ty, &[], Layer::Database, field.ty_span.start, module, &mut seen, errors);
                }
            }
        }
        Item::Struct(_) | Item::Enum(_) | Item::Union(_) => {}
    }
}

#[expect(clippy::too_many_arguments, reason = "the walk carries the resolution context through recursive calls")]
fn walk(
    program: &Program,
    index: usize,
    ty: &Ty,
    params: &[String],
    layer: Layer,
    offset: usize,
    module: &Module,
    seen: &mut BTreeSet<(usize, String)>,
    errors: &mut Vec<BuildError>,
) {
    match ty {
        Ty::Named { name, args, .. } => {
            for arg in args {
                walk(program, index, arg, params, layer, offset, module, seen, errors);
            }
            let Some(Resolved::Item { module: target, item }) = program.resolve(index, name, params) else {
                return;
            };
            let key = (target, item.name().to_owned());
            if !seen.insert(key) {
                return;
            }
            match (layer, item) {
                (Layer::Rpc, Item::Table(_)) => errors.push(BuildError::UnsupportedLayout(source_error_at(
                    &module.path,
                    &module.text,
                    offset,
                    format!("table `{name}` is database-only and cannot be reached from a service"),
                ))),
                (Layer::Rpc, Item::Queue(_)) => errors.push(BuildError::UnsupportedLayout(source_error_at(
                    &module.path,
                    &module.text,
                    offset,
                    format!("queue `{name}` is database-only and cannot be reached from a service"),
                ))),
                (Layer::Database, Item::Union(_)) => errors.push(BuildError::UnsupportedLayout(source_error_at(
                    &module.path,
                    &module.text,
                    offset,
                    format!("union `{name}` is RPC-only and cannot be stored in a table or queue"),
                ))),
                (Layer::Database, Item::Struct(structure)) => {
                    if !structure.type_params.is_empty() {
                        errors.push(BuildError::UnsupportedLayout(source_error_at(
                            &module.path,
                            &module.text,
                            offset,
                            format!("generic struct `{name}` cannot be stored in a table or queue"),
                        )));
                    }
                    for field in &structure.fields {
                        walk(program, target, &field.ty, &structure.type_params, layer, offset, module, seen, errors);
                    }
                }
                (_, Item::Struct(structure)) => {
                    for field in &structure.fields {
                        walk(program, target, &field.ty, &structure.type_params, layer, offset, module, seen, errors);
                    }
                }
                (_, Item::Union(union)) => {
                    for variant in &union.variants {
                        for field in &variant.fields {
                            walk(program, target, &field.ty, &[], layer, offset, module, seen, errors);
                        }
                    }
                }
                _ => {}
            }
        }
        Ty::Optional { inner, .. } | Ty::List(inner) => walk(program, index, inner, params, layer, offset, module, seen, errors),
        Ty::Vec { item, .. } => walk(program, index, item, params, layer, offset, module, seen, errors),
        Ty::Map { key, value } => {
            walk(program, index, key, params, layer, offset, module, seen, errors);
            walk(program, index, value, params, layer, offset, module, seen, errors);
        }
        _ => {}
    }
}

fn check_database_names(program: &Program, host: usize, errors: &mut Vec<BuildError>) {
    let Some(module) = program.modules.get(host) else {
        return;
    };
    let mut names: BTreeSet<String> = ["open".to_owned(), "open_with".to_owned(), "migrator".to_owned()].into_iter().collect();
    for item in &module.schema.items {
        match item {
            Item::Table(table) => {
                let name = snake_case(&table.name);
                if !names.insert(name.clone()) {
                    errors.push(BuildError::InvalidIdentifier(source_error_at(
                        &module.path,
                        &module.text,
                        table.name_span.start,
                        format!("table `{}` generates module `db::{name}`, which collides with another generated name", table.name),
                    )));
                }
            }
            Item::Queue(queue) => {
                let name = snake_case(&queue.name);
                if !names.insert(name.clone()) {
                    errors.push(BuildError::InvalidIdentifier(source_error_at(
                        &module.path,
                        &module.text,
                        queue.name_span.start,
                        format!("queue `{}` generates module `db::{name}`, which collides with another generated name", queue.name),
                    )));
                }
            }
            _ => {}
        }
    }
}
