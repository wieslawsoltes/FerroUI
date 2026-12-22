#!/usr/bin/env python3
"""Sync Skia m153 native Dawn externals and verify `skdawn_wgpu*` symbol isolation.

`rust-skia/skia` m153-0.101.2 trims Dawn and its transitive repositories out of
`DEPS`. This helper restores the exact Skia `chrome/m153` pinned revisions under
`<skia-dir>/third_party/externals/` so native Graphite/Dawn builds can run
hermetically across Windows, macOS, iOS, Linux, and Android.

Usage:
    sync_dawn_deps.py --list [--json]
    sync_dawn_deps.py --skia-dir <path> [--with-swiftshader] [--with-glslang] [--dry-run]
    sync_dawn_deps.py --verify-symbols <libdawn_combined.a|dawn_combined.lib>

Only the Python 3 standard library, `git`, and (`--verify-symbols` only)
`llvm-nm` or `nm`.
"""

from __future__ import annotations

import argparse
import dataclasses
import json
import os
import re
import shutil
import subprocess
import sys
from typing import Iterable


@dataclasses.dataclass(frozen=True)
class DawnDep:
    name: str
    url: str
    revision: str
    optional: bool = False
    purpose: str = ""


DAWN_REVISION = "f91da75afe31d4d6f47a6da307e1fbabd1b1691a"

REQUIRED_DEPS: tuple[DawnDep, ...] = (
    DawnDep(
        name="dawn",
        url="https://dawn.googlesource.com/dawn.git",
        revision=DAWN_REVISION,
        purpose="Google Dawn WebGPU runtime and Tint WGSL compiler",
    ),
    DawnDep(
        name="abseil-cpp",
        url="https://chromium.googlesource.com/chromium/src/third_party/abseil-cpp",
        revision="dd67f5ca84f65ebb88ac0ea0fe2c1d58663e519f",
        purpose="Abseil C++ library required by Dawn and Tint",
    ),
    DawnDep(
        name="jinja2",
        url="https://chromium.googlesource.com/chromium/src/third_party/jinja2",
        revision="c3027d884967773057bf74b957e3fea87e5df4d7",
        purpose="Template engine for Dawn C/C++ code generation",
    ),
    DawnDep(
        name="markupsafe",
        url="https://chromium.googlesource.com/chromium/src/third_party/markupsafe",
        revision="4256084ae14175d38a3ff7d739dca83ae49ccec6",
        purpose="Jinja2 dependency for Dawn code generation",
    ),
    DawnDep(
        name="webgpu-headers",
        url="https://chromium.googlesource.com/external/github.com/webgpu-native/webgpu-headers",
        revision="706853a9da45b8e89b7ea005aa267294d115f8ce",
        purpose="Upstream WebGPU header templates",
    ),
    DawnDep(
        name="spirv-headers",
        url="https://skia.googlesource.com/external/github.com/KhronosGroup/SPIRV-Headers.git",
        revision="0d25db97cb9b8f725e4c95e4553001710e7fc39d",
        purpose="SPIR-V grammar and headers for Tint",
    ),
    DawnDep(
        name="spirv-tools",
        url="https://skia.googlesource.com/external/github.com/KhronosGroup/SPIRV-Tools.git",
        revision="e39e5c5838bc4b4162c349f2a2e5f163efe5432f",
        purpose="SPIR-V optimization/validation tools for Tint",
    ),
    DawnDep(
        name="vulkan-headers",
        url="https://chromium.googlesource.com/external/github.com/KhronosGroup/Vulkan-Headers",
        revision="0b7f383797fa7be53ae28213e001ae60668ee511",
        purpose="Vulkan C headers for Dawn Vulkan backend",
    ),
    DawnDep(
        name="vulkan-utility-libraries",
        url="https://chromium.googlesource.com/external/github.com/KhronosGroup/Vulkan-Utility-Libraries",
        revision="245b48c522b5375c0acd5377d52bef5e4917f31e",
        purpose="Vulkan utility headers for Dawn Vulkan backend",
    ),
    DawnDep(
        name="egl-registry",
        url="https://skia.googlesource.com/external/github.com/KhronosGroup/EGL-Registry",
        revision="b055c9b483e70ecd57b3cf7204db21f5a06f9ffe",
        purpose="EGL headers for Dawn OpenGLES backend",
    ),
    DawnDep(
        name="opengl-registry",
        url="https://skia.googlesource.com/external/github.com/KhronosGroup/OpenGL-Registry",
        revision="14b80ebeab022b2c78f84a573f01028c96075553",
        purpose="OpenGL/GLES headers for Dawn GL backends",
    ),
)

