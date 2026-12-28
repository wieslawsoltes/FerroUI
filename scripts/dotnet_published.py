#!/usr/bin/env python3
"""What a published application of FerroUI.DotNet takes, beside the same application with the official packages.

Three applications (bindings/dotnet/samples): HelloWorld, a window with a text and a button; Contacts, as most applications are, with a menu, a list, fields,
pictures, a dialog and bindings; and EveryControl, one of every control. Each is published in these forms, as an application is, and every file of the
folder is stripped before it is counted:

  portable   the application and its libraries; .NET is on the machine
  trimmed    with a .NET of its own that has what the application uses
  aot        compiled ahead of time into one program, with the native library beside it
  linked     compiled ahead of time, with the native library in the program (`--archive`); beside it the official packages compiled ahead of time

  python3 scripts/dotnet_published.py <folder> --library libferroui_avalonia.dylib --archive libferroui_avalonia.a --run

prints a table in bytes and how many times as large as the official one each is. `--only ours|official` publishes one of the two; what the folder has of
the other from before is in the table, too. `--starts 15` publishes nothing and times the first frame of what the folder has: of copies that are new to the system, and of so many repeated starts. It fails where an
application was not published, and with `--run` where one drew no frame of its window or ended with an error, and `--check <table>` compares with a table that was kept and fails where one of ours
grew by more than 1 %.
"""

import argparse
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SAMPLES = ROOT / "bindings/dotnet/samples"
FORMS = {"portable": ["--no-self-contained"], "trimmed": ["-p:Trim=true"], "aot": ["-p:Aot=true"], "linked": ["-p:Aot=true"]}
PROGRAMS = ("HelloWorld", "Contacts", "EveryControl")
SYMBOLS = {".pdb", ".dbg", ".dwarf"}
NATIVE = {".dylib", ".so", ".dll"}


def is_binary(path: Path) -> bool:
    """Whether a file is a program or a library of this system (not a .dll of .NET, which has nothing to strip)."""
    with path.open("rb") as file:
        return file.read(4) in (b"\xcf\xfa\xed\xfe", b"\xca\xfe\xba\xbe", b"\x7fELF")


def one_processor(path: Path) -> int:
    """What a file takes without its parts for other processors."""
    lipo = shutil.which("lipo")
    if lipo is None or path.open("rb").read(4) != b"\xca\xfe\xba\xbe":
        return path.stat().st_size
    machine = {"arm64": "arm64", "x86_64": "x86_64"}[os.uname().machine]
    thin = path.with_name(path.name + ".thin")
    subprocess.run([lipo, str(path), "-thin", machine, "-output", str(thin)], check=True)
    size = thin.stat().st_size
    thin.unlink()
    return size


def publish(program: str, form: str, is_official: bool, args) -> bool:
    """Publishes one application into `<folder>/<program>-<form>-<ours or official>`, and counts its files; whether it was published."""
    to = args.folder / f"{program}-{form}-{'official' if is_official else 'ours'}"
    shutil.rmtree(to, ignore_errors=True)
    to.with_suffix(".json").unlink(missing_ok=True)
    options = ["-p:Official=true"] if is_official else [f"-p:FerroUIStaticLibrary={args.archive.resolve()}"] if form == "linked" else []
    environment = dict(os.environ)
    if is_official and args.official_packages:
        environment["NUGET_PACKAGES"] = str(args.official_packages)
    if not is_official and args.library:
        environment["FERROUI_AVALONIA_LIBRARY"] = str(args.library.resolve())
    command = ["dotnet", "publish", str(SAMPLES / program / f"{program}.csproj"), "-c", "Release", "--use-current-runtime", *FORMS[form], *options, *args.option, "-o", str(to), "-nologo"]
    log = to.with_suffix(".log")
    done = subprocess.run(command, env=environment, stdout=log.open("w"), stderr=subprocess.STDOUT)
    if done.returncode != 0:
        errors = dict.fromkeys(line.split(" [")[0][-300:] for line in log.read_text().splitlines() if "error" in line)
        print(f"{to.name} was not published:", *list(errors)[:20], sep="\n  ", file=sys.stderr)
        return False
    warnings = {line.split(" [")[0] for line in log.read_text().splitlines() if "warning IL" in line}
    if not is_official and form in ("portable", "trimmed", "aot") and args.library:
        shutil.copy(args.library, to / args.library.name)
    files = {}
    for path in sorted(path for path in to.rglob("*") if path.is_file()):
        if path.suffix in SYMBOLS or ".dSYM" in str(path):
            path.unlink()
            continue
        if is_binary(path):
            subprocess.run(["strip", "-x", str(path)] if sys.platform == "darwin" else ["strip", "--strip-unneeded", str(path)], stderr=subprocess.DEVNULL)
            if sys.platform == "darwin":
                # The system does not start a program whose signature is of another content.
                subprocess.run(["codesign", "--force", "--sign", "-", str(path)], stderr=subprocess.DEVNULL, check=True)
        files[str(path.relative_to(to))] = [path.stat().st_size, one_processor(path), path.suffix in NATIVE and is_binary(path)]
    shown, drawn = run(to / program) if args.run and form != "portable" else ("", 0.0)
    does_start = drawn is not None
    shown += f", drawn after {drawn:.0f} ms" if drawn else ""
    to.with_suffix(".json").write_text(json.dumps({"files": files, "warnings": len(warnings), "shown": shown, "starts": does_start}, indent=1))
    return True


