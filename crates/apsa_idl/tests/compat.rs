use apsa_idl::{compat, parse};

#[test]
fn safe_and_breaking_changes() {
    let old = parse(include_str!("fixtures/compat/old.apsa")).expect("valid old schema");
    let new = parse(include_str!("fixtures/compat/new.apsa")).expect("valid new schema");
    let report = compat::check(&old, &new);
    insta::assert_snapshot!(report.to_string());
}

#[test]
fn unchanged_schema() {
    let schema = parse(include_str!("fixtures/notes.apsa")).expect("valid notes schema");
    let report = compat::check(&schema, &schema);
    assert!(report.is_empty());
}
