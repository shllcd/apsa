use std::fmt;
use std::path::PathBuf;

use thiserror::Error;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceError {
    pub path: PathBuf,
    pub rendered: String,
}

impl SourceError {
    pub fn new(path: impl Into<PathBuf>, rendered: impl Into<String>) -> Self {
        Self { path: path.into(), rendered: rendered.into() }
    }
}

impl fmt::Display for SourceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.rendered)
    }
}

#[derive(Debug, Error)]
pub enum BuildError {
    #[error("cannot read {path}: {message}")]
    UnreadableInput { path: PathBuf, message: String },
    #[error("invalid schema:\n{}", render_list(.errors))]
    InvalidSchema { errors: Vec<SourceError> },
    #[error("unresolved import: {}", .0)]
    UnresolvedImport(SourceError),
    #[error("unresolved type: {}", .0)]
    UnresolvedType(SourceError),
    #[error("duplicate module: {}", .0)]
    DuplicateModule(SourceError),
    #[error("invalid generated identifier: {}", .0)]
    InvalidIdentifier(SourceError),
    #[error("unsupported map key: {}", .0)]
    UnsupportedMapKey(SourceError),
    #[error("unsupported layout: {}", .0)]
    UnsupportedLayout(SourceError),
    #[error("invalid configuration: {message}")]
    InvalidConfig { message: String },
    #[error("feature `{feature}` is not enabled")]
    FeatureDisabled { feature: &'static str },
    #[error("cannot write {path}: {message}")]
    OutputWrite { path: PathBuf, message: String },
    #[error("stale manifest {path}: {message}")]
    StaleManifest { path: PathBuf, message: String },
    #[error("compatibility failure: {}", .0)]
    Compatibility(SourceError),
    #[error("{count} build errors:\n{}", render_errors(.errors))]
    Multiple { count: usize, errors: Vec<BuildError> },
}

impl BuildError {
    pub fn multiple(errors: Vec<BuildError>) -> Self {
        match errors.len() {
            0 => Self::InvalidConfig { message: "empty error list".to_owned() },
            1 => errors.into_iter().next().unwrap_or(Self::InvalidConfig { message: "empty error list".to_owned() }),
            count => Self::Multiple { count, errors },
        }
    }

    pub fn is_schema(&self) -> bool {
        matches!(
            self,
            Self::InvalidSchema { .. }
                | Self::UnresolvedImport(_)
                | Self::UnresolvedType(_)
                | Self::DuplicateModule(_)
                | Self::InvalidIdentifier(_)
                | Self::UnsupportedMapKey(_)
                | Self::UnsupportedLayout(_)
        )
    }
}

fn render_list(errors: &[SourceError]) -> String {
    errors.iter().map(SourceError::to_string).collect::<Vec<_>>().join("\n")
}

fn render_errors(errors: &[BuildError]) -> String {
    errors.iter().map(BuildError::to_string).collect::<Vec<_>>().join("\n\n")
}

pub(crate) fn source_error_at(path: &std::path::Path, text: &str, offset: usize, message: impl fmt::Display) -> SourceError {
    let position = apsa_idl::diagnostic::LineIndex::new(text).position(text, u32::try_from(offset).unwrap_or(u32::MAX));
    let location = format!("{}:{}:{}", path.display(), position.line, position.column + 1);
    SourceError::new(path, format!("{message}\n  at {location}"))
}
