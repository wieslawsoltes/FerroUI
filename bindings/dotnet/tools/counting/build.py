#!/usr/bin/env python3
"""Builds a library that stands between FerroUI.DotNet and the library of FerroUI and counts every crossing, exactly.

    build.py <output library> [<folder of FerroUI.DotNet>]

It has every function .NET imports, by the same name, and the functions of both tables. Each adds one to its counter and jumps to the
function of the real library, whatever its arguments are: the few instructions use only the registers a call may change. The functions of
.NET that FerroUI calls (`ManagedCallbacks`) are counted in the same way. No code of FerroUI or of FerroUI.DotNet knows of it:

    FERROUI_COUNTED_LIBRARY=<the library of FerroUI> FERROUI_AVALONIA_LIBRARY=<this one> dotnet ...

A test reads the counts with `ferroui_counting_*` (`counting.c`).
"""
import glob
import os
import platform
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
AVALONIA = os.path.abspath(sys.argv[2]) if len(sys.argv) > 2 else os.path.dirname(os.path.dirname(HERE))


def read(path):
    with open(os.path.join(AVALONIA, path), encoding="utf-8") as file:
        return file.read()


def sources():
    return [path for path in glob.glob(os.path.join(AVALONIA, "src", "**", "*.cs"), recursive=True) if os.sep + "obj" + os.sep not in path]


def imports():
    """The functions .NET imports by their names."""
    names = set()
    for path in sources():
        with open(path, encoding="utf-8") as file:
            text = file.read()
        names.update(re.findall(r'EntryPoint = "(ferro_\w+)"', text))
        names.update(re.findall(r"\[LibraryImport\([^\]]*\)\][^;]*?\bpartial [\w*<>., ]+? (ferro_\w+)\(", text))
    return sorted(names)


def api_table():
    """The functions of the table `ferro_avalonia_api_table` gives, in their order."""
    # It is generated now; versions before have it by hand.
    places = ["src/FerroUI.Avalonia.Interop/Generated/FerroApiTable.g.cs", "src/FerroUI.Avalonia.Interop/FerroNative.cs"]
    text = next(text for text in map(read, filter(lambda path: os.path.exists(os.path.join(AVALONIA, path)), places)) if "struct FerroAvaloniaApiTableNative" in text)
    body = text[text.index("struct FerroAvaloniaApiTableNative"):]
    body = body[: body.index("\n}")]
    # The fields are private, and a member has the name with a capital.
    return [name[1].upper() + name[2:] if name.startswith("_") else name for name in re.findall(r"(?:public|internal|private readonly) delegate\* unmanaged.*?> (\w+);", body)]


def bound_table():
    # Versions before the generated calls have none.
    if not os.path.exists(os.path.join(AVALONIA, "native/src/bound.rs")):
        return []
    text = read("native/src/bound.rs")
    # A function of an optional part is there twice: with the part, and for a library without it.
    names = list(dict.fromkeys(re.findall(r"Bound\(\w+::(?:\w+::)*(\w+) as ", text)))
    places = int(re.search(r"TABLE: \[Bound; (\d+)\]", text).group(1))
    if len(names) != places:
        sys.exit(f"bound.rs has {places} places and {len(names)} names")
    return names


def callbacks():
    """The functions of .NET that FerroUI calls for an element, in their order."""
    text = read("native/src/managed_calls.rs")
    body = text[text.index("pub struct ManagedCallbacks"):]
    return re.findall(r"pub (\w+): unsafe extern", body[: body.index("\n}")])


def jump(place, label, system, machine):
    prefix = "_" if system == "Darwin" else ""
    counts, targets = f"{prefix}ferroui_counts+{place * 8}", f"{prefix}ferroui_targets+{place * 8}"
    lines = [f".globl {prefix}{label}"] if label else []
    if label and system != "Darwin":
        lines.append(f".type {label}, %function")
    lines.append(f"{prefix}{label}:" if label else "")
    lines.append(f"{prefix}ferroui_jump_{place}:")
    if machine in ("arm64", "aarch64"):
        page, offset = ("@PAGE", "@PAGEOFF") if system == "Darwin" else ("", "")
        low = "" if system == "Darwin" else ":lo12:"
        lines += [f"adrp x16, {counts}{page}", f"ldr x17, [x16, {low}{counts}{offset}]", "add x17, x17, #1", f"str x17, [x16, {low}{counts}{offset}]",
                  f"adrp x16, {targets}{page}", f"ldr x16, [x16, {low}{targets}{offset}]", "br x16"]
    else:
        lines += [f"incq {counts}(%rip)", f"jmpq *{targets}(%rip)"]
    return lines


def main():
    output = os.path.abspath(sys.argv[1])
    system, machine = platform.system(), platform.machine()
    special = ["ferro_avalonia_api_table", "ferro_avalonia_bound", "ferro_avalonia_managed_callbacks"]
    named = [name for name in imports() if name not in special]
    tables = {"api": api_table(), "bound": bound_table(), "callback": callbacks()}
    # A function has a place for each way to it. The name of one of the first table is the one it has in .NET.
    places = [("call", name) for name in named]
    first = {}
    for table, names in tables.items():
        first[table] = len(places)
        places += [("callback" if table == "callback" else "call", name) for name in names]
    text = [".text", ".p2align 4"]
    for place, _ in enumerate(places):
        text += jump(place, named[place] if place < len(named) else None, system, machine)
    prefix = "_" if system == "Darwin" else ""
    text += [".section __DATA,__const" if system == "Darwin" else '.section .data.rel.ro,"aw"', ".p2align 3", f".globl {prefix}ferroui_jumps", f"{prefix}ferroui_jumps:"]
    text += [f".quad {prefix}ferroui_jump_{place}" for place, _ in enumerate(places)]
    stem = os.path.splitext(output)[0]
    with open(stem + ".s", "w", encoding="utf-8") as file:
        file.write("\n".join(line for line in text if line) + "\n")
    with open(stem + ".h", "w", encoding="utf-8") as file:
        file.write(f"#define PLACES {len(places)}\n#define NAMED {len(named)}\n")
        for table, names in tables.items():
            file.write(f"#define FIRST_{table.upper()} {first[table]}\n#define COUNT_{table.upper()} {len(names)}\n")
        file.write("static const char *const NAMES[] = {\n" + "".join(f'    "{"<" if kind == "callback" else ""}{name}",\n' for kind, name in places) + "};\n")
    library = ["-dynamiclib", "-undefined", "dynamic_lookup"] if system == "Darwin" else ["-shared", "-fPIC", "-ldl"]
    subprocess.run(["cc", "-O2", *library, f'-DTABLES="{stem}.h"', os.path.join(HERE, "counting.c"), stem + ".s", "-o", output], check=True)
    print(f"{len(named)} imports, {len(tables['api'])} and {len(tables['bound'])} functions of the tables, {len(tables['callback'])} calls of .NET: {output}")


main()
