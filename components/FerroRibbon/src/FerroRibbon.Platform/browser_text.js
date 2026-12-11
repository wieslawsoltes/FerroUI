// FerroRibbon command-label collation and number conventions in the browser, from the
// browser's own `Intl`: the module carries no ICU code and no locale data.
//
// The desktop backends open the locale's collation rules with the command profile appended
// (command_profile.rs) at secondary strength. `Intl.Collator` cannot take rules, so the profile
// is applied to the text instead: every string the profile tailors with `& X < Y` becomes the
// text of its anchor X followed by U+FFFF, the character with the highest primary weight, once
// for each place Y has among the primaries ICU inserts after the anchor's primary. The primary
// order of the result is exactly the tailored one: Y sorts after X and after everything that
// starts with X, before the next primary, and after or before the other strings inserted at
// the same primary in the order ICU gives them. Characters whose canonical decomposition
// starts with a tailored character (voiced katakana) are decomposed first, as ICU's canonical
// closure does.
//
// Contexts: a collation can weigh a character by the one before it (the Japanese length mark
// and iteration marks after kana). Where the character before was rewritten, the character
// becomes the context-free text that the locale's collation weighs as the context would; a
// contraction that a rewrite would split is reported by `ferroRibbonCollatorExact`.
//
// Search (`contains`) follows ICU string search: a match is a part of the text that starts and
// ends on grapheme cluster boundaries, does not split a contraction, compares equal to the
// query, and is weighed with the text before it as context.

const MAX = "\uFFFF";
// Completely ignorable, and it ends a context or contraction: what a character weighs alone.
const BREAK = "\u0000";
const MARK = /^\p{M}$/u;
const CACHE_LIMIT = 4096;

const collators = new Map();
let nextHandle = 1;

function text(units) {
    let value = "";
    for (let at = 0; at < units.length; at += 8192) {
        value += String.fromCharCode.apply(null, units.subarray(at, at + 8192));
    }
    return value;
}

// ICU opens the root collation for a locale it has no data for; English has no tailoring of
// the root collation. A name that is not a valid language tag falls back as ICU does, by
// dropping subtags from the end.
function collationLocale(name) {
    let tag = name.replaceAll("_", "-");
    while (tag !== "") {
        try {
            if (Intl.Collator.supportedLocalesOf([tag]).length > 0) {
                return tag;
            }
            return "en";
        } catch {
            const end = tag.lastIndexOf("-");
            tag = end < 0 ? "" : tag.slice(0, end);
        }
    }
    return "en";
}

// ICU has one locale whose tailoring browsers do not all apply: the POSIX variant of US
// English, whose rules put ASCII in code point order after "A". It is applied as rules here,
// on the root collation, in every browser.
function isPosix(name) {
    const subtags = name.toLowerCase().split(/[-_]/);
    return subtags[0] === "en" && subtags.includes("us") && subtags.includes("posix");
}

let posixRules = "&A";
for (let code = 0x20; code <= 0x7f; code += 1) {
    posixRules += "<\\" + String.fromCharCode(code);
}

function parseRules(rules) {
    const relations = [];
    let at = 0;
    const read = () => {
        let value = "";
        while (at < rules.length && !"&<=".includes(rules[at])) {
            if (rules[at] === "\\") {
                at += 1;
            }
            value += rules[at];
            at += 1;
        }
        return value;
    };
    while (at < rules.length) {
        if (rules[at] !== "&") {
            throw new Error("command profile: a rule starts with '&'");
        }
        at += 1;
        let anchor = read();
        while (at < rules.length && rules[at] !== "&") {
            const operator = rules[at];
            at += 1;
            const target = read();
            relations.push([anchor, operator, target]);
            anchor = target;
        }
    }
    return relations;
}

