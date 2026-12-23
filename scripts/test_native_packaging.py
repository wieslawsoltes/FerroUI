#!/usr/bin/env python3
"""Unit & integration tests for the FerroUI multi-platform native build & granular NuGet packaging system.

Covers:
  - bindings/native-platforms.json schema & Cargo.toml feature parity
  - Pure-Python ELF / PE / Mach-O / static archive header & CPU architecture verification
  - Dry-run build planning across all 12 supported platforms and all slim flavors
  - Full 12-RID staged multi-platform NuGet assembly (49+ native packages), runtime.json owner keys,
    TFM-scoped dependencies, Android/iOS/Browser MSBuild targets, and topological push order
  - Strict --require-rids enforcement on missing platforms
"""

from __future__ import annotations

import hashlib
import json
import os
import struct
import subprocess
import sys
import tempfile
import tomllib
import unittest
import zipfile
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO_ROOT / "scripts"))

import native_build as nb  # noqa: E402
import pack_nuget_suite as pns  # noqa: E402
import push_nuget_suite as push  # noqa: E402


def make_dummy_binary(plat: dict, is_static: bool) -> bytes:
    if is_static:
        return b"!<arch>\n" + b"\x00" * 128
    os_name = plat["os"]
    if os_name in ("linux", "android"):
        buf = bytearray(128)
        buf[0:4] = b"\x7fELF"
        buf[4] = 1 if plat.get("elf_class") == 32 else 2  # ELFCLASS32 or ELFCLASS64
        buf[5] = 1  # ELFDATA2LSB
        struct.pack_into("<HH", buf, 16, 3, plat["elf_machine"])  # ET_DYN + arch
        return bytes(buf)
    if os_name == "windows":
        buf = bytearray(192)
        buf[0:2] = b"MZ"
        struct.pack_into("<I", buf, 0x3C, 0x80)
        buf[0x80:0x84] = b"PE\x00\x00"
        struct.pack_into("<H", buf, 0x84, plat["pe_machine"])
        return bytes(buf)
    if os_name == "macos":
        buf = bytearray(128)
        struct.pack_into("<II", buf, 0, 0xFEEDFACF, plat["macho_cputype"])
        return bytes(buf)
    return b"!<arch>\n" + b"\x00" * 128


def stage_dummy_platform(stage_root: Path, matrix: dict, crate_key: str, flavor: str, plat: dict, include_static: bool = False) -> None:
    crate_info = matrix["crates"][crate_key]
    lib_stem = crate_info["lib_stem"]
    rdir = stage_root / crate_key / flavor / plat["rid"]
    rdir.mkdir(parents=True, exist_ok=True)
    primary_static = plat["primary_artifact"] == "static"
    files = []
    if not primary_static:
        sname = f"{plat['shared_prefix']}{lib_stem}{plat['shared_ext']}"
        data = make_dummy_binary(plat, is_static=False)
        (rdir / sname).write_bytes(data)
        digest = hashlib.sha256(data).hexdigest()
        files.append({"name": sname, "role": "shared", "size_bytes": len(data), "sha256": digest})
    if primary_static or include_static:
        aname = f"{plat['static_prefix']}{lib_stem}{plat['static_ext']}"
        data = make_dummy_binary(plat, is_static=True)
        (rdir / aname).write_bytes(data)
        digest = hashlib.sha256(data).hexdigest()
        files.append({"name": aname, "role": "static", "size_bytes": len(data), "sha256": digest})
    (rdir / "THIRD-PARTY-NOTICES.txt").write_text("MIT License\n", encoding="utf-8")
    manifest = {
        "schema_version": 1,
        "crate": crate_key,
        "cargo_package": crate_info["cargo_package"],
        "lib_stem": lib_stem,
        "flavor": flavor,
        "rid": plat["rid"],
        "rust_target": plat["rust_target"],
        "os_group": plat["os_group"],
        "os": plat["os"],
        "arch": plat["arch"],
        "profile": plat["profile"],
        "features": "test",
        "abi_symbol": crate_info["abi_symbol"],
        "abi_version": crate_info["abi_version"],
        "git_commit": "test",
        "primary_artifact": plat["primary_artifact"],
        "files": files,
    }
    (rdir / "ferroui-native-manifest.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")


