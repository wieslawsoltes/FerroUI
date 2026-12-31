#!/usr/bin/env python3
"""Build, optimize, size-strip, and package `ferroui-host-capi` for all target RIDs.

Features:
- Forces a single `--crate-type` (`cdylib` on desktop/Android, `staticlib` on iOS/WASM) via
  `cargo rustc` so Cargo does NOT silently disable LTO when `Cargo.toml` declares multiple crate types.
- Generates exact `ferro_host_*` export-narrowing lists (Apple `-exported_symbols_list`, ELF
  `--version-script`, MSVC `.def`) to dead-strip all internal Rust/wgpu/Skia symbols.
- Uses `dist` (fat LTO, `codegen-units=1`, `panic=abort`, linker-stripped) for native targets and
  `browser` (`opt-level=z` + hot-path `opt-level=3`/`s`, `thin` LTO) for `browser-wasm`.
- Runs `wasm-opt -Oz` and Brotli Q11 (`brotli -q 11`) when available to report compressed transfer size.
- Writes `manifest.json` with exact SHA-256 digests and raw/gzip/brotli sizes for release verification.
"""

from __future__ import annotations

import argparse
import gzip
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
HEADER_PATH = ROOT / "src" / "FerroUI.Host.CApi" / "include" / "ferroui_host.h"
LIB_RS_PATH = ROOT / "src" / "FerroUI.Host.CApi" / "src" / "lib.rs"

