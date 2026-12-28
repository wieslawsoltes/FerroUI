#!/usr/bin/env python3
"""Cross-platform native C ABI build, staging, and binary verification engine
for FerroUI.DotNet.Native.* and FerroUI.SkiaSharp.Native.* NuGet packages.

Reads the single-source-of-truth platform matrix in `bindings/native-platforms.json`
and builds, links, strips, hashes, and verifies native payloads across all 12
supported FerroUI RIDs (Desktop Linux/Windows/macOS x64/arm64, Android arm64/arm/x64,
iOS device/simulator arm64, and Browser WebAssembly) plus slim renderer flavors.

Usage:
    python3 scripts/native_build.py list
    python3 scripts/native_build.py build --rid host --crate both --out <stage>
    python3 scripts/native_build.py build --rid linux-x64 --crate dotnet --flavor headless --out <stage>
    python3 scripts/native_build.py verify --stage <stage> [--require-rids desktop|all|linux-x64,...]
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import platform
import re
import shutil
import struct
import subprocess
import sys
import tomllib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import dotnet_profile  # noqa: E402

REPO_ROOT = Path(__file__).resolve().parent.parent
# The flavors of the library that have Skia, with its texts and its features.
SKIA_FLAVORS = ("full", "standard")
MATRIX_PATH = REPO_ROOT / "bindings" / "native-platforms.json"
NOTICES_DIR = REPO_ROOT / "scripts" / "release" / "capi-notices"


def load_matrix() -> dict:
    return json.loads(MATRIX_PATH.read_text(encoding="utf-8"))


def platform_by_rid(matrix: dict) -> dict[str, dict]:
    return {p["rid"]: p for p in matrix["platforms"]}


def detect_host_rid() -> str:
    sys_name = platform.system().lower()
    mach = platform.machine().lower()
    arch = "arm64" if mach in ("aarch64", "arm64") else "x64"
    if sys_name.startswith("win"):
        return f"win-{arch}"
    if sys_name == "darwin":
        return f"osx-{arch}"
    return f"linux-{arch}"


def detect_host_triple() -> str:
    out = subprocess.run(["rustc", "-vV"], capture_output=True, text=True, check=True).stdout
    m = re.search(r"^host:\s+(\S+)$", out, re.M)
    if not m:
        raise RuntimeError("Could not parse host triple from `rustc -vV`")
    return m.group(1)


def git_commit_sha() -> str:
    try:
        return subprocess.run(
            ["git", "rev-parse", "--short=12", "HEAD"],
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
            check=True,
        ).stdout.strip()
    except Exception:
        return "unknown"


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def profile_dir_name(profile: str) -> str:
    return "debug" if profile == "dev" else profile


def profile_setting(profile: str, key: str, profiles: dict | None = None):
    """A setting of a profile of the workspace, its own or the one of the profile it inherits from; None where only Cargo has one."""
    if profiles is None:
        profiles = tomllib.loads((REPO_ROOT / "Cargo.toml").read_text(encoding="utf-8"))["profile"]
    settings = profiles.get(profile, {})
    if key in settings or "inherits" not in settings:
        return settings.get(key)
    return profile_setting(settings["inherits"], key, profiles)


def cargo_target_dir() -> Path:
    env_dir = os.environ.get("CARGO_TARGET_DIR")
    return Path(env_dir) if env_dir else REPO_ROOT / "target"


def paths_of_this_machine() -> list[tuple[Path, str]]:
    """The folders a compiled crate names in the texts of its panics, and what stands for each: of two that fit, the later."""
    cargo_home = Path(os.environ.get("CARGO_HOME") or Path.home() / ".cargo").absolute()
    return [(Path.home(), "~"), (REPO_ROOT, ""), (cargo_home / "registry" / "src", ""), (cargo_home / "git" / "checkouts", ""),
            (cargo_target_dir().absolute(), "target")]


def without_paths(rust_target: str, env: dict[str, str]) -> list[str]:
    """The options of Cargo with which no crate has a path of this machine in it. A flag for all crates (RUSTFLAGS) has the build script of
    skia-bindings run again, which builds Skia, so rustc gets it from a wrapper (`rustc_without_paths.sh`). Windows starts no script in the place
    of rustc: there the flag is given in CI, where every build is a new one."""
    given = [f"{folder}={name}" for folder, name in paths_of_this_machine()]
    if os.name != "nt":
        env["FERROUI_PATHS"] = "\n".join(given)
        return ["--config", f"build.rustc-wrapper={json.dumps(str(REPO_ROOT / 'scripts' / 'rustc_without_paths.sh'))}"]
    if not env.get("CI"):
        return []
    return ["--config", f"target.{rust_target}.rustflags={json.dumps([f'--remap-path-prefix={one}' for one in given])}"]


def count_paths(data: bytes, folders: list[Path], ending: str = "") -> int:
    """How often a library names one of the folders, or a file there with this ending. The root of a disk is none."""
    names = {str(folder) + os.sep for folder in folders if len(folder.parts) > 1}
    # One in another is found with it.
    outer = [name for name in names if not any(name != other and name.startswith(other) for other in names)]
    return sum(len(re.findall(re.escape(name.encode()) + (rb"[^\0-\x1f]*?" + re.escape(ending.encode()) if ending else b""), data)) for name in outer)


def paths_of_the_build(library: Path, is_static: bool) -> int:
    """How often a built library names a folder of this machine. An archive has the objects of C++ as well, which the build scripts compile and
    rustc does not: only the sources of Rust count there."""
    paths = count_paths(library.read_bytes(), [folder for folder, _ in paths_of_this_machine()], ".rs" if is_static else "")
    if paths:
        print(f"  ! {library.name} names folders of this machine {paths} times, and verify refuses it. A crate compiled before keeps its paths: build in a new target folder.", file=sys.stderr)
    return paths


def dynamic_link_args(plat: dict, lib_stem: str) -> tuple[list[str], list[str]]:
    """Returns (link_args, extra_rustc_args) matching FerroUI's capi_package.py conventions."""
    os_name = plat["os"]
    if os_name == "macos":
        # On macOS, drop local symbols/debug via the linker itself and skip `strip` so the
        # Mach-O string table keeps 8-byte alignment required by modern Apple ld.
        return [f"-Wl,-install_name,@rpath/lib{lib_stem}.dylib", "-Wl,-x", "-Wl,-S"], ["-C", "strip=none"]
    if os_name in ("linux", "android"):
        return [f"-Wl,-soname,lib{lib_stem}.so"], []
    return [], []


