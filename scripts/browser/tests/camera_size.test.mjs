// A camera that the browser crops or scales to the size that was asked for: a sample names the size
// of the picture it holds, which is what is uploaded, and not the size the camera itself has.
//   node scripts/browser/tests/camera_size.test.mjs [<path of camera.js>]
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { open, run, assert } from "../harness.mjs";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");
const script = path.resolve(process.argv[2] ?? path.join(root, "src/FerroUI.Media.Camera.Browser/camera.js"));
const site = fs.mkdtempSync(path.join(os.tmpdir(), "ferroui-camera-size-"));
process.on("exit", () => fs.rmSync(site, { recursive: true, force: true }));
fs.copyFileSync(script, path.join(site, "camera.js"));
fs.writeFileSync(path.join(site, "index.html"), `<!doctype html>
<script type="module">
import { start } from "./camera.js";
globalThis.take = async (width, height) => {
    const request = start(JSON.stringify({ width, height, fps: 30, exact: false }));
    const camera = await request.promise;
    const sizes = new Set();
    try {
        for (let taken = 0; taken < 5;) {
            await new Promise(resolve => setTimeout(resolve, 40));
            const sample = camera.sample();
            if (!sample) { continue; }
            const { image } = sample;
            sizes.add([sample.width, sample.height, image.videoWidth, image.videoHeight].join(" "));
            taken++;
        }
    } finally { request.close(); camera.close(); }
    return [...sizes].map(size => size.split(" ").map(Number));
};
</script>`);

await run([[640, 480], [384, 384], [300, 200]].map(([width, height]) => [`a camera that is asked for ${width} x ${height}`, async () => {
    const page = await open(site, { chromeArgs: ["--use-fake-device-for-media-stream", "--use-fake-ui-for-media-stream"] });
    try {
        await page.waitFor("typeof globalThis.take === 'function'");
        const sizes = await page.evaluate(`take(${width}, ${height})`);
        assert(page.errors.length === 0, page.errors.join("\n"));
        assert(sizes.length === 1, `one size for all samples: ${JSON.stringify(sizes)}`);
        const [[sampleWidth, sampleHeight, pictureWidth, pictureHeight]] = sizes;
        assert(sampleWidth === pictureWidth && sampleHeight === pictureHeight, `the sample says ${sampleWidth} x ${sampleHeight}, its picture has ${pictureWidth} x ${pictureHeight}`);
    } finally { await page.close(); }
}]));
