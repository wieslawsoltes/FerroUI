#!/usr/bin/env python3
"""FerroLean Shipped-Code Change-Proof Gate.

Enforces that ALL shipped FerroUI code (every publishable crates.io workspace
crate across `src/`, `components/*/src/*`, and `external/*/src/*`, plus
`native/FerroUI.Native`) has verified Lean 4 formal proofs whenever code is
added, changed, or refactored:

1. Shipped Package Inventory Audit (always runs):
   Dynamically discovers EVERY publishable Cargo workspace crate (matching
   `scripts/release/crates.py`: `[package]` without `publish = false`) plus
   `native/FerroUI.Native` and requires 100.0% registration in
   `formal/codebase_manifest.json`, `formal/FerroLean/CodebaseCatalog.lean`,
   and audited laws in `formal/laws-manifest.json`.
2. Zero-Stale Proof Pointer Audit (always runs):
   Verifies every `sourceFile` in `formal/laws-manifest.json`, every `file` in
   `formal/contracts.json`, and every `files` path in `formal/proof_attestations.json`
   exists on disk, and validates attestation schema & theorem linkage.
3. Added / Changed / Refactored Shipped-Code Diff Gate (runs with `--base-ref`
   or `PROOF_GATE_BASE_REF`):
   Inspects `git diff <base>..<head>` for added, modified, or renamed shipped
   production files (excluding tests, samples, benchmarks, docs, CI, and `formal/`).
   For EVERY affected shipped crate/unit, requires:
   (a) full registration in `codebase_manifest.json` + `CodebaseCatalog.lean`, AND
   (b) substantive (non-comment, non-whitespace) formal verification update linked
       specifically to that crate/unit via:
       - a substantively modified `.lean` module defining an audited law for that unit, OR
       - an added/modified live source contract in `formal/contracts.json` for that unit, OR
       - a valid audited refactor entry in `formal/proof_attestations.json` citing
         existing kernel-audited theorems covering that unit.
"""

from __future__ import annotations

import argparse
import json
import os
import pathlib
import re
import subprocess
import sys

try:
    import tomllib  # Python 3.11+
except ModuleNotFoundError:  # pragma: no cover
    tomllib = None

PRODUCTION_EXTS = {
    ".rs", ".cpp", ".hpp", ".h", ".mm", ".m", ".c",
    ".wgsl", ".glsl", ".hlsl", ".metal", ".idl", ".js", ".ts",
}
PRODUCTION_FILENAMES = {"Cargo.toml"}

NON_SHIPPED_TOP_DIRS = {
    "docs", "scripts", "formal", "samples", "tests", "benchmarks",
    ".github", "artifacts", "third_party", "eng",
}
TEST_DIR_PARTS = {"tests", "test", "benches", "examples", "samples", "benchmarks"}

LEAN_DECL_RE = re.compile(r"^\s*(?:private\s+|protected\s+)?(?:theorem|lemma)\s+([A-Za-z0-9_'.]+)")
LEAN_NS_RE = re.compile(r"^\s*namespace\s+([A-Za-z0-9_'.]+)")
LEAN_END_RE = re.compile(r"^\s*end(?:\s+([A-Za-z0-9_'.]+))?\s*$")


def _norm(path: str) -> str:
    return path.replace("\\", "/").lstrip("./")


def _parse_workspace_members(root_cargo: pathlib.Path) -> list[str]:
    txt = root_cargo.read_text(encoding="utf-8", errors="ignore")
    if tomllib is not None:
        data = tomllib.loads(txt)
        return [_norm(m) for m in data.get("workspace", {}).get("members", [])]
    # Fallback regex if Python < 3.11
    m = re.search(r"members\s*=\s*\[(.*?)\]", txt, re.S)
    if not m:
        return []
    return [_norm(s) for s in re.findall(r'"([^"]+)"', m.group(1))]


def _is_publishable_crate(crate_dir: pathlib.Path) -> bool:
    cargo = crate_dir / "Cargo.toml"
    if not cargo.is_file():
        return False
    txt = cargo.read_text(encoding="utf-8", errors="ignore")
    if "[package]" not in txt:
        return False
    if tomllib is not None:
        try:
            data = tomllib.loads(txt)
            pkg = data.get("package", {})
            return pkg.get("publish", True) is not False
        except Exception:
            pass
    for line in txt.splitlines():
        s = line.strip()
        if s.startswith("publish") and "=" in s:
            if s.split("=", 1)[1].strip() == "false":
                return False
    return True


