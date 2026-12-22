#!/usr/bin/env python3
"""The numbers of the C ABI for `FerroUI.Avalonia` (.NET): reads the API model
(`bindings/model/ferroui-api.json`) and writes `FerroIds.g.cs`, the types, properties and events with
the numbers the native library knows them by, and the fingerprint of that list. It also writes
`table_sizes.rs`: how long the virtual table of every class of elements is, for the copies the library
makes of it (`managed.rs`).

The numbers belong to the model, so this file changes with it. A stale list does not fail to compile
and reports no error while it runs: values go to other properties. Two checks guard against it. CI
runs this script with `--check`, and `FerroNative` compares the fingerprint with the one of the
loaded library before its first call.

    python3 scripts/generate_avalonia_ids.py            # writes the files
    python3 scripts/generate_avalonia_ids.py --check    # exit 1 if one is stale
"""

import argparse
import json
import re
import sys

from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MODEL = ROOT / "bindings/model/ferroui-api.json"
OUT = ROOT / "bindings/avalonia/src/FerroUI.Avalonia.Interop/Generated/FerroIds.g.cs"
SIZES = ROOT / "bindings/avalonia/native/src/table_sizes.rs"
BRIDGE = ROOT / "bindings/avalonia/bridge.json"

KINDS = {
    "bool": "Bool", "number": "Number", "integer": "Integer", "string": "String", "enum": "Enum",
    "content": "Content", "object": "Object", "parsed": "Parsed",
}
# Names a nested class of constants cannot use.
RESERVED = {"Object", "String", "Event", "Delegate", "Type"}


def identifier(name: str) -> str:
    """The C# identifier of a name of the model (`TextElement.FontSize` -> `TextElement_FontSize`)."""
    text = "".join(c if c.isalnum() or c == "_" else "_" for c in name)
    if not text or text[0].isdigit():
        text = "_" + text
    return "_" + text if text in RESERVED else text


def kind(entry: dict) -> str:
    """The kind of the values of a property, as its first declaration has it."""
    declarations = entry.get("declarations") or [{}]
    return KINDS.get(declarations[0].get("value", {}).get("kind", "parsed"), "Unsupported")


def added_classes() -> list:
    """The classes of the crates that are a feature of the library (`classes` of `bridge.json`): the model does not have them, so their numbers
    are below 0. Each with its path, its feature and the class above it, which stands for it in a library without the feature."""
    classes = {name: words for name, words in json.loads(BRIDGE.read_text(encoding="utf-8"))["classes"].items() if len(words) > 2}
    return [{"name": name, "id": -at, "rust_path": f"{words[0]}::{name}", "feature": words[2], "above": words[4]} for at, (name, words) in enumerate(classes.items(), 1)]


def kept_properties(model: dict) -> list:
    """The styled properties the crates of the elements keep to themselves, which .NET may declare as well: the model does not have them, so their
    number here is 0, and .NET asks the library for it."""
    known = {p["name"] for p in model["properties"]}
    kinds = {"bool": "bool", "f64": "number", "i32": "integer", "Option<String>": "string", "Option<BoxedValue>": "content"}
    form = re.compile(r"pub\(crate\) fn \w+_property\(\)\s*->\s*StyledProperty<([^{]*)> \{\s*FerroProperty::register\w*::<(\w+), _>\(\s*\"(\w+)\"")
    found = {f"{of}.{name}": kinds.get(value, "parsed") for crate in ("src/FerroUI.Base", "src/FerroUI.Controls") for file in sorted((ROOT / crate).rglob("*.rs"))
             if "tests" not in str(file.relative_to(ROOT)) for value, of, name in form.findall(file.read_text(encoding="utf-8")) if name not in known}
    return [{"id": 0, "name": name, "declarations": [{"value": {"kind": value}}]} for name, value in found.items()]


def managed_properties() -> list:
    """The properties of controls whose values only .NET knows, though FerroUI has a property of the name (`managed` of `bridge.json`)."""
    return [{"id": -1, "name": name} for name in json.loads(BRIDGE.read_text(encoding="utf-8"))["managed"]]


def constants(title: str, entries: list) -> list:
    rows = sorted(entries, key=lambda e: e["id"])
    return [
        f"    public static class {title}", "    {",
        *(f"        public const long {identifier(e['name'])} = {e['id']}L;" for e in rows),
        "    }", "",
    ]


