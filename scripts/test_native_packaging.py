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
import re
import struct
import subprocess
import sys
import tempfile
import tomllib
import unittest
import xml.etree.ElementTree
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


@unittest.skipUnless(sys.platform == "darwin", "the signature of macOS")
class SignatureTests(unittest.TestCase):
    def test_a_library_for_arm64_is_signed_in_pages_of_16_kb(self):
        with tempfile.TemporaryDirectory() as folder:
            library = Path(folder) / "libone.dylib"
            # Enough of it for more than one page of either size.
            (Path(folder) / "one.c").write_text("const char some[1 << 20] = {1};", encoding="utf-8")
            subprocess.run(["cc", "-arch", "arm64", "-dynamiclib", "-o", str(library), str(Path(folder) / "one.c")], check=True)
            before = library.stat().st_size
            nb.sign_in_large_pages(library)
            subprocess.run(["codesign", "--verify", str(library)], check=True)
            told = subprocess.run(["codesign", "-dvvv", str(library)], capture_output=True, text=True, check=True).stderr
            # Another signature takes its place without --force.
            subprocess.run(["codesign", "--sign", "-", str(library)], capture_output=True, check=True)
        self.assertLess(library_hashes(told), 80)
        self.assertIn("linker-signed", told)
        self.assertGreater(before, 1 << 20)


def library_hashes(told: str) -> int:
    return int(re.search(r"hashes=(\d+)", told).group(1))


