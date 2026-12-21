// Guards wasm-bindgen's `HEAP_DATA_VIEW` reads in an Emscripten threaded module whose shared memory
// can grow (`-sALLOW_MEMORY_GROWTH=1`, `-sGROWABLE_ARRAYBUFFERS=0`).
//
//   node scripts/browser/patch-threads-memory.mjs [--check] <module.js>
//   node scripts/browser/patch-threads-memory.mjs --self-test
//
// Why this exists (docs/porting/browser-render-worker.md, section 5 and #2221):
// Emscripten's `growableHeap` pass rewrites every read of `HEAP8..HEAPU64` to
// `(growMemViews(), HEAPxx)`, where `growMemViews()` refreshes every view (and calls wasm-bindgen's
// wrapped `updateMemoryViews()`, which replaces `HEAP_DATA_VIEW`) whenever another thread grew the
// shared memory (non-resizable `SharedArrayBuffer`, required because WebGL2 rejects resizable
// `SharedArrayBuffer` views in calls such as `uniform4fv`). Emscripten does not recognize
// `HEAP_DATA_VIEW` as a heap identifier, so wasm-bindgen's reads/writes through `HEAP_DATA_VIEW`
// (return-area slots, `getArrayJsValueFromWasm0`, `passArrayJsValueToWasm0`) would stay on a stale
// DataView after cross-thread growth.
//
// This script:
// 1. Verifies the module defines `growMemViews` and refreshes `HEAP_DATA_VIEW` inside
//    `updateMemoryViews`.
// 2. Verifies every `TextDecoder.decode(...)` call copies out of shared memory (`.slice(`).
// 3. Rewrites every non-declaration, non-assignment identifier `HEAP_DATA_VIEW` into
//    `(growMemViews(),HEAP_DATA_VIEW)` using a JavaScript lexical scanner that skips comments,
//    strings, template literals and regex literals.
// 4. Re-scans the output and fails if any unguarded `HEAP_DATA_VIEW` reference remains.
import fs from "node:fs";

const IDENT_START = /[A-Za-z_$]/;
const IDENT_PART = /[A-Za-z0-9_$]/;
const WS = /[\s\r\n]/;

// Keywords and punctuators after which `/` starts a regular expression literal rather than division.
const REGEX_PREV_KEYWORDS = new Set([
    "return", "case", "throw", "in", "of", "typeof", "void", "delete", "new", "yield", "await", "else", "do"
]);
const REGEX_PREV_PUNCTS = new Set([
    "(", "[", "{", ",", ";", ":", "?", "=", "==", "===", "!=", "!==", "+", "-", "*", "%", "**",
    "&", "&&", "|", "||", "^", "!", "~", "<", "<=", ">", ">=", "<<", ">>", ">>>", "=>", "??",
    "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<=", ">>=", ">>>=", "&&=", "||=", "??="
]);

/**
 * Scans JavaScript source into non-whitespace/non-comment tokens with byte offsets.
 * Handles line comments, block comments, single/double quoted strings, template literals
 * (including nested `${...}` expressions), and regular expression literals.
 */
