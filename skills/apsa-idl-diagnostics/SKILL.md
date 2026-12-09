---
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

## STRAY_SLASH

**`/` opens no comment** · severity `error`

> `/` here starts neither a line comment nor a block comment.

`data` keys: none

Automatic fix: no

Apsa has two comment forms: `//` for the rest of the line and `/* … */` for a block. A bare `/` is not part of the grammar.

**Repair:** Write `//` for a line comment, `/* */` for a block comment, or drop the `/`.

Before:

```apsa
namespace app;
/ note
```

After:

```apsa
namespace app;
// note
```

## UNTERMINATED_COMMENT

**Block comment never closes** · severity `error`

> The block comment opened here is never closed.

`data` keys: none

Automatic fix: no

Every `/*` must be matched by `*/`. The lexer consumed the rest of the file looking for it.

**Repair:** Close the comment with `*/`.

Before:

```apsa
namespace app;
/* note
```

After:

```apsa
namespace app;
/* note */
```

## UNEXPECTED_CHARACTER

**Character outside the grammar** · severity `error`

> `{character}` is not part of the Apsa grammar.

`data` keys: `character`

Automatic fix: no

The lexer accepts identifiers, numbers, strings, comments and a fixed set of punctuation. Any other character stops the parse.

**Repair:** Remove the character, quote it as part of a string, or move it into a comment.

Before:

```apsa
namespace app;
table T pk=id {
  1: id: uuid;
}
#
```

After:

```apsa
namespace app;
table T pk=id {
  1: id: uuid;
}
```

## UNKNOWN_ESCAPE

**Escape the grammar does not define** · severity `error`

> `\{escape}` is not an escape Apsa defines.

`data` keys: `escape`

Automatic fix: no

Strings accept `\\`, `\"`, `\n`, `\t` and `\r` only.

**Repair:** Use one of the defined escapes, or write a plain backslash as `\\`.

Before:

```apsa
namespace app;
@deprecated("line\xbreak")
struct S {}
```

After:

```apsa
namespace app;
@deprecated("line\nbreak")
struct S {}
```

## UNTERMINATED_STRING

**String literal never closes** · severity `error`

> The string literal opened here has no closing `"`.

`data` keys: none

Automatic fix: no

A string runs from `"` to the next unescaped `"` and cannot span lines.

**Repair:** Add the closing `"`.

Before:

```apsa
namespace app;
@deprecated("old
struct S {}
```

After:

```apsa
namespace app;
@deprecated("old")
struct S {}
```

## EXPECTED_KEYWORD

**Expected a keyword** · severity `error`

> Expected the keyword `{keyword}` here, found {found}.

`data` keys: `found`, `keyword`

Automatic fix: no

This position of the grammar is fixed: it starts with a literal keyword such as `namespace`, `pk`, `key`, `to`, `max` or `rpc`.

**Repair:** Write the keyword the grammar requires, or remove whatever took its place.

Before:

```apsa
namespace app;
table T { 1: id: uuid; }
```

After:

```apsa
namespace app;
table T pk=id { 1: id: uuid; }
```

## EXPECTED_TOKEN

**Expected punctuation** · severity `error`

> Expected {token} here, found {found}.

`data` keys: `found`, `token`

Automatic fix: no

The declaration has the right words but is missing punctuation the grammar requires, such as `;`, `:`, `=` or `}`.

**Repair:** Insert the missing punctuation at this position.

Before:

```apsa
namespace app;
table T pk=id {
  1 id: uuid;
}
```

After:

```apsa
namespace app;
table T pk=id {
  1: id: uuid;
}
```

## EXPECTED_IDENTIFIER

**Expected a name** · severity `error`

> Expected an identifier here, found {found}.

`data` keys: `found`

Automatic fix: no

Names start with an ASCII letter or `_` and continue with letters, digits and `_`.

**Repair:** Write the name this position declares or refers to.

Before:

```apsa
namespace app;
struct 1S {}
```

After:

```apsa
namespace app;
struct S1 {}
```

## EXPECTED_STRING

**Expected a string literal** · severity `error`

> Expected a string literal here, found {found}.

`data` keys: `found`

Automatic fix: no

Import paths and `@deprecated` reasons are quoted strings.

**Repair:** Wrap the text in `"`.

Before:

```apsa
namespace app;
import user;
```

After:

```apsa
namespace app;
import "user";
```

## EXPECTED_NUMBER

**Expected a number** · severity `error`

> Expected a number here, found {found}.

`data` keys: `found`

Automatic fix: no

Field ids, variant values, ordinals, sizes, durations and `@retries` take a number.

**Repair:** Write a decimal number.

Before:

```apsa
namespace app;
table T pk=id {
  id: id: uuid;
}
```

After:

```apsa
namespace app;
table T pk=id {
  1: id: uuid;
}
```

## EXPECTED_INTEGER

**Expected a plain integer** · severity `error`

> Expected a plain integer here, found `{text}`.

`data` keys: `text`

Automatic fix: no

Field ids, variant ids and ordinals are unsigned integers; `1.5`, `1KiB` and `5s` are not.

**Repair:** Write digits only.

Before:

```apsa
namespace app;
table T pk=id {
  1.5: id: uuid;
}
```

After:

```apsa
namespace app;
table T pk=id {
  1: id: uuid;
}
```

## NUMBER_RANGE

**Number does not fit** · severity `error`

> `{text}` does not fit in {kind}.

`data` keys: `kind`, `text`

Automatic fix: no

Field ids and union variant ids are `u16`, enum values and `@retries` are `u32`.

