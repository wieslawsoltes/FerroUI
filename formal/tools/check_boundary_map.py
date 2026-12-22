#!/usr/bin/env python3
"""Checks what is written from the model of FerroUI.DotNet (`FerroLean/Bindings/Avalonia`).

  1. `docs/dotnet-boundary-map.md`, `docs/performance-map.md`, `formal/avalonia_budgets.json`, `formal/style_vectors.txt` and `formal/style_handler_vectors.txt` are what the model
     writes now.
  2. Every file the model names exists, and declares the function, type, property or test that is named with it.
  3. The source contracts `avalonia.*` of `contracts.json` are exactly those the model names.
  4. Every relative link and every anchor of the pages leads somewhere.

Run after `lake build export_conformance`.
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
from pathlib import Path

FORMAL = Path(__file__).resolve().parent.parent
ROOT = FORMAL.parent
WRITTEN = ["docs/dotnet-boundary-map.md", "docs/performance-map.md", "formal/avalonia_budgets.json", "formal/style_handler_vectors.txt", "formal/style_vectors.txt"]
WRITE = "cd formal && lake exe export_conformance --avalonia .."

RUST = r"\b(?:fn|struct|enum|trait|static|const|type|union)\s+(?:mut\s+)?{name}\b"
TYPE = r"\b(?:class|struct|interface|enum|record)\s+{name}\b"
MEMBER = r"^[ \t]*(?:\[[^\]\n]*\][ \t]*)*(?:(?:public|private|protected|internal|static|unsafe|override|virtual|async|partial|sealed|extern|new|readonly|volatile)[ \t]+)+[^=;(\n]*\b{name}\b(?:<[^>\n]*>)?[ \t]*(?:\(|\{{|=>|$)"


def export(*args: str) -> str:
    run = subprocess.run(["lake", "exe", "export_conformance", *args], text=True, capture_output=True, cwd=FORMAL)
    if run.returncode != 0:
        raise SystemExit(f"[avalonia-map] export_conformance {' '.join(args)} failed: {run.stderr}")
    return run.stdout


def declares(path: str, text: str, name: str) -> bool:
    forms = [RUST] if path.endswith(".rs") else [TYPE, MEMBER]
    return any(re.search(form.format(name=re.escape(name)), text, re.M) for form in forms)


def anchors(page: str) -> set[str]:
    made: set[str] = set()
    for heading in re.findall(r"^#{1,6} (.+)$", re.sub(r"^```.*?^```", "", page, flags=re.M | re.S), re.M):
        plain = re.sub(r"[^\w\- ]", "", re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", heading)).strip().lower().replace(" ", "-")
        at, name = 0, plain
        while name in made:
            at += 1
            name = f"{plain}-{at}"
        made.add(name)
    return made


def main() -> int:
    wrong: list[str] = []
    for path in WRITTEN:
        file = ROOT / path
        if not file.is_file() or file.read_text(encoding="utf-8") != export("--avalonia-file", path):
            wrong.append(f"{path} is not what the model writes: {WRITE}")

    places = json.loads(export("--avalonia-places"))
    texts: dict[str, str | None] = {}
    for path, name in places["code"] + places["tests"]:
        if path not in texts:
            file = ROOT / path
            # The tests of .NET are one class in several files beside the named one.
            files = sorted(file.parent.glob("*.cs")) if file.name == "Program.cs" else [file] if file.is_file() else []
            texts[path] = "\n".join(one.read_text(encoding="utf-8", errors="ignore") for one in files) or None
            if texts[path] is None:
                wrong.append(f"no file {path}")
        text = texts[path]
        if text is not None and not declares(path, text, name):
            wrong.append(f"{path} does not declare {name}")

    named = set(places["contracts"])
    known = {c["id"] for c in json.loads((FORMAL / "contracts.json").read_text(encoding="utf-8"))["contracts"] if c["id"].startswith("avalonia.")}
    wrong += [f"contracts.json has no contract {one}" for one in sorted(named - known)]
    wrong += [f"the model does not name the contract {one}" for one in sorted(known - named)]

    for path in (p for p in WRITTEN if p.endswith(".md")):
        page = (ROOT / path).read_text(encoding="utf-8") if (ROOT / path).is_file() else ""
        for target in set(re.findall(r"\]\(([^)\s]+)\)", page)):
            if "://" in target:
                continue
            where, _, anchor = target.partition("#")
            file = (ROOT / path).parent / where if where else ROOT / path
            if not file.exists():
                wrong.append(f"{path} links to {target}, which is not there")
            elif anchor and file.suffix == ".md" and anchor not in anchors(file.read_text(encoding="utf-8")):
                wrong.append(f"{path} links to the heading {target}, which is not there")

    if wrong:
        print(f"[avalonia-map] FAILED with {len(wrong)} problem(s):", file=sys.stderr)
        for one in wrong:
            print(f"  - {one}", file=sys.stderr)
        return 1
    print(f"[avalonia-map] PASS: {len(WRITTEN)} files, {len(places['code'])} places in code, {len(places['tests'])} tests, {len(named)} contracts.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
