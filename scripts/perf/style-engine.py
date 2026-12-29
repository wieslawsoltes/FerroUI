#!/usr/bin/env python3
"""The benchmarks of styles, the old engine beside the new one, and the guard of their counts.

    scripts/perf/style-engine.py                        everything
    scripts/perf/style-engine.py --only 'pointer;attach.'  the cases whose names contain one of the parts
    scripts/perf/style-engine.py --short                the groups of what happens all the time
    scripts/perf/style-engine.py --check                fails when a count grew, or a case is slower than the old engine
    scripts/perf/style-engine.py --update               writes the counts of this run as those to keep
    scripts/perf/style-engine.py --markdown             prints the table as Markdown

A case is a line: the instructions of an operation with the old engine and with the new one and the factor between them,
the same for the time, and the bytes and blocks that the new one allocates. The factor of the instructions decides: the
time of a busy machine does not.

The counts to keep are in `style-engine-counts.json` beside this script: `instructions` and `blocks` of the new engine
for each case, and `slower`, why a case may be slower than the old engine.
"""

import argparse
import json
import os
import pathlib
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent.parent
COUNTS = HERE / "style-engine-counts.json"
SHORT = ["restyle: ", "attach: ", "detach: ", "pointer: ", "focus: ", "select: ", "class: ", "recycle: ", "variant: light to dark, 1,000, Fluent", "style: "]
# An operation that grows by less than either of these has not grown: what the allocator and the system do is in the count.
GROWTH = 1.03
SMALL = 25
FAILED = []


def build(profile):
    def run(arguments):
        command = ["cargo", *arguments, "--offline", "--locked", "--message-format=json-render-diagnostics"]
        done = subprocess.run(command, cwd=ROOT, stdout=subprocess.PIPE, text=True)
        if done.returncode:
            sys.exit(done.returncode)
        found = [json.loads(line) for line in done.stdout.splitlines() if line.startswith("{")]
        return [message["executable"] for message in found if message.get("executable")][-1]

    return [
        ([run(["test", "--no-run", "--profile", profile, "-p", "ferroui-base", "--lib"])]
         + ["--ignored", "--nocapture", "--exact", "styling::bench::style_engine_benchmarks"]),
        [run(["build", "--profile", profile, "-p", "ferroui-style-benchmarks"])],
    ]


def measure(commands, parts, milliseconds):
    cases, held = {}, {}
    for command in commands:
        environment = {**os.environ, "FERROUI_STYLE_BENCH": ";".join(parts), "FERROUI_STYLE_BENCH_MS": str(milliseconds)}
        process = subprocess.Popen(command, env=environment, stdout=subprocess.PIPE, text=True)
        for line in process.stdout:
            words = line.rstrip("\n").split("\t")
            if words[0].endswith("case") and len(words) == 8:
                cases.setdefault(words[1], {})[words[2]] = [float(word) for word in words[3:]]
            elif words[0].endswith("held") and len(words) == 4:
                held.setdefault(words[1], {})[words[2]] = float(words[3])
            elif words[0].endswith("failed"):
                FAILED.append(f"{words[1]} ({words[2]})")
        if process.wait():
            sys.exit(f"{command[0]} failed")
    return cases, held


def number(value):
    return f"{value:,.0f}" if value >= 100 else f"{value:.1f}"


def factor(old, new):
    if not old or new is None:
        return ""
    if new <= 0:
        return "to nothing"
    times = old / new
    return f"{times:.1f}x faster" if times >= 1.05 else "the same" if times > 0.95 else f"{times:.2f}x slower"


def table(cases, held, markdown):
    head = ["case", "instr. old", "new", "", "ns old", "new", "", "bytes", "blocks"]
    rows = []
    for name, engines in cases.items():
        old, new = engines.get("old"), engines.get("new")
        one = new or old
        rows.append([
            name, number(old[2]) if old else "", number(new[2]) if new else "", factor(old and old[2], new and new[2]),
            number(old[0]) if old else "", number(new[0]) if new else "", factor(old and old[0], new and new[0]),
            number(one[3]), f"{one[4]:.1f}",
        ])
    for name, engines in held.items():
        old, new = engines.get("old"), engines.get("new")
        rows.append([name, "", "", "", "", "", "", "", ""])
        rows[-1][0] = f"{name}, bytes"
        rows[-1][1:4] = [number(old or 0), number(new or 0), factor(old, new).replace("faster", "less").replace("slower", "of it")]
    slower = [row for row in rows if row[3].endswith(("slower", "of it"))]
    if markdown:
        line = lambda row: "| " + " | ".join(row) + " |"
        print(line(head) + "\n|" + " --- |" * len(head))
        for row in rows:
            print(line(row))
        return slower
    widths = [max(len(row[at]) for row in [head, *rows]) for at in range(len(head))]
    show = lambda row: "  ".join(word.ljust(width) if at == 0 else word.rjust(width) for at, (word, width) in enumerate(zip(row, widths)))
    print(show(head))
    for row in rows:
        print(show(row))
    print(f"\nslower than the old engine, by instructions: {len(slower)} of {len(rows)}")
    for row in slower:
        print(show(row))
    return slower


def check(cases, held):
    kept = json.loads(COUNTS.read_text())
    errors = []
    for name, engines in cases.items():
        new, known = engines.get("new"), kept["cases"].get(name)
        if not new:
            continue
        if known is None:
            errors.append(f"{name}: no count is kept, run with --update")
            continue
        if new[2] > known["instructions"] * GROWTH and new[2] > known["instructions"] + SMALL:
            errors.append(f"{name}: {new[2]:.0f} instructions, {known['instructions']:.0f} were kept")
        if new[4] > known["blocks"] + 0.5:
            errors.append(f"{name}: {new[4]:.1f} blocks, {known['blocks']:.1f} were kept")
        old = engines.get("old")
        if old and new[2] > old[2] * 1.05 and name not in kept["slower"]:
            errors.append(f"{name}: slower than the old engine, {new[2]:.0f} instructions and {old[2]:.0f}")
    for name, engines in held.items():
        new, known = engines.get("new"), kept["held"].get(name)
        if new is not None and known is not None and new > known * GROWTH + 64:
            errors.append(f"{name}: {new:.0f} bytes, {known:.0f} were kept")
    for error in errors:
        print(f"error: {error}")
    print(f"{len(cases)} cases checked, {len(errors)} errors")
    return not errors


def update(cases, held):
    kept = json.loads(COUNTS.read_text()) if COUNTS.exists() else {"slower": {}, "cases": {}, "held": {}}
    for name, engines in cases.items():
        if "new" in engines:
            kept["cases"][name] = {"instructions": engines["new"][2], "blocks": engines["new"][4]}
    kept["held"].update({name: engines["new"] for name, engines in held.items() if "new" in engines})
    COUNTS.write_text(json.dumps(kept, indent=1) + "\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--only", default="", help="parts of names, with ; between them")
    parser.add_argument("--short", action="store_true")
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--update", action="store_true")
    parser.add_argument("--markdown", action="store_true")
    parser.add_argument("--profile", default="fast-release")
    parser.add_argument("--ms", type=int, default=100, help="milliseconds for a case and engine, at least three rounds")
    options = parser.parse_args()
    parts = options.only.split(";") if options.only else SHORT if options.short else [""]
    cases, held = measure(build(options.profile), parts, options.ms)
    table(cases, held, options.markdown)
    if FAILED:
        sys.exit("failed: " + "; ".join(FAILED))
    if options.update:
        update(cases, held)
    if options.check and not check(cases, held):
        sys.exit(1)


if __name__ == "__main__":
    main()