// The text each tailored string stands for. ICU inserts the string of `& X < Y` right after the
// node of X, after the weaker nodes of X and before the next primary: right after the primary
// of an untailored anchor, before the strings inserted there earlier, or right after a
// tailored anchor. `& X = Y` gives Y the weights of X.
//
// Under a collation that ignores punctuation, a string inserted after a punctuation anchor is
// punctuation too, and ignored with it.
function tailor(rules, primary, sort) {
    const relations = parseRules(rules);
    const anchors = [...new Set(relations.map(([anchor]) => anchor))].sort(primary.compare);
    const groups = new Map();
    let group = null;
    for (let index = 0; index < anchors.length; index += 1) {
        if (index === 0 || primary.compare(anchors[index - 1], anchors[index]) !== 0) {
            group = [];
        }
        groups.set(anchors[index], group);
    }
    const nodes = new Map();
    for (const [anchor, operator, target] of relations) {
        const tailored = nodes.get(anchor);
        if (operator === "=") {
            if (target !== anchor) {
                nodes.set(target, tailored ?? { root: anchor, list: null });
            }
            continue;
        }
        if (operator !== "<") {
            throw new Error("command profile: only primary and identical relations");
        }
        if (tailored && tailored.list) {
            const node = { root: tailored.root, list: tailored.list };
            node.list.splice(node.list.indexOf(tailored) + 1, 0, node);
            nodes.set(target, node);
        } else {
            const root = tailored ? tailored.root : anchor;
            const node = { root, list: groups.get(root) ?? groups.get(anchor) };
            node.list.unshift(node);
            nodes.set(target, node);
        }
    }
    const replacements = new Map();
    for (const [target, node] of nodes) {
        if ([...target].length !== 1) {
            throw new Error("command profile: a tailored string is one character");
        }
        const ignored = sort.compare(node.root, "") === 0;
        const rank = node.list && !ignored ? node.list.indexOf(node) + 1 : 0;
        replacements.set(target, node.root + MAX.repeat(rank));
    }
    return replacements;
}

function remember(cache, key, compute) {
    let value = cache.get(key);
    if (value === undefined) {
        if (cache.size >= CACHE_LIMIT) {
            cache.clear();
        }
        value = compute();
        cache.set(key, value);
    }
    return value;
}

// The context-free text that the collation weighs as `character` after `context`, when it is
// a kana: the length mark weighs as a vowel, an iteration mark as the kana it repeats.
const KANA = [];
for (let code = 0x3041; code <= 0x3096; code += 1) {
    const kana = String.fromCharCode(code);
    KANA.push(kana, kana + "\u3099", kana + "\u309A");
}

class Collator {
    constructor(name, profile) {
        const posix = isPosix(name);
        const locale = posix ? "en" : collationLocale(name);
        if (posix) {
            profile = posixRules + profile;
        }
        // The locale's own default for punctuation (Thai ignores it, as its rules ask).
        const options = { usage: "sort", numeric: false };
        this.sort = new Intl.Collator(locale, { ...options, sensitivity: "accent" });
        this.primary = new Intl.Collator(locale, { ...options, sensitivity: "base" });
        this.replacements = tailor(profile, this.primary, this.sort);
        this.graphemes = new Intl.Segmenter(locale, { granularity: "grapheme" });
        this.ignoresPunctuation = this.sort.resolvedOptions().ignorePunctuation;
        // Secondary differences compared from the end of the string (Canadian French): a longer
        // part of the text can then compare less than a shorter one again.
        this.backwards = this.sort.compare("c\u00F4te", "cot\u00E9") < 0;
        this.characters = new Map();
        this.contexts = new Map();
        this.equivalents = new Map();
        this.combiningClasses = new Map();
        this.primaries = new Map();
        this.exact = true;
    }

    // The text of one character with the profile applied, outside any context.
    character(character) {
        // A U+FFFF of the text sorts before every rewritten string and after U+FFFD, as the
        // highest primary does in the desktop collation.
        if (character === MAX) {
            return "\uFFFD" + MAX;
        }
        return remember(this.characters, character, () => {
            const replacement = this.replacements.get(character);
            if (replacement !== undefined) {
                return replacement;
            }
            const decomposed = character.normalize("NFD");
            const first = String.fromCodePoint(decomposed.codePointAt(0));
            const head = this.replacements.get(first);
            return head === undefined ? character : head + decomposed.slice(first.length);
        });
    }

    // Whether the collation weighs `character` differently after `context` than alone: a
    // context (prefix) rule or a contraction.
    hasContext(context, character) {
        return remember(this.contexts, context + BREAK + character, () =>
            this.sort.compare(context + character, context + BREAK + character) !== 0);
    }

    // The context-free text weighed as `character` after `context`, or null for a contraction.
    equivalent(context, character) {
        return remember(this.equivalents, context + BREAK + character, () => {
            const weighed = context + character;
            return KANA.find((kana) => this.sort.compare(weighed, context + kana) === 0) ?? null;
        });
    }

