// The data of the system notifications (notifications.ts, #1868): which notifications a removal
// closes and which arguments a click delivers. The browser checks cover showing them.
import assert from "node:assert/strict";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";

const bundled = await build({
    stdin: {
        contents: 'export { matchesRemoval, argumentOf } from "./modules/ferroui/notificationData";',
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
const { matchesRemoval, argumentOf } =
    await import("data:text/javascript;base64," + Buffer.from(bundled.outputFiles[0].text).toString("base64"));

const data = { ferroui: true, id: 3, argument: "meeting=42", actions: ["action=open", "action=dismiss"], appTag: "t", group: "g" };

test("a removal closes what matches it and never another page's notification", () => {
    assert.equal(matchesRemoval(data, 0, 3, null, null), true);
    assert.equal(matchesRemoval(data, 0, 4, null, null), false);
    assert.equal(matchesRemoval(data, 1, 0, "t", null), true);
    assert.equal(matchesRemoval(data, 2, 0, "t", "g"), true);
    assert.equal(matchesRemoval(data, 2, 0, "t", "h"), false);
    assert.equal(matchesRemoval(data, 3, 0, null, "g"), true);
    assert.equal(matchesRemoval(data, 4, 0, null, null), true);
    assert.equal(matchesRemoval({ id: 3 }, 4, 0, null, null), false);
    assert.equal(matchesRemoval(null, 4, 0, null, null), false);
});

test("a click delivers the arguments of its button or of the notification", () => {
    assert.equal(argumentOf(data, ""), "meeting=42");
    assert.equal(argumentOf(data, undefined), "meeting=42");
    assert.equal(argumentOf(data, "1"), "action=dismiss");
    assert.equal(argumentOf(data, "7"), "meeting=42");
    assert.equal(argumentOf({ id: 1 }, "0"), null);
});