**Repair:** Use a value inside the range of the target type.

Before:

```apsa
namespace app;
table T pk=id {
  70000: id: uuid;
}
```

After:

```apsa
namespace app;
table T pk=id {
  700: id: uuid;
}
```

## EXPECTED_ITEM

**Expected a declaration** · severity `error`

> Expected `struct`, `table`, `enum`, `union`, `service` or `queue` here, found {found}.

`data` keys: `found`

Automatic fix: no

A schema is a namespace declaration, optional imports, and a list of items. Nothing else is allowed at the top level.

**Repair:** Start the item with one of the declaration keywords.

Before:

```apsa
namespace app;
thing S {}
```

After:

```apsa
namespace app;
struct S {}
```

## EXPECTED_STRUCT_MEMBER

**Expected a field or `reserved`** · severity `error`

> Expected a field or `reserved` here, found {found}.

`data` keys: `found`

Automatic fix: no

A struct body holds numbered fields and `reserved` id lists only.

**Repair:** Write `<id>: <name>: <type>;` or `reserved <id>, …;`.

Before:

```apsa
namespace app;
struct S {
  name: str;
}
```

After:

```apsa
namespace app;
struct S {
  1: name: str;
}
```

## EXPECTED_TABLE_MEMBER

**Expected a table member** · severity `error`

> Expected a field id, `reserved`, `reference`, `index` or `bucket` here, found {found}.

`data` keys: `found`

Automatic fix: no

A table body holds numbered fields, `reserved` id lists, `reference`, `index` and `bucket` declarations.

**Repair:** Start the member with a field id or one of the member keywords.

Before:

```apsa
namespace app;
table T pk=id {
  ref a to B(id);
}
```

After:

```apsa
namespace app;
table A pk=id {
  1: id: uuid;
}

table T pk=id {
  1: id: uuid;
  reference id to A(id);
}
```

## EXPECTED_ENUM_BACKING

**Enum backing must be u8, u16 or u32** · severity `error`

> An enum backing type is `u8`, `u16` or `u32`; found {found}.

`data` keys: `found`

Automatic fix: no

The backing type bounds variant values and is part of the wire representation.

**Repair:** Write one of `u8`, `u16` or `u32` after the colon.

Before:

```apsa
namespace app;
enum E : i32 {
  A = 0,
}
```

After:

```apsa
namespace app;
enum E : u8 {
  A = 0,
}
```

## EXPECTED_TYPE

**Expected a type** · severity `error`

> Expected a type here, found {found}.

`data` keys: `found`

Automatic fix: no

Types are primitives (`bool`, `u32`, `uuid`, `time`, `bytes`, `string`, `str(max=…)`, `vec<T, max=…>`), `[T]`, `{K: V}`, a declared item name and an optional `?`.

**Repair:** Write a type.

Before:

```apsa
namespace app;
struct S {
  1: name str;
}
```

After:

```apsa
namespace app;
struct S {
  1: name: str;
}
```

## EXPECTED_DEFAULT

**Expected a default value** · severity `error`

> Expected a default value here, found {found}.

`data` keys: `found`

Automatic fix: no

A default is a number, a string, `true`, `false`, `default` for the type default, or `Enum.Variant`.

**Repair:** Write one of the default forms, or remove the `=`.

Before:

```apsa
namespace app;
struct S {
  1: n: u8 = ;
}
```

After:

```apsa
namespace app;
struct S {
  1: n: u8 = 0;
}
```

## UNKNOWN_ANNOTATION

**Unknown annotation** · severity `error`

> `@{name}` is not an Apsa annotation.

`data` keys: `name`

Automatic fix: no

Apsa defines `@idempotent`, `@deprecated`, `@rename_all`, `@retries`, `@dedup` and `@lease`.

**Repair:** Use one of the defined annotations, or remove it.

Before:

```apsa
namespace app;
@cached
struct S {}
```

After:

```apsa
namespace app;
@deprecated
struct S {}
```

## UNKNOWN_RENAME_RULE

**Unknown rename rule** · severity `error`

> `{rule}` is not a rename rule.

`data` keys: `rule`

Automatic fix: no

`@rename_all` accepts `camelCase`, `PascalCase`, `snake_case`, `SCREAMING_SNAKE_CASE` and `kebab-case`.

**Repair:** Write one of the five rules.

Before:

```apsa
namespace app;
@rename_all(Upper)
struct S {}
```

After:

```apsa
namespace app;
@rename_all(PascalCase)
struct S {}
```

## INVALID_NUMBER

**Malformed number** · severity `error`

> `{text}` is not a valid {kind}.

`data` keys: `kind`, `text`

Automatic fix: no

The lexer accepted the text as a number but it does not parse as the expected kind, usually because of a doubled separator.

**Repair:** Rewrite the number.

Before:

```apsa
namespace app;
struct S {
  1: n: u8 = 1..5;
}
```

After:

```apsa
namespace app;
struct S {
  1: n: u8 = 1;
}
```

## INVALID_SIZE

**Malformed size** · severity `error`

> `{text}` is not a valid size.

`data` keys: `text`

Automatic fix: no

Sizes are digits with an optional `B`, `KiB`, `MiB` or `GiB` suffix.

**Repair:** Write digits, optionally followed by a unit.

Before:

```apsa
namespace app;
struct S {
  1: s: str(max=KiB);
}
```

After:

```apsa
namespace app;
struct S {
  1: s: str(max=1KiB);
}
```

## UNKNOWN_SIZE_UNIT

