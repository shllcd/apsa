use apsa_idl::{Schema, Severity};

use crate::error::{BuildError, SourceError};
use crate::source::SourceFile;

#[derive(Clone, Debug)]
pub(crate) struct ParsedFile {
    pub source: SourceFile,
    pub schema: Schema,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ParseOutcome {
    pub files: Vec<ParsedFile>,
    pub warnings: Vec<String>,
}

pub(crate) fn parse(sources: Vec<SourceFile>) -> Result<ParseOutcome, BuildError> {
    let mut files = Vec::new();
    let mut warnings = Vec::new();
    let mut errors = Vec::new();

    for source in sources {
        let file = source.display();
        let diagnostics = apsa_idl::diagnose(&source.text, &file);
        let mut has_error = false;
        for diagnostic in diagnostics {
            match diagnostic.severity {
                Severity::Error => {
                    has_error = true;
                    errors.push(SourceError::new(&source.path, diagnostic.rendered));
                }
                Severity::Warn | Severity::Info => warnings.push(diagnostic.rendered),
            }
        }
        if has_error {
            continue;
        }
        match apsa_idl::parse(&source.text) {
            Ok(schema) => files.push(ParsedFile { source, schema }),
            Err(error) => errors.push(SourceError::new(&source.path, error.to_string())),
        }
    }

    if errors.is_empty() { Ok(ParseOutcome { files, warnings }) } else { Err(BuildError::InvalidSchema { errors }) }
}
