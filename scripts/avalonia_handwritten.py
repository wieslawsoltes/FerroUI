#!/usr/bin/env python3
"""The C# of FerroUI.Avalonia that is written by hand: it only becomes less.

    python3 scripts/avalonia_handwritten.py            what there is, by project
    python3 scripts/avalonia_handwritten.py --check    fails when there is more than `bindings/avalonia/handwritten.json` says
    python3 scripts/avalonia_handwritten.py --write    records less; more is recorded with `--because <reason>` only

Counted are, in the C# sources of `bindings/avalonia/src` that nothing generates:

- `lines`: all lines;
- `imports`: functions of the library declared by hand, where the generator of the C ABI writes them;
- `unsafe`: places with `unsafe`, which generated code may use and other code only where memory is shared.

The rules are in docs/avalonia-shim-architecture.md, section 2.1: code is generated from the model and the C ABI, else it is upstream
source that is linked unchanged, and is written by hand last.
"""

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SOURCES = "bindings/avalonia/src"
RECORD = ROOT / "bindings" / "avalonia" / "handwritten.json"
WHAT = {
    "lines": re.compile(r"\n"),
    "imports": re.compile(r"\[\s*(?:LibraryImport|DllImport)\b"),
    "unsafe": re.compile(r"\bunsafe\b"),
}


def is_handwritten(path):
    return path.endswith(".cs") and not path.endswith(".g.cs") and "/Generated/" not in path


def count(text):
    """What one source adds to each number."""
    text = text if text.endswith("\n") or not text else text + "\n"
    return {name: len(pattern.findall(text)) for name, pattern in WHAT.items()}


def sources():
    listed = subprocess.run(["git", "ls-files", "-z", SOURCES], cwd=ROOT, capture_output=True, text=True, check=True)
    return [path for path in listed.stdout.split("\0") if is_handwritten(path) and (ROOT / path).is_file()]


def measured():
    projects = {}
    for path in sources():
        numbers = projects.setdefault(path.split("/")[3], dict.fromkeys(WHAT, 0))
        for name, number in count((ROOT / path).read_text(encoding="utf-8-sig")).items():
            numbers[name] += number
    return dict(sorted(projects.items()))


def total(projects):
    return {name: sum(numbers[name] for numbers in projects.values()) for name in WHAT}


def problems(recorded, now):
    """What became more."""
    return [f"{name}: {now[name]}, recorded are {recorded[name]}" for name in WHAT if now[name] > recorded[name]]


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--write", action="store_true")
    parser.add_argument("--because", metavar="REASON", help="why there is more, for --write; it is kept in the record")
    options = parser.parse_args()
    projects = measured()
    now = total(projects)
    record = json.loads(RECORD.read_text(encoding="utf-8")) if RECORD.exists() else None
    more = problems(record["total"], now) if record else []
    if options.write:
        if more and not options.because:
            print("more is written by hand than before; say why with --because:\n  " + "\n  ".join(more))
            return 1
        reasons = (record or {}).get("reasons", [])
        if more:
            reasons = [*reasons, {"was": record["total"], "is": now, "because": options.because}]
        RECORD.write_text(json.dumps({"total": now, "projects": projects, "reasons": reasons}, indent=2) + "\n", encoding="utf-8")
    for name, numbers in projects.items():
        print(f"{numbers['lines']:7} lines {numbers['imports']:5} imports {numbers['unsafe']:5} unsafe  {name}")
    print(f"{now['lines']:7} lines {now['imports']:5} imports {now['unsafe']:5} unsafe  in all")
    if options.check:
        if record is None:
            print(f"{RECORD.relative_to(ROOT)} is missing: run with --write")
            return 1
        if more:
            print("\nFerroUI.Avalonia has more C# written by hand than before (docs/avalonia-shim-architecture.md, section 2.1):")
            print("  " + "\n  ".join(more))
            print("Generate it from the C ABI, or link the upstream source. Where neither is possible: --write --because <reason>.")
            return 1
        if now != record["total"]:
            print("There is less than recorded: run with --write, so that it stays less.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
