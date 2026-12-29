#!/usr/bin/env python3
"""The members of FerroUI.DotNet that applications see and that answer nothing: their body only gives a default, or is empty, while the one of the official
packages does something. Each of them is bound to FerroUI, or has a reason why nothing is the right answer.

    python3 scripts/dotnet_unanswered.py             how many there are, by assembly
    python3 scripts/dotnet_unanswered.py --members   every one without a reason, with what the official one does
    python3 scripts/dotnet_unanswered.py --check     fails for a member without a reason, and for a reason that has no member any more

`--only <text>` takes the members with the text in their names. Read are the generated files of each assembly (`Generated/<assembly>.g.cs`), its handwritten ones (`Runtime`)
and the upstream source under `third_party/Avalonia/src`; nothing is built. SkiaSharp (`bindings/skia/src/SkiaSharp`) is read in the same way, but its official source is not there: every
member that gives nothing counts, whatever the official one does, and a place is only named when nothing in the whole package reads a member with its name. The members are named by their type, their name and the names of their parameters.

What a line says after the name:

    nothing     the body is empty, or gives the default of its type
    set         a property that takes a value and drops it
    kept        a property that is only a place in .NET which no member of its class reads, where the official one does something with the value
    unset       a property without a setter that nothing gives a value
    base        an override that only calls the member of the class above it, which answers nothing itself
    uncalled    a member a class of an application can override that nothing of FerroUI.DotNet calls, where the official packages do: the override is
                not heard. A name that is called of another type counts as called, so that there can be more of them
    refused     a member that only throws
    silent      an event no member of its class raises, or that takes no handlers, where the official class raises it

A constructor without parameters of a class of the property system is left out: that of its base class makes the object of FerroUI, which sets itself up.

`right` in `bindings/dotnet/unanswered.json` maps a pattern of members to the reason nothing is right there; one that begins with `base `, `uncalled ` or `refused `
is only for what the line of that word says, and the last two have no other reason.
"""

import argparse
import fnmatch
import json
import re
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SHIM = ROOT / "bindings" / "dotnet"
UPSTREAM = ROOT / "third_party" / "Avalonia" / "src"
RECORD = SHIM / "unanswered.json"
# The assembly without an official source to compare with.
SKIA = ROOT / "bindings" / "skia" / "src" / "SkiaSharp"
# The words a pattern of the record can begin with.
KINDS = ("base ", "uncalled ", "refused ")

# Comments, directives, texts and characters: a brace in them is none.
ASIDE = re.compile(r'//[^\n]*|/\*.*?\*/|\$*"""+.*?"""+|(?:@\$?|\$@)"(?:[^"]|"")*"|\$?"(?:\\.|[^"\\\n])*"|\'(?:\\.|[^\'\\\n])+\'|^[ \t]*#[^\n]*', re.S | re.M)
MARK = re.compile(r"[(){}\[\];]|=>|=(?!=)")
TYPE = re.compile(r"\b(class|struct|interface|enum|record)\s+(?:class\s+|struct\s+)?(\w+)")
NAMESPACE = re.compile(r"^\s*namespace\s+([\w.]+)")
# The words and the signs of a text, and the words after which a name is no declaration.
TOKEN = re.compile(r"\w+|=>|[^\w\s]")
SAYS = {"return", "await", "case", "when", "and", "or", "not", "is", "in", "else", "throw"}
CALLED = re.compile(r"([\w.]+|operator\s*\S+)\s*(?:<[^()]*>)?\s*$")
WORDS = {"public", "protected", "internal", "private", "static", "virtual", "override", "abstract", "sealed", "new", "unsafe", "async", "extern", "readonly", "partial", "required", "where", "ref"}
NOTHING = re.compile(r"(?:default|null|false|0(?:\.0)?[dfu]?)!?|default\([^()]*\)!?|new(?:\s*[\w.:]+)?\s*\(\s*(?:[-+]?0(?:\.0)?[dfu]?\s*(?:,\s*0(?:\.0)?[dfu]?\s*)*)?\)")
REFUSAL = re.compile(r"(?:=>|\{)\s*throw\b[^;]*;\s*\}?")
PLACE = re.compile(r"(?:=>|\{\s*return)\s*(?:this\.)?(_?\w+)\s*;\s*\}?")


