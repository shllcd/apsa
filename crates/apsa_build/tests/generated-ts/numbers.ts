import { CallError, CodecError, Reader, Writer, compareValues, readBool, readBytes, readF32, readF64, readI16, readI32, readI64, readI8, readList, readMap, readOption, readString, readTime, readU16, readU32, readU64, readU8, readUuid, writeBool, writeBytes, writeF32, writeF64, writeI16, writeI32, writeI64, writeI8, writeList, writeMap, writeOption, writeString, writeTime, writeU16, writeU32, writeU64, writeU8, writeUuid } from "./runtime";
import type { CallOptions, Transport } from "./runtime";

export interface Numbers {
    big: bigint;
    signed: bigint;
    ratio: number;
    data: Uint8Array;
    id: string;
    at: number;
    labels: Map<string, number>;
}

export function encodeNumbers(value: Numbers, w: Writer): void {
    const mask = 0n;
    w.frame(mask, (w) => {
        writeU64(value.big, w);
        writeI64(value.signed, w);
        writeF64(value.ratio, w);
        writeBytes(value.data, w);
        writeUuid(value.id, w);
        writeTime(value.at, w);
        writeMap(value.labels, w, writeString, writeU32);
    });
}

export function decodeNumbers(r: Reader): Numbers {
    const body = r.frame().body;
    const value = {} as Numbers;
    value.big = readU64(body);
    value.signed = readI64(body);
    value.ratio = readF64(body);
    value.data = readBytes(body);
    value.id = readUuid(body);
    value.at = readTime(body);
    value.labels = readMap(body, readString, readU32);
    return value;
}

export const NUMBERS_API_SERVICE = "numbers.NumbersApi";

export async function numbersApiEcho(transport: Transport, request: Numbers, options?: CallOptions): Promise<Numbers> {
    const w = new Writer();
    encodeNumbers(request, w);
    const response = await transport({
        service: NUMBERS_API_SERVICE,
        method: "Echo",
        requestId: options?.requestId ?? null,
        timeoutMs: options?.timeoutMs ?? null,
        headers: options?.headers ?? {},
        body: w.finish(),
    }, { signal: options?.signal });
    if (response.error !== null) { throw response.error; }
    const reader = new Reader(response.body);
    return decodeNumbers(reader);
}

export const numbersApi = {
    echo: numbersApiEcho,
} as const;

