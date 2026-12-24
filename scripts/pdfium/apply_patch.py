#!/usr/bin/env python3
"""Applies FerroUI's read-only patch to a PDFium checkout (#285, external/pdfium/README.md).

    apply_patch.py <pdfium-dir>              check the revision, then apply the patches
    apply_patch.py <pdfium-dir> --check      only check that they apply (or are applied)
    apply_patch.py --verify                  check that the patches are read-only, no checkout

The checkout must be at the commit of `external/pdfium/REVISION` (`--any-revision` skips that
check, for trying the patch on another revision by hand). Applying is idempotent: a checkout that
already has the patches is left as it is.

Read-only means: the patches add new files (`public/fpdf_ferroui.h`, `fpdfsdk/fpdf_ferroui.cpp`)
and list them in the `BUILD.gn` files; they remove no line and change no other file. `--verify`
enforces that, and CI runs it.

Only the standard library and `git`.
"""

import argparse
import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from pdfium_revision import patch_files, read_revision  # noqa: E402

# The files a patch may add, and the files it may extend with lines that list them.
NEW_FILES = {"public/fpdf_ferroui.h", "fpdfsdk/fpdf_ferroui.cpp"}
BUILD_FILES = {"BUILD.gn", "fpdfsdk/BUILD.gn"}
BUILD_LINE = re.compile(r'^\+\s*"(public/fpdf_ferroui\.h|fpdf_ferroui\.cpp)",\s*$')


def verify_read_only(text, name="patch"):
    """The problems that keep `text` (a unified diff) from being read-only; empty when it is."""
    problems = []
    current = None
    new_file = False
    touched = set()
    for number, line in enumerate(text.splitlines(), 1):
        if line.startswith("diff --git "):
            match = re.match(r"^diff --git a/(\S+) b/(\S+)$", line)
            if not match or match.group(1) != match.group(2):
                problems.append(f"{name}:{number}: a rename or an unexpected header: {line}")
                current = None
                continue
            current = match.group(2)
            new_file = False
            touched.add(current)
            if current not in NEW_FILES and current not in BUILD_FILES:
                problems.append(f"{name}:{number}: changes {current}, which the patch may not touch")
            continue
        if line.startswith("new file mode"):
            new_file = True
            if current not in NEW_FILES:
                problems.append(f"{name}:{number}: adds {current}, which is not one of its files")
            continue
        if line.startswith("deleted file mode"):
            problems.append(f"{name}:{number}: deletes {current}")
            continue
        if line.startswith(("--- ", "+++ ", "index ", "@@ ")):
            continue
        if line.startswith("-"):
            problems.append(f"{name}:{number}: removes a line of {current}: {line[1:].strip()}")
        elif line.startswith("+") and current in BUILD_FILES and not new_file:
            if not BUILD_LINE.match(line):
                problems.append(f"{name}:{number}: adds to {current} more than the new files: {line}")
    if not touched:
        problems.append(f"{name}: no file changes")
    return problems


def git(directory, *arguments, check=True):
    return subprocess.run(
        ["git", "-C", directory, *arguments], check=check, capture_output=True, text=True
    )


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("pdfium", nargs="?", help="the PDFium checkout (its directory `pdfium`)")
    parser.add_argument("--check", action="store_true", help="check only, change nothing")
    parser.add_argument("--verify", action="store_true", help="check that the patches are read-only")
    parser.add_argument("--any-revision", action="store_true", help="do not check the commit")
    args = parser.parse_args(argv)

    revision = read_revision()
    patches = patch_files()
    if not patches:
        print("error: no patches in external/pdfium/patches", file=sys.stderr)
        return 1

    problems = []
    for patch in patches:
        with open(patch, encoding="utf-8") as handle:
            problems += verify_read_only(handle.read(), os.path.basename(patch))
    if problems:
        print("error: the patches are not read-only:", file=sys.stderr)
        for problem in problems:
            print(f"  {problem}", file=sys.stderr)
        return 1
    if args.verify:
        print(f"{len(patches)} patch(es) are read-only; PDFium {revision['branch']} {revision['commit']}")
        if not args.pdfium:
            return 0

    if not args.pdfium:
        parser.error("the PDFium checkout is required unless --verify is given")
    directory = os.path.abspath(args.pdfium)

    if not args.any_revision:
        head = git(directory, "rev-parse", "HEAD").stdout.strip()
        if head != revision["commit"]:
            print(
                f"error: {directory} is at {head}, the patch is for {revision['commit']} "
                f"({revision['branch']}); check out that commit or pass --any-revision",
                file=sys.stderr,
            )
            return 1

    for patch in patches:
        name = os.path.basename(patch)
        if git(directory, "apply", "--reverse", "--check", patch, check=False).returncode == 0:
            print(f"{name}: already applied")
            continue
        result = git(directory, "apply", "--check", patch, check=False)
        if result.returncode != 0:
            print(f"error: {name} does not apply:\n{result.stderr}", file=sys.stderr)
            return 1
        if args.check:
            print(f"{name}: applies")
            continue
        git(directory, "apply", "--whitespace=nowarn", patch)
        print(f"{name}: applied")
    return 0


if __name__ == "__main__":
    sys.exit(main())