**Unknown size unit** · severity `error`

> `{text}` uses a size unit Apsa does not define.

`data` keys: `text`

Automatic fix: no

Size units are `B`, `KiB`, `MiB` and `GiB`, optionally shortened to `Ki`, `Mi` and `Gi`.

**Repair:** Use one of the defined units.

Before:

```apsa
namespace app;
struct S {
  1: s: str(max=4KB);
}
```

After:

```apsa
namespace app;
struct S {
  1: s: str(max=4KiB);
}
```

## SIZE_TOO_LARGE

**Size overflows u64** · severity `error`

> `{text}` is too large to be a size.

`data` keys: `text`

Automatic fix: no

Sizes are bytes in a `u64`; the value multiplied by its unit must fit.

**Repair:** Use a smaller size.

Before:

```apsa
namespace app;
struct S {
  1: s: str(max=99999999999999999999GiB);
}
```

After:

```apsa
namespace app;
struct S {
  1: s: str(max=1GiB);
}
```

## INVALID_DURATION

**Malformed duration** · severity `error`

> `{text}` is not a valid duration.

`data` keys: `text`

Automatic fix: no

Durations are digits followed by `ms`, `s`, `m` or `h`.

**Repair:** Write digits followed by a unit.

Before:

```apsa
namespace app;
queue Q {
  @lease(m)
  job J @1 { 1: id: uuid; };
}
```

After:

```apsa
namespace app;
queue Q {
  @lease(1m)
  job J @1 { 1: id: uuid; };
}
```

## UNKNOWN_DURATION_UNIT

**Unknown duration unit** · severity `error`

> `{text}` uses a duration unit Apsa does not define.

`data` keys: `text`

Automatic fix: no

`@lease` accepts `ms`, `s`, `m` and `h`.

**Repair:** Use one of the four units.

Before:

```apsa
namespace app;
queue Q {
  @lease(5d)
  job J @1 { 1: id: uuid; };
}
```

After:

```apsa
namespace app;
queue Q {
  @lease(5m)
  job J @1 { 1: id: uuid; };
}
```

## DURATION_TOO_LARGE

**Duration overflows u64** · severity `error`

> `{text}` is too large to be a duration.

`data` keys: `text`

Automatic fix: no

Durations are milliseconds in a `u64`; the value multiplied by its unit must fit.

**Repair:** Use a smaller duration.

Before:

```apsa
namespace app;
queue Q {
  @lease(99999999999999999999h)
  job J @1 { 1: id: uuid; };
}
```

After:

```apsa
namespace app;
queue Q {
  @lease(1h)
  job J @1 { 1: id: uuid; };
}
```

## METADATA_NOT_ALLOWED

**Doc comment or annotation on a member that takes none** · severity `error`

> `{member}` takes no doc comment and no annotation.

`data` keys: `member`

Automatic fix: no

`reserved`, `reference`, `index` and `bucket` are table bookkeeping; only fields, item declarations, rpc and job carry documentation and annotations.

**Repair:** Move the doc comment or annotation to the field it describes, or remove it.

Before:

```apsa
namespace app;
table T pk=id {
  1: id: uuid;
  @deprecated
  index by_id (id);
}
```

After:

```apsa
namespace app;
table T pk=id {
  1: id: uuid;
  index by_id (id);
}
```

## NAMESPACE_INVALID

**Malformed namespace** · severity `error`

> Namespace `{namespace}` must be dot-separated lowercase identifiers.

`data` keys: `namespace`

Automatic fix: no

A namespace segment starts with a lowercase ASCII letter and continues with lowercase letters, digits and `_`. Segments are joined by `.`.

**Repair:** Rewrite the namespace, for example `app.v1`.

Before:

```apsa
namespace App.V1;
```

After:

```apsa
namespace app.v1;
```

## DUPLICATE_IMPORT

**Duplicate import** · severity `error`

> `{path}` is imported more than once.

`data` keys: `path`

Automatic fix: no

Each import path can appear once per schema.

**Repair:** Remove the repeated import.

Before:

```apsa
namespace app;
import "user";
import "user";
```

After:

```apsa
namespace app;
import "user";
```

## DUPLICATE_ITEM

**Duplicate declaration** · severity `error`

> {subject} is declared more than once.

`data` keys: `subject`

Automatic fix: no

Item names are unique across structs, tables, enums, unions, services and queues.

**Repair:** Rename one of the declarations, or remove the duplicate.

Before:

```apsa
namespace app;
struct S {}
struct S {}
```

After:

```apsa
namespace app;
struct S {}
struct Other {}
```

## FIELD_ID_ZERO

**Field id 0** · severity `error`

> {subject}: field id 0 is not allowed, ids start at 1.

`data` keys: `subject`

Automatic fix: no

Field ids are stable wire tags; 0 is reserved as unset.

**Repair:** Renumber the field starting at 1.

Before:

```apsa
namespace app;
struct S {
  0: name: str;
}
```

After:

```apsa
namespace app;
struct S {
  1: name: str;
}
```

## DUPLICATE_FIELD_ID

**Duplicate field id** · severity `error`

> {subject}: field id {id} is used more than once.

`data` keys: `id`, `subject`

Automatic fix: no

Ids tag fields on the wire, so two fields with the same id would be indistinguishable.

**Repair:** Give one of the fields a free id.

Before:

```apsa
namespace app;
struct S {
  1: a: str;
  1: b: str;
}
```

After:

```apsa
namespace app;
struct S {
  1: a: str;
  2: b: str;
}
```