def hashed(name: str) -> int:
    """The number `FerroIds.Find` counts for a name (FNV-1a, 32 bits)."""
    number = 2166136261
    for c in name:
        number = (number ^ ord(c)) * 16777619 & 0xFFFFFFFF
    return number


def lookup(title: str, entries: list, kinds: bool) -> list:
    """The names, their numbers and the places of a hash table, all as data of the assembly: the program makes nothing of it at its start,
    and looks a name up without an object."""
    rows = sorted(entries, key=lambda e: e["name"].encode("utf-16-be"))
    size = 1
    while size < 2 * len(rows):
        size *= 2
    places, starts, text = [0] * size, [0], ""
    for at, row in enumerate(rows, 1):
        if not row["name"].isascii():
            raise SystemExit(f"{row['name']}: a name that is not ASCII")
        place = hashed(row["name"]) & size - 1
        while places[place]:
            place = place + 1 & size - 1
        places[place] = at
        text += row["name"]
        starts.append(len(text))
    if len(text) > 65535:
        raise SystemExit(f"{title}: the names are longer than their places can say")

    def data(kind: str, name: str, values: list) -> list:
        lines = [", ".join(map(str, values[at:at + 32])) for at in range(0, len(values), 32)]
        return [f"    private static ReadOnlySpan<{kind}> {title}{name} =>", "    [", *(f"        {line}," for line in lines), "    ];"]

    return [
        f"    private static ReadOnlySpan<byte> {title}Names =>",
        *(f'        "{text[at:at + 150]}"u8{";" if at + 150 >= len(text) else " +"}' for at in range(0, len(text), 150)),
        *data("ushort", "Starts", starts), *data("ushort", "Places", places), *data("int", "Numbers", [row["id"] for row in rows]),
        *(data("byte", "Kinds", [list(KINDS.values()).index(kind(row)) + 1 if kind(row) in KINDS.values() else 9 for row in rows]) if kinds else []),
    ]


LOOK = """    /// <summary>The number of the class of this name, below 0 for one of a crate that is a feature of the library.</summary>
    public static bool TryGetType(ReadOnlySpan<char> name, out long id)
    {
        int at = Find([], name, TypeNames, TypeStarts, TypePlaces);
        id = at < 0 ? 0 : TypeNumbers[at];
        return at >= 0;
    }

    /// <summary>The number and the kind of the property of this name, or of this one of a class: -1 for one whose values only .NET knows.</summary>
    public static bool TryGetProperty(ReadOnlySpan<char> owner, ReadOnlySpan<char> name, out long id, out FerroPropKind kind)
    {
        int at = Find(owner, name, PropertyNames, PropertyStarts, PropertyPlaces);
        (id, kind) = at < 0 ? (0, default) : (PropertyNumbers[at], (FerroPropKind)PropertyKinds[at]);
        return at >= 0;
    }

    private static int Find(ReadOnlySpan<char> owner, ReadOnlySpan<char> name, ReadOnlySpan<byte> names, ReadOnlySpan<ushort> starts, ReadOnlySpan<ushort> places)
    {
        uint hash = 2166136261;
        foreach (char c in owner) hash = (hash ^ c) * 16777619;
        int before = owner.Length == 0 ? 0 : owner.Length + 1;
        if (before != 0) hash = (hash ^ '.') * 16777619;
        foreach (char c in name) hash = (hash ^ c) * 16777619;
        for (int place = (int)hash & places.Length - 1; places[place] is not 0 and var at; place = place + 1 & places.Length - 1)
        {
            var known = names[starts[at - 1]..starts[at]];
            if (known.Length == before + name.Length && Ascii.Equals(known[before..], name) && (before == 0 || known[before - 1] == '.' && Ascii.Equals(known[..(before - 1)], owner))) return at - 1;
        }
        return -1;
    }"""


