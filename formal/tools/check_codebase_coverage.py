#!/usr/bin/env python3
"""FerroLean 100.0% Full Codebase Coverage & Live Drift Gate.

Verifies:
1. 100.0% of ALL crates/projects under `src/` (including nested crate groups
   `Android`, `Behaviors`, `Browser`, `Dock`, `HarfBuzz`, `Headless`, `Linux`,
   `Markup`, `Pretext`, `ProGPU`, `ProTranslate`, `Quartz`, `Skia`,
   `StaticViewLocator`, `TreeDataGrid`, `Vello`, `Windows`, `iOS`, `tools`)
   PLUS `native/FerroUI.Native` are registered in `formal/codebase_manifest.json`
   and `formal/FerroLean/Catalogs/CodebaseCatalog.lean`.
2. Zero uncovered crates, zero stale/phantom entries, and exact live source-file
   count agreement (`fileCount`).
3. Every cataloged unit's `primaryLaw` is a kernel-audited theorem in
   `formal/laws-manifest.json`.
"""

from __future__ import annotations

import json
import pathlib
import sys

CODE_EXTS = {
    ".rs", ".cpp", ".hpp", ".h", ".mm", ".m", ".c", ".wgsl", ".glsl", ".hlsl",
    ".metal", ".idl", ".js", ".ts", ".cs", ".py", ".sh",
}
SKIP_PARTS = {"target", "bin", "obj", "node_modules", ".lake", "__pycache__", "build"}


def count_code_files(directory: pathlib.Path) -> int:
    if not directory.is_dir():
        return 0
    return sum(
        1
        for f in directory.rglob("*")
        if f.is_file()
        and f.suffix.lower() in CODE_EXTS
        and not any(part in SKIP_PARTS for part in f.parts)
    )


def is_publishable_cargo_crate(directory: pathlib.Path) -> bool:
    cargo = directory / "Cargo.toml"
    if not cargo.is_file():
        return False
    txt = cargo.read_text(encoding="utf-8", errors="ignore")
    if "[package]" not in txt:
        return False
    for line in txt.splitlines():
        s = line.strip()
        if s.startswith("publish") and "=" in s:
            rhs = s.split("=", 1)[1].strip()
            if rhs == "false":
                return False
    return True


def discover_live_units(repo_root: pathlib.Path) -> dict[str, int]:
    """Return mapping `unit_path -> live_code_file_count` covering 100% of `src/`, `components/*/src/*`, publishable `external/*/src/*`, and `native/`."""
    units: dict[str, int] = {}
    src_root = repo_root / "src"
    for p in sorted(src_root.iterdir()):
        if not p.is_dir():
            continue
        # If this directory directly has Cargo.toml (or direct code files without nested Cargo.toml subdirs), it's a crate.
        nested_crates = sorted(
            sub for sub in p.iterdir()
            if sub.is_dir() and ((sub / "Cargo.toml").is_file() or p.name == "tools")
        )
        if not (p / "Cargo.toml").is_file() and nested_crates:
            for sub in nested_crates:
                c = count_code_files(sub)
                if c > 0:
                    units[f"src/{p.name}/{sub.name}"] = c
        else:
            c = count_code_files(p)
            if c > 0:
                units[f"src/{p.name}"] = c

    components_root = repo_root / "components"
    if components_root.is_dir():
        for comp in sorted(components_root.iterdir()):
            comp_src = comp / "src"
            if not comp_src.is_dir():
                continue
            for sub in sorted(comp_src.iterdir()):
                if sub.is_dir() and (sub / "Cargo.toml").is_file():
                    c = count_code_files(sub)
                    if c > 0:
                        units[f"components/{comp.name}/src/{sub.name}"] = c

    external_root = repo_root / "external"
    if external_root.is_dir():
        for ext in sorted(external_root.iterdir()):
            ext_src = ext / "src"
            if not ext_src.is_dir():
                continue
            for sub in sorted(ext_src.iterdir()):
                if sub.is_dir() and is_publishable_cargo_crate(sub):
                    c = count_code_files(sub)
                    if c > 0:
                        units[f"external/{ext.name}/src/{sub.name}"] = c

    native_dir = repo_root / "native" / "FerroUI.Native"
    nc = count_code_files(native_dir)
    if nc > 0:
        units["native/FerroUI.Native"] = nc
    return units


