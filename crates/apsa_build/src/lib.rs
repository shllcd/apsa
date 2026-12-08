mod compat;
mod compiler;
mod config;
mod db;
mod error;
mod graph;
mod hash;
mod migrations;
mod naming;
mod output;
mod parse;
mod report;
mod resolve;
mod rust;
mod snapshot;
mod source;
#[cfg(feature = "ts")]
mod ts;

pub use compat::{CompatChange, CompatReport, ModuleCompat};
pub use compiler::{Compiler, GenerationPlan};
pub use config::Config;
pub use error::{BuildError, SourceError};
pub use migrations::{MigrationPlan, MigrationSkeleton, Step};
pub use output::{FileKind, GeneratedFile, ManifestFile, ManifestInput, OutputManifest};
pub use report::{BuildReport, GeneratedSummary};
pub use snapshot::{Snapshot, SnapshotModule};