def discover_shipped_units(repo_root: pathlib.Path) -> set[str]:
    """Dynamically discover ALL shipped FerroUI crates & native libraries."""
    shipped: set[str] = set()

    root_cargo = repo_root / "Cargo.toml"
    if root_cargo.is_file():
        for member in _parse_workspace_members(root_cargo):
            crate_dir = repo_root / member
            if _is_publishable_crate(crate_dir):
                shipped.add(member)

    # Also include shipped library crates under src/ (even if temporarily publish=false)
    # and native/FerroUI.Native (shipped C++/ObjC++/Win32 native host library).
    src_root = repo_root / "src"
    if src_root.is_dir():
        for p in sorted(src_root.iterdir()):
            if not p.is_dir() or p.name == "tools":
                continue
            nested = sorted(sub for sub in p.iterdir() if sub.is_dir() and (sub / "Cargo.toml").is_file())
            if not (p / "Cargo.toml").is_file() and nested:
                for sub in nested:
                    shipped.add(f"src/{p.name}/{sub.name}")
            elif (p / "Cargo.toml").is_file():
                shipped.add(f"src/{p.name}")

    if (repo_root / "native" / "FerroUI.Native").is_dir():
        shipped.add("native/FerroUI.Native")

    return shipped


# The repository this script belongs to (formal/tools/..): the default root for reading manifests.
DEFAULT_REPO_ROOT = pathlib.Path(__file__).resolve().parents[2]

_cargo_target_cache: dict[pathlib.Path, frozenset[str]] = {}


def _cargo_test_target_files(crate_dir: pathlib.Path, repo_root: pathlib.Path) -> frozenset[str]:
    """Repository paths of the `[[test]]`, `[[bench]]` and `[[example]]` targets that the
    `Cargo.toml` in `crate_dir` declares with an explicit `path`. Such a file is a test, benchmark
    or example binary of the crate, never part of what the crate ships, wherever it sits (for
    example `headless_tests/main.rs` of a `harness = false` test); `[[bin]]` targets are shipped and
    are not included."""
    cached = _cargo_target_cache.get(crate_dir)
    if cached is not None:
        return cached
    found: set[str] = set()
    manifest = crate_dir / "Cargo.toml"
    if tomllib is not None and manifest.is_file():
        try:
            data = tomllib.loads(manifest.read_text(encoding="utf-8", errors="ignore"))
        except (tomllib.TOMLDecodeError, OSError):
            data = {}
        for kind in ("test", "bench", "example"):
            for target in data.get(kind, []) or []:
                path = target.get("path") if isinstance(target, dict) else None
                if isinstance(path, str) and path:
                    target_file = (crate_dir / path).resolve()
                    try:
                        found.add(_norm(target_file.relative_to(repo_root.resolve()).as_posix()))
                    except ValueError:
                        continue
    result = frozenset(found)
    _cargo_target_cache[crate_dir] = result
    return result


def is_cargo_test_target_file(rel_path: str, repo_root: pathlib.Path | None = None) -> bool:
    """Whether `rel_path` is the source of a test, bench or example target that the `Cargo.toml` of
    its crate (the nearest one above it) declares."""
    root = repo_root or DEFAULT_REPO_ROOT
    rel = _norm(rel_path)
    parent = pathlib.PurePosixPath(rel).parent
    while True:
        crate_dir = root / parent
        if (crate_dir / "Cargo.toml").is_file():
            return rel in _cargo_test_target_files(crate_dir, root)
        if parent == parent.parent or str(parent) in ("", "."):
            return False
        parent = parent.parent


