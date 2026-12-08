use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::config::{Config, display_path};
use crate::error::{BuildError, SourceError};

#[derive(Clone, Debug)]
pub(crate) struct SourceFile {
    pub path: PathBuf,
    pub relative: PathBuf,
    pub text: String,
}

impl SourceFile {
    pub fn display(&self) -> String {
        display_path(&self.relative)
    }
}

pub(crate) fn discover(config: &Config) -> Result<Vec<SourceFile>, BuildError> {
    let mut candidates: Vec<(PathBuf, PathBuf)> = Vec::new();
    let roots = canonical_roots(&config.schema_roots)?;

    for root in &roots {
        walk(root, root, &mut candidates)?;
    }

    for file in &config.schema_files {
        let path =
            fs::canonicalize(file).map_err(|error| BuildError::UnreadableInput { path: file.clone(), message: error.to_string() })?;
        let root = match roots.iter().find(|root| path.starts_with(root)) {
            Some(root) => root.clone(),
            None if roots.is_empty() => path.parent().map_or_else(|| PathBuf::from("."), Path::to_path_buf),
            None => {
                return Err(BuildError::UnreadableInput {
                    path: file.clone(),
                    message: "schema file is outside every configured schema root".to_owned(),
                });
            }
        };
        candidates.push((path, root));
    }

    candidates.sort_by(|left, right| left.0.cmp(&right.0));

    let mut seen: BTreeSet<PathBuf> = BTreeSet::new();
    let mut relative_seen: BTreeSet<PathBuf> = BTreeSet::new();
    let mut sources = Vec::new();
    let mut errors = Vec::new();

    for (path, root) in candidates {
        if !seen.insert(path.clone()) {
            errors.push(BuildError::DuplicateModule(SourceError::new(
                &path,
                format!("{}: schema file is listed more than once", display_path(&path)),
            )));
            continue;
        }
        let relative = path.strip_prefix(&root).map_or_else(|_| path.clone(), Path::to_path_buf);
        if !relative_seen.insert(relative.clone()) {
            errors.push(BuildError::DuplicateModule(SourceError::new(
                &path,
                format!("{}: two schema files share the relative path `{}`", display_path(&path), display_path(&relative)),
            )));
            continue;
        }
        match fs::read_to_string(&path) {
            Ok(text) => sources.push(SourceFile { path, relative, text }),
            Err(error) => errors.push(BuildError::UnreadableInput { path, message: error.to_string() }),
        }
    }

    if errors.is_empty() { Ok(sources) } else { Err(BuildError::multiple(errors)) }
}

fn canonical_roots(roots: &[PathBuf]) -> Result<Vec<PathBuf>, BuildError> {
    let mut canonical = Vec::new();
    for root in roots {
        let path =
            fs::canonicalize(root).map_err(|error| BuildError::UnreadableInput { path: root.clone(), message: error.to_string() })?;
        canonical.push(path);
    }
    canonical.sort();
    canonical.dedup();
    Ok(canonical)
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<(PathBuf, PathBuf)>) -> Result<(), BuildError> {
    let entries = fs::read_dir(dir).map_err(|error| BuildError::UnreadableInput { path: dir.to_path_buf(), message: error.to_string() })?;
    let mut paths = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| BuildError::UnreadableInput { path: dir.to_path_buf(), message: error.to_string() })?;
        paths.push(entry.path());
    }
    paths.sort();
    for path in paths {
        if path.is_dir() {
            let canonical =
                fs::canonicalize(&path).map_err(|error| BuildError::UnreadableInput { path: path.clone(), message: error.to_string() })?;
            if !canonical.starts_with(root) {
                return Err(BuildError::InvalidConfig {
                    message: format!("schema directory `{}` escapes its schema root", display_path(&canonical)),
                });
            }
            walk(root, &canonical, out)?;
        } else if path.extension().is_some_and(|extension| extension == "apsa") {
            let canonical =
                fs::canonicalize(&path).map_err(|error| BuildError::UnreadableInput { path: path.clone(), message: error.to_string() })?;
            if !canonical.starts_with(root) {
                return Err(BuildError::InvalidConfig {
                    message: format!("schema file `{}` escapes its schema root", display_path(&canonical)),
                });
            }
            out.push((canonical, root.to_path_buf()));
        }
    }
    Ok(())
}

pub(crate) fn normalize_relative(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => normalized.push(part),
            Component::ParentDir => {
                normalized.pop();
            }
            _ => {}
        }
    }
    normalized
}