# Of functions that are the same but for the addresses they use, each made for a type or a class, the compiler writes a body that is given the addresses and
# short entries that give them, and the linker keeps one of the equal bodies (`-O2`, scripts/dotnet_linker.py). Only there: without a linker that folds, the
# library is larger. An entry has a few instructions of its own, which a function that runs often feels: only for a library built with a recording of what runs,
# where the rest of such a function became faster (docs/binary-size.md, section 4.42).
ONE_BODY = "-enable-global-merge-func -global-merging-min-instrs=30 -global-merging-max-params=6"


def verify_macho_string_table_aligned(path: Path) -> bool | None:
    if shutil.which("otool") is None:
        return None
    out = subprocess.run(["otool", "-l", str(path)], capture_output=True, text=True, check=True).stdout
    offsets = [int(v) for v in re.findall(r"^\s*stroff\s+(\d+)$", out, re.M)]
    return all(off % 8 == 0 for off in offsets)


def sign_in_large_pages(path: Path) -> None:
    """Signs a library for arm64 in pages of 16 kB, the size in which the system maps and checks it there. The linker signs pages of 4 kB for each
    processor: four times the hashes, 32 bytes each. The signature stays one of the linker, which the signature of an application replaces without
    `--force`."""
    subprocess.run(["codesign", "--force", "--sign", "-", "--pagesize", "16384", "--options", "linker-signed", str(path)],
                   stderr=subprocess.DEVNULL, check=True)


NDK_CLANG_TRIPLES = {
    "armv7-linux-androideabi": "armv7a-linux-androideabi",
}


