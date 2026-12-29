#!/usr/bin/env python3
"""Multi-platform granular NuGet suite assembler for FerroUI.DotNet.* and FerroUI.SkiaSharp.*.

Reads staged native binaries from `--native-stage` (produced by `scripts/native_build.py`
locally or downloaded from GitHub Actions cross-platform matrix runners) and assembles:

1. Granular per-RID native packages:
   - `FerroUI.DotNet.Native.<rid>` (plus optional slim flavors `FerroUI.DotNet.Native.<Flavor>.<rid>`)
   - `FerroUI.SkiaSharp.Native.<rid>`
   with platform-tailored `buildTransitive/*.targets` (Android `<AndroidNativeLibrary>`,
   iOS `<NativeReference>`, Browser `<NativeFileReference>`, Desktop NativeAOT support),
   `ferroui-native-manifest.json`, and `THIRD-PARTY-NOTICES.txt`.

2. Granular OS-family, Desktop, Runtime (`runtime.json`), and TFM-aware umbrella meta-packages:
   - `FerroUI.{DotNet,SkiaSharp}.Native.{Linux,Windows,macOS,Android,iOS,Browser}`
   - `FerroUI.{DotNet,SkiaSharp}.Native.Desktop`
   - `FerroUI.{DotNet,SkiaSharp}.Native.Runtime` (pure NuGet `runtime.json` RID graph)
   - `FerroUI.{DotNet,SkiaSharp}.Native` (TFM-scoped dependencies + `runtime.json`)
   - Slim flavor meta-packages (e.g. `FerroUI.DotNet.Native.Headless`, `.Vello`, `.Direct2D`, `.Quartz`)

3. Managed bait-and-switch NuGet packages (`.NET 11`):
   - `FerroUI.DotNet` (pure managed core, zero native dependencies)
   - `FerroUI.DotNet.Desktop`, `.Headless`, `.Backends`, `.Crates`
   - `FerroUI.DotNet.Themes.{Fluent,Simple,Extras}`, `.Fonts.Inter`, `.Controls.ColorPicker`
   - Granular platform packages: `FerroUI.DotNet.{LinuxFramebuffer,Android,iOS,Browser}`
   - `FerroUI.SkiaSharp`

Usage:
    python3 scripts/pack_nuget_suite.py --native-stage <dir> --out <nuget_dir>
    python3 scripts/pack_nuget_suite.py --native-stage <dir> --out <nuget_dir> --require-rids desktop
    python3 scripts/pack_nuget_suite.py --native-stage <dir> --out <nuget_dir> --native-only
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path
from xml.sax.saxutils import escape as xml_escape

REPO_ROOT = Path(__file__).resolve().parent.parent
MATRIX_PATH = REPO_ROOT / "bindings" / "native-platforms.json"
DOTNET_ROOT = REPO_ROOT / "bindings" / "dotnet"
SKIA_ROOT = REPO_ROOT / "bindings" / "skia"

CORE_FERRO_ASMS = [
    "FerroUI.DotNet.Interop",
    "FerroUI.MicroCom",
    "FerroUI.Remote.Protocol",
    "FerroUI.Base",
    "FerroUI.Controls",
    "FerroUI.Markup",
    "FerroUI.Markup.Xaml",
    "FerroUI.Dialogs",
    "FerroUI.DesignerSupport",
    "FerroUI.Metal",
    "FerroUI.OpenGL",
    "FerroUI.Vulkan",
    "FerroUI",
]

DESKTOP_FERRO_ASMS = [
    "FerroUI.HarfBuzz",
    "FerroUI.Skia",
    "FerroUI.FreeDesktop",
    "FerroUI.FreeDesktop.AtSpi",
    "FerroUI.X11",
    "FerroUI.Wayland",
    "FerroUI.Win32.Automation",
    "FerroUI.Win32",
    "FerroUI.Native",
    "FerroUI.LinuxFramebuffer",
    "FerroUI.Browser",
    "FerroUI.Desktop",
]

MANAGED_BAIT_RIDS = [
    "linux-x64",
    "linux-arm64",
    "win-x64",
    "win-arm64",
    "osx-arm64",
    "osx-x64",
]


def load_matrix() -> dict:
    return json.loads(MATRIX_PATH.read_text(encoding="utf-8"))


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def discover_stage(stage_root: Path, matrix: dict) -> dict[str, dict[str, dict[str, dict]]]:
    """Returns staged[crate][flavor][rid] = { 'dir': Path, 'manifest': dict }."""
    valid_rids = {p["rid"] for p in matrix["platforms"]}
    staged: dict[str, dict[str, dict[str, dict]]] = {"dotnet": {}, "skia": {}}
    if not stage_root.is_dir():
        return staged
    for ck in ("dotnet", "skia"):
        cdir = stage_root / ck
        if not cdir.is_dir():
            continue
        for fdir in sorted(p for p in cdir.iterdir() if p.is_dir()):
            flavor = fdir.name
            for rdir in sorted(p for p in fdir.iterdir() if p.is_dir()):
                rid = rdir.name
                if rid not in valid_rids:
                    continue
                mpath = rdir / "ferroui-native-manifest.json"
                if not mpath.is_file():
                    raise RuntimeError(f"Staged directory missing manifest: {mpath}")
                manifest = json.loads(mpath.read_text(encoding="utf-8"))
                staged[ck].setdefault(flavor, {})[rid] = {"dir": rdir, "manifest": manifest}
    return staged


def render_per_rid_targets(pkg_id: str, plat: dict, lib_stem: str, staged_files: list[dict]) -> str | None:
    """Generates platform-specific buildTransitive/<PkgId>.targets for Android, iOS, Browser, and Desktop."""
    os_name = plat["os"]
    rid = plat["rid"]

    if os_name == "android":
        abi = plat["android_abi"]
        shared = f"lib{lib_stem}.so"
        return f"""<Project>
  <ItemGroup Condition="'$(TargetPlatformIdentifier)' == 'android' or $([System.String]::Copy('$(TargetFramework)').Contains('-android'))">
    <AndroidNativeLibrary Include="$(MSBuildThisFileDirectory)..\\runtimes\\{rid}\\native\\{shared}"
                          Condition="Exists('$(MSBuildThisFileDirectory)..\\runtimes\\{rid}\\native\\{shared}')">
      <Abi>{abi}</Abi>
      <Link>lib\\{abi}\\{shared}</Link>
    </AndroidNativeLibrary>
  </ItemGroup>