OPTIONAL_DEPS: dict[str, DawnDep] = {
    "glslang": DawnDep(
        name="glslang",
        url="https://chromium.googlesource.com/external/github.com/KhronosGroup/glslang",
        revision="1d47ffa8ac4374a19b302021e216a20f22a3de92",
        optional=True,
        purpose="Opt-in GLSL validator (unneeded when TINT_BUILD_GLSL_VALIDATOR=OFF)",
    ),
    "swiftshader": DawnDep(
        name="swiftshader",
        url="https://swiftshader.googlesource.com/SwiftShader",
        revision="6b8d31709ad185dbd64e80865e830a9dbe8e7559",
        optional=True,
        purpose="Opt-in software Vulkan ICD (unneeded when DAWN_ENABLE_SWIFTSHADER=OFF)",
    ),
}

UNPREFIXED_WGPU_SYMBOL_RE = re.compile(r"(?:^|\s)[TD]\s+_?(wgpu[A-Z][A-Za-z0-9_]*)\s*$")
PREFIXED_WGPU_SYMBOL_RE = re.compile(r"(?:^|\s)[TD]\s+_?(skdawn_wgpu[A-Z][A-Za-z0-9_]*)\s*$")


def selected_deps(with_glslang: bool, with_swiftshader: bool) -> list[DawnDep]:
    deps = list(REQUIRED_DEPS)
    if with_glslang:
        deps.append(OPTIONAL_DEPS["glslang"])
    if with_swiftshader:
        deps.append(OPTIONAL_DEPS["swiftshader"])
    return deps


def print_deps(deps: Iterable[DawnDep], as_json: bool) -> int:
    all_deps = list(REQUIRED_DEPS) + list(OPTIONAL_DEPS.values())
    if as_json:
        payload = [dataclasses.asdict(d) for d in all_deps]
        print(json.dumps(payload, indent=2))
        return 0

    print("Skia m153 Dawn external dependencies (third_party/externals/<name>):")
    for dep in REQUIRED_DEPS:
        print(f"  [required] {dep.name:<26} {dep.revision}  {dep.url}")
    for dep in OPTIONAL_DEPS.values():
        print(f"  [opt-in]   {dep.name:<26} {dep.revision}  {dep.url}")
    return 0


def run_git(args: list[str], cwd: str | None = None, check: bool = True) -> subprocess.CompletedProcess:
    return subprocess.run(
        ["git", *args],
        cwd=cwd,
        check=check,
        text=True,
        capture_output=False,
    )


def git_head(repo_dir: str) -> str | None:
    if not os.path.isdir(os.path.join(repo_dir, ".git")):
        return None
    proc = subprocess.run(
        ["git", "rev-parse", "HEAD"],
        cwd=repo_dir,
        text=True,
        capture_output=True,
    )
    if proc.returncode != 0:
        return None
    return proc.stdout.strip()


def sync_single_dep(externals_dir: str, dep: DawnDep, dry_run: bool) -> None:
    dest = os.path.join(externals_dir, dep.name)
    current = git_head(dest)
    if current == dep.revision:
        print(f"  [up-to-date] {dep.name} @ {dep.revision[:12]}")
        return

    print(f"  [sync]       {dep.name} @ {dep.revision[:12]} <- {dep.url}")
    if dry_run:
        return

    os.makedirs(externals_dir, exist_ok=True)
    if not os.path.isdir(os.path.join(dest, ".git")):
        if os.path.exists(dest):
            shutil.rmtree(dest)
        os.makedirs(dest, exist_ok=True)
        run_git(["init", "-q"], cwd=dest)
        run_git(["remote", "add", "origin", dep.url], cwd=dest)
    else:
        run_git(["remote", "set-url", "origin", dep.url], cwd=dest)

    shallow = run_git(["fetch", "--depth=1", "origin", dep.revision], cwd=dest, check=False)
    if shallow.returncode != 0:
        run_git(["fetch", "origin"], cwd=dest)
    run_git(["checkout", "--detach", "--force", dep.revision], cwd=dest)


