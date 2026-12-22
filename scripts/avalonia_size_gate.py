#!/usr/bin/env python3
"""What keeps the library of FerroUI.Avalonia (`ferroui_avalonia`) from growing back (docs/binary-size.md, section 3.8).

    python3 scripts/avalonia_size_gate.py features          # no build: what each set of features brings
    python3 scripts/avalonia_size_gate.py sizes <stage>     # the libraries of a stage of native_build.py against the recorded sizes
    python3 scripts/avalonia_size_gate.py sizes <stage> --write

- `features`: a library that is loaded at run time has the tables of types, as .NET can ask it for any class, and both loaders of XAML; the
  sets `linked-<system>`, for the static library a program is linked with, have neither those nor whole themes, with which the linker keeps
  every class. The sets `standard-<system>` have one renderer and the two standard themes. The profiles the packages ship do not unwind.
- `sizes`: a library may be 0.5 % larger than recorded in `bindings/avalonia/native/sizes.json`. One that got more than 2 % smaller fails
  too, until its size is recorded: the next change is measured from there. A library without a record is printed, not judged.
"""

import argparse
import json
import os
import subprocess
import sys
import tomllib

from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RECORD = ROOT / "bindings" / "avalonia" / "native" / "sizes.json"
PLATFORMS = ROOT / "bindings" / "native-platforms.json"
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
    kept = EVERY_CLASS & found.get("ferroui-base", set())
    if name.startswith("linked-"):
        return [f"{name}: ferroui-base has {', '.join(sorted(kept))}, which keeps every class"] if kept else []
    faults = [] if kept == EVERY_CLASS else [f"{name}: without {', '.join(sorted(EVERY_CLASS - kept))} .NET finds no class by its number"]
    if name.startswith("standard-") and (extras := EXTRAS & set(found)):
        faults.append(f"{name}: has {', '.join(sorted(extras))}")
    if "markup" not in found.get("ferroui-capi", set()):
        faults.append(f"{name}: without own-markup FerroCrates.LoadNativeMarkup loads nothing")
    return faults


def unwinds(profile: str, profiles: dict) -> bool:
    """Whether a profile of Cargo unwinds at a panic, by itself or as the one it inherits from."""
    settings = profiles.get(profile, {})
    if "panic" in settings:
        return settings["panic"] == "unwind"
    return unwinds(settings["inherits"], profiles) if "inherits" in settings else True


def judge_profiles(platforms: list, profiles: dict) -> list:
    """What is wrong with the profiles the packages ship. The link of a module for the browser needs exceptions, which .NET has."""
    return [f"{platform['rid']}: the profile {platform['profile']} unwinds, which doubles the library"
            for platform in platforms if platform["os"] != "browser" and unwinds(platform["profile"], profiles)]


def judge_size(name: str, size: int, recorded: int) -> str:
    """What is wrong with the size of a library, or nothing."""
    change = f"{name}: {size:,} bytes, recorded {recorded:,} ({(size - recorded) / recorded:+.2%})"
    if size > recorded * (1 + GROWTH):
        return change + ": it grew"
    return change + ": record the smaller size (--write)" if size < recorded * (1 - SHRINK) else ""


def libraries(stage: Path) -> dict:
    """The sizes of the shared libraries of a stage, by platform and flavor."""
    found = {}
    for path in sorted((stage / "avalonia").glob(f"*/*/{MANIFEST}")):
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
        sets = [(f"{kind}-{system}", target) for system, target in SYSTEMS.items() for kind in ("all", "standard", "linked")]
        faults = [fault for name, target in sets for fault in judge_features(name, crates(name, target))]
        profiles = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["profile"]
        faults += judge_profiles(json.loads(PLATFORMS.read_text(encoding="utf-8"))["platforms"], profiles)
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
