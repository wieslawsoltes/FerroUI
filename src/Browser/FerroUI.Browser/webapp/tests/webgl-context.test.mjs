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

test("enables WEBGL_debug_renderer_info so Skia vendor/renderer queries succeed without INVALID_ENUM", () => {
    const requestedExtensions = [];
    const seenParams = [];
    const ctx = {
        FRAMEBUFFER_BINDING: 0,
        STENCIL_BITS: 1,
        SAMPLES: 2,
        DEPTH_BITS: 3,
        getExtension(name) {
            requestedExtensions.push(name);
            return name === "WEBGL_debug_renderer_info" ? { UNMASKED_VENDOR_WEBGL: 0x9245, UNMASKED_RENDERER_WEBGL: 0x9246 } : null;
        },
        getParameter(pname) {
            seenParams.push(pname);
            if (pname === 0x9245) return "MockVendor";
            if (pname === 0x9246) return "MockRenderer";
            return null;
        },
    };
    const element = { addEventListener() {}, getContext: () => ctx };
    new WebGlRenderTarget(element, WEBGL2);
    assert.deepEqual(requestedExtensions, ["WEBGL_debug_renderer_info"]);
    assert.equal(ctx.getParameter(0x9245), "MockVendor");
    assert.equal(ctx.getParameter(0x9246), "MockRenderer");
    assert.ok(seenParams.includes(0x9245) && seenParams.includes(0x9246));
});

test("returns null for unmasked vendor/renderer enums without invoking native getParameter when WEBGL_debug_renderer_info is unavailable", () => {
    const nativeParams = [];
    const ctx = {
        FRAMEBUFFER_BINDING: 0,
        STENCIL_BITS: 1,
        SAMPLES: 2,
        DEPTH_BITS: 3,
        getExtension() {
            return null;
        },
        getParameter(pname) {
            nativeParams.push(pname);
            if (pname === 0x9245 || pname === 0x9246) {
                throw new Error("INVALID_ENUM: WEBGL_debug_renderer_info not enabled");
            }
            return 42;
        },
    };
    const element = { addEventListener() {}, getContext: () => ctx };
    new WebGlRenderTarget(element, WEBGL2);
    assert.equal(ctx.getParameter(0x9245), null);
    assert.equal(ctx.getParameter(0x9246), null);
    assert.equal(ctx.getParameter(0x1F00), 42);
    assert.ok(!nativeParams.includes(0x9245));
    assert.ok(!nativeParams.includes(0x9246));
    assert.ok(nativeParams.includes(0x1F00));
});