class Type:
    """A type with all its parts: the words before it and each type around it, its form, the names behind its colon, its text and its members."""

    def __init__(self, name, words, form, bases, text, members):
        self.name, self.words, self.form, self.bases, self.text, self.members = name, words, form, bases, text, members


class Member:
    """A member: its form (`method`, `new`, `property`, `field` or `event`), its parameters, and the text of what it does, for a property by accessor."""

    def __init__(self, form, name, words, parameters=(), does=None, start=""):
        self.form, self.name, self.words, self.parameters, self.does, self.start = form, name, words, tuple(parameters), does, start


def plain(text):
    """The text with its comments blank, and with its strings as `""`; each keeps its length."""
    def blank(found):
        one = found[0]
        quote = one.find('"')
        lines = re.sub(r"[^\n]", " ", one)
        return lines if quote < 0 or one.startswith(("//", "/*")) or one.lstrip().startswith("#") else '"' + lines[1:-1] + '"'
    return ASIDE.sub(blank, text)


def closing(text, at):
    """The place behind the bracket that closes the one at a place."""
    depth = 0
    for found in re.compile(r"[(){}\[\]]").finditer(text, at):
        depth += 1 if found[0] in "({[" else -1
        if depth == 0:
            return found.end()
    return len(text)


def ends(text, at):
    """The place of the semicolon that ends an expression."""
    while found := re.compile(r"[({\[;]|[)}\]]").search(text, at):
        if found[0] == ";" or found[0] in ")}]":
            return found.start()
        at = closing(text, found.start())
    return len(text)


def split(text):
    parts, depth, start = [], 0, 0
    for at, sign in enumerate(text):
        depth += (sign in "([{<") - (sign in ")]}>" and text[at - 1:at + 1] != "=>")
        if sign == "," and depth == 0:
            parts.append(text[start:at])
            start = at + 1
    return [part for part in [*parts, text[start:]] if part.strip()]


def names_of(parameters):
    """The names of parameters, without their attributes, types and defaults."""
    found = [re.search(r"@?(\w+)\s*$", re.split(r"(?<![=!<>])=(?![=>])", part)[0]) for part in split(parameters)]
    return [one[1] for one in found if one]


def head_of(text):
    """A head without its attributes."""
    text = text.strip()
    while text.startswith("["):
        text = text[closing(text, 0):].strip()
    return text


def accessors(block):
    """What the accessors of a property do; one without a body is `;`."""
    found = {}
    at = 0
    while one := re.compile(r"\b(get|set|init)\b\s*(;|=>|\{)").search(block, at):
        start = one.start(2)
        end = start + 1 if one[2] == ";" else closing(block, start) if one[2] == "{" else ends(block, one.end()) + 1
        found["set" if one[1] == "init" else one[1]] = block[start:end]
        at = end
    return found


def types_of(text, source, at=0, end=None, outer="", words=()):
    """The types of a text whose texts are blank, which `source` has, and at the end the members that are in no type."""
    end = len(text) if end is None else end
    members, start = [], at
    while found := MARK.search(text, at, end):
        sign, place = found[0], found.start()
        if sign in "([":
            at = closing(text, place)
            continue
        if sign == "=" and re.search(r"\boperator\s*[!=<>]$", text[start:place]):
            at = found.end()
            continue
        head = head_of(text[start:place])
        if sign == "{" and (space := NAMESPACE.match(head)):
            stop = closing(text, place)
            yield from types_of(text, source, place + 1, stop - 1, f"{outer}.{space[1]}".lstrip("."), words)
        elif sign == ";" and (space := NAMESPACE.match(head)):
            yield from types_of(text, source, found.end(), end, space[1], words)
            return
        elif sign in "{;" and (kind := TYPE.search(re.split(r"[(:]", head)[0])) and "=" not in head.split("(")[0]:
            stop = closing(text, place) if sign == "{" else found.end()
            name = f"{outer}.{kind[2]}".lstrip(".")
            before = (*words, set(head[:kind.start()].split()))
            if kind[1] != "enum":
                *inner, own = types_of(text, source, place + 1, stop - 1, name, before) if sign == "{" else [[]]
                # The parameters of a record are properties of it.
                if kind[1] == "record" and (given := re.match(r"\s*(?:<[^()]*>)?\s*\(", head[kind.end():])):
                    given = head[kind.end() + given.end():closing(head, kind.end() + given.end() - 1) - 1]
                    own += [Member("property", one, {"public"}, does={"get": ";", "set": ";"}) for one in names_of(given)]
                yield from inner
                bases = [re.sub(r"<.*|\(.*", "", one, flags=re.S).strip().rsplit(".", 1)[-1] for one in split(re.sub(r"\bwhere\b.*", "", head[kind.end():], flags=re.S).partition(":")[2])]
                yield Type(name, before, kind[1], bases, source[place + 1:stop - 1] if sign == "{" else "", own)
        elif sign in ")}]":
            stop = found.end()
        else:
            stop = closing(text, place) if sign == "{" else found.end() if sign == ";" else ends(text, found.end()) + 1
            if member := member_of(head, sign, text[place:stop], outer):
                members.append(member)
            # A property may have a value behind its accessors.
            if sign == "{" and (value := re.compile(r"\s*=(?![=>])").match(text, stop)):
                stop = ends(text, value.end()) + 1
                if member:
                    member.start = text[value.end():stop - 1]
        at = start = stop
    if members or outer:
        yield members