def render(model: dict) -> str:
    types, properties, events = model["classes"], model["properties"], model["events"]
    lines = [
        "// <auto-generated>",
        "// Generated by scripts/generate_avalonia_ids.py from bindings/model/ferroui-api.json.",
        "// </auto-generated>",
        "#nullable enable",
        "using System.Text;",
        "",
        "namespace FerroUI.Avalonia.Interop;",
        "",
        "public enum FerroPropKind : byte { Bool = 1, Number = 2, Integer = 3, String = 4, Enum = 5, Content = 6, Object = 7, Parsed = 8, Unsupported = 9 }",
        "",
        "public static class FerroIds",
        "{",
        f"    public const int AbiVersion = {model['abi_version']};",
        f"    public const long Fingerprint = {model['fingerprint']}L;",
        "",
        *constants("Types", types),
        *constants("Properties", properties),
        *constants("Events", events),
        LOOK, "",
        *lookup("Type", types + added_classes(), False), "",
        *lookup("Property", properties + kept_properties(model) + managed_properties(), True),
        "}",
    ]
    return "\n".join(lines) + "\n"


def render_sizes(model: dict) -> str:
    """The table of the sizes: the classes a crate makes public."""
    paths = sorted({c["rust_path"] for c in model["classes"] if c["rust_path"]})
    return "\n".join([
        "// Generated by scripts/generate_avalonia_ids.py from bindings/model/ferroui-api.json.",
        "",
        "use ferroui_base::{ObjectType, StaticType, TypeInfo};",
        "",
        "macro_rules! sizes {",
        "    ($($(#[$when:meta])* $class:path,)*) => {",
        "        &[$($(#[$when])* (<$class as StaticType>::TYPE, std::mem::size_of::<<$class as ObjectType>::VTable>()),)*]",
        "    };",
        "}",
        "",
        "/// The classes and the sizes of their virtual tables.",
        "pub(crate) static SIZES: &[(&TypeInfo, usize)] = sizes!(",
        *(f"    {path}," for path in paths),
        *(f"    #[cfg(feature = \"{c['feature']}\")]\n    {c['rust_path']}," for c in added_classes()),
        ");",
        "",
        "/// The class of a crate that is a feature of the library, by its number: the class above it where the feature is not on.",
        "pub(crate) fn added_type(id: i64) -> Option<&'static TypeInfo> {",
        "    Some(match id {",
        *(line for c in added_classes() for line in (
            f"        #[cfg(feature = \"{c['feature']}\")]", f"        {c['id']} => {c['rust_path']}::TYPE,",
            f"        #[cfg(not(feature = \"{c['feature']}\"))]", f"        {c['id']} => {c['above']}::TYPE,")),
        "        _ => return None,",
        "    })",
        "}",
    ]) + "\n"


def added_functions(model: dict) -> list:
    """The classes the crates of the elements keep to themselves that add functions to their virtual table: the library takes the size
    of the class above for these, so there may be none."""
    known = {c["rust_path"].rsplit("::", 1)[-1] for c in model["classes"] if c["rust_path"]}
    found = []
    for crate in ("src/FerroUI.Base", "src/FerroUI.Controls"):
        for file in (ROOT / crate).rglob("*.rs"):
            if "tests" in file.name or "tests" in file.parent.name:
                continue
            for made in re.finditer(r"ferro_class!\s*[({]\s*(?:#\[[^\]]*\]\s*)*(\w+)\s*:\s*[\w:]+\s*(\S)", file.read_text(encoding="utf-8")):
                if made[1] not in known and made[2] != ")":
                    found.append(f"{file.relative_to(ROOT)}: {made[1]}")
    return found


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--check", action="store_true", help="exit 1 if a file is stale, write nothing")
    options = parser.parse_args()
    model = json.loads(MODEL.read_text(encoding="utf-8"))
    if added := added_functions(model):
        print("functions in the virtual tables of classes that are not public: " + ", ".join(added))
        return 1
    stale = 0
    for out, text in ((OUT, render(model)), (SIZES, render_sizes(model))):
        if out.exists() and out.read_bytes().replace(b"\r\n", b"\n") == text.encode("utf-8"):
            continue
        if options.check:
            stale = 1
            print(f"{out.name} is stale: run python3 scripts/generate_avalonia_ids.py and commit what it writes", file=sys.stderr)
        else:
            out.write_bytes(text.encode("utf-8"))
            print(f"wrote {out.name}")
    return stale


if __name__ == "__main__":
    sys.exit(main())