export function tokenize(source) {
    const tokens = [];
    const n = source.length;
    let i = 0;
    // Stack of brace depths for template expressions `${...}`.
    const templateBraceDepth = [];

    const prevToken = () => tokens.length > 0 ? tokens[tokens.length - 1] : null;
    const canStartRegex = () => {
        const prev = prevToken();
        if (!prev) { return true; }
        if (prev.kind === "ident") { return REGEX_PREV_KEYWORDS.has(prev.value); }
        if (prev.kind === "punct") { return REGEX_PREV_PUNCTS.has(prev.value); }
        return false;
    };

    const scanTemplateChunk = (start, isHead) => {
        // `start` points right after `` ` `` or `}`.
        let j = start;
        while (j < n) {
            const c = source[j];
            if (c === "\\") { j += 2; continue; }
            if (c === "`") {
                tokens.push({ kind: "string", value: source.slice(isHead ? start - 1 : start, j + 1), start: isHead ? start - 1 : start, end: j + 1 });
                return j + 1;
            }
            if (c === "$" && source[j + 1] === "{") {
                tokens.push({ kind: "string", value: source.slice(isHead ? start - 1 : start, j + 2), start: isHead ? start - 1 : start, end: j + 2 });
                tokens.push({ kind: "punct", value: "{", start: j + 1, end: j + 2 });
                templateBraceDepth.push(0);
                return j + 2;
            }
            j++;
        }
        throw new Error(`unterminated template literal at offset ${start}`);
    };

    while (i < n) {
        const c = source[i];
        if (WS.test(c)) { i++; continue; }
        // Line comment.
        if (c === "/" && source[i + 1] === "/") {
            i += 2;
            while (i < n && source[i] !== "\n" && source[i] !== "\r") { i++; }
            continue;
        }
        // Block comment.
        if (c === "/" && source[i + 1] === "*") {
            i += 2;
            while (i < n && !(source[i] === "*" && source[i + 1] === "/")) { i++; }
            i += 2;
            continue;
        }
        // Quoted string.
        if (c === "'" || c === "\"") {
            const quote = c;
            const start = i++;
            while (i < n && source[i] !== quote) {
                if (source[i] === "\\") { i += 2; } else { i++; }
            }
            i++;
            tokens.push({ kind: "string", value: source.slice(start, i), start, end: i });
            continue;
        }
        // Template literal.
        if (c === "`") {
            i = scanTemplateChunk(i + 1, true);
            continue;
        }
        // Track braces inside template literal expressions `${...}`.
        if (c === "{" && templateBraceDepth.length > 0) {
            templateBraceDepth[templateBraceDepth.length - 1]++;
            tokens.push({ kind: "punct", value: "{", start: i, end: i + 1 });
            i++;
            continue;
        }
        if (c === "}" && templateBraceDepth.length > 0) {
            if (templateBraceDepth[templateBraceDepth.length - 1] === 0) {
                templateBraceDepth.pop();
                tokens.push({ kind: "punct", value: "}", start: i, end: i + 1 });
                i = scanTemplateChunk(i + 1, false);
                continue;
            }
            templateBraceDepth[templateBraceDepth.length - 1]--;
            tokens.push({ kind: "punct", value: "}", start: i, end: i + 1 });
            i++;
            continue;
        }
        // Regex literal.
        if (c === "/" && canStartRegex()) {
            const start = i++;
            let inClass = false;
            while (i < n) {
                const rc = source[i];
                if (rc === "\\") { i += 2; continue; }
                if (rc === "[") { inClass = true; i++; continue; }
                if (rc === "]") { inClass = false; i++; continue; }
                if (rc === "/" && !inClass) { i++; break; }
                i++;
            }
            while (i < n && IDENT_PART.test(source[i])) { i++; }
            tokens.push({ kind: "regex", value: source.slice(start, i), start, end: i });
            continue;
        }
        // Identifier.
        if (IDENT_START.test(c)) {
            const start = i++;
            while (i < n && IDENT_PART.test(source[i])) { i++; }
            tokens.push({ kind: "ident", value: source.slice(start, i), start, end: i });
            continue;
        }
        // Number.
        if (c >= "0" && c <= "9") {
            const start = i++;
            while (i < n && /[0-9A-Za-z_.]/.test(source[i])) { i++; }
            tokens.push({ kind: "number", value: source.slice(start, i), start, end: i });
            continue;
        }
        // Multi-char punctuators (longest match first).
        const start = i;
        const three = source.slice(i, i + 3);
        const two = source.slice(i, i + 2);
        let value = c;
        if (["===", "!==", ">>>", "&&=", "||=", "??=", "<<=", ">>=", "**=", "..."].includes(three)) {
            value = three;
        } else if (["==", "!=", "<=", ">=", "&&", "||", "??", "=>", "<<", ">>", "**", "++", "--", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "?."].includes(two)) {
            value = two;
        }
        i += value.length;
        tokens.push({ kind: "punct", value, start, end: i });
    }
    return tokens;
}

/**
 * Classifies every `HEAP_DATA_VIEW` identifier token in `tokens`:
 * - declaration (`var/let/const HEAP_DATA_VIEW`),
 * - assignment target (`HEAP_DATA_VIEW = ...`),
 * - property access (`obj.HEAP_DATA_VIEW`) or object key (`HEAP_DATA_VIEW: ...`),
 * - already guarded (`(growMemViews(), HEAP_DATA_VIEW)`),
 * - unguarded read that needs `(growMemViews(),HEAP_DATA_VIEW)`.
 */
