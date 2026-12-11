// Tests of the brotli decoder of sites packaged with brotli (#1550; src/Browser/FerroUI.Browser.Brotli),
// in Node.js: the module as scripts/browser/brotli-decoder.mjs builds it, through ferroui-brotli.js.
//
//   node scripts/browser/tests/brotli_decoder.test.mjs [<file>...] [--prebuilt <ferroui_browser_brotli.wasm>]
//
// Each file given (the WebAssembly modules of a built site, for example) is compressed with Node's
// zlib at quality 11, decoded through the streaming path in the chunks a download gives and in one
// buffer, and compared byte for byte; the throughput of the decoder module is printed. Without
// files, generated data of a few kinds and sizes is used. Also: chunks of one byte, the result codes,
// a truncated stream, bytes after the end and data that is not brotli fail with an error that says
// so, the large window of brotli, and the native DecompressionStream of the runtime when it has one.
// Builds the decoder with cargo unless --prebuilt names a module.
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import zlib from "node:zlib";
import { pathToFileURL } from "node:url";
import { write } from "../brotli-decoder.mjs";

const argv = process.argv.slice(2);
let prebuilt;
const files = [];
for (let i = 0; i < argv.length; i++) {
    if (argv[i] === "--prebuilt") prebuilt = path.resolve(argv[++i]);
    else files.push(path.resolve(argv[i]));
}

