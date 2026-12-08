use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::display_path;
use crate::error::BuildError;
use crate::hash::hash_bytes;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileKind {
    Rust,
    TypeScript,
    Snapshot,
    Migration,
    Index,
}

#[derive(Clone, Debug)]
pub struct GeneratedFile {
    pub root: PathBuf,
    pub path: PathBuf,
    pub contents: String,
    pub kind: FileKind,
}

impl GeneratedFile {
    #[must_use]
    pub fn absolute_path(&self) -> PathBuf {
        self.root.join(&self.path)
    }

    #[must_use]
    pub fn hash(&self) -> String {
        hash_bytes(self.contents.as_bytes())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputManifest {
    pub version: u32,
    pub config_hash: String,
    pub inputs: Vec<ManifestInput>,
    pub files: Vec<ManifestFile>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestInput {
    pub path: String,
    pub hash: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestFile {
    pub root: String,
    pub path: String,
    pub kind: FileKind,
    pub hash: String,
}

impl OutputManifest {
    pub const VERSION: u32 = 1;

    pub fn build(config_hash: String, inputs: Vec<ManifestInput>, files: &[GeneratedFile]) -> Self {
        let mut manifest = Self { version: Self::VERSION, config_hash, inputs, files: Vec::new() };
        for file in files {
            manifest.files.push(ManifestFile {
                root: file.root.display().to_string(),
                path: display_path(&file.path),
                kind: file.kind,
                hash: file.hash(),
            });
        }
        manifest.files.sort_by(|left, right| (&left.root, &left.path).cmp(&(&right.root, &right.path)));
        manifest.inputs.sort_by(|left, right| left.path.cmp(&right.path));
        manifest
    }

    fn read(path: &Path) -> Result<Option<Self>, BuildError> {
        match fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text)
                .map(Some)
                .map_err(|error| BuildError::StaleManifest { path: path.to_path_buf(), message: error.to_string() }),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(BuildError::OutputWrite { path: path.to_path_buf(), message: error.to_string() }),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct WriteOutcome {
    pub written: Vec<PathBuf>,
    pub skipped: Vec<PathBuf>,
    pub removed: Vec<PathBuf>,
}

pub(crate) fn write(files: &[GeneratedFile], manifest_path: &Path, manifest: &OutputManifest) -> Result<WriteOutcome, BuildError> {
    let previous = OutputManifest::read(manifest_path)?;
    let mut outcome = WriteOutcome::default();
    let mut wrote_any = false;

    for (index, file) in files.iter().enumerate() {
        let path = file.absolute_path();
        if fs::read_to_string(&path).is_ok_and(|existing| existing == file.contents) {
            outcome.skipped.push(path);
            continue;
        }
        write_atomic(&path, file.contents.as_bytes(), index)?;
        outcome.written.push(path);
        wrote_any = true;
    }

    if let Some(previous) = previous {
        let current: Vec<(String, String)> = files.iter().map(|file| (file.root.display().to_string(), display_path(&file.path))).collect();
        for stale in &previous.files {
            if current.iter().any(|(root, path)| root == &stale.root && path == &stale.path) {
                continue;
            }
            let path = Path::new(&stale.root).join(&stale.path);
            match fs::remove_file(&path) {
                Ok(()) => {
                    outcome.removed.push(path);
                    wrote_any = true;
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(BuildError::OutputWrite { path, message: error.to_string() }),
            }
        }
    }

    let serialized = serde_json::to_vec_pretty(manifest)
        .map_err(|error| BuildError::OutputWrite { path: manifest_path.to_path_buf(), message: error.to_string() })?;
    let is_manifest_stale = fs::read(manifest_path).map_or(true, |existing| existing != serialized);
    if wrote_any || is_manifest_stale {
        write_atomic(manifest_path, &serialized, files.len())?;
        outcome.written.push(manifest_path.to_path_buf());
    }

    Ok(outcome)
}

pub(crate) fn write_single(path: &Path, contents: &[u8]) -> Result<(), BuildError> {
    write_atomic(path, contents, 0)
}

fn write_atomic(path: &Path, contents: &[u8], index: usize) -> Result<(), BuildError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| BuildError::OutputWrite { path: parent.to_path_buf(), message: error.to_string() })?;
    }
    let mut temp_name = path.file_name().map_or_else(|| std::ffi::OsString::from("apsa"), std::ffi::OsString::from);
    temp_name.push(format!(".{}.{index}.tmp", std::process::id()));
    let temp = path.with_file_name(temp_name);
    let result = (|| {
        let mut file =
            fs::File::create(&temp).map_err(|error| BuildError::OutputWrite { path: temp.clone(), message: error.to_string() })?;
        file.write_all(contents).map_err(|error| BuildError::OutputWrite { path: temp.clone(), message: error.to_string() })?;
        file.sync_all().map_err(|error| BuildError::OutputWrite { path: temp.clone(), message: error.to_string() })?;
        drop(file);
        fs::rename(&temp, path).map_err(|error| BuildError::OutputWrite { path: path.to_path_buf(), message: error.to_string() })
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}
