// Runs the web fonts check (#1205) in headless Chrome: assembles a site of the page of wwwroot/ and
// the program built for the browser, opens it and prints the lines of the check. Exits with 1 when
// a check failed or the program did not finish.
//
//   cargo build --target wasm32-unknown-emscripten -p ferroui-web-fonts-platform-tests --features vello --bin web-fonts-check
//   node tests/FerroUI.WebFonts.Platforms/browser-check.mjs <target>/wasm32-unknown-emscripten/debug
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { open } from "../../scripts/browser/harness.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const build = process.argv[2];
if (!build) { console.error("usage: browser-check.mjs <directory of web-fonts-check.js>"); process.exit(2); }
const site = fs.mkdtempSync(path.join(os.tmpdir(), "web-fonts-check-"));
fs.copyFileSync(path.join(here, "wwwroot", "index.html"), path.join(site, "index.html"));
for (const file of ["web-fonts-check.js", "web_fonts_check.wasm"]) {
    fs.copyFileSync(path.join(build, file), path.join(site, file));
}

const page = await open(site);
let lines = [];
const deadline = Date.now() + 60_000;
while (Date.now() < deadline) {
    lines = await page.evaluate("globalThis.webFontsReport ?? []");
    if (lines.some((line) => line === "WEBFONTS DONE" || line.startsWith("WEBFONTS ERROR"))) { break; }
    await new Promise((resolve) => setTimeout(resolve, 250));
}
const agent = await page.evaluate("navigator.userAgent");
await page.close();
fs.rmSync(site, { recursive: true, force: true });
console.log(`browser: ${agent}`);
for (const line of lines) { console.log(line.replace(/^WEBFONTS vello /, "WEBFONTS browser-vello ")); }
const done = lines.includes("WEBFONTS DONE");
const failed = lines.some((line) => / FAIL |^WEBFONTS ERROR/.test(line));
process.exit(done && !failed ? 0 : 1);