const directory = fs.mkdtempSync(path.join(os.tmpdir(), "ferroui-brotli-decoder-"));
let failures = 0;
try {
    const size = write(directory, { prebuilt });
    console.log(`decoder module: ${(size.raw / 1000).toFixed(1)} kB, ${(size.gzip / 1000).toFixed(1)} kB with gzip`);
    const brotli = await import(pathToFileURL(path.join(directory, "ferroui-brotli.js")).href);
    const module = await WebAssembly.compile(fs.readFileSync(path.join(directory, "ferroui-brotli.wasm")));
    const { BrotliDecStream, BrotliStreamResultCode, brotliTransform, decompress, decodeStream, hasNativeBrotli } = brotli;

    const compress = (bytes, quality = 11, lgwin) => zlib.brotliCompressSync(bytes, { params: {
        [zlib.constants.BROTLI_PARAM_QUALITY]: quality,
        [zlib.constants.BROTLI_PARAM_SIZE_HINT]: bytes.length,
        ...(lgwin ? { [zlib.constants.BROTLI_PARAM_LGWIN]: lgwin, [zlib.constants.BROTLI_PARAM_LARGE_WINDOW]: lgwin > 24 } : {})
    } });
    // A ReadableStream of `bytes` in chunks of `size` bytes, as a download gives them.
    const chunked = (bytes, size) => new ReadableStream({
        start(controller) {
            for (let at = 0; at < bytes.length; at += size) controller.enqueue(new Uint8Array(bytes.subarray(at, at + size)));
            controller.close();
        }
    });
    const read = async (stream) => new Uint8Array(await new Response(stream).arrayBuffer());
    const equal = (a, b, what) => {
        assert.equal(a.length, b.length, `${what}: ${a.length} bytes decoded, ${b.length} expected`);
        assert.ok(Buffer.from(a.buffer, a.byteOffset, a.length).equals(Buffer.from(b.buffer, b.byteOffset, b.length)), `${what}: the bytes differ`);
    };

    // Generated data: text, a module-like mix and noise.
    let seed = 1;
    const random = () => { seed = (Math.imul(seed, 1103515245) + 12345) >>> 0; return seed >>> 16; };
    const text = Buffer.from("FerroUI renders this text and compresses it with brotli. ".repeat(20000));
    const mixed = Buffer.alloc(3_000_000);
    for (let i = 0; i < mixed.length; i++) mixed[i] = (i % 97 < 60) ? (i * 7) & 0x3f : random() & 0xff;
    const noise = Buffer.alloc(500_000);
    for (let i = 0; i < noise.length; i++) noise[i] = random() & 0xff;
    const inputs = files.length > 0 ? files.map((file) => [path.basename(file), fs.readFileSync(file)])
        : [["text", text], ["mixed", mixed], ["noise", noise], ["empty", Buffer.alloc(0)]];

    const tests = [];
    const test = (name, body) => tests.push([name, body]);

    for (const [name, bytes] of inputs) {
        test(`${name}: streamed in 64 kB chunks and in one buffer, byte for byte`, async () => {
            const compressed = compress(bytes);
            const started = performance.now();
            const decoded = await read(chunked(compressed, 65536).pipeThrough(brotliTransform(module)));
            const milliseconds = performance.now() - started;
            equal(decoded, bytes, "streamed");
            equal(await decompress(compressed, { native: false, module }), bytes, "one buffer");
            if (bytes.length > 0) {
                console.log(`    decoder module: ${(bytes.length / 1e6).toFixed(2)} MB from ${(compressed.length / 1e6).toFixed(2)} MB in ${milliseconds.toFixed(0)} ms: ${(bytes.length / 1e6 / (milliseconds / 1000)).toFixed(0)} MB/s`);
            }
            if (bytes.length > 0 && hasNativeBrotli()) {
                const nativeStarted = performance.now();
                equal(await read(await decodeStream(chunked(compressed, 65536), { native: true })), bytes, "native");
                const nativeMilliseconds = performance.now() - nativeStarted;
                console.log(`    native DecompressionStream: ${nativeMilliseconds.toFixed(0)} ms: ${(bytes.length / 1e6 / (nativeMilliseconds / 1000)).toFixed(0)} MB/s`);
            }
        });
    }
    test("qualities 1 and 5, chunks of one byte and of 7 bytes", async () => {
        for (const quality of [1, 5]) {
            const compressed = compress(text.subarray(0, 200_000), quality);
            equal(await read(chunked(compressed, 1).pipeThrough(brotliTransform(module))), text.subarray(0, 200_000), `quality ${quality}, 1-byte chunks`);
            equal(await read(chunked(compressed, 7).pipeThrough(brotliTransform(module))), text.subarray(0, 200_000), `quality ${quality}, 7-byte chunks`);
        }
    });
    test("the large window (lgwin 24) of a large module", async () => {
        equal(await read(chunked(compress(mixed, 11, 24), 100_000).pipeThrough(brotliTransform(module))), mixed, "lgwin 24");
    });
    test("the result codes and the output size of the streaming interface", () => {
        const compressed = compress(text.subarray(0, 100_000));
        const stream = new BrotliDecStream(module);
        const first = stream.dec(compressed, 1000);
        assert.equal(first.code, BrotliStreamResultCode.NeedsMoreOutput);
        assert.equal(first.buf.byteLength, 1000);
        let offset = first.input_offset; let code = first.code; let total = first.buf.byteLength;
        while (code === BrotliStreamResultCode.NeedsMoreOutput) {
            const result = stream.dec(compressed.subarray(offset), 4096);
            offset += result.input_offset; code = result.code; total += result.buf.byteLength;
        }
        assert.equal(code, BrotliStreamResultCode.ResultSuccess);
        assert.equal(total, 100_000);
        assert.equal(offset, compressed.length);
        stream.free();
        assert.throws(() => stream.dec(compressed), /freed/);
        const partial = new BrotliDecStream(module);
        assert.equal(partial.dec(compressed.subarray(0, 10)).code, BrotliStreamResultCode.NeedsMoreInput);
        partial.free();
    });
    test("a truncated stream fails and says so", async () => {
        const compressed = compress(text.subarray(0, 300_000));
        await assert.rejects(read(chunked(compressed.subarray(0, compressed.length - 20), 4096).pipeThrough(brotliTransform(module))), /ends before its end/);
        await assert.rejects(decompress(compressed.subarray(0, compressed.length - 20), { native: false, module }), /ends before its end/);
    });
    test("bytes after the end fail", async () => {
        const compressed = Buffer.concat([compress(text.subarray(0, 1000)), Buffer.from("trailing")]);
        await assert.rejects(read(chunked(compressed, 4096).pipeThrough(brotliTransform(module))), /not a valid brotli stream|follow the end/);
        const separate = new ReadableStream({ start(c) { c.enqueue(new Uint8Array(compress(text.subarray(0, 1000)))); c.enqueue(new Uint8Array([1, 2, 3])); c.close(); } });
        await assert.rejects(read(separate.pipeThrough(brotliTransform(module))), /follow the end/);
    });
    test("data that is not brotli fails", async () => {
        await assert.rejects(read(chunked(Buffer.from("\xff\xff\xff\xff this is not brotli", "latin1"), 8).pipeThrough(brotliTransform(module))), /not a valid brotli stream/);
    });
    test("decodeStream with the module, and with the native decoder of the runtime when it has one", async () => {
        const compressed = compress(text.subarray(0, 500_000));
        equal(await read(await decodeStream(chunked(compressed, 65536), { native: false, module })), text.subarray(0, 500_000), "module");
        if (hasNativeBrotli()) {
            equal(await read(await decodeStream(chunked(compressed, 65536), { native: true })), text.subarray(0, 500_000), "native");
            console.log("    the runtime has a native brotli DecompressionStream");
        } else {
            console.log("    the runtime has no native brotli DecompressionStream: the module path only");
        }
    });

    for (const [name, body] of tests) {
        try {
            await body();
            console.log(`ok   ${name}`);
        } catch (error) {
            failures++;
            console.log(`FAIL ${name}\n     ${error.stack ?? error}`);
        }
    }
} finally {
    fs.rmSync(directory, { recursive: true, force: true });
}
console.log(failures === 0 ? "all brotli decoder tests passed" : `${failures} brotli decoder test(s) failed`);
process.exit(failures === 0 ? 0 : 1);