    // The text with the profile applied. `before` is the character (with its marks) that comes
    // before the text and is not part of it: the context of the first character. `offsets`
    // receives the length of the result before each index of the text.
    key(value, before = "", offsets = null) {
        let output = "";
        let changed = false;
        let previous = before;
        let previousChanged = before !== "";
        let cluster = "";
        let clusterChanged = false;
        for (const character of value) {
            if (offsets) {
                offsets.push(output.length);
                if (character.length === 2) {
                    offsets.push(output.length);
                }
            }
            let emitted;
            if (cluster !== "" && MARK.test(character)) {
                emitted = this.character(character);
            } else {
                if (cluster !== "") {
                    previous = cluster;
                    previousChanged = clusterChanged;
                }
                cluster = "";
                clusterChanged = false;
                const tailored = this.character(character) !== character;
                if (previous !== "" && (previousChanged || tailored) && this.hasContext(previous, character)) {
                    if (!previousChanged) {
                        emitted = character;
                    } else {
                        emitted = this.equivalent(previous, character);
                        if (emitted === null) {
                            this.exact = false;
                            emitted = this.character(character);
                        }
                    }
                } else {
                    emitted = this.character(character);
                }
            }
            cluster += character;
            if (emitted !== character) {
                clusterChanged = true;
                changed = true;
            }
            output += emitted;
        }
        offsets?.push(output.length);
        return changed ? output : value;
    }

    compare(left, right) {
        return this.sort.compare(this.key(left), this.key(right));
    }

    // The character before `index` with its marks.
    clusterBefore(value, index) {
        let start = index;
        while (start > 0) {
            const low = value.charCodeAt(start - 1);
            const width = low >= 0xdc00 && low <= 0xdfff && start > 1 && value.charCodeAt(start - 2) >= 0xd800 && value.charCodeAt(start - 2) <= 0xdbff ? 2 : 1;
            start -= width;
            if (!MARK.test(value.slice(start, start + width))) {
                break;
            }
        }
        return value.slice(start, index);
    }

    // Whether a match can start or end at `index`: not inside a contraction.
    splittable(value, index) {
        if (index === 0 || index === value.length) {
            return true;
        }
        const context = this.clusterBefore(value, index);
        const character = String.fromCodePoint(value.codePointAt(index));
        return !this.hasContext(context, character) || this.equivalent(context, character) !== null;
    }

    // Whether the first character of the canonical decomposition of `character` (or its last,
    // with `last`) has a nonzero canonical combining class: the canonical reordering of NFD
    // moves it before U+0345, the mark of the highest class.
    combining(character, last = false) {
        return remember(this.combiningClasses, (last ? "<" : ">") + character, () => {
            const decomposed = [...character.normalize("NFD")];
            const mark = last ? decomposed[decomposed.length - 1] : decomposed[0];
            return ("a\u0345" + mark).normalize("NFD") !== "a\u0345" + mark;
        });
    }

    // ICU string search lets a match end inside a grapheme cluster (for prefix search in Indic
    // scripts) where the next character has a primary weight of its own and the end is a
    // boundary of the canonical decomposition.
    endsInsideCluster(value, index) {
        const character = String.fromCodePoint(value.codePointAt(index));
        const previous = String.fromCodePoint(value.codePointAt(index - 1 - (index > 1 && value.charCodeAt(index - 1) >= 0xdc00 && value.charCodeAt(index - 1) <= 0xdfff && value.charCodeAt(index - 2) >= 0xd800 && value.charCodeAt(index - 2) <= 0xdbff ? 1 : 0)));
        const weighed = remember(this.primaries, character, () => this.primary.compare(character, "") !== 0);
        return weighed && (!this.combining(character) || !this.combining(previous, true));
    }

    contains(value, query) {
        // ICU string search drops the variable and primary-ignorable weights of the query when
        // the collation ignores punctuation; a query of nothing else then matches at the start.
        if (this.ignoresPunctuation && this.primary.compare(query, "") === 0) {
            return value !== "";
        }
        const pattern = this.key(query);
        const clusters = new Set([value.length]);
        for (const { index } of this.graphemes.segment(value)) {
            clusters.add(index);
        }
        const starts = [];
        const ends = [];
        for (let index = 0; index <= value.length;) {
            if (this.splittable(value, index)) {
                if (index < value.length && clusters.has(index)) {
                    starts.push(index);
                }
                if (index > 0 && (clusters.has(index) || this.endsInsideCluster(value, index))) {
                    ends.push(index);
                }
            }
            index += index < value.length && value.codePointAt(index) > 0xffff ? 2 : 1;
        }
        for (const start of starts) {
            const offsets = [];
            const key = this.key(value.slice(start), this.clusterBefore(value, start), offsets);
            for (const end of ends) {
                if (end <= start) {
                    continue;
                }
                // Each longer part of the text has this one's weights followed by more.
                const part = key.slice(0, offsets[end - start]);
                const order = this.sort.compare(part, pattern);
                if (order === 0) {
                    return true;
                }
                if (order > 0) {
                    if (this.backwards) {
                        continue;
                    }
                    break;
                }
                // Less than the query and not the start of it: followed by the highest primary,
                // it is still less.
                if (this.sort.compare(part + MAX, pattern) < 0) {
                    break;
                }
            }
        }
        return false;
    }
}