def configure_android_env(plat: dict, env: dict[str, str]) -> dict[str, str]:
    """Configures NDK clang/linker/c++_static env vars mirroring scripts/android/env.sh."""
    ndk = env.get("FERROUI_ANDROID_NDK")
    if not ndk:
        sdk = env.get("ANDROID_HOME") or env.get("ANDROID_SDK_ROOT")
        if sdk:
            candidate = Path(sdk) / "ndk" / "28.2.13676358"
            if candidate.is_dir():
                ndk = str(candidate)
            else:
                ndk_root = Path(sdk) / "ndk"
                if ndk_root.is_dir():
                    versions = sorted(p for p in ndk_root.iterdir() if p.is_dir())
                    if versions:
                        ndk = str(versions[-1])
    if not ndk:
        raise RuntimeError(
            "Android cross-compilation requires ANDROID_HOME (with NDK 28.2.13676358) or FERROUI_ANDROID_NDK."
        )
    host_tag = "darwin-x86_64" if platform.system() == "Darwin" else "linux-x86_64"
    toolchain = Path(ndk) / "toolchains" / "llvm" / "prebuilt" / host_tag / "bin"
    sysroot = Path(ndk) / "toolchains" / "llvm" / "prebuilt" / host_tag / "sysroot"
    api = env.get("FERROUI_ANDROID_API", "26")
    triple = plat["rust_target"]
    clang_triple = NDK_CLANG_TRIPLES.get(triple, triple)
    triple_upper = triple.upper().replace("-", "_")
    triple_under = triple.replace("-", "_")

    out_env = env.copy()
    if plat.get("allow_skia_source_build") and not out_env.get("SKIA_BINARIES_URL"):
        # rust-skia/skia-binaries does not publish prebuilts for this Android ABI; allow source build via NDK
        out_env["ANDROID_NDK"] = ndk
    else:
        # Deliberately unset ANDROID_NDK so skia-bindings uses prebuilt Skia archive instead of building from source
        out_env.pop("ANDROID_NDK", None)
    out_env[f"CARGO_TARGET_{triple_upper}_LINKER"] = str(toolchain / f"{clang_triple}{api}-clang")
    out_env[f"CC_{triple_under}"] = str(toolchain / f"{clang_triple}{api}-clang")
    out_env[f"CXX_{triple_under}"] = str(toolchain / f"{clang_triple}{api}-clang++")
    out_env[f"AR_{triple_under}"] = str(toolchain / "llvm-ar")
    out_env[f"CXXSTDLIB_{triple_under}"] = "c++_static"
    prev_bindgen = out_env.get(f"BINDGEN_EXTRA_CLANG_ARGS_{triple_under}", "")
    out_env[f"BINDGEN_EXTRA_CLANG_ARGS_{triple_under}"] = f"{prev_bindgen} --sysroot={sysroot}".strip()
    out_env["FERROUI_ANDROID_STRIP"] = str(toolchain / "llvm-strip")
    out_env["FERROUI_ANDROID_NM"] = str(toolchain / "llvm-nm")
    return out_env


def build_third_party_notices(crate_key: str, flavor: str) -> str:
    parts = [
        "FerroUI Native Runtime — Third-Party Licenses & Notices",
        "======================================================",
        "",
        "FerroUI is licensed under the MIT License.",
        "Repository: https://github.com/wieslawsoltes/FerroUI",
        "",
    ]
    skia_license = NOTICES_DIR / "skia-LICENSE"
    hb_license = NOTICES_DIR / "harfbuzz-COPYING"
    if crate_key == "skia" or flavor in SKIA_FLAVORS:
        if skia_license.is_file():
            parts.extend(["--- Skia ---", skia_license.read_text(encoding="utf-8").strip(), ""])
    if crate_key == "dotnet" and hb_license.is_file():
        parts.extend(["--- HarfBuzz ---", hb_license.read_text(encoding="utf-8").strip(), ""])
    return "\n".join(parts) + "\n"


def check_skia_features(crate_pkg: str, features: str | None, no_default: bool, target: str | None, expected: list[str]) -> None:
    cmd = ["cargo", "tree", "--locked", "-p", crate_pkg, "-e", "features,normal"]
    if no_default:
        cmd.append("--no-default-features")
    if features:
        cmd += ["--features", features]
    if target:
        cmd += ["--target", target]
    out = subprocess.run(cmd, cwd=REPO_ROOT, capture_output=True, text=True, check=True).stdout
    found = sorted(set(re.findall(r'skia-bindings feature "(gl|ganesh|graphite|metal|vulkan|d3d)"', out)))
    # `gl` implies `ganesh` in skia-bindings; check that every expected feature is present and no unexpected GPU feature snuck in
    expected_set = set(expected)
    if "gl" in expected_set or "vulkan" in expected_set:
        expected_set.add("ganesh")
    if set(found) != expected_set:
        raise RuntimeError(
            f"Skia feature mismatch for {crate_pkg} ({target or 'host'}): expected {sorted(expected_set)}, got {found}. "
            f"Mismatched GPU features would trigger building Skia from source."
        )