def run(program: Path) -> tuple[str, float | None]:
    """Starts a published application, which closes its window by itself: what it says it showed, and the milliseconds from the start of the process until a frame
    of the open window was drawn."""
    said = program.with_name(f"{program.name}.shown")
    said.unlink(missing_ok=True)
    started = time.time()
    try:
        done = subprocess.run([str(program)], env={**os.environ, "SAMPLE_SHOWN": str(said)}, capture_output=True, text=True, timeout=60)
    except subprocess.TimeoutExpired:
        return "did not end", None
    if not said.exists():
        lines = (done.stdout + done.stderr).strip().splitlines()
        return "drew no frame in ten seconds" if done.returncode == 3 else f"status {done.returncode}: {' | '.join(lines[:3])[:300]}", None
    shown, drawn = said.read_text(encoding="utf-8").rsplit("\n", 1)
    said.unlink()
    return shown, int(drawn) / 1000 - started * 1000


FIRST_STARTS = 5


def starts(folder: Path, programs: list, turns: int) -> tuple[list, bool]:
    """The start of each published application that has a .NET of its own, and whether each of them drew a frame every time. The first start is that of a copy: the
    system has not checked its files yet, as after an installation, though they are not read from the disk. The repeated ones are those of one folder, after a start
    that is not counted. In each turn all have their start, and another one begins, so that what else the machine does and what the one before leaves behind meets all."""
    lines = ["| Application | Published | First start, middle, ms | Repeated, middle, ms | Each first start, ms | Each repeated start, ms |", "|---|---|---:|---:|---|---|"]
    do_all = True
    for program in programs:
        names = [path.name for path in sorted(folder.glob(f"{program}-*")) if (path / program).exists() and "-portable-" not in path.name]
        first, repeated = {name: [] for name in names}, {name: [] for name in names}
        for turn in range(FIRST_STARTS + 1 + turns):
            begins = turn % max(1, len(names))
            for name in names[begins:] + names[:begins]:
                at, is_first = folder / name, turn < FIRST_STARTS
                if is_first:
                    at = folder / f"new-{name}"
                    # Written anew: a copy the file system makes by itself shares the content that was checked.
                    shutil.copytree(folder / name, at, copy_function=lambda source, to: (Path(to).write_bytes(Path(source).read_bytes()), shutil.copymode(source, to)))
                shown, drawn = run(at / program)
                if is_first:
                    shutil.rmtree(at)
                if drawn is None:
                    do_all = False
                    print(f"{name}: {shown}", file=sys.stderr)
                elif turn != FIRST_STARTS:
                    (first if is_first else repeated)[name].append(drawn)
        middle = lambda took: f"{sorted(took)[len(took) // 2]:.0f}" if took else ""
        each = lambda took: ", ".join(f"{one:.0f}" for one in took)
        lines += [f"| {program} | {name.removeprefix(f'{program}-')} | {middle(first[name])} | {middle(repeated[name])} | {each(first[name])} | {each(repeated[name])} |"
                  for name in names if first[name] or repeated[name]]
    return lines, do_all


