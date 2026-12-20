#!/usr/bin/env python3
"""The name of the upstream project stays out of the sources: only docs/, scripts/, bindings/ and NOTICE.md may have it.

    python3 scripts/conventions/upstream-name.py [<file or folder>...]

The package `FerroUI.Avalonia` is FerroUI's own: the model of its bindings (`formal/FerroLean/Bindings/Avalonia`) and the contracts of
its sources name it, its folder (`bindings/avalonia`) and the code in it. These are left out; every other name is an error.
"""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
# The model of the bindings, and the check that reads it beside them.
MODEL = ("formal/FerroLean/Bindings/Avalonia/", "formal/tools/check_boundary_map.py")
PLACES = ["src", "external", "tests", "samples", "native", "formal", "Cargo.toml"]
NAME = re.compile(r"avalonia|axaml|avares|\bavn", re.IGNORECASE)
# The package, its folder, the module of its model, and what these two write.
OWN = re.compile(
    r"FerroUI\.Avalonia(?:\.[A-Za-z]+)*"
    r"|bindings/avalonia(?:/[\w./`-]*)?"
    r"|Bindings[./]Avalonia(?:[./][\w./]*)?"
    r"|(?:lib)?ferroui[_-]avalonia[\w-]*|ferro_avalonia_\w+|FERRO(?:UI)?_AVALONIA_\w+"
    r"|\bavalonia[._-](?:boundary|budgets|shim)[\w.-]*|--avalonia\b"
    # The contracts and the checks of the model.
    r"|\"avalonia\.[a-z0-9_.]+\"|\[avalonia-map\]")


def named(text):
    """The lines that name the upstream project, with their numbers."""
    if not NAME.search(text):
        return []
    found, above = [], ""
    for number, line in enumerate(text.splitlines(), 1):
        # The pattern of a contract is code of the file in the line above it.
        is_pattern = line.lstrip().startswith('"pattern"') and '"file": "bindings/avalonia/' in above
        if NAME.search(line) and not is_pattern and NAME.search(OWN.sub("", line)):
            found.append((number, line.strip()))
        above = line
    return found


def files(places):
    listed = subprocess.run(["git", "ls-files", "-z", "--", *places], cwd=ROOT, capture_output=True, text=True, check=True)
    return [path for path in listed.stdout.split("\0") if path and not path.endswith("NOTICE.md") and not path.startswith(MODEL) and (ROOT / path).is_file() and not (ROOT / path).is_symlink()]


def main():
    found = 0
    for path in files(sys.argv[1:] or PLACES):
        data = (ROOT / path).read_bytes()
        if b"\0" in data[:8000]:
            continue
        for number, line in named(data.decode("utf-8", errors="replace")):
            found += 1
            print(f"{path}:{number}: {line[:160]}")
    if found:
        print("::error::the lines above name the upstream project; only docs/, scripts/, bindings/ and NOTICE.md may")
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