def is_test_or_non_prod_file(rel_path: str, repo_root: pathlib.Path | None = None) -> bool:
    rel = _norm(rel_path)
    p = pathlib.PurePosixPath(rel)
    parts = p.parts
    if not parts:
        return True
    if parts[0] in NON_SHIPPED_TOP_DIRS:
        return True
    # Components samples/tests are never shipped
    if parts[0] == "components" and len(parts) >= 3 and parts[2] in TEST_DIR_PARTS:
        return True
    if any(part.lower() in TEST_DIR_PARTS for part in parts[1:-1]):
        return True
    name = p.name
    low = name.lower()
    if low == "lean_formal_tests.rs":
        return True
    if low in {"test.rs", "tests.rs"} or low.endswith("_test.rs") or low.endswith("_tests.rs") or low.startswith("test_"):
        return True
    if name in PRODUCTION_FILENAMES:
        return False
    if p.suffix.lower() not in PRODUCTION_EXTS:
        return True
    # A test, bench or example binary that Cargo declares outside the conventional directories.
    return p.suffix.lower() == ".rs" and is_cargo_test_target_file(rel, repo_root)


def infer_unit_for_file(
    rel_path: str,
    known_units: set[str],
    shipped_units: set[str],
    repo_root: pathlib.Path | None = None,
) -> str | None:
    """Map a shipped production file to its owning crate/unit (or inferred brand-new crate)."""
    rel = _norm(rel_path)
    if is_test_or_non_prod_file(rel, repo_root):
        return None
    p = pathlib.PurePosixPath(rel)
    parts = p.parts

    # Longest prefix match against shipped units
    shipped_matches = [u for u in shipped_units if rel == u or rel.startswith(u + "/")]
    if shipped_matches:
        return max(shipped_matches, key=len)

    # Check if file belongs to a non-shipped tool (e.g. src/tools/RichTextOracle with publish=false)
    known_matches = [u for u in known_units if rel == u or rel.startswith(u + "/")]
    if known_matches:
        best = max(known_matches, key=len)
        if best.startswith("src/tools/"):
            return None

    # Catch brand-new shipped crates/files under src/, components/*/src/*, native/, or external/*/src/*
    if len(parts) >= 2 and parts[0] == "src":
        if len(parts) >= 3 and parts[1] != "tools" and not parts[2].endswith(".rs"):
            # Could be a nested group like src/Markup/NewCrate/lib.rs or src/NewCrate/sub/mod.rs
            if len(parts) >= 4 and not any(
                u == f"src/{parts[1]}" for u in shipped_units | known_units
            ):
                return f"src/{parts[1]}/{parts[2]}"
        if parts[1] != "tools":
            return f"src/{parts[1]}"
    if len(parts) >= 4 and parts[0] == "components" and parts[2] == "src":
        return f"components/{parts[1]}/src/{parts[3]}"
    if len(parts) >= 5 and parts[0] == "external" and parts[2] == "src":
        root = repo_root or DEFAULT_REPO_ROOT
        candidate = root / "external" / parts[1] / "src" / parts[3]
        if candidate.is_dir() and _is_publishable_crate(candidate):
            return f"external/{parts[1]}/src/{parts[3]}"
    if len(parts) >= 2 and parts[0] == "native":
        return f"native/{parts[1]}"
    return None


def strip_lean_comments_and_blank(lines: list[str]) -> list[str]:
    """Strip Lean line (`--`) and block (`/- ... -/`) comments and empty lines from added diff lines."""
    substantive: list[str] = []
    block_depth = 0
    for raw in lines:
        s = raw
        out: list[str] = []
        i = 0
        n = len(s)
        while i < n:
            if block_depth > 0:
                if i + 1 < n and s[i:i + 2] == "/-":
                    block_depth += 1
                    i += 2
                elif i + 1 < n and s[i:i + 2] == "-/":
                    block_depth -= 1
                    i += 2
                else:
                    i += 1
            else:
                if i + 1 < n and s[i:i + 2] == "--":
                    break
                if i + 1 < n and s[i:i + 2] == "/-":
                    block_depth += 1
                    i += 2
                else:
                    out.append(s[i])
                    i += 1
        cleaned = "".join(out).strip()
        if cleaned:
            substantive.append(cleaned)
    return substantive