def read(folder: Path, program: str, form: str, whose: str) -> dict | None:
    """What a form takes: all of it, what is a native library beside the program, and all without the parts for other processors."""
    path = folder / f"{program}-{form}-{whose}.json"
    if not path.exists():
        return None
    known = json.loads(path.read_text())
    sizes = known["files"].values()
    return {"all": sum(size for size, _, _ in sizes), "native": sum(size for size, _, is_native in sizes if is_native), "one": sum(one for _, one, _ in sizes), **known}


def table(folder: Path) -> list:
    lines = ["| Application | Published | FerroUI.DotNet | of it native libraries | Official packages | of it native libraries | for one processor | Factor | Factor, one processor |",
             "|---|---|---:|---:|---:|---:|---:|---:|---:|"]
    for program in PROGRAMS:
        for form in FORMS:
            ours, official = read(folder, program, form, "ours"), read(folder, program, "aot" if form == "linked" else form, "official")
            if ours is None and (official is None or form == "linked"):
                continue
            number = lambda one, key: f"{one[key]:,}" if one else ""
            factor = lambda key: f"{ours['one'] / official[key]:.2f}x" if ours and official else ""
            lines.append(f"| {program} | {form} | {number(ours, 'all')} | {number(ours, 'native')} | {number(official, 'all')} | {number(official, 'native')} | {number(official, 'one')} | {factor('all')} | {factor('one')} |")
    return lines


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("folder", type=Path, help="where the published applications go")
    parser.add_argument("--library", type=Path, help="the native library, for the forms that have it beside the program")
    parser.add_argument("--archive", type=Path, help="the native library as an archive, for `linked`")
    parser.add_argument("--official-packages", type=Path, help="the folder of packages the official ones are taken from")
    parser.add_argument("--only", choices=("ours", "official"))
    parser.add_argument("--program", action="append", choices=PROGRAMS)
    parser.add_argument("--form", action="append", choices=tuple(FORMS))
    parser.add_argument("--option", action="append", default=[], help="an option for dotnet publish")
    parser.add_argument("--run", action="store_true", help="start each application that has a .NET of its own: it opens its window and closes it")
    parser.add_argument("--starts", type=int, default=0, metavar="TURNS", help="publish nothing: time the first frame of what the folder has, of new copies and in so many repeated starts")
    parser.add_argument("--check", type=Path, help="a table that was kept (JSON): fail where one of ours is more than 1 %% larger")
    args = parser.parse_args()
    args.folder = args.folder.resolve()
    args.folder.mkdir(parents=True, exist_ok=True)
    if args.starts:
        lines, do_all = starts(args.folder, args.program or PROGRAMS, args.starts)
        print("\n".join(lines))
        return 0 if do_all else 1
    wrong = []
    for program in args.program or PROGRAMS:
        for form in args.form or FORMS:
            for whose in ("ours", "official"):
                if args.only not in (None, whose) or form == "linked" and (whose == "official" or args.archive is None):
                    continue
                if not publish(program, form, whose == "official", args):
                    wrong.append(f"{program}-{form}-{whose} was not published")
    print("\n".join(table(args.folder)))
    kept = json.loads(args.check.read_text()) if args.check else {}
    for path in sorted(args.folder.glob("*.json")):
        known = json.loads(path.read_text())
        largest = sorted(known["files"].items(), key=lambda file: -file[1][0])[:3]
        print(f"\n{path.stem}: {', '.join(f'{name} {size[0]:,}' for name, size in largest)}; {known['warnings']} warnings of the trimmer" + (f"; {known['shown']}" if known["shown"] else ""), end="")
        size = sum(one[0] for one in known["files"].values())
        if not known.get("starts", True):
            wrong.append(f"{path.stem} does not start: {known['shown']}")
        if size > kept.get(path.stem, size) * 1.01:
            wrong.append(f"{path.stem}: {size:,} bytes, {kept[path.stem]:,} were kept")
    print()
    print("\n".join(wrong), file=sys.stderr)
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
