#!/usr/bin/env python3
"""The parts of the official tests that the suites under bindings/dotnet/tests/UpstreamAvalonia leave out, as they use something FerroUI.DotNet does not have
under that name. A file of which a part does not compile comes into the suite as a copy without that part, so that its other tests run.

    python3 scripts/dotnet_left_out.py Controls            compiles the suite with all its files, and leaves out the members with an error, until it compiles
    python3 scripts/dotnet_left_out.py Controls --write    the same, and writes what it found to the project and to `left-out.json` beside it
    python3 scripts/dotnet_left_out.py Controls --parts D  writes the copies to the folder D: the build of the suite calls this (`Parts.targets`)

The first two call `dotnet build` and need what the suite needs. The project is not changed without `--write`: what is left out is given to it (`LeftOut`).
A file without a test that compiles stays out as a whole, as a row of the project. `left-out.json` has the others: the members left out of each, by their type,
their name and the names of their parameters. A type is left out where the error is in its head or in one of its overrides, and a line at the top of the
file as it stands there.
"""

import argparse
import json
import re
import shutil
import subprocess
import sys
import tempfile
from collections import defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import dotnet_unanswered as source  # noqa: E402

SUITES = Path(__file__).resolve().parent.parent / "bindings" / "dotnet" / "tests" / "UpstreamAvalonia"
ROW = re.compile(r'^ *<Compile Remove="([^"]+\.cs)" />\n', re.M)
ERROR = re.compile(r"^\s*(\S.*?\.cs)\((\d+),\d+\): error (\w+\d+: .*?)(?: \[[^\]]*\])?$", re.M)
TEST = re.compile(r"\[[^\]]*\b(?:Fact|Theory)\b")
OVERRIDE = re.compile(r"\s*(?:\[[^\]]*\]\s*)*(?:\w+\s+)*?override\b")
# Properties of the assembly itself: another suite has them too. A row for a folder stays as it is as well.
ALWAYS = "AssemblyInfo.cs"


class Part:
    """A type, a member or a line of a file: its name, where it is, and the parts in it."""

    def __init__(self, name, start, stop, inner=()):
        self.name, self.start, self.stop, self.inner = name, start, stop, list(inner)


def parts_of(text, at=0, end=None, outer=""):
    """The parts of a text that has neither comments nor strings (`plain`)."""
    end = len(text) if end is None else end
    found, start = [], at
    while mark := source.MARK.search(text, at, end):
        sign, place = mark[0], mark.start()
        if sign in "([":
            at = source.closing(text, place)
            continue
        if sign == "=" and re.search(r"\boperator\s*[!=<>]$", text[start:place]):
            at = mark.end()
            continue
        head = source.head_of(text[start:place])
        first = start + len(text[start:place]) - len(text[start:place].lstrip())
        space, kind = source.NAMESPACE.match(head), source.TYPE.search(re.split(r"[(:]", head)[0])
        if sign == ";" and space:
            stop = mark.end()
        elif sign == "{" and space:
            stop = source.closing(text, place)
            found += parts_of(text, place + 1, stop - 1, outer)
        elif sign in "{;" and kind and "=" not in head.split("(")[0]:
            stop = source.closing(text, place) if sign == "{" else mark.end()
            name = f"{outer}.{kind[2]}".lstrip(".")
            found.append(Part(name, first, stop, parts_of(text, place + 1, stop - 1, name) if sign == "{" and kind[1] != "enum" else ()))
        elif sign in ")}]":
            stop = mark.end()
        else:
            stop = source.closing(text, place) if sign == "{" else mark.end() if sign == ";" else source.ends(text, mark.end()) + 1
            # A property may have a value behind its accessors.
            if sign == "{" and (value := re.compile(r"\s*=(?![=>])").match(text, stop)):
                stop = source.ends(text, value.end()) + 1
            member = source.member_of(head, sign, text[place:stop], outer) if outer else None
            name = f"{outer}.{member.name}" + (f"({', '.join(member.parameters)})" if member.form in ("method", "new") else "") if member else " ".join(head.split())
            found.append(Part(name, first, stop))
        at = start = stop
    return found


def part_at(parts, start, stop):
    """The innermost part that has something of a line; the type itself where the line is in none of its members."""
    for one in parts:
        if one.start < stop and start < one.stop:
            return part_at(one.inner, start, stop) or one
    return None


def left_with(parts, start, stop, text):
    """The part that is left out for an error in a line. Nobody misses an override that is gone: its type would compile without it and do something else
    than its tests want, so the type goes with it, and what uses the type does not compile then."""
    part = part_at(parts, start, stop)
    if part is None or not OVERRIDE.match(text, part.start, part.stop):
        return part
    outer = [one for one in parts if one.start < part.start and part.stop < one.stop]
    while inner := [one for one in outer[-1].inner if one.start < part.start and part.stop < one.stop]:
        outer += inner
    return part if tests_in(text[outer[-1].start:outer[-1].stop]) else outer[-1]


