#!/usr/bin/env python3
"""CI dependency boundary guard for Epic #1775 standalone crates.

Verifies the architectural decoupling invariants introduced by Track 7:
1. `ferroui-geometry` has ZERO workspace and ZERO external normal dependencies by default.
2. `ferroui-wayland` has ZERO `ferroui-x11` dependency.
3. `ferroui-linux-common` has ZERO `ferroui-x11` and ZERO `ferroui-controls` dependency.
4. All standalone rendering, text, and graphics contract crates compile with ZERO
   `ferroui-controls` normal dependency under `--no-default-features` (and `ferroui-render`
   stays free of `ferroui-controls` even with `--features harfbuzz,skia,vello`).
"""

import subprocess
import sys

ROOT_DIR = None


def cargo_tree_names(args: list[str]) -> set[str]:
    cmd = ["cargo", "tree", "-e", "normal", "--prefix", "none", "--format", "{p}"] + args
    res = subprocess.run(cmd, capture_output=True, text=True, check=False)
    if res.returncode != 0:
        raise RuntimeError(f"command failed ({res.returncode}): {' '.join(cmd)}\n{res.stderr}")
    names: set[str] = set()
    for line in res.stdout.splitlines():
        line = line.strip()
        if not line:
            continue
        names.add(line.split()[0])
    return names


def main() -> int:
    failures: list[str] = []

    # 1. ferroui-geometry default features => ZERO dependencies (only itself in the tree).
    geom = cargo_tree_names(["-p", "ferroui-geometry", "--target", "all"])
    geom_extra = sorted(geom - {"ferroui-geometry"})
    if geom_extra:
        failures.append(f"ferroui-geometry (default) must have 0 dependencies, found: {geom_extra}")

    # 2. ferroui-wayland => ZERO ferroui-x11 dependency.
    wayland = cargo_tree_names(["-p", "ferroui-wayland"])
    if "ferroui-x11" in wayland:
        failures.append("ferroui-wayland must not depend on ferroui-x11")

    # 3. ferroui-linux-common => ZERO ferroui-x11 and ZERO ferroui-controls dependency.
    linux_common = cargo_tree_names(["-p", "ferroui-linux-common"])
    for forbidden in ("ferroui-x11", "ferroui-controls"):
        if forbidden in linux_common:
            failures.append(f"ferroui-linux-common must not depend on {forbidden}")

    # 4. Standalone rendering, text, and contract crates => ZERO ferroui-controls under --no-default-features.
    standalone_crates = [
        ("ferroui-platform-core", []),
        ("ferroui-graphics-contracts", []),
        ("ferroui-rendering-contracts", []),
        ("ferroui-harfbuzz", ["--no-default-features"]),
        ("ferroui-opengl", ["--no-default-features"]),
        ("ferroui-metal", ["--no-default-features"]),
        ("ferroui-vulkan", ["--no-default-features"]),
        ("ferroui-skia", ["--no-default-features"]),
        ("ferroui-vello", ["--no-default-features"]),
        ("ferroui-quartz", ["--no-default-features", "--target", "all"]),
        ("ferroui-direct2d", ["--no-default-features", "--target", "all"]),
        ("ferroui-progpu", ["--no-default-features"]),
        ("ferroui-progpu-rust", ["--no-default-features"]),
        ("ferroui-render", ["--features", "harfbuzz,skia,vello"]),
    ]
    for crate, extra_args in standalone_crates:
        deps = cargo_tree_names(["-p", crate] + extra_args)
        if "ferroui-controls" in deps:
            failures.append(f"{crate} ({' '.join(extra_args) or 'default'}) must not depend on ferroui-controls")

    if failures:
        print("FAIL: standalone dependency boundary check failed:", file=sys.stderr)
        for f in failures:
            print(f"  - {f}", file=sys.stderr)
        return 1

    print(f"OK: all {3 + len(standalone_crates)} standalone dependency boundary invariants verified.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
