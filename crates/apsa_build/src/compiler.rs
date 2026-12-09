use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use serde::Serialize;

use crate::compat::{CompatReport, strict_error};
use crate::config::{Config, display_path};
use crate::error::BuildError;
use crate::graph::{self, Program};
use crate::migrations::{self, MigrationPlan, MigrationSkeleton};
use crate::output::{FileKind, GeneratedFile, OutputManifest};
use crate::parse;
use crate::report::{BuildReport, GeneratedSummary};
use crate::resolve;
use crate::snapshot::{Snapshot, manifest_inputs};
use crate::source;

#[derive(Clone, Debug, Serialize)]
pub struct GenerationPlan {
    pub modules: Vec<String>,
    pub db_host: Option<String>,
    pub files: Vec<String>,
}

pub struct Compiler {
    config: Config,
}

struct Loaded {
    program: Program,
    warnings: Vec<String>,
}

impl Compiler {
    pub fn new(config: Config) -> Result<Self, BuildError> {
        config.validate()?;
        Ok(Self { config })
    }

    #[must_use]
    pub fn config(&self) -> &Config {
        &self.config
    }

    fn load(&self) -> Result<Loaded, BuildError> {
        let sources = source::discover(&self.config)?;
        let parsed = parse::parse(sources)?;
        let program = graph::build(parsed.files)?;
        let program = resolve::resolve(program, &self.config)?;
        Ok(Loaded { program, warnings: parsed.warnings })
    }

    pub fn plan(&self) -> Result<GenerationPlan, BuildError> {
        let loaded = self.load()?;
        let mut files = Vec::new();
        for module in &loaded.program.modules {
            if self.config.emit_rust {
                files.push(format!("{}.rs", module.name));
            }
            if self.config.emit_typescript {
                files.push(format!("{}.ts", module.name));
            }
        }
        if self.config.emit_rust {
            files.push("index.json".to_owned());
        }
        if self.config.emit_typescript {
            files.push("runtime.ts".to_owned());
        }
        files.sort();
        Ok(GenerationPlan {
            modules: loaded.program.modules.iter().map(|module| module.name.clone()).collect(),
            db_host: loaded.program.db_host.and_then(|index| loaded.program.module(index)).map(|module| module.name.clone()),
            files,
        })
    }

    pub fn check(&self) -> Result<BuildReport, BuildError> {
        let loaded = self.load()?;
        let compat = self.compat_report(&loaded.program)?;
        Ok(self.report(&loaded, Vec::new(), compat))
    }

    pub fn generate(&self) -> Result<BuildReport, BuildError> {
        let loaded = self.load()?;
        let compat = self.compat_report(&loaded.program)?;
        if self.config.is_compat_strict
            && let Some(report) = &compat
            && report.is_breaking
        {
            return Err(strict_error(report));
        }
        let files = self.emit(&loaded.program)?;
        let manifest = OutputManifest::build(self.config.config_hash(), manifest_inputs(&loaded.program), &files);
        crate::output::write(&files, &self.config.manifest_path(), &manifest)?;
        Ok(self.report(&loaded, files, compat))
    }

    pub fn schema_snapshot(&self) -> Result<Snapshot, BuildError> {
        let loaded = self.load()?;
        Ok(Snapshot::from_program(&loaded.program))
    }

    pub fn write_ir_snapshot(&self) -> Result<PathBuf, BuildError> {
        let path = self
            .config
            .ir_snapshot
            .clone()
            .ok_or_else(|| BuildError::InvalidConfig { message: "ir_snapshot is not configured".to_owned() })?;
        let snapshot = self.schema_snapshot()?;
        let text = snapshot.to_json()?;
        crate::output::write_single(&path, text.as_bytes())?;
        Ok(path)
    }

    pub fn read_snapshot(path: &std::path::Path) -> Result<Snapshot, BuildError> {
        let text = fs::read_to_string(path)
            .map_err(|error| BuildError::UnreadableInput { path: path.to_path_buf(), message: error.to_string() })?;
        Snapshot::parse(&text)
    }