## DUPLICATE_FIELD_NAME

**Duplicate field name** · severity `error`

> {subject}: field `{name}` is declared more than once.

`data` keys: `name`, `subject`

Automatic fix: no

Field names are generated into struct fields, so they must be unique inside the type.

**Repair:** Rename one of the fields.

Before:

```apsa
namespace app;
struct S {
  1: a: str;
  2: a: str;
}
```

After:

```apsa
namespace app;
struct S {
  1: a: str;
  2: b: str;
}
```

## FIELD_ID_RESERVED

**Field uses a reserved id** · severity `error`

> {subject}: field `{name}` uses reserved id {id}.

`data` keys: `id`, `name`, `subject`

Automatic fix: no

`reserved` keeps removed ids from being reused, so their tags never change meaning.

**Repair:** Give the field a free id, or drop the id from `reserved`.

Before:

```apsa
namespace app;
struct S {
  1: a: str;
  reserved 2;
  2: b: str;
}
```

After:

```apsa
namespace app;
struct S {
  1: a: str;
  reserved 2;
  3: b: str;
}
```

## RESERVED_ID_ZERO

**Reserved id 0** · severity `error`

> {subject}: reserved id 0 is not allowed, ids start at 1.

`data` keys: `subject`

Automatic fix: no

Field ids start at 1, so reserving 0 reserves nothing.

**Repair:** Remove 0 from the list.

Before:

```apsa
namespace app;
struct S {
  1: a: str;
  reserved 0;
}
```

After:

```apsa
namespace app;
struct S {
  1: a: str;
  reserved 2;
}
```

## DUPLICATE_RESERVED_ID

**Duplicate reserved id** · severity `error`

> {subject}: reserved id {id} is listed more than once.

`data` keys: `id`, `subject`

Automatic fix: no

The list is a set; a repeated id has no effect and hides a likely typo.

**Repair:** Remove the repetition.

Before:

```apsa
namespace app;
struct S {
  1: a: str;
  reserved 2, 2;
}
```

After:

```apsa
namespace app;
struct S {
  1: a: str;
  reserved 2, 3;
}
```

## UNKNOWN_TYPE

**Unknown type** · severity `error`

> {subject}: unknown type `{name}`.

`data` keys: `name`, `subject`

Automatic fix: no

A name is either a primitive or a struct, table, enum or union declared in this schema. Dotted names are resolved through imports and are not checked.

**Repair:** Declare the type, import the schema that declares it, or fix the spelling.

Before:

```apsa
namespace app;
struct S {
  1: a: Author;
}
```

After:

```apsa
namespace app;
struct Author {}
struct S {
  1: a: Author;
}
```

## NOT_A_DATA_TYPE

**Service or queue used as a type** · severity `error`

> {subject}: `{name}` is a {kind}, which cannot be used as a data type.

`data` keys: `kind`, `name`, `subject`

Automatic fix: no

Only structs, tables, enums and unions describe values. Services and queues describe calls and jobs.

**Repair:** Use the request or response struct of the service instead.

Before:

```apsa
namespace app;
service Api {}
struct S {
  1: a: Api;
}
```

After:

```apsa
namespace app;
struct Api {}
struct S {
  1: a: Api;
}
```

## NESTED_OPTIONAL

**Optional wraps optional** · severity `error`

> {subject}: optional cannot wrap optional (`{ty}`).

`data` keys: `subject`, `ty`

Automatic fix: yes

`T??` has the same meaning as `T?`, so the extra `?` is always a mistake.

**Repair:** Collapse the type to a single `?`.

Before:

```apsa
namespace app;
struct S {
  1: a: str? ?;
}
```

After:

```apsa
namespace app;
struct S {
  1: a: str?;
}
```

## VEC_MAX_ZERO

**Vector max is 0** · severity `error`

> {subject}: `vec` needs `max` greater than 0.

`data` keys: `subject`

Automatic fix: no

`max` bounds the element count; 0 would allow no elements at all.

**Repair:** Raise `max` to at least 1.

Before:

```apsa
namespace app;
struct S {
  1: a: vec<str, max=0>;
}
```

After:

```apsa
namespace app;
struct S {
  1: a: vec<str, max=1>;
}
```

## STR_MAX_ZERO

**String max is 0** · severity `error`

> {subject}: `str` needs `max` greater than 0.

`data` keys: `subject`

Automatic fix: no

`max` bounds the byte length; 0 would allow the empty string only.

**Repair:** Raise `max` to at least 1, or use `string` when the length is unbounded.

Before:

```apsa
namespace app;
struct S {
  1: a: str(max=0);
}
```

After:

```apsa
namespace app;
struct S {
  1: a: str(max=1);
}
```

## DEFAULT_TYPE_MISMATCH

**Default does not fit the type** · severity `error`

> {subject}: the default value does not fit type `{ty}`.

`data` keys: `subject`, `ty`

Automatic fix: yes

A default must be a value the type can hold: a fitting integer, a string for `str`/`string`, a boolean for `bool`, or an `Enum.Variant` for an enum.

**Repair:** Use a value the type accepts, or drop the default.

Before:

```apsa
namespace app;
struct S {
  1: n: u8 = 300;
}
```

After:

```apsa
namespace app;
struct S {
  1: n: u8 = 30;
}
```

## UNKNOWN_ENUM_VARIANT

**Default names no variant** · severity `error`

> {subject}: default `{path}` names no variant of enum `{name}`.

`data` keys: `name`, `path`, `subject`

Automatic fix: no

Enum defaults are written `Enum.Variant` and the variant must exist.

