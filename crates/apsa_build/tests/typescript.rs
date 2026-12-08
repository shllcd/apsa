#![cfg(feature = "ts")]
#![expect(clippy::expect_used, reason = "test harness")]

use std::path::{Path, PathBuf};
use std::process::Command;

use std::collections::BTreeMap;

use apsa_build::{Compiler, Config};
use apsa_codec::{Decode, Encode, to_vec};
use uuid::Uuid;

#[derive(Encode, Decode)]
struct MirrorPageReq {
    limit: u32,
    cursor: Option<String>,
}

#[derive(Encode, Decode)]
enum MirrorVisibility {
    Private,
    Public,
}

#[derive(Encode, Decode)]
struct MirrorNote {
    id: Uuid,
    title: String,
    visibility: MirrorVisibility,
    created: u64,
    updated: Option<u64>,
}

#[derive(Encode, Decode)]
struct MirrorPage {
    items: Vec<MirrorNote>,
    next: Option<String>,
}

#[derive(Encode, Decode)]
struct MirrorNumbers {
    big: u64,
    signed: i64,
    ratio: f64,
    data: Vec<u8>,
    id: Uuid,
    at: u64,
    labels: BTreeMap<String, u32>,
}

fn generate(name: &str) -> PathBuf {
    let target = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("typescript-{name}"));
    let _ = std::fs::remove_dir_all(&target);
    let config = Config::new(target.join("rust"))
        .with_schema_root(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures"))
        .with_ts_dir(target.join("ts"));
    Compiler::new(config).expect("compiler").generate().expect("generate");
    target.join("ts")
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn available(program: &str) -> bool {
    Command::new(program).arg("--version").output().is_ok_and(|output| output.status.success())
}

fn note() -> MirrorNote {
    MirrorNote {
        id: Uuid::from_u128(0x018f_0000_0000_7000_8000_0000_0000_0001),
        title: "hello".to_owned(),
        visibility: MirrorVisibility::Public,
        created: 1_700_000_000_000,
        updated: Some(1_700_000_000_001),
    }
}

#[test]
fn codec_matches_generated_rust() {
    if !available("bun") {
        eprintln!("bun is not available; skipping TypeScript codec parity test");
        return;
    }
    let dir = generate("parity");
    let page_req = to_vec(&MirrorPageReq { limit: 5, cursor: Some("abc".to_owned()) });
    let note_value = note();
    let note_bytes = to_vec(&note_value);
    let page = to_vec(&MirrorPage { items: vec![note_value], next: Some("next".to_owned()) });
    let labels = BTreeMap::from([("z".to_owned(), 2u32), ("a".to_owned(), 1u32)]);
    let numbers_value = MirrorNumbers {
        big: u64::MAX,
        signed: i64::MIN,
        ratio: -1.5,
        data: vec![0, 255, 7],
        id: Uuid::from_u128(0x018f_0000_0000_7000_8000_0000_0000_0002),
        at: 1_700_000_000_000,
        labels,
    };
    let numbers = to_vec(&numbers_value);
    let script = r#"
import { decodeNote, encodeNote, Note, Visibility } from "./notes";
import { Page, decodePage, decodePageReq, encodePage, encodePageReq } from "./common";
import { decodeNumbers, encodeNumbers, Numbers } from "./numbers";
import { Reader, Writer } from "./runtime";

const [pageReqHex, noteHex, pageHex, numbersHex] = process.argv.slice(2);

function hex(bytes: Uint8Array): string {
    return Buffer.from(bytes).toString("hex");
}

const note: Note = {
    id: "018f0000-0000-7000-8000-000000000001",
    title: "hello",
    visibility: Visibility.Public,
    created: 1700000000000,
    updated: 1700000000001,
};

const noteWriter = new Writer();
encodeNote(note, noteWriter);
if (hex(noteWriter.finish()) !== noteHex) {
    throw new Error(`note bytes differ: ${hex(noteWriter.finish())} != ${noteHex}`);
}
const decodedNote = decodeNote(new Reader(noteWriter.finish()));
if (decodedNote.updated !== note.updated || decodedNote.title !== note.title) {
    throw new Error("note round trip failed");
}

const request = { limit: 5, cursor: "abc" };
const requestWriter = new Writer();
encodePageReq(request, requestWriter);
if (hex(requestWriter.finish()) !== pageReqHex) {
    throw new Error(`page request bytes differ: ${hex(requestWriter.finish())} != ${pageReqHex}`);
}
const decodedRequest = decodePageReq(new Reader(requestWriter.finish()));
if (decodedRequest.limit !== 5 || decodedRequest.cursor !== "abc") {
    throw new Error("page request round trip failed");
}

const page: Page<Note> = { items: [note], next: "next" };
const pageWriter = new Writer();
encodePage(page, pageWriter, encodeNote);
if (hex(pageWriter.finish()) !== pageHex) {
    throw new Error(`page bytes differ: ${hex(pageWriter.finish())} != ${pageHex}`);
}
const decodedPage = decodePage(new Reader(pageWriter.finish()), decodeNote);
if (decodedPage.items.length !== 1 || decodedPage.next !== "next") {
    throw new Error("page round trip failed");
}

const numbers: Numbers = {
    big: 18446744073709551615n,
    signed: -9223372036854775808n,
    ratio: -1.5,
    data: new Uint8Array([0, 255, 7]),
    id: "018f0000-0000-7000-8000-000000000002",
    at: 1700000000000,
    labels: new Map([["z", 2], ["a", 1]]),
};
const numbersWriter = new Writer();
encodeNumbers(numbers, numbersWriter);
if (hex(numbersWriter.finish()) !== numbersHex) {
    throw new Error(`numbers bytes differ: ${hex(numbersWriter.finish())} != ${numbersHex}`);
}
const decodedNumbers = decodeNumbers(new Reader(numbersWriter.finish()));
if (decodedNumbers.big !== numbers.big || decodedNumbers.signed !== numbers.signed) {
    throw new Error("bigint round trip failed");
}
if (decodedNumbers.id !== numbers.id || decodedNumbers.ratio !== numbers.ratio) {
    throw new Error("scalar round trip failed");
}
if (decodedNumbers.labels.get("a") !== 1 || decodedNumbers.labels.get("z") !== 2) {
    throw new Error("map round trip failed");
}

console.log("ok");
"#;
    let script_path = dir.join("parity.ts");
    std::fs::write(&script_path, script).expect("write script");
    let output = Command::new("bun")
        .arg(&script_path)
        .arg(hex(&page_req))
        .arg(hex(&note_bytes))
        .arg(hex(&page))
        .arg(hex(&numbers))
        .output()
        .expect("run bun");
    assert!(
        output.status.success(),
        "bun failed: {}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "ok");
}

#[test]
fn generated_typescript_typechecks() {
    if !available("deno") {
        eprintln!("deno is not available; skipping TypeScript type check");
        return;
    }
    let dir = generate("typecheck");
    let output = Command::new("deno").arg("check").arg("--sloppy-imports").arg("notes.ts").current_dir(&dir).output().expect("run deno");
    assert!(
        output.status.success(),
        "deno check failed: {}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn generated_files_are_stable() {
    let dir = generate("stable");
    let first = read_all(&dir);
    let dir = generate("stable");
    let second = read_all(&dir);
    assert_eq!(first, second);
}

fn read_all(dir: &Path) -> Vec<(String, String)> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).expect("read dir") {
        let entry = entry.expect("entry");
        let name = entry.file_name().to_string_lossy().into_owned();
        let contents = std::fs::read_to_string(entry.path()).expect("read file");
        files.push((name, contents));
    }
    files.sort();
    files
}

#[test]
fn generated_typescript_is_stable() {
    let dir = generate("snapshot");
    let files = read_all(&dir);
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/generated-ts");
    if std::env::var_os("APSA_UPDATE_GENERATED").is_some() {
        std::fs::create_dir_all(&root).expect("create generated dir");
        for (name, contents) in &files {
            std::fs::write(root.join(name), contents).expect("write generated fixture");
        }
    }
    for (name, contents) in &files {
        let expected = std::fs::read_to_string(root.join(name)).unwrap_or_else(|_| panic!("missing generated-ts/{name}"));
        assert_eq!(&expected, contents, "generated-ts/{name} is stale; rerun with APSA_UPDATE_GENERATED=1");
    }
}

#[test]
fn database_types_are_not_exported() {
    let dir = generate("reachability");
    let notes = std::fs::read_to_string(dir.join("notes.ts")).expect("notes.ts");
    let common = std::fs::read_to_string(dir.join("common.ts")).expect("common.ts");
    for forbidden in ["users", "posts", "NewRow", "Patch", "SendWelcome", "MakeThumbnail"] {
        assert!(!notes.contains(forbidden), "notes.ts must not mention {forbidden}");
        assert!(!common.contains(forbidden), "common.ts must not mention {forbidden}");
    }
    let blog = std::fs::read_to_string(dir.join("blog.ts")).expect("blog.ts");
    for forbidden in ["users", "posts", "NewRow", "Patch", "SendWelcome", "MakeThumbnail", "db"] {
        assert!(!blog.contains(forbidden), "blog.ts must not mention {forbidden}");
    }
}

#[test]
fn http_transport_uses_the_url_and_sends_no_routing_headers() {
    if !available("bun") {
        eprintln!("bun is not available; skipping TypeScript transport test");
        return;
    }
    let dir = generate("transport");
    let script = r#"
import { httpTransport } from "./runtime";

let captured: { url: string; headers: Record<string, string> } | null = null;
const transport = httpTransport({
    baseUrl: "https://example.test/api/",
    headers: { "x-app": "app" },
    fetch: async (url, init) => {
        captured = { url: String(url), headers: init?.headers as Record<string, string> };
        return new Response(new Uint8Array([1, 2]), { status: 200 });
    },
});
const response = await transport({
    service: "notes.v1.Notes",
    method: "List",
    requestId: "abc",
    timeoutMs: 50,
    headers: { "x-call": "call" },
    body: new Uint8Array([9]),
});
if (captured === null) {
    throw new Error("fetch was not called");
}
if (captured.url !== "https://example.test/api/notes.v1.Notes/List") {
    throw new Error(`unexpected url: ${captured.url}`);
}
for (const forbidden of ["x-apsa-service", "x-apsa-method", "x-apsa-method-id"]) {
    if (forbidden in captured.headers) {
        throw new Error(`forbidden header ${forbidden}`);
    }
}
if (captured.headers["x-app"] !== "app" || captured.headers["x-call"] !== "call") {
    throw new Error("headers were not merged");
}
if (captured.headers["x-apsa-request-id"] !== "abc" || captured.headers["x-apsa-timeout-ms"] !== "50") {
    throw new Error("request metadata headers are missing");
}
if (response.error !== null || response.body.length !== 2) {
    throw new Error("response body was not returned");
}
console.log("ok");
"#;
    let script_path = dir.join("transport.ts");
    std::fs::write(&script_path, script).expect("write script");
    let output = Command::new("bun").arg(&script_path).output().expect("run bun");
    assert!(
        output.status.success(),
        "bun failed: {}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "ok");
}

#[test]
fn unused_rpc_functions_are_tree_shaken() {
    if !available("bun") {
        eprintln!("bun is not available; skipping TypeScript tree-shaking test");
        return;
    }
    let dir = generate("tree-shake");
    std::fs::write(dir.join("entry.ts"), "import { notesList } from \"./notes\";\nexport { notesList };\n").expect("entry");
    let output = Command::new("bun")
        .arg("build")
        .arg("--target=bun")
        .arg("--minify")
        .arg("entry.ts")
        .arg("--outfile")
        .arg("bundle.js")
        .current_dir(&dir)
        .output()
        .expect("run bun build");
    assert!(
        output.status.success(),
        "bun build failed: {}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let bundle = std::fs::read_to_string(dir.join("bundle.js")).expect("bundle");
    assert!(bundle.contains("List"), "the used RPC must stay in the bundle");
    for unused in ["notesCreate", "notes.v1.NoteError", "CreateNoteReq"] {
        assert!(!bundle.contains(unused), "unused RPC artifact `{unused}` leaked into the bundle");
    }
}
