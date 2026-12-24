// The data of the system notifications (notificationData.ts, #1276, #1868): the tags of the
// browser, which notifications a removal closes, what a click does and the arguments a click puts
// in the address of a page it opens. The browser checks cover showing them.
import assert from "node:assert/strict";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";

const bundled = await build({
    stdin: {
        contents: 'export { browserTag, matchesRemoval, clickOf, launchAddress, launchArgumentOf } from "./modules/ferroui/notificationData";',
        resolveDir: fileURLToPath(new URL("..", import.meta.url)),
        sourcefile: "notifications-test.ts",
        loader: "ts",
    },
    bundle: true,
    write: false,
    format: "esm",
    platform: "node",
    target: "node22",
});
const { browserTag, matchesRemoval, clickOf, launchAddress, launchArgumentOf } =
    await import("data:text/javascript;base64," + Buffer.from(bundled.outputFiles[0].text).toString("base64"));

const data = {
    ferroui: true,
    session: "s1",
    id: 3,
    argument: "meeting=42",
    buttons: [
        { argument: "action=open", uri: "" },
        { argument: "", uri: "https://example.com/agenda" },
    ],
    tag: "t",
    group: "g",
};

test("the tag of the browser replaces what the application replaces", () => {
    assert.equal(browserTag("s1", 7, "", ""), "ferroui#s1#7");
    assert.equal(browserTag("s1", 7, "", "g"), "ferroui#s1#7");
    // The ids start again in every page: an earlier page's notification is not replaced by id.
    assert.notEqual(browserTag("s2", 7, "", ""), browserTag("s1", 7, "", ""));
    assert.equal(browserTag("s1", 7, "t", ""), "ferroui::t");
    assert.equal(browserTag("s2", 8, "t", "g"), browserTag("s1", 7, "t", "g"));
    // A group and a tag cannot run into each other.
    assert.notEqual(browserTag("s1", 1, "b:c", "a"), browserTag("s1", 1, "c", "a:b"));
});

test("a removal closes what matches it and never a notification of others", () => {
    assert.equal(matchesRemoval(data, 0, "s1", 3, "", ""), true);
    assert.equal(matchesRemoval(data, 0, "s1", 4, "", ""), false);
    // An id of another page.
    assert.equal(matchesRemoval(data, 0, "s2", 3, "", ""), false);
    assert.equal(matchesRemoval(data, 1, "s2", 0, "t", ""), true);
    assert.equal(matchesRemoval(data, 2, "s2", 0, "t", "g"), true);
    assert.equal(matchesRemoval(data, 2, "s2", 0, "t", "h"), false);
    assert.equal(matchesRemoval(data, 3, "s2", 0, "", "g"), true);
    assert.equal(matchesRemoval(data, 4, "s2", 0, "", ""), true);
    assert.equal(matchesRemoval({ id: 3 }, 4, "s1", 0, "", ""), false);
    assert.equal(matchesRemoval(null, 4, "s1", 0, "", ""), false);
});

test("a click delivers the arguments of its button or of the notification, or opens the invoke URI", () => {
    assert.deepEqual(clickOf(data, ""), { argument: "meeting=42", uri: "" });
    assert.deepEqual(clickOf(data, undefined), { argument: "meeting=42", uri: "" });
    assert.deepEqual(clickOf(data, "0"), { argument: "action=open", uri: "" });
    assert.deepEqual(clickOf(data, "1"), { argument: "", uri: "https://example.com/agenda" });
    assert.deepEqual(clickOf(data, "7"), { argument: "meeting=42", uri: "" });
    assert.equal(clickOf({ id: 1 }, "0"), null);
});

test("a page a click opens has the arguments in its fragment, taken out once", () => {
    const address = launchAddress("https://example.com/app/", "meeting=42;action=open");
    const url = new URL(address);
    assert.equal(url.origin + url.pathname + url.search, "https://example.com/app/");
    assert.deepEqual(launchArgumentOf(url.hash), { argument: "meeting=42;action=open", rest: "" });
    assert.deepEqual(launchArgumentOf("#ferroui-notification=a%26b&view=2"), { argument: "a&b", rest: "view=2" });
    assert.equal(launchArgumentOf(""), null);
    assert.equal(launchArgumentOf("#/settings"), null);
    assert.equal(launchArgumentOf("#ferroui-notification=%E0%A4%A"), null);
});