def sync_deps(skia_dir: str, with_glslang: bool, with_swiftshader: bool, dry_run: bool) -> int:
    skia_dir = os.path.abspath(skia_dir)
    if not os.path.isdir(skia_dir):
        print(f"error: Skia directory does not exist: {skia_dir}", file=sys.stderr)
        return 1

    externals_dir = os.path.join(skia_dir, "third_party", "externals")
    deps = selected_deps(with_glslang=with_glslang, with_swiftshader=with_swiftshader)
    print(f"Syncing {len(deps)} Dawn dependencies into {externals_dir}:")
    for dep in deps:
        sync_single_dep(externals_dir, dep, dry_run=dry_run)
    print("Done.")
    return 0


def find_nm_tool() -> list[str] | None:
    llvm_nm = shutil.which("llvm-nm")
    if llvm_nm:
        return [llvm_nm, "--defined-only", "--extern-only"]
    nm = shutil.which("nm")
    if nm:
        return [nm, "-g", "--defined-only"]
    return None


def verify_symbols(archive_path: str) -> int:
    if not os.path.isfile(archive_path):
        print(f"error: archive not found: {archive_path}", file=sys.stderr)
        return 1

    nm_cmd = find_nm_tool()
    if nm_cmd is None:
        print("error: neither `llvm-nm` nor `nm` found in PATH", file=sys.stderr)
        return 1

    proc = subprocess.run(
        [*nm_cmd, archive_path],
        text=True,
        capture_output=True,
    )
    if proc.returncode != 0:
        print(proc.stderr, file=sys.stderr)
        return proc.returncode

    leaked: set[str] = set()
    isolated: set[str] = set()
    for line in proc.stdout.splitlines():
        m_leak = UNPREFIXED_WGPU_SYMBOL_RE.search(line)
        if m_leak:
            leaked.add(m_leak.group(1))
        m_iso = PREFIXED_WGPU_SYMBOL_RE.search(line)
        if m_iso:
            isolated.add(m_iso.group(1))

    if leaked:
        print(
            f"error: {len(leaked)} unprefixed global wgpu* symbol(s) leaked in {archive_path}:",
            file=sys.stderr,
        )
        for sym in sorted(leaked)[:40]:
            print(f"  {sym}", file=sys.stderr)
        if len(leaked) > 40:
            print(f"  ... and {len(leaked) - 40} more", file=sys.stderr)
        return 1

    print(
        f"ok: 0 unprefixed global wgpu* symbols in {archive_path} "
        f"({len(isolated)} isolated skdawn_wgpu* symbols found)"
    )
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Sync Skia m153 Dawn dependencies and verify wgpu* symbol isolation."
    )
    parser.add_argument(
        "--list",
        action="store_true",
        help="List pinned Dawn and transitive external dependencies.",
    )
    parser.add_argument(
        "--json",
        action="store_true",
        help="Format --list output as JSON.",
    )
    parser.add_argument(
        "--skia-dir",
        help="Path to the Skia m153 source tree to populate third_party/externals/.",
    )
    parser.add_argument(
        "--with-glslang",
        action="store_true",
        help="Also clone opt-in glslang (only needed if TINT_BUILD_GLSL_VALIDATOR=ON).",
    )
    parser.add_argument(
        "--with-swiftshader",
        action="store_true",
        help="Also clone opt-in SwiftShader (~400 MB; unneeded when DAWN_ENABLE_SWIFTSHADER=OFF).",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Print what would be synced without cloning or modifying directories.",
    )
    parser.add_argument(
        "--verify-symbols",
        metavar="ARCHIVE",
        help="Inspect a built libdawn_combined archive and fail if any unprefixed wgpu* symbol is exported.",
    )
    return parser


def main(argv: list[str]) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)

    if args.list:
        return print_deps(
            selected_deps(args.with_glslang, args.with_swiftshader),
            as_json=args.json,
        )
    if args.verify_symbols:
        return verify_symbols(args.verify_symbols)
    if args.skia_dir:
        return sync_deps(
            skia_dir=args.skia_dir,
            with_glslang=args.with_glslang,
            with_swiftshader=args.with_swiftshader,
            dry_run=args.dry_run,
        )

    parser.print_help()
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
