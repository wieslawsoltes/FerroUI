#!/usr/bin/env python3
"""The mechanical checks of the binary size rules (CONTRIBUTING.md, "Binary size and browser
modules"; docs/binary-size.md, section 10).

    python3 scripts/conventions/size-rules.py [--check] [--threshold BYTES] [--duplicates]

Two checks, each against the list of the known cases with their reasons
(`scripts/conventions/size-rules-allowlist.txt`):

- **Embedded files.** Every `include_bytes!` / `include_str!` of library or application code (not
  of a test) that names a file of at least `--threshold` bytes (default 256 kB) and is not behind a
  `#[cfg(...)]` attribute on its item or on the `mod` that declares its file. Such a file is in
  every build of every application that links the item: it needs a Cargo feature, and in a browser
  build a way to be a file of the site instead (docs/apps.md, section 5).
- **Duplicate crate versions** (`--duplicates`, needs `cargo`): the crates that are in the
  dependency graph of the browser catalog (`wasm32-unknown-emscripten`) and of the desktop facade
  in two versions (`cargo tree -d`), and the same for the crates of each component under
  `components/` (members of the workspace, docs/release-components.md, section 3.1).

Without `--check` the report is printed and the exit status is 0. With `--check` a case that is
not in the list fails (status 1), and so does an embedded-file entry of the list that matches
nothing any more, so that the list stays the list of what is there; a duplicate entry that
matches nothing is reported, not failed (another pull request's lock file update removes it).
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ALLOWLIST = ROOT / "scripts" / "conventions" / "size-rules-allowlist.txt"
SCANNED = ["src", "components", "samples", "native"]
SKIPPED_DIRECTORIES = {"target", "node_modules", ".git", "tests", "unit_tests", "test_assets", "fixtures", "benches", "examples"}
INCLUDE = re.compile(r'include_(?:bytes|str)!\(\s*(concat!\(\s*env!\(\s*"CARGO_MANIFEST_DIR"\s*\)\s*,\s*)?"([^"]+)"')
CFG = re.compile(r"#!?\[cfg(_attr)?\(")


def is_test_file(path: Path) -> bool:
    name = path.name
    return name in {"tests.rs", "test.rs", "test_support.rs"} or name.endswith("_tests.rs") or name.endswith("_test.rs")


def manifest_directory(path: Path) -> Path:
    directory = path.parent
    while directory != ROOT and not (directory / "Cargo.toml").exists():
        directory = directory.parent
    return directory


def declared_under_cfg(path: Path) -> bool:
    """Whether the `mod` item that declares the file (in the file of its parent module) has a
    `#[cfg(...)]` attribute, or the file starts with `#![cfg(...)]`."""
    text = path.read_text(encoding="utf-8", errors="ignore")
    if re.search(r"^\s*#!\[cfg\(", text, re.M):
        return True
    stem = path.stem if path.name != "mod.rs" else path.parent.name
    directory = path.parent if path.name != "mod.rs" else path.parent.parent
    parents = [directory / name for name in ("lib.rs", "main.rs", "mod.rs")]
    parents.append(directory.with_suffix(".rs"))
    pattern = re.compile(r"((?:\s*#\[[^\]]*\]\s*)*)\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+" + re.escape(stem) + r"\s*;")
    for parent in parents:
        if not parent.exists():
            continue
        for match in pattern.finditer(parent.read_text(encoding="utf-8", errors="ignore")):
            if CFG.search(match.group(1)):
                return True
        # A `#[path = ".."]` declaration elsewhere is not followed; the item attribute check below
        # still applies.
    return False


def gated_lines(lines: list[str]) -> list[bool]:
    """For each line, whether it is inside an item that has a `#[cfg(...)]` attribute (a
    `#[cfg(test)] mod tests { .. }`, a function or a static behind a feature), or is the item
    itself. A brace count that skips strings, characters and comments, enough for formatted
    Rust."""
    gated = []
    stack: list[bool] = []
    pending = False
    in_block_comment = False
    for line in lines:
        code = []
        i = 0
        in_string = False
        while i < len(line):
            two = line[i:i + 2]
            if in_block_comment:
                if two == "*/":
                    in_block_comment = False
                    i += 2
                    continue
                i += 1
                continue
            if in_string:
                if line[i] == "\\":
                    i += 2
                    continue
                if line[i] == '"':
                    in_string = False
                i += 1
                continue
            if two == "//":
                break
            if two == "/*":
                in_block_comment = True
                i += 2
                continue
            if line[i] == '"':
                in_string = True
            elif line[i] == "'" and i + 2 < len(line) and line[i + 2] == "'":
                i += 3
                continue
            else:
                code.append(line[i])
            i += 1
        text = "".join(code)
        if CFG.search(line.strip()):
            pending = True
        inside = any(stack) or pending
        gated.append(inside)
        for character in text:
            if character == "{":
                stack.append(pending or any(stack))
                pending = False
            elif character == "}":
                if stack:
                    stack.pop()
        if pending and text.strip().endswith(";") and not text.strip().startswith("#"):
            pending = False
    return gated


def embedded_files(threshold: int) -> list[tuple[str, int, str]]:
    found = []
    for top in SCANNED:
        for directory, directories, files in os.walk(ROOT / top):
            directories[:] = sorted(d for d in directories if d not in SKIPPED_DIRECTORIES and not d.startswith("."))
            for name in sorted(files):
                path = Path(directory) / name
                if not name.endswith(".rs") or name == "build.rs" or is_test_file(path):
                    continue
                text = path.read_text(encoding="utf-8", errors="ignore")
                if "include_" not in text:
                    continue
                lines = text.splitlines()
                gated = gated_lines(lines)
                for index, line in enumerate(lines):
                    for match in INCLUDE.finditer(line):
                        relative = match.group(2)
                        base = manifest_directory(path) if match.group(1) else path.parent
                        target = (base / relative.lstrip("/")).resolve()
                        if not target.is_file():
                            continue
                        size = target.stat().st_size
                        if size < threshold or gated[index] or declared_under_cfg(path):
                            continue
                        source = path.relative_to(ROOT).as_posix()
                        try:
                            named = target.relative_to(ROOT).as_posix()
                        except ValueError:
                            named = relative
                        found.append((f"embedded {source} {named}", size, ""))
    return sorted(set(found))


def duplicates() -> list[tuple[str, int, str]]:
    graphs = [
        (ROOT, ["-p", "control-catalog-browser", "--target", "wasm32-unknown-emscripten"], "browser"),
        (ROOT, ["-p", "ferroui-desktop", "--target", "all"], "desktop"),
    ]
    # The crates of a component, samples included, as the browser builds them: the members of the
    # workspace below its directory.
    metadata = subprocess.run(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"],
        cwd=ROOT, capture_output=True, text=True, check=True,
    )
    members = json.loads(metadata.stdout)["packages"]
    for component in sorted(path for path in (ROOT / "components").iterdir() if path.is_dir()):
        selection = []
        for package in sorted(members, key=lambda package: package["name"]):
            if Path(package["manifest_path"]).resolve().is_relative_to(component.resolve()):
                selection += ["-p", package["name"]]
        if selection:
            graphs.append((ROOT, [*selection, "--target", "wasm32-unknown-emscripten"], f"{component.name}-browser"))
    found = []
    for directory, arguments, label in graphs:
        result = subprocess.run(
            ["cargo", "tree", "--locked", "-d", "-e", "normal,no-proc-macro", "--depth", "0", *arguments],
            cwd=directory, capture_output=True, text=True,
        )
        if result.returncode != 0:
            raise SystemExit(f"cargo tree failed for {label}:\n{result.stderr}")
        names: dict[str, list[str]] = {}
        for line in result.stdout.splitlines():
            match = re.match(r"^(\S+) v(\S+)", line.strip())
            if match:
                names.setdefault(match.group(1), [])
                if match.group(2) not in names[match.group(1)]:
                    names[match.group(1)].append(match.group(2))
        for name, versions in sorted(names.items()):
            if len(versions) > 1:
                found.append((f"duplicate {label} {name}", 0, " ".join(sorted(versions))))
    return found


def read_allowlist() -> dict[str, str]:
    allowed = {}
    for line in ALLOWLIST.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        key, _, reason = line.partition("|")
        allowed[key.strip()] = reason.strip()
    return allowed


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--check", action="store_true", help="fail on a case that is not in the list")
    parser.add_argument("--threshold", type=int, default=256_000, help="bytes of an embedded file (default 256000)")
    parser.add_argument("--duplicates", action="store_true", help="also check duplicate crate versions (runs cargo tree)")
    arguments = parser.parse_args()

    cases = embedded_files(arguments.threshold)
    if arguments.duplicates:
        cases += duplicates()
    allowed = read_allowlist()
    failures = 0
    print("| Case | Size | In the list |")
    print("|---|---:|---|")
    for key, size, detail in cases:
        listed = key in allowed
        shown = f"{size / 1e6:.2f} MB" if size else detail
        print(f"| `{key}` | {shown} | {allowed[key] if listed else '**no**'} |")
        if not listed:
            failures += 1
    keys = {key for key, _, _ in cases}
    # A stale embedded file fails (the list stays the list of what is there); a stale duplicate
    # is reported only, because a lock file that another pull request updates removes it.
    stale = sorted(key for key in allowed if key.startswith("embedded ") and key not in keys)
    for key in stale:
        print(f"stale entry of {ALLOWLIST.relative_to(ROOT)}: {key}", file=sys.stderr)
    if arguments.duplicates:
        for key in sorted(key for key in allowed if key.startswith("duplicate ") and key not in keys):
            print(f"note: {key} is no longer a duplicate; remove it from {ALLOWLIST.relative_to(ROOT)}", file=sys.stderr)
    if failures:
        print(f"{failures} case(s) not in {ALLOWLIST.relative_to(ROOT)}: put the data behind a feature (with a "
              "separate-asset path for the browser) or record the reason there", file=sys.stderr)
    return 1 if arguments.check and (failures or stale) else 0


if __name__ == "__main__":
    sys.exit(main())
