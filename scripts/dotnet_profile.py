#!/usr/bin/env python3
"""Builds the library of FerroUI.DotNet with a recording of what an application runs: what never ran is made small, the rest stays fast.

A library with all controls holds far more code than one application uses. rustc can not know which, so it makes all of it for speed: copies of
small functions in their callers, unrolled loops. With a recording (`-C profile-use`) it copies only where it ran. Functions that never ran are
marked for size as well, and of those alone the compiler takes out equal pieces (the machine outliner), so that code that ran has not one more jump.

    python3 scripts/dotnet_profile.py record --folder <folder>    the wrapper for a build that counts
    python3 scripts/dotnet_profile.py run --folder <folder> --library <library that counts>    what is to stay fast: the benchmarks, a start, a window
    python3 scripts/dotnet_profile.py merge --folder <folder>     what its runs wrote becomes <folder>/library.profdata
    python3 scripts/dotnet_profile.py use --folder <folder>       the wrapper for a build with that recording
    python3 scripts/dotnet_profile.py crates --folder <folder>    how much of each crate ran
    python3 scripts/dotnet_profile.py check --folder <folder> --library <library with names>

`record` and `use` print the path of a wrapper: the build is the usual one with RUSTC_WORKSPACE_WRAPPER=<path>. The library that counts writes a file
when its process ends, to where LLVM_PROFILE_FILE says: `LLVM_PROFILE_FILE=<folder>/runs/starts-%m.profraw`. With `%m` in the name each process adds its
counts to that one file; with `%p` as well each would write one with the counters of all functions.

The wrapper is for the members of the workspace alone, and not a flag of Cargo (RUSTFLAGS): with one, the build script of skia-bindings runs again and
builds Skia. Cargo keeps what each wrapper made apart by its path, so each recording has a wrapper of its own. It gives a crate the same identity in both
builds (`-C metadata`), as the names of functions are made from it and a recording is found by name. Build scripts, procedural macros and what those use
are left alone: they unwind, the library does not. A cache of compiled crates (sccache) may not be in front of it: it does not see what is added here.

What the marks mean, for the crate that is linked:
  -hot-cold-split                       marks a function that never ran for size (and would move blocks that never ran out of others),
  -hotcoldsplit-threshold=1000000       but moves no block: that costs a function that ran registers and a call,
  -profile-summary-cold-count=0         and "never" is never. Without it a function that is called once counts as cold, also when it holds the longest loop.
"""

from __future__ import annotations

import argparse
import hashlib
import os
import re
import shutil
import subprocess
import sys
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import symsize  # noqa: E402

RECORDING = "library.profdata"
# The crate that is linked, after which link-time optimization goes over the whole program.
LINKED = "ferroui_avalonia"
MARKS = ("-hot-cold-split=true", "-hotcoldsplit-threshold=1000000")
NEVER = "-profile-summary-cold-count=0"

WRAPPER = """#!/bin/sh
# Written by scripts/dotnet_profile.py: calls rustc for a build that {purpose}.
case $RUSTC_WRAPPER in *sccache*)
  echo "sccache keeps compiled crates by their arguments and does not see those added here: build without it" >&2
  exit 1 ;;
esac
rustc=$1
shift
name= abort= after=
for one in "$@"; do
  case $after in
    --crate-name) name=$one ;;
    -C) [ "$one" = panic=abort ] && abort=1 ;;
  esac
  [ "$one" = -Cpanic=abort ] && abort=1
  after=$one
done
# A question to the compiler, and what runs while the library is built.
[ -n "$abort" ] && [ -n "$name" ] && [ "$name" != ___ ] || exec "$rustc" "$@"
case " {without} " in *" $name "*) exec "$rustc" "$@" ;; esac
# The same names of functions in both builds.
count=$# after=
while [ $count -gt 0 ]; do
  one=$1
  shift
  count=$((count - 1))
  case $after$one in
    -Cmetadata=*) one="${{one%%metadata=*}}metadata=$name-$CARGO_PKG_VERSION" ;;
  esac
  after=
  [ "$one" = -C ] && after=-C
  set -- "$@" "$one"
done
[ "$name" = {linked} ] && set -- "$@"{linked_flags}
exec "$rustc" "$@"{flags}
"""


def quoted(flags):
    """Arguments of rustc as text for the shell, each after a blank."""
    return "".join(" -C '" + flag.replace("'", "'\\''") + "'" for flag in flags)


def write_wrapper(folder: Path, purpose: str, flags, linked_flags=(), without=()) -> Path:
    """The wrapper with these flags, in a folder named after what it does: Cargo makes nothing anew for the same one, and everything for another."""
    text = WRAPPER.format(purpose=purpose, flags=quoted(flags), linked_flags=quoted(linked_flags), without=" ".join(sorted(without)), linked=LINKED)
    digest = hashlib.sha256(text.encode())
    for flag in flags:
        if flag.startswith("profile-use="):
            digest.update(Path(flag.removeprefix("profile-use=")).read_bytes())
    path = folder / f"wrapper-{digest.hexdigest()[:16]}" / "recorded.sh"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")
    path.chmod(0o755)
    return path