class NativePackagingTests(unittest.TestCase):
    def setUp(self) -> None:
        self.matrix = nb.load_matrix()

    def test_matrix_features_exist_in_avalonia_cargo_toml(self) -> None:
        cargo = tomllib.loads((REPO_ROOT / "bindings/dotnet/native/Cargo.toml").read_text(encoding="utf-8"))
        cargo_features = set(cargo["features"].keys())
        self.assertEqual(len(self.matrix["platforms"]), 12)
        self.assertEqual(len(self.matrix["os_groups"]), 6)

        for flavor_name, fdef in self.matrix["flavors"].items():
            for os_group, feat in fdef["per_os_features"].items():
                self.assertIn(
                    feat,
                    cargo_features,
                    f"Feature '{feat}' for flavor '{flavor_name}' on '{os_group}' missing from bindings/dotnet/native/Cargo.toml",
                )
            # The archive a program is linked with has the same without what only a library that is loaded needs.
            for os_group, feat in fdef.get("linked_features", {}).items():
                self.assertEqual(cargo["features"][fdef["per_os_features"][os_group]], [feat, "own-markup", "all-types"])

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
                        [sys.executable, str(REPO_ROOT / "scripts/native_build.py"), "build", "--rid", rid, "--crate", "dotnet", "--flavor", flv, "--out", tmp, "--dry-run"],
                        cwd=REPO_ROOT,
                        capture_output=True,
                        text=True,
                    )
                    self.assertEqual(res2.returncode, 0, f"Dry run failed for {rid}/{flv}: {res2.stderr}")

    def test_similar_functions_get_one_body_where_a_recording_is_and_the_linker_folds(self) -> None:
        """The bodies the compiler writes for them are equal, and stay in the library as often as they are written when the linker folds none."""
        with tempfile.TemporaryDirectory() as tmp:
            for rid, has_one in (("osx-arm64", True), ("osx-x64", True), ("linux-x64", False), ("ios-arm64", False)):
                build = [sys.executable, str(REPO_ROOT / "scripts/native_build.py"), "build", "--rid", rid, "--crate", "dotnet", "--out", tmp, "--dry-run"]
                told = subprocess.run([*build, "--recording", tmp], cwd=REPO_ROOT, capture_output=True, text=True, check=True).stdout
                self.assertEqual(f"llvm-args={nb.ONE_BODY}" in told, has_one, rid)
                self.assertNotIn("llvm-args", subprocess.run(build, cwd=REPO_ROOT, capture_output=True, text=True, check=True).stdout)
        self.assertIn('"-Wl,-O2"', (REPO_ROOT / "scripts" / "dotnet_linker.py").read_text(encoding="utf-8"))

    def test_full_12_rid_native_nuget_assembly_and_dag(self) -> None:
        dotnet = os.environ.get("DOTNET_BIN", "dotnet")
        with tempfile.TemporaryDirectory() as tmp:
            tdir = Path(tmp)
            stage = tdir / "stage"
            out_dir = tdir / "nuget"

            for plat in self.matrix["platforms"]:
                stage_dummy_platform(stage, self.matrix, "dotnet", "full", plat, include_static=plat["desktop"])
                stage_dummy_platform(stage, self.matrix, "skia", "full", plat, include_static=False)
                if "headless" in plat["flavors"]:
                    stage_dummy_platform(stage, self.matrix, "dotnet", "headless", plat)

            # Verify stage passes --require-rids all
            summary = nb.verify_stage(self.matrix, stage, "all", "both")
            self.assertEqual(len(summary["dotnet"]["full"]), 12)
            self.assertEqual(len(summary["skia"]["full"]), 12)
            self.assertEqual(len(summary["dotnet"]["headless"]), 6)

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

            # 12 DotNet RIDs + 12 Skia RIDs + 6 Headless RIDs + 1 Headless umbrella
            # + 6 DotNet OS + 6 Skia OS + 2 Desktop + 2 Runtime + 2 Umbrella = 49 packages!
            self.assertEqual(len(ids), 49, f"Expected 49 native packages, got {len(ids)}: {sorted(ids)}")
            for rid in [p["rid"] for p in self.matrix["platforms"]]:
                self.assertIn(f"FerroUI.DotNet.Native.{rid}", ids)
                self.assertIn(f"FerroUI.SkiaSharp.Native.{rid}", ids)
            for os_g in ("Linux", "Windows", "macOS", "Android", "iOS", "Browser", "Desktop", "Runtime"):
                self.assertIn(f"FerroUI.DotNet.Native.{os_g}", ids)
                self.assertIn(f"FerroUI.SkiaSharp.Native.{os_g}", ids)
            self.assertIn("FerroUI.DotNet.Native", ids)
            self.assertIn("FerroUI.SkiaSharp.Native", ids)
            self.assertIn("FerroUI.DotNet.Native.Headless", ids)
            self.assertIn("FerroUI.DotNet.Native.Headless.linux-x64", ids)

            # Check NuGet runtime.json owner key in FerroUI.DotNet.Native.Runtime
            rt_pkg = out_dir / f"FerroUI.DotNet.Native.Runtime.{manifest['dotnet_version']}.nupkg"
            with zipfile.ZipFile(rt_pkg, "r") as zf:
                rj = json.loads(zf.read("runtime.json").decode("utf-8"))
                self.assertIn("FerroUI.DotNet.Native.Runtime", rj["runtimes"]["linux-x64"])
                self.assertEqual(
                    rj["runtimes"]["linux-x64"]["FerroUI.DotNet.Native.Runtime"],
                    {"FerroUI.DotNet.Native.linux-x64": manifest["dotnet_version"]},
                )
                self.assertIn("win-arm64", rj["runtimes"])
                self.assertIn("osx-arm64", rj["runtimes"])
                self.assertIn("android-arm64", rj["runtimes"])
                self.assertIn("android-arm", rj["runtimes"])
                self.assertIn("ios-arm64", rj["runtimes"])
                self.assertIn("browser-wasm", rj["runtimes"])

            # Check TFM-scoped dependencies in umbrella FerroUI.DotNet.Native
            umb_rec = next(p for p in manifest["packages"] if p["id"] == "FerroUI.DotNet.Native")
            for tfm, expected_dep in [
                ("net11.0", "FerroUI.DotNet.Native.Desktop"),
                ("net11.0-windows7.0", "FerroUI.DotNet.Native.Windows"),
                ("net11.0-macos12.0", "FerroUI.DotNet.Native.macOS"),
                ("net11.0-android26.0", "FerroUI.DotNet.Native.Android"),
                ("net11.0-ios15.0", "FerroUI.DotNet.Native.iOS"),
                ("net11.0-browser1.0", "FerroUI.DotNet.Native.Browser"),
            ]:
                self.assertIn(tfm, umb_rec["dependencies"])
                self.assertEqual([d["id"] for d in umb_rec["dependencies"][tfm]], [expected_dep])

            # Check platform MSBuild targets inside Android, iOS, Browser, and Desktop NativeAOT packages
            ad_pkg = out_dir / f"FerroUI.DotNet.Native.android-arm64.{manifest['dotnet_version']}.nupkg"
            with zipfile.ZipFile(ad_pkg, "r") as zf:
                t = zf.read("buildTransitive/FerroUI.DotNet.Native.android-arm64.targets").decode("utf-8")
                self.assertIn("<AndroidNativeLibrary", t)
                self.assertIn("<Abi>arm64-v8a</Abi>", t)

            ad32_pkg = out_dir / f"FerroUI.DotNet.Native.android-arm.{manifest['dotnet_version']}.nupkg"
            with zipfile.ZipFile(ad32_pkg, "r") as zf:
                t = zf.read("buildTransitive/FerroUI.DotNet.Native.android-arm.targets").decode("utf-8")
                self.assertIn("<AndroidNativeLibrary", t)
                self.assertIn("<Abi>armeabi-v7a</Abi>", t)

            ios_pkg = out_dir / f"FerroUI.DotNet.Native.ios-arm64.{manifest['dotnet_version']}.nupkg"
            with zipfile.ZipFile(ios_pkg, "r") as zf:
                t = zf.read("buildTransitive/FerroUI.DotNet.Native.ios-arm64.targets").decode("utf-8")
                self.assertIn("<NativeReference", t)
                self.assertIn("<Kind>Static</Kind>", t)
                self.assertIn("Metal", t)

            br_pkg = out_dir / f"FerroUI.DotNet.Native.browser-wasm.{manifest['dotnet_version']}.nupkg"
            with zipfile.ZipFile(br_pkg, "r") as zf:
                t = zf.read("buildTransitive/FerroUI.DotNet.Native.browser-wasm.targets").decode("utf-8")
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

    def test_trimmed_program_keeps_what_the_loader_asks_for(self) -> None:
        """What the loader of documents calls of the runtime by name is in the descriptor of a trimmed program, and nothing else is."""
        native, asked = REPO_ROOT / "bindings/dotnet/native/src", set()
        for name in ("managed_markup.rs", "markup_nodes.rs", "markup_types.rs"):
            source = (native / name).read_text(encoding="utf-8")
            asked |= {one for one in re.findall(r'\bask(?:_number)?\(\s*"([^"]+)",\s*"([^"]+)"', source) if one[0].startswith("System.")}
            asked |= {("System.Type", one) for one in re.findall(r'\bparts?\("(\w+)"\)', source)}
        document = xml.etree.ElementTree.parse(REPO_ROOT / "bindings/dotnet/packages/buildTransitive/FerroUI.DotNet.Markup.xml")
        kept = {(of.attrib["fullname"], one.attrib["name"]) for of in document.iter("type") for one in of.iter("method")}
        self.assertEqual(sorted(asked), sorted(one for one in kept if one[1] != "Parse"))
        # The types the compiler of documents asks for before the first one, with those of the assemblies that may be in use by nothing yet.
        named = set(re.findall(r'"(System\.[\w.`]+), [\w.]+"', (native / "managed_markup.rs").read_text(encoding="utf-8")))
        for name in ("external/XamlX/src/XamlX/type_system/xaml_type_well_known_types.rs", "external/XamlX/src/XamlX/transform/xaml_language_type_mappings.rs",
                     "src/Markup/FerroUI.Markup.Xaml.Loader/compiler_extensions/transformers/ferro_xaml_il_well_known_types.rs"):
            named |= set(re.findall(r'"(System\.[\w.`]+)"', (REPO_ROOT / name).read_text(encoding="utf-8").split("#[cfg(test)]")[0]))
        self.assertEqual([], sorted(named - {of.attrib["fullname"] for of in document.iter("type")}))

    def test_trimmed_program_has_peers_where_an_assembly_names_one(self) -> None:
        """A trimmed program has the automation peers of .NET when the application or a library beside these packages names one, and only then."""
        targets = REPO_ROOT / "bindings/dotnet/packages/buildTransitive/FerroUI.DotNet.Deploy.targets"
        names = {"Avalonia.Controls": True, "FerroUI.Avalonia.Interop": True, "Avalonia.Controls.Grid": False, "Application": False}
        cases = {(): "false", ("Application",): "true", ("Avalonia.Controls.Grid",): "true"}
        with tempfile.TemporaryDirectory() as tmp:
            project = Path(tmp) / "Program.proj"
            project.write_text(f"""<Project DefaultTargets="Show"><Import Project="{targets}" />
<ItemGroup><ReferencePath Include="*.dll" Exclude="Application.dll" /><IntermediateAssembly Include="Application.dll" /></ItemGroup>
<Target Name="Show" DependsOnTargets="FerroUIFindAutomationPeers"><Message Importance="high" Text="has [@(RuntimeHostConfigurationOption->'%(Identity)=%(Value)')]" /></Target></Project>""", encoding="utf-8")
            for with_peers, expected in cases.items():
                for name, own in names.items():
                    (Path(tmp) / f"{name}.dll").write_bytes(b"\xff\0metadata\0" + (b"ControlAutomationPeer\0" if own or name in with_peers else b"Control\0"))
                done = subprocess.run([os.environ.get("DOTNET_BIN", "dotnet"), "msbuild", str(project), "-nologo", "-p:PublishTrimmed=true"], cwd=tmp, capture_output=True, text=True)
                self.assertIn(f"has [FerroUI.Avalonia.HasAutomationPeers={expected}]", done.stdout + done.stderr)

    @unittest.skipIf(os.name == "nt", "Windows starts no script in the place of rustc")
    def test_the_archive_has_the_sets_a_program_is_linked_with(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            ran = subprocess.run(
                [sys.executable, str(REPO_ROOT / "scripts/native_build.py"), "build", "--rid", "osx-arm64", "--crate", "dotnet", "--out", tmp, "--dry-run", "--include-static"],
                check=True, capture_output=True, text=True)
        shared, archive = [line.split() for line in ran.stdout.splitlines() if line.startswith("  + ")]
        for command, kind, features in ((shared, "cdylib", "all-macos"), (archive, "staticlib", "linked-macos")):
            self.assertEqual(command[command.index("--crate-type") + 1], kind)
            self.assertEqual(command[command.index("--features") + 1], features)

    def test_a_program_is_linked_with_what_the_library_needs_of_the_system(self) -> None:
        # An archive does not say what it needs of the system, so a crate that begins to use another library would only be noticed by who links an application.
        targets = (REPO_ROOT / "bindings/dotnet/packages/buildTransitive/FerroUI.DotNet.Deploy.targets").read_text(encoding="utf-8")
        given = {"macos": {name for names in re.findall(r'<Native(?:Framework|SystemLibrary) Include="([^"]+)"', targets.split("StartsWith('osx')")[1].split("</ItemGroup>")[0]) for name in names.split(";")}}
        given["macos"] |= {"objc", "z", "CoreFoundation", "Foundation"}  # What .NET links itself, as it does objc and Foundation on iOS.
        for plat in self.matrix["platforms"]:
            if plat["os"] == "ios":
                written = pns.render_per_rid_targets(f"FerroUI.DotNet.Native.Quartz.{plat['rid']}", plat, "ferroui_avalonia", [])
                given[plat["rid"]] = {"objc", *re.search("<Frameworks>(.*)</Frameworks>", written)[1].split(), *re.findall(r"-l(\S+?)(?=[ <])", written)}
        self.assertEqual({"macos", "ios-arm64", "iossimulator-arm64"}, set(given))

        shared = ("src/FerroUI.Base", "src/FerroUI.CApi", "src/FerroUI.Metal", "src/Quartz/FerroUI.Quartz", "src/Skia")
        crates = {"macos": (*shared, "src/FerroUI.Native"), "ios": (*shared, "src/iOS/FerroUI.iOS")}
        # The crates of `objc2` name the framework they are made for.
        objc2 = {"io-surface": "IOSurface", "metal": "Metal", "open-gl-es": "OpenGLES", "quartz-core": "QuartzCore", "ui-kit": "UIKit", "core-foundation": "CoreFoundation"}
        elsewhere = {"kernel32", "user32", "oleaut32", "android"}
        fixtures = ("CoreVideo", "src/Quartz/FerroUI.Quartz/build.rs")  # Only for the tests of the media.
        for system, known in given.items():
            needed = {}
            folders = crates["macos" if system == "macos" else "ios"]
            files = subprocess.run(["git", "ls-files", "--", *(f"{crate}/{kind}" for crate in folders for kind in ("*.rs", "*Cargo.toml"))], cwd=REPO_ROOT, capture_output=True, text=True, check=True).stdout.split()
            for file in files:
                if re.search(r"/tests?[/.]|/examples/|_tests?\.rs$|/unit_tests/", file):
                    continue
                text = (REPO_ROOT / file).read_text(encoding="utf-8")
                names = re.findall(r'#\[link\(name = "([^"]+)"', text)
                if file.endswith("build.rs"):
                    names += re.findall(r"link-lib=(?:framework=)?([\w+]+)\"", text)
                    names += [name for listed in re.findall(r"for framework in \[([^\]]*)\]", text) for name in re.findall(r'"(\w+)"', listed)]
                if file.endswith("Cargo.toml") and system != "macos":
                    names += [objc2[name] for name in re.findall(r"(?m)^objc2-([a-z-]+) =", text) if name in objc2]
                needed.update((name, file) for name in names if name not in elsewhere and (name, file) != fixtures)
            if system == "iossimulator-arm64":
                self.assertNotIn("MetalPerformanceShaders", known)  # Its SDK has none, and `build.rs` does not ask for it there.
                needed.pop("MetalPerformanceShaders", None)
            self.assertIn("compression", needed)
            self.assertEqual({}, {name: file for name, file in needed.items() if name not in known}, system)

    def test_a_compiled_crate_gets_no_path_of_the_machine(self) -> None:
        env = dict(os.environ)
        options = nb.without_paths("aarch64-apple-darwin", env)
        wrapper = json.loads(options[1].partition("=")[2])

        def flags(*given: str) -> list[str]:
            ran = subprocess.run([wrapper, sys.executable, "-c", "import json, sys; print(json.dumps(sys.argv[1:]))", *given], env=env, capture_output=True, text=True, check=True)
            return json.loads(ran.stdout)
        feature = 'feature="a b"'
        compiled = flags("--crate-name", "one", "--cfg", feature)
        self.assertEqual(compiled[:4], ["--crate-name", "one", "--cfg", feature])
        self.assertEqual(compiled[4], f"--remap-path-prefix={Path.home()}=~")
        self.assertIn(f"--remap-path-prefix={REPO_ROOT}=", compiled)
        self.assertEqual(len(compiled), 4 + len(nb.paths_of_this_machine()))
        # A question to the compiler and a build script are left as they are.
        for left in (["-vV"], ["--crate-name", "___", "--print=cfg"], ["--crate-name", "build_script_build", "build.rs"]):
            self.assertEqual(flags(*left), left)

    def test_a_library_with_a_path_of_the_machine_is_refused(self) -> None:
        home, inner = Path(os.sep, "home", "someone"), Path(os.sep, "home", "someone", "repo")
        named = b"\0".join(str(folder / "src" / "lib.rs").encode() for folder in (home, inner))
        self.assertEqual(nb.count_paths(named, [home, inner]), 2)
        self.assertEqual(nb.count_paths(b"src/lib.rs", [home, inner, Path(os.sep)]), 0)
        # In an archive the texts of C++ are not those of rustc.
        header = str(home / "skia" / "Header.h").encode()
        self.assertEqual(nb.count_paths(b"\0".join([header, named, header]), [home, inner], ".rs"), 2)
        with tempfile.TemporaryDirectory() as tmp:
            stage = Path(tmp) / "stage"
            stage_dummy_platform(stage, self.matrix, "dotnet", "full", nb.platform_by_rid(self.matrix)["linux-x64"])
            nb.verify_stage(self.matrix, stage, None, "dotnet")
            manifest = stage / "dotnet" / "full" / "linux-x64" / "ferroui-native-manifest.json"
            read = json.loads(manifest.read_text(encoding="utf-8"))
            read["files"][0]["paths_of_the_build"] = 3
            manifest.write_text(json.dumps(read), encoding="utf-8")
            with self.assertRaises(SystemExit):
                nb.verify_stage(self.matrix, stage, None, "dotnet")

    def test_require_rids_fails_when_missing(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            stage = Path(tmp) / "stage"
            plats = nb.platform_by_rid(self.matrix)
            stage_dummy_platform(stage, self.matrix, "dotnet", "full", plats["linux-x64"])
            stage_dummy_platform(stage, self.matrix, "skia", "full", plats["linux-x64"])
            with self.assertRaises(SystemExit):
                nb.verify_stage(self.matrix, stage, "desktop", "both")


if __name__ == "__main__":
    unittest.main()