</Project>
"""

    if os_name == "ios":
        static_lib = f"lib{lib_stem}.a"
        # Metal Performance Shaders is used by the drawing with Quartz on Metal alone, and the SDK of the simulator does not have it.
        shaders = ["MetalPerformanceShaders"] if ".Quartz." in pkg_id and not rid.startswith("iossimulator") else []
        frameworks = " ".join(plat["apple_frameworks"] + shaders)
        libraries = " ".join(f"-l{library}" for library in plat["apple_libraries"])
        rid_cond = (
            "$([System.String]::Copy('$(RuntimeIdentifier)').StartsWith('iossimulator'))"
            if rid.startswith("iossimulator")
            else "!$([System.String]::Copy('$(RuntimeIdentifier)').StartsWith('iossimulator'))"
        )
        is_system = f"('$(TargetPlatformIdentifier)' == 'ios' or $([System.String]::Copy('$(TargetFramework)').Contains('-ios'))) and ({rid_cond})"
        # Compiled ahead of time, C# calls the functions themselves, and the linker takes what is called; else they are found by their names.
        linked = f"""
  <PropertyGroup Condition="'$(PublishAot)' == 'true' and {is_system}">
    <FerroUIIsLinked>true</FerroUIIsLinked>
  </PropertyGroup>""" if lib_stem == "ferroui_dotnet" else ""
        return f"""<Project>{linked}
  <ItemGroup Condition="{is_system}">
    <NativeReference Include="$(MSBuildThisFileDirectory)..\\runtimes\\{rid}\\native\\{static_lib}"
                     Condition="Exists('$(MSBuildThisFileDirectory)..\\runtimes\\{rid}\\native\\{static_lib}')">
      <Kind>Static</Kind>
      <SmartLink>true</SmartLink>
      <ForceLoad Condition="'$(FerroUIIsLinked)' != 'true'">true</ForceLoad>
      <Frameworks>{frameworks}</Frameworks>
      <LinkerFlags>{libraries}</LinkerFlags>
    </NativeReference>
  </ItemGroup>
</Project>
"""

    if os_name == "browser":
        static_lib = f"lib{lib_stem}.a"
        return f"""<Project>
  <ItemGroup Condition="'$(TargetPlatformIdentifier)' == 'browser' or '$(RuntimeIdentifier)' == 'browser-wasm' or $([System.String]::Copy('$(TargetFramework)').Contains('-browser'))">
    <NativeFileReference Include="$(MSBuildThisFileDirectory)..\\runtimes\\{rid}\\native\\{static_lib}"
                         Condition="Exists('$(MSBuildThisFileDirectory)..\\runtimes\\{rid}\\native\\{static_lib}')" />
  </ItemGroup>
</Project>
"""

    # Desktop (Linux/Windows/macOS): an application that is compiled ahead of time for this system has the library in it, where the
    # package brings the archive (FerroUI.DotNet.Deploy.targets).
    static_name = next((f["name"] for f in staged_files if f["role"] == "static"), None)
    if static_name and lib_stem == "ferroui_dotnet":
        return f"""<Project>
  <PropertyGroup Condition="'$(PublishAot)' == 'true' and '$(RuntimeIdentifier)' == '{rid}' and '$(FerroUIStaticLibrary)' == ''">
    <FerroUIStaticLibrary>$(MSBuildThisFileDirectory)../static/{rid}/{static_name}</FerroUIStaticLibrary>
  </PropertyGroup>
</Project>
"""
    return None


def make_runtime_json(
    owner_pkg_id: str,
    target_pkg_prefix: str,
    version: str,
    rids: list[str],
    plats_by_rid: dict[str, dict],
) -> dict:
    """Builds an official NuGet `runtime.json` mapping RIDs (and aliases) -> granular native packages."""
    runtimes: dict[str, dict] = {}
    for rid in rids:
        plat = plats_by_rid[rid]
        dep_map = {f"{target_pkg_prefix}.{rid}": version}
        for alias in plat.get("runtime_json_aliases", [rid]):
            runtimes.setdefault(alias, {})[owner_pkg_id] = dep_map
    return {"runtimes": runtimes}


def render_nuspec(
    pkg_id: str,
    version: str,
    description: str,
    dep_groups: dict[str, list[tuple[str, str]]],
    files: list[tuple[str, str]],
    tags: str = "ferroui dotnet xaml ui skiasharp native cross-platform",
) -> str:
    dep_lines: list[str] = []
    if dep_groups:
        dep_lines.append("    <dependencies>")
        for tfm, deps in dep_groups.items():
            dep_lines.append(f'      <group targetFramework="{xml_escape(tfm)}">')
            for dep_id, dep_ver in deps:
                dep_lines.append(
                    f'        <dependency id="{xml_escape(dep_id)}" version="{xml_escape(dep_ver)}" />'
                )
            dep_lines.append("      </group>")
        dep_lines.append("    </dependencies>")
    deps_xml = ("\n" + "\n".join(dep_lines)) if dep_lines else ""

    file_lines = [
        f'    <file src="{xml_escape(src)}" target="{xml_escape(dst)}" />'
        for src, dst in files
    ]
    files_xml = "\n".join(file_lines)

    return f"""<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://schemas.microsoft.com/packaging/2013/05/nuspec.xsd">
  <metadata>
    <id>{xml_escape(pkg_id)}</id>
    <version>{xml_escape(version)}</version>
    <authors>FerroUI Contributors</authors>
    <license type="expression">MIT</license>
    <projectUrl>https://github.com/wieslawsoltes/FerroUI</projectUrl>
    <repository type="git" url="https://github.com/wieslawsoltes/FerroUI" />
    <description>{xml_escape(description)}</description>
    <tags>{xml_escape(tags)}</tags>{deps_xml}
  </metadata>
  <files>
{files_xml}
  </files>