**Repair:** Use an existing variant, or declare it.

Before:

```apsa
namespace app;
enum E : u8 { A = 0 }
struct S {
  1: e: E = E.B;
}
```

After:

```apsa
namespace app;
enum E : u8 { A = 0 }
struct S {
  1: e: E = E.A;
}
```

## TABLE_PRIMARY_KEY_UNKNOWN

**Primary key is not a field** · severity `error`

> {subject}: primary key `{key}` is not a field of this table.

`data` keys: `key`, `subject`

Automatic fix: no

`pk=` names the field that identifies a row; it must be declared in the same table.

**Repair:** Point `pk=` at an existing field, or declare the field.

Before:

```apsa
namespace app;
table T pk=missing {
  1: id: uuid;
}
```

After:

```apsa
namespace app;
table T pk=id {
  1: id: uuid;
}
```

## DUPLICATE_INDEX

**Duplicate index** · severity `error`

> {subject}: index `{name}` is declared more than once.

`data` keys: `name`, `subject`

Automatic fix: no

Index names are unique inside a table because they name generated accessors.

**Repair:** Rename one of the indexes, or remove the duplicate.

Before:

```apsa
namespace app;
table T pk=id {
  1: id: uuid;
  index by_id (id);
  index by_id (id);
}
```

After:

```apsa
namespace app;
table T pk=id {
  1: id: uuid;
  index by_id (id);
  index by_other (id);
}
```

## INDEX_UNKNOWN_FIELD

**Index names no field** · severity `error`

> {subject}: index `{name}` refers to unknown field `{field}`.

`data` keys: `field`, `name`, `subject`

Automatic fix: no

An index can only cover fields declared in the same table.

**Repair:** Fix the field name, or declare the field.

Before:

```apsa
namespace app;
table T pk=id {
  1: id: uuid;
  index by_slug (slug);
}
```

After:

```apsa
namespace app;
table T pk=id {
  1: id: uuid;
  2: slug: str;
  index by_slug (slug);
}
```

## INDEX_SCALAR_MULTI

**`[]` on a scalar field** · severity `error`

> {subject}: index `{name}` marks scalar field `{field}` as multi.

`data` keys: `field`, `name`, `subject`

Automatic fix: no

`field[]` indexes every element of a list or vector; a scalar has no elements.

**Repair:** Drop the `[]`, or make the field `[T]` or `vec<T, max=…>`.

Before:

```apsa
namespace app;
table T pk=id {
  1: id: uuid;
  index by_id (id[]);
}
```

After:

```apsa
namespace app;
table T pk=id {
  1: id: uuid;
  index by_id (id);
}
```

## INDEX_KEY_NOT_ORDERABLE

**Index key is not orderable** · severity `error`

> {subject}: index `{name}` uses field `{field}`, whose type cannot be ordered.

`data` keys: `field`, `name`, `subject`

Automatic fix: no

Rows are sorted by encoded key bytes, so key parts must be scalars, enums or optional scalars; structs, unions, maps and lists cannot be key parts.

**Repair:** Index an orderable field, or change the field's type.

Before:

```apsa
namespace app;
struct Meta {
  1: value: str;
}
table T pk=id {
  1: id: uuid;
  2: meta: Meta;
  index by_meta (meta);
}
```

After:

```apsa
namespace app;
table T pk=id {
  1: id: uuid;
  2: name: str;
  index by_name (name);
}
```

## TABLE_PRIMARY_KEY_NOT_ORDERABLE

**Primary key is not orderable** · severity `error`

> {subject}: primary key `{key}` has a type that cannot be ordered.

`data` keys: `key`, `subject`

Automatic fix: no

Rows are sorted by encoded key bytes, so the primary key must be a scalar, an enum or an optional scalar.

**Repair:** Use an orderable field as the primary key.

Before:

```apsa
namespace app;
struct Meta {
  1: value: str;
}
table T pk=meta {
  1: meta: Meta;
}
```

After:

```apsa
namespace app;
table T pk=id {
  1: id: uuid;
}
```

## DUPLICATE_BUCKET

**Duplicate bucket** · severity `error`

> {subject}: bucket `{name}` is declared more than once.

`data` keys: `name`, `subject`

Automatic fix: no

Bucket names are unique inside a table because they name generated accessors.

**Repair:** Rename one of the buckets, or remove the duplicate.

Before:

```apsa
namespace app;
table T pk=id {
  1: id: uuid;
  bucket body key=id;
  bucket body key=id;
}
```

After:

```apsa
namespace app;
table T pk=id {
  1: id: uuid;
  bucket body key=id;
  bucket head key=id;
}
```

## BUCKET_UNKNOWN_KEY

**Bucket names no field** · severity `error`

> {subject}: bucket `{name}` uses unknown field `{field}` as key.

`data` keys: `field`, `name`, `subject`

Automatic fix: no

`key=` names the field that identifies the row a bucket belongs to; it must be declared in the same table.

**Repair:** Fix the key field, or declare the field.

Before:

```apsa
namespace app;
table T pk=id {
  1: id: uuid;
  bucket body key=missing;
}
```

After:

```apsa
namespace app;
table T pk=id {
  1: id: uuid;
  bucket body key=id;
}
```

## BUCKET_EMPTY

**Bucket max size is 0** · severity `error`

> {subject}: bucket `{name}` has `max=0`.

`data` keys: `name`, `subject`

Automatic fix: no

`max` bounds the stored bytes; 0 stores nothing while still reserving the declaration.

