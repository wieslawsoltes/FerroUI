#!/usr/bin/env python3
"""Verify Cargo feature coherence across multi-target FerroUI dependency graphs.

When Cargo builds multiple targets in one workspace (e.g. an app library,
`ferroui-headless` tests, `ferrodock`, and a `ferroui-desktop` host),
any extra Cargo feature enabled on a transitive dependency of `ferroui-base`
changes the crate's metadata hash and forces Cargo to recompile `ferroui-base`,
`ferroui-controls`, themes, and downstream app crates from scratch.

This check inspects `cargo tree` (no compilation required) and fails when:
1. Any crate in `ferroui-base`'s target (`normal,no-proc-macro`) dependency graph
   resolves to different feature sets across the configured package groups.
2. Any crate in `ferroui-base`'s full (`normal,build`) dependency graph has a
   baseline feature set in the reference group (`app`) that is invalidated
   (absent) in another group — catching host build-dependency and proc-macro
   splits (`syn`, `proc-macro2`, etc.) while allowing independent target-only
   instances (such as `zbus_utils` on Linux).
3. `ferroui-base` itself resolves to multiple feature sets within a single
   native group (catching regressions back to compiling `ferroui-base` twice
   with `full-themes`/`full-reflection` on the host vs `markup-functions` on
   the target).
4. With `--check-wasm`, native-only feature unifications (`bitflags/std`,
   `percent-encoding/default`) leak into `wasm32-unknown-emscripten` normal
   dependencies.

Usage:
    python3 scripts/ci/check_feature_coherence.py
    python3 scripts/ci/check_feature_coherence.py --check-wasm
    python3 scripts/ci/check_feature_coherence.py \\
        --group app=my-app \\
        --group headless=my-headless-tests \\
        --group desktop=my-desktop
"""

from __future__ import annotations

import argparse
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

DEFAULT_GROUPS: list[tuple[str, list[str]]] = [
    ("app", ["ferroui-themes-winui"]),
    ("app+dock", ["ferroui-themes-winui", "ferrodock"]),
    ("headless", ["ferroui-themes-winui", "ferroui-headless"]),
    ("desktop", ["ferroui-themes-winui", "ferroui-desktop"]),
]

WASM_FORBIDDEN_FEATURES: dict[str, set[str]] = {
    "bitflags": {"std"},
    "percent-encoding": {"default"},
    "num-traits": {"libm"},
    "smallvec": {"union"},
}

# `wgpu-native` -> `naga` -> `half` enables `num-traits/libm` on desktop targets. We intentionally
# do NOT unify `num-traits/libm` in `FerroUI.Platform.Core`, because doing so leaks `libm` into
# headless C ABI builds (`scripts/capi/allowed-dependencies.json`). `smallvec/union` adds zero new
# crates and remains unified in `FerroUI.Platform.Core`.
DESKTOP_PROGPU_ALLOWED_DELTAS: dict[str, set[str]] = {
    "num-traits": {"libm"},
}


ANSI_ESCAPE_RE = re.compile(r"\x1b\[[0-9;]*[A-Za-z]")


def parse_tree_features(output: str) -> dict[str, set[str]]:
    """Parse `cargo tree --prefix none -f "{p} || {f}"` into `{pkg_spec: {feat_csv}}`."""
    features: dict[str, set[str]] = {}
    for raw_line in output.splitlines():
        line = ANSI_ESCAPE_RE.sub("", raw_line)
        if " || " not in line:
            continue
        pkg, feat = line.split(" || ", 1)
        pkg = re.sub(r"\s+\(/[^)]*\)", "", pkg)
        pkg = re.sub(r"\s+\([A-Za-z]:[^)]*\)", "", pkg)
        pkg = re.sub(r"\s+\(proc-macro\)$", "", pkg).strip()
        feat = re.sub(r"\s+\(\*\)$", "", feat).strip()
        if not pkg:
            continue
        features.setdefault(pkg, set()).add(feat)
    return features


def crate_name(pkg_spec: str) -> str:
    """Return the package name from a `name vX.Y.Z` spec."""
    return pkg_spec.split()[0]


def feature_tokens(feat_csv: str) -> set[str]:
    """Split a cargo-tree comma-separated feature string into individual feature names."""
    return {token.strip() for token in feat_csv.split(",") if token.strip()}


