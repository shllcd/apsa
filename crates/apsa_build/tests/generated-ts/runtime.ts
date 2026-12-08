export class CodecError extends Error {}

export class Writer {
    private readonly buffer: number[] = [];

    byte(value: number): void {
        this.buffer.push(value & 0xff);
    }

    bytes(value: Uint8Array): void {
        for (const byte of value) {
            this.buffer.push(byte);
        }
    }

    varint(value: bigint): void {
        let remaining = BigInt.asUintN(64, value);
        while (remaining >= 0x80n) {
            this.buffer.push(Number(remaining & 0x7fn) | 0x80);
            remaining >>= 7n;
        }
        this.buffer.push(Number(remaining));
    }

    zigzag(value: bigint): void {
        this.varint((value << 1n) ^ (value >> 63n));
    }

    tag(index: number, present: boolean): void {
        this.varint((BigInt(index) << 1n) | (present ? 1n : 0n));
    }

    frame(mask: bigint, body: (w: Writer) => void): void {
        const start = this.buffer.length;
        this.buffer.push(0);
        if (mask !== 0n) {
            this.varint(mask);
        }
        body(this);
        const length = BigInt(this.buffer.length - start - 1);
        const header = (length << 1n) | (mask !== 0n ? 1n : 0n);
        this.buffer.splice(start, 1, ...encodeVarint(header));
    }

    finish(): Uint8Array {
        return new Uint8Array(this.buffer);
    }
}

export function encodeVarint(value: bigint): number[] {
    let remaining = BigInt.asUintN(64, value);
    const out: number[] = [];
    while (remaining >= 0x80n) {
        out.push(Number(remaining & 0x7fn) | 0x80);
        remaining >>= 7n;
    }
    out.push(Number(remaining));
    return out;
}

export function varintLen(value: bigint): number {
    return encodeVarint(value).length;
}

export class Reader {
    private offset = 0;

    constructor(private readonly buffer: Uint8Array) {}

    isEmpty(): boolean {
        return this.offset >= this.buffer.length;
    }

    position(): number {
        return this.offset;
    }

    slice(start: number, end: number): Uint8Array {
        return this.buffer.slice(start, end);
    }

    byte(): number {
        if (this.offset >= this.buffer.length) {
            throw new CodecError("unexpected end of input");
        }
        return this.buffer[this.offset++];
    }

    bytes(length: number): Uint8Array {
        if (this.offset + length > this.buffer.length) {
            throw new CodecError("length exceeds remaining input");
        }
        const value = this.buffer.slice(this.offset, this.offset + length);
        this.offset += length;
        return value;
    }

    varint(): bigint {
        let value = 0n;
        let shift = 0n;
        for (;;) {
            const byte = this.byte();
            value |= BigInt(byte & 0x7f) << shift;
            if ((byte & 0x80) === 0) {
                return BigInt.asUintN(64, value);
            }
            shift += 7n;
        }
    }

    zigzag(): bigint {
        const raw = this.varint();
        return BigInt.asIntN(64, (raw >> 1n) ^ -(raw & 1n));
    }

    tag(): [number, boolean] {
        const raw = this.varint();
        return [Number(raw >> 1n), (raw & 1n) === 1n];
    }

    frame(): { body: Reader; mask: bigint } {
        const header = this.varint();
        const length = Number(header >> 1n);
        const body = new Reader(this.bytes(length));
        const mask = (header & 1n) === 1n ? body.varint() : 0n;
        return { body, mask };
    }

    skipFrame(): void {
        this.frame();
    }
}

export function compareValues(left: any, right: any): number {
    if (left === right) {
        return 0;
    }
    return left < right ? -1 : 1;
}

export function writeBool(value: boolean, w: Writer): void {
    w.byte(value ? 1 : 0);
}

export function readBool(r: Reader): boolean {
    const byte = r.byte();
    if (byte === 0) {
        return false;
    }
    if (byte === 1) {
        return true;
    }
    throw new CodecError("invalid bool");
}