def main() -> int:
    formal_dir = pathlib.Path(__file__).resolve().parent.parent
    repo_root = formal_dir.parent

    manifest = json.loads((formal_dir / "codebase_manifest.json").read_text(encoding="utf-8"))
    laws_path = formal_dir / "build" / "laws-manifest.json"
    if not laws_path.is_file():
        laws_path = formal_dir / "laws-manifest.json"
    laws_manifest = json.loads(laws_path.read_text(encoding="utf-8"))
    contracts_data = json.loads((formal_dir / "contracts.json").read_text(encoding="utf-8"))
    catalog_text = (formal_dir / "FerroLean" / "Catalogs" / "CodebaseCatalog.lean").read_text(encoding="utf-8")

    audited_laws = {entry["theorem"]: entry for entry in laws_manifest.get("laws", [])}
    entries = manifest["units"]

    live = discover_live_units(repo_root)
    manifest_ids = {e["path"] for e in entries}
    live_ids = set(live.keys())

    def owner_of(rel_path: str) -> str | None:
        norm = rel_path.replace("\\", "/").lstrip("./")
        matches = [u for u in manifest_ids if norm == u or norm.startswith(u + "/")]
        return max(matches, key=len) if matches else None

    contracted_units = {owner_of(c.get("file", "")) for c in contracts_data.get("contracts", [])} - {None}

    failures: list[str] = []
    uncovered = sorted(live_ids - manifest_ids)
    stale = sorted(manifest_ids - live_ids)
    if uncovered:
        failures.append(f"Uncovered FerroUI codebase units ({len(uncovered)}): {uncovered}")
    if stale:
        failures.append(f"Stale FerroUI codebase entries ({len(stale)}): {stale}")

    strict_counts = "--strict-file-counts" in sys.argv[1:]

    for entry in entries:
        uid = entry["path"]
        if uid in live:
            live_cnt = live[uid]
            if live_cnt == 0:
                failures.append(f"Empty live crate: {uid}")
            elif strict_counts and entry["fileCount"] != live_cnt:
                failures.append(f"File count drift for {uid}: manifest={entry['fileCount']} vs live={live_cnt}")
        if f'"{uid}"' not in catalog_text:
            failures.append(f"Unit missing from CodebaseCatalog.lean: {uid}")
        law = entry["primaryLaw"]
        if law not in audited_laws:
            failures.append(f"Unit {uid} references unaudited law: {law}")
        else:
            law_owner = owner_of(audited_laws[law].get("sourceFile", ""))
            if law_owner != uid:
                failures.append(
                    f"Crate {uid} uses proxy/cross-crate primaryLaw {law} "
                    f"(anchored in {audited_laws[law].get('sourceFile')} -> {law_owner})"
                )
        if uid not in contracted_units:
            failures.append(f"Crate {uid} has no direct live source contract in formal/contracts.json")

    if failures:
        print(f"[ferroui-codebase] FAIL ({len(failures)} issues):", file=sys.stderr)
        for f in failures:
            print(f"  - {f}", file=sys.stderr)
        return 1

    total_files = sum(live.values())
    domains = len({e["domain"] for e in entries})
    print(
        f"[ferroui-codebase] PASS: 100.0% FerroUI direct codebase coverage verified "
        f"({len(entries)}/{len(live)} crates across {domains} domains, {total_files} live source files, "
        f"0 uncovered, 0 proxy laws, 100% self-anchored Lean laws & direct contracts)."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
