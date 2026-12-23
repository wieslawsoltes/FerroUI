// The brotli decoder of a browser site packaged with brotli (#1550): decodes `<module>.wasm.br`
// while it downloads, for the loader of the page (ferroui-loader.js), which hands the decoded
// stream to `WebAssembly.instantiateStreaming`.
//
// `scripts/build-browser.sh --brotli` copies this file next to the host page with the module it
// wraps (`ferroui-brotli.wasm`, built from the crate of this directory by
// scripts/browser/brotli-decoder.mjs) and the licence of the decoding library
// (`ferroui-brotli.LICENSE.txt`). Where the browser has a native brotli `DecompressionStream`, the
// stream is decoded by the browser and `ferroui-brotli.wasm` is never fetched.
//
//   import { decodeStream } from "./ferroui-brotli.js";
//   const decoded = await decodeStream(response.body);           // a ReadableStream of the module
//
// The streaming interface is that of lib.rs: chunks of compressed bytes in, chunks of at most
// OUTPUT_CHUNK decoded bytes out, with the result codes of `BrotliStreamResultCode`. Each stream
// is decoded by an instance of its own, whose memory goes with it when the stream ends. Errors
// name what failed: a stream that is not brotli, bytes after its end, a stream that ends before
// its end (a truncated download).
//
// No imports; works in a page and in a worker.

export const BrotliStreamResultCode = Object.freeze({ ResultFailure: 0, ResultSuccess: 1, NeedsMoreInput: 2, NeedsMoreOutput: 3 });

// The size of the chunks of decoded bytes: the compiler of the page takes them as they come.
export const OUTPUT_CHUNK = 256 * 1024;

const DECODER = "ferroui-brotli.wasm";

// Whether the browser decodes brotli itself (`new DecompressionStream("brotli")`).
export function hasNativeBrotli() {
    try {
        new DecompressionStream("brotli");
        return true;
    } catch {
        return false;
    }
}

let compiled = null;

// The compiled decoder module, fetched and compiled once per page (or worker).
export function loadDecoder(address = new URL(`./${DECODER}`, import.meta.url)) {
    compiled ??= (async () => {
        const response = await fetch(address);
        if (!response.ok) { throw new Error(`the brotli decoder ${address} could not be loaded: ${response.status} ${response.statusText}`); }
        if (typeof WebAssembly.compileStreaming === "function" && response.headers.get("content-type")?.startsWith("application/wasm")) {
            return WebAssembly.compileStreaming(response);
        }
        return WebAssembly.compile(await response.arrayBuffer());
    })();
    compiled.catch(() => { compiled = null; });
    return compiled;
}

// One brotli stream, decoded by an instance of the decoder module of its own.
export class BrotliDecStream {
    #exports;
    #stream;

    constructor(module) {
        this.#exports = new WebAssembly.Instance(module, {}).exports;
        this.#stream = this.#exports.ferroui_brotli_new();
    }

