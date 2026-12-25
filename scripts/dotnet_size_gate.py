#!/usr/bin/env python3
"""What keeps the library of FerroUI.DotNet (`ferroui_avalonia`) from growing back (docs/binary-size.md, section 3.8).

    python3 scripts/dotnet_size_gate.py features          # no build: what each set of features brings
    python3 scripts/dotnet_size_gate.py sizes <stage>     # the libraries of a stage of native_build.py against the recorded sizes
    python3 scripts/dotnet_size_gate.py sizes <stage> --write

- `features`: a library that is loaded at run time has the tables of types, as .NET can ask it for any class, and both loaders of XAML; the
  sets `linked-<system>`, for the static library a program is linked with, have neither those nor whole themes, with which the linker keeps
  every class. No set has the typed paths of the declarations, which bindings of .NET never ask for, and only one that loads documents of
  FerroUI has their members a document finds by name. The sets `standard-<system>` have one renderer and the two standard themes, and
  `compact-<system>` those with the classes that have one in .NET alone. The profiles the packages ship do not unwind and optimize the whole program.
- `sizes`: a library may be 0.5 % larger than recorded in `bindings/dotnet/native/sizes.json`. One that got more than 2 % smaller fails
  too, until its size is recorded: the next change is measured from there. A library without a record is printed, not judged.
"""

import argparse
import json
import os
import subprocess
import sys

from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import native_build  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
RECORD = ROOT / "bindings" / "dotnet" / "native" / "sizes.json"
SYSTEMS = {
    "linux": "x86_64-unknown-linux-gnu", "windows": "x86_64-pc-windows-msvc", "macos": "aarch64-apple-darwin",
    "android": "aarch64-linux-android", "ios": "aarch64-apple-ios", "browser": "wasm32-unknown-emscripten",
}
MANIFEST = "ferroui-native-manifest.json"
EVERY_CLASS = {"full-reflection", "full-themes", "type-tables"}
EXTRAS = {"ferroui-vello", "ferroui-quartz", "ferroui-direct2d", "ferroui-themes-winui", "ferroui-themes-material", "ferroui-themes-macos"}
GROWTH, SHRINK = 0.005, 0.02


def crates(features: str, target: str) -> dict:
    """The crates of the library with their features, as Cargo resolves them for a system."""
    tree = subprocess.run(
        [os.environ.get("CARGO", "cargo"), "tree", "--locked", "-e", "normal", "--target", target, "-p", "ferroui-avalonia-native",
         "--no-default-features", "--features", features, "--prefix", "none", "-f", "{p}|{f}"],
        cwd=ROOT, check=True, capture_output=True, text=True).stdout
    found = {}
    for line in tree.splitlines():
        package, _, on = line.partition("|")
        found.setdefault(package.split(" ")[0], set()).update(filter(None, on.removesuffix(" (*)").split(",")))
    return found


def judge_features(name: str, found: dict) -> list:
    """What is wrong with a set of features."""
    base = found.get("ferroui-base", set())
    kept, faults = EVERY_CLASS & base, []
    if "typed-path-metadata" in base:
        faults.append(f"{name}: ferroui-base has typed-path-metadata, 0.9 MB nothing in .NET asks for")
    if "compiled-documents" not in base or ("named-members" in base) != ("markup" in found.get("ferroui-capi", set())):
        faults.append(f"{name}: the members of the declarations do not follow own-markup (compiled-documents, named-members)")
    if name.startswith(("standard-", "compact-")) and (extras := EXTRAS & set(found)):
        faults.append(f"{name}: has {', '.join(sorted(extras))}")
    if name.startswith(("linked-", "compact-")):
        return faults + ([f"{name}: ferroui-base has {', '.join(sorted(kept))}, which keeps every class"] if kept else [])
    if kept != EVERY_CLASS:
        faults.append(f"{name}: without {', '.join(sorted(EVERY_CLASS - kept))} .NET finds no class by its number")
    if "markup" not in found.get("ferroui-capi", set()):
        faults.append(f"{name}: without own-markup FerroCrates.LoadNativeMarkup loads nothing")
    return faults


def judge_profiles(platforms: list, profiles: dict | None = None) -> list:
    """What is wrong with the profiles the packages ship. The link of a module for the browser needs exceptions, which .NET has."""
    faults = []
    for platform in platforms:
        name = f"{platform['rid']}: the profile {platform['profile']}"
        if platform["os"] != "browser" and native_build.profile_setting(platform["profile"], "panic", profiles) != "abort":
            faults.append(f"{name} unwinds, which needs a third more")
        if not native_build.profile_setting(platform["profile"], "lto", profiles):
            faults.append(f"{name} optimizes crate by crate")
    return faults


def judge_size(name: str, size: int, recorded: int) -> str:
    """What is wrong with the size of a library, or nothing."""
    change = f"{name}: {size:,} bytes, recorded {recorded:,} ({(size - recorded) / recorded:+.2%})"
    if size > recorded * (1 + GROWTH):
        return change + ": it grew"
    return change + ": record the smaller size (--write)" if size < recorded * (1 - SHRINK) else ""


def libraries(stage: Path) -> dict:
    """The sizes of the shared libraries of a stage, by platform and flavor."""
    found = {}
    for path in sorted((stage / "dotnet").glob(f"*/*/{MANIFEST}")):
        manifest = json.loads(path.read_text(encoding="utf-8"))
        for file in manifest["files"]:
            if file["role"] == "shared":
                found.setdefault(manifest["rid"], {})[manifest["flavor"]] = file["size_bytes"]
    return found


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("check", choices=("features", "sizes"))
    parser.add_argument("stage", nargs="?", type=Path)
    parser.add_argument("--write", action="store_true", help="record the sizes of the stage")
    options = parser.parse_args()
    if options.check == "features":
        sets = [(f"{kind}-{system}", target) for system, target in SYSTEMS.items() for kind in ("all", "standard", "compact", "linked")]
        faults = [fault for name, target in sets for fault in judge_features(name, crates(name, target))]
        faults += judge_profiles(native_build.load_matrix()["platforms"])
    else:
        if options.stage is None or not (found := libraries(options.stage)):
            parser.error("a stage with libraries (scripts/native_build.py build --out <stage>)")
        record = json.loads(RECORD.read_text(encoding="utf-8")) if RECORD.exists() else {}
        faults = []
        for rid, flavors in found.items():
            for flavor, size in flavors.items():
                recorded = record.get(rid, {}).get(flavor)
                print(f"{rid} {flavor}: {size:,} bytes" + ("" if recorded else ", no record"))
                if options.write:
                    record.setdefault(rid, {})[flavor] = size
                elif recorded and (fault := judge_size(f"{rid} {flavor}", size, recorded)):
                    faults.append(fault)
        if options.write:
            RECORD.write_text(json.dumps(record, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    print("\n".join(faults) or "nothing grew back", file=sys.stderr if faults else sys.stdout)
    return 1 if faults else 0


if __name__ == "__main__":
    sys.exit(main())