def lean_line_substantive_flags(full_text: str) -> list[bool]:
    """Compute per-line (0-indexed) substantive non-comment flags on the full Lean file."""
    flags: list[bool] = []
    block_depth = 0
    for raw in full_text.splitlines():
        out: list[str] = []
        i = 0
        n = len(raw)
        while i < n:
            if block_depth > 0:
                if i + 1 < n and raw[i:i + 2] == "/-":
                    block_depth += 1
                    i += 2
                elif i + 1 < n and raw[i:i + 2] == "-/":
                    block_depth -= 1
                    i += 2
                else:
                    i += 1
            else:
                if i + 1 < n and raw[i:i + 2] == "--":
                    break
                if i + 1 < n and raw[i:i + 2] == "/-":
                    block_depth += 1
                    i += 2
                else:
                    out.append(raw[i])
                    i += 1
        flags.append(bool("".join(out).strip()))
    return flags


def parse_substantive_lean_files_from_diff(
    diff_text: str, pkg_prefix: str, repo_root: pathlib.Path | None = None
) -> set[str]:
    """Return set of `formal/<Pkg>/...lean` paths with substantive non-comment additions/changes.

    Evaluates added line numbers against the FULL post-diff Lean file when `repo_root` is provided
    so edits inside pre-existing `/- ... -/` block comments can never spoof substantive code!
    """
    hunk_re = re.compile(r"^@@ -\d+(?:,\d+)? \+(\d+)(?:,\d+)? @@")
    current_file: str | None = None
    cur_line = 0
    added_by_file: dict[str, list[tuple[int, str]]] = {}
    for line in diff_text.splitlines():
        if line.startswith("+++ b/"):
            current_file = _norm(line[6:].strip())
            added_by_file.setdefault(current_file, [])
            cur_line = 0
        elif line.startswith("+++ /dev/null"):
            current_file = None
            cur_line = 0
        elif current_file is not None and line.startswith("@@ "):
            m = hunk_re.match(line)
            if m:
                cur_line = int(m.group(1))
        elif current_file is not None and line.startswith("+") and not line.startswith("+++"):
            added_by_file[current_file].append((cur_line, line[1:]))
            cur_line += 1
        elif current_file is not None and not line.startswith("-") and not line.startswith("\\"):
            cur_line += 1

    substantive_files: set[str] = set()
    excluded = {
        f"formal/{pkg_prefix}/Registry.lean",
        f"formal/{pkg_prefix}/Catalogs/CodebaseCatalog.lean",
        f"formal/{pkg_prefix}.lean",
        "formal/Audit.lean",
        "formal/Oracle.lean",
    }
    for rel, added_items in added_by_file.items():
        if not rel.startswith(f"formal/{pkg_prefix}/") or not rel.endswith(".lean"):
            continue
        if rel in excluded or rel.startswith(f"formal/{pkg_prefix}/Registry/") or rel.startswith(f"formal/{pkg_prefix}/Catalogs/"):
            continue
        if repo_root is not None and (repo_root / rel).is_file():
            full_flags = lean_line_substantive_flags((repo_root / rel).read_text(encoding="utf-8", errors="ignore"))
            if any(1 <= ln <= len(full_flags) and full_flags[ln - 1] for ln, _ in added_items):
                substantive_files.add(rel)
        elif strip_lean_comments_and_blank([txt for _, txt in added_items]):
            substantive_files.add(rel)
    return substantive_files


def index_lean_module_theorems(formal_dir: pathlib.Path, pkg_prefix: str) -> dict[str, set[str]]:
    """Map `formal/<Pkg>/...lean` -> set of full qualified theorem/lemma names declared inside."""
    pkg_dir = formal_dir / pkg_prefix
    result: dict[str, set[str]] = {}
    if not pkg_dir.is_dir():
        return result
    for lean_file in sorted(pkg_dir.rglob("*.lean")):
        rel = f"formal/{lean_file.relative_to(formal_dir).as_posix()}"
        ns_stack: list[str] = []
        names: set[str] = set()
        for line in lean_file.read_text(encoding="utf-8", errors="ignore").splitlines():
            m_ns = LEAN_NS_RE.match(line)
            if m_ns:
                ns_stack.append(m_ns.group(1))
                continue
            m_end = LEAN_END_RE.match(line)
            if m_end and ns_stack:
                target = m_end.group(1)
                if target is None or ns_stack[-1] == target or ns_stack[-1].endswith("." + target):
                    ns_stack.pop()
                continue
            m_decl = LEAN_DECL_RE.match(line)
            if m_decl:
                short = m_decl.group(1)
                if ns_stack:
                    prefix = ".".join(ns_stack)
                    names.add(f"{prefix}.{short}")
                    names.add(f"{ns_stack[-1]}.{short}")
                else:
                    names.add(short)
        result[rel] = names
    return result