def member_of(head, sign, does, outer):
    words = set(re.findall(r"\w+", re.split(r"[(<\[]", head)[0])) & WORDS
    if not head or "delegate" in head.split("(")[0].split():
        return None
    if "event" in head.split("(")[0].split():
        name = re.search(r"([\w.]+)\s*$", head)
        return Member("event", name[1], words, does=does if sign == "{" else "") if name and "." not in name[1] else None
    group = re.search(r"\(", head)
    while group:
        called = CALLED.search(head[:group.start()])
        if called and called[1] not in WORDS:
            name = re.sub(r"\s", "", called[1])
            if "." in name:
                return None
            stop = closing(head, group.start())
            is_new = name == outer.rsplit(".", 1)[-1]
            if is_new and "static" in words:
                return None
            return Member("new" if is_new else "method", name, words, names_of(head[group.start() + 1:stop - 1]), None if sign == ";" else does, head[stop:].strip())
        group = re.compile(r"\(").search(head, closing(head, group.start()))
    if item := re.search(r"\bthis\s*\[", head):
        name, parameters = "this", names_of(head[item.end():closing(head, item.end() - 1) - 1])
    elif found := re.search(r"([\w.]+)\s*$", head):
        name, parameters = found[1], ()
        if "." in name:
            return None
    else:
        return None
    if sign in "=;":
        return Member("field", name, words, start=does[1:-1].strip() if sign == "=" else "")
    return Member("property", name, words, parameters, {"get": does} if sign == "=>" else accessors(does))


def is_nothing(does):
    """Whether a body is empty, or only gives the default of a type."""
    text = does.strip()
    if text.startswith("=>"):
        return bool(NOTHING.fullmatch(text[2:].rstrip(";").strip()))
    text = re.sub(rf"\w+\s*=\s*(?:{NOTHING.pattern})\s*;", "", text[1:-1]).strip()
    return not text or bool(re.fullmatch(rf"return\s+(?:{NOTHING.pattern})\s*;", text))


def is_refusal(does):
    """Whether a body only throws."""
    return bool(REFUSAL.fullmatch(does.strip()))


def is_chain(member):
    """Whether a constructor gives another one something."""
    return member.form == "new" and member.start.startswith(":") and not re.search(r":\s*\w+\s*\(\s*\)$", member.start)


def calls_base(member):
    """Whether an override only calls the member above it."""
    does = member.does if isinstance(member.does, str) else member.does.get("get", "") if member.does and len(member.does) == 1 else ""
    return "override" in member.words and bool(re.fullmatch(rf"(?:=>|\{{\s*(?:return)?)\s*base\.{member.name}\b(?:\([^()]*\))?\s*;\s*\}}?", does.strip()))


