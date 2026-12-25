#!/usr/bin/env python3
"""The official tests that fail with FerroUI.DotNet, and why: every failure has a reason in bindings/dotnet/tests/UpstreamAvalonia/reasons.json, and every
reason a test that fails.

    python3 scripts/dotnet_official_failures.py up-*.log            what the logs of the suites say: the failures by reason
    python3 scripts/dotnet_official_failures.py up-*.log --check    fails for one without a reason, and for a reason nothing fails for

A log is what a suite writes (`dotnet run -c Release > up-Base.log`). In `reasons.json` a reason has the tests it is for, by class and method without their
namespace: `Class.Method`, or `Class.*` for all of them. A method with several rows of data is one entry, whichever of them fail.
"""

import argparse
import fnmatch
import json
import re
import sys
from collections import Counter
from pathlib import Path

REASONS = Path(__file__).resolve().parent.parent / "bindings" / "dotnet" / "tests" / "UpstreamAvalonia" / "reasons.json"
COLOUR = re.compile(r"\x1b\[[0-9;]*m")
FAILED = re.compile(r"^\s*(?:\[xUnit[^\]]*\]\s*)?(\S.*?) \[FAIL\]\s*$", re.M)
TOTAL = re.compile(r"Total: (\d+), Errors: (\d+), Failed: (\d+), Skipped: (\d+)")


def short(test):
    """`Class.Method` of a test: its namespace, the classes around it and its data do not matter."""
    return ".".join(re.split(r"[.+]", test.split("(")[0])[-2:])


def failures(log):
    """The tests that failed in a log, each once, also where the log names it again at its end."""
    return sorted(set(FAILED.findall(COLOUR.sub("", log))))


def by_reason(failed, reasons):
    """How many tests fail for each reason, those without one, and the entries nothing fails for."""
    found, unknown, used = Counter(), [], set()
    for test in failed:
        entry = next(((reason, name) for reason, names in reasons.items() for name in names if fnmatch.fnmatchcase(short(test), name)), None)
        if entry is None:
            unknown.append(test)
        else:
            found[entry[0]] += 1
            used.add(entry)
    return found, unknown, [name for reason, names in reasons.items() for name in names if (reason, name) not in used]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("logs", nargs="+", type=Path)
    parser.add_argument("--check", action="store_true")
    arguments = parser.parse_args()
    logs = {path: path.read_text(encoding="utf-8", errors="replace") for path in arguments.logs}
    failed, broken = [], []
    for path, log in logs.items():
        totals = TOTAL.findall(COLOUR.sub("", log))
        if not totals:
            broken.append(f"{path}: the suite did not end")
            continue
        print(f"{path.stem}: {totals[-1][0]} tests, {totals[-1][2]} failed, {totals[-1][3]} skipped")
        failed += failures(log)
    found, unknown, idle = by_reason(failed, json.loads(REASONS.read_text(encoding="utf-8")))
    for reason, count in found.most_common():
        print(f"{count:5} {reason}")
    broken += [f"without a reason: {test}" for test in unknown] + [f"nothing fails for: {name}" for name in idle]
    print("\n".join(broken))
    return 1 if arguments.check and broken else 0


if __name__ == "__main__":
    sys.exit(main())
