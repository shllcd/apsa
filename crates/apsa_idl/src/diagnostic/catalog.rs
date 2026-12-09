use super::Severity;
use Example::Pair;
use Severity::Error;

pub enum Example {
    Pair { bad: &'static str, good: &'static str },
}

pub struct Entry {
    pub code: Code,
    pub name: &'static str,
    pub severity: Severity,
    pub title: &'static str,
    pub message: &'static str,
    pub explanation: &'static str,
    pub repair: &'static str,
    pub fix: Option<&'static str>,
    pub example: Example,
}

macro_rules! catalog {
    ($(
        $variant:ident {
            name: $name:literal,
            severity: $severity:ident,
            title: $title:literal,
            message: $message:literal,
            explanation: $explanation:literal,
            repair: $repair:literal,
            fix: $fix:expr,
            example: $example:expr,
        }
    )*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Code {
            $($variant),*
        }

        pub static CATALOG: &[Entry] = &[$(
            Entry {
                code: Code::$variant,
                name: $name,
                severity: $severity,
                title: $title,
                message: $message,
                explanation: $explanation,
                repair: $repair,
                fix: $fix,
                example: $example,
            }
        ),*];

        impl Code {
            pub fn entry(self) -> &'static Entry {
                match self {
                    $(Code::$variant => &CATALOG[Code::$variant as usize]),*
                }
            }

            pub fn name(self) -> &'static str {
                self.entry().name
            }

            pub fn severity(self) -> Severity {
                self.entry().severity
            }
        }
    };
}

impl serde::Serialize for Code {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.name())
    }
}