def resolve_avalonia_features(matrix: dict, plat: dict, flavor: str) -> tuple[bool, str]:
    flavors = matrix["flavors"]
    if flavor not in flavors:
        raise SystemExit(f"Unknown flavor '{flavor}'. Valid flavors: {', '.join(flavors)}")
    if flavor not in plat["flavors"]:
        raise SystemExit(
            f"Flavor '{flavor}' is not supported on RID '{plat['rid']}'. "
            f"Supported flavors for {plat['rid']}: {', '.join(plat['flavors'])}"
        )
    fdef = flavors[flavor]
    feat = fdef["per_os_features"].get(plat["os_group"])
    if not feat:
        raise SystemExit(f"No feature mapping for flavor '{flavor}' on OS group '{plat['os_group']}'")
    return bool(fdef.get("no_default_features", True)), feat


def inspect_binary_format(path: Path, plat: dict, is_static: bool) -> dict:
    """Validates ELF / PE / Mach-O / ar magic headers and target CPU machine codes using pure Python."""
    data = path.read_bytes()
    if len(data) < 64:
        raise RuntimeError(f"Artifact too small ({len(data)} bytes): {path}")

    if is_static:
        if data[:8] == b"!<arch>\n" or data[:8] == b"!<thin>\n":
            return {"format": "ar", "arch_verified": True}
        # Windows .lib is also an ar archive (`!<arch>\n`)
        raise RuntimeError(f"Expected static archive (`!<arch>\\n`) at {path}, got magic {data[:8]!r}")

    os_name = plat["os"]
    if os_name in ("linux", "android"):
        if data[:4] != b"\x7fELF":
            raise RuntimeError(f"Expected ELF shared object at {path}, got magic {data[:4]!r}")
        ei_class = data[4]
        ei_data = data[5]
        endian = "<" if ei_data == 1 else ">"
        e_type, e_machine = struct.unpack(f"{endian}HH", data[16:20])
        elf_class = 64 if ei_class == 2 else 32
        expected_class = plat.get("elf_class")
        if expected_class is not None and elf_class != expected_class:
            raise RuntimeError(
                f"ELF class mismatch for {plat['rid']} at {path}: expected {expected_class}-bit, got {elf_class}-bit"
            )
        expected_machine = plat.get("elf_machine")
        if expected_machine is not None and e_machine != expected_machine:
            raise RuntimeError(
                f"ELF machine mismatch for {plat['rid']} at {path}: expected {expected_machine}, got {e_machine}"
            )
        if e_type != 3:  # ET_DYN
            raise RuntimeError(f"Expected ET_DYN (3) shared library at {path}, got e_type={e_type}")
        return {"format": "elf", "elf_class": elf_class, "e_machine": e_machine, "arch_verified": True}

    if os_name == "windows":
        if data[:2] != b"MZ":
            raise RuntimeError(f"Expected PE DLL (`MZ`) at {path}, got magic {data[:2]!r}")
        pe_off = struct.unpack("<I", data[0x3C:0x40])[0]
        if pe_off + 24 > len(data) or data[pe_off : pe_off + 4] != b"PE\x00\x00":
            raise RuntimeError(f"Invalid PE header offset {pe_off} in {path}")
        machine = struct.unpack("<H", data[pe_off + 4 : pe_off + 6])[0]
        expected_machine = plat.get("pe_machine")
        if expected_machine is not None and machine != expected_machine:
            raise RuntimeError(
                f"PE machine mismatch for {plat['rid']} at {path}: expected 0x{expected_machine:x}, got 0x{machine:x}"
            )
        return {"format": "pe", "pe_machine": machine, "arch_verified": True}

    if os_name == "macos":
        magic = struct.unpack("<I", data[:4])[0]
        if magic in (0xFEEDFACF, 0xCFFAEDFE):  # 64-bit Mach-O
            endian = "<" if magic == 0xFEEDFACF else ">"
            cputype = struct.unpack(f"{endian}I", data[4:8])[0]
            expected_cpu = plat.get("macho_cputype")
            if expected_cpu is not None and cputype != expected_cpu:
                raise RuntimeError(
                    f"Mach-O cputype mismatch for {plat['rid']} at {path}: expected 0x{expected_cpu:x}, got 0x{cputype:x}"
                )
            return {"format": "macho64", "cputype": cputype, "arch_verified": True}
        if magic in (0xBEBAFECA, 0xCAFEBABE):  # Universal fat Mach-O
            return {"format": "macho-fat", "arch_verified": True}
        raise RuntimeError(f"Expected Mach-O dylib at {path}, got magic 0x{magic:08x}")

    return {"format": "raw", "arch_verified": False}


