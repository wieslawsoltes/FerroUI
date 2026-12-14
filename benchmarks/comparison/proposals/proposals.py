#!/usr/bin/env python3
"""The proposals of #822 for the comparison's own FerroUI program, measured the way `compare.py`
measures the program as it is: each proposal is a patch of `ferro-app/src/main.rs`, applied to a
scratch copy of the program, built from the FerroUI of this checkout (`local`) and from the
published crates (`official`), and run by the comparison's harness beside the program as it is.
Nothing in the comparison changes: the copies live in the target folder and are not committed.

    0001-gauntlet-state-in-its-branch.patch  the frame signal first; the data and the state of
                                              the gauntlet only in the gauntlet's branch
    0002-progress-columns-once.patch          a progress bar attaches its two columns once and
                                              sets their widths, instead of parsing and replacing
                                              both definitions every frame
    0003-one-sparkline-series.patch           one series of samples a card update makes both the
                                              line and the area of a sparkline (48 evaluations,
                                              not 96)

    python3 benchmarks/comparison/compare.py build local                       # the program as it is
    python3 benchmarks/comparison/proposals/proposals.py build --sides local --variants 1,2,3,123
    python3 benchmarks/comparison/proposals/proposals.py run --sides local --variants as-is,1,2,3,123 \\
        --scenario gauntlet:16 --rounds 3

A variant is the numbers of its proposals (`123`: all three); `as-is` is the program `compare.py`
built. The arguments after the options go to the comparison's harness, as for `compare.py run`.
Whether to propose a change to the comparison is the owner's decision (#822); this only measures.
"""

import argparse
import re
import shutil
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import compare  # noqa: E402

PATCHES = {
    "1": HERE / "0001-gauntlet-state-in-its-branch.patch",
    "2": HERE / "0002-progress-columns-once.patch",
    "3": HERE / "0003-one-sparkline-series.patch",
}
PATH = re.compile(r'path = "([^"]+)"')


def side_name(side: str, variant: str) -> str:
    return side if variant == "as-is" else f"{side}+{variant}"


def program_name(side: str, variant: str) -> str:
    return f"{compare.SIDES[side][1]}-p{variant}"


def scratch(side: str, variant: str) -> Path:
    return compare.target_dir() / "proposals" / f"{side}-{variant}"


def prepare(side: str, variant: str) -> Path:
    """A scratch copy of the program with the proposals of `variant`, and its manifest."""
    folder = scratch(side, variant)
    if folder.exists():
        shutil.rmtree(folder)
    shutil.copytree(compare.UPSTREAM / "ferro-app" / "src", folder / "src")
    for number in variant:
        if number not in PATCHES:
            sys.exit(f"no proposal {number}: the variants are made of {', '.join(PATCHES)}")
        subprocess.run(["patch", "--quiet", "-p1", "-d", str(folder), "-i", str(PATCHES[number])], check=True)
    manifest, name = compare.SIDES[side]
    text = manifest.read_text()
    # The paths of the manifest point at the same crates from the scratch folder.
    text = PATH.sub(lambda found: f'path = "{(manifest.parent / found.group(1)).resolve().as_posix()}"', text)
    text = text.replace(f'name = "{name}"', f'name = "{program_name(side, variant)}"')
    upstream_main = (compare.UPSTREAM / "ferro-app" / "src" / "main.rs").resolve().as_posix()
    text = text.replace(f'path = "{upstream_main}"', f'path = "{(folder / "src" / "main.rs").as_posix()}"')
    (folder / "Cargo.toml").write_text(text)
    lock = manifest.parent / "Cargo.lock"
    if lock.is_file():
        shutil.copy2(lock, folder / "Cargo.lock")
    return folder / "Cargo.toml"


def build(sides: list[str], variants: list[str]) -> None:
    compare.need_upstream()
    cargo = compare.os.environ.get("FERROUI_CARGO", "cargo")
    for side in sides:
        for variant in variants:
            if variant == "as-is":
                continue
            manifest = prepare(side, variant)
            command = [cargo, "build", "--release", "--manifest-path", str(manifest), "--target-dir", str(compare.target_dir())]
            print(f"[{side_name(side, variant)}] {' '.join(command)}", flush=True)
            if subprocess.run(command).returncode != 0:
                sys.exit(f"[{side_name(side, variant)}] the build failed")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.split("\n", maxsplit=1)[0])
    parser.add_argument("command", choices=["build", "run"])
    parser.add_argument("--sides", default="local", help="local, official, or both (comma separated)")
    parser.add_argument("--variants", default="as-is,123", help="as-is and proposal numbers, e.g. as-is,1,2,3,123")
    parser.add_argument("--diagnostic", action="store_true")
    parser.add_argument("--output", type=Path, default=compare.target_dir() / "proposals" / "runs")
    options, rest = parser.parse_known_args()
    sides = [side.strip() for side in options.sides.split(",") if side.strip()]
    variants = [variant.strip() for variant in options.variants.split(",") if variant.strip()]
    for side in sides:
        if side not in compare.SIDES:
            sys.exit(f"no side {side}: {', '.join(compare.SIDES)}")
    if options.command == "build":
        build(sides, variants)
        return
    # The variants run as sides of `compare.run`: their programs are where `compare.program` looks.
    for side in sides:
        for variant in variants:
            if variant != "as-is":
                compare.SIDES[side_name(side, variant)] = (scratch(side, variant) / "Cargo.toml", program_name(side, variant))
    compare.run([side_name(side, variant) for side in sides for variant in variants], options.diagnostic, options.output, rest)


if __name__ == "__main__":
    main()
