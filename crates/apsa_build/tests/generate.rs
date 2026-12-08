mod support;

use std::path::PathBuf;

#[test]
fn rust_modules_are_stable() {
    let files = support::generate("apsa");
    for name in ["common.rs", "notes.rs", "blog.rs", "numbers.rs", "index.json"] {
        let contents = files.get(name).unwrap_or_else(|| panic!("missing {name}"));
        insta::assert_snapshot!(name.replace('.', "_"), contents);
    }
}

#[test]
fn shim_fixtures_match_generated_output() {
    let files = support::generate(support::CRATE_PATH_SHIM);
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/generated");
    if std::env::var_os("APSA_UPDATE_GENERATED").is_some() {
        std::fs::create_dir_all(&root).expect("create generated dir");
        for (name, contents) in &files {
            if name.ends_with(".rs") {
                std::fs::write(root.join(name), contents).expect("write generated fixture");
            }
        }
    }
    for name in ["common.rs", "notes.rs", "blog.rs", "numbers.rs"] {
        let expected = std::fs::read_to_string(root.join(name)).unwrap_or_else(|_| panic!("missing generated/{name}"));
        let actual = files.get(name).unwrap_or_else(|| panic!("missing {name}"));
        assert_eq!(&expected, actual, "generated/{name} is stale; rerun with APSA_UPDATE_GENERATED=1");
    }
}
