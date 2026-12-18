// What a page switch of the ControlCatalog site costs the GPU process: the masks its frames upload
// (docs/porting/desktop-performance.md, section 9.56). The drawer entries Buttons, CheckBox and
// Home are clicked in turn with real pointer events, three times over, and the WebGL work of the
// frames of every switch is counted on the thread of the page (../navigation-cost.mjs). A frame
// drawn under a clip of several rectangles has Skia's WebGL backend rasterise a mask on the
// processor and upload it for every draw, which made a page switch several times as expensive as
// the same frame under one rectangle; the counts do not depend on the machine, so they are checked
// against a budget here (`BUDGET` in ../navigation-cost.mjs), and the times are only printed (also
// those of the accessibility mirror, measured in a second run with the mirror on). On
// WebGPU (a ProGPU site) no switch links a pipeline it had linked before (the pipelines are kept);
// a pipeline linked for the first time is printed with what it is, also when a page shown again
// links it, since a pipeline that only a state of an animation needs is linked by whichever switch
// first draws that state (../gpu-pipelines.mjs). The pipelines the idle prewarm makes between the
// frames are not those of a switch and are counted apart, and on a software adapter (SwiftShader,
// where the browser of a machine without a GPU runs WebGPU) there are none: the prewarm stays off
// there, also when the loader of the page asked for the device.
//
// Run against the ControlCatalog site built from this checkout, with or without threads:
//   scripts/build-browser.sh control-catalog-browser
//   node scripts/browser/tests/navigation_cost.test.mjs [site directory]
// or against a deployed site, with the query that keeps its frames on the thread of the page:
//   node scripts/browser/tests/navigation_cost.test.mjs "https://<host>/<path>/?Threads=false"
import path from "node:path";
import fs from "node:fs";
import { fileURLToPath } from "node:url";
import { run, assert } from "../harness.mjs";
import { measure, overBudget, table, BUDGET, ROUTE } from "../navigation-cost.mjs";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..", "..");
const address = /^https?:/.test(process.argv[2] ?? "");
const site = address ? process.argv[2] : path.resolve(process.argv[2]
    ?? path.join(process.env.CARGO_TARGET_DIR ?? path.join(root, "target"), "browser", "control-catalog-browser"));
if (!address && !fs.existsSync(path.join(site, "index.html"))) {
    console.error(`no site at ${site}: build it with scripts/build-browser.sh control-catalog-browser`);
    process.exit(2);
}
const measured = (text) => console.log(`      measured: ${text}`);

let result;
const switches = async () => {
    if (!result) {
        result = await measure(site, { rounds: 3 });
        if (result.adapter) {
            measured(`adapter ${JSON.stringify(result.adapter.info)}: ${result.adapter.software ? "software" : "GPU"}, `
                + `${result.adapter.prewarmed} pipelines prewarmed`);
        }
        for (const line of table(result)) { measured(line); }
        for (const [index, navigation] of result.navigations.entries()) {
            if (navigation.linked?.length) {
                measured(`switch ${index + 1} to ${navigation.page} (${navigation.visit} visit) linked ${navigation.linked.join("; ")}`);
            }
        }
    }
    return result;
};