export function writeU8(value: number, w: Writer): void {
    w.byte(value);
}

export function readU8(r: Reader): number {
    return r.byte();
}

export function writeI8(value: number, w: Writer): void {
    w.byte(value & 0xff);
}

export function readI8(r: Reader): number {
    return (r.byte() << 24) >> 24;
}

export function writeU16(value: number, w: Writer): void {
    w.varint(BigInt(value));
}

export function readU16(r: Reader): number {
    return Number(r.varint());
}

export function writeU32(value: number, w: Writer): void {
    w.varint(BigInt(value));
}

export function readU32(r: Reader): number {
    return Number(r.varint());
}

export function writeU64(value: bigint, w: Writer): void {
    w.varint(value);
}

export function readU64(r: Reader): bigint {
    return r.varint();
}

export function writeI16(value: number, w: Writer): void {
    w.zigzag(BigInt(value));
}

export function readI16(r: Reader): number {
    return Number(r.zigzag());
}

export function writeI32(value: number, w: Writer): void {
    w.zigzag(BigInt(value));
}

export function readI32(r: Reader): number {
    return Number(r.zigzag());
}

export function writeI64(value: bigint, w: Writer): void {
    w.zigzag(value);
}

export function readI64(r: Reader): bigint {
    return r.zigzag();
}

export function writeF32(value: number, w: Writer): void {
    const bytes = new Uint8Array(4);
    new DataView(bytes.buffer).setFloat32(0, value, true);
    w.bytes(bytes);
}

export function readF32(r: Reader): number {
    const bytes = r.bytes(4);
    return new DataView(bytes.buffer, bytes.byteOffset, 4).getFloat32(0, true);
}

export function writeF64(value: number, w: Writer): void {
    const bytes = new Uint8Array(8);
    new DataView(bytes.buffer).setFloat64(0, value, true);
    w.bytes(bytes);
}

export function readF64(r: Reader): number {
    const bytes = r.bytes(8);
    return new DataView(bytes.buffer, bytes.byteOffset, 8).getFloat64(0, true);
}

export function writeString(value: string, w: Writer): void {
    const bytes = new TextEncoder().encode(value);
    w.varint(BigInt(bytes.length));
    w.bytes(bytes);
}

export function readString(r: Reader): string {
    const length = Number(r.varint());
    return new TextDecoder().decode(r.bytes(length));
}

export function writeBytes(value: Uint8Array, w: Writer): void {
    w.varint(BigInt(value.length));
    w.bytes(value);
}

export function readBytes(r: Reader): Uint8Array {
    const length = Number(r.varint());
    return r.bytes(length);
}

export function writeUuid(value: string, w: Writer): void {
    const hex = value.replace(/-/g, "");
    if (hex.length !== 32) {
        throw new CodecError("invalid uuid");
    }
    for (let index = 0; index < 32; index += 2) {
        w.byte(Number.parseInt(hex.slice(index, index + 2), 16));
    }
}

export function readUuid(r: Reader): string {
    const bytes = r.bytes(16);
    const hex = [...bytes].map((byte) => byte.toString(16).padStart(2, "0")).join("");
    return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}

export function writeTime(value: number, w: Writer): void {
    w.varint(BigInt(Math.trunc(value)));
}

export function readTime(r: Reader): number {
    return Number(r.varint());
}

export function writeList<T>(value: readonly T[], w: Writer, encode: (item: T, w: Writer) => void): void {
    w.varint(BigInt(value.length));
    for (const item of value) {
        encode(item, w);
    }
}

export function readList<T>(r: Reader, decode: (r: Reader) => T): T[] {
    const count = Number(r.varint());
    const out: T[] = [];
    for (let index = 0; index < count; index += 1) {
        out.push(decode(r));
    }
    return out;
}