RID_CONFIG: dict[str, dict[str, object]] = {
    "osx-arm64": {
        "target": "aarch64-apple-darwin",
        "crate_type": "cdylib",
        "profile": "dist",
        "output_name": "libferroui_host_capi.dylib",
        "artifact_path": "runtimes/osx-arm64/native/libferroui_host_capi.dylib",
        "lean_features": ["macos", "headless", "vello-cpu", "vello-hybrid", "harfbuzz"],
        "full_features": ["macos", "headless", "vello-cpu", "vello-hybrid", "vello-gpu", "skia", "skia-graphite", "quartz", "progpu", "progpu-rust", "harfbuzz"],
    },
    "osx-x64": {
        "target": "x86_64-apple-darwin",
        "crate_type": "cdylib",
        "profile": "dist",
        "output_name": "libferroui_host_capi.dylib",
        "artifact_path": "runtimes/osx-x64/native/libferroui_host_capi.dylib",
        "lean_features": ["macos", "headless", "vello-cpu", "vello-hybrid", "harfbuzz"],
        "full_features": ["macos", "headless", "vello-cpu", "vello-hybrid", "vello-gpu", "skia", "skia-graphite", "quartz", "progpu", "progpu-rust", "harfbuzz"],
    },
    "win-x64": {
        "target": "x86_64-pc-windows-msvc",
        "crate_type": "cdylib",
        "profile": "dist",
        "output_name": "ferroui_host_capi.dll",
        "artifact_path": "runtimes/win-x64/native/ferroui_host_capi.dll",
        "lean_features": ["win32", "headless", "vello-cpu", "direct2d", "harfbuzz"],
        "full_features": ["win32", "win32-vulkan", "headless", "vello-cpu", "vello-hybrid", "vello-gpu", "skia", "skia-graphite-vulkan", "direct2d", "progpu", "progpu-rust", "harfbuzz"],
    },
    "win-arm64": {
        "target": "aarch64-pc-windows-msvc",
        "crate_type": "cdylib",
        "profile": "dist",
        "output_name": "ferroui_host_capi.dll",
        "artifact_path": "runtimes/win-arm64/native/ferroui_host_capi.dll",
        "lean_features": ["win32", "headless", "vello-cpu", "direct2d", "harfbuzz"],
        "full_features": ["win32", "win32-vulkan", "headless", "vello-cpu", "vello-hybrid", "vello-gpu", "skia", "skia-graphite-vulkan", "direct2d", "progpu", "progpu-rust", "harfbuzz"],
    },
    "linux-x64": {
        "target": "x86_64-unknown-linux-gnu",
        "crate_type": "cdylib",
        "profile": "dist",
        "output_name": "libferroui_host_capi.so",
        "artifact_path": "runtimes/linux-x64/native/libferroui_host_capi.so",
        "lean_features": ["x11", "wayland", "headless", "vello-cpu", "vello-hybrid", "harfbuzz"],
        "full_features": ["x11", "x11-vulkan", "wayland", "wayland-vulkan", "headless", "vello-cpu", "vello-hybrid", "vello-gpu", "skia", "skia-graphite-vulkan", "progpu", "progpu-rust", "harfbuzz"],
    },
    "linux-arm64": {
        "target": "aarch64-unknown-linux-gnu",
        "crate_type": "cdylib",
        "profile": "dist",
        "output_name": "libferroui_host_capi.so",
        "artifact_path": "runtimes/linux-arm64/native/libferroui_host_capi.so",
        "lean_features": ["x11", "wayland", "headless", "vello-cpu", "vello-hybrid", "harfbuzz"],
        "full_features": ["x11", "x11-vulkan", "wayland", "wayland-vulkan", "headless", "vello-cpu", "vello-hybrid", "vello-gpu", "skia", "skia-graphite-vulkan", "progpu", "progpu-rust", "harfbuzz"],
    },
    "android-arm64": {
        "target": "aarch64-linux-android",
        "crate_type": "cdylib",
        "profile": "dist",
        "output_name": "libferroui_host_capi.so",
        "artifact_path": "runtimes/android-arm64/native/libferroui_host_capi.so",
        "android_abi": "arm64-v8a",
        "lean_features": ["headless", "vello-cpu", "vello-hybrid"],
        "full_features": ["headless", "vello-cpu", "vello-hybrid", "vello-gpu", "progpu-rust", "harfbuzz"],
    },
    "android-x64": {
        "target": "x86_64-linux-android",
        "crate_type": "cdylib",
        "profile": "dist",
        "output_name": "libferroui_host_capi.so",
        "artifact_path": "runtimes/android-x64/native/libferroui_host_capi.so",
        "android_abi": "x86_64",
        "lean_features": ["headless", "vello-cpu", "vello-hybrid"],
        "full_features": ["headless", "vello-cpu", "vello-hybrid", "vello-gpu", "progpu-rust", "harfbuzz"],
    },
    "ios-arm64": {
        "target": "aarch64-apple-ios",
        "crate_type": "staticlib",
        "profile": "dist",
        "output_name": "libferroui_host_capi.a",
        "artifact_path": "runtimes/ios-arm64/native/libferroui_host_capi.a",
        "lean_features": ["headless", "vello-cpu", "vello-hybrid"],
        "full_features": ["headless", "vello-cpu", "vello-hybrid", "quartz", "harfbuzz"],
    },
    "iossimulator-arm64": {
        "target": "aarch64-apple-ios-sim",
        "crate_type": "staticlib",
        "profile": "dist",
        "output_name": "libferroui_host_capi.a",
        "artifact_path": "runtimes/iossimulator-arm64/native/libferroui_host_capi.a",
        "lean_features": ["headless", "vello-cpu", "vello-hybrid"],
        "full_features": ["headless", "vello-cpu", "vello-hybrid", "quartz", "harfbuzz"],
    },
    "browser-wasm": {
        "target": "wasm32-unknown-emscripten",
        "crate_type": "staticlib",
        "profile": "browser",
        "output_name": "libferroui_host_capi.a",
        "artifact_path": "buildTransitive/browser-wasm/libferroui_host_capi.a",
        "lean_features": ["headless", "progpu", "vello-cpu"],
        "full_features": ["headless", "progpu", "vello-cpu"],
    },
}


def discover_exported_symbols() -> list[str]:
    text = LIB_RS_PATH.read_text(encoding="utf-8")
    syms = sorted(set(re.findall(r"pub\s+(?:unsafe\s+)?extern\s+\"C\"\s+fn\s+(ferro_host_[a-z0-9_]+)\s*\(", text)))
    if "ferro_host_get_api" not in syms:
        raise RuntimeError(f"Failed to discover ferro_host_* exports in {LIB_RS_PATH}")
    return syms