**Repair:** Give the bucket a positive `max`, or remove the bucket.

Before:

```apsa
namespace app;
table T pk=id {
  1: id: uuid;
  bucket body key=id max=0;
}
```

After:

```apsa
namespace app;
table T pk=id {
  1: id: uuid;
  bucket body key=id max=1MiB;
}
```

## DUPLICATE_REFERENCE

**Field referenced twice** · severity `error`

> {subject}: field `{field}` has more than one reference.

`data` keys: `field`, `subject`

Automatic fix: no

A reference maps a field to another table's row; a second mapping for the same field is ambiguous.

**Repair:** Remove one of the references.

Before:

```apsa
namespace app;
table A pk=id {
  1: id: uuid;
}
table T pk=id {
  1: id: uuid;
  2: a: uuid;
  reference a to A(id);
  reference a to A(id);
}
```

After:

```apsa
namespace app;
table A pk=id {
  1: id: uuid;
}
table T pk=id {
  1: id: uuid;
  2: a: uuid;
  reference a to A(id);
}
```

## REFERENCE_FIELD_UNKNOWN

**Reference names no field** · severity `error`

> {subject}: reference uses unknown field `{field}`.

`data` keys: `field`, `subject`

Automatic fix: no

The first name in a reference is a field of the table that declares it.

**Repair:** Fix the field name, or declare the field.

Before:

```apsa
namespace app;
table A pk=id {
  1: id: uuid;
}
table T pk=id {
  1: id: uuid;
  reference a to A(id);
}
```

After:

```apsa
namespace app;
table A pk=id {
  1: id: uuid;
}
table T pk=id {
  1: id: uuid;
  2: a: uuid;
  reference a to A(id);
}
```

## REFERENCE_TARGET_NOT_TABLE

**Reference target is not a table** · severity `error`

> {subject}: reference target `{table}` is not a table.

`data` keys: `subject`, `table`

Automatic fix: no

References point at rows, so only tables can be targets. Dotted names are resolved through imports and are not checked.

**Repair:** Point the reference at a table, or declare one.

Before:

```apsa
namespace app;
struct A {}
table T pk=id {
  1: id: uuid;
  2: a: uuid;
  reference a to A(id);
}
```

After:

```apsa
namespace app;
table A pk=id {
  1: id: uuid;
}
table T pk=id {
  1: id: uuid;
  2: a: uuid;
  reference a to A(id);
}
```

## REFERENCE_KEY_UNKNOWN

**Target table has no such field** · severity `error`

> {subject}: table `{table}` has no field `{key}` to reference.

`data` keys: `key`, `subject`, `table`

Automatic fix: no

The name in parentheses is a field of the target table, usually its primary key.

**Repair:** Use a field the target table declares.

Before:

```apsa
namespace app;
table A pk=id {
  1: id: uuid;
}
table T pk=id {
  1: id: uuid;
  2: a: uuid;
  reference a to A(missing);
}
```

After:

```apsa
namespace app;
table A pk=id {
  1: id: uuid;
}
table T pk=id {
  1: id: uuid;
  2: a: uuid;
  reference a to A(id);
}
```

## DUPLICATE_ENUM_VARIANT

**Duplicate variant** · severity `error`

> {subject}: variant `{name}` is declared more than once.

`data` keys: `name`, `subject`

Automatic fix: no

Variant names become constants and must be unique inside the enum.

**Repair:** Rename one of the variants, or remove the duplicate.

Before:

```apsa
namespace app;
enum E : u8 {
  A = 0,
  A = 1,
}
```

After:

```apsa
namespace app;
enum E : u8 {
  A = 0,
  B = 1,
}
```

## DUPLICATE_ENUM_VALUE

**Duplicate variant value** · severity `error`

> {subject}: value {value} is used by more than one variant.

`data` keys: `subject`, `value`

Automatic fix: no

Enum variants are distinct wire values; two names for one value make decoding ambiguous.

**Repair:** Give the variant a free value.

Before:

```apsa
namespace app;
enum E : u8 {
  A = 0,
  B = 0,
}
```

After:

```apsa
namespace app;
enum E : u8 {
  A = 0,
  B = 1,
}
```

## ENUM_VALUE_BACKING

**Variant value does not fit the backing type** · severity `error`

> {subject}: variant `{name}` value {value} does not fit backing type `{backing}`.

`data` keys: `backing`, `name`, `subject`, `value`

Automatic fix: no

The backing type bounds the values the enum can encode.

**Repair:** Lower the value, or widen the backing type.

Before:

```apsa
namespace app;
enum E : u8 {
  A = 300,
}
```

After:

```apsa
namespace app;
enum E : u16 {
  A = 300,
}
```

## UNION_VARIANT_ID_ZERO

**Union variant id 0** · severity `error`

> {subject}: variant id 0 is not allowed, ids start at 1.

`data` keys: `subject`

Automatic fix: no

Variant ids are stable wire tags; 0 is reserved as unset.

**Repair:** Renumber the variant starting at 1.

Before:

```apsa
namespace app;
union U {
  0: None {}
}
```

After:

```apsa
namespace app;
union U {
  1: None {}
}
```

## DUPLICATE_UNION_VARIANT_ID

**Duplicate union variant id** · severity `error`

> {subject}: variant id {id} is used more than once.

`data` keys: `id`, `subject`

Automatic fix: no

Variant ids tag variants on the wire, so they must be unique.

**Repair:** Give one of the variants a free id.

Before:

```apsa
namespace app;
union U {
  1: A {}
  1: B {}
}
```

