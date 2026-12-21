// The autofill forms of a view (autofill.ts, #1820): which `input` events of the hidden input
// element are fills of the browser, and the token the mask of the element keeps. The browser
// checks (Chrome and Safari with saved passwords) cover the forms themselves.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { build, transform } from "esbuild";

const bundled = await build({
    stdin: {
        contents: 'export { isAutofillInput, fieldName, AUTOFILL_ATTRIBUTE } from "./modules/ferroui/autofill";',
        resolveDir: fileURLToPath(new URL("..", import.meta.url)),
        sourcefile: "autofill-test.ts",
        loader: "ts",
    },
    bundle: true,
    write: false,
    format: "esm",
    platform: "node",
    target: "node22",
});
const { isAutofillInput, fieldName, AUTOFILL_ATTRIBUTE } =
    await import("data:text/javascript;base64," + Buffer.from(bundled.outputFiles[0].text).toString("base64"));

const optionsSource = await readFile(new URL("../modules/ferroui/inputOptions.ts", import.meta.url), "utf8");
const { code } = await transform(optionsSource, { loader: "ts", format: "esm", target: "es2020" });
const { applyMaskedInput } = await import(`data:text/javascript;base64,${Buffer.from(code).toString("base64")}`);

// Node has no InputEvent; the page's is a subclass of Event with an input type.
class InputEvent extends Event {
    constructor(type, init = {}) {
        super(type, init);
        this.inputType = init.inputType ?? "";
    }
}
globalThis.InputEvent = InputEvent;

function element(autofilled) {
    return {
        matches(selector) {
            if (selector === ":autofill") throw new SyntaxError("unknown pseudo-class");
            return autofilled && selector === ":-webkit-autofill";
        }
    };
}

test("a plain input event is a fill of the browser, typing is not", () => {
    assert.equal(isAutofillInput(new Event("input"), element(false)), true);
    assert.equal(isAutofillInput(new InputEvent("input", { inputType: "insertText" }), element(true)), false);
    assert.equal(isAutofillInput(new InputEvent("input", { inputType: "deleteContentBackward" }), element(true)), false);
});

test("a replacement of the text is a fill only while the element shows it is autofilled", () => {
    const replacement = new InputEvent("input", { inputType: "insertReplacementText" });
    assert.equal(isAutofillInput(replacement, element(true)), true);
    assert.equal(isAutofillInput(replacement, element(false)), false);
});

test("the mask of the hidden input keeps the token of the field it stands for", () => {
    const attributes = new Map([[AUTOFILL_ATTRIBUTE, "current-password"]]);
    const input = {
        type: "text",
        getAttribute(name) { return attributes.get(name) ?? null; },
        setAttribute(name, value) { attributes.set(name, value); },
        removeAttribute(name) { attributes.delete(name); }
    };
    applyMaskedInput(input, true);
    assert.equal(input.type, "password");
    assert.equal(attributes.get("autocomplete"), "current-password");

    attributes.delete(AUTOFILL_ATTRIBUTE);
    applyMaskedInput(input, true);
    assert.equal(attributes.get("autocomplete"), "new-password");
    applyMaskedInput(input, false);
    assert.equal(attributes.has("autocomplete"), false);
});

test("the name of an input is the field name of its token, without webauthn", () => {
    assert.equal(fieldName("username"), "username");
    assert.equal(fieldName("username webauthn"), "username");
    assert.equal(fieldName("current-password webauthn"), "current-password");
});

test("the mask of the hidden input keeps the webauthn token of a sign-in field", () => {
    const attributes = new Map([[AUTOFILL_ATTRIBUTE, "current-password webauthn"]]);
    const input = {
        type: "text",
        getAttribute(name) { return attributes.get(name) ?? null; },
        setAttribute(name, value) { attributes.set(name, value); },
        removeAttribute(name) { attributes.delete(name); }
    };
    applyMaskedInput(input, true);
    assert.equal(attributes.get("autocomplete"), "current-password webauthn");
});
