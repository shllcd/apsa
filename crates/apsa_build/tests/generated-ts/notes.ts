import { CallError, CodecError, Reader, Writer, compareValues, readBool, readBytes, readF32, readF64, readI16, readI32, readI64, readI8, readList, readMap, readOption, readString, readTime, readU16, readU32, readU64, readU8, readUuid, writeBool, writeBytes, writeF32, writeF64, writeI16, writeI32, writeI64, writeI8, writeList, writeMap, writeOption, writeString, writeTime, writeU16, writeU32, writeU64, writeU8, writeUuid } from "./runtime";
import type { CallOptions, Transport } from "./runtime";
import { Page, PageReq, decodePage, encodePageReq } from "./common";

export const Visibility = {
    Private: 0,
    Public: 1,
} as const;

export type Visibility = (typeof Visibility)[keyof typeof Visibility] | (number & {});

export function encodeVisibility(value: Visibility, w: Writer): void {
    w.varint(BigInt(value) << 1n);
}

export function decodeVisibility(r: Reader): Visibility {
    const [tag, present] = r.tag();
    if (present) { r.skipFrame(); }
    return tag as Visibility;
}

export type NoteError =
    | { kind: 1; value: { id: string } }
    | { kind: 2; value: { limit: number } }
    | { kind: number; unknown: Uint8Array };


export function encodeNoteError(value: NoteError, w: Writer): void {
    switch (value.kind) {
        case 1: {
            const variant = value as { kind: 1; value: { id: string } };
            w.tag(1, true);
            const mask = 0n;
            w.frame(mask, (w) => {
                writeUuid(variant.value.id, w);
            });
            break;
        }
        case 2: {
            const variant = value as { kind: 2; value: { limit: number } };
            w.tag(2, true);
            const mask = 0n;
            w.frame(mask, (w) => {
                writeU32(variant.value.limit, w);
            });
            break;
        }
        default: {
            const unknown = value as { kind: number; unknown: Uint8Array };
            w.tag(unknown.kind, unknown.unknown.length > 0);
            w.bytes(unknown.unknown);
            break;
        }
    }
}

export function decodeNoteError(r: Reader): NoteError {
    const [tag, present] = r.tag();
    switch (tag) {
        case 1: {
            if (!present) { throw new CodecError("missing union payload"); }
            const body = r.frame().body;
            const value = {} as { id: string };
            value.id = readUuid(body);
            return { kind: 1, value };
        }
        case 2: {
            if (!present) { throw new CodecError("missing union payload"); }
            const body = r.frame().body;
            const value = {} as { limit: number };
            value.limit = readU32(body);
            return { kind: 2, value };
        }
        default: {
            if (present) {
                const start = r.position();
                r.skipFrame();
                return { kind: tag, unknown: r.slice(start, r.position()) };
            }
            return { kind: tag, unknown: new Uint8Array(0) };
        }
    }
}

export interface CreateNoteReq {
    title: string;
    visibility: Visibility;
    tags: Array<string>;
    body: Uint8Array;
}

export function encodeCreateNoteReq(value: CreateNoteReq, w: Writer): void {
    const mask = 0n;
    w.frame(mask, (w) => {
        writeString(value.title, w);
        encodeVisibility(value.visibility, w);
        writeList(value.tags, w, writeString);
        writeBytes(value.body, w);
    });
}

export function decodeCreateNoteReq(r: Reader): CreateNoteReq {
    const body = r.frame().body;
    const value = {} as CreateNoteReq;
    value.title = readString(body);
    value.visibility = body.isEmpty() ? Visibility.Private : decodeVisibility(body);
    value.tags = readList(body, readString);
    value.body = readBytes(body);
    return value;
}

export interface Note {
    id: string;
    title: string;
    visibility: Visibility;
    created: number;
    updated: number | null;
}

export function encodeNote(value: Note, w: Writer): void {
    let mask = 0n;
    if (value.updated !== null) { mask |= 1n << 0n; }
    w.frame(mask, (w) => {
        writeUuid(value.id, w);
        writeString(value.title, w);
        encodeVisibility(value.visibility, w);
        writeTime(value.created, w);
        writeTime(value.updated!, w);
    });
}

export function decodeNote(r: Reader): Note {
    const { body, mask } = r.frame();
    const value = {} as Note;
    value.id = readUuid(body);
    value.title = readString(body);
    value.visibility = body.isEmpty() ? Visibility.Private : decodeVisibility(body);
    value.created = readTime(body);
    value.updated = (mask & (1n << 0n)) !== 0n ? readTime(body) : null;
    return value;
}

export const NOTES_SERVICE = "notes.v1.Notes";

export async function notesList(transport: Transport, request: PageReq, options?: CallOptions): Promise<Page<Note>> {
    const w = new Writer();
    encodePageReq(request, w);
    const response = await transport({
        service: NOTES_SERVICE,
        method: "List",
        requestId: options?.requestId ?? null,
        timeoutMs: options?.timeoutMs ?? null,
        headers: options?.headers ?? {},
        body: w.finish(),
    }, { signal: options?.signal });
    if (response.error !== null) { throw response.error; }
    const reader = new Reader(response.body);
    return decodePage(reader, decodeNote);
}

export async function notesCreate(transport: Transport, request: CreateNoteReq, options?: CallOptions): Promise<Note> {
    const w = new Writer();
    encodeCreateNoteReq(request, w);
    const response = await transport({
        service: NOTES_SERVICE,
        method: "Create",
        requestId: options?.requestId ?? null,
        timeoutMs: options?.timeoutMs ?? null,
        headers: options?.headers ?? {},
        body: w.finish(),
    }, { signal: options?.signal });
    if (response.error !== null) {
        const error = response.error;
        if (
            error.detailType !== null
            && (error.detailType === "notes.v1.NoteError" || error.detailType.endsWith("::NoteError"))
            && error.detailPayload !== null
        ) {
            throw CallError.domain<NoteError>(decodeNoteError(new Reader(error.detailPayload)));
        }
        throw CallError.rpc<NoteError>(error);
    }
    const reader = new Reader(response.body);
    return decodeNote(reader);
}

export const notes = {
    list: notesList,
    create: notesCreate,
} as const;