After:

```apsa
namespace app;
union U {
  1: A {}
  2: B {}
}
```

## DUPLICATE_UNION_VARIANT

**Duplicate union variant** · severity `error`

> {subject}: variant `{name}` is declared more than once.

`data` keys: `name`, `subject`

Automatic fix: no

Variant names become generated types and must be unique inside the union.

**Repair:** Rename one of the variants, or remove the duplicate.

Before:

```apsa
namespace app;
union U {
  1: A {}
  2: A {}
}
```

After:

```apsa
namespace app;
union U {
  1: A {}
  2: B {}
}
```

## METHOD_ORDINAL_ZERO

**RPC ordinal 0** · severity `error`

> {subject}: rpc ordinal 0 is not allowed, ordinals start at 1.

`data` keys: `subject`

Automatic fix: no

Ordinals are stable wire tags for methods; 0 is reserved as unset.

**Repair:** Renumber the rpc starting at 1.

Before:

```apsa
namespace app;
struct T {}
service S {
  rpc Do @0 (T) -> T;
}
```

After:

```apsa
namespace app;
struct T {}
service S {
  rpc Do @1 (T) -> T;
}
```

## DUPLICATE_METHOD

**Duplicate rpc** · severity `error`

> {subject}: rpc `{name}` is declared more than once.

`data` keys: `name`, `subject`

Automatic fix: no

Method names become generated client and server functions and must be unique.

**Repair:** Rename one of the methods, or remove the duplicate.

Before:

```apsa
namespace app;
struct T {}
service S {
  rpc Do @1 (T) -> T;
  rpc Do @2 (T) -> T;
}
```

After:

```apsa
namespace app;
struct T {}
service S {
  rpc Do @1 (T) -> T;
  rpc Undo @2 (T) -> T;
}
```

## DUPLICATE_METHOD_ORDINAL

**Duplicate rpc ordinal** · severity `error`

> {subject}: rpc ordinal {ordinal} is used more than once.

`data` keys: `ordinal`, `subject`

Automatic fix: no

Ordinals tag methods on the wire, so they must be unique inside the service.

**Repair:** Give one of the methods a free ordinal.

Before:

```apsa
namespace app;
struct T {}
service S {
  rpc A @1 (T) -> T;
  rpc B @1 (T) -> T;
}
```

After:

```apsa
namespace app;
struct T {}
service S {
  rpc A @1 (T) -> T;
  rpc B @2 (T) -> T;
}
```

## THROWS_NOT_UNION

**`throws` names no union** · severity `error`

> {subject}: `throws {name}` is not a union.

`data` keys: `name`, `subject`

Automatic fix: no

`throws` declares the failure union of a method, so the name must resolve to a union in this schema.

**Repair:** Declare the union, or remove `throws`.

Before:

```apsa
namespace app;
struct T {}
struct Fail {}
service S {
  rpc Do @1 (T) -> T throws Fail;
}
```

After:

```apsa
namespace app;
struct T {}
union Fail {
  1: NotFound {}
}
service S {
  rpc Do @1 (T) -> T throws Fail;
}
```

## JOB_ORDINAL_ZERO

**Job ordinal 0** · severity `error`

> {subject}: job ordinal 0 is not allowed, ordinals start at 1.

`data` keys: `subject`

Automatic fix: no

Ordinals are stable wire tags for jobs; 0 is reserved as unset.

**Repair:** Renumber the job starting at 1.

Before:

```apsa
namespace app;
queue Q {
  job J @0 { 1: id: uuid; };
}
```

After:

```apsa
namespace app;
queue Q {
  job J @1 { 1: id: uuid; };
}
```

## DUPLICATE_JOB

**Duplicate job** · severity `error`

> {subject}: job `{name}` is declared more than once.

`data` keys: `name`, `subject`

Automatic fix: no

Job names become generated payload types and must be unique.

**Repair:** Rename one of the jobs, or remove the duplicate.

Before:

```apsa
namespace app;
queue Q {
  job J @1 { 1: id: uuid; };
  job J @2 { 1: id: uuid; };
}
```

After:

```apsa
namespace app;
queue Q {
  job J @1 { 1: id: uuid; };
  job K @2 { 1: id: uuid; };
}
```

## DUPLICATE_JOB_ORDINAL

**Duplicate job ordinal** · severity `error`

> {subject}: job ordinal {ordinal} is used more than once.

`data` keys: `ordinal`, `subject`

Automatic fix: no

Ordinals tag jobs on the wire, so they must be unique inside the queue.

**Repair:** Give one of the jobs a free ordinal.

Before:

```apsa
namespace app;
queue Q {
  job A @1 { 1: id: uuid; };
  job B @1 { 1: id: uuid; };
}
```

After:

```apsa
namespace app;
queue Q {
  job A @1 { 1: id: uuid; };
  job B @2 { 1: id: uuid; };
}
```

## DEDUP_UNKNOWN_FIELD

**`@dedup` names no field** · severity `error`

> {subject}: `@dedup({field})` names no field of this job.

`data` keys: `field`, `subject`

Automatic fix: yes

`@dedup` suppresses duplicate jobs by a field of the job payload.

**Repair:** Use a field the job declares, or remove the annotation.

Before:

```apsa
namespace app;
queue Q {
  @dedup(missing)
  job J @1 { 1: id: uuid; };
}
```

After:

```apsa
namespace app;
queue Q {
  @dedup(id)
  job J @1 { 1: id: uuid; };
}
```

## LEASE_ZERO

**`@lease` is 0** · severity `error`

