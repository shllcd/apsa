use std::fmt::Write;

use super::catalog::{CATALOG, Example};
use super::render::placeholders;

const HEADER: &str = "---
name: apsa-idl-diagnostics
description: Repair guide for Apsa schema diagnostics. Use when `apsa check`, the language server or a diagnostic report prints a bracketed code such as [UNKNOWN_TYPE], or when a JSONL report contains Apsa diagnostics.
---

# Apsa schema diagnostics

<!-- Generated from crates/apsa_idl/src/diagnostic/catalog.rs. Do not edit by hand: regenerate with `cargo xtask skill`. -->

Every diagnostic starts with its code in brackets, `[CODE]`, and says what was seen, why it is wrong and what to do.

## How to act

1. When the diagnostic has `fixes`, apply them: each fix is a list of exact byte edits (`start`, `end`, `text`) into the source that removes the diagnostic.
2. Otherwise follow the **Repair** of the code below.
3. Never suppress, silence or work around an `error` or a `warn`; fix its cause.
4. An `info` explains what the analyzer did; it needs no action.

## JSONL channel

`apsa check --jsonl <path>…` writes one JSON object per line to stdout, with `code`, `severity`, `message`, `file`, `start`/`end` (`offset`, 1-based `line`, 0-based UTF-16 `column`), `labels`, `fixes`, `data`, `docs` and `rendered`.

## Codes
";

pub fn render_skill() -> String {
    let mut out = String::from(HEADER);
    for entry in CATALOG {
        let _ =
            write!(out, "\n## {}\n\n**{}** · severity `{}`\n\n> {}\n\n", entry.name, entry.title, entry.severity.as_str(), entry.message);
        let mut keys: Vec<&str> = placeholders(entry.message).chain(entry.fix.into_iter().flat_map(placeholders)).collect();
        keys.sort_unstable();
        keys.dedup();
        if keys.is_empty() {
            out.push_str("`data` keys: none\n\n");
        } else {
            out.push_str("`data` keys:");
            for (index, key) in keys.iter().enumerate() {
                out.push_str(if index == 0 { " `" } else { ", `" });
                out.push_str(key);
                out.push('`');
            }
            out.push_str("\n\n");
        }
        let _ = write!(
            out,
            "Automatic fix: {}\n\n{}\n\n**Repair:** {}\n\n",
            if entry.fix.is_some() { "yes" } else { "no" },
            entry.explanation,
            entry.repair
        );
        match entry.example {
            Example::Pair { bad, good } => {
                let _ = write!(out, "Before:\n\n```apsa\n{bad}```\n\nAfter:\n\n```apsa\n{good}```\n");
            }
        }
    }
    out
}