export function writeMap<K, V>(value: Map<K, V>, w: Writer, encodeKey: (key: K, w: Writer) => void, encodeValue: (value: V, w: Writer) => void): void {
    const entries = [...value.entries()].sort((left, right) => compareValues(left[0], right[0]));
    w.varint(BigInt(entries.length));
    for (const [key, item] of entries) {
        encodeKey(key, w);
        encodeValue(item, w);
    }
}

export function readMap<K, V>(r: Reader, decodeKey: (r: Reader) => K, decodeValue: (r: Reader) => V): Map<K, V> {
    const count = Number(r.varint());
    const out = new Map<K, V>();
    for (let index = 0; index < count; index += 1) {
        out.set(decodeKey(r), decodeValue(r));
    }
    return out;
}

export function writeOption<T>(value: T | null, w: Writer, encode: (value: T, w: Writer) => void): void {
    if (value === null) {
        w.byte(0);
    } else {
        w.byte(1);
        encode(value, w);
    }
}

export function readOption<T>(r: Reader, decode: (r: Reader) => T): T | null {
    return readBool(r) ? decode(r) : null;
}

export interface CallOptions {
    requestId?: string;
    timeoutMs?: number;
    headers?: Record<string, string>;
    signal?: AbortSignal;
}

export interface TransportOptions {
    signal?: AbortSignal;
}

export type Transport = (request: WireRequest, options?: TransportOptions) => Promise<WireResponse>;

export interface HttpTransportConfig {
    baseUrl: string;
    headers?: Record<string, string>;
    fetch?: typeof fetch;
}

export class ApsaError extends Error {
    constructor(
        readonly code: number,
        message: string,
        readonly retryAfterMs: number | null = null,
        readonly detailType: string | null = null,
        readonly detailPayload: Uint8Array | null = null,
    ) {
        super(message);
    }
}

export class CallError<E> extends Error {
    private constructor(readonly rpc: ApsaError | null, readonly domain: E | null) {
        super(rpc !== null ? rpc.message : "domain error");
    }

    static domain<E>(error: E): CallError<E> {
        return new CallError<E>(null, error);
    }

    static rpc<E>(error: ApsaError): CallError<E> {
        return new CallError<E>(error, null);
    }
}

export interface WireRequest {
    service: string;
    method: string;
    requestId: string | null;
    timeoutMs: number | null;
    headers: Record<string, string>;
    body: Uint8Array;
}

export interface WireResponse {
    headers: Record<string, string>;
    body: Uint8Array;
    error: ApsaError | null;
}

export function httpTransport(config: HttpTransportConfig): Transport {
    return async (request, options) => {
        const headers: Record<string, string> = {
            "content-type": "application/apsa",
            "accept": "application/apsa",
            ...config.headers,
            ...request.headers,
        };
        if (request.requestId !== null) {
            headers["x-apsa-request-id"] = request.requestId;
        }
        if (request.timeoutMs !== null) {
            headers["x-apsa-timeout-ms"] = String(request.timeoutMs);
        }
        const baseUrl = config.baseUrl.replace(/\/+$/, "");
        const url = `${baseUrl}/${request.service}/${request.method}`;
        const send = config.fetch ?? fetch;
        const response = await send(url, { method: "POST", headers, body: new Uint8Array(request.body), signal: options?.signal });
        const body = new Uint8Array(await response.arrayBuffer());
        if (response.ok) {
            return { headers: {}, body, error: null };
        }
        const code = Number(response.headers.get("x-apsa-code") ?? "10");
        const message = response.headers.get("x-apsa-message") ?? response.statusText;
        const retryAfter = response.headers.get("x-apsa-retry-after-ms");
        const detailType = response.headers.get("x-apsa-detail-type");
        return {
            headers: {},
            body: new Uint8Array(0),
            error: new ApsaError(
                code,
                message,
                retryAfter === null ? null : Number(retryAfter),
                detailType,
                detailType === null ? null : body,
            ),
        };
    };
}