def git_run(repo_root: pathlib.Path, args: list[str], check: bool = True) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        ["git", *args],
        cwd=str(repo_root),
        text=True,
        capture_output=True,
        check=check,
    )


def resolve_diff_base(repo_root: pathlib.Path, base_ref: str, head_ref: str) -> str:
    mb = git_run(repo_root, ["merge-base", base_ref, head_ref], check=False)
    if mb.returncode == 0 and mb.stdout.strip():
        return mb.stdout.strip()
    return base_ref


def get_changed_files(repo_root: pathlib.Path, base_commit: str, head_ref: str) -> list[tuple[str, str]]:
    """Return list of `(status, new_rel_path)` for Added/Modified/Renamed/Copied/Type-changed files."""
    proc = git_run(
        repo_root,
        ["diff", "--name-status", "--find-renames", f"{base_commit}..{head_ref}"],
    )
    entries: list[tuple[str, str]] = []
    for line in proc.stdout.splitlines():
        if not line.strip():
            continue
        parts = line.split("\t")
        status = parts[0]
        if status.startswith("D"):
            continue
        if (status.startswith("R") or status.startswith("C")) and len(parts) >= 3:
            entries.append((status, _norm(parts[2])))
        elif len(parts) >= 2:
            entries.append((status, _norm(parts[1])))
    return entries


def get_modified_contract_files(
    repo_root: pathlib.Path,
    base_commit: str,
    current_contracts: dict,
) -> set[str]:
    """Return set of `"file"` paths whose contract entry was added or changed vs `base_commit`."""
    base_map: dict[str, dict] = {}
    show = git_run(repo_root, ["show", f"{base_commit}:formal/contracts.json"], check=False)
    if show.returncode == 0 and show.stdout.strip():
        try:
            old_data = json.loads(show.stdout)
            for c in old_data.get("contracts", []):
                if "id" in c:
                    base_map[c["id"]] = c
        except json.JSONDecodeError:
            pass

    def _substantive_contract_sig(c: dict) -> tuple:
        return (
            _norm(str(c.get("file", ""))),
            str(c.get("pattern", "")),
            str(c.get("expected", "")) if "expected" in c else None,
            bool(c.get("dotall", False)),
            str(c.get("law", "")),
        )

    changed_files: set[str] = set()
    for c in current_contracts.get("contracts", []):
        cid = c.get("id")
        if cid not in base_map or _substantive_contract_sig(base_map[cid]) != _substantive_contract_sig(c):
            if "file" in c:
                changed_files.add(_norm(c["file"]))
    return changed_files


def get_modified_attestations(
    repo_root: pathlib.Path,
    base_commit: str,
    valid_attestations: list[dict],
) -> list[dict]:
    """Return only valid attestations that were newly added or modified relative to `base_commit`."""
    base_serialized: set[str] = set()
    show = git_run(repo_root, ["show", f"{base_commit}:formal/proof_attestations.json"], check=False)
    if show.returncode == 0 and show.stdout.strip():
        try:
            old_data = json.loads(show.stdout)
            for item in old_data.get("attestations", []):
                base_serialized.add(json.dumps(item, sort_keys=True))
        except json.JSONDecodeError:
            pass
    return [
        att for att in valid_attestations
        if json.dumps(att, sort_keys=True) not in base_serialized
    ]


