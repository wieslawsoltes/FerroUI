#!/usr/bin/env python3
"""Links the library of FerroUI.DotNet with the exports its C# calls, and no other.

rustc exports every function of the C ABI from a `cdylib`, so that the linker keeps all of them and
what they reach: some 18,000, of which the packages call about a thousand. This is the linker of
that one crate (`-C linker=scripts/dotnet_linker.py`, `scripts/native_build.py`): it takes the
list of exports rustc made, leaves in it what the C# sources import by name, and calls the linker of the
platform, which drops the rest. The functions of the table (`bound.rs`) need no
export: the C# gets their addresses from `ferro_avalonia_bound`.

    python3 scripts/dotnet_linker.py --list      the functions the C# sources import
    FERROUI_LINKER=<linker>                        the linker that is called; without it `cc`, on Windows `link.exe`

The library is for macOS 13.3, and not for the 11.0 of a program in Rust: the C++ parts, built with a newer Xcode, call `std::__libcpp_verbose_abort`, which the
system has since then. Everything else it calls is older. (The run time of .NET 11 needs 14.0.) From 12 on the linker writes chained fixups, which are smaller.
(Page by page, on the first touch, the system changes only the images a program starts with; .NET loads this library later, and all of it is changed then.)
The version is changed in the arguments of this link alone: MACOSX_DEPLOYMENT_TARGET would have Skia built anew.

On Windows rustc starts it through `scripts/dotnet_linker.bat`, as it can not start a Python file there.

A list without functions of FerroUI (a build script, a macro) is left alone; the library itself without a list is an error.

With FERROUI_WHOLE_PROGRAM, which the build sets for a profile with link-time optimization, a link of the crates one by one is an error: Cargo
leaves that optimization out without a word when it believes that the build makes an rlib too.
"""

import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
# With the binding of Skia, which finds its table in this library where the application has both.
# The tests and the benchmarks count with two or three of their own what the packages share, so that they can check a library as it is shipped.
SOURCES = tuple(ROOT / "bindings" / place for place in ("dotnet/src", "skia/src", "dotnet/tests", "dotnet/benchmarks"))
# An entry point is a text; a name in a comment is none.
NAME = re.compile(r'"(ferro_[a-z0-9_]+)"')


def called():
    """The functions of the library that a C# source imports, generated or not."""
    names = set()
    for sources in SOURCES:
        for path in sorted(sources.rglob("*.cs")):
            if not {"obj", "bin"} & set(path.relative_to(sources).parts):
                names.update(NAME.findall(path.read_text(encoding="utf-8")))
    if "ferro_avalonia_api_table" not in names:
        raise SystemExit("the C# sources import no function of the library")
    return names


def narrowed(text, names):
    """A list of exports with only `names` in it: one of macOS, a name a line, a version script of ELF, or a module definition of Windows."""
    kept = []
    for line in text.splitlines():
        name = re.fullmatch(r"\s*_?(ferro_[A-Za-z0-9_]+)(?:;| DATA)?\s*", line)
        if name is None or name.group(1) in names:
            kept.append(line)
    return "\n".join(kept) + "\n"


def arguments(given):
    """The arguments, with those of response files in place, where rustc wrote some for a long command line."""
    for one in given:
        if one.startswith("@") and os.path.isfile(one[1:]):
            data = Path(one[1:]).read_bytes()
            if data.startswith(b"\xff\xfe"):
                # For the linker of Windows: UTF-16, each argument in quotation marks, those in it with a backslash.
                yield from (line.strip()[1:-1].replace('\\"', '"') for line in data.decode("utf-16").splitlines() if line.strip())
                continue
            text = data.decode("utf-8")
            yield from (line.replace("\\ ", " ").replace('\\"', '"').replace("\\\\", "\\") for line in text.splitlines() if line)
        else:
            yield one


