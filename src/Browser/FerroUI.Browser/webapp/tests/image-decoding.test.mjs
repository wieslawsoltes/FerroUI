import assert from "node:assert/strict";
import test from "node:test";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { build } from "esbuild";

// Decoding of images in a worker (#1908): the size rules and the sniffing of the worker, and the
// requests of the page against a worker of the test.
async function bundle(entry, fixture) {
    const bundled = await build({
        entryPoints: [new URL(entry, import.meta.url).pathname],
        bundle: true, write: false, format: "esm", target: "es2020",
        plugins: [{ name: "platform-fixture", setup(builder) {
            builder.onResolve({ filter: /^\.\/ferroExports$/ }, args => ({ path: args.path, namespace: "fixture" }));
            builder.onLoad({ filter: /.*/, namespace: "fixture" }, () => ({ contents: fixture, loader: "js" }));
        } }]
    });
    // Written to a file: the page module resolves the worker against its own address.
    const directory = fs.mkdtempSync(path.join(os.tmpdir(), "ferroui-image-decoding-"));
    const file = path.join(directory, "module.mjs");
    fs.writeFileSync(file, bundled.outputFiles[0].text);
    return await import(pathToFileURL(file).href);
}

// The worker module sets onmessage on `self`.
globalThis.self = globalThis;
const { sniffType, targetSize } = await bundle("../modules/image-decode-worker.ts", "");
const { ImageDecoding } = await bundle("../modules/ferroui/imageDecoding.ts", "export const FerroExports={heapU8:()=>globalThis.__heap};");

test("the decode size keeps the aspect ratio when one side is given", () => {
    assert.deepEqual(targetSize(400, 200, 0, 0), [400, 200]);
    assert.deepEqual(targetSize(400, 200, 100, 0), [100, 50]);
    assert.deepEqual(targetSize(400, 200, 0, 50), [100, 50]);
    assert.deepEqual(targetSize(400, 200, 30, 30), [30, 30]);
    assert.deepEqual(targetSize(4000, 2, 10, 0), [10, 1]);
});

test("the image type is read from the first bytes", () => {
    assert.equal(sniffType(new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a])), "image/png");
    assert.equal(sniffType(new Uint8Array([0xff, 0xd8, 0xff, 0xe0])), "image/jpeg");
    assert.equal(sniffType(new Uint8Array([0x47, 0x49, 0x46, 0x38, 0x39, 0x61])), "image/gif");
    assert.equal(sniffType(new Uint8Array([0x52, 0x49, 0x46, 0x46, 0, 0, 0, 0, 0x57, 0x45, 0x42, 0x50])), "image/webp");
    assert.equal(sniffType(new Uint8Array([0, 0, 0, 0x1c, 0x66, 0x74, 0x79, 0x70, 0x61, 0x76, 0x69, 0x66])), "image/avif");
    assert.equal(sniffType(new Uint8Array([1, 2, 3, 4])), undefined);
});

class WorkerFixture {
    static last;
    messages = [];
    constructor(url, options) { this.url = String(url); this.options = options; WorkerFixture.last = this; }
    postMessage(message, transfer) { this.messages.push({ message, transfer }); }
    answer(data) { this.onmessage({ data }); }
    terminate() { this.terminated = true; }
}

test("the bytes are copied out of the module memory and the pixels copied back", async () => {
    globalThis.Worker = WorkerFixture;
    globalThis.__heap = new Uint8Array([0, 7, 8, 9, 0, 0, 0, 0, 0, 0]);
    const decoding = ImageDecoding.decode(1, 3, 2, 0, "high");
    const worker = WorkerFixture.last;
    assert.match(worker.url, /image-decode-worker\.js$/);
    assert.equal(worker.options.type, "module");
    const { message, transfer } = worker.messages[0];
    assert.deepEqual([...new Uint8Array(message.bytes)], [7, 8, 9]);
    assert.equal(transfer[0], message.bytes);
    assert.equal(message.width, 2);
    assert.equal(message.height, 0);
    assert.equal(message.quality, "high");

    worker.answer({ id: message.id, width: 1, height: 1, pixels: new Uint8Array([1, 2, 3, 4]).buffer });
    const decoded = await decoding;
    assert.equal(ImageDecoding.width(decoded), 1);
    assert.equal(ImageDecoding.height(decoded), 1);
    assert.equal(ImageDecoding.pixelsLength(decoded), 4);
    ImageDecoding.copyPixels(decoded, 4);
    assert.deepEqual([...globalThis.__heap.slice(4, 8)], [1, 2, 3, 4]);
});

test("an error of the worker rejects with its name", async () => {
    const decoding = ImageDecoding.decode(0, 1, 0, 0, "low");
    const worker = WorkerFixture.last;
    const { message } = worker.messages.at(-1);
    worker.answer({ id: message.id, errorName: "InvalidStateError", errorMessage: "The source image could not be decoded." });
    await assert.rejects(decoding, error => error.name === "InvalidStateError");
});

test("a failed worker fails what waits and every later image", async () => {
    const decoding = ImageDecoding.decode(0, 1, 0, 0, "low");
    const worker = WorkerFixture.last;
    worker.onerror();
    await assert.rejects(decoding, error => error.name === "NotSupportedError");
    assert.equal(worker.terminated, true);
    await assert.rejects(ImageDecoding.decode(0, 1, 0, 0, "low"), error => error.name === "NotSupportedError");
});
