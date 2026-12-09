use std::path::{Path, PathBuf};

use crate::error::{CliError, Result};

pub fn run(paths: &[PathBuf], jsonl: bool) -> Result<bool> {
    let roots = if paths.is_empty() { vec![PathBuf::from("schema")] } else { paths.to_vec() };
    let mut files = Vec::new();
    for root in &roots {
        collect(root, &mut files)?;
    }
    files.sort();
    files.dedup();
    if files.is_empty() {
        let root = roots.first().map_or_else(PathBuf::new, Clone::clone);
        return Err(CliError::NoSchema(root));
    }
    let mut is_ok = true;
    for path in &files {
        let source = std::fs::read_to_string(path)?;
        for diagnostic in apsa_idl::diagnose(&source, &path.display().to_string()) {
            is_ok &= diagnostic.severity != apsa_idl::Severity::Error;
            report(&diagnostic, jsonl);
        }
    }
    Ok(is_ok)
}

fn collect(path: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    if path.is_dir() {
        let mut entries = std::fs::read_dir(path)?.map(|entry| entry.map(|entry| entry.path())).collect::<std::io::Result<Vec<_>>>()?;
        entries.sort();
        for entry in entries {
            collect(&entry, out)?;
        }
    } else if path.extension().is_some_and(|extension| extension == "apsa") {
        out.push(path.to_path_buf());
    }
    Ok(())
}

#[expect(clippy::print_stdout, reason = "a check report belongs on stdout")]
fn report(diagnostic: &apsa_idl::Diagnostic, jsonl: bool) {
    if jsonl {
        match serde_json::to_string(diagnostic) {
            Ok(line) => println!("{line}"),
            Err(error) => eprintln!("apsa check: {error}"),
        }
    } else {
        println!("[{}] {}", diagnostic.code.name(), diagnostic.rendered);
    }
}
