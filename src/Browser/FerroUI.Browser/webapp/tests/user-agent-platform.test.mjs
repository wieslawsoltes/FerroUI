// The platform of the user agent (caniuse.ts, #1844), which chooses the scroll physics and the
// overscroll effect of a view.
import assert from "node:assert/strict";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";

const bundled = await build({
    stdin: {
        contents: 'export { platformOf } from "./modules/ferroui/caniuse";',
        resolveDir: fileURLToPath(new URL("..", import.meta.url)),
        sourcefile: "user-agent-platform-test.ts",
        loader: "ts",
    },
    bundle: true,
    write: false,
    format: "esm",
    platform: "node",
    target: "node22",
});
const { platformOf } = await import("data:text/javascript;base64," + Buffer.from(bundled.outputFiles[0].text).toString("base64"));

const ANDROID = 1;
const IOS = 2;
const MACOS = 3;
const OTHER = 0;

test("the platform of userAgentData comes first", () => {
    assert.equal(platformOf("Android", "", 5), ANDROID);
    assert.equal(platformOf("macOS", "Mozilla/5.0 (Linux; Android 10; K)", 0), MACOS);
    assert.equal(platformOf("Windows", "", 10), OTHER);
    assert.equal(platformOf("Linux", "", 0), OTHER);
    assert.equal(platformOf("Chrome OS", "", 10), OTHER);
});

test("the user agent tells the platform where userAgentData is missing", () => {
    assert.equal(platformOf(undefined, "Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36", 5), ANDROID);
    assert.equal(platformOf(undefined, "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)", 5), IOS);
    assert.equal(platformOf(undefined, "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)", 0), MACOS);
    assert.equal(platformOf(undefined, "Mozilla/5.0 (Windows NT 10.0; Win64; x64)", 0), OTHER);
    assert.equal(platformOf("", "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0", 0), OTHER);
});

test("an iPad reports a Mac and tells itself apart by its touch points", () => {
    assert.equal(platformOf(undefined, "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15", 5), IOS);
});
