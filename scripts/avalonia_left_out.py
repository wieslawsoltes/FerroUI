#!/usr/bin/env python3
"""The files of the official tests that the suites under bindings/avalonia/tests/UpstreamAvalonia leave out, as they use something FerroUI.DotNet does not have
under that name: which of them compile now, and what each of the others still asks for.

    python3 scripts/avalonia_left_out.py Controls            compiles the suite with all its files, and leaves out only those with an error, until it compiles
    python3 scripts/avalonia_left_out.py Controls --write    the same, and takes the files that compile back into the suite

It calls `dotnet build` and needs what the suite needs. The project is not changed without `--write`: what is left out is given to it (`LeftOut`).
"""

import argparse
import re
import subprocess
import sys
import tempfile
from collections import defaultdict
from pathlib import Path

SUITES = Path(__file__).resolve().parent.parent / "bindings" / "avalonia" / "tests" / "UpstreamAvalonia"
LEFT_OUT = re.compile(r'^ *<Compile Remove="([^"]+\.cs)" />\n', re.M)
ERROR = re.compile(r"^\s*(\S.*?\.cs)\((\d+),\d+\): error (CS\d+: .*?)(?: \[[^\]]*\])?$", re.M)
# Properties of the assembly itself: another suite has them too.
ALWAYS = "AssemblyInfo.cs"


def compile_with(project, files):
    """The errors of the suite without some files, by file."""
    with tempfile.NamedTemporaryFile("w", suffix=".props") as given:
        rows = "".join(f'<Compile Remove="{file}" />' for file in sorted(files))
        given.write(f"<Project><ItemGroup>{rows}</ItemGroup></Project>")
        given.flush()
        said = subprocess.run(["dotnet", "build", project, "-c", "Release", "-t:Compile", "-v", "q", "-nologo", f"-p:LeftOut={given.name}"], capture_output=True, text=True)
    found = defaultdict(list)
    for file, line, error in ERROR.findall(said.stdout):
        found[(project.parent / file).resolve()].append(f"{line}: {error}")
    if said.returncode != 0 and not found:
        sys.exit(said.stdout[-3000:] + said.stderr[-1000:])
    return found


def main():
    words = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    words.add_argument("suite")
    words.add_argument("--write", action="store_true")
    asked = words.parse_args()
    project = SUITES / f"FerroUI.Avalonia.{asked.suite}.UpstreamTests" / f"FerroUI.Avalonia.{asked.suite}.UpstreamTests.csproj"
    text = project.read_text()
    known = {(project.parent / name).resolve(): name for name in LEFT_OUT.findall(text) if not name.endswith(ALWAYS)}
    errors = {}
    while found := compile_with(project, [known[file] for file in errors]):
        new = {file: lines for file, lines in found.items() if file in known and file not in errors}
        if not new:
            sys.exit("\n".join(["The suite does not compile without them either:", *(f"  {file}:{lines[0]}" for file, lines in found.items())]))
        errors |= new
    back = sorted(name for file, name in known.items() if file not in errors)
    for file, lines in sorted(errors.items(), key=lambda one: len(one[1])):
        print(f"{Path(known[file]).name}: {len(lines)}", *(f"    {line[:200]}" for line in list(dict.fromkeys(lines))[:4]), sep="\n")
    print(f"{len(back)} of {len(known)} compile:", *(f"    {name.split('/tests/')[-1]}" for name in back), sep="\n")
    if asked.write:
        project.write_text(LEFT_OUT.sub(lambda row: "" if row[1] in back else row[0], text))


if __name__ == "__main__":
    main()
