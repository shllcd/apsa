use std::path::{Path, PathBuf};

use apsa_build::{Compiler, Config, Snapshot};

use crate::error::{CliError, Result};
use crate::schema;

pub fn make(name: &str, paths: &[PathBuf], migrations: &Path, db_host: Option<&str>) -> Result<bool> {
    if name.is_empty() || !name.chars().all(|character| character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_') {
        return Err(CliError::MigrationName(name.to_owned()));
    }
    std::fs::create_dir_all(migrations)?;
    let existing = entries(migrations)?;
    let version = existing.last().map_or(1, |entry| entry.version.saturating_add(1));
    let previous = match std::fs::read_to_string(migrations.join(".ir.json")) {
        Ok(text) => Snapshot::parse(&text)?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Snapshot { version: Snapshot::VERSION, modules: Vec::new() },
        Err(error) => return Err(error.into()),
    };
    let output = schema::scratch_dir();
    let config = Config { next_migration_version: version, ..schema::config(paths, &output, db_host) };
    let compiler = Compiler::new(config)?;
    let (plan, skeleton) = compiler.plan_migration(&previous, name)?;
    if plan.is_empty() {
        return Err(CliError::Message("schema is unchanged; no migration was written".to_owned()));
    }
    let path = migrations.join(format!("{version:04}_{name}.rs"));
    std::fs::write(&path, skeleton.contents)?;
    let snapshot = compiler.schema_snapshot()?.to_json()?;
    std::fs::write(migrations.join(".ir.json"), snapshot)?;
    std::fs::write(migrations.join("mod.rs"), render_mod(migrations)?)?;
    emit(&path);
    Ok(true)
}

pub fn restore(snapshot: &Path, store: &Path) -> Result<bool> {
    apsa::db::verify(snapshot)?;
    std::fs::rename(snapshot, store)?;
    Ok(true)
}

struct Entry {
    version: u64,
    file: String,
    module: String,
    type_name: String,
}

fn entries(dir: &Path) -> Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        let Some(file) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !file.ends_with(".rs") || file == "mod.rs" {
            continue;
        }
        let Some((digits, rest)) = file.strip_suffix(".rs").and_then(|stem| stem.split_once('_')) else {
            continue;
        };
        let Ok(version) = digits.parse::<u64>() else {
            continue;
        };
        entries.push(Entry { version, file: file.to_owned(), module: format!("m{version:04}"), type_name: pascal_case(rest) });
    }
    entries.sort_by_key(|entry| entry.version);
    for pair in entries.windows(2) {
        if let [left, right] = pair
            && left.version == right.version
        {
            return Err(CliError::DuplicateMigration(left.version));
        }
    }
    Ok(entries)
}

fn render_mod(dir: &Path) -> Result<String> {
    let entries = entries(dir)?;
    let mut out = String::new();
    for entry in &entries {
        out.push_str(&format!("#[path = \"{}\"]\nmod {};\n\n", entry.file, entry.module));
    }
    out.push_str("pub fn migrator() -> apsa::db::Migrator {\n    apsa::db::Migrator::new(vec![\n");
    for entry in &entries {
        out.push_str(&format!("        Box::new({}::{}) as Box<dyn apsa::db::Migration>,\n", entry.module, entry.type_name));
    }
    out.push_str("    ])\n}\n");
    Ok(out)
}

fn pascal_case(name: &str) -> String {
    let mut out = String::new();
    for part in name.split(|character: char| !character.is_ascii_alphanumeric()) {
        let mut characters = part.chars();
        if let Some(first) = characters.next() {
            out.push(first.to_ascii_uppercase());
            out.extend(characters);
        }
    }
    out
}

#[expect(clippy::print_stdout, reason = "the written migration path belongs on stdout")]
fn emit(path: &Path) {
    println!("{}", path.display());
}
