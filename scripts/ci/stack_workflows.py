#!/usr/bin/env python3
"""Which workflows of one area the top part of a stack runs (docs/ci.md, "A stack").

A workflow of one area starts by itself only on a pull request based on main
(`on.pull_request.branches: [main]` with `paths`). A part of a stack based on another branch starts
`.github/workflows/stack-top.yml` instead, which calls the workflows whose paths match a file the
whole stack changes: the diff of its head against the merge base with main, so the parts below are
covered and a merge of main into a part adds nothing. A workflow without the branch filter (ci.yml)
is called only when the own diff of the pull request did not start it.

    python3 scripts/ci/stack_workflows.py --stack-files stack.txt --own-files own.txt

prints ` a.yml b.yml ` (the names separated and surrounded by spaces), and the reasons on the
standard error. `--stack-incomplete` (the comparison lists at most 300 files) calls every workflow
that can be called.
"""

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
WORKFLOWS = ROOT / ".github" / "workflows"
# GitHub filters a pull_request trigger on the first 300 files of the diff.
TRIGGER_FILE_LIMIT = 300


def _scalar(text):
    text = text.strip()
    if len(text) >= 2 and text[0] == text[-1] and text[0] in "'\"":
        return text[1:-1]
    return text


def _items(lines, start, indent):
    """The list under the key on line `start`, block (`- x`) or flow (`[x, y]`) style."""
    head = lines[start].split(":", 1)[1].split(" #", 1)[0].strip()
    if head.startswith("["):
        return [_scalar(item) for item in head.strip("[]").split(",") if item.strip()]
    items = []
    for line in lines[start + 1:]:
        stripped = line.strip()
        if not stripped or stripped.startswith("#"):
            continue
        if len(line) - len(line.lstrip()) <= indent:
            break
        if stripped.startswith("- "):
            items.append(_scalar(stripped[2:].split(" #", 1)[0]))
    return items


def triggers(text):
    """(callable, branches, paths) of a workflow: whether it has `on.workflow_call`, and the
    branches and paths of `on.pull_request` (None when absent; paths None also without the trigger)."""
    lines = text.splitlines()
    callable_, branches, paths = False, None, None
    in_on = in_pr = False
    pr_indent = 0
    for index, line in enumerate(lines):
        stripped = line.strip()
        if not stripped or stripped.startswith("#"):
            continue
        indent = len(line) - len(line.lstrip())
        if indent == 0:
            in_on = stripped in ("on:", '"on":', "'on':")
            in_pr = False
            continue
        if not in_on:
            continue
        key = stripped.split(":", 1)[0]
        if in_pr and indent > pr_indent:
            if indent == pr_indent + 2 and key == "branches":
                branches = _items(lines, index, indent)
            elif indent == pr_indent + 2 and key == "paths":
                paths = _items(lines, index, indent)
            continue
        in_pr = False
        if key == "workflow_call":
            callable_ = True
        elif key == "pull_request":
            in_pr, pr_indent = True, indent
            paths = paths if paths is not None else []
    return callable_, branches, paths


def _glob(pattern):
    """A GitHub filter pattern as a regular expression: `**` any characters, `*` any but `/`,
    `?` one, `[...]` a class."""
    out, i = [], 0
    while i < len(pattern):
        c = pattern[i]
        if pattern.startswith("**", i):
            if pattern.startswith("**/", i):
                out.append("(?:.*/)?")
                i += 3
            else:
                out.append(".*")
                i += 2
            continue
        if c == "*":
            out.append("[^/]*")
        elif c == "?":
            out.append("[^/]")
        elif c == "[":
            end = pattern.find("]", i + 1)
            if end < 0:
                out.append(re.escape(c))
            else:
                out.append(pattern[i:end + 1])
                i = end
        else:
            out.append(re.escape(c))
        i += 1
    return re.compile("".join(out) + r"\Z")


def matches(patterns, path):
    """Whether `path` passes the `paths` filter: the last pattern that matches decides, and a
    pattern with `!` excludes."""
    result = False
    for pattern in patterns:
        negative = pattern.startswith("!")
        if _glob(pattern[1:] if negative else pattern).match(path):
            result = not negative
    return result


def any_match(patterns, files):
    return next((f for f in files if matches(patterns, f)), None)


def plan(workflows, stack_files, own_files, stack_incomplete=False, default="main", log=sys.stderr):
    """The workflows the top part calls: {name: reason}. `workflows` maps a file name to its text."""
    chosen = {}
    for name, text in sorted(workflows.items()):
        callable_, branches, paths = triggers(text)
        if not callable_ or not paths or name == "stack-top.yml":
            continue
        if branches is None or default not in branches or len(branches) != 1:
            # It starts by itself on this pull request when its own diff matches.
            own = any_match(paths, own_files[:TRIGGER_FILE_LIMIT])
            if own:
                print(f"{name}: started by the pull request itself ({own})", file=log)
                continue
        if stack_incomplete:
            chosen[name] = "the files of the stack are not all listed"
            continue
        found = any_match(paths, stack_files)
        if found:
            chosen[name] = found
    for name, reason in chosen.items():
        print(f"{name}: {reason}", file=log)
    return chosen


def read_list(path):
    text = sys.stdin.read() if path == "-" else Path(path).read_text(encoding="utf-8")
    return [line.strip() for line in text.splitlines() if line.strip()]


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--stack-files", required=True, help="the files the stack changes against main")
    parser.add_argument("--own-files", default=None, help="the files of the pull request's own diff")
    parser.add_argument("--stack-incomplete", action="store_true")
    parser.add_argument("--workflows", default=str(WORKFLOWS))
    parser.add_argument("--default-branch", default="main")
    args = parser.parse_args()
    workflows = {p.name: p.read_text(encoding="utf-8") for p in Path(args.workflows).glob("*.yml")}
    own = read_list(args.own_files) if args.own_files else []
    chosen = plan(workflows, read_list(args.stack_files), own, args.stack_incomplete, args.default_branch)
    print(" " + " ".join(chosen) + " ")
    return 0


if __name__ == "__main__":
    sys.exit(main())