def verify_exported_symbol(
    path: Path, symbol: str, plat: dict, is_static: bool, env: dict[str, str] | None = None
) -> bool | None:
    if is_static or plat["os"] not in ("linux", "android"):
        return None
    nm_bin = (env or {}).get("FERROUI_ANDROID_NM") if plat["os"] == "android" else None
    nm_bin = nm_bin or shutil.which("nm")
    if nm_bin is None:
        return None
    res = subprocess.run([nm_bin, "-D", "--defined-only", str(path)], capture_output=True, text=True)
    if res.returncode != 0:
        return None
    return bool(re.search(rf"\b{re.escape(symbol)}\b", res.stdout))


def build_one(
    matrix: dict,
    plat: dict,
    crate_key: str,
    flavor: str,
    profile_arg: str,
    out_stage: Path,
    include_static: bool,
    check_skia: bool,
    dry_run: bool,
    recording: Path | None = None,
) -> Path:
    crate_info = matrix["crates"][crate_key]
    cargo_pkg = crate_info["cargo_package"]
    lib_stem = crate_info["lib_stem"]
    profile = plat["profile"] if profile_arg == "auto" else profile_arg
    rust_target = plat["rust_target"]

    effective_flavor = flavor if crate_key == "dotnet" else "full"
    no_default = False
    features: str | None = None
    if crate_key == "dotnet":
        no_default, features = resolve_avalonia_features(matrix, plat, effective_flavor)

    host_triple = detect_host_triple()
    explicit_target = rust_target != host_triple

    if check_skia and (crate_key == "skia" or effective_flavor in SKIA_FLAVORS) and not dry_run:
        check_skia_features(
            cargo_pkg,
            features,
            no_default,
            rust_target if explicit_target else None,
            plat.get("skia_expected_features", []),
        )

    cargo = os.environ.get("CARGO", "cargo")
    primary_is_static = plat["primary_artifact"] == "static"
    crate_type = "staticlib" if primary_is_static else "cdylib"

    cmd = [cargo, "rustc", "--locked", "-p", cargo_pkg, "--manifest-path", str(REPO_ROOT / "Cargo.toml"), "--lib"]
    if profile == "release":
        cmd.append("--release")
    elif profile not in ("dev", "debug"):
        cmd += ["--profile", profile]
    if explicit_target:
        cmd += ["--target", rust_target]
    if no_default:
        cmd.append("--no-default-features")
    if features:
        cmd += ["--features", features]
    # An option of Cargo, not of rustc after the `--`: Cargo optimizes the whole program only when it knows that no rlib is made, which the
    # manifest of the crate names too.
    cmd += ["--crate-type", crate_type]

    link_args, rustc_args = ([], []) if primary_is_static else dynamic_link_args(plat, lib_stem)
    cmd += ["--", *rustc_args]
    for arg in link_args:
        cmd += ["-C", f"link-arg={arg}"]

    env = os.environ.copy()
    cmd[2:2] = without_paths(rust_target, env)
    archive_cmd, archive_features = None, features
    if include_static and not primary_is_static:
        # The archive a program compiled ahead of time is linked with: it enters the classes it uses itself (docs/binary-size.md, 4.43), so its themes
        # and tables do not name all of them, as those of a library that is loaded do.
        archive_cmd = [*cmd[: cmd.index("--crate-type")], "--crate-type", "staticlib"]
        if crate_key == "dotnet" and (linked := matrix["flavors"][effective_flavor].get("linked_features", {}).get(plat["os_group"])):
            archive_cmd[archive_cmd.index("--features") + 1] = archive_features = linked
    if plat["os"] == "android" and not dry_run:
        env = configure_android_env(plat, env)
    if crate_key == "dotnet":
        # Of the generated functions of the C ABI, the library compiles those its sources name.
        env["FERROUI_CAPI_FUNCTIONS"] = str(REPO_ROOT / "bindings" / "dotnet" / "native" / "src")
    if crate_key == "dotnet" and not primary_is_static and plat["os"] in ("macos", "linux", "android", "windows"):
        # The library exports what the C# of the packages calls; the linker drops what nobody reaches.
        platform_linker = env.get(f"CARGO_TARGET_{rust_target.upper().replace('-', '_')}_LINKER")
        if platform_linker:
            env["FERROUI_LINKER"] = platform_linker
        # rustc starts a batch file on Windows, but no Python file.
        env["FERROUI_PYTHON"] = sys.executable
        if profile_setting(profile, "lto"):
            env["FERROUI_WHOLE_PROGRAM"] = "1"
        cmd += ["-C", f"linker={REPO_ROOT / 'scripts' / ('dotnet_linker.bat' if os.name == 'nt' else 'dotnet_linker.py')}"]
        if recording:
            env["RUSTC_WORKSPACE_WRAPPER"] = "" if dry_run else str(dotnet_profile.use(recording.resolve()))
            if plat["os"] == "macos":
                cmd += ["-C", f"llvm-args={ONE_BODY}"]

    print(f"[native_build] {crate_key} ({effective_flavor}) -> {plat['rid']} [{rust_target}] profile={profile}")
    print("  + " + " ".join(cmd), flush=True)
    if archive_cmd:
        print("  + " + " ".join(archive_cmd), flush=True)

    stage_dir = out_stage / crate_key / effective_flavor / plat["rid"]
    if dry_run:
        return stage_dir

    subprocess.run(cmd, cwd=REPO_ROOT, env=env, check=True)
    if archive_cmd:
        subprocess.run(archive_cmd, cwd=REPO_ROOT, env=env, check=True)

    tdir = cargo_target_dir()
    out_dir = (tdir / rust_target / profile_dir_name(profile)) if explicit_target else (tdir / profile_dir_name(profile))

    if stage_dir.exists():
        shutil.rmtree(stage_dir)
    stage_dir.mkdir(parents=True, exist_ok=True)

    staged_files: list[dict] = []

    if not primary_is_static:
        shared_name = f"{plat['shared_prefix']}{lib_stem}{plat['shared_ext']}"
        src_shared = out_dir / shared_name
        if not src_shared.is_file():
            raise RuntimeError(f"Expected built shared library missing: {src_shared}")
        dst_shared = stage_dir / shared_name
        shutil.copy2(src_shared, dst_shared)

        # Strip Linux / Android shared objects (macOS is stripped by the linker; Windows has no strip)
        if profile not in ("dev", "debug"):
            if plat["os"] == "linux" and shutil.which("strip"):
                subprocess.run(["strip", "--strip-unneeded", str(dst_shared)], check=False)
            elif plat["os"] == "android":
                strip_bin = env.get("FERROUI_ANDROID_STRIP") or shutil.which("llvm-strip")
                if strip_bin:
                    subprocess.run([strip_bin, "--strip-unneeded", str(dst_shared)], check=False)
            elif plat["os"] == "macos":
                aligned = verify_macho_string_table_aligned(dst_shared)
                if aligned is False:
                    raise RuntimeError(f"Mach-O string table is not 8-byte aligned: {dst_shared}")
                if plat["arch"] == "arm64" and shutil.which("codesign"):
                    sign_in_large_pages(dst_shared)

        fmt_info = inspect_binary_format(dst_shared, plat, is_static=False)
        sym_ok = verify_exported_symbol(dst_shared, crate_info["abi_symbol"], plat, is_static=False, env=env)
        if sym_ok is False:
            raise RuntimeError(f"Required C ABI symbol '{crate_info['abi_symbol']}' not exported by {dst_shared}")

        digest = sha256_file(dst_shared)
        (stage_dir / f"{shared_name}.sha256").write_text(f"{digest}  {shared_name}\n", encoding="utf-8")
        staged_files.append(
            {
                "name": shared_name,
                "role": "shared",
                "size_bytes": dst_shared.stat().st_size,
                "sha256": digest,
                "format": fmt_info,
                "abi_symbol_verified": sym_ok,
                "paths_of_the_build": paths_of_the_build(dst_shared, is_static=False),
            }
        )

        # Windows import lib (optional companion for native C/C++ consumers)
        if plat.get("import_ext"):
            imp_name = f"{plat['shared_prefix']}{lib_stem}{plat['import_ext']}"
            src_imp = out_dir / imp_name
            if src_imp.is_file():
                dst_imp = stage_dir / imp_name
                shutil.copy2(src_imp, dst_imp)
                imp_digest = sha256_file(dst_imp)
                staged_files.append(
                    {
                        "name": imp_name,
                        "role": "import",
                        "size_bytes": dst_imp.stat().st_size,
                        "sha256": imp_digest,
                    }
                )

    if primary_is_static or include_static:
        static_name = f"{plat['static_prefix']}{lib_stem}{plat['static_ext']}"
        src_static = out_dir / static_name
        if not src_static.is_file():
            raise RuntimeError(f"Expected built static library missing: {src_static}")
        dst_static = stage_dir / static_name
        shutil.copy2(src_static, dst_static)
        fmt_info = inspect_binary_format(dst_static, plat, is_static=True)
        digest = sha256_file(dst_static)
        (stage_dir / f"{static_name}.sha256").write_text(f"{digest}  {static_name}\n", encoding="utf-8")
        staged_files.append(
            {
                "name": static_name,
                "role": "static",
                "size_bytes": dst_static.stat().st_size,
                "sha256": digest,
                "format": fmt_info,
                "features": archive_features or "default",
                "paths_of_the_build": paths_of_the_build(dst_static, is_static=True),
            }
        )

    notices_path = stage_dir / "THIRD-PARTY-NOTICES.txt"
    notices_path.write_text(build_third_party_notices(crate_key, effective_flavor), encoding="utf-8")

    manifest = {
        "schema_version": 1,
        "crate": crate_key,
        "cargo_package": cargo_pkg,
        "lib_stem": lib_stem,
        "flavor": effective_flavor,
        "rid": plat["rid"],
        "rust_target": rust_target,
        "os_group": plat["os_group"],
        "os": plat["os"],
        "arch": plat["arch"],
        "profile": profile,
        "features": features or "default",
        "abi_symbol": crate_info["abi_symbol"],
        "abi_version": crate_info["abi_version"],
        "git_commit": git_commit_sha(),
        "primary_artifact": plat["primary_artifact"],
        "files": staged_files,
    }
    (stage_dir / "ferroui-native-manifest.json").write_text(
        json.dumps(manifest, indent=2) + "\n", encoding="utf-8"
    )
    print(
        f"  -> Staged {stage_dir} ("
        + ", ".join(f"{f['name']}={f['size_bytes'] / (1024 * 1024):.2f} MB" for f in staged_files)
        + ")"
    )
    return stage_dir