class NativePackagingTests(unittest.TestCase):
    def setUp(self) -> None:
        self.matrix = nb.load_matrix()

    def test_matrix_features_exist_in_avalonia_cargo_toml(self) -> None:
        cargo = tomllib.loads((REPO_ROOT / "bindings/avalonia/native/Cargo.toml").read_text(encoding="utf-8"))
        cargo_features = set(cargo["features"].keys())
        self.assertEqual(len(self.matrix["platforms"]), 12)
        self.assertEqual(len(self.matrix["os_groups"]), 6)

        for flavor_name, fdef in self.matrix["flavors"].items():
            for os_group, feat in fdef["per_os_features"].items():
                self.assertIn(
                    feat,
                    cargo_features,
                    f"Feature '{feat}' for flavor '{flavor_name}' on '{os_group}' missing from bindings/avalonia/native/Cargo.toml",
                )

        # Every RID in os_groups must exist in platforms and vice versa
        group_rids = [r for g in self.matrix["os_groups"].values() for r in g["rids"]]
        plat_rids = [p["rid"] for p in self.matrix["platforms"]]
        self.assertEqual(sorted(group_rids), sorted(plat_rids))

    def test_binary_format_inspector_accepts_valid_and_rejects_mismatch(self) -> None:
        plats = nb.platform_by_rid(self.matrix)
        with tempfile.TemporaryDirectory() as tmp:
            tdir = Path(tmp)
            for rid, plat in plats.items():
                is_static = plat["primary_artifact"] == "static"
                p = tdir / f"{rid}.bin"
                p.write_bytes(make_dummy_binary(plat, is_static=is_static))
                info = nb.inspect_binary_format(p, plat, is_static=is_static)
                self.assertTrue(info["arch_verified"], f"Expected arch_verified for {rid}")

            # Cross-architecture mismatch must fail loudly!
            arm_elf = tdir / "wrong_arch.so"
            arm_elf.write_bytes(make_dummy_binary(plats["linux-arm64"], is_static=False))
            with self.assertRaises(RuntimeError):
                nb.inspect_binary_format(arm_elf, plats["linux-x64"], is_static=False)

            # 64-bit ELF presented as 32-bit android-arm must fail on ELF class / machine!
            wrong_arm32 = tdir / "wrong_arm32.so"
            arm32_64bit = bytearray(make_dummy_binary(plats["android-arm"], is_static=False))
            arm32_64bit[4] = 2  # ELFCLASS64 instead of ELFCLASS32
            wrong_arm32.write_bytes(bytes(arm32_64bit))
            with self.assertRaises(RuntimeError):
                nb.inspect_binary_format(wrong_arm32, plats["android-arm"], is_static=False)

            arm_pe = tdir / "wrong_arch.dll"
            arm_pe.write_bytes(make_dummy_binary(plats["win-arm64"], is_static=False))
            with self.assertRaises(RuntimeError):
                nb.inspect_binary_format(arm_pe, plats["win-x64"], is_static=False)

            x64_macho = tdir / "wrong_arch.dylib"
            x64_macho.write_bytes(make_dummy_binary(plats["osx-x64"], is_static=False))
            with self.assertRaises(RuntimeError):
                nb.inspect_binary_format(x64_macho, plats["osx-arm64"], is_static=False)

    def test_configure_android_env_armv7_clang_and_ndk_policy(self) -> None:
        plats = nb.platform_by_rid(self.matrix)
        with tempfile.TemporaryDirectory() as tmp:
            base_env = {"FERROUI_ANDROID_NDK": tmp, "ANDROID_NDK": tmp}
            env_arm = nb.configure_android_env(plats["android-arm"], base_env)
            self.assertTrue(
                env_arm["CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_LINKER"].endswith("armv7a-linux-androideabi26-clang")
            )
            self.assertTrue(env_arm["CC_armv7_linux_androideabi"].endswith("armv7a-linux-androideabi26-clang"))
            self.assertTrue(env_arm["CXX_armv7_linux_androideabi"].endswith("armv7a-linux-androideabi26-clang++"))
            self.assertEqual(env_arm.get("ANDROID_NDK"), tmp)

            # Prebuilt-only Android targets must keep ANDROID_NDK unset.
            env_arm64 = nb.configure_android_env(plats["android-arm64"], base_env)
            self.assertNotIn("ANDROID_NDK", env_arm64)
            self.assertTrue(
                env_arm64["CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER"].endswith("aarch64-linux-android26-clang")
            )

    def test_dry_run_all_12_platforms_and_flavors(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            for plat in self.matrix["platforms"]:
                rid = plat["rid"]
                res = subprocess.run(
                    [sys.executable, str(REPO_ROOT / "scripts/native_build.py"), "build", "--rid", rid, "--crate", "both", "--out", tmp, "--dry-run"],
                    cwd=REPO_ROOT,
                    capture_output=True,
                    text=True,
                )
                self.assertEqual(res.returncode, 0, f"Dry run failed for {rid}: {res.stderr}")
                for flv in plat["flavors"]:
                    if flv == "full":
                        continue
                    res2 = subprocess.run(
                        [sys.executable, str(REPO_ROOT / "scripts/native_build.py"), "build", "--rid", rid, "--crate", "avalonia", "--flavor", flv, "--out", tmp, "--dry-run"],
                        cwd=REPO_ROOT,
                        capture_output=True,
                        text=True,
                    )
                    self.assertEqual(res2.returncode, 0, f"Dry run failed for {rid}/{flv}: {res2.stderr}")

    def test_full_12_rid_native_nuget_assembly_and_dag(self) -> None:
        dotnet = os.environ.get("DOTNET_BIN", "dotnet")
        with tempfile.TemporaryDirectory() as tmp:
            tdir = Path(tmp)
            stage = tdir / "stage"
            out_dir = tdir / "nuget"

            for plat in self.matrix["platforms"]:
                stage_dummy_platform(stage, self.matrix, "avalonia", "full", plat, include_static=plat["desktop"])
                stage_dummy_platform(stage, self.matrix, "skia", "full", plat, include_static=False)
                if "headless" in plat["flavors"]:
                    stage_dummy_platform(stage, self.matrix, "avalonia", "headless", plat)

            # Verify stage passes --require-rids all
            summary = nb.verify_stage(self.matrix, stage, "all", "both")
            self.assertEqual(len(summary["avalonia"]["full"]), 12)
            self.assertEqual(len(summary["skia"]["full"]), 12)
            self.assertEqual(len(summary["avalonia"]["headless"]), 6)

            # Pack all native + meta-packages
            env = os.environ.copy()
            dotnet_root = env.get("DOTNET_ROOT")
            if dotnet_root:
                env["PATH"] = dotnet_root + os.pathsep + env.get("PATH", "")
            subprocess.run(
                [
                    sys.executable,
                    str(REPO_ROOT / "scripts/pack_nuget_suite.py"),
                    "--native-stage", str(stage),
                    "--out", str(out_dir),
                    "--require-rids", "all",
                    "--native-only",
                    "--dotnet", dotnet,
                ],
                cwd=REPO_ROOT,
                env=env,
                check=True,
            )

            manifest = json.loads((out_dir / "nuget-release-manifest.json").read_text(encoding="utf-8"))
            ids = {p["id"] for p in manifest["packages"]}

            # 12 Avalonia RIDs + 12 Skia RIDs + 6 Headless RIDs + 1 Headless umbrella
            # + 6 Avalonia OS + 6 Skia OS + 2 Desktop + 2 Runtime + 2 Umbrella = 49 packages!
            self.assertEqual(len(ids), 49, f"Expected 49 native packages, got {len(ids)}: {sorted(ids)}")
            for rid in [p["rid"] for p in self.matrix["platforms"]]:
                self.assertIn(f"FerroUI.Avalonia.Native.{rid}", ids)
                self.assertIn(f"FerroUI.SkiaSharp.Native.{rid}", ids)
            for os_g in ("Linux", "Windows", "macOS", "Android", "iOS", "Browser", "Desktop", "Runtime"):
                self.assertIn(f"FerroUI.Avalonia.Native.{os_g}", ids)
                self.assertIn(f"FerroUI.SkiaSharp.Native.{os_g}", ids)
            self.assertIn("FerroUI.Avalonia.Native", ids)
            self.assertIn("FerroUI.SkiaSharp.Native", ids)
            self.assertIn("FerroUI.Avalonia.Native.Headless", ids)
            self.assertIn("FerroUI.Avalonia.Native.Headless.linux-x64", ids)

            # Check NuGet runtime.json owner key in FerroUI.Avalonia.Native.Runtime
            rt_pkg = out_dir / f"FerroUI.Avalonia.Native.Runtime.{manifest['avalonia_version']}.nupkg"
            with zipfile.ZipFile(rt_pkg, "r") as zf:
                rj = json.loads(zf.read("runtime.json").decode("utf-8"))
                self.assertIn("FerroUI.Avalonia.Native.Runtime", rj["runtimes"]["linux-x64"])
                self.assertEqual(
                    rj["runtimes"]["linux-x64"]["FerroUI.Avalonia.Native.Runtime"],
                    {"FerroUI.Avalonia.Native.linux-x64": manifest["avalonia_version"]},
                )
                self.assertIn("win-arm64", rj["runtimes"])
                self.assertIn("osx-arm64", rj["runtimes"])
                self.assertIn("android-arm64", rj["runtimes"])
                self.assertIn("android-arm", rj["runtimes"])
                self.assertIn("ios-arm64", rj["runtimes"])
                self.assertIn("browser-wasm", rj["runtimes"])

            # Check TFM-scoped dependencies in umbrella FerroUI.Avalonia.Native
            umb_rec = next(p for p in manifest["packages"] if p["id"] == "FerroUI.Avalonia.Native")
            for tfm, expected_dep in [
                ("net11.0", "FerroUI.Avalonia.Native.Desktop"),
                ("net11.0-windows7.0", "FerroUI.Avalonia.Native.Windows"),
                ("net11.0-macos12.0", "FerroUI.Avalonia.Native.macOS"),
                ("net11.0-android26.0", "FerroUI.Avalonia.Native.Android"),
                ("net11.0-ios15.0", "FerroUI.Avalonia.Native.iOS"),
                ("net11.0-browser1.0", "FerroUI.Avalonia.Native.Browser"),
            ]:
                self.assertIn(tfm, umb_rec["dependencies"])
                self.assertEqual([d["id"] for d in umb_rec["dependencies"][tfm]], [expected_dep])

            # Check platform MSBuild targets inside Android, iOS, Browser, and Desktop NativeAOT packages
            ad_pkg = out_dir / f"FerroUI.Avalonia.Native.android-arm64.{manifest['avalonia_version']}.nupkg"
            with zipfile.ZipFile(ad_pkg, "r") as zf:
                t = zf.read("buildTransitive/FerroUI.Avalonia.Native.android-arm64.targets").decode("utf-8")
                self.assertIn("<AndroidNativeLibrary", t)
                self.assertIn("<Abi>arm64-v8a</Abi>", t)

            ad32_pkg = out_dir / f"FerroUI.Avalonia.Native.android-arm.{manifest['avalonia_version']}.nupkg"
            with zipfile.ZipFile(ad32_pkg, "r") as zf:
                t = zf.read("buildTransitive/FerroUI.Avalonia.Native.android-arm.targets").decode("utf-8")
                self.assertIn("<AndroidNativeLibrary", t)
                self.assertIn("<Abi>armeabi-v7a</Abi>", t)

            ios_pkg = out_dir / f"FerroUI.Avalonia.Native.ios-arm64.{manifest['avalonia_version']}.nupkg"
            with zipfile.ZipFile(ios_pkg, "r") as zf:
                t = zf.read("buildTransitive/FerroUI.Avalonia.Native.ios-arm64.targets").decode("utf-8")
                self.assertIn("<NativeReference", t)
                self.assertIn("<Kind>Static</Kind>", t)
                self.assertIn("Metal", t)

            br_pkg = out_dir / f"FerroUI.Avalonia.Native.browser-wasm.{manifest['avalonia_version']}.nupkg"
            with zipfile.ZipFile(br_pkg, "r") as zf:
                t = zf.read("buildTransitive/FerroUI.Avalonia.Native.browser-wasm.targets").decode("utf-8")
                self.assertIn("<NativeFileReference", t)

            # Check push topological DAG & SHA-256 verification
            ordered = push.verify_push_order(manifest)
            self.assertEqual(len(ordered), 49)
            res_push = subprocess.run(
                [sys.executable, str(REPO_ROOT / "scripts/push_nuget_suite.py"), "--dir", str(out_dir), "--dry-run"],
                cwd=REPO_ROOT,
                capture_output=True,
                text=True,
            )
            self.assertEqual(res_push.returncode, 0, res_push.stderr)

    def test_require_rids_fails_when_missing(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            stage = Path(tmp) / "stage"
            plats = nb.platform_by_rid(self.matrix)
            stage_dummy_platform(stage, self.matrix, "avalonia", "full", plats["linux-x64"])
            stage_dummy_platform(stage, self.matrix, "skia", "full", plats["linux-x64"])
            with self.assertRaises(SystemExit):
                nb.verify_stage(self.matrix, stage, "desktop", "both")


if __name__ == "__main__":
    unittest.main()
