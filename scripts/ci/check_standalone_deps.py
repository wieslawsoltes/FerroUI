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
    cmd = ["cargo", "tree", "-e", "normal,build", "--prefix", "none", "--format", "{p}"] + args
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

    # 4. Standalone Phase 0-3 contract, GPU, rendering, and text crates => ZERO ferroui-base,
    #    ferroui-controls, or ferroui-dialogs in normal or build dependencies with default features.
    standalone_crates = [
        ("ferroui-platform-core", []),
        ("ferroui-graphics-contracts", []),
        ("ferroui-rendering-contracts", []),
        ("ferroui-accessibility-contracts", []),
        ("ferroui-windowing-contracts", []),
        ("ferroui-opengl", []),
        ("ferroui-metal", []),
        ("ferroui-vulkan", []),
        ("ferroui-dawn", []),
        ("ferroui-render3d", []),
        ("ferroui-harfbuzz", []),
        ("ferroui-skia-core", []),
        ("ferroui-skia-ganesh", []),
        ("ferroui-skia-graphite", []),
        ("ferroui-skia-dawn", []),
        ("ferroui-skia", []),
        ("ferroui-vello", []),
        ("ferroui-vello", ["--features", "hybrid,gpu,media3d"]),
        ("ferroui-quartz", ["--target", "all"]),
        ("ferroui-direct2d", ["--target", "all"]),
        ("ferroui-progpu", []),
        ("ferroui-progpu-rust", []),
        ("ferroui-compositor", []),
        ("ferroui-render", ["--features", "harfbuzz,skia,vello"]),
        ("ferroui-render", ["--features", "harfbuzz,vello-cpu,window"]),
        ("ferroui-window", ["--target", "all"]),
        ("ferroui-window", ["--no-default-features", "--features", "headless,vnc", "--target", "all"]),
        ("ferroui-host-capi", []),
        ("standalone-window-wgpu", []),
        ("standalone-canvas-2d", []),
        ("standalone-headless-png", []),
        ("ferroui-linux-common", []),
        ("ferroui-freedesktop", []),
        ("ferroui-linuxframebuffer", []),
        ("ferroui-linuxframebuffer", ["--features", "vulkan,dawn"]),
        ("ferroui-x11", []),
        ("ferroui-x11", ["--features", "dawn"]),
        ("ferroui-wayland", []),
        ("ferroui-wayland", ["--features", "dawn"]),
        ("ferroui-win32", ["--target", "all"]),
        ("ferroui-win32", ["--no-default-features", "--target", "all"]),
        ("ferroui-win32", ["--features", "angle,dawn,share,text-menu,passkeys,uia-trace,vulkan,graphite-vulkan", "--target", "all"]),
        ("ferroui-native", ["--target", "all"]),
        ("ferroui-native", ["--no-default-features", "--target", "all"]),
        ("ferroui-native", ["--features", "image-fetcher,language-binding,text-editor,chromium-clipboard-map,platform-wheel-delta,alerts,printing,haptics,share,system-pickers,text-menu,autofill,passkeys,platform-menu,trackpad-scroll,dawn", "--target", "all"]),
        ("ferroui-ios", ["--target", "all"]),
        ("ferroui-ios", ["--no-default-features", "--target", "all"]),
        ("ferroui-ios", ["--features", "alerts,autofill,passkeys,share,system-pickers,dawn", "--target", "all"]),
        ("ferroui-headless", ["--target", "all"]),
        ("ferroui-headless", ["--features", "testing,language-binding,vulkan", "--target", "all"]),
        ("ferroui-headless-vnc", ["--target", "all"]),
        ("ferroui-browser", ["--target", "all"]),
        ("ferroui-browser", ["--features", "language-binding,progpu,printing,autofill,passkeys,haptics,share,system-pickers", "--target", "all"]),
        ("ferroui-android", ["--target", "all"]),
        ("ferroui-android", ["--no-default-features", "--target", "all"]),
        ("ferroui-android", ["--features", "alerts,autofill,passkeys,share,system-pickers,vulkan,dawn,language-binding", "--target", "all"]),
        ("ferroui-media", ["--target", "all"]),
    ]
    forbidden_ui = (
        "ferroui-base",
        "ferroui-controls",
        "ferroui-dialogs",
        "ferroui-printing",
        "ferroui-themes-simple",
        "ferroui-themes-fluent",
        "ferroui-themes-winui",
        "ferroui-mcp",
        "ferroui-view",
    )
    platform_crates_no_render = {
        "ferroui-linux-common",
        "ferroui-freedesktop",
        "ferroui-linuxframebuffer",
        "ferroui-x11",
        "ferroui-wayland",
        "ferroui-win32",
        "ferroui-native",
        "ferroui-ios",
        "ferroui-headless",
        "ferroui-headless-vnc",
        "ferroui-browser",
        "ferroui-android",
        "ferroui-window",
        "standalone-window-wgpu",
    }
    for crate, extra_args in standalone_crates:
        deps = cargo_tree_names(["-p", crate] + extra_args)
        forbidden = list(forbidden_ui)
        if crate in platform_crates_no_render:
            forbidden.extend(("ferroui-skia", "ferroui-skia-core", "ferroui-harfbuzz", "ferroui-vello", "ferroui-quartz", "ferroui-direct2d"))
        found = sorted(d for d in forbidden if d in deps)
        if found:
            failures.append(
                f"{crate} ({' '.join(extra_args) or 'default'}) must not depend on {', '.join(found)}"
            )

    if failures:
        print("FAIL: standalone dependency boundary check failed:", file=sys.stderr)
        for f in failures:
            print(f"  - {f}", file=sys.stderr)
        return 1

    print(f"OK: all {3 + len(standalone_crates)} standalone dependency boundary invariants verified.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