def verify_stage(matrix: dict, stage_root: Path, require_rids_spec: str | None, crate_filter: str) -> dict:
    plats = platform_by_rid(matrix)
    crates = ["dotnet", "skia"] if crate_filter == "both" else [crate_filter]

    required_rids: list[str] = []
    if require_rids_spec:
        if require_rids_spec == "all":
            required_rids = [p["rid"] for p in matrix["platforms"]]
        elif require_rids_spec == "desktop":
            required_rids = [p["rid"] for p in matrix["platforms"] if p["desktop"]]
        else:
            required_rids = [r.strip() for r in require_rids_spec.split(",") if r.strip()]
            for r in required_rids:
                if r not in plats:
                    raise SystemExit(f"Unknown required RID: {r}")

    found_summary: dict[str, dict[str, list[str]]] = {}
    errors: list[str] = []

    for ck in crates:
        found_summary[ck] = {}
        crate_dir = stage_root / ck
        if not crate_dir.is_dir():
            if required_rids:
                errors.append(f"Missing crate stage directory: {crate_dir}")
            continue
        for flavor_dir in sorted(p for p in crate_dir.iterdir() if p.is_dir()):
            flavor = flavor_dir.name
            found_summary[ck][flavor] = []
            for rid_dir in sorted(p for p in flavor_dir.iterdir() if p.is_dir()):
                rid = rid_dir.name
                if rid not in plats:
                    errors.append(f"Unknown RID directory in stage: {rid_dir}")
                    continue
                manifest_path = rid_dir / "ferroui-native-manifest.json"
                if not manifest_path.is_file():
                    errors.append(f"Missing manifest: {manifest_path}")
                    continue
                m = json.loads(manifest_path.read_text(encoding="utf-8"))
                if m.get("rid") != rid or m.get("crate") != ck or m.get("flavor") != flavor:
                    errors.append(f"Manifest metadata mismatch in {manifest_path}")
                    continue
                plat = plats[rid]
                if not m.get("files"):
                    errors.append(f"Manifest lists 0 files: {manifest_path}")
                    continue
                for fentry in m["files"]:
                    fpath = rid_dir / fentry["name"]
                    if not fpath.is_file():
                        errors.append(f"Staged binary missing: {fpath}")
                        continue
                    actual_sha = sha256_file(fpath)
                    if actual_sha != fentry["sha256"]:
                        errors.append(f"SHA-256 mismatch for {fpath}: expected {fentry['sha256']}, got {actual_sha}")
                    if paths := fentry.get("paths_of_the_build"):
                        errors.append(f"{fpath} names folders of the machine it was built on {paths} times: build it in a new target folder")
                    if fentry["role"] in ("shared", "static"):
                        try:
                            inspect_binary_format(fpath, plat, is_static=(fentry["role"] == "static"))
                        except Exception as ex:
                            errors.append(str(ex))
                found_summary[ck][flavor].append(rid)

        for req in required_rids:
            if req not in found_summary[ck].get("full", []):
                errors.append(f"Required RID '{req}' missing from staged '{ck}/full'")

    if errors:
        for e in errors:
            print(f"[ERROR] {e}", file=sys.stderr)
        raise SystemExit(1)

    print(f"[native_build] Verified stage {stage_root}: {json.dumps(found_summary)}")
    return found_summary