    pub fn plan_migration(&self, previous: &Snapshot, name: &str) -> Result<(MigrationPlan, MigrationSkeleton), BuildError> {
        let current = self.schema_snapshot()?;
        let plan = migrations::plan(previous, &current, self.config.next_migration_version);
        let skeleton = plan.render(name)?;
        Ok((plan, skeleton))
    }

    pub fn check_compat_with(&self, previous: &Snapshot) -> Result<CompatReport, BuildError> {
        let loaded = self.load()?;
        let current = loaded
            .program
            .modules
            .iter()
            .map(|module| (display_path(&module.relative), &module.schema))
            .collect::<BTreeMap<String, &apsa_idl::Schema>>();
        Ok(crate::compat::check(previous, current))
    }

    fn compat_report(&self, program: &Program) -> Result<Option<CompatReport>, BuildError> {
        let Some(path) = &self.config.compat_snapshot else {
            return Ok(None);
        };
        let previous = Self::read_snapshot(path)?;
        let current = program
            .modules
            .iter()
            .map(|module| (display_path(&module.relative), &module.schema))
            .collect::<BTreeMap<String, &apsa_idl::Schema>>();
        Ok(Some(crate::compat::check(&previous, current)))
    }

    fn emit(&self, program: &Program) -> Result<Vec<GeneratedFile>, BuildError> {
        let mut files = Vec::new();
        if self.config.emit_rust {
            for index in 0..program.modules.len() {
                let mut file = crate::rust::module_file(
                    program,
                    index,
                    &self.config.crate_path,
                    self.config.emit_database,
                    self.config.next_migration_version.saturating_sub(1),
                )?;
                file.root = self.config.out_dir.clone();
                files.push(file);
            }
            files.push(self.index_file(program));
        }
        if self.config.emit_typescript {
            files.extend(self.emit_typescript(program)?);
        }
        Ok(files)
    }

    fn index_file(&self, program: &Program) -> GeneratedFile {
        #[derive(Serialize)]
        struct IndexModule<'a> {
            name: &'a str,
            file: String,
            namespace: &'a str,
        }
        #[derive(Serialize)]
        struct Index<'a> {
            version: u32,
            modules: Vec<IndexModule<'a>>,
        }
        let index = Index {
            version: 1,
            modules: program
                .modules
                .iter()
                .map(|module| IndexModule { name: &module.name, file: format!("{}.rs", module.name), namespace: &module.schema.namespace })
                .collect(),
        };
        let contents = serde_json::to_string_pretty(&index).unwrap_or_default();
        GeneratedFile { root: self.config.out_dir.clone(), path: PathBuf::from("index.json"), contents, kind: FileKind::Index }
    }

    fn report(&self, loaded: &Loaded, files: Vec<GeneratedFile>, compat: Option<CompatReport>) -> BuildReport {
        let mut generated: Vec<GeneratedSummary> = files
            .iter()
            .map(|file| GeneratedSummary { path: display_path(&file.absolute_path()), kind: file.kind, hash: file.hash() })
            .collect();
        generated.sort_by(|left, right| left.path.cmp(&right.path));

        let mut watched: Vec<String> = loaded.program.modules.iter().map(|module| display_path(&module.path)).collect();
        watched.extend(self.config.schema_roots.iter().map(|root| display_path(root)));
        watched.push(display_path(&self.config.manifest_path()));
        if let Some(snapshot) = &self.config.compat_snapshot {
            watched.push(display_path(snapshot));
        }
        if let Some(ts_dir) = &self.config.ts_dir {
            watched.push(display_path(ts_dir));
        }
        watched.sort();
        watched.dedup();

        BuildReport {
            generated,
            watched,
            warnings: loaded.warnings.clone(),
            db_host: loaded.program.db_host.and_then(|index| loaded.program.module(index)).map(|module| module.name.clone()),
            manifest: display_path(&self.config.manifest_path()),
            compat,
        }
    }
}

impl Compiler {
    #[cfg(feature = "ts")]
    fn emit_typescript(&self, program: &Program) -> Result<Vec<GeneratedFile>, BuildError> {
        crate::ts::emit(program, &self.config)
    }

    #[cfg(not(feature = "ts"))]
    fn emit_typescript(&self, _program: &Program) -> Result<Vec<GeneratedFile>, BuildError> {
        Err(BuildError::FeatureDisabled { feature: "ts" })
    }
}
