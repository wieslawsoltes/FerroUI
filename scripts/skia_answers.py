#!/usr/bin/env python3
"""Asks every public member of SkiaSharp the same questions twice, in the official package and in FerroUI.SkiaSharp, and compares the answers.

The program is bindings/skia/tests/FerroUI.SkiaSharp.Answers: it is compiled against the official package only and calls each method, property and constructor with
samples it makes itself. The second run has FerroUI's SkiaSharp.dll in the place of the official one.

    python3 scripts/skia_answers.py [--version 4.156.0] [--packages FOLDER] [--out FOLDER] [--only TEXT] [--read] [--check]

--version   the version of the official package (default: 3.119.4); one of 4 is compared with FerroUI's for version 4
--packages  restores the official package from this folder of packages alone, without a network
--out       where the two builds, the two runs and their answers go (default: target/skia-answers)
--only      prints the differences of the members with this text, whole
--read      compares the answers of the last run once more
--check     fails when a member answers otherwise than the official one and bindings/skia/answers.json has no reason for it, or has a reason nobody needs

The library is the one of FERROUI_AVALONIA_LIBRARY or FERROUI_SKIA_LIBRARY. Needs the native part of the official package for this system, so macOS or Windows.
"""

import argparse
import json
import pathlib
import re
import shutil
import struct
import subprocess
import sys
import zlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
SKIA = ROOT / "bindings" / "skia"
PROGRAM = SKIA / "tests" / "FerroUI.SkiaSharp.Answers"
REASONS = SKIA / "answers.json"
NAME = "FerroUI.SkiaSharp.Answers"
# Two versions of Skia blend an edge a little differently: what a part of 4 by 4 pixels may differ in, of 255, and a number in relation to its size.
COLOR, SHARE, STEP = 14, 0.004, 0.03
PART = re.compile(r"px:[0-9a-f]+|-?\d+(?:\.\d+)?(?:e-?\d+)?|[^\d\s-]+|-")


def picture() -> bytes:
    """A PNG of 16 by 16 pixels, the file and the encoded data of the samples."""
    rows = b"".join(b"\0" + bytes(part for x in range(16) for part in (x * 16, y * 16, 40 if x < 8 else 200, 255 if y < 12 else 255 - x * 8)) for y in range(16))

    def chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 16, 16, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")


def build(project: pathlib.Path, *properties: str) -> None:
    run = subprocess.run(["dotnet", "build", str(project), "-c", "Release", "-v", "q", "-nologo", *(f"-p:{one}" for one in properties)], capture_output=True, text=True)
    if run.returncode:
        errors = sorted({line.split(" [")[0] for line in run.stdout.splitlines() if " error " in line})
        sys.exit(f"{project.name} does not compile:\n" + "\n".join(errors[:30] or [run.stdout[-2000:]]))


def answers(folder: pathlib.Path) -> dict[str, str]:
    """Runs the program in a folder; the lines `member#round = answer`."""
    program = folder / (NAME + (".exe" if sys.platform == "win32" else ""))
    run = subprocess.run([str(program)], capture_output=True, text=True, encoding="utf-8", errors="replace")
    (folder.parent / f"{folder.name}.txt").write_text(run.stdout + run.stderr, encoding="utf-8")
    found = dict(line.split(" = ", 1) for line in run.stdout.splitlines() if " = " in line)
    if not found:
        sys.exit(f"the program says nothing in {folder}: {run.stderr[-2000:]}")
    return found


def prepare(out: pathlib.Path, version: str, packages: pathlib.Path | None) -> None:
    program, ours = out / "program", out / "shim"
    # Folders of its own: the builds for one version leave nothing behind for those of the other one.
    build(PROGRAM, f"SkiaSharpVersion={version}", f"BaseIntermediateOutputPath={out / 'program-obj'}/", f"OutputPath={program}/", "AppendTargetFrameworkToOutputPath=false",
          *([f"RestoreSources={packages}"] if packages else []))
    build(SKIA / "src" / "SkiaSharp", f"FerroSkiaApiMajor={version.split('.')[0]}", f"FerroSkiaOutDir={ours}/", f"FerroSkiaIntDir={out / 'shim-obj'}/")
    for name in ("official", "ferroui"):
        folder = out / name
        shutil.copytree(program, folder, dirs_exist_ok=True)
        (folder / "sample.png").write_bytes(picture())
    system = {"darwin": "osx", "win32": "win-x64"}.get(sys.platform, "linux-x64")
    for native in (program / "runtimes" / system / "native").glob("*"):
        shutil.copy2(native, out / "official" / native.name)
    for assembly in ("SkiaSharp.dll", "FerroUI.SkiaSharp.Interop.dll"):
        shutil.copy2(ours / assembly, out / "ferroui" / assembly)


