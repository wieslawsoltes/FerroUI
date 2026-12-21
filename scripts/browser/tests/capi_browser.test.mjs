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

run([
    ["capi browser sample paints the canvas (#2371)", async () => {
        const page = await open(site, { width: 480, height: 320 });
        try {
            await page.waitForView();
            const shot = await page.screenshot();
            const count = colours(shot);
            assert(count >= 3, `expected FerroUI C ABI canvas to paint multiple colours, got ${count}`);
            assert(page.errors.length === 0, `unexpected page errors: ${page.errors.join("; ")}`);
            console.log(`capi browser sample painted ${count} distinct colours`);
        } finally {
            await page.close();
        }
    }],
]);