def lists(given):
    """The paths of the lists of exports in the arguments: of macOS, ELF and Windows. An argument for the linker behind `cc` comes as `-Wl,a,b`,
    as `-Wl,a` and `-Wl,b`, or after `-Xlinker`."""
    plain = []
    for one in arguments(given):
        if one.startswith("-Wl,"):
            plain += one.split(",")[1:]
        elif one != "-Xlinker":
            plain.append(one)
    for one, after in zip(plain, [*plain[1:], ""]):
        if one in ("-exported_symbols_list", "--version-script"):
            yield after
        elif one.startswith(("--version-script=", "/DEF:")):
            yield re.split("[=:]", one, maxsplit=1)[1]


# The library as the output of the link.
LIBRARY = re.compile(r"(?:^|[/\\:])(?:lib)?ferroui_avalonia\.(?:dylib|so|dll)$")
# The crate the others are built on, as a library of its own among the inputs: after link-time optimization it has nothing to link.
CRATE = re.compile(r"(?:^|[/\\])libferroui_base-[0-9a-f]+\.rlib$")
# The lowest version of macOS the library is for.
MACOS = "13.3"
VERSION = re.compile(r"^(-mmacosx?-version-min=|(?:--target=)?[a-z0-9_]+-apple-macosx?)[0-9.]+$")


def for_macos(given):
    """The arguments for `cc` with the version of macOS of this library where they name one, as an option or in the name of a target, also in a
    response file, which is changed in its place."""
    for one in given:
        if one.startswith("@") and os.path.isfile(one[1:]) and not (data := Path(one[1:]).read_bytes()).startswith(b"\xff\xfe"):
            Path(one[1:]).write_text("\n".join(VERSION.sub(rf"\g<1>{MACOS}", line) for line in data.decode("utf-8").split("\n")), encoding="utf-8")
    return [VERSION.sub(rf"\g<1>{MACOS}", one) for one in given]


def without_idle_parts(plain):
    """For the library on macOS, the options that leave out what nothing in it calls and nothing of the system reads: the frameworks (each one it names
    is loaded with it, and MetalKit alone brings the model loader of the system along), and the table of where each function begins, for a tool that
    looks at a library without names. The library with names that is kept beside a release says it as well. With `-O2` functions that are equal,
    instruction by instruction and in all they refer to, stand in the library once, as they do on Windows (`/OPT:ICF`): the linker does it only when it is
    told that this is no build for debugging, and rustc does not tell it. The address of a function says nothing in Rust, and rustc folds what is equal
    before the last optimizations too."""
    return ["-Wl,-dead_strip_dylibs", "-Wl,-no_function_starts", "-Wl,-O2"] if any(LIBRARY.search(one) for one in plain) and any(VERSION.match(one) for one in plain) else []


def main():
    if sys.argv[1:] == ["--list"]:
        print("\n".join(sorted(called())))
        return 0
    given = sys.argv[1:]
    found = False
    for path in lists(given):
        text = Path(path).read_text(encoding="utf-8")
        if "ferro_avalonia_api_table" in text:
            Path(path).write_text(narrowed(text, called()), encoding="utf-8")
            found = True
    plain = list(arguments(given))
    if not found and any(LIBRARY.search(one) for one in plain):
        # A library with every function of the C ABI looks as good as one without, and is some megabytes larger.
        some = [one[:200] for one in plain if re.search("symbol|version-script|DEF:|^-Wl|^-Xlinker", one)]
        raise SystemExit(f"rustc gave no list of the exports of the library: {some}")
    if os.environ.get("FERROUI_WHOLE_PROGRAM") and any(LIBRARY.search(one) for one in plain) and any(CRATE.search(one) for one in plain):
        raise SystemExit("the crates of the library are linked one by one, without link-time optimization: give Cargo the --crate-type, before the --")
    # rustc puts the folder of the linker of Visual Studio first in the PATH it gives this process.
    linker = os.environ.get("FERROUI_LINKER") or (shutil.which("link.exe") or "link.exe" if os.name == "nt" else "cc")
    return subprocess.run([linker, *for_macos(given), *without_idle_parts(plain)]).returncode


if __name__ == "__main__":
    sys.exit(main())