def close(one: str, other: str) -> bool:
    """Whether two answers say the same: the same words, colors and numbers that differ by no more than two versions of Skia do."""
    if one == other:
        return True
    parts, others = PART.findall(one), PART.findall(other)
    return len(parts) == len(others) and all(map(near, parts, others))


def near(one: str, other: str) -> bool:
    if one == other:
        return True
    if one.startswith("px:") and other.startswith("px:"):
        return len(one) == len(other) and all(abs(a - b) <= COLOR for a, b in zip(bytes.fromhex(one[3:]), bytes.fromhex(other[3:])))
    try:
        a, b = float(one), float(other)
    except ValueError:
        return False
    return abs(a - b) <= max(STEP if "." in one + other else 0, SHARE * max(abs(a), abs(b)))


def group(one: str, other: str | None) -> str:
    if other is None:
        return "not asked"
    if other.startswith("throws NotSupportedException"):
        return "refused"
    if other == "the process ended":
        return "ends the process"
    if other.startswith("throws") or other.startswith("no sample"):
        return "throws"
    if one.startswith("throws") or one == "the process ended":
        return "answers where the official one does not"
    return "another answer"


def differences(official: dict[str, str], ferroui: dict[str, str]) -> dict[str, list[tuple[str, str, str | None]]]:
    """The members with another answer: for each the group, what the official package says and what FerroUI's does."""
    found: dict[str, list[tuple[str, str, str | None]]] = {}
    for name, one in official.items():
        other = ferroui.get(name)
        if other is None or not close(one, other):
            found.setdefault(name.rsplit("#", 1)[0], []).append((group(one, other), one, other))
    return found


def main() -> int:
    parser = argparse.ArgumentParser(description="Compares what FerroUI.SkiaSharp and the official package answer.")
    parser.add_argument("--version", default="3.119.4")
    parser.add_argument("--packages", type=pathlib.Path)
    parser.add_argument("--out", type=pathlib.Path, default=ROOT / "target" / "skia-answers")
    parser.add_argument("--only", default="")
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--read", action="store_true")
    options = parser.parse_args()
    options.out = options.out.resolve()
    if options.read:
        official, ferroui = (dict(line.split(" = ", 1) for line in (options.out / f"{name}.txt").read_text(encoding="utf-8").splitlines() if " = " in line) for name in ("official", "ferroui"))
    else:
        options.out.mkdir(parents=True, exist_ok=True)
        prepare(options.out, options.version, options.packages)
        official, ferroui = answers(options.out / "official"), answers(options.out / "ferroui")
    found = differences(official, ferroui)
    reasons = json.loads(REASONS.read_text(encoding="utf-8")) if REASONS.exists() else {}
    members = {name.rsplit("#", 1)[0] for name in official}
    print(f"{len(members)} members asked, {len(members) - len(found)} answer as the official ones, {len(found.keys() & reasons.keys())} differ with a reason, {len(found.keys() - reasons.keys())} without")
    groups: dict[str, list[str]] = {}
    for name, answers_of in sorted(found.items()):
        if options.only and options.only not in name or not options.only and name in reasons:
            continue
        groups.setdefault(answers_of[0][0], []).append(name)
    for title, names in sorted(groups.items(), key=lambda item: -len(item[1])):
        print(f"\n{title}: {len(names)}")
        for name in names:
            print(f"  {name}")
            for _, one, other in found[name] if options.only else found[name][:1]:
                cut = None if options.only else 260
                print(f"      official: {one[:cut]}\n      FerroUI:  {(other or 'nothing')[:cut]}")
    idle = sorted(reasons.keys() - found.keys())
    for name in idle:
        print(f"nobody needs the reason of {name}")
    return 1 if options.check and (found.keys() - reasons.keys() or idle) else 0


if __name__ == "__main__":
    sys.exit(main())
