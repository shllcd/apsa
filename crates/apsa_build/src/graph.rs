use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use apsa_idl::{DefaultValue, Field, Item, Schema, Ty};

use crate::error::{BuildError, SourceError, source_error_at};
use crate::parse::ParsedFile;
use crate::source::normalize_relative;

#[derive(Clone, Debug)]
pub(crate) struct Module {
    pub name: String,
    pub relative: PathBuf,
    pub display: String,
    pub path: PathBuf,
    pub text: String,
    pub schema: Schema,
    pub imports: BTreeMap<String, usize>,
}

#[derive(Clone, Debug)]
pub(crate) struct Program {
    pub modules: Vec<Module>,
    pub db_host: Option<usize>,
}

pub(crate) fn build(files: Vec<ParsedFile>) -> Result<Program, BuildError> {
    let mut modules: Vec<Module> = files
        .into_iter()
        .filter_map(|file| {
            let stem = file.source.relative.file_stem()?.to_str()?.to_owned();
            Some(Module {
                name: stem,
                display: file.source.display(),
                relative: file.source.relative,
                path: file.source.path,
                text: file.source.text,
                schema: file.schema,
                imports: BTreeMap::new(),
            })
        })
        .collect();
    modules.sort_by(|left, right| left.relative.cmp(&right.relative));

    let mut errors = Vec::new();

    for module in &modules {
        if name_error(&module.name).is_some() {
            errors.push(BuildError::InvalidIdentifier(source_error_at(
                &module.path,
                &module.text,
                0,
                format!("`{}` is not a valid unescaped Rust module name", module.name),
            )));
        }
    }

    let mut by_name: BTreeMap<&str, usize> = BTreeMap::new();
    for (index, module) in modules.iter().enumerate() {
        if let Some(first) = by_name.get(module.name.as_str()) {
            let first_path = modules.get(*first).map_or(Path::new("?"), |module| module.relative.as_path());
            errors.push(BuildError::DuplicateModule(SourceError::new(
                &module.path,
                format!("module `{}` is produced by both `{}` and `{}`", module.name, first_path.display(), module.relative.display()),
            )));
        } else {
            by_name.insert(module.name.as_str(), index);
        }
    }

    let by_relative: BTreeMap<PathBuf, usize> =
        modules.iter().enumerate().map(|(index, module)| (module.relative.clone(), index)).collect();

    for index in 0..modules.len() {
        let (imports, module_errors) = resolve_imports(index, &modules, &by_relative);
        errors.extend(module_errors);
        if let Some(module) = modules.get_mut(index) {
            module.imports = imports;
        }
    }

    if errors.is_empty() { Ok(Program { modules, db_host: None }) } else { Err(BuildError::multiple(errors)) }
}

fn resolve_imports(index: usize, modules: &[Module], by_relative: &BTreeMap<PathBuf, usize>) -> (BTreeMap<String, usize>, Vec<BuildError>) {
    let mut errors = Vec::new();
    let mut imports: BTreeMap<String, usize> = BTreeMap::new();
    let Some(module) = modules.get(index) else {
        return (imports, errors);
    };
    let base = module.relative.parent().map_or_else(PathBuf::new, Path::to_path_buf);

    for import in &module.schema.imports {
        let target = normalize_relative(&base.join(&import.path));
        let Some(target_index) = by_relative.get(&target).copied() else {
            errors.push(BuildError::UnresolvedImport(source_error_at(
                &module.path,
                &module.text,
                import.span.start,
                format!("import `{}` does not name a schema file in the compilation", import.path),
            )));
            continue;
        };
        let Some(target_module) = modules.get(target_index) else {
            continue;
        };
        if target_index == index {
            errors.push(BuildError::UnresolvedImport(source_error_at(
                &module.path,
                &module.text,
                import.span.start,
                format!("import `{}` names the importing file", import.path),
            )));
            continue;
        }
        if imports.insert(target_module.name.clone(), target_index).is_some() {
            errors.push(BuildError::UnresolvedImport(source_error_at(
                &module.path,
                &module.text,
                import.span.start,
                format!("import `{}` duplicates the alias `{}`", import.path, target_module.name),
            )));
        }
    }

    let used = used_aliases(&module.schema);
    for (alias, target) in &imports {
        if !used.contains(alias) {
            let target_module = modules.get(*target);
            let path = target_module.map_or_else(String::new, |module| module.display.clone());
            let span = module
                .schema
                .imports
                .iter()
                .find(|_import| {
                    target_module
                        .and_then(|module| module.relative.file_stem())
                        .and_then(|stem| stem.to_str())
                        .is_some_and(|stem| stem == alias)
                })
                .map_or(0, |import| import.span.start);
            errors.push(BuildError::UnresolvedImport(source_error_at(
                &module.path,
                &module.text,
                span,
                format!("import of `{path}` is never used; remove the stale import"),
            )));
        }
    }

    (imports, errors)
}

pub(crate) fn used_aliases(schema: &Schema) -> BTreeSet<String> {
    let mut used = BTreeSet::new();
    for item in &schema.items {
        match item {
            Item::Struct(structure) => collect_fields(&structure.fields, &mut used),
            Item::Table(table) => {
                collect_fields(&table.fields, &mut used);
                for reference in &table.references {
                    collect_qualified(&reference.table, &mut used);
                }
            }
            Item::Union(union) => {
                for variant in &union.variants {
                    collect_fields(&variant.fields, &mut used);
                }
            }
            Item::Service(service) => {
                for method in &service.methods {
                    collect_ty(&method.input, &mut used);
                    collect_ty(&method.output, &mut used);
                    if let Some(throws) = &method.throws {
                        collect_ty(throws, &mut used);
                    }
                }
            }
            Item::Queue(queue) => {
                for job in &queue.jobs {
                    collect_fields(&job.fields, &mut used);
                }
            }
            Item::Enum(_) => {}
        }
    }
    used
}

fn collect_fields(fields: &[Field], used: &mut BTreeSet<String>) {
    for field in fields {
        collect_ty(&field.ty, used);
        if let Some(DefaultValue::Enum(path)) = &field.default {
            collect_qualified(path, used);
        }
    }
}

fn collect_ty(ty: &Ty, used: &mut BTreeSet<String>) {
    match ty {
        Ty::Named { name, args, .. } => {
            collect_qualified(name, used);
            for arg in args {
                collect_ty(arg, used);
            }
        }
        Ty::Optional { inner, .. } | Ty::List(inner) => collect_ty(inner, used),
        Ty::Vec { item, .. } => collect_ty(item, used),
        Ty::Map { key, value } => {
            collect_ty(key, used);
            collect_ty(value, used);
        }
        _ => {}
    }
}

fn collect_qualified(name: &str, used: &mut BTreeSet<String>) {
    if let Some((alias, _)) = name.split_once('.') {
        used.insert(alias.to_owned());
    }
}

fn name_error(name: &str) -> Option<()> {
    (!crate::naming::is_plain_ident(name)).then_some(())
}
