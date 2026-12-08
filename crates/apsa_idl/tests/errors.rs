use apsa_idl::parse;

fn render(source: &str) -> String {
    match parse(source) {
        Ok(_) => "parsed successfully".to_owned(),
        Err(error) => error.to_string(),
    }
}

#[test]
fn duplicate_field_id() {
    insta::assert_snapshot!(render(include_str!("fixtures/invalid/duplicate_field_id.apsa")));
}

#[test]
fn unknown_type() {
    insta::assert_snapshot!(render(include_str!("fixtures/invalid/unknown_type.apsa")));
}

#[test]
fn annotations() {
    insta::assert_snapshot!(render(include_str!("fixtures/invalid/annotations.apsa")));
}

#[test]
fn table_members() {
    insta::assert_snapshot!(render(include_str!("fixtures/invalid/table_members.apsa")));
}

#[test]
fn bad_namespace() {
    insta::assert_snapshot!(render(include_str!("fixtures/invalid/bad_namespace.apsa")));
}

#[test]
fn syntax_error() {
    let source = "namespace app;\ntable T pk=id {\n  1: id uuid;\n}\n";
    insta::assert_snapshot!(render(source));
}