function findUnguardedHeapDataViews(tokens) {
    const unguarded = [];
    let total = 0;
    let guarded = 0;
    for (let idx = 0; idx < tokens.length; idx++) {
        const tok = tokens[idx];
        if (tok.kind !== "ident" || tok.value !== "HEAP_DATA_VIEW") { continue; }
        total++;
        const prev = idx > 0 ? tokens[idx - 1] : null;
        const next = idx + 1 < tokens.length ? tokens[idx + 1] : null;
        // Declaration: var/let/const HEAP_DATA_VIEW
        if (prev?.kind === "ident" && (prev.value === "var" || prev.value === "let" || prev.value === "const")) {
            continue;
        }
        // Member property name: foo.HEAP_DATA_VIEW
        if (prev?.kind === "punct" && (prev.value === "." || prev.value === "?.")) {
            continue;
        }
        // Assignment target: HEAP_DATA_VIEW = ...
        if (next?.kind === "punct" && next.value === "=") {
            continue;
        }
        // Object literal key: { HEAP_DATA_VIEW: ... }
        if (next?.kind === "punct" && next.value === ":" && prev?.kind === "punct" && (prev.value === "{" || prev.value === ",")) {
            continue;
        }
        // Already guarded: (growMemViews(), HEAP_DATA_VIEW)
        if (
            idx >= 5 &&
            tokens[idx - 5].kind === "punct" && tokens[idx - 5].value === "(" &&
            tokens[idx - 4].kind === "ident" && tokens[idx - 4].value === "growMemViews" &&
            tokens[idx - 3].kind === "punct" && tokens[idx - 3].value === "(" &&
            tokens[idx - 2].kind === "punct" && tokens[idx - 2].value === ")" &&
            tokens[idx - 1].kind === "punct" && tokens[idx - 1].value === "," &&
            next?.kind === "punct" && next.value === ")"
        ) {
            guarded++;
            continue;
        }
        unguarded.push(tok);
    }
    return { total, guarded, unguarded };
}

/**
 * Verifies that every `TextDecoder` `.decode(...)` call in `source` copies out of shared memory
 * (never passes `HEAPU8.subarray(...)` directly).
 */
function checkTextDecoderCopies(source) {
    const bad = [];
    for (const match of source.matchAll(/\.decode\(([^)]{0,160})\)/g)) {
        const arg = match[1];
        if (arg.includes("HEAPU8") && !arg.includes(".slice(")) {
            bad.push(match[0]);
        }
    }
    return bad;
}

/**
 * Patches and validates an Emscripten threaded module JS source.
 * Returns `{ output, patched, guarded, total }`.
 */
export function patchThreadedModule(source, { checkOnly = false } = {}) {
    if (!/\bfunction\s+growMemViews\s*\(\s*\)/.test(source)) {
        throw new Error("module does not define `function growMemViews()` — was it built with `-sALLOW_MEMORY_GROWTH=1` and `-pthread`?");
    }
    const badDecodes = checkTextDecoderCopies(source);
    if (badDecodes.length > 0) {
        throw new Error(`found TextDecoder.decode over shared HEAPU8 without copy: ${badDecodes.join("; ")}`);
    }

    const tokens = tokenize(source);
    const { total, guarded, unguarded } = findUnguardedHeapDataViews(tokens);

    if (total > 0) {
        // Verify updateMemoryViews refreshes HEAP_DATA_VIEW from wasmMemory.buffer (or b).
        const refreshesDataView = /HEAP_DATA_VIEW\s*=\s*new\s+DataView\s*\(\s*(?:wasmMemory\.buffer|b)\s*\)/.test(source);
        if (!refreshesDataView) {
            throw new Error("module uses `HEAP_DATA_VIEW` but does not refresh it with `new DataView(wasmMemory.buffer)` in `updateMemoryViews`");
        }
    }

    if (checkOnly) {
        if (unguarded.length > 0) {
            throw new Error(`found ${unguarded.length} unguarded HEAP_DATA_VIEW reference(s)`);
        }
        return { output: source, patched: 0, guarded, total };
    }

    if (unguarded.length === 0) {
        return { output: source, patched: 0, guarded, total };
    }

    // Splice replacements from back to front so earlier offsets stay valid.
    let output = source;
    for (let k = unguarded.length - 1; k >= 0; k--) {
        const tok = unguarded[k];
        output = `${output.slice(0, tok.start)}(growMemViews(),HEAP_DATA_VIEW)${output.slice(tok.end)}`;
    }

    // Re-verify the patched output.
    const verified = findUnguardedHeapDataViews(tokenize(output));
    if (verified.unguarded.length !== 0) {
        throw new Error(`internal error: ${verified.unguarded.length} unguarded HEAP_DATA_VIEW reference(s) remained after patching`);
    }
    return { output, patched: unguarded.length, guarded: verified.guarded, total: verified.total };
}