    // Decodes as much of `input` as `outputSize` bytes of output hold: `{ buf, code, input_offset }`,
    // the decoded bytes (a copy), the result code and the bytes of `input` read.
    dec(input, outputSize = OUTPUT_CHUNK) {
        if (this.#exports === null) { throw new Error("the brotli stream was freed"); }
        const e = this.#exports;
        const at = e.ferroui_brotli_input(this.#stream, input.byteLength);
        new Uint8Array(e.memory.buffer, at, input.byteLength).set(input);
        const code = e.ferroui_brotli_decode(this.#stream, input.byteLength, outputSize);
        const written = e.ferroui_brotli_output_len(this.#stream);
        const buf = new Uint8Array(e.memory.buffer, e.ferroui_brotli_output(this.#stream), written).slice();
        return { buf, code, input_offset: e.ferroui_brotli_input_used(this.#stream) };
    }

    // Copies `input` into WASM memory once and drains all output chunks in O(N) without re-copying.
    feedChunk(input, out, outputSize = OUTPUT_CHUNK) {
        if (this.#exports === null) { throw new Error("the brotli stream was freed"); }
        const e = this.#exports;
        if (typeof e.ferroui_brotli_decode_next !== "function") {
            let offset = 0;
            let code;
            do {
                const result = this.dec(input.subarray(offset), outputSize);
                code = result.code;
                offset += result.input_offset;
                if (result.buf.byteLength > 0) { out(result.buf); }
            } while (code === BrotliStreamResultCode.NeedsMoreOutput);
            return code;
        }
        const at = e.ferroui_brotli_input(this.#stream, input.byteLength);
        new Uint8Array(e.memory.buffer, at, input.byteLength).set(input);
        let code;
        do {
            code = e.ferroui_brotli_decode_next(this.#stream, outputSize);
            const written = e.ferroui_brotli_output_len(this.#stream);
            if (written > 0) {
                out(new Uint8Array(e.memory.buffer, e.ferroui_brotli_output(this.#stream), written).slice());
            }
        } while (code === BrotliStreamResultCode.NeedsMoreOutput);
        return code;
    }

    // Frees the stream and drops the instance, and with it the memory it grew to.
    free() {
        if (this.#exports === null) { return; }
        this.#exports.ferroui_brotli_free(this.#stream);
        this.#exports = null;
    }
}

// Feeds one chunk to `decoder`, handing every decoded piece to `out`. Returns the last result code;
// throws on a failure.
function feed(decoder, input, out) {
    const code = decoder.feedChunk(input, out);
    if (code === BrotliStreamResultCode.ResultFailure) {
        throw new Error("the data is not a valid brotli stream, or bytes follow the end of the stream");
    }
    return code;
}

// A TransformStream from brotli bytes to decoded bytes, with the decoder module `module`.
export function brotliTransform(module) {
    let decoder = new BrotliDecStream(module);
    let finished = false;
    const release = () => { decoder?.free(); decoder = null; };
    return new TransformStream({
        transform(chunk, controller) {
            const input = chunk instanceof Uint8Array ? chunk : new Uint8Array(chunk);
            if (finished) {
                if (input.byteLength > 0) { release(); controller.error(new Error("bytes follow the end of the brotli stream")); }
                return;
            }
            try {
                finished = feed(decoder, input, (piece) => controller.enqueue(piece)) === BrotliStreamResultCode.ResultSuccess;
                if (finished) { release(); }
            } catch (error) {
                release();
                controller.error(error);
            }
        },
        flush(controller) {
            release();
            if (!finished) { controller.error(new Error("the brotli stream ends before its end (a truncated download?)")); }
        },
        cancel() { release(); }
    });
}

// The decoded bytes of `bytes`, all at once (a browser without streams in fetch or TransformStream).
// `module` is the compiled decoder module (default: `loadDecoder()`).
export async function decompress(bytes, { native = hasNativeBrotli(), module } = {}) {
    if (native) {
        return new Uint8Array(await new Response(new Blob([bytes]).stream().pipeThrough(new DecompressionStream("brotli"))).arrayBuffer());
    }
    const decoder = new BrotliDecStream(module ?? await loadDecoder());
    const pieces = [];
    let length = 0;
    try {
        const code = feed(decoder, bytes, (piece) => { pieces.push(piece); length += piece.byteLength; });
        if (code !== BrotliStreamResultCode.ResultSuccess) { throw new Error("the brotli stream ends before its end (a truncated download?)"); }
    } finally {
        decoder.free();
    }
    const decoded = new Uint8Array(length);
    let at = 0;
    for (const piece of pieces) { decoded.set(piece, at); at += piece.byteLength; }
    return decoded;
}

// A ReadableStream of the decoded bytes of the brotli stream `body`: the native decoder of the
// browser when it has one, the decoder module (`module`, default: `loadDecoder()`) otherwise.
export async function decodeStream(body, { native = hasNativeBrotli(), module } = {}) {
    if (native) { return body.pipeThrough(new DecompressionStream("brotli")); }
    return body.pipeThrough(brotliTransform(module ?? await loadDecoder()));
}
