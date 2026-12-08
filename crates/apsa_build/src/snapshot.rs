use std::collections::BTreeMap;

use apsa_idl::Schema;
use serde::{Deserialize, Serialize};

use crate::error::BuildError;
use crate::graph::Program;
use crate::hash::hash_bytes;
use crate::output::ManifestInput;
use crate::source::normalize_relative;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub version: u32,
    pub modules: Vec<SnapshotModule>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SnapshotModule {
    pub path: String,
    pub schema: Schema,
}

impl Snapshot {
    pub const VERSION: u32 = 1;

    #[must_use]
    pub(crate) fn from_program(program: &Program) -> Self {
        let mut modules: Vec<SnapshotModule> = program
            .modules
            .iter()
            .map(|module| SnapshotModule {
                path: normalize_relative(&module.relative).display().to_string().replace('\\', "/"),
                schema: module.schema.clone(),
            })
            .collect();
        modules.sort_by(|left, right| left.path.cmp(&right.path));
        Self { version: Self::VERSION, modules }
    }

    pub fn parse(text: &str) -> Result<Self, BuildError> {
        let snapshot: Self = serde_json::from_str(text)
            .map_err(|error| BuildError::StaleManifest { path: std::path::PathBuf::from("snapshot"), message: error.to_string() })?;
        if snapshot.version != Self::VERSION {
            return Err(BuildError::StaleManifest {
                path: std::path::PathBuf::from("snapshot"),
                message: format!("snapshot version {} is not supported", snapshot.version),
            });
        }
        Ok(snapshot)
    }

    pub fn to_json(&self) -> Result<String, BuildError> {
        serde_json::to_string_pretty(self)
            .map_err(|error| BuildError::OutputWrite { path: std::path::PathBuf::from("snapshot"), message: error.to_string() })
    }

    #[must_use]
    pub fn by_path(&self) -> BTreeMap<&str, &Schema> {
        self.modules.iter().map(|module| (module.path.as_str(), &module.schema)).collect()
    }
}

pub(crate) fn manifest_inputs(program: &Program) -> Vec<ManifestInput> {
    program.modules.iter().map(|module| ManifestInput { path: module.display.clone(), hash: hash_bytes(module.text.as_bytes()) }).collect()
}
