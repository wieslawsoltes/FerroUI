// The keyboard rectangle of browsers without the VirtualKeyboard API, from the visual viewport.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import { transform } from "esbuild";

const source = await readFile(new URL("../modules/ferroui/inputPaneGeometry.ts", import.meta.url), "utf8");
const { code } = await transform(source, { loader: "ts", format: "esm", target: "es2020" });
const { keyboardRectOf, minimumKeyboardHeight } = await import(`data:text/javascript;base64,${Buffer.from(code).toString("base64")}`);

// A full-screen view of a phone: 390 by 844 CSS pixels.
const view = { top: 0, bottom: 844, width: 390 };

test("without a keyboard nothing is covered", () => {
    assert.deepEqual(keyboardRectOf(view, { offsetTop: 0, height: 844, scale: 1 }), [0, 0, 0, 0]);
});

test("the toolbars of the browser are not a keyboard", () => {
    assert.deepEqual(keyboardRectOf(view, { offsetTop: 0, height: 844 - minimumKeyboardHeight + 1, scale: 1 }), [0, 0, 0, 0]);
});

test("a keyboard covers the view below the visible part", () => {
    assert.deepEqual(keyboardRectOf(view, { offsetTop: 0, height: 508, scale: 1 }), [0, 508, 390, 336]);
});

test("a page the browser scrolled for the focused input keeps the covered strip at the bottom", () => {
    // Safari scrolls the layout viewport by 120 pixels; the view moved up with it.
    const scrolled = { top: -120, bottom: 724, width: 390 };
    assert.deepEqual(keyboardRectOf(scrolled, { offsetTop: 0, height: 388, scale: 1 }), [0, 508, 390, 336]);
});

test("a view that ends above the keyboard is not covered", () => {
    assert.deepEqual(keyboardRectOf({ top: 0, bottom: 400, width: 390 }, { offsetTop: 0, height: 508, scale: 1 }), [0, 0, 0, 0]);
});

test("a pinch-zoomed page says nothing about a keyboard", () => {
    assert.equal(keyboardRectOf(view, { offsetTop: 200, height: 300, scale: 2 }), null);
});