def called(text):
    """The names a text calls or reads: of an object, or alone where it is no declaration. What an override calls of its base is no call."""
    names = set()
    before, last = "", ";"
    tokens = TOKEN.findall(text)
    for name, sign in zip(tokens, [*tokens[1:], ";"]):
        if name[0].isalpha() or name[0] == "_":
            if last == ".":
                if before != "base":
                    names.add(name)
            elif sign in "(;,)}" and (last in SAYS or not (last[-1].isalnum() or last in ("_", ">", "]", "?"))):
                names.add(name)
        before, last = last, name
    return names


def is_open(one, member):
    """Whether a class of an application can override a member of a type."""
    return one.form == "class" and member.form != "event" and "sealed" not in one.words[-1] and bool(member.words & {"virtual", "abstract"}) and member.name != "this"


def is_heard(event, text):
    """Whether a class raises an event, or gives its handlers to something else."""
    if event.does:
        return not re.fullmatch(r"(?:\s*(?:add|remove)\s*\{\s*\}\s*)*", event.does.strip()[1:-1])
    others = re.sub(rf"\bevent\b[^;{{]*\b{event.name}\b", "", text)
    return bool(re.search(rf"(?<!\.)\b{event.name}\b(?!\s*(?:[-+]=|<|\w|\{{|=>))|\bthis\.{event.name}\b(?!\s*[-+]=)", others))


def is_place(member):
    """Whether a property only gives and takes the value of one field: the name of another property has a capital."""
    got = PLACE.fullmatch(member.does.get("get", "").strip())
    put = re.sub(r"\s|this\.", "", member.does.get("set", ";"))
    return bool(got) and not got[1][0].isupper() and put in (";", f"=>{got[1]}=value;", f"{{{got[1]}=value;}}")


def read(paths):
    """The types of some files by their whole names, with the parts of each together."""
    types = {}
    for path in paths:
        source = path.read_text(encoding="utf-8-sig", errors="replace")
        for one in types_of(plain(source), source):
            if not isinstance(one, Type):
                continue
            known = types.setdefault(one.name, one)
            if known is not one:
                known.text += one.text
                known.members += one.members
                # The base class is first, whichever part names it: the parts may be read in any order.
                known.bases = sorted(known.bases + one.bases, key=lambda base: bool(re.match(r"I[A-Z]", base)))
    return types


def _unproject(name):
    """Map a FerroUI.* type name to its corresponding reference type name when comparing with reference sources."""
    if name == "FerroUI":
        return "Avalonia"
    if name.startswith("FerroUI."):
        name = "Avalonia." + name[len("FerroUI."):]
    return re.sub(r"\bFerro(?=[A-Z])", "Avalonia", name)


def official(types, name, member):
    """What the official members of the same name and parameters do."""
    lookup = name if name in types else _unproject(name)
    if lookup not in types:
        return []
    name = lookup
    named = [one for one in types[name].members if one.name == member.name]
    same = [one for one in named if one.form == member.form]
    for one in same if member.form == "event" else []:
        one.text = types[name].text
    if not same and member.form == "field":
        return [Member("field", one.name, one.words, start=re.sub(r"^=>|;$", "", one.does["get"]).strip()) for one in named if one.form == "property" and "get" in one.does]
    return [one for one in same if one.parameters == member.parameters] or [one for one in same if len(one.parameters) == len(member.parameters)]