def run_cargo_tree(
    cwd: Path,
    packages: list[str],
    edges: str,
    target: str | None = None,
    locked: bool = True,
) -> dict[str, set[str]]:
    cargo = os.environ.get("CARGO", "cargo")
    cmd = [cargo, "tree", "--color=never"]
    if locked:
        cmd.append("--locked")
    cmd.extend(["-e", edges, "--prefix", "none", "-f", "{p} || {f}"])
    if target:
        cmd.extend(["--target", target])
    for pkg in packages:
        cmd.extend(["-p", pkg])
    result = subprocess.run(cmd, cwd=cwd, text=True, capture_output=True)
    if result.returncode != 0:
        raise RuntimeError(f"{' '.join(cmd)} failed:\n{result.stderr.strip()}")
    return parse_tree_features(result.stdout)


def check_target_normal_coherence(
    subgraph_pkgs: set[str],
    group_trees: dict[str, dict[str, set[str]]],
) -> list[str]:
    """Every crate in the subgraph must have identical target normal feature sets across groups."""
    problems: list[str] = []
    for pkg in sorted(subgraph_pkgs):
        present = {
            name: sorted(tree[pkg])
            for name, tree in group_trees.items()
            if pkg in tree
        }
        if len(present) > 1 and len({tuple(v) for v in present.values()}) > 1:
            problems.append(f"target normal feature split on {pkg}: {present}")
    return problems


def check_host_preservation(
    subgraph_pkgs: set[str],
    reference_group: str,
    group_trees: dict[str, dict[str, set[str]]],
) -> list[str]:
    """Every feature set resolved in the reference group must remain valid in all other groups.

    If `app` builds crate X with feature set F and `desktop` only builds X with feature set
    F' != F, Cargo invalidates and rebuilds X (and everything above it) when switching targets.
    """
    problems: list[str] = []
    ref_tree = group_trees[reference_group]
    for pkg in sorted(subgraph_pkgs):
        if pkg not in ref_tree:
            continue
        ref_feats = ref_tree[pkg]
        for group_name, tree in group_trees.items():
            if group_name == reference_group or pkg not in tree:
                continue
            missing = sorted(ref_feats - tree[pkg])
            if missing:
                problems.append(
                    f"feature invalidation on {pkg} ({reference_group} -> {group_name}): "
                    f"{reference_group}={sorted(ref_feats)}, {group_name}={sorted(tree[pkg])}"
                )
    return problems


def check_single_root_unit(
    root_crate: str,
    group_trees: dict[str, dict[str, set[str]]],
) -> list[str]:
    """Verify the root crate itself does not split into multiple feature sets within one group."""
    problems: list[str] = []
    for group_name, tree in group_trees.items():
        for pkg, feats in sorted(tree.items()):
            if crate_name(pkg) == root_crate and len(feats) > 1:
                problems.append(
                    f"duplicate feature sets for {pkg} within {group_name}: {sorted(feats)}"
                )
    return problems


def check_wasm_neutrality(
    wasm_tree: dict[str, set[str]],
    forbidden: dict[str, set[str]] = WASM_FORBIDDEN_FEATURES,
) -> list[str]:
    """Verify native-only feature unifications do not leak into WebAssembly normal deps."""
    problems: list[str] = []
    for pkg, feat_sets in sorted(wasm_tree.items()):
        name = crate_name(pkg)
        banned = forbidden.get(name)
        if not banned:
            continue
        for feat_csv in sorted(feat_sets):
            leaked = sorted(feature_tokens(feat_csv) & banned)
            if leaked:
                problems.append(
                    f"WASM feature leak on {pkg}: unexpected feature(s) {leaked} in [{feat_csv}]"
                )
    return problems


def parse_group_arg(spec: str) -> tuple[str, list[str]]:
    if "=" not in spec:
        raise argparse.ArgumentTypeError(f"group must be NAME=PKG[,PKG...], got {spec!r}")
    name, pkgs_csv = spec.split("=", 1)
    name = name.strip()
    pkgs = [p.strip() for p in pkgs_csv.split(",") if p.strip()]
    if not name or not pkgs:
        raise argparse.ArgumentTypeError(f"group must have non-empty name and packages, got {spec!r}")
    return name, pkgs


