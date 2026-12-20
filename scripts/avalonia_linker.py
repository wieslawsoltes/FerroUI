#!/usr/bin/env python3
"""Links the library of FerroUI.Avalonia with the exports its C# calls, and no other.

rustc exports every function of the C ABI from a `cdylib`, so that the linker keeps all of them and
what they reach: some 18,000, of which the packages call about a thousand. This is the linker of
that one crate (`-C linker=scripts/avalonia_linker.py`, `scripts/native_build.py`): it takes the
list of exports rustc made, leaves in it what the C# sources name, and calls the linker of the
platform, which drops the rest.

    python3 scripts/avalonia_linker.py --list      the functions the C# sources name
    FERROUI_LINKER=<linker>                        the linker that is called; `cc` without it

A list without functions of FerroUI (a build script, a macro) is left alone.
"""

import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SOURCES = ROOT / "bindings" / "avalonia" / "src"
NAME = re.compile(r"\bferro_[a-z0-9_]+\b")
LIST = re.compile(r"^-Wl,(?:-exported_symbols_list,|--version-script=)(.+)$")


def called():
    """The functions of the library that a C# source names, generated or not."""
    names = set()
    for path in sorted(SOURCES.rglob("*.cs")):
        if not {"obj", "bin"} & set(path.relative_to(SOURCES).parts):
            names.update(NAME.findall(path.read_text(encoding="utf-8")))
    if not names:
        raise SystemExit(f"no function of the library is named in {SOURCES}")
    return names


def narrowed(text, names):
    """A list of exports with only `names` in it: one of macOS, a name a line, or a version script of ELF."""
    kept = []
    for line in text.splitlines():
        name = re.fullmatch(r"\s*_?(ferro_[A-Za-z0-9_]+);?\s*", line)
        if name is None or name.group(1) in names:
            kept.append(line)
    return "\n".join(kept) + "\n"


def arguments(given):
    """The arguments, with those of response files in place, where rustc wrote some for a long command line."""
    for one in given:
        if one.startswith("@") and os.path.isfile(one[1:]):
            text = Path(one[1:]).read_text(encoding="utf-8")
            yield from (line.replace("\\ ", " ").replace('\\"', '"').replace("\\\\", "\\") for line in text.splitlines() if line)
        else:
            yield one


def main():
    if sys.argv[1:] == ["--list"]:
        print("\n".join(sorted(called())))
        return 0
    given = sys.argv[1:]
    paths = [match.group(1) for match in map(LIST.match, arguments(given)) if match]
    for path in paths:
        text = Path(path).read_text(encoding="utf-8")
        if "ferro_avalonia_api_table" in text:
            Path(path).write_text(narrowed(text, called()), encoding="utf-8")
    return subprocess.run([os.environ.get("FERROUI_LINKER", "cc"), *given]).returncode


if __name__ == "__main__":
    sys.exit(main())
