// Checks src/FerroRibbon.Platform/browser_text.js against the parity table of the desktop
// backend, tests/fixtures/browser-text-parity.json (recorded by the platform crate's test
// `browser_parity`), in a JavaScript engine:
//
//   node tests/browser/browser_text_parity.mjs [--collation-only]
//   jsc -m tests/browser/browser_text_parity.mjs              (macOS: JavaScriptCore)
//
// JavaScriptCore on macOS uses the system's ICU data, which the desktop backend reads too: the
// whole table must match there, but for the number fields the system owns and changes between its
// releases, which must be present (`system_owned_fields` of browser_parity.rs). Other engines carry ICU data of their own; the collation data
// is the same in a release of CLDR, but number symbols of some locales differ between Apple's
// data and the upstream data (`--collation-only` leaves numbers out).
import * as text from "../../src/FerroRibbon.Platform/browser_text.js";

const directory = decodeURIComponent(import.meta.url.replace(/^file:\/\//, "").replace(/[^/]*$/, ""));
const node = typeof process !== "undefined" && process.versions?.node;
const read = node
    ? (await import("node:fs")).readFileSync
    : (path) => readFile(path);
const load = (path) => (node ? read(directory + path, "utf8") : read(directory + path));
const log = node ? console.log : print;
const args = node ? process.argv.slice(2) : typeof arguments !== "undefined" ? [...arguments] : [];

const table = JSON.parse(load("../fixtures/browser-text-parity.json"));
const profile = Uint16Array.from(
    [...load("../../src/FerroRibbon.Platform/command_profile.rs").matchAll(/0x([0-9a-f]{4})/g)]
        .map((match) => parseInt(match[1], 16)),
);
const numberSource = load("../../src/FerroRibbon.Platform/number_data.rs");
const currencies = [...numberSource.slice(numberSource.indexOf("const REGION_CURRENCIES"))
    .split(");")[0]
    .matchAll(/"([^"]*)"/g)].map((match) => match[1]).join("");

const units = (value) => typeof value === "string"
    ? Uint16Array.from({ length: value.length }, (_, at) => value.charCodeAt(at))
    : Uint16Array.from(value);
const strings = table.strings.map(units);
const queries = table.queries.map(units);
const empty = new Uint16Array(0);
const show = (value) => JSON.stringify(String.fromCharCode(...value));

// The one known difference. Where the collation ignores punctuation ("alternate shifted": Thai),
// ICU's string search takes the second collation element of a long primary weight (a
// continuation) for a variable one and ignores it, so it matches characters whose primary
// weights differ only after their first two bytes: the ideographs of a block, and the halfwidth
// katakana that the command profile puts right after their katakana. The browser compares the
// whole weights. Such matches of the desktop are reported, not failed.
let known = 0;
const knownCultures = new Set();
let failures = 0;
const fail = (message) => {
    failures += 1;
    if (failures <= 40) {
        log(message);
    }
};

for (const { culture, order, pairs, matches } of table.collation) {
    const handle = text.ferroRibbonOpenCollator(culture, profile);
    const compare = (a, b) => Math.sign(text.ferroRibbonCompare(handle, a, b));
    for (let group = 0; group < order.length; group += 1) {
        const members = order[group];
        for (let at = 1; at < members.length; at += 1) {
            if (compare(strings[members[at - 1]], strings[members[at]]) !== 0) {
                fail(`${culture}: ${show(strings[members[at - 1]])} = ${show(strings[members[at]])}`);
            }
        }
        if (group + 1 < order.length) {
            const left = strings[members[members.length - 1]];
            const right = strings[order[group + 1][0]];
            if (compare(left, right) !== -1) {
                fail(`${culture}: ${show(left)} < ${show(right)}`);
            }
        }
    }
    let pair = 0;
    for (let first = 0; first < table.edges.length; first += 1) {
        for (let second = first + 1; second < table.edges.length; second += 1) {
            const expected = { "<": -1, "=": 0, ">": 1 }[pairs[pair]];
            pair += 1;
            const left = strings[table.edges[first]];
            const right = strings[table.edges[second]];
            if (compare(left, right) !== expected) {
                fail(`${culture}: ${show(left)} ${pairs[pair - 1]} ${show(right)}`);
            }
        }
    }
    // The search of the desktop backend (search_collation.rs): an empty or ignorable query
    // matches everything, nothing else matches empty text.
    queries.forEach((query, at) => {
        const everything = query.length === 0 || compare(query, empty) === 0;
        const found = table.searched.filter((index) => everything
            || (strings[index].length > 0 && text.ferroRibbonContains(handle, strings[index], query)));
        const expected = matches[at];
        if (found.length !== expected.length || found.some((index, i) => index !== expected[i])) {
            const extra = found.filter((index) => !expected.includes(index)).map((index) => show(strings[index]));
            const missing = expected.filter((index) => !found.includes(index)).map((index) => show(strings[index]));
            const message = `${culture}: search ${show(query)} found also [${extra}] and not [${missing}]`;
            if (extra.length === 0 && new Intl.Collator(culture || "en").resolvedOptions().ignorePunctuation) {
                known += missing.length;
                knownCultures.add(culture);
                log(`known: ${message}`);
            } else {
                fail(message);
            }
        }
    });
    if (!text.ferroRibbonCollatorExact(handle)) {
        fail(`${culture}: a rewritten character was inside a contraction of the collation`);
    }
    text.ferroRibbonCloseCollator(handle);
}
if (!args.includes("--collation-only")) {
    const names = [
        "decimal", "group", "group sizes", "negative pattern", "currency digits", "currency decimal",
        "currency group", "currency group sizes", "currency symbol", "currency positive pattern",
        "currency negative pattern", "percent symbol", "percent positive pattern",
        "percent negative pattern", "NaN", "infinity", "negative sign", "positive sign", "digits",
        "per mille",
    ];
    // The fields the operating system owns and changes between its releases, as in
    // `system_owned_fields` of browser_parity.rs: present, not compared with the record.
    const systemOwned = { "de-AT": ["group"], "ar-SA": ["currency symbol"] };
    for (const { culture, fields } of table.numbers) {
        const actual = text.ferroRibbonNumberConventions(culture, currencies).split("\u0000");
        fields.forEach((expected, at) => {
            if ((systemOwned[culture] ?? []).includes(names[at])) {
                if (!actual[at]) {
                    fail(`${culture}: ${names[at]} is missing`);
                }
            } else if (actual[at] !== expected) {
                fail(`${culture}: ${names[at]} ${JSON.stringify(actual[at])}, desktop ${JSON.stringify(expected)}`);
            }
        });
    }
}
if (known > 0) {
    log(`known: ${known} matches of ICU string search under ignored punctuation (${[...knownCultures]})`);
}
log(`${table.collation.length} collation cultures, ${args.includes("--collation-only") ? 0 : table.numbers.length} number cultures: ${failures} differences`);
if (failures > 0) {
    if (node) {
        process.exitCode = 1;
    } else {
        throw new Error("browser text parity");
    }
}