def validate_attestations(
    repo_root: pathlib.Path,
    formal_dir: pathlib.Path,
    audited_laws: dict[str, dict],
    unit_primary_laws: dict[str, str],
) -> tuple[list[dict], list[str]]:
    """Validate `formal/proof_attestations.json` and return `(entries, errors)`."""
    att_path = formal_dir / "proof_attestations.json"
    if not att_path.is_file():
        return [], []
    errors: list[str] = []
    try:
        data = json.loads(att_path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        return [], [f"Invalid JSON in formal/proof_attestations.json: {exc}"]

    if data.get("schemaVersion") != 1:
        errors.append("formal/proof_attestations.json must set schemaVersion = 1")
    entries = data.get("attestations")
    if not isinstance(entries, list):
        errors.append("formal/proof_attestations.json must contain an 'attestations' list")
        return [], errors

    valid_entries: list[dict] = []
    for idx, entry in enumerate(entries):
        if not isinstance(entry, dict):
            errors.append(f"proof_attestations[{idx}] must be an object")
            continue
        unit = _norm(str(entry.get("unit", "")))
        files = entry.get("files", [])
        laws = entry.get("laws", [])
        reason = str(entry.get("reason", "")).strip()

        if not unit or unit not in unit_primary_laws:
            errors.append(f"proof_attestations[{idx}]: unknown or uncataloged unit '{unit}'")
            continue
        if not isinstance(files, list) or not files:
            errors.append(f"proof_attestations[{idx}] ({unit}): 'files' must be a non-empty list")
            continue
        if len(reason) < 12:
            errors.append(f"proof_attestations[{idx}] ({unit}): 'reason' must be at least 12 characters")
            continue
        if not isinstance(laws, list) or not laws:
            errors.append(f"proof_attestations[{idx}] ({unit}): 'laws' must cite at least one audited theorem")
            continue

        entry_ok = True
        for f in files:
            nf = _norm(str(f))
            if not (repo_root / nf).exists():
                errors.append(f"proof_attestations[{idx}] ({unit}): stale/missing file '{nf}'")
                entry_ok = False
            if not (nf == unit or nf.startswith(unit + "/")):
                errors.append(f"proof_attestations[{idx}] ({unit}): file '{nf}' does not belong to unit '{unit}'")
                entry_ok = False

        for law in laws:
            if law not in audited_laws:
                errors.append(f"proof_attestations[{idx}] ({unit}): cited law '{law}' is not an audited theorem in laws-manifest.json")
                entry_ok = False
            else:
                src_file = _norm(audited_laws[law].get("sourceFile", ""))
                is_primary = (law == unit_primary_laws.get(unit))
                is_anchored = (src_file == unit or src_file.startswith(unit + "/"))
                if not (is_primary or is_anchored):
                    errors.append(
                        f"proof_attestations[{idx}] ({unit}): cited law '{law}' (sourceFile={src_file}) "
                        f"is not linked to unit '{unit}' or its primaryLaw '{unit_primary_laws.get(unit)}'"
                    )
                    entry_ok = False

        if entry_ok:
            valid_entries.append(entry)
    return valid_entries, errors


def check_gate(
    repo_root: pathlib.Path,
    base_ref: str | None = None,
    head_ref: str = "HEAD",
) -> tuple[int, dict]:
    formal_dir = repo_root / "formal"
    pkg_prefix = "FerroLean"

    manifest = json.loads((formal_dir / "codebase_manifest.json").read_text(encoding="utf-8"))
    laws_path = formal_dir / "build" / "laws-manifest.json"
    if not laws_path.is_file():
        laws_path = formal_dir / "laws-manifest.json"
    laws_manifest = json.loads(laws_path.read_text(encoding="utf-8"))
    contracts_data = json.loads((formal_dir / "contracts.json").read_text(encoding="utf-8"))
    catalog_text = (formal_dir / pkg_prefix / "Catalogs" / "CodebaseCatalog.lean").read_text(encoding="utf-8")

    audited_laws: dict[str, dict] = {
        entry["theorem"]: entry for entry in laws_manifest.get("laws", [])
    }
    manifest_units: dict[str, dict] = {
        _norm(u["path"]): u for u in manifest.get("units", [])
    }
    unit_primary_laws: dict[str, str] = {
        uid: u["primaryLaw"] for uid, u in manifest_units.items()
    }

    failures: list[str] = []

    # ---- Gate 1: Shipped Package Inventory Audit (100% of publishable crates + native) ----
    shipped_units = discover_shipped_units(repo_root)
    missing_from_manifest = sorted(shipped_units - set(manifest_units.keys()))
    if missing_from_manifest:
        failures.append(
            f"Uncovered shipped FerroUI crates/units ({len(missing_from_manifest)}): {missing_from_manifest}"
        )
    all_manifest_ids = set(manifest_units.keys())

    def owner_of_path(rel_path: str) -> str | None:
        norm = _norm(rel_path)
        matches = [u for u in all_manifest_ids if norm == u or norm.startswith(u + "/")]
        return max(matches, key=len) if matches else None

    for uid in sorted(shipped_units & all_manifest_ids):
        if f'"{uid}"' not in catalog_text:
            failures.append(f"Shipped crate missing from CodebaseCatalog.lean: {uid}")
        plaw = unit_primary_laws[uid]
        if plaw not in audited_laws:
            failures.append(f"Shipped crate '{uid}' references unaudited primaryLaw '{plaw}'")
        else:
            src_owner = owner_of_path(audited_laws[plaw].get("sourceFile", ""))
            if src_owner != uid:
                failures.append(
                    f"Shipped crate '{uid}' uses proxy/cross-crate primaryLaw '{plaw}' "
                    f"(sourceFile={audited_laws[plaw].get('sourceFile')} -> {src_owner}); "
                    f"every shipped crate must have a self-anchored primaryLaw."
                )

    # ---- Gate 2: Zero-Stale Proof Pointers & Attestation Integrity ----
    stale_law_files: list[str] = []
    for entry in laws_manifest.get("laws", []):
        sf = _norm(entry.get("sourceFile", ""))
        if not sf or not (repo_root / sf).exists():
            stale_law_files.append(f"{entry['theorem']} -> {sf}")
    if stale_law_files:
        failures.append(f"Stale sourceFile pointers in laws-manifest.json ({len(stale_law_files)}): {stale_law_files[:10]}")

    stale_contract_files: list[str] = []
    for c in contracts_data.get("contracts", []):
        cf = _norm(c.get("file", ""))
        if not cf or not (repo_root / cf).exists():
            stale_contract_files.append(f"{c.get('id')} -> {cf}")
    if stale_contract_files:
        failures.append(f"Stale file pointers in contracts.json ({len(stale_contract_files)}): {stale_contract_files[:10]}")

    valid_attestations, att_errors = validate_attestations(
        repo_root, formal_dir, audited_laws, unit_primary_laws
    )
    failures.extend(att_errors)

    # ---- Gate 3: Diff-Aware Change-Proof Requirement ----
    diff_summary: dict = {"enabled": False}
    if base_ref:
        base_commit = resolve_diff_base(repo_root, base_ref, head_ref)
        changed = get_changed_files(repo_root, base_commit, head_ref)

        affected_by_unit: dict[str, list[str]] = {}
        for _, rel in changed:
            unit = infer_unit_for_file(rel, set(manifest_units.keys()), shipped_units, repo_root)
            if unit is not None:
                affected_by_unit.setdefault(unit, []).append(rel)

        diff_summary = {
            "enabled": True,
            "baseRef": base_ref,
            "baseCommit": base_commit,
            "headRef": head_ref,
            "totalChangedFiles": len(changed),
            "shippedUnitsAffected": sorted(affected_by_unit.keys()),
            "shippedFilesAffected": sum(len(v) for v in affected_by_unit.values()),
        }

        if affected_by_unit:
            formal_diff = git_run(
                repo_root,
                ["diff", "-U0", f"{base_commit}..{head_ref}", "--", "formal/"],
                check=False,
            ).stdout
            substantive_lean_files = parse_substantive_lean_files_from_diff(formal_diff, pkg_prefix, repo_root=repo_root)
            module_theorems = index_lean_module_theorems(formal_dir, pkg_prefix)
            modified_contract_files = get_modified_contract_files(repo_root, base_commit, contracts_data)
            modified_attestations = get_modified_attestations(repo_root, base_commit, valid_attestations)

            substantive_theorems: set[str] = set()
            for lf in substantive_lean_files:
                substantive_theorems |= module_theorems.get(lf, set())

            laws_by_unit: dict[str, set[str]] = {}
            for uid, plaw in unit_primary_laws.items():
                laws_by_unit.setdefault(uid, set()).add(plaw)
            for thm, entry in audited_laws.items():
                sf = _norm(entry.get("sourceFile", ""))
                owner = owner_of_path(sf)
                if owner is not None:
                    laws_by_unit.setdefault(owner, set()).add(thm)

            uncovered_changes: list[str] = []
            unit_verdicts: dict[str, str] = {}

            for uid in sorted(affected_by_unit.keys()):
                changed_in_unit = sorted(affected_by_unit[uid])
                if uid not in manifest_units or f'"{uid}"' not in catalog_text:
                    uncovered_changes.append(
                        f"Crate/unit '{uid}' is NOT registered in codebase_manifest.json + CodebaseCatalog.lean "
                        f"(changed files: {changed_in_unit})"
                    )
                    continue

                unit_laws = laws_by_unit.get(uid, set())
                matched_laws = sorted(
                    thm for thm in unit_laws
                    if thm in substantive_theorems
                )
                matched_contracts = sorted(
                    cf for cf in modified_contract_files
                    if owner_of_path(cf) == uid
                )
                attested_files: set[str] = set()
                for att in modified_attestations:
                    if _norm(att["unit"]) == uid:
                        for af in att["files"]:
                            attested_files.add(_norm(af))
                fully_attested = all(f in attested_files for f in changed_in_unit)

                if matched_laws:
                    unit_verdicts[uid] = f"lean_proof({matched_laws[0]})"
                elif matched_contracts:
                    unit_verdicts[uid] = f"contract({matched_contracts[0]})"
                elif fully_attested:
                    unit_verdicts[uid] = "refactor_attestation"
                else:
                    sample_laws = sorted(unit_laws)[:3]
                    uncovered_changes.append(
                        f"Shipped crate '{uid}' modified ({len(changed_in_unit)} file(s): "
                        f"{changed_in_unit[:3]}{'...' if len(changed_in_unit) > 3 else ''}) without a linked "
                        f"substantive Lean 4 proof update, source contract update, or valid refactor attestation. "
                        f"Existing audited laws for this crate: {sample_laws}. "
                        f"See formal/PROOF_GATE.md for remediation steps."
                    )

            diff_summary["unitVerdicts"] = unit_verdicts
            failures.extend(uncovered_changes)

    report = {
        "shippedUnitsAudited": len(shipped_units),
        "auditedLaws": len(audited_laws),
        "contracts": len(contracts_data.get("contracts", [])),
        "attestations": len(valid_attestations),
        "diffGate": diff_summary,
        "failures": failures,
    }
    return (1 if failures else 0), report


def main() -> int:
    parser = argparse.ArgumentParser(description="FerroLean Shipped-Code Change-Proof Gate")
    parser.add_argument(
        "--base-ref",
        default=os.environ.get("PROOF_GATE_BASE_REF") or None,
        help="Git base ref for added/changed/refactored diff gate (or set PROOF_GATE_BASE_REF)",
    )
    parser.add_argument("--head-ref", default="HEAD", help="Git head ref (default: HEAD)")
    parser.add_argument("--repo-root", default=None, help="Override repository root (for testing)")
    parser.add_argument("--json", action="store_true", help="Emit JSON report")
    args = parser.parse_args()

    repo_root = pathlib.Path(args.repo_root).resolve() if args.repo_root else pathlib.Path(__file__).resolve().parent.parent.parent
    code, report = check_gate(repo_root, base_ref=args.base_ref, head_ref=args.head_ref)

    if args.json:
        print(json.dumps(report, indent=2))
    elif code != 0:
        print(f"[ferroui-proof-gate] FAIL ({len(report['failures'])} issue(s)):", file=sys.stderr)
        for f in report["failures"]:
            print(f"  - {f}", file=sys.stderr)
    else:
        dg = report["diffGate"]
        if dg.get("enabled"):
            print(
                f"[ferroui-proof-gate] PASS: 100.0% shipped-code proof gate verified "
                f"({report['shippedUnitsAudited']} shipped crates audited, 0 stale pointers, "
                f"{dg['shippedFilesAffected']} changed shipped file(s) across "
                f"{len(dg['shippedUnitsAffected'])} crate(s) all linked to verified Lean proofs/contracts)."
            )
        else:
            print(
                f"[ferroui-proof-gate] PASS: 100.0% shipped-package inventory & pointer audit verified "
                f"({report['shippedUnitsAudited']} shipped crates, {report['auditedLaws']} audited laws, "
                f"{report['contracts']} contracts, 0 stale pointers)."
            )
    return code


if __name__ == "__main__":
    raise SystemExit(main())