function selfTest() {
    const sample = [
        "function growMemViews(){if(wasmMemory.buffer!=HEAP8.buffer){updateMemoryViews()}}",
        "var HEAP_DATA_VIEW=undefined;",
        "const msg=\"HEAP_DATA_VIEW.setInt32(0,1)\";",
        "const tmpl=`prefix ${HEAP_DATA_VIEW.getInt32(0,true)} suffix HEAP_DATA_VIEW`;",
        "const re=/HEAP_DATA_VIEW/g;",
        "function decodeText(p,l){return cachedTextDecoder.decode((growMemViews(),HEAPU8).slice(p,p+l))}",
        "function getArr(p,l){const m=HEAP_DATA_VIEW;return m.getUint32(p,true)}",
        "function setRet(a,v){HEAP_DATA_VIEW.setInt32(a,v,true);(growMemViews(),HEAP_DATA_VIEW).setFloat64(a+8,1,true)}",
        "updateMemoryViews=function(){orig();HEAP_DATA_VIEW=new DataView(wasmMemory.buffer)};"
    ].join("\n");
    const first = patchThreadedModule(sample);
    if (first.patched !== 3) { throw new Error(`expected 3 patched sites, got ${first.patched}`); }
    if (!first.output.includes("const msg=\"HEAP_DATA_VIEW.setInt32(0,1)\";")) { throw new Error("string literal was modified"); }
    if (!first.output.includes("const re=/HEAP_DATA_VIEW/g;")) { throw new Error("regex literal was modified"); }
    if (!first.output.includes("suffix HEAP_DATA_VIEW`")) { throw new Error("template text was modified"); }
    if (!first.output.includes("${(growMemViews(),HEAP_DATA_VIEW).getInt32(0,true)}")) { throw new Error("template expression was not patched"); }
    if (!first.output.includes("const m=(growMemViews(),HEAP_DATA_VIEW);")) { throw new Error("local alias was not patched"); }
    // Idempotent second pass and --check pass.
    const second = patchThreadedModule(first.output);
    if (second.patched !== 0 || second.guarded !== 4) { throw new Error(`expected idempotent pass (0 patched, 4 guarded), got ${JSON.stringify(second)}`); }
    patchThreadedModule(first.output, { checkOnly: true });

    // Must reject unsafe TextDecoder over shared HEAPU8.subarray.
    let rejectedDecode = false;
    try {
        patchThreadedModule("function growMemViews(){} cachedTextDecoder.decode(HEAPU8.subarray(p,p+l));");
    } catch { rejectedDecode = true; }
    if (!rejectedDecode) { throw new Error("failed to reject TextDecoder.decode(HEAPU8.subarray(...))"); }

    console.log("patch-threads-memory self-test passed");
}

const isMain = process.argv[1] && fs.realpathSync(process.argv[1]) === fs.realpathSync(new URL(import.meta.url));
if (isMain) {
    const argv = process.argv.slice(2);
    if (argv.includes("--self-test")) {
        selfTest();
        process.exit(0);
    }
    const checkOnly = argv.includes("--check");
    const files = argv.filter((arg) => arg !== "--check");
    if (files.length !== 1) {
        console.error("usage: node scripts/browser/patch-threads-memory.mjs [--check] <module.js> | --self-test");
        process.exit(2);
    }
    const file = files[0];
    const source = fs.readFileSync(file, "utf8");
    const result = patchThreadedModule(source, { checkOnly });
    if (!checkOnly && result.patched > 0) {
        fs.writeFileSync(file, result.output, "utf8");
    }
    console.log(`${file}: guarded ${result.guarded} HEAP_DATA_VIEW reference(s) (${result.patched} patched, 0 unguarded)`);
}