def verdict(member, others, text, above=None, alone=False):
    """Why a member answers nothing, and an example of what the official one does; None when it answers. `above` finds the member an override calls, and `alone`
    says that there is no official source."""
    def differs(does):
        """The official members of which one does something; it is not in the source where a tool of the build writes it."""
        return "its source is not here" if alone else "it is written by a tool of its build" if not others else next((one for one in map(does, others) if one), None)

    def bodies(one):
        return [does for does in ([one.does] if isinstance(one.does, str) else (one.does or {}).values()) if does and does != ";"]

    if any(map(is_refusal, bodies(member))):
        found = differs(lambda other: next((does for does in bodies(other) if not is_refusal(does)), None))
        return found and ("refused", found)
    if member.form == "event":
        if "abstract" in member.words or is_heard(member, text):
            return None
        return next((("silent", "it raises it" if not other.does else other.does) for other in others if is_heard(other, other.text)), None)
    if member.form == "field":
        if member.start.rstrip("!") != "default":
            return None
        found = differs(lambda other: other.start if other.start and not NOTHING.fullmatch(other.start) else None)
        return found and ("nothing", found)
    if above and calls_base(member):
        base = above(member)
        if base is None or not is_nothing(base.does if isinstance(base.does, str) else base.does.get("get") or ";"):
            return None
        found = next((does for one in others for does in [one.does if isinstance(one.does, str) else (one.does or {}).get("get", ";")] if does and does != ";" and not is_nothing(does) and not calls_base(one)), None)
        return found and ("base", found)
    if member.form in ("method", "new"):
        if member.does is None or not is_nothing(member.does) or is_chain(member):
            return None
        if member.form == "new" and not member.parameters and not others and not alone:
            return None
        found = differs(lambda other: other.does if other.does and not is_nothing(other.does) else other.start if is_chain(other) else None)
        return found and ("nothing", found)
    got, put = member.does.get("get"), member.does.get("set")
    if got and got != ";" and is_nothing(got):
        found = differs(lambda other: other.does.get("get") if other.does.get("get", ";") != ";" and not is_nothing(other.does["get"]) else other.start or None if other.does.get("get") == ";" else None)
        if found:
            return "nothing", found
    if put and put != ";" and is_nothing(put):
        found = differs(lambda other: other.does.get("set") if other.does.get("set") and not is_nothing(other.does["set"]) else None)
        return found and ("set", found)
    if got == ";" and put in (None, ";") and "abstract" not in member.words:
        found = differs(lambda other: None if is_place(other) else other.does.get("get") if other.does.get("get", ";") != ";" and not is_nothing(other.does["get"]) else other.does.get("set") if other.does.get("set", ";") != ";" else None)
        if put:
            # Another member of the class reads it: what it gives to FerroUI, as a rule. Its text and its comparison do nothing with it.
            others_of_it = re.sub(r"[^\n]*\b(?:ToString|Equals|GetHashCode)\([^\n]*", "", text)
            is_read = re.search(rf"\b{member.name}\b(?!\s*(?:=(?![=>])|\{{)|[^;{{]*\)\s*=(?![=>]))", others_of_it)
            return None if is_read or not found else ("kept", found)
        is_given = member.start or re.search(rf"(?<![\w.])(?:this\.)?{member.name}\s*(?:=(?![=>])|,[^;]*\)\s*=(?![=>])|\)\s*=(?![=>]))", text)
        return None if is_given else ("unset", found or "its constructor gives it")
    return None


