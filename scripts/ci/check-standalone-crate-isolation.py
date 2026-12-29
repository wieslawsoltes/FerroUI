#!/usr/bin/env python3
"""Permanent CI dependency-isolation guard for Epic #1775 standalone crates.

Uses `cargo metadata --no-deps --format-version 1` to inspect ALL declared
`normal` and `build` dependencies (including `optional = true` per strict ADR-1,
excluding `dev` dependencies) across every Layer 0-3 standalone crate and the
three standalone proof samples.

Invariants enforced:
1. Every Layer 0-3 standalone crate exists in the workspace and has ZERO direct
   or transitive normal/build dependency (even optional) on `ferroui-base`,
   `ferroui-controls`, `ferroui-dialogs`, `ferroui-printing`, `ferroui-mcp`,
   `ferroui-view`, or any `ferroui-themes-*` crate.
2. Every OS windowing/platform backend crate (and `ferroui-window`) has ZERO
   normal/build dependency on any 2D rendering or text-shaping backend crate
   (`ferroui-skia*`, `ferroui-vello`, `ferroui-quartz`, `ferroui-direct2d`,
   `ferroui-harfbuzz`, `ferroui-progpu*`).
3. `ferroui-wayland` and `ferroui-linux-common` have ZERO dependency on
   `ferroui-x11`.
4. `ferroui-geometry` has ZERO non-optional normal/build dependencies.
5. Standalone proof samples stay strictly isolated:
   - `standalone-window-wgpu`: zero UI crates and zero FerroUI renderers.
   - `standalone-canvas-2d`: zero UI crates.
   - `standalone-headless-png`: zero UI crates and zero windowing backends.
"""

from __future__ import annotations

import json
import subprocess
import sys
from collections import deque

LAYER_0_3_STANDALONE_CRATES: tuple[str, ...] = (
    # Layer 0
    "ferroui-geometry",
    "ferroui-platform-core",
    # Layer 1 (Contracts)
    "ferroui-graphics-contracts",
    "ferroui-accessibility-contracts",
    "ferroui-windowing-contracts",
    "ferroui-rendering-contracts",
    # Layer 2 (GPU, Media, 3D, Rendering, Text)
    "ferroui-opengl",
    "ferroui-metal",
    "ferroui-vulkan",
    "ferroui-dawn",
    "ferroui-media",
    "ferroui-render3d",
    "ferroui-skia-core",
    "ferroui-skia-ganesh",
    "ferroui-skia-graphite",
    "ferroui-skia-dawn",
    "ferroui-skia",
    "ferroui-vello",
    "ferroui-quartz",
    "ferroui-direct2d",
    "ferroui-harfbuzz",
    "ferroui-progpu",
    "ferroui-progpu-rust",
    "ferroui-compositor",
    # Layer 3 (OS Windowing & Platform Backends + Facades)
    "ferroui-linux-common",
    "ferroui-freedesktop",
    "ferroui-x11",
    "ferroui-wayland",
    "ferroui-linuxframebuffer",
    "ferroui-win32",
    "ferroui-native",
    "ferroui-ios",
    "ferroui-android",
    "ferroui-browser",
    "ferroui-headless",
    "ferroui-headless-vnc",
    "ferroui-window",
    "ferroui-render",
    "ferroui-host-capi",
)

WINDOWING_ONLY_CRATES: frozenset[str] = frozenset(
    {
        "ferroui-linux-common",
        "ferroui-freedesktop",
        "ferroui-x11",
        "ferroui-wayland",
        "ferroui-linuxframebuffer",
        "ferroui-win32",
        "ferroui-native",
        "ferroui-ios",
        "ferroui-android",
        "ferroui-browser",
        "ferroui-headless",
        "ferroui-headless-vnc",
        "ferroui-window",
    }
)