</package>
"""


def pack_nuspec(dotnet_bin: str, pack_host: Path, nuspec_path: Path, config: str, out_dir: Path) -> Path:
    cmd = [
        dotnet_bin,
        "pack",
        str(pack_host),
        "-c",
        config,
        f"-p:NuspecFile={nuspec_path}",
        "-p:NoPackageAnalysis=true",
        "-o",
        str(out_dir),
        "-v",
        "quiet",
        "--nologo",
    ]
    subprocess.run(cmd, cwd=REPO_ROOT, check=True)
    # Extract id & version from nuspec filename (<id>.<version>.nupkg)
    text = nuspec_path.read_text(encoding="utf-8")
    import re

    pid = re.search(r"<id>([^<]+)</id>", text).group(1)  # type: ignore[union-attr]
    pver = re.search(r"<version>([^<]+)</version>", text).group(1)  # type: ignore[union-attr]
    nupkg = out_dir / f"{pid}.{pver}.nupkg"
    if not nupkg.is_file():
        raise RuntimeError(f"Expected packed nupkg not found: {nupkg}")
    return nupkg


def bait_switch_files(root: Path, asm: str, config: str, include_rids: bool = True) -> list[tuple[str, str]]:
    lib_dll = root / "src" / asm / "bin" / config / "net11.0" / f"{asm}.dll"
    ref_dll = root / "src" / asm / "bin" / config / "net11.0" / "ref" / f"{asm}.dll"
    if not lib_dll.is_file() or not ref_dll.is_file():
        raise RuntimeError(f"Missing built managed assembly for {asm}: {lib_dll} / {ref_dll}")
    entries = [
        (str(ref_dll), f"ref/net11.0/{asm}.dll"),
        (str(lib_dll), f"lib/net11.0/{asm}.dll"),
    ]
    if include_rids:
        for rid in MANAGED_BAIT_RIDS:
            entries.append((str(lib_dll), f"runtimes/{rid}/lib/net11.0/{asm}.dll"))
    return entries


def verify_no_upstream_libskiasharp(out_dir: Path) -> None:
    leaks: list[str] = []
    for nupkg in sorted(out_dir.glob("*.nupkg")):
        with zipfile.ZipFile(nupkg, "r") as zf:
            for name in zf.namelist():
                low = name.lower()
                base = Path(low).name
                if "libskiasharp" in low or low.endswith("/skiasharp.dll.so") or "skiasharp.nativeassets" in low:
                    leaks.append(f"{nupkg.name}:{name}")
                if base.startswith("avalonia") or "ferroui_avalonia" in base:
                    leaks.append(f"{nupkg.name}:{name}")
    if leaks:
        raise RuntimeError(f"Disallowed assembly or native library leaked into packed NuGet(s): {leaks}")


def pack_native_family(
    crate_key: str,
    version: str,
    staged_crate: dict[str, dict[str, dict]],
    matrix: dict,
    dotnet_bin: str,
    pack_host: Path,
    config: str,
    out_dir: Path,
    work_dir: Path,
    push_order: list[str],
    pkg_records: list[dict],
) -> dict:
    """Packs all granular per-RID, OS-group, Desktop, Runtime, Flavor, and Umbrella native packages for one crate."""
    crate_info = matrix["crates"][crate_key]
    pkg_prefix = crate_info["package_prefix"]
    lib_stem = crate_info["lib_stem"]
    plats_by_rid = {p["rid"]: p for p in matrix["platforms"]}
    placeholder = work_dir / "_._"
    placeholder.write_bytes(b"")

    def emit_pkg(pkg_id: str, desc: str, dep_groups: dict[str, list[tuple[str, str]]], files: list[tuple[str, str]], tier: str) -> None:
        ns = work_dir / f"{pkg_id}.nuspec"
        ns.write_text(render_nuspec(pkg_id, version, desc, dep_groups, files), encoding="utf-8")
        nupkg = pack_nuspec(dotnet_bin, pack_host, ns, config, out_dir)
        push_order.append(nupkg.name)
        pkg_records.append(
            {
                "id": pkg_id,
                "version": version,
                "file": nupkg.name,
                "tier": tier,
                "crate": crate_key,
                "size_bytes": nupkg.stat().st_size,
                "sha256": sha256_file(nupkg),
                "dependencies": {tfm: [{"id": d[0], "version": d[1]} for d in deps] for tfm, deps in dep_groups.items()},
            }
        )

    # 1. Per-RID granular packages (for every flavor present)
    full_rids: list[str] = []
    flavor_rids: dict[str, list[str]] = {}
    for flavor, rid_map in sorted(staged_crate.items()):
        fdef = matrix["flavors"].get(flavor, {"package_suffix": "", "description": ""})
        suffix = fdef["package_suffix"] if crate_key == "dotnet" else ""
        for rid, entry in sorted(rid_map.items()):
            plat = plats_by_rid[rid]
            rdir: Path = entry["dir"]
            manifest: dict = entry["manifest"]
            pkg_id = f"{pkg_prefix}{suffix}.{rid}"
            files: list[tuple[str, str]] = []
            for fentry in manifest["files"]:
                src = rdir / fentry["name"]
                # Everything in `runtimes` is copied beside the application: an archive a desktop program is linked with stays out of it.
                folder = f"static/{rid}" if fentry["role"] == "static" and plat["desktop"] else f"runtimes/{rid}/native"
                files.append((str(src), f"{folder}/{fentry['name']}"))
            files.append((str(rdir / "ferroui-native-manifest.json"), f"runtimes/{rid}/native/ferroui-native-manifest.json"))
            notices = rdir / "THIRD-PARTY-NOTICES.txt"
            if notices.is_file():
                files.append((str(notices), "THIRD-PARTY-NOTICES.txt"))

            targets_xml = render_per_rid_targets(pkg_id, plat, lib_stem, manifest["files"])
            if targets_xml:
                tpath = work_dir / f"{pkg_id}.targets"
                tpath.write_text(targets_xml, encoding="utf-8")
                files.append((str(tpath), f"buildTransitive/{pkg_id}.targets"))
                files.append((str(tpath), f"build/{pkg_id}.targets"))

            desc = (
                f"Native FerroUI {crate_key} shared-memory C ABI runtime ({flavor} flavor, "
                f"target {plat['rust_target']}) for {rid}."
            )
            emit_pkg(pkg_id, desc, {}, files, tier="native-rid")
            if flavor == "full":
                full_rids.append(rid)
            else:
                flavor_rids.setdefault(flavor, []).append(rid)

    # 2. Slim flavor umbrella packages (FerroUI.DotNet only, e.g., FerroUI.DotNet.Native.Headless)
    for flavor, rids in sorted(flavor_rids.items()):
        fdef = matrix["flavors"][flavor]
        pkg_id = f"{pkg_prefix}{fdef['package_suffix']}"
        rjson_path = work_dir / f"{pkg_id}.runtime.json"
        rjson_path.write_text(
            json.dumps(make_runtime_json(pkg_id, pkg_id, version, rids, plats_by_rid), indent=2) + "\n",
            encoding="utf-8",
        )
        deps = [(f"{pkg_id}.{r}", version) for r in rids]
        emit_pkg(
            pkg_id,
            f"{fdef['description']} (granular umbrella for {', '.join(rids)}).",
            {"net11.0": deps},
            [(str(rjson_path), "runtime.json"), (str(placeholder), "lib/net11.0/_._")],
            tier="native-flavor",
        )

    # 3. Granular OS-family meta-packages (Linux, Windows, macOS, Android, iOS, Browser)
    packed_os_groups: dict[str, str] = {}
    for os_group, gdef in matrix["os_groups"].items():
        present = [r for r in gdef["rids"] if r in full_rids]
        if not present:
            continue
        os_pkg_id = f"{pkg_prefix}.{os_group}"
        deps = [(f"{pkg_prefix}.{r}", version) for r in present]
        tfm = gdef["tfm"]
        dep_groups = {"net11.0": deps}
        if tfm != "net11.0":
            dep_groups[tfm] = deps
        emit_pkg(
            os_pkg_id,
            f"Native FerroUI {crate_key} C ABI runtime packages for {gdef['description']} ({', '.join(present)}).",
            dep_groups,
            [(str(placeholder), "lib/net11.0/_._")],
            tier="native-os",
        )
        packed_os_groups[os_group] = os_pkg_id

    # 4. Desktop umbrella meta-package (all staged desktop OS groups: Linux + Windows + macOS)
    desktop_os_deps = [
        (packed_os_groups[g], version)
        for g, gdef in matrix["os_groups"].items()
        if gdef["desktop"] and g in packed_os_groups
    ]
    desktop_pkg_id: str | None = None
    if desktop_os_deps:
        desktop_pkg_id = f"{pkg_prefix}.Desktop"
        emit_pkg(
            desktop_pkg_id,
            f"Native FerroUI {crate_key} C ABI runtime packages for all desktop platforms ({', '.join(d[0] for d in desktop_os_deps)}).",
            {"net11.0": desktop_os_deps},
            [(str(placeholder), "lib/net11.0/_._")],
            tier="native-desktop",
        )

    # 5. Pure NuGet `runtime.json` RID-graph package (downloads ONLY the targeted `-r <rid>` package!)
    runtime_pkg_id: str | None = None
    if full_rids:
        runtime_pkg_id = f"{pkg_prefix}.Runtime"
        rjson_path = work_dir / f"{runtime_pkg_id}.runtime.json"
        rjson_path.write_text(
            json.dumps(make_runtime_json(runtime_pkg_id, pkg_prefix, version, full_rids, plats_by_rid), indent=2) + "\n",
            encoding="utf-8",
        )
        emit_pkg(
            runtime_pkg_id,
            f"RID-scoped NuGet runtime.json selector for {pkg_prefix}.<rid>: resolves and downloads ONLY the native package matching the target RuntimeIdentifier ({', '.join(full_rids)}).",
            {},
            [(str(rjson_path), "runtime.json"), (str(placeholder), "lib/net11.0/_._")],
            tier="native-runtime",
        )

    # 6. Smart TFM-aware Umbrella Meta-Package (`FerroUI.DotNet.Native` / `FerroUI.SkiaSharp.Native`)
    umbrella_pkg_id: str | None = None
    if full_rids:
        umbrella_pkg_id = pkg_prefix
        rjson_path = work_dir / f"{umbrella_pkg_id}.runtime.json"
        rjson_path.write_text(
            json.dumps(make_runtime_json(umbrella_pkg_id, pkg_prefix, version, full_rids, plats_by_rid), indent=2) + "\n",
            encoding="utf-8",
        )
        dep_groups: dict[str, list[tuple[str, str]]] = {}
        if desktop_pkg_id:
            dep_groups["net11.0"] = [(desktop_pkg_id, version)]
        else:
            dep_groups["net11.0"] = [(p, version) for p in packed_os_groups.values()]

        for os_group, gdef in matrix["os_groups"].items():
            if os_group in packed_os_groups and gdef["tfm"] != "net11.0":
                dep_groups[gdef["tfm"]] = [(packed_os_groups[os_group], version)]

        emit_pkg(
            umbrella_pkg_id,
            f"Zero-config TFM-aware native runtime meta-package for FerroUI {crate_key} (ships prebuilt native binaries for {', '.join(full_rids)} so consumers never compile native code).",
            dep_groups,
            [(str(rjson_path), "runtime.json"), (str(placeholder), "lib/net11.0/_._")],
            tier="native-umbrella",
        )

    return {
        "full_rids": full_rids,
        "flavor_rids": flavor_rids,
        "os_groups": packed_os_groups,
        "desktop_pkg": desktop_pkg_id,
        "runtime_pkg": runtime_pkg_id,
        "umbrella_pkg": umbrella_pkg_id,
    }


def main() -> None:
    ap = argparse.ArgumentParser(description="Assemble multi-platform granular FerroUI NuGet suite")
    ap.add_argument("--native-stage", required=True, help="Directory with staged native binaries from native_build.py")
    ap.add_argument("--out", required=True, help="Output directory for .nupkg files and manifest")
    ap.add_argument("--config", default=os.environ.get("FERRO_CONFIG", "Release"))
    ap.add_argument("--dotnet-version", default=None)
    ap.add_argument("--skia-version", default=None)
    ap.add_argument("--skia-v4-version", default=None)
    ap.add_argument("--dotnet", default=os.environ.get("DOTNET_BIN", "dotnet"))
    ap.add_argument("--require-rids", default=None, help="'desktop', 'all', or comma-separated RIDs required in stage")
    ap.add_argument("--native-only", action="store_true", help="Pack ONLY native & native meta-packages (skip managed build/pack)")
    ap.add_argument("--skia-only", action="store_true", help="Pack ONLY FerroUI.SkiaSharp.* packages")
    ap.add_argument("--skip-managed-build", action="store_true", help="Assume managed .NET assemblies are already built")
    args = ap.parse_args()

    matrix = load_matrix()
    av_version = args.dotnet_version or os.environ.get("FERRO_PACKAGE_VERSION") or matrix["dotnet_package_version"]
    sk_version = args.skia_version or os.environ.get("FERRO_SKIA_PACKAGE_VERSION") or matrix["skia_package_version"]
    sk_v4_version = args.skia_v4_version or os.environ.get("FERRO_SKIA_V4_PACKAGE_VERSION") or matrix.get("skia_v4_package_version", "4.159.0-ferroui.1")

    stage_root = Path(args.native_stage).resolve()
    out_dir = Path(args.out).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)

    staged = discover_stage(stage_root, matrix)

    # Validate required RIDs if specified
    if args.require_rids:
        if args.require_rids == "all":
            req = [p["rid"] for p in matrix["platforms"]]
        elif args.require_rids == "desktop":
            req = [p["rid"] for p in matrix["platforms"] if p["desktop"]]
        else:
            req = [r.strip() for r in args.require_rids.split(",") if r.strip()]
        crates_to_check = ["skia"] if args.skia_only else ["dotnet", "skia"]
        for ck in crates_to_check:
            present = set(staged[ck].get("full", {}).keys())
            missing = [r for r in req if r not in present]
            if missing:
                raise SystemExit(f"Missing required staged RIDs for '{ck}/full': {', '.join(missing)}")

    # Build managed .NET 11 assemblies if needed (v3 default track)
    if not args.native_only and not args.skip_managed_build:
        if args.skia_only:
            print(f"[pack_nuget_suite] Building managed SkiaSharp v3 ({args.config})...", flush=True)
            subprocess.run(
                [args.dotnet, "build", str(SKIA_ROOT / "src" / "SkiaSharp" / "SkiaSharp.csproj"), "-c", args.config, "-p:FerroSkiaApiMajor=3", "-v", "minimal", "--nologo"],
                cwd=REPO_ROOT,
                check=True,
            )
        else:
            print(f"[pack_nuget_suite] Building managed FerroUI.DotNet.slnx ({args.config})...", flush=True)
            subprocess.run(
                [args.dotnet, "build", str(DOTNET_ROOT / "FerroUI.DotNet.slnx"), "-c", args.config, "-p:FerroSkiaApiMajor=3", "-v", "minimal", "--nologo"],
                cwd=REPO_ROOT,
                check=True,
            )

    push_order: list[str] = []
    pkg_records: list[dict] = []

    with tempfile.TemporaryDirectory(prefix="ferroui_nuget_pack_") as tmp:
        work_dir = Path(tmp)

        skia_info = pack_native_family(
            crate_key="skia",
            version=sk_version,
            staged_crate=staged["skia"],
            matrix=matrix,
            dotnet_bin=args.dotnet,
            pack_host=SKIA_ROOT / "packages" / "PackHost.csproj",
            config=args.config,
            out_dir=out_dir,
            work_dir=work_dir,
            push_order=push_order,
            pkg_records=pkg_records,
        )

        av_info = None
        if not args.skia_only:
            av_info = pack_native_family(
                crate_key="dotnet",
                version=av_version,
                staged_crate=staged["dotnet"],
                matrix=matrix,
                dotnet_bin=args.dotnet,
                pack_host=DOTNET_ROOT / "packages" / "PackHost.csproj",
                config=args.config,
                out_dir=out_dir,
                work_dir=work_dir,
                push_order=push_order,
                pkg_records=pkg_records,
            )

        if not args.native_only:
            def emit_managed(pack_host: Path, pkg_id: str, version: str, desc: str, dep_groups: dict[str, list[tuple[str, str]]], files: list[tuple[str, str]], crate_tag: str) -> None:
                # The assemblies contain linked upstream source (bindings/dotnet/links.props), whose license asks for its notice.
                files = [*files, (str(REPO_ROOT / "NOTICE.md"), "THIRD-PARTY-NOTICES.txt")]
                ns = work_dir / f"{pkg_id}.{version}.nuspec"
                ns.write_text(render_nuspec(pkg_id, version, desc, dep_groups, files), encoding="utf-8")
                nupkg = pack_nuspec(args.dotnet, pack_host, ns, args.config, out_dir)
                push_order.append(nupkg.name)
                pkg_records.append(
                    {
                        "id": pkg_id,
                        "version": version,
                        "file": nupkg.name,
                        "tier": "managed",
                        "crate": crate_tag,
                        "size_bytes": nupkg.stat().st_size,
                        "sha256": sha256_file(nupkg),
                        "dependencies": {tfm: [{"id": d[0], "version": d[1]} for d in deps] for tfm, deps in dep_groups.items()},
                    }
                )

            # Managed FerroUI.SkiaSharp v3 (3.119.4-ferroui.1, SkiaSharp.dll v3.119.0.0)
            skia_deps: list[tuple[str, str]] = []
            if skia_info["umbrella_pkg"]:
                skia_deps.append((skia_info["umbrella_pkg"], sk_version))
            skia_targets = [
                (str(SKIA_ROOT / "packages/buildTransitive/FerroUI.SkiaSharp.props"), "buildTransitive/FerroUI.SkiaSharp.props"),
                (str(SKIA_ROOT / "packages/buildTransitive/FerroUI.SkiaSharp.targets"), "buildTransitive/FerroUI.SkiaSharp.targets"),
                (str(SKIA_ROOT / "packages/buildTransitive/FerroUI.SkiaSharp.props"), "build/FerroUI.SkiaSharp.props"),
                (str(SKIA_ROOT / "packages/buildTransitive/FerroUI.SkiaSharp.targets"), "build/FerroUI.SkiaSharp.targets"),
            ]
            skia_files = (
                bait_switch_files(SKIA_ROOT, "FerroUI.SkiaSharp.Interop", args.config)
                + bait_switch_files(SKIA_ROOT, "SkiaSharp", args.config)
                + skia_targets
            )
            emit_managed(
                SKIA_ROOT / "packages" / "PackHost.csproj",
                "FerroUI.SkiaSharp",
                sk_version,
                "100% API- and binary-compatible SkiaSharp 3.119.4 drop-in for .NET 11 backed by FerroUI's optimized shared-memory Skia C ABI v3 (FerroSkiaRing v2) with additive v4/Graphite APIs, multi-platform prebuilt native dependencies, and zero upstream libSkiaSharp.",
                {"net11.0": skia_deps} if skia_deps else {},
                skia_files,
                "skia",
            )

            # Managed FerroUI.SkiaSharp v4 (4.159.0-ferroui.1, SkiaSharp.dll v4.159.0.0 + full Skia Graphite)
            v4_bin = work_dir / "skia_v4_bin"
            v4_obj = work_dir / "skia_v4_obj"
            v4_bin.mkdir(parents=True, exist_ok=True)
            v4_obj.mkdir(parents=True, exist_ok=True)
            print(f"[pack_nuget_suite] Building managed SkiaSharp v4 ({args.config}, FerroSkiaApiMajor=4)...", flush=True)
            subprocess.run(
                [
                    args.dotnet, "build",
                    str(SKIA_ROOT / "src" / "SkiaSharp" / "SkiaSharp.csproj"),
                    "-c", args.config,
                    "--no-dependencies",
                    "-p:FerroSkiaApiMajor=4",
                    f"-p:FerroSkiaOutDir={v4_bin}{os.sep}",
                    f"-p:FerroSkiaIntDir={v4_obj}{os.sep}",
                    "--no-incremental",
                    "-v", "quiet", "--nologo",
                ],
                cwd=REPO_ROOT,
                check=True,
            )
            v4_lib = v4_bin / "SkiaSharp.dll"
            v4_ref = v4_bin / "ref" / "SkiaSharp.dll"
            if not v4_lib.is_file() or not v4_ref.is_file():
                raise RuntimeError(f"Missing built v4 SkiaSharp assembly: {v4_lib} / {v4_ref}")
            v4_skia_entries = [
                (str(v4_ref), "ref/net11.0/SkiaSharp.dll"),
                (str(v4_lib), "lib/net11.0/SkiaSharp.dll"),
            ] + [(str(v4_lib), f"runtimes/{rid}/lib/net11.0/SkiaSharp.dll") for rid in MANAGED_BAIT_RIDS]
            skia_v4_files = (
                bait_switch_files(SKIA_ROOT, "FerroUI.SkiaSharp.Interop", args.config)
                + v4_skia_entries
                + skia_targets
            )
            emit_managed(
                SKIA_ROOT / "packages" / "PackHost.csproj",
                "FerroUI.SkiaSharp",
                sk_v4_version,
                "100% API- and binary-compatible SkiaSharp 4.159.0 drop-in for .NET 11 with full Skia Graphite GPU, SKPathBuilder, SKMesh*, SKWebpEncoder, variable fonts, and FerroUI's optimized shared-memory Skia C ABI v3 (FerroSkiaRing v2), zero upstream libSkiaSharp.",
                {"net11.0": skia_deps} if skia_deps else {},
                skia_v4_files,
                "skia",
            )

            if not args.skia_only and av_info is not None:
                av_host = DOTNET_ROOT / "packages" / "PackHost.csproj"
                av_native_umbrella = av_info["umbrella_pkg"]
                av_os = av_info["os_groups"]
                sk_os = skia_info["os_groups"]

                # 1. FerroUI.DotNet (pure managed core, zero native dependencies)
                core_files: list[tuple[str, str]] = []
                for asm in CORE_FERRO_ASMS:
                    core_files.extend(bait_switch_files(DOTNET_ROOT, asm, args.config))
                core_files.extend(
                    [
                        (
                            str(DOTNET_ROOT / "tools/FerroUI.DotNet.Generators/bin" / args.config / "netstandard2.0/FerroUI.DotNet.Generators.dll"),
                            "analyzers/dotnet/cs/FerroUI.DotNet.Generators.dll",
                        ),
                        (str(DOTNET_ROOT / "packages/buildTransitive/FerroUI.DotNet.props"), "buildTransitive/FerroUI.DotNet.props"),
                        (str(DOTNET_ROOT / "packages/buildTransitive/FerroUI.DotNet.targets"), "buildTransitive/FerroUI.DotNet.targets"),
                        (str(DOTNET_ROOT / "packages/buildTransitive/FerroUI.DotNet.Deploy.targets"), "buildTransitive/FerroUI.DotNet.Deploy.targets"),
                        (str(DOTNET_ROOT / "packages/buildTransitive/FerroUI.DotNet.Markup.xml"), "buildTransitive/FerroUI.DotNet.Markup.xml"),
                        (str(DOTNET_ROOT / "packages/buildTransitive/FerroUI.DotNet.props"), "build/FerroUI.DotNet.props"),
                        (str(DOTNET_ROOT / "packages/buildTransitive/FerroUI.DotNet.targets"), "build/FerroUI.DotNet.targets"),
                        (str(DOTNET_ROOT / "packages/buildTransitive/FerroUI.DotNet.Deploy.targets"), "build/FerroUI.DotNet.Deploy.targets"),
                        (str(DOTNET_ROOT / "packages/buildTransitive/FerroUI.DotNet.Markup.xml"), "build/FerroUI.DotNet.Markup.xml"),
                    ]
                )
                emit_managed(
                    av_host,
                    "FerroUI.DotNet",
                    av_version,
                    "High-performance cross-platform .NET 11 UI framework over FerroUI's shared-memory Rust C ABI (pure managed package; pair with FerroUI.DotNet.Desktop, FerroUI.DotNet.Native, or a granular FerroUI.DotNet.Native.<rid>).",
                    {"net11.0": [("MicroCom.Runtime", "0.11.7")]},
                    core_files,
                    "dotnet",
                )

                # 2. FerroUI.DotNet.Desktop
                desktop_files: list[tuple[str, str]] = []
                for asm in DESKTOP_FERRO_ASMS:
                    desktop_files.extend(bait_switch_files(DOTNET_ROOT, asm, args.config))
                desktop_deps = [("FerroUI.DotNet", av_version)]
                if av_native_umbrella:
                    desktop_deps.append((av_native_umbrella, av_version))
                desktop_deps.append(("FerroUI.SkiaSharp", sk_version))
                desktop_deps.append(("Tmds.DBus.Protocol", "0.94.1"))
                emit_managed(
                    av_host,
                    "FerroUI.DotNet.Desktop",
                    av_version,
                    "Zero-build desktop backends (X11, Wayland, Win32, macOS Native, LinuxFramebuffer, Browser, Skia, HarfBuzz) for FerroUI.DotNet on .NET 11 with prebuilt multi-platform native dependencies and unified FerroUI.SkiaSharp (zero upstream libSkiaSharp).",
                    {"net11.0": desktop_deps},
                    desktop_files,
                    "dotnet",
                )

                # 3. Single-assembly satellites
                satellites = [
                    ("FerroUI.DotNet.Headless", "FerroUI.Headless", "Headless windowing, zero-copy shared-memory framebuffer capture, and input testing for FerroUI.DotNet.", True),
                    ("FerroUI.DotNet.Themes.Fluent", "FerroUI.Themes.Fluent", "Fluent theme for FerroUI.DotNet backed by native ferroui-themes-fluent.", False),
                    ("FerroUI.DotNet.Themes.Simple", "FerroUI.Themes.Simple", "Simple theme for FerroUI.DotNet backed by native ferroui-themes-simple.", False),
                    ("FerroUI.DotNet.Themes.Extras", "FerroUI.DotNet.Themes.Extras", "Additional FerroUI native themes (WinUI 3, Material Design, macOS) for FerroUI.DotNet.", False),
                    ("FerroUI.DotNet.Fonts.Inter", "FerroUI.Fonts.Inter", "Embedded Inter font family for FerroUI.DotNet.", False),
                    ("FerroUI.DotNet.Controls.ColorPicker", "FerroUI.Controls.ColorPicker", "ColorPicker, ColorView, ColorSpectrum, and ColorSlider controls for FerroUI.DotNet.", False),
                    ("FerroUI.DotNet.Backends", "FerroUI.DotNet.Backends", "Direct AppBuilder access to all 12 FerroUI windowing backends and 13 rendering backends.", True),
                    ("FerroUI.DotNet.Crates", "FerroUI.DotNet.Crates", "Complete .NET 11 access to all 184 FerroUI Rust workspace crates (11,391 public types, 29,969 public functions).", True),
                ]
                for pkg_id, asm, desc, with_native in satellites:
                    deps = [("FerroUI.DotNet", av_version)]
                    if with_native and av_native_umbrella:
                        deps.append((av_native_umbrella, av_version))
                    emit_managed(
                        av_host,
                        pkg_id,
                        av_version,
                        desc,
                        {"net11.0": deps},
                        # The font files are resources of this assembly, and their license goes with them.
                        bait_switch_files(DOTNET_ROOT, asm, args.config) + ([(str(REPO_ROOT / "src" / "FerroUI.Fonts.Inter" / "NOTICE.md"), "NOTICE-Inter.md")] if asm == "FerroUI.Fonts.Inter" else []),
                        "dotnet",
                    )

                # 4. Granular platform-specific managed packages (LinuxFramebuffer, Android, iOS, Browser)
                placeholder = work_dir / "_._"
                if "Linux" in av_os:
                    emit_managed(
                        av_host,
                        "FerroUI.DotNet.LinuxFramebuffer",
                        av_version,
                        "Granular LinuxFramebuffer (fbdev/DRM) backend for FerroUI.DotNet with Linux-only native dependencies.",
                        {"net11.0": [("FerroUI.DotNet", av_version), (av_os["Linux"], av_version)]},
                        bait_switch_files(DOTNET_ROOT, "FerroUI.LinuxFramebuffer", args.config),
                        "dotnet",
                    )
                if "Android" in av_os:
                    ad_deps = [("FerroUI.DotNet", av_version), (av_os["Android"], av_version)]
                    if "Android" in sk_os:
                        ad_deps.append((sk_os["Android"], sk_version))
                    ad_tfm = matrix["os_groups"]["Android"]["tfm"]
                    emit_managed(
                        av_host,
                        "FerroUI.DotNet.Android",
                        av_version,
                        "Granular Android backend for FerroUI.DotNet (.NET Android arm64-v8a, armeabi-v7a & x86_64) with prebuilt native libraries.",
                        {ad_tfm: ad_deps, "net11.0": ad_deps},
                        [(str(placeholder), "lib/net11.0/_._")],
                        "dotnet",
                    )
                if "iOS" in av_os:
                    ios_deps = [("FerroUI.DotNet", av_version), (av_os["iOS"], av_version)]
                    if "iOS" in sk_os:
                        ios_deps.append((sk_os["iOS"], sk_version))
                    ios_tfm = matrix["os_groups"]["iOS"]["tfm"]
                    emit_managed(
                        av_host,
                        "FerroUI.DotNet.iOS",
                        av_version,
                        "Granular iOS backend for FerroUI.DotNet (.NET iOS device & Apple Silicon simulator) with prebuilt static native archives.",
                        {ios_tfm: ios_deps, "net11.0": ios_deps},
                        [(str(placeholder), "lib/net11.0/_._")],
                        "dotnet",
                    )
                if "Browser" in av_os:
                    br_deps = [("FerroUI.DotNet", av_version), (av_os["Browser"], av_version)]
                    if "Browser" in sk_os:
                        br_deps.append((sk_os["Browser"], sk_version))
                    br_tfm = matrix["os_groups"]["Browser"]["tfm"]
                    emit_managed(
                        av_host,
                        "FerroUI.DotNet.Browser",
                        av_version,
                        "Granular Browser WebAssembly backend for FerroUI.DotNet (.NET WebAssembly) with prebuilt static native archive.",
                        {br_tfm: br_deps, "net11.0": br_deps},
                        bait_switch_files(DOTNET_ROOT, "FerroUI.Browser", args.config, include_rids=False),
                        "dotnet",
                    )

    verify_no_upstream_libskiasharp(out_dir)

    # Emit SHA256SUMS.txt and nuget-release-manifest.json
    sums_lines = [f"{r['sha256']}  {r['file']}" for r in pkg_records]
    (out_dir / "SHA256SUMS.txt").write_text("\n".join(sums_lines) + "\n", encoding="utf-8")

    release_manifest = {
        "schema_version": 1,
        "dotnet_version": av_version,
        "skia_version": sk_version,
        "skia_v4_version": sk_v4_version,
        "package_count": len(pkg_records),
        "push_order": push_order,
        "skia_native": skia_info,
        "dotnet_native": av_info,
        "packages": pkg_records,
    }
    (out_dir / "nuget-release-manifest.json").write_text(
        json.dumps(release_manifest, indent=2) + "\n", encoding="utf-8"
    )

    print(f"[pack_nuget_suite] Packed {len(pkg_records)} NuGet packages to {out_dir} (0 upstream libSkiaSharp):")
    for r in pkg_records:
        print(f"  [{r['tier']:15s}] {r['file']:62s} ({r['size_bytes'] / 1024:8.1f} KB)")


if __name__ == "__main__":
    main()
