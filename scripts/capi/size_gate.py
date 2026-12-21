#!/usr/bin/env python3
"""The checks of the C ABI size and dependency gate that need no build (docs/c-abi.md, section 17.2;
#2119): what keeps a C application from paying for what it does not use.

    python3 scripts/capi/size_gate.py roots        # no global roots in generated code
    python3 scripts/capi/size_gate.py optional     # every area crate is an optional dependency
    python3 scripts/capi/size_gate.py deps         # cargo tree against the allowed crates
    python3 scripts/capi/size_gate.py deps --print # the crates of each feature set, to review a change
    python3 scripts/capi/size_gate.py all          # roots, optional and deps

- `roots`: a generated Rust file of the C ABI (a `.rs` file under `src/FerroUI.CApi*` whose first
  line says `@generated`) has no `#[used]`, no `#[link_section]`, no registration through
  `inventory`, `linkme` or a constructor (`#[ctor]`, `.init_array`), and no static table of
  functions (a `static` or `const` whose type names `fn`): anything that names every generated
  function keeps every generated function in every library.
- `optional`: every dependency of `ferroui-capi` that is an area of the model (`areas[].crate`) or
  is named `ferroui-capi-<area>` is `optional = true`, behind the feature of its area, and every
  feature an area names (`areas[].features`) is a feature of `ferroui-capi`, so that the library of
  a manifest and the pay-for-use row of the area can be built with it.
- `deps`: `cargo tree` of `ferroui-capi` for each feature set of `allowed-dependencies.json`
  (`--target all`, normal dependencies) lists only the allowed crates. A crate that is not allowed
  fails; an allowed crate the tree no longer has fails too, so that the list stays exact. A change
  of the list states its reason in the pull request.

The sizes themselves (the per-application libraries, the static programs, the pay-for-use budgets
and the exports of each library) are measured by `size_report.py` on macOS. Cargo is `cargo`, or
`$CARGO`. The exit status is 1 when a check fails.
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
CRATE = Path("src/FerroUI.CApi")
MANIFEST = CRATE / "Cargo.toml"
MODEL = Path("bindings/model/ferroui-api.json")
ALLOWED = Path("scripts/capi/allowed-dependencies.json")

ROOT_PATTERNS = [
    (re.compile(r"#\s*\[\s*used\b"), "#[used]"),
    (re.compile(r"#\s*\[\s*(?:unsafe\s*\(\s*)?link_section\b"), "#[link_section]"),
    (re.compile(r"\binventory\s*::"), "inventory registration"),
    (re.compile(r"\blinkme\s*::|#\s*\[\s*distributed_slice\b"), "linkme registration"),
    (re.compile(r"#\s*\[\s*(?:ctor|dtor)\b|\.init_array|__mod_init_func"), "a constructor"),
    (re.compile(r"(?m)^\s*(?:pub(?:\([^)]*\))?\s+)?(?:static|const)\s+\w+\s*:[^=;]*\bfn\b"), "a static table of functions"),
]


def generated_files(root: Path) -> list[Path]:
    """The generated Rust files of the C ABI crates (`src/FerroUI.CApi*`), without their tests and
    benchmarks."""
    found = []
    for crate in sorted((root / "src").glob("FerroUI.CApi*")):
        for path in sorted(crate.rglob("*.rs")):
            parts = path.relative_to(crate).parts
            if parts[0] in ("tests", "benches", "target"):
                continue
            with path.open(encoding="utf-8") as stream:
                if "@generated" in stream.readline():
                    found.append(path)
    return found


def strip_comments(text: str) -> str:
    """The text without its comments (`//` lines and `/* */` blocks), so that a comment that names
    a forbidden construct is not one."""
    text = re.sub(r"/\*.*?\*/", " ", text, flags=re.S)
    return re.sub(r"//[^\n]*", "", text)


def root_problems(path: Path, text: str) -> list[str]:
    code = strip_comments(text)
    return [f"{path}: {what} in generated code" for pattern, what in ROOT_PATTERNS if pattern.search(code)]


def check_roots(root: Path) -> list[str]:
    problems = []
    for path in generated_files(root):
        problems += root_problems(path.relative_to(root), path.read_text(encoding="utf-8"))
    return problems


def dependencies(manifest_text: str) -> dict[str, str]:
    """The `[dependencies]` of a manifest (also those of a `[target.'cfg(...)'.dependencies]`
    table), by name, with the text of each."""
    found: dict[str, str] = {}
    table = None
    for line in manifest_text.splitlines():
        stripped = line.strip()
        if stripped.startswith("["):
            table = stripped
            continue
        if table is None or not re.fullmatch(r"\[(?:target\.[^\]]+\.)?dependencies\]", table):
            continue
        match = re.match(r"^([A-Za-z0-9_-]+)\s*=\s*(.*)$", stripped)
        if match:
            found[match.group(1)] = match.group(2)
    return found


def declared_features(manifest_text: str) -> set[str]:
    """The names of the `[features]` of a manifest."""
    table = re.search(r"(?ms)^\[features\]\s*$(.*?)(?=^\[|\Z)", manifest_text)
    return set(re.findall(r"(?m)^([A-Za-z0-9_-]+)\s*=", table.group(1))) if table else set()


def check_optional(manifest_text: str, model: dict) -> list[str]:
    areas = {area.get("crate") for area in model.get("areas", []) if area.get("crate")}
    problems = []
    declared = declared_features(manifest_text)
    for area in model.get("areas", []):
        features = area.get("features")
        if features is None:
            features = [area["feature"]] if area.get("feature") else []
        for feature in features:
            if feature not in declared:
                problems.append(f"{MANIFEST}: the area {area.get('name')} needs the feature {feature}, which is not declared")
    for name, text in dependencies(manifest_text).items():
        if name in areas or name.startswith("ferroui-capi-"):
            if not re.search(r"\boptional\s*=\s*true\b", text):
                problems.append(f"{MANIFEST}: {name} is an area of the C ABI and is not optional")
    return problems


def tree(root: Path, arguments: list[str]) -> set[str]:
    """The crates `cargo tree` lists for `ferroui-capi` with `arguments` (the names, without
    versions), the crate itself left out."""
    cargo = os.environ.get("CARGO", "cargo")
    command = [cargo, "tree", "--locked", "-p", "ferroui-capi", *arguments, "--target", "all", "-e", "normal",
               "--prefix", "none", "--format", "{p}"]
    result = subprocess.run(command, cwd=root, text=True, capture_output=True)
    if result.returncode != 0:
        raise SystemExit(f"{' '.join(command)} failed:\n{result.stderr[-3000:]}")
    names = {line.split()[0] for line in result.stdout.splitlines() if line.strip()}
    names.discard("ferroui-capi")
    return names


def compare_tree(name: str, found: set[str], allowed: set[str]) -> list[str]:
    problems = [f"deps {name}: {crate} is not an allowed dependency (scripts/capi/allowed-dependencies.json)"
                for crate in sorted(found - allowed)]
    problems += [f"deps {name}: {crate} is allowed but no longer in the tree; remove it from the list"
                 for crate in sorted(allowed - found)]
    return problems


def check_deps(root: Path, print_only: bool) -> list[str]:
    config = json.loads((root / ALLOWED).read_text(encoding="utf-8"))
    problems = []
    for name, entry in config["feature_sets"].items():
        found = tree(root, entry["arguments"])
        if print_only:
            print(f"{name} ({' '.join(entry['arguments'])}): {len(found)} crates")
            print(json.dumps(sorted(found)))
            continue
        problems += compare_tree(name, found, set(entry["allowed"]))
    return problems


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("check", choices=("roots", "optional", "deps", "all"))
    parser.add_argument("--print", action="store_true", help="with deps, print the crates of each feature set")
    parser.add_argument("--root", default=str(ROOT), help="the checkout (default: the one of this script)")
    options = parser.parse_args()
    root = Path(options.root)
    problems: list[str] = []
    if options.check in ("roots", "all"):
        problems += check_roots(root)
    if options.check in ("optional", "all"):
        model = json.loads((root / MODEL).read_text(encoding="utf-8"))
        problems += check_optional((root / MANIFEST).read_text(encoding="utf-8"), model)
    if options.check in ("deps", "all"):
        problems += check_deps(root, options.print)
    print(f"C ABI size gate, {options.check}: {len(problems)} problems")
    for problem in problems:
        print(f"  {problem}")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