FORBIDDEN_UI_CRATES: frozenset[str] = frozenset(
    {
        "ferroui-base",
        "ferroui-controls",
        "ferroui-dialogs",
        "ferroui-printing",
        "ferroui-themes-simple",
        "ferroui-themes-fluent",
        "ferroui-themes-winui",
        "ferroui-themes-macos",
        "ferroui-themes-material",
        "ferroui-mcp",
        "ferroui-view",
        "ferroui-platform-integration",
        "ferroui-desktop",
    }
)

RENDERER_BACKEND_CRATES: frozenset[str] = frozenset(
    {
        "ferroui-skia",
        "ferroui-skia-core",
        "ferroui-skia-ganesh",
        "ferroui-skia-graphite",
        "ferroui-skia-dawn",
        "ferroui-vello",
        "ferroui-quartz",
        "ferroui-direct2d",
        "ferroui-harfbuzz",
        "ferroui-progpu",
        "ferroui-progpu-rust",
        "ferroui-render",
    }
)

STANDALONE_SAMPLES: tuple[str, ...] = (
    "standalone-window-wgpu",
    "standalone-canvas-2d",
    "standalone-headless-png",
)


def load_workspace_metadata() -> dict[str, dict]:
    res = subprocess.run(
        ["cargo", "metadata", "--no-deps", "--format-version", "1"],
        capture_output=True,
        text=True,
        check=False,
    )
    if res.returncode != 0:
        raise RuntimeError(f"cargo metadata failed ({res.returncode}):\n{res.stderr}")
    data = json.loads(res.stdout)
    return {pkg["name"]: pkg for pkg in data["packages"]}


def normal_build_deps(pkg: dict) -> list[dict]:
    """All normal (kind is None) and build dependencies, INCLUDING optional ones (ADR-1)."""
    return [d for d in pkg.get("dependencies", []) if d.get("kind") in (None, "build")]


def transitive_workspace_deps(
    root: str, packages: dict[str, dict], *, include_optional: bool = True
) -> dict[str, list[str]]:
    """Returns map of reachable dependency name -> shortest path from `root`."""
    visited: dict[str, list[str]] = {root: [root]}
    queue: deque[str] = deque([root])
    while queue:
        cur = queue.popleft()
        pkg = packages.get(cur)
        if pkg is None:
            continue
        for dep in normal_build_deps(pkg):
            if not include_optional and dep.get("optional"):
                continue
            dep_name = dep["name"]
            if dep_name not in visited:
                visited[dep_name] = visited[cur] + [dep_name]
                if dep_name in packages:
                    queue.append(dep_name)
    visited.pop(root, None)
    return visited


def resolved_cargo_tree(package: str) -> set[str]:
    res = subprocess.run(
        ["cargo", "tree", "-p", package, "-e", "normal,build", "--prefix", "none", "--format", "{p}"],
        capture_output=True,
        text=True,
        check=False,
    )
    if res.returncode != 0:
        raise RuntimeError(f"cargo tree failed for {package} ({res.returncode}):\n{res.stderr}")
    return {line.strip().split()[0] for line in res.stdout.splitlines() if line.strip()}