> {subject}: `@lease` must be positive.

`data` keys: `subject`

Automatic fix: no

The lease is how long a worker may hold a job; 0 would hand it back immediately.

**Repair:** Use a positive duration such as `30s`.

Before:

```apsa
namespace app;
queue Q {
  @lease(0s)
  job J @1 { 1: id: uuid; };
}
```

After:

```apsa
namespace app;
queue Q {
  @lease(30s)
  job J @1 { 1: id: uuid; };
}
```

## DUPLICATE_ANNOTATION

**Repeated annotation** · severity `error`

> {subject}: annotation `@{name}` is repeated.

`data` keys: `name`, `subject`

Automatic fix: yes

Each annotation appears at most once per declaration.

**Repair:** Keep one occurrence.

Before:

```apsa
namespace app;
@deprecated @deprecated
struct S {}
```

After:

```apsa
namespace app;
@deprecated
struct S {}
```

## ANNOTATION_NOT_ALLOWED

**Annotation not allowed here** · severity `error`

> {subject}: annotation `@{name}` is not allowed on {slot}.

`data` keys: `name`, `slot`, `subject`

Automatic fix: yes

`@deprecated` works everywhere; `@rename_all` on items; `@idempotent` on rpc; `@retries`, `@dedup` and `@lease` on jobs.

**Repair:** Move the annotation to a place that accepts it, or remove it.

Before:

```apsa
namespace app;
struct S {
  @idempotent
  1: id: uuid;
}
```

After:

```apsa
namespace app;
struct S {
  1: id: uuid;
}
```

## TABLE_IN_SERVICE

**Database type in an RPC signature** · severity `error`

> {subject}: {kind} `{name}` is database-only and cannot be reached from a service.

`data` keys: `kind`, `name`, `subject`

Automatic fix: no

`table` and `queue` are emitted only inside the database module. Service inputs, outputs, thrown errors and every struct or union they reach must stay in the shared or RPC layer.

**Repair:** Use a `struct` or `enum` in the service signature, or move the database access behind the implementation.

Before:

```apsa
namespace app;
struct Req { 1: id: uuid; }
service S { rpc Get @1 (Req) -> Row; }
table Row pk=id { 1: id: uuid; }
```

After:

```apsa
namespace app;
struct Req { 1: id: uuid; }
struct Row { 1: id: uuid; }
service S { rpc Get @1 (Req) -> Row; }
```

## UNION_IN_TABLE

**RPC union stored in a table** · severity `error`

> {subject}: union `{name}` is RPC-only and cannot be stored in a table or queue.

`data` keys: `name`, `subject`

Automatic fix: no

Unions carry hidden fallback payloads for forward compatibility, which have no stable database representation. Use a `struct` or `enum` for persisted fields.

**Repair:** Replace the union with a `struct` or `enum`, or keep the union out of database declarations.

Before:

```apsa
namespace app;
union U { 1: A { 1: id: uuid; } }
table T pk=id { 1: id: uuid; 2: value: U; }
```

After:

```apsa
namespace app;
struct U { 1: id: uuid; }
table T pk=id { 1: id: uuid; 2: value: U; }
```

## GENERIC_IN_TABLE

**Generic struct stored in a table** · severity `error`

> {subject}: generic struct `{name}` cannot be stored in a table or queue.

`data` keys: `name`, `subject`

Automatic fix: no

A table row has one concrete layout. A generic struct would need monomorphized field ids and cannot be migrated as a single shape.

**Repair:** Declare a concrete struct with the fields the table stores.

Before:

```apsa
namespace app;
struct Box<T> { 1: value: T; }
table T pk=id { 1: id: uuid; 2: value: Box<u32>; }
```

After:

```apsa
namespace app;
struct Box { 1: value: u32; }
table T pk=id { 1: id: uuid; 2: value: Box; }
```

## MAP_KEY_NOT_ORD

**Map key is not ordered** · severity `error`

> {subject}: map key `{ty}` is not an ordered primitive or enum.

`data` keys: `subject`, `ty`

Automatic fix: no

Maps are emitted as `BTreeMap`, so the key must implement `Ord`. Floating point and byte strings do not.

**Repair:** Use a string, an integer, `uuid`, `time` or an `enum` as the key.

Before:

```apsa
namespace app;
struct S { 1: values: {f64: u32}; }
```

After:

```apsa
namespace app;
struct S { 1: values: {string: u32}; }
```

## DUPLICATE_TYPE_PARAM

**Repeated type parameter** · severity `error`

> {subject}: type parameter `{name}` is declared twice.

`data` keys: `name`, `subject`

Automatic fix: no

Each type parameter of a generic struct needs a distinct name.

**Repair:** Rename one of the parameters.

Before:

```apsa
namespace app;
struct Box<T, T> { 1: value: T; }
```

After:

```apsa
namespace app;
struct Box<T, U> { 1: value: T; 2: extra: U; }
```

## GENERIC_ARITY

**Wrong number of type arguments** · severity `error`

> {subject}: `{name}` expects {expected} type arguments but {found} were given.

`data` keys: `expected`, `found`, `name`, `subject`

Automatic fix: no

A generic struct must be referenced with exactly as many type arguments as it declares parameters.

**Repair:** Add or remove type arguments to match the declaration.

Before:

```apsa
namespace app;
struct Page<T> { 1: items: [T]; }
struct S { 1: page: Page; }
```

After:

```apsa
namespace app;
struct Page<T> { 1: items: [T]; }
struct S { 1: page: Page<u32>; }
```
