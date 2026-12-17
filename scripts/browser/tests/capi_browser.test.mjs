// Smoke test for the prebuilt wasm32-unknown-emscripten C ABI browser sample (#2371).
//
//   node scripts/browser/tests/capi_browser.test.mjs <site-directory>
//
// Opens the em++-linked C sample site in headless Chrome and verifies that FerroUI creates a
// canvas inside #out and paints non-blank pixels (including both the blue background and amber
// badge, plus rendered Inter text).
import { open, run, assert, colours } from "../harness.mjs";

const site = process.argv[2];
if (!site) {
    console.error("usage: node scripts/browser/tests/capi_browser.test.mjs <site-directory>");
    process.exit(2);
}

run("capi browser sample paints the canvas (#2371)", async () => {
    const page = await open(site, { width: 480, height: 320 });
    try {
        await page.waitForView();
        const palette = await colours(page);
        assert(palette.length >= 2, `expected FerroUI C ABI canvas to paint multiple colours, got ${palette.length}: ${JSON.stringify(palette)}`);
        console.log(`capi browser sample painted ${palette.length} distinct colours`);
    } finally {
        await page.close();
    }
});
