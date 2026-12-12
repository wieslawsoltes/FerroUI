// The mapping of the EditContext of a view (editContext.ts, #1871): what a `textupdate` does to the
// text of the client, the range of a composition, and the caret in client pixels. The browser
// checks (Chrome and Edge with Japanese, Chinese and Korean input methods, Chrome on Android)
// cover the context itself.
import assert from "node:assert/strict";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";

const bundled = await build({
    stdin: {
        contents: 'export { classifyTextUpdate, compositionRangeAt, widenComposition, composedText, clientRect, isPasteOfKeyDown, isEditContextComposing, EditContextHelper } from "./modules/ferroui/editContext";',
        resolveDir: fileURLToPath(new URL("..", import.meta.url)),
        sourcefile: "edit-context-test.ts",
        loader: "ts",
    },
    bundle: true,
    write: false,
    format: "esm",
    platform: "node",
    target: "node22",
});
const { classifyTextUpdate, compositionRangeAt, widenComposition, composedText, clientRect, isPasteOfKeyDown, isEditContextComposing, EditContextHelper } =
    await import("data:text/javascript;base64," + Buffer.from(bundled.outputFiles[0].text).toString("base64"));

const update = (updateRangeStart, updateRangeEnd, text) => ({ updateRangeStart, updateRangeEnd, text });

test("text at the selection is inserted text", () => {
    const caret = { value: "hello", start: 5, end: 5 };
    assert.deepEqual(classifyTextUpdate(caret, update(5, 5, "!")), { kind: "insert", text: "!" });
    const selection = { value: "hello", start: 4, end: 1 };
    assert.deepEqual(classifyTextUpdate(selection, update(1, 4, "ipp")), { kind: "insert", text: "ipp" });
});

test("an empty update next to the caret is a deletion", () => {
    const caret = { value: "hello", start: 3, end: 3 };
    assert.deepEqual(classifyTextUpdate(caret, update(2, 3, "")), { kind: "delete", backward: true });
    assert.deepEqual(classifyTextUpdate(caret, update(3, 4, "")), { kind: "delete", backward: false });
    const selection = { value: "hello", start: 1, end: 4 };
    assert.deepEqual(classifyTextUpdate(selection, update(1, 4, "")), { kind: "delete", backward: true });
});

test("anything else replaces a range", () => {
    const caret = { value: "teh cat", start: 7, end: 7 };
    assert.deepEqual(classifyTextUpdate(caret, update(0, 3, "the")), { kind: "replace" });
    assert.deepEqual(classifyTextUpdate(caret, update(0, 2, "")), { kind: "replace" });
    assert.deepEqual(classifyTextUpdate(caret, update(5, 5, "x")), { kind: "replace" });
});

test("a composition grows from the selection and keeps the text after it", () => {
    // "ab|cd": composing "にほ" at the caret.
    let range = compositionRangeAt("abcd", 2, 2);
    assert.deepEqual(range, { start: 2, tail: 2 });
    range = widenComposition(range, update(2, 2, "に"), 5);
    assert.equal(composedText("abにcd", range), "に");
    range = widenComposition(range, update(2, 3, "にほ"), 6);
    assert.equal(composedText("abにほcd", range), "にほ");
    // A selection is replaced by what is composed.
    range = compositionRangeAt("abXYcd", 4, 2);
    range = widenComposition(range, update(2, 4, "k"), 5);
    assert.equal(composedText("abkcd", range), "k");
    // An update that reaches before the selection widens the range.
    range = compositionRangeAt("han", 3, 3);
    range = widenComposition(range, update(0, 3, "한"), 1);
    assert.equal(composedText("한", range), "한");
});

test("the caret is placed in client pixels through the box of the view", () => {
    const plain = { left: 10, top: 20, scaleX: 1, scaleY: 1, insetLeft: 0, insetTop: 0, unitsX: 1, unitsY: 1 };
    assert.deepEqual(clientRect(plain, 5, 6, 0, 16), { x: 15, y: 26, width: 1, height: 16 });
    const zoomed = { left: 0, top: 0, scaleX: 2, scaleY: 2, insetLeft: 1, insetTop: 1, unitsX: 0.5, unitsY: 0.5 };
    assert.deepEqual(clientRect(zoomed, 5, 5, 2, 8), { x: 22, y: 22, width: 8, height: 32 });
});

test("the paste of a view with a context, dispatched at the selection of the document, is the paste of its key", () => {
    const body = { id: "body" };
    const input = { id: "input" };
    const view = { id: "view", editContext: {} };
    // The hidden input element gets its own paste, and only its own.
    assert.equal(isPasteOfKeyDown(input, input, input), true);
    assert.equal(isPasteOfKeyDown(body, input, input), false);
    // Chromium sends the paste of a focused view element with an EditContext to the body.
    assert.equal(isPasteOfKeyDown(body, view, view), true);
    // Not once the view has lost the focus or its context.
    assert.equal(isPasteOfKeyDown(body, view, body), false);
    assert.equal(isPasteOfKeyDown(body, { id: "view" }, body), false);
    const detached = { id: "view", editContext: null };
    assert.equal(isPasteOfKeyDown(body, detached, detached), false);
});

test("isEditContextComposing tracks active EditContext compositions across start, end, and detach", () => {
    const listeners = new Map();
    class FakeEditContext {
        constructor() {
            this.text = "";
            this.selectionStart = 0;
            this.selectionEnd = 0;
        }
        addEventListener(type, fn) { listeners.set(type, fn); }
        updateText() {}
        updateSelection() {}
        updateControlBounds() {}
        updateSelectionBounds() {}
        updateCharacterBounds() {}
    }
    const prev = globalThis.EditContext;
    globalThis.EditContext = FakeEditContext;
    try {
        const container = {
            editContext: null,
            getBoundingClientRect: () => ({}),
            setAttribute() {},
            removeAttribute() {},
        };
        const state = EditContextHelper.create(container, 1);
        assert.ok(state);
        assert.equal(isEditContextComposing(container), false);
        assert.equal(isEditContextComposing(null), false);
        listeners.get("compositionstart")({});
        assert.equal(isEditContextComposing(container), true);
        listeners.get("compositionend")({ data: "あ" });
        assert.equal(isEditContextComposing(container), false);
        listeners.get("compositionstart")({});
        assert.equal(isEditContextComposing(container), true);
        EditContextHelper.attach(state, false);
        assert.equal(isEditContextComposing(container), false);
    } finally {
        if (prev === undefined) delete globalThis.EditContext;
        else globalThis.EditContext = prev;
    }
});