def write_export_files(work_dir: Path, syms: list[str]) -> dict[str, Path]:
    work_dir.mkdir(parents=True, exist_ok=True)
    apple_path = work_dir / "ferroui_host_capi.apple.exp"
    apple_path.write_text("\n".join(f"_{s}" for s in syms) + "\n", encoding="utf-8")

    elf_path = work_dir / "ferroui_host_capi.elf.ver"
    elf_lines = ["FERROUI_HOST_1.0 {", "  global:"]
    elf_lines.extend(f"    {s};" for s in syms)
    elf_lines.extend(["  local:", "    *;", "};"])
    elf_path.write_text("\n".join(elf_lines) + "\n", encoding="utf-8")

    def_path = work_dir / "ferroui_host_capi.msvc.def"
    def_lines = ["LIBRARY ferroui_host_capi", "EXPORTS"]
    def_lines.extend(f"    {s}" for s in syms)
    def_path.write_text("\n".join(def_lines) + "\n", encoding="utf-8")
    return {"apple": apple_path, "elf": elf_path, "msvc": def_path}


def detect_android_ndk_clang(target: str, api_level: int = 26) -> tuple[str | None, str | None, str | None]:
    ndk_candidates = [
        os.environ.get("ANDROID_NDK_HOME"),
        os.environ.get("ANDROID_NDK_ROOT"),
        str(Path.home() / "Library/Android/sdk/ndk/28.2.13676358"),
    ]
    ndk_root: Path | None = None
    for cand in ndk_candidates:
        if cand and Path(cand).is_dir():
            ndk_root = Path(cand)
            break
    if ndk_root is None:
        sdk = os.environ.get("ANDROID_HOME") or os.environ.get("ANDROID_SDK_ROOT")
        if sdk and (Path(sdk) / "ndk").is_dir():
            versions = sorted((Path(sdk) / "ndk").iterdir(), reverse=True)
            if versions:
                ndk_root = versions[0]
    if ndk_root is None:
        return None, None, None

    prebuilt = ndk_root / "toolchains/llvm/prebuilt"
    host_dirs = sorted(prebuilt.iterdir()) if prebuilt.is_dir() else []
    if not host_dirs:
        return None, None, None
    bin_dir = host_dirs[0] / "bin"
    clang_prefix = "aarch64-linux-android" if "aarch64" in target else "x86_64-linux-android"
    clang = bin_dir / f"{clang_prefix}{api_level}-clang"
    clangxx = bin_dir / f"{clang_prefix}{api_level}-clang++"
    ar = bin_dir / "llvm-ar"
    return (
        str(clang) if clang.exists() else None,
        str(clangxx) if clangxx.exists() else None,
        str(ar) if ar.exists() else None,
    )


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def measure_sizes(path: Path) -> dict[str, int]:
    raw = path.read_bytes()
    gz = gzip.compress(raw, compresslevel=9)
    sizes = {"raw_bytes": len(raw), "gzip_bytes": len(gz)}
    brotli_bin = shutil.which("brotli")
    if brotli_bin:
        proc = subprocess.run([brotli_bin, "-q", "11", "-c"], input=raw, capture_output=True, check=False)
        if proc.returncode == 0:
            sizes["brotli_bytes"] = len(proc.stdout)
    return sizes