catalog! {
    StraySlash {
        name: "STRAY_SLASH",
        severity: Error,
        title: "`/` opens no comment",
        message: "`/` here starts neither a line comment nor a block comment.",
        explanation: "Apsa has two comment forms: `//` for the rest of the line and `/* … */` for a block. A bare `/` is not part of the grammar.",
        repair: "Write `//` for a line comment, `/* */` for a block comment, or drop the `/`.",
        fix: None,
        example: Pair { bad: "namespace app;\n/ note\n", good: "namespace app;\n// note\n" },
    }
    UnterminatedComment {
        name: "UNTERMINATED_COMMENT",
        severity: Error,
        title: "Block comment never closes",
        message: "The block comment opened here is never closed.",
        explanation: "Every `/*` must be matched by `*/`. The lexer consumed the rest of the file looking for it.",
        repair: "Close the comment with `*/`.",
        fix: None,
        example: Pair { bad: "namespace app;\n/* note\n", good: "namespace app;\n/* note */\n" },
    }
    UnexpectedCharacter {
        name: "UNEXPECTED_CHARACTER",
        severity: Error,
        title: "Character outside the grammar",
        message: "`{character}` is not part of the Apsa grammar.",
        explanation: "The lexer accepts identifiers, numbers, strings, comments and a fixed set of punctuation. Any other character stops the parse.",
        repair: "Remove the character, quote it as part of a string, or move it into a comment.",
        fix: None,
        example: Pair { bad: "namespace app;\ntable T pk=id {\n  1: id: uuid;\n}\n#\n", good: "namespace app;\ntable T pk=id {\n  1: id: uuid;\n}\n" },
    }
    UnknownEscape {
        name: "UNKNOWN_ESCAPE",
        severity: Error,
        title: "Escape the grammar does not define",
        message: "`\\{escape}` is not an escape Apsa defines.",
        explanation: "Strings accept `\\\\`, `\\\"`, `\\n`, `\\t` and `\\r` only.",
        repair: "Use one of the defined escapes, or write a plain backslash as `\\\\`.",
        fix: None,
        example: Pair { bad: "namespace app;\n@deprecated(\"line\\xbreak\")\nstruct S {}\n", good: "namespace app;\n@deprecated(\"line\\nbreak\")\nstruct S {}\n" },
    }
    UnterminatedString {
        name: "UNTERMINATED_STRING",
        severity: Error,
        title: "String literal never closes",
        message: "The string literal opened here has no closing `\"`.",
        explanation: "A string runs from `\"` to the next unescaped `\"` and cannot span lines.",
        repair: "Add the closing `\"`.",
        fix: None,
        example: Pair { bad: "namespace app;\n@deprecated(\"old\nstruct S {}\n", good: "namespace app;\n@deprecated(\"old\")\nstruct S {}\n" },
    }
    ExpectedKeyword {
        name: "EXPECTED_KEYWORD",
        severity: Error,
        title: "Expected a keyword",
        message: "Expected the keyword `{keyword}` here, found {found}.",
        explanation: "This position of the grammar is fixed: it starts with a literal keyword such as `namespace`, `pk`, `key`, `to`, `max` or `rpc`.",
        repair: "Write the keyword the grammar requires, or remove whatever took its place.",
        fix: None,
        example: Pair { bad: "namespace app;\ntable T { 1: id: uuid; }\n", good: "namespace app;\ntable T pk=id { 1: id: uuid; }\n" },
    }
    ExpectedToken {
        name: "EXPECTED_TOKEN",
        severity: Error,
        title: "Expected punctuation",
        message: "Expected {token} here, found {found}.",
        explanation: "The declaration has the right words but is missing punctuation the grammar requires, such as `;`, `:`, `=` or `}`.",
        repair: "Insert the missing punctuation at this position.",
        fix: None,
        example: Pair { bad: "namespace app;\ntable T pk=id {\n  1 id: uuid;\n}\n", good: "namespace app;\ntable T pk=id {\n  1: id: uuid;\n}\n" },
    }
    ExpectedIdentifier {
        name: "EXPECTED_IDENTIFIER",
        severity: Error,
        title: "Expected a name",
        message: "Expected an identifier here, found {found}.",
        explanation: "Names start with an ASCII letter or `_` and continue with letters, digits and `_`.",
        repair: "Write the name this position declares or refers to.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct 1S {}\n", good: "namespace app;\nstruct S1 {}\n" },
    }
    ExpectedString {
        name: "EXPECTED_STRING",
        severity: Error,
        title: "Expected a string literal",
        message: "Expected a string literal here, found {found}.",
        explanation: "Import paths and `@deprecated` reasons are quoted strings.",
        repair: "Wrap the text in `\"`.",
        fix: None,
        example: Pair { bad: "namespace app;\nimport user;\n", good: "namespace app;\nimport \"user\";\n" },
    }
    ExpectedNumber {
        name: "EXPECTED_NUMBER",
        severity: Error,
        title: "Expected a number",
        message: "Expected a number here, found {found}.",
        explanation: "Field ids, variant values, ordinals, sizes, durations and `@retries` take a number.",
        repair: "Write a decimal number.",
        fix: None,
        example: Pair { bad: "namespace app;\ntable T pk=id {\n  id: id: uuid;\n}\n", good: "namespace app;\ntable T pk=id {\n  1: id: uuid;\n}\n" },
    }
    ExpectedInteger {
        name: "EXPECTED_INTEGER",
        severity: Error,
        title: "Expected a plain integer",
        message: "Expected a plain integer here, found `{text}`.",
        explanation: "Field ids, variant ids and ordinals are unsigned integers; `1.5`, `1KiB` and `5s` are not.",
        repair: "Write digits only.",
        fix: None,
        example: Pair { bad: "namespace app;\ntable T pk=id {\n  1.5: id: uuid;\n}\n", good: "namespace app;\ntable T pk=id {\n  1: id: uuid;\n}\n" },
    }
    NumberRange {
        name: "NUMBER_RANGE",
        severity: Error,
        title: "Number does not fit",
        message: "`{text}` does not fit in {kind}.",
        explanation: "Field ids and union variant ids are `u16`, enum values and `@retries` are `u32`.",
        repair: "Use a value inside the range of the target type.",
        fix: None,
        example: Pair { bad: "namespace app;\ntable T pk=id {\n  70000: id: uuid;\n}\n", good: "namespace app;\ntable T pk=id {\n  700: id: uuid;\n}\n" },
    }
    ExpectedItem {
        name: "EXPECTED_ITEM",
        severity: Error,
        title: "Expected a declaration",
        message: "Expected `struct`, `table`, `enum`, `union`, `service` or `queue` here, found {found}.",
        explanation: "A schema is a namespace declaration, optional imports, and a list of items. Nothing else is allowed at the top level.",
        repair: "Start the item with one of the declaration keywords.",
        fix: None,
        example: Pair { bad: "namespace app;\nthing S {}\n", good: "namespace app;\nstruct S {}\n" },
    }
    ExpectedStructMember {
        name: "EXPECTED_STRUCT_MEMBER",
        severity: Error,
        title: "Expected a field or `reserved`",
        message: "Expected a field or `reserved` here, found {found}.",
        explanation: "A struct body holds numbered fields and `reserved` id lists only.",
        repair: "Write `<id>: <name>: <type>;` or `reserved <id>, …;`.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct S {\n  name: str;\n}\n", good: "namespace app;\nstruct S {\n  1: name: str;\n}\n" },
    }
    ExpectedTableMember {
        name: "EXPECTED_TABLE_MEMBER",
        severity: Error,
        title: "Expected a table member",
        message: "Expected a field id, `reserved`, `reference`, `index` or `bucket` here, found {found}.",
        explanation: "A table body holds numbered fields, `reserved` id lists, `reference`, `index` and `bucket` declarations.",
        repair: "Start the member with a field id or one of the member keywords.",
        fix: None,
        example: Pair { bad: "namespace app;\ntable T pk=id {\n  ref a to B(id);\n}\n", good: "namespace app;\ntable A pk=id {\n  1: id: uuid;\n}\n\ntable T pk=id {\n  1: id: uuid;\n  reference id to A(id);\n}\n" },
    }
    ExpectedEnumBacking {
        name: "EXPECTED_ENUM_BACKING",
        severity: Error,
        title: "Enum backing must be u8, u16 or u32",
        message: "An enum backing type is `u8`, `u16` or `u32`; found {found}.",
        explanation: "The backing type bounds variant values and is part of the wire representation.",
        repair: "Write one of `u8`, `u16` or `u32` after the colon.",
        fix: None,
        example: Pair { bad: "namespace app;\nenum E : i32 {\n  A = 0,\n}\n", good: "namespace app;\nenum E : u8 {\n  A = 0,\n}\n" },
    }
    ExpectedType {
        name: "EXPECTED_TYPE",
        severity: Error,
        title: "Expected a type",
        message: "Expected a type here, found {found}.",
        explanation: "Types are primitives (`bool`, `u32`, `uuid`, `time`, `bytes`, `string`, `str(max=…)`, `vec<T, max=…>`), `[T]`, `{K: V}`, a declared item name and an optional `?`.",
        repair: "Write a type.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct S {\n  1: name str;\n}\n", good: "namespace app;\nstruct S {\n  1: name: str;\n}\n" },
    }
    ExpectedDefault {
        name: "EXPECTED_DEFAULT",
        severity: Error,
        title: "Expected a default value",
        message: "Expected a default value here, found {found}.",
        explanation: "A default is a number, a string, `true`, `false`, `default` for the type default, or `Enum.Variant`.",
        repair: "Write one of the default forms, or remove the `=`.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct S {\n  1: n: u8 = ;\n}\n", good: "namespace app;\nstruct S {\n  1: n: u8 = 0;\n}\n" },
    }
    UnknownAnnotation {
        name: "UNKNOWN_ANNOTATION",
        severity: Error,
        title: "Unknown annotation",
        message: "`@{name}` is not an Apsa annotation.",
        explanation: "Apsa defines `@idempotent`, `@deprecated`, `@rename_all`, `@retries`, `@dedup` and `@lease`.",
        repair: "Use one of the defined annotations, or remove it.",
        fix: None,
        example: Pair { bad: "namespace app;\n@cached\nstruct S {}\n", good: "namespace app;\n@deprecated\nstruct S {}\n" },
    }
    UnknownRenameRule {
        name: "UNKNOWN_RENAME_RULE",
        severity: Error,
        title: "Unknown rename rule",
        message: "`{rule}` is not a rename rule.",
        explanation: "`@rename_all` accepts `camelCase`, `PascalCase`, `snake_case`, `SCREAMING_SNAKE_CASE` and `kebab-case`.",
        repair: "Write one of the five rules.",
        fix: None,
        example: Pair { bad: "namespace app;\n@rename_all(Upper)\nstruct S {}\n", good: "namespace app;\n@rename_all(PascalCase)\nstruct S {}\n" },
    }
    InvalidNumber {
        name: "INVALID_NUMBER",
        severity: Error,
        title: "Malformed number",
        message: "`{text}` is not a valid {kind}.",
        explanation: "The lexer accepted the text as a number but it does not parse as the expected kind, usually because of a doubled separator.",
        repair: "Rewrite the number.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct S {\n  1: n: u8 = 1..5;\n}\n", good: "namespace app;\nstruct S {\n  1: n: u8 = 1;\n}\n" },
    }
    InvalidSize {
        name: "INVALID_SIZE",
        severity: Error,
        title: "Malformed size",
        message: "`{text}` is not a valid size.",
        explanation: "Sizes are digits with an optional `B`, `KiB`, `MiB` or `GiB` suffix.",
        repair: "Write digits, optionally followed by a unit.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct S {\n  1: s: str(max=KiB);\n}\n", good: "namespace app;\nstruct S {\n  1: s: str(max=1KiB);\n}\n" },
    }
    UnknownSizeUnit {
        name: "UNKNOWN_SIZE_UNIT",
        severity: Error,
        title: "Unknown size unit",
        message: "`{text}` uses a size unit Apsa does not define.",
        explanation: "Size units are `B`, `KiB`, `MiB` and `GiB`, optionally shortened to `Ki`, `Mi` and `Gi`.",
        repair: "Use one of the defined units.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct S {\n  1: s: str(max=4KB);\n}\n", good: "namespace app;\nstruct S {\n  1: s: str(max=4KiB);\n}\n" },
    }
    SizeTooLarge {
        name: "SIZE_TOO_LARGE",
        severity: Error,
        title: "Size overflows u64",
        message: "`{text}` is too large to be a size.",
        explanation: "Sizes are bytes in a `u64`; the value multiplied by its unit must fit.",
        repair: "Use a smaller size.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct S {\n  1: s: str(max=99999999999999999999GiB);\n}\n", good: "namespace app;\nstruct S {\n  1: s: str(max=1GiB);\n}\n" },
    }
    InvalidDuration {
        name: "INVALID_DURATION",
        severity: Error,
        title: "Malformed duration",
        message: "`{text}` is not a valid duration.",
        explanation: "Durations are digits followed by `ms`, `s`, `m` or `h`.",
        repair: "Write digits followed by a unit.",
        fix: None,
        example: Pair { bad: "namespace app;\nqueue Q {\n  @lease(m)\n  job J @1 { 1: id: uuid; };\n}\n", good: "namespace app;\nqueue Q {\n  @lease(1m)\n  job J @1 { 1: id: uuid; };\n}\n" },
    }
    UnknownDurationUnit {
        name: "UNKNOWN_DURATION_UNIT",
        severity: Error,
        title: "Unknown duration unit",
        message: "`{text}` uses a duration unit Apsa does not define.",
        explanation: "`@lease` accepts `ms`, `s`, `m` and `h`.",
        repair: "Use one of the four units.",
        fix: None,
        example: Pair { bad: "namespace app;\nqueue Q {\n  @lease(5d)\n  job J @1 { 1: id: uuid; };\n}\n", good: "namespace app;\nqueue Q {\n  @lease(5m)\n  job J @1 { 1: id: uuid; };\n}\n" },
    }
    DurationTooLarge {
        name: "DURATION_TOO_LARGE",
        severity: Error,
        title: "Duration overflows u64",
        message: "`{text}` is too large to be a duration.",
        explanation: "Durations are milliseconds in a `u64`; the value multiplied by its unit must fit.",
        repair: "Use a smaller duration.",
        fix: None,
        example: Pair { bad: "namespace app;\nqueue Q {\n  @lease(99999999999999999999h)\n  job J @1 { 1: id: uuid; };\n}\n", good: "namespace app;\nqueue Q {\n  @lease(1h)\n  job J @1 { 1: id: uuid; };\n}\n" },
    }
    MetadataNotAllowed {
        name: "METADATA_NOT_ALLOWED",
        severity: Error,
        title: "Doc comment or annotation on a member that takes none",
        message: "`{member}` takes no doc comment and no annotation.",
        explanation: "`reserved`, `reference`, `index` and `bucket` are table bookkeeping; only fields, item declarations, rpc and job carry documentation and annotations.",
        repair: "Move the doc comment or annotation to the field it describes, or remove it.",
        fix: None,
        example: Pair { bad: "namespace app;\ntable T pk=id {\n  1: id: uuid;\n  @deprecated\n  index by_id (id);\n}\n", good: "namespace app;\ntable T pk=id {\n  1: id: uuid;\n  index by_id (id);\n}\n" },
    }
    NamespaceInvalid {
        name: "NAMESPACE_INVALID",
        severity: Error,
        title: "Malformed namespace",
        message: "Namespace `{namespace}` must be dot-separated lowercase identifiers.",
        explanation: "A namespace segment starts with a lowercase ASCII letter and continues with lowercase letters, digits and `_`. Segments are joined by `.`.",
        repair: "Rewrite the namespace, for example `app.v1`.",
        fix: None,
        example: Pair { bad: "namespace App.V1;\n", good: "namespace app.v1;\n" },
    }
    DuplicateImport {
        name: "DUPLICATE_IMPORT",
        severity: Error,
        title: "Duplicate import",
        message: "`{path}` is imported more than once.",
        explanation: "Each import path can appear once per schema.",
        repair: "Remove the repeated import.",
        fix: None,
        example: Pair { bad: "namespace app;\nimport \"user\";\nimport \"user\";\n", good: "namespace app;\nimport \"user\";\n" },
    }
    DuplicateItem {
        name: "DUPLICATE_ITEM",
        severity: Error,
        title: "Duplicate declaration",
        message: "{subject} is declared more than once.",
        explanation: "Item names are unique across structs, tables, enums, unions, services and queues.",
        repair: "Rename one of the declarations, or remove the duplicate.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct S {}\nstruct S {}\n", good: "namespace app;\nstruct S {}\nstruct Other {}\n" },
    }
    FieldIdZero {
        name: "FIELD_ID_ZERO",
        severity: Error,
        title: "Field id 0",
        message: "{subject}: field id 0 is not allowed, ids start at 1.",
        explanation: "Field ids are stable wire tags; 0 is reserved as unset.",
        repair: "Renumber the field starting at 1.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct S {\n  0: name: str;\n}\n", good: "namespace app;\nstruct S {\n  1: name: str;\n}\n" },
    }
    DuplicateFieldId {
        name: "DUPLICATE_FIELD_ID",
        severity: Error,
        title: "Duplicate field id",
        message: "{subject}: field id {id} is used more than once.",
        explanation: "Ids tag fields on the wire, so two fields with the same id would be indistinguishable.",
        repair: "Give one of the fields a free id.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct S {\n  1: a: str;\n  1: b: str;\n}\n", good: "namespace app;\nstruct S {\n  1: a: str;\n  2: b: str;\n}\n" },
    }
    DuplicateFieldName {
        name: "DUPLICATE_FIELD_NAME",
        severity: Error,
        title: "Duplicate field name",
        message: "{subject}: field `{name}` is declared more than once.",
        explanation: "Field names are generated into struct fields, so they must be unique inside the type.",
        repair: "Rename one of the fields.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct S {\n  1: a: str;\n  2: a: str;\n}\n", good: "namespace app;\nstruct S {\n  1: a: str;\n  2: b: str;\n}\n" },
    }
    FieldIdReserved {
        name: "FIELD_ID_RESERVED",
        severity: Error,
        title: "Field uses a reserved id",
        message: "{subject}: field `{name}` uses reserved id {id}.",
        explanation: "`reserved` keeps removed ids from being reused, so their tags never change meaning.",
        repair: "Give the field a free id, or drop the id from `reserved`.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct S {\n  1: a: str;\n  reserved 2;\n  2: b: str;\n}\n", good: "namespace app;\nstruct S {\n  1: a: str;\n  reserved 2;\n  3: b: str;\n}\n" },
    }
    ReservedIdZero {
        name: "RESERVED_ID_ZERO",
        severity: Error,
        title: "Reserved id 0",
        message: "{subject}: reserved id 0 is not allowed, ids start at 1.",
        explanation: "Field ids start at 1, so reserving 0 reserves nothing.",
        repair: "Remove 0 from the list.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct S {\n  1: a: str;\n  reserved 0;\n}\n", good: "namespace app;\nstruct S {\n  1: a: str;\n  reserved 2;\n}\n" },
    }
    DuplicateReservedId {
        name: "DUPLICATE_RESERVED_ID",
        severity: Error,
        title: "Duplicate reserved id",
        message: "{subject}: reserved id {id} is listed more than once.",
        explanation: "The list is a set; a repeated id has no effect and hides a likely typo.",
        repair: "Remove the repetition.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct S {\n  1: a: str;\n  reserved 2, 2;\n}\n", good: "namespace app;\nstruct S {\n  1: a: str;\n  reserved 2, 3;\n}\n" },
    }
    UnknownType {
        name: "UNKNOWN_TYPE",
        severity: Error,
        title: "Unknown type",
        message: "{subject}: unknown type `{name}`.",
        explanation: "A name is either a primitive or a struct, table, enum or union declared in this schema. Dotted names are resolved through imports and are not checked.",
        repair: "Declare the type, import the schema that declares it, or fix the spelling.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct S {\n  1: a: Author;\n}\n", good: "namespace app;\nstruct Author {}\nstruct S {\n  1: a: Author;\n}\n" },
    }
    NotADataType {
        name: "NOT_A_DATA_TYPE",
        severity: Error,
        title: "Service or queue used as a type",
        message: "{subject}: `{name}` is a {kind}, which cannot be used as a data type.",
        explanation: "Only structs, tables, enums and unions describe values. Services and queues describe calls and jobs.",
        repair: "Use the request or response struct of the service instead.",
        fix: None,
        example: Pair { bad: "namespace app;\nservice Api {}\nstruct S {\n  1: a: Api;\n}\n", good: "namespace app;\nstruct Api {}\nstruct S {\n  1: a: Api;\n}\n" },
    }
    NestedOptional {
        name: "NESTED_OPTIONAL",
        severity: Error,
        title: "Optional wraps optional",
        message: "{subject}: optional cannot wrap optional (`{ty}`).",
        explanation: "`T??` has the same meaning as `T?`, so the extra `?` is always a mistake.",
        repair: "Collapse the type to a single `?`.",
        fix: Some("drop the inner `?`"),
        example: Pair { bad: "namespace app;\nstruct S {\n  1: a: str? ?;\n}\n", good: "namespace app;\nstruct S {\n  1: a: str?;\n}\n" },
    }
    VecMaxZero {
        name: "VEC_MAX_ZERO",
        severity: Error,
        title: "Vector max is 0",
        message: "{subject}: `vec` needs `max` greater than 0.",
        explanation: "`max` bounds the element count; 0 would allow no elements at all.",
        repair: "Raise `max` to at least 1.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct S {\n  1: a: vec<str, max=0>;\n}\n", good: "namespace app;\nstruct S {\n  1: a: vec<str, max=1>;\n}\n" },
    }
    StrMaxZero {
        name: "STR_MAX_ZERO",
        severity: Error,
        title: "String max is 0",
        message: "{subject}: `str` needs `max` greater than 0.",
        explanation: "`max` bounds the byte length; 0 would allow the empty string only.",
        repair: "Raise `max` to at least 1, or use `string` when the length is unbounded.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct S {\n  1: a: str(max=0);\n}\n", good: "namespace app;\nstruct S {\n  1: a: str(max=1);\n}\n" },
    }
    DefaultTypeMismatch {
        name: "DEFAULT_TYPE_MISMATCH",
        severity: Error,
        title: "Default does not fit the type",
        message: "{subject}: the default value does not fit type `{ty}`.",
        explanation: "A default must be a value the type can hold: a fitting integer, a string for `str`/`string`, a boolean for `bool`, or an `Enum.Variant` for an enum.",
        repair: "Use a value the type accepts, or drop the default.",
        fix: Some("remove the default"),
        example: Pair { bad: "namespace app;\nstruct S {\n  1: n: u8 = 300;\n}\n", good: "namespace app;\nstruct S {\n  1: n: u8 = 30;\n}\n" },
    }
    UnknownEnumVariant {
        name: "UNKNOWN_ENUM_VARIANT",
        severity: Error,
        title: "Default names no variant",
        message: "{subject}: default `{path}` names no variant of enum `{name}`.",
        explanation: "Enum defaults are written `Enum.Variant` and the variant must exist.",
        repair: "Use an existing variant, or declare it.",
        fix: None,
        example: Pair { bad: "namespace app;\nenum E : u8 { A = 0 }\nstruct S {\n  1: e: E = E.B;\n}\n", good: "namespace app;\nenum E : u8 { A = 0 }\nstruct S {\n  1: e: E = E.A;\n}\n" },
    }
    TablePrimaryKeyUnknown {
        name: "TABLE_PRIMARY_KEY_UNKNOWN",
        severity: Error,
        title: "Primary key is not a field",
        message: "{subject}: primary key `{key}` is not a field of this table.",
        explanation: "`pk=` names the field that identifies a row; it must be declared in the same table.",
        repair: "Point `pk=` at an existing field, or declare the field.",
        fix: None,
        example: Pair { bad: "namespace app;\ntable T pk=missing {\n  1: id: uuid;\n}\n", good: "namespace app;\ntable T pk=id {\n  1: id: uuid;\n}\n" },
    }
    DuplicateIndex {
        name: "DUPLICATE_INDEX",
        severity: Error,
        title: "Duplicate index",
        message: "{subject}: index `{name}` is declared more than once.",
        explanation: "Index names are unique inside a table because they name generated accessors.",
        repair: "Rename one of the indexes, or remove the duplicate.",
        fix: None,
        example: Pair { bad: "namespace app;\ntable T pk=id {\n  1: id: uuid;\n  index by_id (id);\n  index by_id (id);\n}\n", good: "namespace app;\ntable T pk=id {\n  1: id: uuid;\n  index by_id (id);\n  index by_other (id);\n}\n" },
    }
    IndexUnknownField {
        name: "INDEX_UNKNOWN_FIELD",
        severity: Error,
        title: "Index names no field",
        message: "{subject}: index `{name}` refers to unknown field `{field}`.",
        explanation: "An index can only cover fields declared in the same table.",
        repair: "Fix the field name, or declare the field.",
        fix: None,
        example: Pair { bad: "namespace app;\ntable T pk=id {\n  1: id: uuid;\n  index by_slug (slug);\n}\n", good: "namespace app;\ntable T pk=id {\n  1: id: uuid;\n  2: slug: str;\n  index by_slug (slug);\n}\n" },
    }
    IndexScalarMulti {
        name: "INDEX_SCALAR_MULTI",
        severity: Error,
        title: "`[]` on a scalar field",
        message: "{subject}: index `{name}` marks scalar field `{field}` as multi.",
        explanation: "`field[]` indexes every element of a list or vector; a scalar has no elements.",
        repair: "Drop the `[]`, or make the field `[T]` or `vec<T, max=…>`.",
        fix: None,
        example: Pair { bad: "namespace app;\ntable T pk=id {\n  1: id: uuid;\n  index by_id (id[]);\n}\n", good: "namespace app;\ntable T pk=id {\n  1: id: uuid;\n  index by_id (id);\n}\n" },
    }
    IndexKeyNotOrderable {
        name: "INDEX_KEY_NOT_ORDERABLE",
        severity: Error,
        title: "Index key is not orderable",
        message: "{subject}: index `{name}` uses field `{field}`, whose type cannot be ordered.",
        explanation: "Rows are sorted by encoded key bytes, so key parts must be scalars, enums or optional scalars; structs, unions, maps and lists cannot be key parts.",
        repair: "Index an orderable field, or change the field's type.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct Meta {\n  1: value: str;\n}\ntable T pk=id {\n  1: id: uuid;\n  2: meta: Meta;\n  index by_meta (meta);\n}\n", good: "namespace app;\ntable T pk=id {\n  1: id: uuid;\n  2: name: str;\n  index by_name (name);\n}\n" },
    }
    TablePrimaryKeyNotOrderable {
        name: "TABLE_PRIMARY_KEY_NOT_ORDERABLE",
        severity: Error,
        title: "Primary key is not orderable",
        message: "{subject}: primary key `{key}` has a type that cannot be ordered.",
        explanation: "Rows are sorted by encoded key bytes, so the primary key must be a scalar, an enum or an optional scalar.",
        repair: "Use an orderable field as the primary key.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct Meta {\n  1: value: str;\n}\ntable T pk=meta {\n  1: meta: Meta;\n}\n", good: "namespace app;\ntable T pk=id {\n  1: id: uuid;\n}\n" },
    }
    DuplicateBucket {
        name: "DUPLICATE_BUCKET",
        severity: Error,
        title: "Duplicate bucket",
        message: "{subject}: bucket `{name}` is declared more than once.",
        explanation: "Bucket names are unique inside a table because they name generated accessors.",
        repair: "Rename one of the buckets, or remove the duplicate.",
        fix: None,
        example: Pair { bad: "namespace app;\ntable T pk=id {\n  1: id: uuid;\n  bucket body key=id;\n  bucket body key=id;\n}\n", good: "namespace app;\ntable T pk=id {\n  1: id: uuid;\n  bucket body key=id;\n  bucket head key=id;\n}\n" },
    }
    BucketUnknownKey {
        name: "BUCKET_UNKNOWN_KEY",
        severity: Error,
        title: "Bucket names no field",
        message: "{subject}: bucket `{name}` uses unknown field `{field}` as key.",
        explanation: "`key=` names the field that identifies the row a bucket belongs to; it must be declared in the same table.",
        repair: "Fix the key field, or declare the field.",
        fix: None,
        example: Pair { bad: "namespace app;\ntable T pk=id {\n  1: id: uuid;\n  bucket body key=missing;\n}\n", good: "namespace app;\ntable T pk=id {\n  1: id: uuid;\n  bucket body key=id;\n}\n" },
    }
    BucketEmpty {
        name: "BUCKET_EMPTY",
        severity: Error,
        title: "Bucket max size is 0",
        message: "{subject}: bucket `{name}` has `max=0`.",
        explanation: "`max` bounds the stored bytes; 0 stores nothing while still reserving the declaration.",
        repair: "Give the bucket a positive `max`, or remove the bucket.",
        fix: None,
        example: Pair { bad: "namespace app;\ntable T pk=id {\n  1: id: uuid;\n  bucket body key=id max=0;\n}\n", good: "namespace app;\ntable T pk=id {\n  1: id: uuid;\n  bucket body key=id max=1MiB;\n}\n" },
    }
    DuplicateReference {
        name: "DUPLICATE_REFERENCE",
        severity: Error,
        title: "Field referenced twice",
        message: "{subject}: field `{field}` has more than one reference.",
        explanation: "A reference maps a field to another table's row; a second mapping for the same field is ambiguous.",
        repair: "Remove one of the references.",
        fix: None,
        example: Pair { bad: "namespace app;\ntable A pk=id {\n  1: id: uuid;\n}\ntable T pk=id {\n  1: id: uuid;\n  2: a: uuid;\n  reference a to A(id);\n  reference a to A(id);\n}\n", good: "namespace app;\ntable A pk=id {\n  1: id: uuid;\n}\ntable T pk=id {\n  1: id: uuid;\n  2: a: uuid;\n  reference a to A(id);\n}\n" },
    }
    ReferenceFieldUnknown {
        name: "REFERENCE_FIELD_UNKNOWN",
        severity: Error,
        title: "Reference names no field",
        message: "{subject}: reference uses unknown field `{field}`.",
        explanation: "The first name in a reference is a field of the table that declares it.",
        repair: "Fix the field name, or declare the field.",
        fix: None,
        example: Pair { bad: "namespace app;\ntable A pk=id {\n  1: id: uuid;\n}\ntable T pk=id {\n  1: id: uuid;\n  reference a to A(id);\n}\n", good: "namespace app;\ntable A pk=id {\n  1: id: uuid;\n}\ntable T pk=id {\n  1: id: uuid;\n  2: a: uuid;\n  reference a to A(id);\n}\n" },
    }
    ReferenceTargetNotTable {
        name: "REFERENCE_TARGET_NOT_TABLE",
        severity: Error,
        title: "Reference target is not a table",
        message: "{subject}: reference target `{table}` is not a table.",
        explanation: "References point at rows, so only tables can be targets. Dotted names are resolved through imports and are not checked.",
        repair: "Point the reference at a table, or declare one.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct A {}\ntable T pk=id {\n  1: id: uuid;\n  2: a: uuid;\n  reference a to A(id);\n}\n", good: "namespace app;\ntable A pk=id {\n  1: id: uuid;\n}\ntable T pk=id {\n  1: id: uuid;\n  2: a: uuid;\n  reference a to A(id);\n}\n" },
    }
    ReferenceKeyUnknown {
        name: "REFERENCE_KEY_UNKNOWN",
        severity: Error,
        title: "Target table has no such field",
        message: "{subject}: table `{table}` has no field `{key}` to reference.",
        explanation: "The name in parentheses is a field of the target table, usually its primary key.",
        repair: "Use a field the target table declares.",
        fix: None,
        example: Pair { bad: "namespace app;\ntable A pk=id {\n  1: id: uuid;\n}\ntable T pk=id {\n  1: id: uuid;\n  2: a: uuid;\n  reference a to A(missing);\n}\n", good: "namespace app;\ntable A pk=id {\n  1: id: uuid;\n}\ntable T pk=id {\n  1: id: uuid;\n  2: a: uuid;\n  reference a to A(id);\n}\n" },
    }
    DuplicateEnumVariant {
        name: "DUPLICATE_ENUM_VARIANT",
        severity: Error,
        title: "Duplicate variant",
        message: "{subject}: variant `{name}` is declared more than once.",
        explanation: "Variant names become constants and must be unique inside the enum.",
        repair: "Rename one of the variants, or remove the duplicate.",
        fix: None,
        example: Pair { bad: "namespace app;\nenum E : u8 {\n  A = 0,\n  A = 1,\n}\n", good: "namespace app;\nenum E : u8 {\n  A = 0,\n  B = 1,\n}\n" },
    }
    DuplicateEnumValue {
        name: "DUPLICATE_ENUM_VALUE",
        severity: Error,
        title: "Duplicate variant value",
        message: "{subject}: value {value} is used by more than one variant.",
        explanation: "Enum variants are distinct wire values; two names for one value make decoding ambiguous.",
        repair: "Give the variant a free value.",
        fix: None,
        example: Pair { bad: "namespace app;\nenum E : u8 {\n  A = 0,\n  B = 0,\n}\n", good: "namespace app;\nenum E : u8 {\n  A = 0,\n  B = 1,\n}\n" },
    }
    EnumValueBacking {
        name: "ENUM_VALUE_BACKING",
        severity: Error,
        title: "Variant value does not fit the backing type",
        message: "{subject}: variant `{name}` value {value} does not fit backing type `{backing}`.",
        explanation: "The backing type bounds the values the enum can encode.",
        repair: "Lower the value, or widen the backing type.",
        fix: None,
        example: Pair { bad: "namespace app;\nenum E : u8 {\n  A = 300,\n}\n", good: "namespace app;\nenum E : u16 {\n  A = 300,\n}\n" },
    }
    UnionVariantIdZero {
        name: "UNION_VARIANT_ID_ZERO",
        severity: Error,
        title: "Union variant id 0",
        message: "{subject}: variant id 0 is not allowed, ids start at 1.",
        explanation: "Variant ids are stable wire tags; 0 is reserved as unset.",
        repair: "Renumber the variant starting at 1.",
        fix: None,
        example: Pair { bad: "namespace app;\nunion U {\n  0: None {}\n}\n", good: "namespace app;\nunion U {\n  1: None {}\n}\n" },
    }
    DuplicateUnionVariantId {
        name: "DUPLICATE_UNION_VARIANT_ID",
        severity: Error,
        title: "Duplicate union variant id",
        message: "{subject}: variant id {id} is used more than once.",
        explanation: "Variant ids tag variants on the wire, so they must be unique.",
        repair: "Give one of the variants a free id.",
        fix: None,
        example: Pair { bad: "namespace app;\nunion U {\n  1: A {}\n  1: B {}\n}\n", good: "namespace app;\nunion U {\n  1: A {}\n  2: B {}\n}\n" },
    }
    DuplicateUnionVariant {
        name: "DUPLICATE_UNION_VARIANT",
        severity: Error,
        title: "Duplicate union variant",
        message: "{subject}: variant `{name}` is declared more than once.",
        explanation: "Variant names become generated types and must be unique inside the union.",
        repair: "Rename one of the variants, or remove the duplicate.",
        fix: None,
        example: Pair { bad: "namespace app;\nunion U {\n  1: A {}\n  2: A {}\n}\n", good: "namespace app;\nunion U {\n  1: A {}\n  2: B {}\n}\n" },
    }
    MethodOrdinalZero {
        name: "METHOD_ORDINAL_ZERO",
        severity: Error,
        title: "RPC ordinal 0",
        message: "{subject}: rpc ordinal 0 is not allowed, ordinals start at 1.",
        explanation: "Ordinals are stable wire tags for methods; 0 is reserved as unset.",
        repair: "Renumber the rpc starting at 1.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct T {}\nservice S {\n  rpc Do @0 (T) -> T;\n}\n", good: "namespace app;\nstruct T {}\nservice S {\n  rpc Do @1 (T) -> T;\n}\n" },
    }
    DuplicateMethod {
        name: "DUPLICATE_METHOD",
        severity: Error,
        title: "Duplicate rpc",
        message: "{subject}: rpc `{name}` is declared more than once.",
        explanation: "Method names become generated client and server functions and must be unique.",
        repair: "Rename one of the methods, or remove the duplicate.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct T {}\nservice S {\n  rpc Do @1 (T) -> T;\n  rpc Do @2 (T) -> T;\n}\n", good: "namespace app;\nstruct T {}\nservice S {\n  rpc Do @1 (T) -> T;\n  rpc Undo @2 (T) -> T;\n}\n" },
    }
    DuplicateMethodOrdinal {
        name: "DUPLICATE_METHOD_ORDINAL",
        severity: Error,
        title: "Duplicate rpc ordinal",
        message: "{subject}: rpc ordinal {ordinal} is used more than once.",
        explanation: "Ordinals tag methods on the wire, so they must be unique inside the service.",
        repair: "Give one of the methods a free ordinal.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct T {}\nservice S {\n  rpc A @1 (T) -> T;\n  rpc B @1 (T) -> T;\n}\n", good: "namespace app;\nstruct T {}\nservice S {\n  rpc A @1 (T) -> T;\n  rpc B @2 (T) -> T;\n}\n" },
    }
    ThrowsNotUnion {
        name: "THROWS_NOT_UNION",
        severity: Error,
        title: "`throws` names no union",
        message: "{subject}: `throws {name}` is not a union.",
        explanation: "`throws` declares the failure union of a method, so the name must resolve to a union in this schema.",
        repair: "Declare the union, or remove `throws`.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct T {}\nstruct Fail {}\nservice S {\n  rpc Do @1 (T) -> T throws Fail;\n}\n", good: "namespace app;\nstruct T {}\nunion Fail {\n  1: NotFound {}\n}\nservice S {\n  rpc Do @1 (T) -> T throws Fail;\n}\n" },
    }
    JobOrdinalZero {
        name: "JOB_ORDINAL_ZERO",
        severity: Error,
        title: "Job ordinal 0",
        message: "{subject}: job ordinal 0 is not allowed, ordinals start at 1.",
        explanation: "Ordinals are stable wire tags for jobs; 0 is reserved as unset.",
        repair: "Renumber the job starting at 1.",
        fix: None,
        example: Pair { bad: "namespace app;\nqueue Q {\n  job J @0 { 1: id: uuid; };\n}\n", good: "namespace app;\nqueue Q {\n  job J @1 { 1: id: uuid; };\n}\n" },
    }
    DuplicateJob {
        name: "DUPLICATE_JOB",
        severity: Error,
        title: "Duplicate job",
        message: "{subject}: job `{name}` is declared more than once.",
        explanation: "Job names become generated payload types and must be unique.",
        repair: "Rename one of the jobs, or remove the duplicate.",
        fix: None,
        example: Pair { bad: "namespace app;\nqueue Q {\n  job J @1 { 1: id: uuid; };\n  job J @2 { 1: id: uuid; };\n}\n", good: "namespace app;\nqueue Q {\n  job J @1 { 1: id: uuid; };\n  job K @2 { 1: id: uuid; };\n}\n" },
    }
    DuplicateJobOrdinal {
        name: "DUPLICATE_JOB_ORDINAL",
        severity: Error,
        title: "Duplicate job ordinal",
        message: "{subject}: job ordinal {ordinal} is used more than once.",
        explanation: "Ordinals tag jobs on the wire, so they must be unique inside the queue.",
        repair: "Give one of the jobs a free ordinal.",
        fix: None,
        example: Pair { bad: "namespace app;\nqueue Q {\n  job A @1 { 1: id: uuid; };\n  job B @1 { 1: id: uuid; };\n}\n", good: "namespace app;\nqueue Q {\n  job A @1 { 1: id: uuid; };\n  job B @2 { 1: id: uuid; };\n}\n" },
    }
    DedupUnknownField {
        name: "DEDUP_UNKNOWN_FIELD",
        severity: Error,
        title: "`@dedup` names no field",
        message: "{subject}: `@dedup({field})` names no field of this job.",
        explanation: "`@dedup` suppresses duplicate jobs by a field of the job payload.",
        repair: "Use a field the job declares, or remove the annotation.",
        fix: Some("remove `@dedup`"),
        example: Pair { bad: "namespace app;\nqueue Q {\n  @dedup(missing)\n  job J @1 { 1: id: uuid; };\n}\n", good: "namespace app;\nqueue Q {\n  @dedup(id)\n  job J @1 { 1: id: uuid; };\n}\n" },
    }
    LeaseZero {
        name: "LEASE_ZERO",
        severity: Error,
        title: "`@lease` is 0",
        message: "{subject}: `@lease` must be positive.",
        explanation: "The lease is how long a worker may hold a job; 0 would hand it back immediately.",
        repair: "Use a positive duration such as `30s`.",
        fix: None,
        example: Pair { bad: "namespace app;\nqueue Q {\n  @lease(0s)\n  job J @1 { 1: id: uuid; };\n}\n", good: "namespace app;\nqueue Q {\n  @lease(30s)\n  job J @1 { 1: id: uuid; };\n}\n" },
    }
    DuplicateAnnotation {
        name: "DUPLICATE_ANNOTATION",
        severity: Error,
        title: "Repeated annotation",
        message: "{subject}: annotation `@{name}` is repeated.",
        explanation: "Each annotation appears at most once per declaration.",
        repair: "Keep one occurrence.",
        fix: Some("remove the repeated `@{name}`"),
        example: Pair { bad: "namespace app;\n@deprecated @deprecated\nstruct S {}\n", good: "namespace app;\n@deprecated\nstruct S {}\n" },
    }
    AnnotationNotAllowed {
        name: "ANNOTATION_NOT_ALLOWED",
        severity: Error,
        title: "Annotation not allowed here",
        message: "{subject}: annotation `@{name}` is not allowed on {slot}.",
        explanation: "`@deprecated` works everywhere; `@rename_all` on items; `@idempotent` on rpc; `@retries`, `@dedup` and `@lease` on jobs.",
        repair: "Move the annotation to a place that accepts it, or remove it.",
        fix: Some("remove `@{name}`"),
        example: Pair { bad: "namespace app;\nstruct S {\n  @idempotent\n  1: id: uuid;\n}\n", good: "namespace app;\nstruct S {\n  1: id: uuid;\n}\n" },
    }
    TableInService {
        name: "TABLE_IN_SERVICE",
        severity: Error,
        title: "Database type in an RPC signature",
        message: "{subject}: {kind} `{name}` is database-only and cannot be reached from a service.",
        explanation: "`table` and `queue` are emitted only inside the database module. Service inputs, outputs, thrown errors and every struct or union they reach must stay in the shared or RPC layer.",
        repair: "Use a `struct` or `enum` in the service signature, or move the database access behind the implementation.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct Req { 1: id: uuid; }\nservice S { rpc Get @1 (Req) -> Row; }\ntable Row pk=id { 1: id: uuid; }\n", good: "namespace app;\nstruct Req { 1: id: uuid; }\nstruct Row { 1: id: uuid; }\nservice S { rpc Get @1 (Req) -> Row; }\n" },
    }
    UnionInTable {
        name: "UNION_IN_TABLE",
        severity: Error,
        title: "RPC union stored in a table",
        message: "{subject}: union `{name}` is RPC-only and cannot be stored in a table or queue.",
        explanation: "Unions carry hidden fallback payloads for forward compatibility, which have no stable database representation. Use a `struct` or `enum` for persisted fields.",
        repair: "Replace the union with a `struct` or `enum`, or keep the union out of database declarations.",
        fix: None,
        example: Pair { bad: "namespace app;\nunion U { 1: A { 1: id: uuid; } }\ntable T pk=id { 1: id: uuid; 2: value: U; }\n", good: "namespace app;\nstruct U { 1: id: uuid; }\ntable T pk=id { 1: id: uuid; 2: value: U; }\n" },
    }
    GenericInTable {
        name: "GENERIC_IN_TABLE",
        severity: Error,
        title: "Generic struct stored in a table",
        message: "{subject}: generic struct `{name}` cannot be stored in a table or queue.",
        explanation: "A table row has one concrete layout. A generic struct would need monomorphized field ids and cannot be migrated as a single shape.",
        repair: "Declare a concrete struct with the fields the table stores.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct Box<T> { 1: value: T; }\ntable T pk=id { 1: id: uuid; 2: value: Box<u32>; }\n", good: "namespace app;\nstruct Box { 1: value: u32; }\ntable T pk=id { 1: id: uuid; 2: value: Box; }\n" },
    }
    MapKeyNotOrd {
        name: "MAP_KEY_NOT_ORD",
        severity: Error,
        title: "Map key is not ordered",
        message: "{subject}: map key `{ty}` is not an ordered primitive or enum.",
        explanation: "Maps are emitted as `BTreeMap`, so the key must implement `Ord`. Floating point and byte strings do not.",
        repair: "Use a string, an integer, `uuid`, `time` or an `enum` as the key.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct S { 1: values: {f64: u32}; }\n", good: "namespace app;\nstruct S { 1: values: {string: u32}; }\n" },
    }
    DuplicateTypeParam {
        name: "DUPLICATE_TYPE_PARAM",
        severity: Error,
        title: "Repeated type parameter",
        message: "{subject}: type parameter `{name}` is declared twice.",
        explanation: "Each type parameter of a generic struct needs a distinct name.",
        repair: "Rename one of the parameters.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct Box<T, T> { 1: value: T; }\n", good: "namespace app;\nstruct Box<T, U> { 1: value: T; 2: extra: U; }\n" },
    }
    GenericArity {
        name: "GENERIC_ARITY",
        severity: Error,
        title: "Wrong number of type arguments",
        message: "{subject}: `{name}` expects {expected} type arguments but {found} were given.",
        explanation: "A generic struct must be referenced with exactly as many type arguments as it declares parameters.",
        repair: "Add or remove type arguments to match the declaration.",
        fix: None,
        example: Pair { bad: "namespace app;\nstruct Page<T> { 1: items: [T]; }\nstruct S { 1: page: Page; }\n", good: "namespace app;\nstruct Page<T> { 1: items: [T]; }\nstruct S { 1: page: Page<u32>; }\n" },
    }
}
