import assert from "node:assert/strict";
import test from "node:test";
import { build } from "esbuild";

// The fetcher of http and https images (imageFetcher.ts) against a fetch() of the test.
const bundled = await build({
    entryPoints: [new URL("../modules/ferroui/imageFetcher.ts", import.meta.url).pathname],
    bundle: true, write: false, format: "esm", target: "es2020",
    plugins: [{ name: "platform-fixture", setup(builder) {
        builder.onResolve({ filter: /^\.\/ferroExports$/ }, args => ({ path: args.path, namespace: "fixture" }));
        builder.onLoad({ filter: /.*/, namespace: "fixture" }, () => ({
            contents: "export const FerroExports={heapU8:()=>globalThis.__heap};", loader: "js"
        }));
    } }]
});
const { ImageFetcher } = await import(`data:text/javascript;base64,${Buffer.from(bundled.outputFiles[0].text).toString("base64")}`);

// A response whose body arrives in the chunks the test pushes.
function streamedResponse(status, length) {
    let controller;
    const body = new ReadableStream({ start(c) { controller = c; } });
    const headers = new Headers(length === undefined ? {} : { "Content-Length": String(length) });
    return { response: new Response(body, { status, headers }), push: chunk => controller.enqueue(chunk), end: () => controller.close() };
}

function installFetch(answer) {
    const calls = [];
    globalThis.fetch = (url, init) => {
        calls.push({ url, init });
        return new Promise((resolve, reject) => {
            init.signal.addEventListener("abort", () => reject(new DOMException("The request was aborted.", "AbortError")));
            answer(resolve, reject);
        });
    };
    return calls;
}

test("a streamed body reports its progress and is copied into the module memory", async () => {
    const stream = streamedResponse(200, 4);
    const calls = installFetch(resolve => resolve(stream.response));
    const request = ImageFetcher.start("https://example.com/a.png");
    assert.equal(calls[0].url, "https://example.com/a.png");

    await ImageFetcher.wait(request, 1000);
    assert.equal(ImageFetcher.status(request), 200);
    assert.equal(ImageFetcher.total(request), 4);
    assert.equal(ImageFetcher.state(request), 0);

    stream.push(new Uint8Array([1, 2]));
    await ImageFetcher.wait(request, 1000);
    assert.equal(ImageFetcher.received(request), 2);

    stream.push(new Uint8Array([3, 4]));
    stream.end();
    while (ImageFetcher.state(request) === 0) {
        await ImageFetcher.wait(request, 1000);
    }
    assert.equal(ImageFetcher.state(request), 1);
    assert.equal(ImageFetcher.bodyLength(request), 4);
    globalThis.__heap = new Uint8Array(8);
    ImageFetcher.copyBody(request, 2);
    assert.deepEqual([...globalThis.__heap], [0, 0, 1, 2, 3, 4, 0, 0]);
});

test("an error status completes without a body", async () => {
    installFetch(resolve => resolve(new Response("missing", { status: 404 })));
    const request = ImageFetcher.start("https://example.com/missing.png");
    while (ImageFetcher.state(request) === 0) {
        await ImageFetcher.wait(request, 1000);
    }
    assert.equal(ImageFetcher.state(request), 1);
    assert.equal(ImageFetcher.status(request), 404);
});

test("the wait settles after the heartbeat while the server has not answered", async () => {
    installFetch(() => {});
    const request = ImageFetcher.start("https://example.com/slow.png");
    const started = Date.now();
    await ImageFetcher.wait(request, 20);
    assert.ok(Date.now() - started >= 15);
    assert.equal(ImageFetcher.state(request), 0);
    assert.equal(ImageFetcher.status(request), 0);
    ImageFetcher.abort(request);
});

test("an aborted request fails with AbortError", async () => {
    installFetch(() => {});
    const request = ImageFetcher.start("https://example.com/cancelled.png");
    ImageFetcher.abort(request);
    while (ImageFetcher.state(request) === 0) {
        await ImageFetcher.wait(request, 1000);
    }
    assert.equal(ImageFetcher.state(request), 2);
    assert.equal(ImageFetcher.errorName(request), "AbortError");
});

test("a network failure fails with its error", async () => {
    installFetch((_, reject) => reject(new TypeError("Failed to fetch")));
    const request = ImageFetcher.start("https://other.example/cors.png");
    while (ImageFetcher.state(request) === 0) {
        await ImageFetcher.wait(request, 1000);
    }
    assert.equal(ImageFetcher.state(request), 2);
    assert.equal(ImageFetcher.errorName(request), "TypeError");
    assert.equal(ImageFetcher.errorMessage(request), "Failed to fetch");
});