def main() -> int:
    packages = load_workspace_metadata()
    failures: list[str] = []

    # 1. Verify every listed Layer 0-3 crate and standalone sample is present.
    for crate in LAYER_0_3_STANDALONE_CRATES + STANDALONE_SAMPLES:
        if crate not in packages:
            failures.append(f"expected workspace crate `{crate}` not found in `cargo metadata`")

    # 2. ferroui-geometry must have zero non-optional normal/build deps.
    if "ferroui-geometry" in packages:
        required_geom_deps = [d["name"] for d in normal_build_deps(packages["ferroui-geometry"]) if not d.get("optional")]
        if required_geom_deps:
            failures.append(f"ferroui-geometry must have zero required normal/build deps, found: {required_geom_deps}")

    # 3. Check all Layer 0-3 standalone crates for UI-layer leaks (strict ADR-1, optional included).
    for crate in LAYER_0_3_STANDALONE_CRATES:
        if crate not in packages:
            continue
        reachable = transitive_workspace_deps(crate, packages, include_optional=True)
        for forbidden in sorted(FORBIDDEN_UI_CRATES):
            if forbidden in reachable:
                chain = " -> ".join(reachable[forbidden])
                failures.append(f"[UI leak] {crate} reaches forbidden UI crate `{forbidden}` via: {chain}")

        # 4. Windowing crates must not pull in any rendering/text backend crate.
        if crate in WINDOWING_ONLY_CRATES:
            for renderer in sorted(RENDERER_BACKEND_CRATES):
                if renderer in reachable:
                    chain = " -> ".join(reachable[renderer])
                    failures.append(
                        f"[renderer leak] windowing crate {crate} reaches renderer `{renderer}` via: {chain}"
                    )

    # 5. Wayland & linux-common must stay free of X11.
    for crate in ("ferroui-wayland", "ferroui-linux-common"):
        if crate in packages:
            reachable = transitive_workspace_deps(crate, packages, include_optional=True)
            if "ferroui-x11" in reachable:
                chain = " -> ".join(reachable["ferroui-x11"])
                failures.append(f"[X11 leak] {crate} reaches `ferroui-x11` via: {chain}")

    # 5b. ferroui-compositor must stay free of renderer and OS windowing backends.
    if "ferroui-compositor" in packages:
        reachable = transitive_workspace_deps("ferroui-compositor", packages, include_optional=True)
        for renderer in sorted(RENDERER_BACKEND_CRATES):
            if renderer in reachable:
                chain = " -> ".join(reachable[renderer])
                failures.append(
                    f"[renderer leak] ferroui-compositor reaches renderer `{renderer}` via: {chain}"
                )
        for win in sorted(WINDOWING_ONLY_CRATES):
            if win in reachable:
                chain = " -> ".join(reachable[win])
                failures.append(
                    f"[windowing leak] ferroui-compositor reaches windowing crate `{win}` via: {chain}"
                )

    # 6. Verify standalone samples isolation.
    for sample in STANDALONE_SAMPLES:
        if sample not in packages:
            continue
        reachable = transitive_workspace_deps(sample, packages, include_optional=True)
        for forbidden in sorted(FORBIDDEN_UI_CRATES):
            if forbidden in reachable:
                chain = " -> ".join(reachable[forbidden])
                failures.append(f"[sample UI leak] {sample} reaches `{forbidden}` via: {chain}")

    if "standalone-window-wgpu" in packages:
        reachable = transitive_workspace_deps("standalone-window-wgpu", packages, include_optional=True)
        for renderer in sorted(RENDERER_BACKEND_CRATES):
            if renderer in reachable:
                chain = " -> ".join(reachable[renderer])
                failures.append(f"[sample renderer leak] standalone-window-wgpu reaches `{renderer}` via: {chain}")

    if "standalone-headless-png" in packages:
        # `ferroui-render` has an optional `window` feature that `standalone-headless-png` does not enable;
        # verify both non-optional metadata and the resolved dependency tree contain zero windowing crates.
        non_opt = transitive_workspace_deps("standalone-headless-png", packages, include_optional=False)
        resolved = resolved_cargo_tree("standalone-headless-png")
        for win in sorted(WINDOWING_ONLY_CRATES):
            if win in non_opt:
                chain = " -> ".join(non_opt[win])
                failures.append(f"[sample windowing leak] standalone-headless-png reaches `{win}` via: {chain}")
            elif win in resolved:
                failures.append(
                    f"[sample windowing leak] standalone-headless-png resolved active windowing crate `{win}`"
                )

    if failures:
        print("FAIL: standalone crate isolation check failed:", file=sys.stderr)
        for f in failures:
            print(f"  - {f}", file=sys.stderr)
        return 1

    print(
        f"OK: verified strict ADR-1 isolation across {len(LAYER_0_3_STANDALONE_CRATES)} Layer 0-3 standalone crates "
        f"and {len(STANDALONE_SAMPLES)} standalone samples via `cargo metadata`."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