def cmd_list(matrix: dict) -> None:
    print("Supported FerroUI Native Platforms (bindings/native-platforms.json):")
    print(f"{'RID':18s} {'Rust Target':28s} {'OS Group':9s} {'Artifact':8s} {'Runner':16s} {'Flavors'}")
    print("-" * 105)
    for p in matrix["platforms"]:
        print(
            f"{p['rid']:18s} {p['rust_target']:28s} {p['os_group']:9s} "
            f"{p['primary_artifact']:8s} {p['runner']:16s} {','.join(p['flavors'])}"
        )


def main() -> None:
    ap = argparse.ArgumentParser(description="FerroUI multi-platform native C ABI build & verification engine")
    sub = ap.add_subparsers(dest="cmd", required=True)

    sub.add_parser("list", help="List all supported platforms, Rust targets, and flavors")

    b = sub.add_parser("build", help="Build and stage native binary(ies) for a RID")
    b.add_argument("--rid", default="host", help="Target RID (or 'host' to auto-detect)")
    b.add_argument("--crate", choices=["dotnet", "skia", "both"], default="both")
    b.add_argument("--flavor", default="full", help="Native flavor of FerroUI.DotNet (full, standard, vello, headless, direct2d, quartz, progpu)")
    b.add_argument("--profile", default="auto", help="Cargo profile ('auto': the one of bindings/native-platforms.json; 'dist-unwind', 'release-unwind', 'browser-unwind', 'debug')")
    b.add_argument("--out", default=str(REPO_ROOT / "bindings" / "dotnet" / "artifacts" / "native-stage"))
    b.add_argument("--include-static", action="store_true", help="Also build & stage static archive (.a/.lib) for NativeAOT")
    b.add_argument("--check-skia-features", action="store_true", help="Assert cargo tree Skia features match prebuilt Skia archives")
    b.add_argument("--recording", type=Path, help="Folder with a recording of what the library of FerroUI.DotNet runs (scripts/dotnet_profile.py merge): what ran is made for speed, the rest for size. Making one needs the llvm-profdata of the compiler: the component llvm-tools of its toolchain")
    b.add_argument("--dry-run", action="store_true", help="Print build commands without executing cargo")

    v = sub.add_parser("verify", help="Verify staged native binaries, checksums, and binary headers")
    v.add_argument("--stage", required=True, help="Native stage directory")
    v.add_argument("--require-rids", default=None, help="'desktop', 'all', or comma-separated RID list")
    v.add_argument("--crate", choices=["dotnet", "skia", "both"], default="both")

    args = ap.parse_args()
    matrix = load_matrix()

    if args.cmd == "list":
        cmd_list(matrix)
        return

    if args.cmd == "build":
        plats = platform_by_rid(matrix)
        rid = detect_host_rid() if args.rid == "host" else args.rid
        if rid not in plats:
            raise SystemExit(f"Unknown RID '{rid}'. Supported: {', '.join(plats)}")
        plat = plats[rid]
        out_stage = Path(args.out).resolve()
        crates = ["dotnet", "skia"] if args.crate == "both" else [args.crate]
        for ck in crates:
            build_one(
                matrix=matrix,
                plat=plat,
                crate_key=ck,
                flavor=args.flavor,
                profile_arg=args.profile,
                out_stage=out_stage,
                include_static=args.include_static,
                check_skia=args.check_skia_features,
                dry_run=args.dry_run,
                recording=args.recording,
            )
        return

    if args.cmd == "verify":
        verify_stage(matrix, Path(args.stage).resolve(), args.require_rids, args.crate)
        return


if __name__ == "__main__":
    main()