def normalize_allowed_group_deltas(
    tree: dict[str, set[str]],
    allowed_deltas: dict[str, set[str]],
) -> dict[str, set[str]]:
    """Strip expected desktop-backend-only leaf features before cross-group comparison."""
    normalized: dict[str, set[str]] = {}
    for pkg, feat_sets in tree.items():
        drop = allowed_deltas.get(crate_name(pkg))
        if not drop:
            normalized[pkg] = feat_sets
            continue
        normalized[pkg] = {
            ",".join(sorted(feature_tokens(feat_csv) - drop))
            for feat_csv in feat_sets
        }
    return normalized


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--root",
        type=Path,
        default=ROOT,
        help="Workspace directory to inspect (default: FerroUI repository root)",
    )
    parser.add_argument(
        "--subgraph-root",
        default="ferroui-base",
        help="Core crate whose transitive dependency subgraph must stay feature-coherent (default: ferroui-base)",
    )
    parser.add_argument(
        "--group",
        action="append",
        type=parse_group_arg,
        help="Package group NAME=PKG[,PKG...] to compare (repeatable; defaults to FerroUI app/dock/headless/desktop)",
    )
    parser.add_argument(
        "--target",
        default=None,
        help="Optional target triple passed to `cargo tree --target` (default: host target)",
    )
    parser.add_argument(
        "--check-wasm",
        action="store_true",
        help="Also verify native-only feature unifications did not leak into wasm32-unknown-emscripten",
    )
    parser.add_argument(
        "--wasm-package",
        default="control-catalog-browser",
        help="Package inspected by --check-wasm (default: control-catalog-browser)",
    )
    parser.add_argument(
        "--no-locked",
        action="store_true",
        help="Do not pass --locked to cargo tree",
    )
    parser.add_argument(
        "--allow-dual-root",
        action="store_true",
        help="Do not fail if the subgraph root itself has multiple feature sets within one group",
    )
    args = parser.parse_args(argv)

    workspace = args.root.resolve()
    groups = args.group or DEFAULT_GROUPS
    if len(groups) < 2:
        parser.error("at least two --group specifications are required")
    locked = not args.no_locked

    normal_subgraph = set(
        run_cargo_tree(workspace, [args.subgraph_root], "normal,no-proc-macro", args.target, locked).keys()
    )
    full_subgraph = set(
        run_cargo_tree(workspace, [args.subgraph_root], "normal,build", args.target, locked).keys()
    )

    normal_trees: dict[str, dict[str, set[str]]] = {}
    full_trees: dict[str, dict[str, set[str]]] = {}
    for name, pkgs in groups:
        normal_tree = run_cargo_tree(workspace, pkgs, "normal,no-proc-macro", args.target, locked)
        full_tree = run_cargo_tree(workspace, pkgs, "normal,build", args.target, locked)
        if name == "desktop" and "ferroui-desktop" in pkgs:
            normal_tree = normalize_allowed_group_deltas(normal_tree, DESKTOP_PROGPU_ALLOWED_DELTAS)
            full_tree = normalize_allowed_group_deltas(full_tree, DESKTOP_PROGPU_ALLOWED_DELTAS)
        normal_trees[name] = normal_tree
        full_trees[name] = full_tree

    reference_group = groups[0][0]
    problems: list[str] = []
    problems.extend(check_target_normal_coherence(normal_subgraph, normal_trees))
    problems.extend(check_host_preservation(full_subgraph, reference_group, full_trees))
    if not args.allow_dual_root:
        problems.extend(check_single_root_unit(args.subgraph_root, full_trees))

    if args.check_wasm:
        wasm_tree = run_cargo_tree(
            workspace,
            [args.wasm_package],
            "normal,no-proc-macro",
            "wasm32-unknown-emscripten",
            locked,
        )
        problems.extend(check_wasm_neutrality(wasm_tree))

    target_label = args.target or "host"
    group_names = ", ".join(name for name, _ in groups)
    if problems:
        print(
            f"feature coherence ({target_label}; {group_names}): {len(problems)} problem(s)",
            file=sys.stderr,
        )
        for problem in problems:
            print(f"  - {problem}", file=sys.stderr)
        return 1

    print(
        f"feature coherence ({target_label}; {group_names}): OK "
        f"({len(normal_subgraph)} target + {len(full_subgraph)} full crates in {args.subgraph_root} subgraph)"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
