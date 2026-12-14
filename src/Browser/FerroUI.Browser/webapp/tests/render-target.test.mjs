import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import { transform } from "esbuild";

// The module is loaded on its own: it has no imports.
const source = await readFile(new URL("../modules/ferroui/rendering/webRenderTarget.ts", import.meta.url), "utf8");
const { code } = await transform(source, { loader: "ts", format: "esm", target: "es2020" });
const { WebRenderTarget } = await import(`data:text/javascript;base64,${Buffer.from(code).toString("base64")}`);

// A canvas that records the assignments of its size: each one resets a real canvas.
function canvas(width, height) {
    const writes = [];
    return {
        writes,
        get width() { return width; },
        set width(value) { writes.push(["width", value]); width = value; },
        get height() { return height; },
        set height(value) { writes.push(["height", value]); height = value; },
    };
}

test("the size the canvas already has is not assigned again", () => {
    const element = canvas(300, 150);
    const target = new WebRenderTarget(element, "webgl");
    WebRenderTarget.setSize(target, 300, 150);
    WebRenderTarget.setSize(target, 300, 150);
    assert.deepEqual(element.writes, []);
});

test("only the dimension that changed is assigned", () => {
    const element = canvas(300, 150);
    const target = new WebRenderTarget(element, "webgl");
    WebRenderTarget.setSize(target, 320, 150);
    assert.deepEqual(element.writes, [["width", 320]]);
    WebRenderTarget.setSize(target, 320, 200);
    assert.deepEqual(element.writes, [["width", 320], ["height", 200]]);
    WebRenderTarget.setSize(target, 640, 400);
    assert.deepEqual(element.writes, [["width", 320], ["height", 200], ["width", 640], ["height", 400]]);
    assert.equal(element.width, 640);
    assert.equal(element.height, 400);
});
