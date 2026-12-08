use std::collections::BTreeMap;

use apsa_idl::Schema;
use serde::Serialize;

use crate::error::BuildError;
use crate::snapshot::Snapshot;

#[derive(Clone, Debug, Serialize)]
pub struct CompatChange {
    pub severity: String,
    pub subject: String,
    pub detail: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct ModuleCompat {
    pub path: String,
    pub changes: Vec<CompatChange>,
}

#[derive(Clone, Debug, Serialize)]
pub struct CompatReport {
    pub is_breaking: bool,
    pub modules: Vec<ModuleCompat>,
}

impl CompatReport {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.modules.iter().all(|module| module.changes.is_empty())
    }

    #[must_use]
    pub fn render(&self) -> String {
        let mut lines = Vec::new();
        for module in &self.modules {
            for change in &module.changes {
                lines.push(format!("{}: {}: {}: {}", module.path, change.severity, change.subject, change.detail));
            }
        }
        lines.join("\n")
    }
}

pub(crate) fn check(old: &Snapshot, current: BTreeMap<String, &Schema>) -> CompatReport {
    let mut modules = Vec::new();
    let mut is_breaking = false;

    for module in &old.modules {
        let path = module.path.clone();
        match current.get(&path) {
            None => {
                is_breaking = true;
                modules.push(ModuleCompat {
                    path,
                    changes: vec![CompatChange {
                        severity: "breaking".to_owned(),
                        subject: "module".to_owned(),
                        detail: "removed".to_owned(),
                    }],
                });
            }
            Some(schema) => {
                let report = apsa_idl::check(&module.schema, schema);
                if report.is_breaking() {
                    is_breaking = true;
                }
                let changes = report
                    .changes
                    .into_iter()
                    .map(|change| CompatChange {
                        severity: match change.severity {
                            apsa_idl::ChangeSeverity::Safe => "safe".to_owned(),
                            apsa_idl::ChangeSeverity::Breaking => "breaking".to_owned(),
                        },
                        subject: change.subject,
                        detail: change.detail,
                    })
                    .collect();
                modules.push(ModuleCompat { path, changes });
            }
        }
    }

    for path in current.keys() {
        if old.modules.iter().any(|module| &module.path == path) {
            continue;
        }
        modules.push(ModuleCompat {
            path: path.clone(),
            changes: vec![CompatChange { severity: "safe".to_owned(), subject: "module".to_owned(), detail: "added".to_owned() }],
        });
    }

    modules.sort_by(|left, right| left.path.cmp(&right.path));
    CompatReport { is_breaking, modules }
}

pub(crate) fn strict_error(report: &CompatReport) -> BuildError {
    BuildError::Compatibility(crate::error::SourceError::new("snapshot", report.render()))
}