def record(folder: Path) -> Path:
    # Where nobody says where to: beside the runs, so that a process of the build adds nothing to them.
    return write_wrapper(folder, "counts what runs", [f"profile-generate={folder / 'elsewhere'}"])


def use(folder: Path, without=()) -> Path:
    recording = folder / RECORDING
    check_readable(recording, folder)
    return write_wrapper(folder, "uses a recording", [f"profile-use={recording}", f"llvm-args={NEVER}"], [f"llvm-args={mark}" for mark in MARKS], without)


# What an application does often or while somebody waits: every operation of the benchmarks, the first window, and a window on the screen that shows each control
# with each theme, scrolls, types, animates and draws with the renderer that ships. Below bindings/dotnet/benchmarks: the project, and what it is called with.
PROGRAMS = (
    ("FerroUI.Avalonia.Budgets", ("sample", "sample.json")),
    ("FerroUI.Avalonia.Budgets/Ours", ("start", "start.txt")),
    ("FerroUI.Avalonia.Tour", ()),
    ("FerroUI.Avalonia.Tour", ("simple",)),
)


def run(folder: Path, library: Path) -> None:
    """Runs the programs with a library that counts. A program that fails has recorded less than it should: that is an error."""
    benchmarks = Path(__file__).resolve().parent.parent / "bindings" / "dotnet" / "benchmarks"
    runs = folder / "runs"
    environment = {**os.environ, "FERROUI_AVALONIA_LIBRARY": str(library.resolve()), "LLVM_PROFILE_FILE": str(runs / "%m.profraw")}
    for project in dict.fromkeys(project for project, _ in PROGRAMS):
        subprocess.run(["dotnet", "build", "-c", "Release", "-v", "q", "-nologo", str(benchmarks / project)], check=True, env={**os.environ, "FERROUI_AVALONIA_LIBRARY": str(library.resolve())})
    for project, arguments in PROGRAMS:
        built = sorted((benchmarks / project / "bin" / "Release").glob(f"*/{Path(project).name}.dll"))
        subprocess.run(["dotnet", str(built[-1]), *arguments], cwd=folder, env=environment, check=True)
    if not any(runs.glob("*.profraw")):
        raise SystemExit(f"{library} does not count: build it with the wrapper of `record`")


def rustc() -> str:
    return os.environ.get("RUSTC", "rustc")


def check_readable(recording: Path, folder: Path) -> None:
    """Fails for a recording this rustc can not read: it only warns, and builds the library as if there were none."""
    source = folder / "readable.rs"
    source.write_text("#![no_std]\npub fn one() -> u32 { 1 }\n", encoding="utf-8")
    done = subprocess.run([rustc(), "--crate-type=rlib", "--emit=metadata,llvm-ir", "-C", "opt-level=1", "-C", f"profile-use={recording}",
                           "--out-dir", str(folder), str(source)], text=True, capture_output=True)
    if done.returncode or "profile" in done.stderr:
        raise SystemExit(f"rustc does not read {recording}; it was merged by a tool for another version of LLVM:\n{done.stderr.strip()}")


def merge_tools():
    """What can merge the runs, those of the version of rustc first. A newer one may write a file rustc can not read: `merge` tries them."""
    found = re.search(r"LLVM version: (\d+)", subprocess.check_output([rustc(), "-vV"], text=True))
    version = int(found.group(1)) if found else 0
    host = re.search(r"host: (\S+)", subprocess.check_output([rustc(), "-vV"], text=True)).group(1)
    root = Path(subprocess.check_output([rustc(), "--print", "sysroot"], text=True).strip())
    places = [os.environ.get("LLVM_PROFDATA", ""), str(root / "lib" / "rustlib" / host / "bin" / "llvm-profdata")]
    for one in (version, version + 1, version - 1):
        places += [f"/opt/homebrew/opt/llvm@{one}/bin/llvm-profdata", f"/usr/lib/llvm-{one}/bin/llvm-profdata"]
    if sys.platform == "darwin":
        places.append(subprocess.run(["xcrun", "-f", "llvm-profdata"], text=True, capture_output=True).stdout.strip())
    places.append(shutil.which("llvm-profdata") or "")
    return [place for place in dict.fromkeys(places) if place and os.access(place, os.X_OK)]


def without_rare(text: str, times: int) -> str:
    """A recording as text in which a function counts as never run when no part of it ran `times` times. The parts are asked and not the calls: a function
    that is called once and goes round often is not rare."""
    kept = []
    for one in text.split("\n\n"):
        lines = one.split("\n")
        if "# Counter Values:" in lines:
            first = lines.index("# Counter Values:") + 1
            after = first + int(lines[lines.index("# Num Counters:") + 1])
            counts = [int(count) for count in lines[first:after]]
            if 0 < max(counts) < times:
                # Without what it called, too: that would be a call to copy into it.
                one = "\n".join(lines[:first] + ["0"] * len(counts))
        kept.append(one)
    return "\n\n".join(kept)


