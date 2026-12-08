const KEYWORDS: &[&str] = &[
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate", "do", "dyn", "else", "enum", "extern",
    "false", "final", "fn", "for", "gen", "if", "impl", "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv",
    "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "try", "type", "typeof", "unsafe", "unsized",
    "use", "virtual", "where", "while", "yield",
];

const NON_RAW: [&str; 5] = ["self", "Self", "super", "crate", "_"];

pub(crate) fn rust_ident(name: &str) -> Result<String, String> {
    if !is_ident(name) {
        return Err(format!("`{name}` is not a Rust identifier"));
    }
    if NON_RAW.contains(&name) {
        return Err(format!("`{name}` cannot be written as a Rust identifier"));
    }
    if KEYWORDS.contains(&name) {
        return Ok(format!("r#{name}"));
    }
    Ok(name.to_owned())
}

pub(crate) fn is_plain_ident(name: &str) -> bool {
    is_ident(name) && !KEYWORDS.contains(&name)
}

fn is_ident(name: &str) -> bool {
    let mut characters = name.chars();
    let Some(first) = characters.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') || name == "_" {
        return false;
    }
    characters.all(|character| character.is_ascii_alphanumeric() || character == '_')
}

pub(crate) fn rust_string(value: &str) -> String {
    proc_macro2::Literal::string(value).to_string()
}

pub(crate) fn snake_case(name: &str) -> String {
    let characters: Vec<char> = name.chars().collect();
    let mut out = String::with_capacity(name.len() + 4);
    for (index, character) in characters.iter().enumerate() {
        if character.is_uppercase() {
            let previous = index.checked_sub(1).and_then(|previous| characters.get(previous)).copied();
            let next = characters.get(index + 1).copied();
            let follows_word = previous.is_some_and(|previous| previous.is_lowercase() || previous.is_ascii_digit());
            let ends_acronym = previous.is_some_and(char::is_uppercase) && next.is_some_and(char::is_lowercase);
            if index > 0 && (follows_word || ends_acronym) && !out.ends_with('_') {
                out.push('_');
            }
            out.push(character.to_ascii_lowercase());
        } else {
            out.push(*character);
        }
    }
    out
}

pub(crate) fn upper_snake(name: &str) -> String {
    snake_case(name).to_ascii_uppercase()
}

pub(crate) const RESERVED_ITEMS: [&str; 2] = ["Unknown", "db"];

pub(crate) fn is_reserved_item(name: &str) -> bool {
    RESERVED_ITEMS.contains(&name)
}
