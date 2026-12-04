import assert from "node:assert/strict";
import test from "node:test";
import { build } from "esbuild";

// The WebGL render target with a fixture of the module's GL object in place of FerroExports.
const bundled = await build({
    entryPoints: [new URL("../modules/ferroui/rendering/webGlRenderTarget.ts", import.meta.url).pathname],
    bundle: true, write: false, format: "esm", target: "es2020",
    plugins: [{ name: "gl-fixture", setup(builder) {
        builder.onResolve({ filter: /^\.\.\/ferroExports$/ }, args => ({ path: args.path, namespace: "fixture" }));
        builder.onLoad({ filter: /.*/, namespace: "fixture" }, () => ({
            contents: "export const FerroExports={get runtime(){return {GL:globalThis.__gl};}};", loader: "js"
        }));
    } }]
});
globalThis.__gl = { registerContext: () => 1, makeContextCurrent: () => true, deleteContext: () => {} };
const { WebGlRenderTarget } = await import(`data:text/javascript;base64,${Buffer.from(bundled.outputFiles[0].text).toString("base64")}`);
const WEBGL2 = 3;

// A canvas that records the attributes of the contexts asked of it.
function canvas() {
    const requests = [];
    return {
        requests,
        addEventListener() {},
        getContext(type, attributes) {
            requests.push({ type, attributes });
            return { FRAMEBUFFER_BINDING: 0, getParameter: () => null };
        },
    };
}

test("a context with a major performance caveat is refused by default", () => {
    const element = canvas();
    new WebGlRenderTarget(element, WEBGL2);
    assert.equal(element.requests.length, 1);
    assert.equal(element.requests[0].type, "webgl2");
    assert.equal(element.requests[0].attributes.failIfMajorPerformanceCaveat, true);
});

test("an application can accept a context with a major performance caveat", () => {
    const element = canvas();
    const target = new WebGlRenderTarget(element, WEBGL2, false);
    assert.equal(element.requests[0].attributes.failIfMajorPerformanceCaveat, false);
    assert.equal(target.attrs.failIfMajorPerformanceCaveat, false);
});
