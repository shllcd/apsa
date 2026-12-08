use std::path::{Path, PathBuf};

use apsa_idl::RenameRule;

use crate::error::BuildError;
use crate::hash::hash_bytes;

pub const CRATE_PATH: &str = "apsa";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub schema_roots: Vec<PathBuf>,
    pub schema_files: Vec<PathBuf>,
    pub out_dir: PathBuf,
    pub ts_dir: Option<PathBuf>,
    pub ir_snapshot: Option<PathBuf>,
    pub migrations_dir: Option<PathBuf>,
    pub db_host: Option<String>,
    pub crate_path: String,
    pub compat_snapshot: Option<PathBuf>,
    pub is_compat_strict: bool,
    pub ts_rename: Option<RenameRule>,
    pub emit_rust: bool,
    pub emit_database: bool,
    pub emit_typescript: bool,
    pub next_migration_version: u64,
}

impl Config {
    #[must_use]
    pub fn new(out_dir: impl Into<PathBuf>) -> Self {
        Self {
            schema_roots: Vec::new(),
            schema_files: Vec::new(),
            out_dir: out_dir.into(),
            ts_dir: None,
            ir_snapshot: None,
            migrations_dir: None,
            db_host: None,
            crate_path: CRATE_PATH.to_owned(),
            compat_snapshot: None,
            is_compat_strict: false,
            ts_rename: None,
            emit_rust: true,
            emit_database: true,
            emit_typescript: false,
            next_migration_version: 1,
        }
    }

    pub fn from_environment() -> Result<Self, BuildError> {
        let out_dir = std::env::var_os("OUT_DIR").map(PathBuf::from).ok_or_else(|| BuildError::InvalidConfig {
            message: "OUT_DIR is not set; construct Config explicitly outside a build script".to_owned(),
        })?;
        let manifest_dir = std::env::var_os("CARGO_MANIFEST_DIR")
            .map(PathBuf::from)
            .ok_or_else(|| BuildError::InvalidConfig { message: "CARGO_MANIFEST_DIR is not set".to_owned() })?;
        let mut config = Self::new(out_dir.join("apsa"));
        let schema_dir = manifest_dir.join("schema");
        if schema_dir.is_dir() {
            config.schema_roots.push(schema_dir);
        }
        Ok(config)
    }

    #[must_use]
    pub fn with_schema_root(mut self, root: impl Into<PathBuf>) -> Self {
        self.schema_roots.push(root.into());
        self
    }

    #[must_use]
    pub fn with_schema_file(mut self, file: impl Into<PathBuf>) -> Self {
        self.schema_files.push(file.into());
        self
    }

    #[must_use]
    pub fn with_ts_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.ts_dir = Some(dir.into());
        self.emit_typescript = true;
        self
    }

    #[must_use]
    pub fn with_snapshot(mut self, path: impl Into<PathBuf>) -> Self {
        self.ir_snapshot = Some(path.into());
        self
    }

    #[must_use]
    pub fn with_migrations_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.migrations_dir = Some(dir.into());
        self
    }

    #[must_use]
    pub fn with_db_host(mut self, name: impl Into<String>) -> Self {
        self.db_host = Some(name.into());
        self
    }

    #[must_use]
    pub fn with_crate_path(mut self, path: impl Into<String>) -> Self {
        self.crate_path = path.into();
        self
    }

    #[must_use]
    pub fn manifest_path(&self) -> PathBuf {
        self.out_dir.join("manifest.json")
    }

    #[must_use]
    pub fn index_path(&self) -> PathBuf {
        self.out_dir.join("index.json")
    }

    #[must_use]
    pub fn config_hash(&self) -> String {
        let mut parts = vec![
            format!("crate={}", self.crate_path),
            format!("rust={}", self.emit_rust),
            format!("db={}", self.emit_database),
            format!("ts={}", self.emit_typescript),
            format!("db_host={}", self.db_host.as_deref().unwrap_or_default()),
            format!("ts_rename={}", self.ts_rename.map(RenameRule::as_str).unwrap_or_default()),
        ];
        for root in &self.schema_roots {
            parts.push(format!("root={}", root.display()));
        }
        for file in &self.schema_files {
            parts.push(format!("file={}", file.display()));
        }
        hash_bytes(parts.join("\n").as_bytes())
    }

    pub(crate) fn validate(&self) -> Result<(), BuildError> {
        if self.schema_roots.is_empty() && self.schema_files.is_empty() {
            return Err(BuildError::InvalidConfig { message: "no schema roots or schema files configured".to_owned() });
        }
        if self.emit_typescript && self.ts_dir.is_none() {
            return Err(BuildError::InvalidConfig { message: "TypeScript output is enabled without a TypeScript directory".to_owned() });
        }
        if !self.crate_path.is_empty() && !self.crate_path.split("::").all(is_path_segment) {
            return Err(BuildError::InvalidConfig { message: format!("crate path `{}` is not a Rust path", self.crate_path) });
        }
        Ok(())
    }
}

fn is_path_segment(segment: &str) -> bool {
    let mut characters = segment.chars();
    characters.next().is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && characters.all(|character| character.is_ascii_alphanumeric() || character == '_')
}

pub(crate) fn display_path(path: &Path) -> String {
    path.display().to_string().replace('\\', "/")
}