export function ferroRibbonOpenCollator(name, profile) {
    const handle = nextHandle;
    nextHandle += 1;
    collators.set(handle, new Collator(name, text(profile)));
    return handle;
}

export function ferroRibbonCloseCollator(handle) {
    collators.delete(handle);
}

export function ferroRibbonCompare(handle, left, right) {
    return collators.get(handle).compare(text(left), text(right));
}

export function ferroRibbonContains(handle, value, query) {
    return collators.get(handle).contains(text(value), text(query));
}

// Whether every rewrite so far kept the order of the desktop collation exactly (false once the
// text had a tailored character inside a contraction of the locale).
export function ferroRibbonCollatorExact(handle) {
    return collators.get(handle).exact;
}

// Number conventions: the symbols, group sizes and the shape of the patterns of the locale, as
// the desktop backends read them from ICU's number formats (number_data.rs). `Intl.NumberFormat`
// formats with the same locale data; the shapes come from formatted parts. What `Intl` does not
// expose follows the locale data: the per mille sign, which is that of the numbering system, and
// the fraction digits of the decimal pattern, which are three (the POSIX variant, which not all
// browsers apply, has constant conventions). ICU takes the currency of a format from the region
// of the locale (or its `rg` and `cu` keywords) without inferring a region, and has the generic
// currency sign without one; the caller supplies the currencies of the regions and their
// fraction digits (`ADEUR2 AEAED2 ...`).

const BIDI = /^[\u061c\u200e\u200f]+$/;
const LEADING_BIDI = /^[\u061c\u200e\u200f]+/;
const PER_MILLE = { arab: "\u0609", arabext: "\u0609" };
// Currencies tried for the shape of the currency pattern: one whose sign is a symbol next to the
// digits, so that the formatted parts carry no currency spacing, only the spaces of the pattern.
const SHAPE_CURRENCIES = ["XXX", "EUR", "USD", "GBP", "JPY", "ILS", "INR", "KRW"];

function numberLocale(name) {
    let tag = name.replaceAll("_", "-");
    while (tag !== "") {
        try {
            new Intl.NumberFormat(tag);
            return tag;
        } catch {
            const end = tag.lastIndexOf("-");
            tag = end < 0 ? "" : tag.slice(0, end);
        }
    }
    return undefined;
}

function keyword(tag, key) {
    const extension = /-u((?:-[0-9a-z]{2,8})+)/i.exec(tag ?? "");
    if (!extension) {
        return null;
    }
    const subtags = extension[1].slice(1).toLowerCase().split("-");
    const at = subtags.indexOf(key);
    return at >= 0 && at + 1 < subtags.length && subtags[at + 1].length > 2 ? subtags[at + 1] : null;
}

// The currency of the locale and its fraction digits, or null without one.
function currencyOf(tag, currencies) {
    const explicit = keyword(tag, "cu")?.toUpperCase();
    if (explicit && /^[A-Z]{3}$/.test(explicit)) {
        const known = new RegExp(`(?:^| )[A-Z0-9]{2,3}${explicit}(\\d)`).exec(currencies);
        return [explicit, known ? Number(known[1]) : 2];
    }
    let region = keyword(tag, "rg")?.slice(0, 2).toUpperCase();
    if (!region && tag !== undefined) {
        try {
            region = new Intl.Locale(tag).region;
        } catch {
            region = undefined;
        }
    }
    const match = region ? new RegExp(`(?:^| )${region}([A-Z]{3})(\\d)`).exec(currencies) : null;
    return match ? [match[1], Number(match[2])] : null;
}

// The pattern shape of number_data.rs: 'n' for the number, 'C' for the currency, one space,
// and the signs, parentheses and percent signs in their order.
function shape(parts) {
    let pattern = "";
    let number = false;
    let currency = false;
    let space = false;
    for (const { type, value } of parts) {
        if (type === "integer" || type === "group" || type === "decimal" || type === "fraction") {
            if (!number) {
                pattern += "n";
                number = true;
            }
        } else if (type === "currency") {
            if (!currency) {
                pattern += "C";
                currency = true;
            }
        } else if (type === "minusSign") {
            pattern += "-";
        } else if (type === "percentSign") {
            pattern += "%";
        } else if (type === "literal") {
            for (const character of value) {
                if ((character === " " || character === "\u00a0") && !space) {
                    pattern += " ";
                    space = true;
                } else if (character === "(" || character === ")" || character === "-" || character === "%") {
                    pattern += character;
                }
            }
        }
    }
    return pattern;
}