def unanswered():
    """The members that answer nothing, by assembly: the name, what is missing, and what the official one does."""
    types = read(sorted(UPSTREAM.rglob("*.cs")))
    folders = [folder for folder in sorted((SHIM / "src").iterdir()) if (folder.name == "FerroUI" or folder.name.startswith("FerroUI.") and not folder.name.startswith("FerroUI.DotNet.")) and (folder / "Generated" / f"{folder.name}.g.cs").is_file()] + [SKIA]
    parts = {folder.name: read(path for path in sorted(folder.rglob("*.cs")) if not {"bin", "obj"} & set(path.parts)) for folder in folders}
    # The constructor of the base class makes the object of FerroUI, which sets itself up.
    bases = {one.name.rsplit(".", 1)[-1]: one.bases for all_parts in parts.values() for one in all_parts.values() if one.form == "class" and one.bases}

    classes = {one.name.rsplit(".", 1)[-1]: one for all_parts in parts.values() for one in all_parts.values() if one.form == "class"}

    def above(name, member):
        """The member an override of a class calls, through the ones that only call the next."""
        seen = {name}
        while (name := next(iter(bases.get(name, [])), None)) and name not in seen and name in classes:
            seen.add(name)
            same = [one for one in classes[name].members if one.name == member.name and one.form == member.form and len(one.parameters) == len(member.parameters) and one.does]
            # A generated file can be older than the one with the member that answers.
            same = [one for one in same if not calls_base(one)] if same else []
            if same:
                return next((one for one in same if not is_nothing(one.does if isinstance(one.does, str) else one.does.get("get") or ";")), same[0])
        return None

    def is_object(name):
        seen = set()
        while name != "FerroObject" and name in bases and name not in seen:
            seen.add(name)
            name = bases[name][0]
        return name == "FerroObject"

    skia = called("\n".join(plain(path.read_text(encoding="utf-8-sig", errors="replace")) for path in sorted(SKIA.rglob("*.cs")) if not {"bin", "obj"} & set(path.parts)))
    here = called("\n".join(plain(path.read_text(encoding="utf-8-sig", errors="replace")) for folder in folders for path in sorted(folder.rglob("*.cs")) if not {"bin", "obj"} & set(path.parts)))
    there = called("\n".join(plain(path.read_text(encoding="utf-8-sig", errors="replace")) for path in sorted(UPSTREAM.rglob("*.cs"))))
    found = {}
    for folder in folders:
        known = {} if folder == SKIA else types
        for name, one in parts[folder.name].items():
            if folder == SKIA or not all("public" in words or "protected" in words and "private" not in words for words in one.words):
                continue
            for member in one.members:
                if is_open(one, member) and member.words & {"public", "protected"} and "private" not in member.words and member.name in there and member.name not in here:
                    shown = f"{name}.{member.name}" + (f"({', '.join(member.parameters)})" if member.form == "method" else "")
                    found.setdefault(folder.name, {})[shown] = "uncalled", "the official packages call it"
        generated = read([folder / "Generated" / f"{folder.name}.g.cs"])
        by_hand = read(path for path in sorted((folder / "Runtime").rglob("*.cs")) if not {"bin", "obj"} & set(path.parts))
        for is_written, one in [*((False, one) for one in generated.values()), *((True, one) for one in by_hand.values())]:
            # A handwritten part may leave the words of its type out.
            if one.form == "interface" or not all("public" in words or "protected" in words and "private" not in words for words in generated.get(one.name, one).words):
                continue
            for member in one.members:
                if not member.words & {"public", "protected"} or "private" in member.words or member.form == "new" and not member.parameters and is_object(member.name):
                    continue
                # What only FerroUI.DotNet has is no member an application misses.
                if is_written and folder != SKIA and not official(known, one.name, member):
                    continue
                if why := verdict(member, official(known, one.name, member), parts[folder.name][one.name].text, lambda member, of=one.name.rsplit(".", 1)[-1]: above(of, member), folder == SKIA):
                    if folder == SKIA and why[0] == "kept" and member.name in skia:
                        continue
                    shown = f"{one.name}.{'new' if member.form == 'new' else member.name}" + (f"({', '.join(member.parameters)})" if member.form in ("method", "new") or member.parameters else "")
                    found.setdefault(folder.name, {})[shown] = why
    return found


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--members", action="store_true")
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--only", default="")
    options = parser.parse_args()
    if not UPSTREAM.is_dir():
        print("the upstream source is not there: git submodule update --init third_party/Avalonia")
        return 0 if options.check else 1
    right = json.loads(RECORD.read_text(encoding="utf-8"))["right"] if RECORD.is_file() else {}
    used, opened, total = set(), 0, 0
    for assembly, members in unanswered().items():
        members = {name: why for name, why in members.items() if options.only.lower() in name.lower()}
        without = {}
        for name, why in members.items():
            reasons = [pattern for pattern in right if fnmatch.fnmatchcase(f"{why[0]} {name}" if pattern.startswith(KINDS) else name, pattern) and (why[0] not in ("uncalled", "refused") or pattern.startswith(KINDS))]
            used.update(reasons)
            if not reasons:
                without[name] = why
        total += len(members)
        opened += len(without)
        if members:
            kinds = Counter(kind for kind, _ in without.values())
            print(f"{len(without):7} {assembly:32} {', '.join(f'{number} {kind}' for kind, number in kinds.most_common())}")
        if options.members:
            for name, (kind, does) in sorted(without.items()):
                print(f"          {name}  {kind}: {' '.join(does.split())[:120]}")
    print(f"{opened:7} members answer nothing and have no reason; {total - opened} have one")
    idle = [pattern for pattern in right if pattern not in used] if not options.only else []
    for pattern in idle:
        print(f"  the reason for '{pattern}' has no member")
    if options.check and (opened or idle):
        print("Bind each of them to FerroUI, or say in bindings/dotnet/unanswered.json why nothing is right (`--members` lists them).")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
