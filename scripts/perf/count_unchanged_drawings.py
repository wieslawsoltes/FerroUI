#!/usr/bin/env python3
"""The count of experiment #821: of the drawings a frame replays, how many did not change for many
frames, and what share of the commands and of the replay they are (docs/porting/desktop-performance.md,
section 8.6). The count decides whether a kept GPU surface for content that rests is built: only
when the settled drawings are more than a third of the replay.

The program is the gauntlet sample (`samples/GauntletBenchmark`) built with its feature `counters`
(`ferroui-base/perf-counters`), which turns on the count of
`src/FerroUI.Base/rendering/composition/server/unchanged_drawings.rs`: with
`FERROUI_UNCHANGED_DRAWINGS` set, the render thread prints a line every 300 frames. This script
runs the scenes of the experiment one after the other, reads those lines and prints the table.

    python3 scripts/perf/count_unchanged_drawings.py --build
    python3 scripts/perf/count_unchanged_drawings.py --scenes patchwork:17,patchwork:20,gauntlet:16 --bands 2,4
    python3 scripts/perf/count_unchanged_drawings.py --program target/release/perf-compare-ferroui --seconds 30

`--settled N` is the frames without a change after which a drawing counts as settled (60 by
default: a second at 60 frames a second). The first report of a run is left out: it holds the
frames before the screen rests. Cargo runs through `FERROUI_CARGO` when it is set.

The share of the replay time is the share of the render thread's recording of the frame. On a
pipelined Skia layer the bands play that recording, so the share of the commands (bytes of
operations) is the best estimate of the share of the band time; both are in the table.
"""

from __future__ import annotations

import argparse
import os
import re
import select
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PACKAGE = "gauntlet-benchmark"
BINARY = "perf-compare-ferroui"
DEFAULT_SCENES = "patchwork:17,patchwork:20,gauntlet:16"
# The decision rule of #821: the kept surface is built only above this share of the band time.
THRESHOLD = 100.0 / 3.0

LINE = re.compile(
    r"unchanged drawings: (?P<frames>\d+) frames, a frame: (?P<drawings>[\d.]+) drawings replayed, "
    r"(?P<settled>[\d.]+) settled \((?P<settled_frames>\d+) frames without a change; (?P<share>[\d.]+) %\); "
    r"bytes of operations (?P<bytes>[\d.]+), settled (?P<settled_bytes>[\d.]+) \((?P<bytes_share>[\d.]+) %\); "
    r"replay (?P<replay_ms>[\d.]+) ms, settled (?P<settled_ms>[\d.]+) ms \((?P<time_share>[\d.]+) %\)"
)


def build(profile: str) -> None:
    cargo = os.environ.get("FERROUI_CARGO", "cargo")
    command = [cargo, "build", "--locked", "-p", PACKAGE, "--features", "counters"]
    if profile != "debug":
        command += ["--profile", profile]
    print(" ".join(command), flush=True)
    subprocess.run(command, cwd=ROOT, check=True)


def program_path(profile: str) -> Path:
    target = Path(os.environ.get("CARGO_TARGET_DIR") or ROOT / "target")
    return target / profile / (BINARY + (".exe" if os.name == "nt" else ""))


def run_scene(program: Path, scenario: str, tier: str, bands: str | None, settled: int, seconds: float) -> list[dict]:
    env = {
        **os.environ,
        "PERF_SCENARIO": scenario,
        "PERF_TIER": tier,
        "FERROUI_UNCHANGED_DRAWINGS": str(settled),
    }
    env.setdefault("PERF_FONTS", str(ROOT / "src/FerroUI.Themes.Material/Assets"))
    if bands:
        env["PERF_BANDS"] = bands
    process = subprocess.Popen([str(program)], cwd=ROOT, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    reports = []
    deadline = time.monotonic() + seconds
    try:
        assert process.stderr is not None
        fd = process.stderr.fileno()
        buffer = b""
        while time.monotonic() < deadline and process.poll() is None:
            remaining = max(0.05, min(0.1, deadline - time.monotonic()))
            ready, _, _ = select.select([fd], [], [], remaining)
            if not ready:
                continue
            chunk = os.read(fd, 65536)
            if not chunk:
                break
            buffer += chunk
            *raw_lines, buffer = buffer.split(b"\n")
            for raw in raw_lines:
                found = LINE.search(raw.decode("utf-8", "replace"))
                if found:
                    reports.append({key: float(value) for key, value in found.groupdict().items()})
    finally:
        process.terminate()
        try:
            process.wait(timeout=10)
        except subprocess.TimeoutExpired:
            process.kill()
    return reports[1:] if len(reports) > 1 else reports


def mean(reports: list[dict], key: str) -> float:
    return sum(report[key] for report in reports) / len(reports) if reports else float("nan")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.split("\n", maxsplit=1)[0])
    parser.add_argument("--build", action="store_true", help="build the sample with `counters` first")
    parser.add_argument("--profile", default="release")
    parser.add_argument("--program", type=Path, help="the program to run (default: the built sample)")
    parser.add_argument("--scenes", default=DEFAULT_SCENES, help="scenario:tier, separated by commas")
    parser.add_argument("--bands", default="", help="band counts of a pipelined Skia frame to run each scene with, e.g. 2,4")
    parser.add_argument("--settled", type=int, default=60, help="frames without a change of a settled drawing")
    parser.add_argument("--seconds", type=float, default=25.0, help="the length of a run (a report every 300 frames)")
    options = parser.parse_args()
    if options.build:
        build(options.profile)
    program = options.program or program_path(options.profile)
    if not program.is_file():
        sys.exit(f"{program}: no program (build it with --build)")
    bands = [value.strip() for value in options.bands.split(",") if value.strip()] or [None]
    rows = []
    for scene in [value.strip() for value in options.scenes.split(",") if value.strip()]:
        scenario, _, tier = scene.partition(":")
        for band in bands:
            print(f"{scene}{f' with {band} bands' if band else ''} for {options.seconds:g} s", flush=True)
            reports = run_scene(program, scenario, tier or "5", band, options.settled, options.seconds)
            rows.append((scene, band or "default", reports))
    print()
    print("| Scene | Bands | Reports | Drawings a frame | Settled | Settled share | Bytes share | Replay ms | Time share | Kept surface |")
    print("|---|---|---:|---:|---:|---:|---:|---:|---:|---|")
    for scene, band, reports in rows:
        if not reports:
            print(f"| {scene} | {band} | 0 | | | | | | | no report: a build with `counters`? |")
            continue
        share = mean(reports, "bytes_share")
        decision = "pays (above a third)" if share > THRESHOLD else "does not pay"
        print(f"| {scene} | {band} | {len(reports)} | {mean(reports, 'drawings'):.1f} | {mean(reports, 'settled'):.1f} | "
              f"{mean(reports, 'share'):.1f} % | {share:.1f} % | {mean(reports, 'replay_ms'):.3f} | "
              f"{mean(reports, 'time_share'):.1f} % | {decision} |")


if __name__ == "__main__":
    main()
