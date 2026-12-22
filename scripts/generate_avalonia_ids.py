#!/usr/bin/env python3
"""The numbers of the C ABI for `FerroUI.Avalonia` (.NET): reads the API model
(`bindings/model/ferroui-api.json`) and writes `FerroIds.g.cs`, the types, properties and events with
the numbers the native library knows them by, and the fingerprint of that list. It also writes
`added_types.rs`: the classes of the crates that are a feature of the library, which the model does not
have, by their numbers, the entries of the classes .NET has too (`FerroClasses.g.cs`, which the generator of the packages writes: run this
script again when a class came), and the properties whose values .NET has itself (`properties_of_net` of `bridge.json`).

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
ADDED = ROOT / "bindings/avalonia/native/src/added_types.rs"
BRIDGE = ROOT / "bindings/avalonia/bridge.json"
CLASSES = "bindings/avalonia/src/*/Generated/FerroClasses.g.cs"

# Names a nested class of constants cannot use.
RESERVED = {"Object", "String", "Event", "Delegate", "Type"}


def identifier(name: str) -> str:
    """The C# identifier of a name of the model (`TextElement.FontSize` -> `TextElement_FontSize`)."""
    text = "".join(c if c.isalnum() or c == "_" else "_" for c in name)
    if not text or text[0].isdigit():
        text = "_" + text
    return "_" + text if text in RESERVED else text


def added_classes() -> list:
    """The classes of the crates that are a feature of the library (`classes` of `bridge.json`): the model does not have them, so their numbers
    are below 0. Each with its path, its feature and the class above it, which stands for it in a library without the feature."""
    classes = {name: words for name, words in json.loads(BRIDGE.read_text(encoding="utf-8"))["classes"].items() if len(words) > 2}
    return [{"name": name, "id": -at, "rust_path": f"{words[0]}::{name}", "feature": words[2], "above": words[4]} for at, (name, words) in enumerate(classes.items(), 1)]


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


def lookup(title: str, entries: list) -> list:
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
    ]


LOOK = """    /// <summary>The number of the class of this name, below 0 for one of a crate that is a feature of the library.</summary>
    public static bool TryGetType(ReadOnlySpan<char> name, out long id)
    {
        uint hash = 2166136261;
        foreach (char c in name) hash = (hash ^ c) * 16777619;
        for (int place = (int)hash & TypePlaces.Length - 1; TypePlaces[place] is not 0 and var at; place = place + 1 & TypePlaces.Length - 1)
        {
            if (!Ascii.Equals(TypeNames[TypeStarts[at - 1]..TypeStarts[at]], name)) continue;
            id = TypeNumbers[at - 1];
            return true;
        }
        id = 0;
        return false;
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
        "public static class FerroIds",
        "{",
        f"    public const int AbiVersion = {model['abi_version']};",
        f"    public const long Fingerprint = {model['fingerprint']}L;",
        "",
        *constants("Types", types), "    /// <summary>The last number of a class.</summary>", f"    public const int LastType = {max(one['id'] for one in types)};", "",
        *constants("Properties", properties),
        *constants("Events", events),
        LOOK, "",
        *lookup("Type", types + added_classes()),
        "}",
    ]
    return "\n".join(lines) + "\n"


def named_entries(model: dict, maps: list) -> list:
    """The entries of the classes .NET has too: `maps` are the texts of `FerroClasses.g.cs`, with the number of each."""
    numbers = {int(number) for text in maps for number in re.findall(r'TypeMap<[^>]*FerroClassMap>\("(\d+)"', text)}
    entries = sorted(c["entry"] for c in model["classes"] if c["id"] in numbers and c.get("entry"))
    if not entries or len(entries) != len(numbers):
        raise SystemExit(f"{len(numbers)} classes in {CLASSES}, {len(entries)} of them with an entry in the model: write the packages first")
    return entries


def render_added(model: dict) -> str:
    """The classes with a number below 0, for the library, the entries of those .NET has too, and the properties whose values .NET has itself."""
    entries = named_entries(model, [path.read_text(encoding="utf-8-sig") for path in sorted(ROOT.glob(CLASSES))])
    added = added_classes()
    kept = json.loads(BRIDGE.read_text(encoding="utf-8"))["properties_of_net"]
    return "\n".join([
        "// Generated by scripts/generate_avalonia_ids.py from bindings/avalonia/bridge.json.",
        "",
        "use ferroui_base::TypeInfo;",
        "",
        "/// How many classes there are that the crates of these features have: their numbers are those from -1 down.",
        f"pub(crate) const COUNT: i64 = {len(added)};",
        *(line for feature in dict.fromkeys(c["feature"] for c in added) for line in (
            "", f"/// The class with this number of the feature `{feature}`.", f"#[cfg(feature = \"{feature}\")]",
            f"pub(crate) fn {feature.replace('-', '_')}(id: i64) -> Option<&'static TypeInfo> {{", "    Some(match id {",
            *(f"        {c['id']} => {c['rust_path']}::TYPE," for c in added if c["feature"] == feature), "        _ => return None,", "    })", "}")),
        "",
        "/// The class above the one with this number, which stands for it where its crate is not there.",
        "pub(crate) fn above(id: i64) -> Option<&'static TypeInfo> {",
        "    Some(match id {",
        *(f"        {c['id']} => {c['above']}::TYPE," for c in added),
        "        _ => return None,",
        "    })",
        "}",
        "",
        "/// Enters the classes of .NET, for a program that asks this library for them by their numbers: without the feature `all-types` a class is",
        "/// there only when its entry was called. One the library is linked into calls the entries of its classes itself.",
        "#[cfg(not(feature = \"all-types\"))]",
        "pub(crate) fn classes_of_net() {",
        f"    static ENTRIES: [extern \"C\" fn() -> i64; {len(entries)}] = [",
        *(f"        ferroui_capi::{entry}," for entry in entries),
        "    ];",
        "    ENTRIES.iter().for_each(|enter| {",
        "        enter();",
        "    });",
        "}",
        "",
        "/// The properties whose values .NET has itself, whatever FerroUI has of the name.",
        f"pub(crate) const OF_NET: [&str; {len(kept)}] = [", *(f"    \"{name}\"," for name in kept), "];",
    ]) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--check", action="store_true", help="exit 1 if a file is stale, write nothing")
    options = parser.parse_args()
    model = json.loads(MODEL.read_text(encoding="utf-8"))
    stale = 0
    for out, text in ((OUT, render(model)), (ADDED, render_added(model))):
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