def without(text, names):
    """A file without some of its parts: the lines keep their numbers."""
    names = set(names)

    def cut(parts, text):
        for one in parts:
            text = text[:one.start] + re.sub(r"[^\n]", " ", text[one.start:one.stop]) + text[one.stop:] if one.name in names else cut(one.inner, text)
        return text
    return cut(parts_of(source.plain(text)), text)


def tests_in(text):
    """How many members of a file are tests."""
    return len(TEST.findall(source.plain(text)))


def read(file):
    return file.read_text(encoding="utf-8-sig")


def write_parts(folder, project, left):
    """Writes the copies of files without what is left out of them. Errors and stacks name the official file."""
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)
    for at, (name, names) in enumerate(sorted(left.items())):
        file = (project.parent / name).resolve()
        (folder / f"{at}-{file.name}").write_text(f'#line 1 "{file}"\n{without(read(file), names)}', encoding="utf-8")


def compile_with(project, files, left):
    """The errors of the suite without the files of its rows but with parts of some, by file: the lines and what is said of them."""
    with tempfile.TemporaryDirectory() as folder:
        write_parts(Path(folder) / "parts", project, left)
        rows = "".join(f'<Compile Remove="{file}" />' for file in sorted(files))
        given = Path(folder) / "left-out.props"
        given.write_text(f'<Project><ItemGroup>{rows}<Compile Include="{Path(folder).resolve() / "parts"}/*.cs" /></ItemGroup></Project>')
        said = subprocess.run(["dotnet", "build", project, "-c", "Release", "-t:Compile", "-v", "q", "-nologo", f"-p:LeftOut={given}"], capture_output=True, text=True)
    found = defaultdict(list)
    for file, line, error in ERROR.findall(said.stdout):
        found[(project.parent / file).resolve()].append((int(line), error))
    if said.returncode != 0 and not found:
        sys.exit(said.stdout[-3000:] + said.stderr[-1000:])
    return found


def main():
    words = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    words.add_argument("suite")
    words.add_argument("--write", action="store_true")
    words.add_argument("--parts", type=Path)
    asked = words.parse_args()
    project = SUITES / f"FerroUI.Avalonia.{asked.suite}.UpstreamTests" / f"FerroUI.Avalonia.{asked.suite}.UpstreamTests.csproj"
    record = project.parent / "left-out.json"
    if asked.parts:
        write_parts(asked.parts, project, json.loads(record.read_text(encoding="utf-8")) if record.is_file() else {})
        return
    text = project.read_text()
    rows = ROW.findall(text)
    known = {(project.parent / name).resolve(): name for name in rows if not name.endswith(ALWAYS) and "*" not in name}
    left, errors = {name: set() for name in known.values()}, defaultdict(dict)
    while found := compile_with(project, rows, left):
        is_new = False
        for file, lines in found.items():
            if file not in known:
                continue
            name, whole = known[file], read(file)
            starts = [0, *(one.end() for one in re.finditer("\n", whole)), len(whole)]
            text_of_it = source.plain(whole)
            parts = parts_of(text_of_it)
            for line, error in lines:
                part = left_with(parts, starts[line - 1], starts[line], text_of_it)
                if part and part.name not in left[name]:
                    left[name].add(part.name)
                    errors[name][part.name] = f"{line}: {error}"
                    is_new = True
        if not is_new:
            sys.exit("\n".join(["The suite does not compile without them either:", *(f"  {file}:{line}: {error}" for file, lines in found.items() for line, error in lines[:2])]))
        print(f"{sum(map(len, left.values()))} parts left out", file=sys.stderr)
        # What is left of a file without a test helps nobody.
        for name in [name for name, names in left.items() if names and not tests_in(without(read((project.parent / name).resolve()), names))]:
            del left[name]
    back, all_tests, kept_tests = [name for name, names in left.items() if not names], 0, 0
    for name in sorted(known.values()):
        whole = read((project.parent / name).resolve())
        tests, kept = tests_in(whole), tests_in(without(whole, left[name])) if name in left else 0
        all_tests, kept_tests = all_tests + tests, kept_tests + kept
        print(f"{name.split('/tests/')[-1]}: {kept} of {tests} tests", *(f"    {part}  {error[:200]}" for part, error in errors[name].items()), sep="\n")
    print(f"{len(back)} of {len(known)} files compile, {len(left) - len(back)} in part; {kept_tests} of {all_tests} tests")
    if asked.write:
        project.write_text(ROW.sub(lambda row: "" if row[1] in back else row[0], text))
        record.write_text(json.dumps({name: sorted(names) for name, names in sorted(left.items()) if names}, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
