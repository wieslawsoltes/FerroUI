#!/usr/bin/env python3
"""The first start of an application, counted (experiment #806, the two parts left): where the
time to the first frame of a first start goes, and which GPU pipelines it makes in its first
frames that a record of pipelines could have made ahead (docs/porting/desktop-performance.md,
section 8.3.1).

A *first start* is the start of a program file the system has never run: the system checks such
a file before it runs (on macOS about 0.19 s and 8 ms a megabyte, section 9.85). Each round
copies the program to a new folder under a new name, so every round is a first start, and then
starts the same copy once more for the second start beside it.

    python3 scripts/perf/first_start.py target/release/perf-compare-ferroui --env PERF_SCENARIO=patchwork --env PERF_TIER=17
    python3 scripts/perf/first_start.py <program> --rounds 5 --seconds 6 --within 2000

The program prints `PERF first_frame` on its first frame and `PERF fps <n>` once a second with
`PERF_REPORT=1` (the gauntlet sample does both; `--env` passes what else it needs). For each
start the script reports:

- the time from the start of the process to its first frame, and the frames a second over the
  first seconds (the mean of the `PERF fps` lines);
- with `FERROUI_PIPELINE_RECORD` (Skia on Graphite), the pipelines the start made within
  `--within` milliseconds of its first pipeline, by what a record can do about them: `key` (made
  on a draw, and a record would have made it ahead), `left out` (a pipeline Skia does not make
  from a key today: textures through `CoordNormalize`, Skia's own runtime effects), `no key`,
  and those that came from a record already.

The phases of the application's own start by instructions are the start lines of the gate
(`scripts/perf/gate.py`, `startup*` scenes: build, show, first frame). This script gives the
part before the program's own code: the first frame of a first start against that of a second
start of the same file.
"""

from __future__ import annotations

import argparse
import os
import select
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def run_once(program: Path, env: dict[str, str], seconds: float, record: Path | None) -> dict:
    env = {**os.environ, **env, "PERF_REPORT": "1"}
    env.setdefault("PERF_FONTS", str(ROOT / "src/FerroUI.Themes.Material/Assets"))
    if record is not None:
        env["FERROUI_PIPELINE_RECORD"] = str(record)
    started = time.monotonic()
    process = subprocess.Popen([str(program)], cwd=program.parent, env=env, stdout=subprocess.PIPE,
                               stderr=subprocess.DEVNULL)
    first_frame, rates = None, []
    try:
        assert process.stdout is not None
        fd = process.stdout.fileno()
        buffer = b""
        while time.monotonic() - started < seconds and process.poll() is None:
            remaining = max(0.005, min(0.05, seconds - (time.monotonic() - started)))
            ready, _, _ = select.select([fd], [], [], remaining)
            if not ready:
                continue
            chunk = os.read(fd, 65536)
            if not chunk:
                break
            buffer += chunk
            *raw_lines, buffer = buffer.split(b"\n")
            for raw in raw_lines:
                line = raw.decode("utf-8", "replace")
                if first_frame is None and "PERF first_frame" in line:
                    first_frame = time.monotonic() - started
                elif line.startswith("PERF fps "):
                    rates.append(float(line.split()[2]))
    finally:
        process.terminate()
        try:
            process.wait(timeout=10)
        except subprocess.TimeoutExpired:
            process.kill()
    return {"first_frame_s": first_frame, "fps": sum(rates) / len(rates) if rates else None, "rates": rates}


def pipelines(record: Path, within_ms: float) -> dict[str, int]:
    """The pipelines a run made within `within_ms` of its first, by origin and by what its key is
    (the `.txt` beside a record: `<ms> ms  <origin>  <stored>  <label>`)."""
    counts = {"record": 0, "key": 0, "key seen": 0, "left out": 0, "no key": 0}
    labels = Path(str(record) + ".txt")
    if not labels.is_file():
        return counts
    for line in labels.read_text(encoding="utf-8", errors="replace").splitlines():
        parts = line.split(None, 2)
        if len(parts) < 3 or parts[1] != "ms":
            continue
        try:
            ms = float(parts[0])
        except ValueError:
            continue
        if ms > within_ms:
            continue
        rest = parts[2].lstrip()
        origin, _, rest = rest.partition(" ")
        rest = rest.lstrip()
        if origin == "record":
            counts["record"] += 1
            continue
        for stored in ("left out", "key seen", "no key", "key"):
            if rest.startswith(stored):
                counts[stored] += 1
                break
    return counts


def fmt(value, pattern: str) -> str:
    return pattern.format(value) if value is not None else "-"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.split("\n", maxsplit=1)[0])
    parser.add_argument("program", type=Path)
    parser.add_argument("--env", action="append", default=[], help="KEY=VALUE for the program (repeatable)")
    parser.add_argument("--rounds", type=int, default=3)
    parser.add_argument("--seconds", type=float, default=6.0, help="the length of a start")
    parser.add_argument("--within", type=float, default=2000.0, help="the milliseconds of pipelines counted")
    parser.add_argument("--no-pipelines", action="store_true", help="no FERROUI_PIPELINE_RECORD")
    options = parser.parse_args()
    if not options.program.is_file():
        sys.exit(f"{options.program}: no program")
    env = dict(item.split("=", 1) for item in options.env)
    rows = []
    with tempfile.TemporaryDirectory(prefix="ferroui-first-start-") as scratch:
        for round_ in range(options.rounds):
            folder = Path(scratch) / f"round-{round_}-{time.time_ns()}"
            folder.mkdir()
            copy = folder / f"{options.program.name}-{round_}-{time.time_ns()}"
            shutil.copy2(options.program, copy)
            for start in ("first", "second"):
                record = None if options.no_pipelines else folder / f"{start}.fpr"
                result = run_once(copy, env, options.seconds, record)
                result["pipelines"] = pipelines(record, options.within) if record else None
                rows.append((round_ + 1, start, result))
                print(f"round {round_ + 1}, {start} start: first frame {fmt(result['first_frame_s'], '{:.3f}')} s, "
                      f"{fmt(result['fps'], '{:.1f}')} fps", flush=True)
    print()
    print(f"| Round | Start | First frame s | fps | From a record | Made on a draw: key | key seen | left out | no key |")
    print("|---:|---|---:|---:|---:|---:|---:|---:|---:|")
    for round_, start, result in rows:
        counts = result["pipelines"] or {}
        cells = [str(counts.get(name, "-")) for name in ("record", "key", "key seen", "left out", "no key")]
        print(f"| {round_} | {start} | {fmt(result['first_frame_s'], '{:.3f}')} | {fmt(result['fps'], '{:.1f}')} | " + " | ".join(cells) + " |")
    print()
    print(f"Pipelines within {options.within:g} ms of the first. `key`: a record would have made them ahead; "
          "`left out`: Skia does not make them from a key today.")


if __name__ == "__main__":
    main()
