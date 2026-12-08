import { CallError, CodecError, Reader, Writer, compareValues, readBool, readBytes, readF32, readF64, readI16, readI32, readI64, readI8, readList, readMap, readOption, readString, readTime, readU16, readU32, readU64, readU8, readUuid, writeBool, writeBytes, writeF32, writeF64, writeI16, writeI32, writeI64, writeI8, writeList, writeMap, writeOption, writeString, writeTime, writeU16, writeU32, writeU64, writeU8, writeUuid } from "./runtime";
import type { CallOptions, Transport } from "./runtime";

export interface Page<T> {
    items: Array<T>;
    next: string | null;
}

export function encodePage<T>(value: Page<T>, w: Writer, encodeT: (value: T, w: Writer) => void): void {
    let mask = 0n;
    if (value.next !== null) { mask |= 1n << 0n; }
    w.frame(mask, (w) => {
        writeList(value.items, w, encodeT);
        writeString(value.next!, w);
    });
}

export function decodePage<T>(r: Reader, decodeT: (r: Reader) => T): Page<T> {
    const { body, mask } = r.frame();
    const value = {} as Page<T>;
    value.items = readList(body, decodeT);
    value.next = (mask & (1n << 0n)) !== 0n ? readString(body) : null;
    return value;
}

export interface PageReq {
    limit: number;
    cursor: string | null;
}

export function encodePageReq(value: PageReq, w: Writer): void {
    let mask = 0n;
    if (value.cursor !== null) { mask |= 1n << 0n; }
    w.frame(mask, (w) => {
        writeU32(value.limit, w);
        writeString(value.cursor!, w);
    });
}

export function decodePageReq(r: Reader): PageReq {
    const { body, mask } = r.frame();
    const value = {} as PageReq;
    value.limit = body.isEmpty() ? 50 : readU32(body);
    value.cursor = (mask & (1n << 0n)) !== 0n ? readString(body) : null;
    return value;
}

