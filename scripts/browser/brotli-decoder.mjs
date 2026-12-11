// Builds the brotli decoder of sites packaged with brotli (#1550) and writes its three files into a
// directory: `ferroui-brotli.wasm` (the crate src/Browser/FerroUI.Browser.Brotli, built for
// wasm32-unknown-unknown with the `browser` profile and its symbols stripped), `ferroui-brotli.js`
// (the script that wraps it) and `ferroui-brotli.LICENSE.txt` (the notice of the decoding library).
//
//   node scripts/browser/brotli-decoder.mjs <output directory> [--prebuilt <ferroui_browser_brotli.wasm>]
//
// The build runs `cargo` (or the command in CARGO) in this repository with its lock file, into
// CARGO_TARGET_DIR (default: target/ of this repository), so an application whose workspace has
// FerroUI as a submodule builds it the same way. It uses the pinned toolchain of the browser target
// (scripts/browser/setup.sh adds the target wasm32-unknown-unknown to it); under the nightly of the
// threaded mode the pinned stable toolchain is used instead. --prebuilt copies a module built
// earlier instead of building.
//
// The module is checked before it is written: no imports, and the exports ferroui-brotli.js uses.
// Prints the size of the module, raw and with gzip.
import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

export const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
export const CRATE = path.join(ROOT, "src", "Browser", "FerroUI.Browser.Brotli");
export const FILES = ["ferroui-brotli.wasm", "ferroui-brotli.js", "ferroui-brotli.LICENSE.txt"];
const EXPORTS = ["memory", "ferroui_brotli_new", "ferroui_brotli_free", "ferroui_brotli_input", "ferroui_brotli_decode",
    "ferroui_brotli_output", "ferroui_brotli_output_len", "ferroui_brotli_input_used"];

// A pin of scripts/browser/setup.sh.
function pin(name) {
    const text = fs.readFileSync(path.join(ROOT, "scripts", "browser", "setup.sh"), "utf8");
    return new RegExp(`^${name}="(.*)"$`, "m").exec(text)?.[1];
}

// Builds the decoder module; returns its path.
export function build() {
    const targetDirectory = path.resolve(process.env.CARGO_TARGET_DIR ?? path.join(ROOT, "target"));
    const environment = { ...process.env };
    if (environment.RUSTUP_TOOLCHAIN && environment.RUSTUP_TOOLCHAIN === pin("RUST_NIGHTLY")) {
        environment.RUSTUP_TOOLCHAIN = pin("RUST_VERSION");
    }
    const cargo = process.env.CARGO ?? "cargo";
    const result = spawnSync(cargo, ["build", "--locked", "-p", "ferroui-browser-brotli", "--target", "wasm32-unknown-unknown",
        "--profile", "browser", "--config", "profile.browser.strip=\"symbols\"", "--target-dir", targetDirectory],
    { cwd: ROOT, env: environment, stdio: ["ignore", "inherit", "inherit"] });
    if (result.status !== 0) {
        throw new Error(`the brotli decoder did not build (${cargo} exited with ${result.status ?? result.signal}); `
            + "it needs the target wasm32-unknown-unknown: scripts/browser/setup.sh adds it");
    }
    return path.join(targetDirectory, "wasm32-unknown-unknown", "browser", "ferroui_browser_brotli.wasm");
}

// Checks a decoder module: valid, no imports, the exports the script uses.
export function check(bytes) {
    const module = new WebAssembly.Module(bytes);
    const imports = WebAssembly.Module.imports(module);
    if (imports.length > 0) { throw new Error(`the brotli decoder imports ${imports.map((i) => `${i.module}.${i.name}`).join(", ")}: it has to import nothing`); }
    const exported = new Set(WebAssembly.Module.exports(module).map((e) => e.name));
    const missing = EXPORTS.filter((name) => !exported.has(name));
    if (missing.length > 0) { throw new Error(`the brotli decoder does not export ${missing.join(", ")}`); }
    return module;
}

// Writes the three files of the decoder into `directory`; returns the size of the module.
export function write(directory, { prebuilt } = {}) {
    const wasm = prebuilt ?? build();
    const bytes = fs.readFileSync(wasm);
    check(bytes);
    fs.mkdirSync(directory, { recursive: true });
    fs.writeFileSync(path.join(directory, FILES[0]), bytes);
    fs.copyFileSync(path.join(CRATE, FILES[1]), path.join(directory, FILES[1]));
    fs.copyFileSync(path.join(CRATE, FILES[2]), path.join(directory, FILES[2]));
    return { raw: bytes.length, gzip: zlib.gzipSync(bytes, { level: 9 }).length };
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
    const argv = process.argv.slice(2);
    let out; let prebuilt;
    for (let i = 0; i < argv.length; i++) {
        if (argv[i] === "--prebuilt" && argv[i + 1]) prebuilt = path.resolve(argv[++i]);
        else if (!argv[i].startsWith("-") && !out) out = path.resolve(argv[i]);
        else { out = undefined; break; }
    }
    if (!out) {
        console.error("usage: node scripts/browser/brotli-decoder.mjs <output directory> [--prebuilt <ferroui_browser_brotli.wasm>]");
        process.exit(2);
    }
    try {
        const size = write(out, { prebuilt });
        console.log(`brotli decoder written to ${out}: ${FILES.join(", ")} (module ${(size.raw / 1000).toFixed(1)} kB, ${(size.gzip / 1000).toFixed(1)} kB with gzip)`);
    } catch (error) {
        console.error(`brotli-decoder: ${error.message}`);
        process.exit(1);
    }
}
