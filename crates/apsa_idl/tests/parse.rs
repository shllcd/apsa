use apsa_idl::parse;

#[test]
fn notes_schema() {
    let schema = parse(include_str!("fixtures/notes.apsa")).expect("valid notes schema");
    insta::assert_snapshot!(format!("{schema:#?}"));
}

#[test]
fn blog_schema() {
    let schema = parse(include_str!("fixtures/blog.apsa")).expect("valid blog schema");
    insta::assert_snapshot!(format!("{schema:#?}"));
}