def build_rid(
    rid: str,
    tier: str,
    out_dir: Path,
    features_override: str | None,
    profile_override: str | None,
    target_dir: Path | None,
    dry_run: bool,
) -> dict[str, object]:
    cfg = RID_CONFIG[rid]
    target = str(cfg["target"])
    crate_type = str(cfg["crate_type"])
    profile = profile_override or str(cfg["profile"])
    output_name = str(cfg["output_name"])
    features = features_override.split(",") if features_override else list(cfg[f"{tier}_features"])  # type: ignore[index]

    syms = discover_exported_symbols()
    export_files = write_export_files(out_dir / "_exports", syms)

    env = os.environ.copy()
    if target_dir is not None:
        env["CARGO_TARGET_DIR"] = str(target_dir)
    if crate_type == "cdylib":
        if "apple" in target:
            env["FERROUI_HOST_CAPI_EXPORT_LIST"] = str(export_files["apple"])
        elif "windows-msvc" in target:
            env["FERROUI_HOST_CAPI_DEF_FILE"] = str(export_files["msvc"])
        # On ELF targets (Linux/Android), rustc already passes its own anonymous
        # --version-script restricting cdylib dynamic exports to #[no_mangle] pub extern "C"
        # symbols. Passing a second --version-script fails on GNU ld (linux-arm64:
        # "anonymous version tag cannot be combined with other version tags") and warns on lld.

    if "android" in target:
        clang, clangxx, ar = detect_android_ndk_clang(target)
        env_key = target.upper().replace("-", "_")
        target_under = target.replace("-", "_")
        if clang and f"CARGO_TARGET_{env_key}_LINKER" not in env:
            env[f"CARGO_TARGET_{env_key}_LINKER"] = clang
            env[f"CC_{target_under}"] = clang
        if clangxx and f"CXX_{target_under}" not in env:
            env[f"CXX_{target_under}"] = clangxx
        if ar and f"AR_{target_under}" not in env:
            env[f"AR_{target_under}"] = ar
        # Link libc++ statically into libferroui_host_capi.so so consumer Android APKs
        # (e.g. .NET Android) do not fail dlopen with missing libc++_shared.so when
        # C++ dependencies such as harfbuzz-sys are enabled.
        env.setdefault("CXXSTDLIB", "c++_static")
        env.setdefault("CXXSTDLIB_STATIC", "1")

    if "emscripten" in target:
        # Ensure emcc / emar / emcmake and .NET Emscripten SDK env vars are configured for
        # wasm32-unknown-emscripten staticlib builds (including C++ progpu-native-sys).
        emsdk_env = os.environ.get("EMSDK")
        emsdk_bins = []
        if emsdk_env:
            emsdk_bins.append(str(Path(emsdk_env) / "upstream/emscripten"))
        dotnet_roots = [
            Path(r)
            for r in [os.environ.get("DOTNET_ROOT"), str(Path.home() / ".dotnet"), "/usr/share/dotnet"]
            if r and Path(r).is_dir()
        ]
        for droot in dotnet_roots:
            packs = droot / "packs"
            if not packs.is_dir():
                continue
            em_packs = sorted(packs.glob("Microsoft.NET.Runtime.Emscripten.*.Sdk.*/*/tools"), reverse=True)
            for tools in em_packs:
                em_dir = tools / "emscripten"
                if em_dir.is_dir():
                    emsdk_bins.append(str(em_dir))
                    if (tools / "bin").is_dir():
                        env.setdefault("DOTNET_EMSCRIPTEN_LLVM_ROOT", str(tools / "bin"))
                        env.setdefault("DOTNET_EMSCRIPTEN_BINARYEN_ROOT", str(tools))
                    break
            cache_dirs = sorted(packs.glob("Microsoft.NET.Runtime.Emscripten.*.Cache.*/*/tools/emscripten/cache"), reverse=True)
            if cache_dirs:
                env.setdefault("EM_CACHE", str(cache_dirs[0]))
                env.setdefault("FROZEN_CACHE", "1")
            node_bins = sorted(packs.glob("Microsoft.NET.Runtime.Emscripten.*.Node.*/*/tools/bin/node"), reverse=True)
            if node_bins:
                env.setdefault("DOTNET_EMSCRIPTEN_NODE_JS", str(node_bins[0]))
        for b in emsdk_bins:
            if Path(b).is_dir() and b not in env.get("PATH", ""):
                env["PATH"] = f"{b}:{env.get('PATH', '')}"

        # Empirically detect whether the active rustc emits native WASM EH (-fwasm-exceptions)
        # or legacy Emscripten JS EH so C++ dependencies (e.g. progpu-native-sys) match rustc's
        # exact exception ABI.
        if not dry_run and "-fwasm-exceptions" not in env.get("CXXFLAGS_wasm32_unknown_emscripten", ""):
            import tempfile
            with tempfile.TemporaryDirectory() as probe_dir:
                probe_rs = Path(probe_dir) / "eh_probe.rs"
                probe_o = Path(probe_dir) / "eh_probe.o"
                probe_rs.write_text(
                    "pub fn f(x: Box<u32>, g: fn()) { let _ = std::panic::catch_unwind(|| { g(); drop(x); }); }\n",
                    encoding="utf-8",
                )
                probe = subprocess.run(
                    [
                        "rustc",
                        "--target",
                        target,
                        "-C",
                        "panic=unwind",
                        "--crate-type",
                        "lib",
                        "--emit=obj",
                        "-o",
                        str(probe_o),
                        str(probe_rs),
                    ],
                    capture_output=True,
                    check=False,
                    env=env,
                )
                if probe.returncode == 0 and probe_o.is_file():
                    probe_bytes = probe_o.read_bytes()
                    if b"exception-handling" in probe_bytes or b"__cpp_exception" in probe_bytes:
                        for key in ("CFLAGS_wasm32_unknown_emscripten", "CXXFLAGS_wasm32_unknown_emscripten"):
                            cur = env.get(key, "").strip()
                            if "-fwasm-exceptions" not in cur:
                                env[key] = f"{cur} -fwasm-exceptions".strip()
                        print("  detected rustc native WASM EH; enabled -fwasm-exceptions for Emscripten C/C++")

    cmd = [
        "cargo",
        "rustc",
        "-p",
        "ferroui-host-capi",
        "--profile",
        profile,
        "--target",
        target,
        "--no-default-features",
        "--features",
        ",".join(features),
        "--lib",
        "--crate-type",
        crate_type,
    ]
    if "emscripten" in target:
        # Prebuilt stable rustc std for wasm32-unknown-emscripten uses panic=unwind (Emscripten -fexceptions).
        cmd.extend(["--config", f'profile.{profile}.panic="unwind"'])
        cmd.extend(["--", "-C", "target-feature=+simd128"])
    elif "android" in target and crate_type == "cdylib":
        # When libc++ is linked statically (CXXSTDLIB=c++_static), NDK libc++_static.a requires
        # libc++abi.a (for __gxx_personality_v0 / C++ ABI) and --no-undefined catches any missing
        # symbol at link time instead of runtime dlopen.
        cmd.extend(["--", "-C", "link-arg=-lc++abi", "-C", "link-arg=-Wl,--no-undefined"])

    print(f"[host_capi_package] RID={rid} tier={tier} profile={profile} crate_type={crate_type} exports={len(syms)}")
    print(f"  cmd: {' '.join(cmd)}")
    if dry_run:
        return {"rid": rid, "target": target, "profile": profile, "features": features, "exports": len(syms), "dry_run": True}

    subprocess.run(cmd, cwd=ROOT, env=env, check=True)

    actual_target_dir = Path(env.get("CARGO_TARGET_DIR", ROOT / "target"))
    built_path = actual_target_dir / target / profile / output_name
    if not built_path.exists():
        raise FileNotFoundError(f"Expected built binary at {built_path}")

    staged_rel = Path(str(cfg["artifact_path"]))
    staged_path = out_dir / staged_rel
    staged_path.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(built_path, staged_path)

    # Filter out LLVM 19+ target_features (bulk-memory-opt, call-indirect-overlong) directly in
    # wasm32-unknown-emscripten staticlib .o custom sections while preserving valid features like
    # nontrapping-fptoint and simd128 so .NET 10's bundled Emscripten 3.1.56 wasm-opt
    # validates and optimizes dotnet.native.wasm cleanly.
    if "emscripten" in target:
        llvm_ar = shutil.which("llvm-ar")
        dotnet_packs = Path.home() / ".dotnet/packs"
        if not llvm_ar and dotnet_packs.is_dir():
            for p in sorted(dotnet_packs.glob("Microsoft.NET.Runtime.Emscripten.*/*/tools/bin"), reverse=True):
                cand_ar = p / "llvm-ar"
                if cand_ar.is_file():
                    llvm_ar = str(cand_ar)
                    break
        if llvm_ar:
            import tempfile
            unsupported_features = {b"bulk-memory-opt", b"call-indirect-overlong"}

            def _read_uleb(buf: bytes, pos: int) -> tuple[int, int]:
                val = 0
                shift = 0
                while True:
                    b = buf[pos]
                    pos += 1
                    val |= (b & 0x7F) << shift
                    if (b & 0x80) == 0:
                        return val, pos
                    shift += 7

            def _write_uleb(val: int) -> bytes:
                out = bytearray()
                while True:
                    b = val & 0x7F
                    val >>= 7
                    if val:
                        out.append(b | 0x80)
                    else:
                        out.append(b)
                        return bytes(out)

            def _filter_wasm_obj(raw: bytes) -> bytes | None:
                if len(raw) < 8 or raw[:4] != b"\x00asm":
                    return None
                pos = 8
                out = bytearray(raw[:8])
                modified = False
                while pos < len(raw):
                    sec_id = raw[pos]
                    pos += 1
                    sec_len, pos = _read_uleb(raw, pos)
                    sec_payload = raw[pos : pos + sec_len]
                    pos += sec_len
                    if sec_id == 0:
                        nlen, np = _read_uleb(sec_payload, 0)
                        sname = sec_payload[np : np + nlen]
                        if sname == b"target_features":
                            tf_pos = np + nlen
                            count, tf_pos = _read_uleb(sec_payload, tf_pos)
                            kept: list[tuple[int, bytes]] = []
                            sec_changed = False
                            for _ in range(count):
                                prefix = sec_payload[tf_pos]
                                tf_pos += 1
                                flen, tf_pos = _read_uleb(sec_payload, tf_pos)
                                fname = sec_payload[tf_pos : tf_pos + flen]
                                tf_pos += flen
                                if fname in unsupported_features:
                                    sec_changed = True
                                else:
                                    kept.append((prefix, fname))
                            if sec_changed:
                                modified = True
                                new_payload = bytearray(_write_uleb(len(sname)))
                                new_payload.extend(sname)
                                new_payload.extend(_write_uleb(len(kept)))
                                for prefix, fname in kept:
                                    new_payload.append(prefix)
                                    new_payload.extend(_write_uleb(len(fname)))
                                    new_payload.extend(fname)
                                out.append(0)
                                out.extend(_write_uleb(len(new_payload)))
                                out.extend(new_payload)
                                continue
                    out.append(sec_id)
                    out.extend(_write_uleb(sec_len))
                    out.extend(sec_payload)
                return bytes(out) if modified else None

            with tempfile.TemporaryDirectory() as tmpd:
                tmp_path = Path(tmpd)
                subprocess.run([llvm_ar, "x", str(staged_path)], cwd=tmp_path, check=True)
                objs = sorted(tmp_path.glob("*.o"))
                patched_count = 0
                for obj in objs:
                    updated = _filter_wasm_obj(obj.read_bytes())
                    if updated is not None:
                        obj.write_bytes(updated)
                        patched_count += 1
                if patched_count > 0:
                    staged_path.unlink()
                    subprocess.run([llvm_ar, "rcs", str(staged_path), *[str(o) for o in objs]], check=True)
                    print(f"  filtered LLVM 19+ target_features in {patched_count}/{len(objs)} WASM .o members")

    # Optional Android ABI copy for direct <AndroidNativeLibrary> packaging
    if "android_abi" in cfg:
        abi_copy = out_dir / "lib" / str(cfg["android_abi"]) / output_name
        abi_copy.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(built_path, abi_copy)

    # Also copy C99 header beside staged artifacts
    header_dst = out_dir / "include" / "ferroui_host.h"
    header_dst.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(HEADER_PATH, header_dst)

    sizes = measure_sizes(staged_path)
    digest = sha256_file(staged_path)
    print(
        f"  staged: {staged_path} raw={sizes['raw_bytes'] / (1024*1024):.2f} MiB "
        f"gzip={sizes['gzip_bytes'] / (1024*1024):.2f} MiB "
        + (f"brotli={sizes['brotli_bytes'] / (1024*1024):.2f} MiB " if "brotli_bytes" in sizes else "")
        + f"sha256={digest[:16]}..."
    )

    return {
        "rid": rid,
        "target": target,
        "tier": tier,
        "profile": profile,
        "crate_type": crate_type,
        "features": features,
        "exports": len(syms),
        "artifact": str(staged_rel),
        "sha256": digest,
        **sizes,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description="Build and package ferroui-host-capi per RID.")
    parser.add_argument("--rid", action="append", choices=sorted(RID_CONFIG.keys()), required=True)
    parser.add_argument("--tier", choices=["lean", "full"], default="lean")
    parser.add_argument("--out", type=Path, default=ROOT / "artifacts" / "host-capi")
    parser.add_argument("--features", default=None, help="Explicit comma-separated Cargo feature list override")
    parser.add_argument("--profile", default=None, help="Cargo profile override (default: dist or browser)")
    parser.add_argument("--target-dir", type=Path, default=None, help="Override CARGO_TARGET_DIR")
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args()

    results = []
    for rid in args.rid:
        results.append(build_rid(rid, args.tier, args.out, args.features, args.profile, args.target_dir, args.dry_run))

    manifest_path = args.out / "manifest.json"
    manifest_path.parent.mkdir(parents=True, exist_ok=True)
    manifest_path.write_text(json.dumps({"artifacts": results}, indent=2) + "\n", encoding="utf-8")
    print(f"[host_capi_package] wrote {manifest_path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