function part(parts, type) {
    return parts.find((item) => item.type === type)?.value;
}

// A symbol with the bidirectional marks that the locale's symbol carries after it (and with
// `before`, before it), which the formatted parts give as literals or at the start of one.
function symbol(parts, type, before) {
    const at = parts.findIndex((item) => item.type === type);
    if (at < 0) {
        return undefined;
    }
    const marks = (item, pattern) => (item && item.type === "literal" ? pattern.exec(item.value)?.[0] ?? "" : "");
    return (before ? marks(parts[at - 1], BIDI) : "") + parts[at].value + marks(parts[at + 1], LEADING_BIDI);
}

function groupSizes(parts) {
    const integers = parts.filter((item) => item.type === "integer").map((item) => [...item.value].length);
    if (integers.length < 2) {
        return "0";
    }
    const first = integers[integers.length - 1];
    const next = integers.length > 2 ? integers[integers.length - 2] : first;
    return next === first ? `${first}` : `${first},${next}`;
}

// Whether the currency sign of the parts meets the digits with a symbol character.
function symbolNextToDigits(parts) {
    const at = parts.findIndex((item) => item.type === "currency");
    const number = parts.findIndex((item) => item.type === "integer");
    const value = [...parts[at].value];
    return /\p{S}/u.test(at < number ? value[value.length - 1] : value[0]);
}

export function ferroRibbonNumberConventions(name, currencies) {
    const posix = isPosix(name);
    const tag = posix ? "en-US" : numberLocale(name);
    const large = -1234567890.5;
    const number = new Intl.NumberFormat(tag);
    const numberParts = number.formatToParts(large);
    const always = new Intl.NumberFormat(tag, { useGrouping: "always" }).formatToParts(large);
    const currency = currencyOf(tag, currencies);
    const currencyFormat = (code, digits) => new Intl.NumberFormat(tag, {
        style: "currency",
        currency: code,
        minimumFractionDigits: digits,
        maximumFractionDigits: digits,
    });
    const currencyDigits = currency ? currency[1] : 2;
    const currencyParts = currencyFormat(currency ? currency[0] : "XXX", currencyDigits).formatToParts(large);
    const currencyDecimal = currencyFormat(currency ? currency[0] : "XXX", 2).formatToParts(large);
    const generic = SHAPE_CURRENCIES.map((code) => currencyFormat(code, 2))
        .find((format) => symbolNextToDigits(format.formatToParts(large)) && symbolNextToDigits(format.formatToParts(-large)))
        ?? currencyFormat("XXX", 2);
    const percent = new Intl.NumberFormat(tag, { style: "percent" });
    const percentParts = percent.formatToParts(0.5);
    const currencySymbol = currency ? symbol(currencyParts, "currency", false) : "\u00a4";
    if (posix) {
        // en_US_POSIX: "0.######", "\u00a4 0.00", "0%", INF and the per mille sign 0/00.
        return [".", ",", "0", "-n", `${currencyDigits}`, ".", ",", "0", currencySymbol, "C n", "-C n",
            "%", "n%", "-n%", "NaN", "INF", "-", "+", "6", "0/00"].join("\u0000");
    }
    return [
        part(numberParts, "decimal"),
        part(numberParts, "group") ?? part(always, "group") ?? ",",
        groupSizes(numberParts),
        shape(numberParts),
        `${currencyDigits}`,
        part(currencyDecimal, "decimal"),
        part(currencyParts, "group") ?? part(numberParts, "group") ?? part(always, "group") ?? ",",
        groupSizes(currencyParts),
        currencySymbol,
        shape(generic.formatToParts(-large)),
        shape(generic.formatToParts(large)),
        symbol(percentParts, "percentSign", true),
        shape(percentParts),
        shape(percent.formatToParts(-0.5)),
        part(number.formatToParts(NaN), "nan") ?? number.format(NaN),
        part(number.formatToParts(Infinity), "infinity") ?? number.format(Infinity),
        symbol(numberParts, "minusSign", true),
        symbol(new Intl.NumberFormat(tag, { signDisplay: "always" }).formatToParts(1), "plusSign", true),
        "3",
        PER_MILLE[number.resolvedOptions().numberingSystem] ?? "\u2030",
    ].join("\u0000");
}