await run([
    ["the frames of a page switch are drawn with GPU acceleration on the thread of the page, where they are counted", async () => {
        const { rendering, navigations } = await switches();
        assert(rendering.kind === "webgl" || rendering.kind === "webgpu", `the site renders with ${JSON.stringify(rendering)}`);
        assert(navigations.length === 3 * ROUTE.length, `${navigations.length} switches were measured`);
        for (const navigation of navigations) {
            assert(navigation.frames >= 1 && navigation.draws >= 1,
                `the switch to ${navigation.page} drew nothing: ${JSON.stringify(navigation)}`);
            if (rendering.kind === "webgpu") {
                assert((navigation.validationErrors ?? 0) === 0,
                    `WebGPU validation errors during switch to ${navigation.page}: ${JSON.stringify(navigation)}`);
            }
        }
    }],
    ["WebGPU: the bridge tells a software adapter from a GPU, and on a software adapter no pipeline is prewarmed", async () => {
        const { rendering, adapter } = await switches();
        if (rendering.kind !== "webgpu") { return; }
        assert(adapter.bridge === adapter.software,
            `the bridge takes the adapter ${JSON.stringify(adapter.info)} for ${adapter.bridge ? "a software adapter" : "a GPU"}`);
        assert(!adapter.software || adapter.prewarmed === 0,
            `${adapter.prewarmed} pipelines were prewarmed on the software adapter ${JSON.stringify(adapter.info)}`);
    }],
    ["a page switch uploads the masks of its paths and glyphs, not one for every draw", async () => {
        const { first, again } = await switches();
        for (const [visit, pages] of Object.entries(BUDGET)) {
            for (const text of Object.keys(pages)) {
                assert((visit === "first" ? first : again)[text], `the switch to ${text} (${visit}) was not measured`);
            }
        }
        const over = overBudget(await switches());
        assert(over.length === 0, `over the budget:\n        ${over.join("\n        ")}`);
    }],
    ["every single switch keeps the budget of its page, not only their median", async () => {
        const { rendering, navigations } = await switches();
        const over = navigations.flatMap((navigation, index) => overBudget({
            rendering,
            first: navigation.visit === "first" ? { [navigation.page]: navigation } : {},
            again: navigation.visit === "again" ? { [navigation.page]: navigation } : {},
        }).map((line) => `switch ${index + 1}: ${line}`));
        assert(over.length === 0, `over the budget:\n        ${over.join("\n        ")}`);
    }],
    ["no switch links a program again, and a page shown again uploads no more than its first visit", async () => {
        const { rendering, navigations, first, again } = await switches();
        if (rendering.kind === "webgpu") {
            for (const [index, navigation] of navigations.entries()) {
                assert(navigation.relinked === 0, `switch ${index + 1} to ${navigation.page} linked again ${navigation.relinked} `
                    + `pipelines linked before: ${navigation.linked.filter((link) => link.startsWith("relinked")).join("; ")}`);
            }
        }
        for (const [text, numbers] of Object.entries(again)) {
            // WebGL: the programs of a page are linked by its first visit, and a page shown again links none.
            assert(rendering.kind === "webgpu" || numbers.programs === 0, `the switch back to ${text} linked ${numbers.programs} programs`);
            if (first[text]) {
                assert(numbers.masks <= first[text].masks + 4,
                    `the switch back to ${text} uploaded ${numbers.masks} masks, its first visit ${first[text].masks}`);
            }
        }
    }],
    // A page switch is a large mount and tear-down for the accessibility mirror (#2215): each switch
    // is measured again with the mirror on. Its frames are counted, and their time is printed only.
    ["with the accessibility mirror on, a page switch updates the mirror and its frames are measured", async () => {
        const mirrored = await measure(site, { rounds: 2, accessibility: true });
        for (const line of table(mirrored)) { measured(`accessibility on: ${line}`); }
        for (const navigation of mirrored.navigations) {
            assert(navigation.accessibilityFrames >= 1 && navigation.accessibilityElements >= 1,
                `the switch to ${navigation.page} did not update the mirror: ${JSON.stringify(navigation)}`);
        }
        const total = mirrored.navigations.reduce((sum, navigation) => sum + navigation.accessibilityMs, 0);
        const totalFrames = mirrored.navigations.reduce((sum, navigation) => sum + navigation.accessibilityFrames, 0);
        const perFrame = totalFrames > 0 ? (total / totalFrames).toFixed(1) : "0.0";
        measured(`accessibility on: ${mirrored.navigations.length} switches, `
            + `${totalFrames} mirror frames, `
            + `${total.toFixed(1)} ms in the framework (${perFrame} ms/frame)`);
    }],
]);