def merge(folder: Path, rare: int = 0) -> str:
    """Makes the recording from the runs, with the first tool whose file rustc reads; returns that tool. What ran less than `rare` times counts as never run."""
    runs = sorted((folder / "runs").glob("*.profraw"))
    if not runs:
        raise SystemExit(f"no run wrote anything to {folder / 'runs'}: LLVM_PROFILE_FILE names the file, and a process that is ended writes none")
    refused = []
    for tool in merge_tools():
        done = subprocess.run([tool, "merge", "-o", str(folder / RECORDING), *map(str, runs)], text=True, capture_output=True)
        if done.returncode:
            refused.append(f"{tool}: {done.stderr.strip()}")
            continue
        if rare:
            text = subprocess.check_output([tool, "merge", "-text", "-o", "-", str(folder / RECORDING)], text=True)
            (folder / "often.proftext").write_text(without_rare(text, rare), encoding="utf-8")
            subprocess.run([tool, "merge", "-o", str(folder / RECORDING), str(folder / "often.proftext")], check=True)
        try:
            check_readable(folder / RECORDING, folder)
        except SystemExit as reason:
            refused.append(f"{tool}: {reason}")
            continue
        return tool
    raise SystemExit("no tool made a recording rustc reads:\n" + "\n".join(refused or ["no llvm-profdata was found; LLVM_PROFDATA names one"]))


def functions(text: str) -> dict[str, bool]:
    """The functions of a recording, as `llvm-profdata show --all-functions --counts` writes them, and whether each ran."""
    found, name = {}, None
    for line in text.splitlines():
        if line.startswith("  ") and not line.startswith("    ") and line.endswith(":"):
            # A function that no other module sees has the name of its own before it.
            name = line.strip()[:-1].rsplit(";", 1)[-1]
        elif name is not None and line.strip().startswith("Block counts:"):
            found[name] = found.get(name, False) or re.search(r"[1-9]", line) is not None
            name = None
    return found


def recorded(folder: Path) -> dict[str, bool]:
    recording = folder / RECORDING
    for tool in merge_tools():
        done = subprocess.run([tool, "show", "--all-functions", "--counts", str(recording)], text=True, capture_output=True)
        if done.returncode == 0:
            return functions(done.stdout)
    raise SystemExit(f"no llvm-profdata reads {recording}")


def crate_of(name: str) -> str:
    """The crate a mangled name begins with; of an implementation (`<T as Trait>`) that of the type."""
    if re.match(r"_?_R", name):
        return symsize.crate_of_v0(name) or "other"
    found = re.match(r"_?_ZN(\d+)", name)
    if found is None:
        return "exported"
    part = name[found.end():found.end() + int(found.group(1))]
    part = re.sub(r"^_?(?:\$LT\$|\$RF\$|\$u5b\$|\$LP\$|mut\$u20\$|dyn\$u20\$|\$BP\$)+", "", part)
    return re.match(r"[A-Za-z0-9_]*", part).group(0) or "other"


def crates(found: dict[str, bool]) -> list[tuple[str, int, int]]:
    """Crate, functions, and how many of them ran."""
    count, ran = Counter(), Counter()
    for name, once in found.items():
        crate = crate_of(name)
        count[crate] += 1
        ran[crate] += once
    return [(crate, number, ran[crate]) for crate, number in count.most_common()]


def check(library: Path, found: dict[str, bool]) -> tuple[int, int]:
    """How many functions of the workspace in the library are in the recording, and how many there are."""
    named = (line.split()[-1] for line in subprocess.check_output(["nm", str(library)], text=True).splitlines() if re.search(r" [tT] _?_(?:ZN|R)", line))
    names = {name for name in named if crate_of(name).startswith("ferroui_")}
    known = {name.lstrip("_") for name in found}
    return sum(name.lstrip("_") in known for name in names), len(names)


def main(arguments=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument("command", choices=("record", "run", "merge", "use", "crates", "check"))
    parser.add_argument("--folder", type=Path, required=True)
    parser.add_argument("--without", default="", help="crates that are built without the recording, with commas between: those it can not judge, as nothing of them can run where it is made")
    parser.add_argument("--rare", type=int, default=0, help="for merge: a function no part of which ran so many times is made small like one that never ran")
    parser.add_argument("--library", type=Path)
    given = parser.parse_args(arguments)
    folder = given.folder.resolve()
    (folder / "runs").mkdir(parents=True, exist_ok=True)
    if given.command == "record":
        print(record(folder))
    elif given.command == "run":
        if given.library is None:
            parser.error("run needs --library")
        run(folder, given.library)
    elif given.command == "merge":
        tool = merge(folder, given.rare)
        found = recorded(folder)
        print(f"{folder / RECORDING}: {len(found)} functions, {sum(found.values())} ran, by {tool}")
    elif given.command == "use":
        print(use(folder, [crate for crate in given.without.split(",") if crate]))
    elif given.command == "crates":
        for crate, number, ran in crates(recorded(folder)):
            print(f"{ran:7} of {number:7} ran  {crate}")
    else:
        if given.library is None:
            parser.error("check needs --library")
        known, number = check(given.library, recorded(folder))
        print(f"{known} of {number} functions of the workspace are in the recording")
        # A crate that got another identity has none of its functions in it.
        return 0 if number and known >= number * 0.9 else 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
