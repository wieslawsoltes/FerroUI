#!/usr/bin/env python3
"""The local performance gate: the frame cost of the gauntlet and the still wall and the
TreeDataGrid benchmarks, of a base commit against the working tree, measured on this machine.

    python3 scripts/perf/gate.py
    python3 scripts/perf/gate.py --base origin/main --rounds 3 --markdown target/perf-gate.md
    python3 scripts/perf/gate.py --only gauntlet
    python3 scripts/perf/gate.py --only tdg --tdg-filter VirtualizationBenchmarks
    python3 scripts/perf/gate.py --only counters
    python3 scripts/perf/gate.py --only capi
    python3 scripts/perf/gate.py --only capi --quick --capi-filter frames/,signals/
    python3 scripts/perf/gate.py --only browser --browser-site target/browser/control-catalog-browser
    python3 scripts/perf/gate.py --only window --window-device android
    python3 scripts/perf/gate.py --only window --window-device ios --device-id <simulator>
    python3 scripts/perf/gate.py --base-dir ../ferroui-base

The base (default: the merge-base of HEAD with origin/main) is checked out, detached, in a git
worktree of its own under the scratch folder (default: `ferroui-gate-scratch` beside the
checkout; reused between runs), and built there with a target folder of its own; the candidate is
this checkout as it is, uncommitted changes included, built with another target folder. Both are
built first, then measured alternately for `--rounds` rounds, so that both sides see the same
machine; the side that goes first changes from round to round (base, candidate; candidate, base;
...), so that neither is always the one measured after the other. A metric is the median of its
rounds.

What is over its tolerance is measured again, alternately and only its scenes and classes, until
each side has `CONFIRM_ROUNDS` rounds, and is reported when the rounds of the two sides lie apart.
`--max-rounds` is the end of that, and is never less than what a loss needs to be told: a line that
is over its tolerance and did not get its rounds would be `NOT MEASURED`, which is no pass either. That holds for the counts (the instructions of each thread and of each part of
a start, the frames that were drawn, the memory) and for the times. A time of a scene whose
instructions are counted fails the gate as `REGRESSED (time)` when it is also more than
`TIME_TOLERANCE` over that of the base and by more than the scatter of its scene (`scatter`): that is
a loss no count sees, on the GPU, behind a lock, in the memory caches. What is less than that is a
remark, `slower (time alone)`: main against main has such lines in every run. Where nothing is
counted (the window and the browser suite, the C ABI, a system that does not count instructions) a
time decides by its median, and is measured again as long as it is over its tolerance by less than
the spread of its own rounds.

A number of a scene that no count confirms, the time of the device, the wall time, a late frame, is
held against how far main lies from itself (`SCATTER`). What is over that is measured again on both
sides in turns, `CONFIRM_ROUNDS` times, and those rounds decide: the median is still over it, and
the gate fails. When the rounds of one side lie further apart than that, the machine was too busy to
tell: the line says `NOT MEASURED`, and the gate fails as well, since it has not seen what it is for.

With `--batch` (the gate of a batch of stacks, docs/porting/desktop-performance.md, section 8.1)
the frame scenes are timed in 3 rounds and the micro-benchmarks are measured once, because their
instructions decide: a line that takes more is measured again alone, up to `CONFIRM_ROUNDS` rounds,
and a time that moved with the same instructions is a warning and does not fail the gate. The first round of
the base's micro-benchmarks is kept by commit and toolchain under `<scratch>/base-cache`, and the
next batch on that base does not measure it again.

With `--release` (the gate before a release) everything is measured in `CONFIRM_ROUNDS` rounds with
the profile that ships, and a micro-benchmark that takes more than `RELEASE_TIME_TOLERANCE` longer
in every one of them fails the gate although it takes the same instructions.

A scene the base does not have is held against its first count (`FIRST_COUNTS`), which
`--keep-first-counts` writes beside the scenes with the commit it was counted at.

What is measured (see docs/porting/desktop-performance.md, section 8.1):

- the frame gate, `samples/GauntletBenchmark/tests/frame_gate.rs`, and the frame benchmarks, on
  each of the surfaces of `--surface` (`SURFACES`; a scene of another surface than the framebuffer
  has its name before it, `[metal] gauntlet/16`): per scene the instructions a frame retires on
  every thread of the process, without those of the benchmark itself (`instructions`), and then
  each part of them, the UI thread (`ui_instructions`), the render thread (`render_instructions`),
  the threads that draw the bands (`bands_instructions`) and all the others (`rest_instructions`);
  the milliseconds a frame of the UI thread, of the render thread and of wall time, and the frames
  that were drawn (`pictures`), from its `GATE {...}` lines. Where a device draws, also the time it
  drew a frame (`device_ms_per_frame`, or the wait for it where it does not say), the command
  buffers and the render passes it was given, and at the pace of a display (`[metal, paced]`) the
  frames that came late. On these surfaces the cycles of the two threads (`ui_cycles`,
  `render_cycles`) are judged in the place of their milliseconds, which follow the pace of the
  processor as well;
- the starts (`startup/...`), of a process that finds nothing another one kept: every run of the gate
  has an empty folder for the pipelines the framework keeps, so nothing depends on what ran before and
  nothing is left among the caches of the user. On Metal each is started five times in one folder as
  well: the second start is held against that of the base, and the fifth against the second of the
  same side, in its instructions and in what the folder has then (`fifth start over the second`);
- the operations (`operations`, `tests/FerroUI.FrameBenchmarks/tests/operations.rs`): one change, one
  burst or one start in a tree of a size and of four times that size, the instructions of an
  operation on each of the two threads, what it left allocated, and its scaling pairs;
- the TreeDataGrid benchmarks, `tests/FerroUI.TreeDataGrid.Benchmarks`, and the framework
  benchmarks, `tests/FerroUI.Benchmarks`: the median time of one operation of every benchmark,
  from the tables of the harness (`ferroui-benchmarks`, `harness.rs`), and, where the harness
  counts them, the instructions the processor retires for it. Each class of benchmarks runs in a
  process of its own. A time over its tolerance whose instructions are not is reported as
  `slower (time alone)` and fails nothing: the work is the same, and the time is that of where
  this build put the code and the data, or of the machine. Before a release (`--release`) it fails
  when every round is more than `RELEASE_TIME_TOLERANCE` over: what comes back in every round of the
  build that ships is what its users get;
- the scaling pairs (`scaling/...`): for a benchmark of `trees::Scaling` and of
  `layout_subsystem::ScrollContent` that is measured at a size and at four times that size, the
  instructions at the larger size over those at the smaller. A cost linear in the size has 4 or
  less; a pair over 4.6 regressed (`REGRESSED (scaling)`), unless the base is over it as well
  (`over its limit (as the base)`: a finding that is there already).

- the C ABI (`capi`; docs/c-abi.md, section 13.5): the call-overhead benchmark of the crate
  `ferroui-capi` (`benches/call_overhead.rs`, the `bench` profile, without default features, so
  without Skia) and its C twin (`samples/CApi/call_overhead.c`, built by `make bench-build`
  against the library in release with the tables of types, in a target folder of its own beside
  the side's). Each case prints its median of 9 samples of one operation (`CAPI {...}` lines);
  a metric is the time through the ABI (`capi/<group>/<case>`, `capi-c/<group>/<case>` from C)
  with the factors of the micro-benchmarks. A pair (`pair/<case>`) is a generated function and
  the hand-written function of the same shape, measured in one run: the generated one over the
  hand-written one regresses beyond 1 + the tolerance times the factor (and the floor), unless
  the base is over it as well (`over its limit (as the base)`). The C twin needs `make` and a C
  compiler (not on Windows); without them the Rust benchmark alone is measured. Both programs
  are built with the Cargo features of the areas of the ABI each side has (`capi_features`: what
  the areas of its model name and its `ferroui-capi` declares), so that the cases of an area
  behind a feature are measured; a side without them builds as before.

What is checked without a measurement, on the candidate alone and once (`counters`): the tests
that assert how much work an operation does, read from the framework's performance counters
(`COUNTER_CHECKS`). The counters exist only with the feature `perf-counters`, which no other
automated check turns on, so the assertions of these tests run here. A test that fails fails the
gate.

What is checked and measured in a browser, only when asked for (`--only browser`, or `browser`
in a list; never part of `all`): what a page switch of the ControlCatalog site costs in headless
Chromium, by `scripts/browser/navigation-cost.mjs` (desktop-performance.md, section 9.56). The
gate does not build browser sites: `--browser-site` names the candidate's, a folder made by
`scripts/build-browser.sh control-catalog-browser` or the address of a deployed site (with the
query that keeps its frames on the thread of the page, `?Threads=false`). The masks every switch
uploads are checked against the budget of the script, on the candidate alone and once: they do
not depend on the machine, and a switch over its budget fails the gate. With `--browser-base-site`
(a folder or an address as well) the two sites are also measured alternately like every other
suite: the masks, their pixels and the time to the first painted frame of each switch.

The window suite on a device (`--window-device android` or `ios`; an Android emulator or device
that runs, an iOS simulator that is booted; `--device-id` when there is more than one): the gate
builds the host of the frame benchmarks of each side for the device
(`tests/FerroUI.FrameBenchmarks.Android`, `tests/FerroUI.FrameBenchmarks.iOS`), packages it with
the script of the platform, installs both under application ids of their own and starts each
scene with the command of the platform (`am start`, `simctl launch`); the `PERF` lines come from
the log of the device or the console of the process. The first frames of Android are timed by
the clock of the device, from the start of the process, and each side begins its scenes with a
launch that is not measured (an application started after another one starts later). Android
needs ANDROID_HOME (the SDK), as `scripts/android/env.sh` does.

Where this script is not in a git checkout (a machine that gets a copy of the sources, made for
example by `scripts/windows/vm-sync.sh`), or with `--base-dir` in any case, the base is a source
tree as it is: nothing is checked out, and each side is named by the commit its copy says it was
made from. The gate runs on macOS, Linux and Windows; the window suite needs a display (on Linux
`xvfb-run -a` gives one). See docs/porting/desktop-performance.md, section 8.2, and
docs/release.md, section 8.4: the gate on every platform, before a release.

When the frame gate, the frame benchmarks or the operations of the base are not those of the
candidate (or it has none), the candidate's are copied into the base worktree (and made members of
its workspace when they are not), so that both sides run the same benchmark code; the output says
so.

Cargo runs through the command in the environment variable FERROUI_CARGO when it is set (a
wrapper that serialises builds, for example), else `cargo`. Only the Python standard library is
used. Exit status: 0 when no metric regressed by more than its tolerance, 1 when one did (or a
benchmark failed on the candidate), 2 when a build or a run failed.
"""

from __future__ import annotations

import argparse
import contextlib
import datetime
import hashlib
import json
import math
import os
import platform
import queue
import re
import shlex
import shutil
import statistics
import subprocess
import sys
import tempfile
import threading
import time
from collections.abc import Callable, Iterator
from dataclasses import dataclass, field, replace
from pathlib import Path

# --- what is run ----------------------------------------------------------------------------------

GATE_PACKAGE = "gauntlet-benchmark"
GATE_SAMPLE = Path("samples/GauntletBenchmark")
GATE_TEST = GATE_SAMPLE / "tests" / "frame_gate.rs"
TDG_PACKAGE = "ferroui-treedatagrid-benchmarks"
# FerroUI's own regression benchmarks, apart from the ports of other frameworks' benchmarks (the
# gauntlet follows the comparison's benchmark and is synced with it): the scenes of the frame
# benchmarks, timed headless and in a desktop window, and the micro-benchmarks of the framework's
# tree mechanics (category `trees` of `tests/FerroUI.Benchmarks`), of element construction, of
# text blocks measured and arranged at two widths, of text blocks whose text changes, of the
# bidirectional algorithm at two lengths of each shape of text and of the queue of the dispatcher.
FRAMES_PACKAGE = "ferroui-frame-benchmarks"
FRAMES_CRATE = Path("tests/FerroUI.FrameBenchmarks")
FRAMES_BINARY = "frame-benchmarks"
FRAMEWORK_PACKAGE = "ferroui-benchmarks"
FRAMEWORK_CRATE = Path("tests/FerroUI.Benchmarks")
FRAMEWORK_FILTER = (
    "trees::,layout_subsystem::,styling_subsystem::,property_subsystem::,declarative::,threading::,"
    "animations::KeyframeAnimationBenchmark,"
    "layout::ElementConstructionBenchmark,"
    "text::TextBlockConstraintBenchmark,text::TextBlockChangingTextBenchmark,"
    "text::BidiScalingBenchmark,"
    "rendering::ImageCacheScrolling,"
    "themes::FirstWindowBenchmark"
)
# The categories of the framework benchmarks a base has to have to be measured with its own copy
# of them; a base without one of them is measured with the candidate's.
FRAMEWORK_CATEGORIES = ("trees", "layout_subsystem", "styling_subsystem", "property_subsystem", "threading")
# The scenes the window suite opens, and how long each runs.
WINDOW_SCENES = ["text", "list", "transforms", "wall", "lines"]
# The scenes of the PDF control's GPU page textures (#1757), run only when `--window-scenes` names
# them: the frame benchmarks are then built with their feature `pdf`, which needs a linked PDFium
# (`FERROUI_PDFIUM_DIR`, docs/pdf.md section 6). `pdf-scroll` and `pdf-zoom` draw heavy pages from
# their textures, `pdf-scroll-vector` and `pdf-zoom-vector` from their drawing commands; the cache
# is adopted where the first two are faster than their twins on every backend measured.
PDF_SCENE_PREFIX = "pdf-"
PDF_SCENES = ["pdf-scroll", "pdf-scroll-vector", "pdf-zoom", "pdf-zoom-vector"]
PDF_FEATURE = "pdf"

TEST_ARGS = ["--ignored", "--nocapture", "--test-threads=1"]

# The C ABI (docs/c-abi.md, section 13.5): the call-overhead benchmark of the crate, which runs in
# the `bench` profile whatever `--profile` says, and its C twin. A side whose benchmark does not
# print the lines of the gate (`CAPI_PROTOCOL`, a base from before it) is measured with the
# candidate's benchmark code.
CAPI_PACKAGE = "ferroui-capi"
CAPI_BENCHES = Path("src/FerroUI.CApi/benches")
CAPI_SAMPLE = Path("samples/CApi")
CAPI_C_FILES = (CAPI_SAMPLE / "call_overhead.c", CAPI_SAMPLE / "Makefile")
CAPI_CSHARP_PROJECT = CAPI_SAMPLE / "csharp" / "call_overhead" / "call_overhead.csproj"
CAPI_PROTOCOL = "CALL_OVERHEAD_GATE"
CAPI_BENCH = ["bench", "-p", CAPI_PACKAGE, "--no-default-features", "--bench", "call_overhead"]
CAPI_C_CARGO_FLAGS = "--release --no-default-features --features type-tables"
CAPI_MANIFEST = Path("src/FerroUI.CApi/Cargo.toml")
CAPI_MODEL = Path("bindings/model/ferroui-api.json")

# The variables of the benchmark harness that list the selected benchmarks and that run one class
# of them (`tests/FerroUI.Benchmarks/harness.rs`).
BENCH_LIST = "FERROUI_BENCH_LIST"
BENCH_CLASS = "FERROUI_BENCH_CLASS"
# The suites of the harness. Each class of their benchmarks runs in a process of its own: a
# benchmark starts from the heap, the caches and the threads the benchmarks before it in the
# process left, and the same benchmark of the same build differed by a third between two processes
# that had run the hundred and more before it (`trees::Propagation.font_family`: 1.82 and 1.40 ms)
# where it is within a few percent after the benchmarks of its class alone.
HARNESS_SUITES = ("framework", "tdg")
# The rounds each side has before a count, a picture, a memory or a time of a counted scene fails the gate: a line that is over its tolerance after the first rounds is
# measured again alone (its scene, the benchmarks of its class). Two sides of the same build, drawn from recorded rounds of main,
# are reported in 2 to 7 gates of a hundred, most of them for a memory.
CONFIRM_ROUNDS = 5
# The first counts of the scenes that the base of a gate does not have, by what counted them (`counting_build`), each with
# the commit it was counted at. Written by `--keep-first-counts`, once: a count that is there is not replaced, so what a scene takes more later is seen.
FIRST_COUNTS = Path("tests/FerroUI.FrameBenchmarks/first-counts.json")
# The frames a scene measures, and those before them, when nothing else is said (`GATE_FRAMES`, `GATE_WARMUP`; the defaults of the benchmarks).
FRAMES, WARM_UP = 240, 60

# The tests of the frame benchmarks (`cargo test ... -- --list --ignored`). Each runs in a process
# of its own: a start is the start of a process that has built nothing yet, and a scene leaves
# the heap and the caches of the process in a state that moves what is measured after it. A
# scene of the start (thousands of elements) moved the build of the `text` scene by a seventh,
# and a scene of the frames the build of the one after it by as much as two thirds when the two
# sides left the allocator in different states (a side that has fewer composition objects frees
# other blocks). What a scene is measured after is then the same on both sides: nothing.
FRAMES_TEST = ["test", "-p", FRAMES_PACKAGE, "--release", "--test", "frames", "--"]
# The operations (`tests/FerroUI.FrameBenchmarks/tests/operations.rs`), each in a process of its own as well. They are counted and not timed,
# so one round is enough: what it finds is counted again (`CONFIRM_ROUNDS`).
OPERATIONS_TEST = ["test", "-p", FRAMES_PACKAGE, "--release", "--test", "operations", "--"]
OPERATIONS_SOURCE = FRAMES_CRATE / "tests" / "operations.rs"
# The scenes of the gauntlet, each in a process of its own for the same reason: the threads that draw the bands of one scene are still there in the next.
GATE_TESTS = ["test", "-p", GATE_PACKAGE, "--release", "--test", "frame_gate", "--"]
# The suites whose tests are listed and run one by one, by the command that runs them.
SCENE_SUITES = {"gauntlet": GATE_TESTS, "frames": FRAMES_TEST, "operations": OPERATIONS_TEST}

# The tests that assert counts of work (`ferroui_base::diagnostics::perf_counters`), each a
# package, the features that compile the counters in, and the filter of its tests. Their
# assertions are skipped without the feature, so the gate runs them with it: deterministic, on
# the candidate only, once.
COUNTER_CHECKS = [
    ("ferroui-base", "perf-counters", "style_work"),
    ("ferroui-base", "perf-counters", "composition_work"),
    ("ferroui-controls", "perf-counters", "composition_work"),
]

SUITES = {
    # Not measured: `run_counter_checks`.
    "counters": {"build": [], "run": []},
    "gauntlet": {
        "build": ["test", "-p", GATE_PACKAGE, "--release", "--test", "frame_gate", "--no-run"],
        # Every scene in one process; the gate runs them one by one (`SCENE_SUITES`).
        "run": ["test", "-p", GATE_PACKAGE, "--release", "--test", "frame_gate", "--", *TEST_ARGS],
    },
    "tdg": {
        "build": ["test", "-p", TDG_PACKAGE, "--release", "--lib", "--no-run"],
        "run": ["test", "-p", TDG_PACKAGE, "--release", "--lib", "run_benchmarks", "--", *TEST_ARGS],
    },
    "frames": {
        "build": ["test", "-p", FRAMES_PACKAGE, "--release", "--test", "frames", "--no-run"],
        # Not one run: each test in a process of its own (`run_frames`).
        "run": [],
    },
    "operations": {
        "build": ["test", "-p", FRAMES_PACKAGE, "--release", "--test", "operations", "--no-run"],
        "run": [],
    },
    "framework": {
        "build": ["test", "-p", FRAMEWORK_PACKAGE, "--release", "--lib", "--no-run"],
        "run": ["test", "-p", FRAMEWORK_PACKAGE, "--release", "--lib", "run_benchmarks", "--", *TEST_ARGS],
    },
    # Not run through cargo: the binary is started once per scene (`run_window`).
    "window": {
        "build": ["build", "-p", FRAMES_PACKAGE, "--release", "--bin", FRAMES_BINARY],
        "run": [],
    },
    # Not run through cargo and not built here: `run_browser` on a site that exists.
    "browser": {"build": [], "run": []},
    # The Rust benchmark through cargo, the C twin built by make and started (`run_capi`).
    "capi": {"build": [*CAPI_BENCH, "--no-run"], "run": CAPI_BENCH},
}
ALL_SUITES = ["counters", "gauntlet", "frames", "operations", "framework", "tdg", "capi", "window"]
# The hosts of the frame benchmarks on a device, which the window suite runs with `--window-device`:
# the package and its folder, and what the gate needs to start the application and to read it.
ANDROID_PACKAGE = "ferroui-frame-benchmarks-android"
ANDROID_CRATE = Path("tests/FerroUI.FrameBenchmarks.Android")
ANDROID_TARGETS = {
    "arm64-v8a": "aarch64-linux-android",
    "armeabi-v7a": "armv7-linux-androideabi",
    "x86_64": "x86_64-linux-android",
}
ANDROID_ACTIVITY = "org.ferroui.android.FerroMainActivity"
# The tag of the log the Android host writes the `PERF` lines with.
ANDROID_TAG = "ferroui-frames"
# How long the launch lasts with which a side begins its scenes on a device (`warm_device`).
DEVICE_WARM_SECONDS = 3.0
# The tag the activity manager of Android says with that it started a process (`Start proc`).
ANDROID_SYSTEM_TAG = "ActivityManager"
IOS_PACKAGE = "ferroui-frame-benchmarks-ios"
IOS_CRATE = Path("tests/FerroUI.FrameBenchmarks.iOS")
IOS_BINARY = "frame-benchmarks-ios"
IOS_TARGET = "aarch64-apple-ios-sim" if platform.machine() == "arm64" else "x86_64-apple-ios"
DEVICE_CRATES = {"android": ANDROID_CRATE, "ios": IOS_CRATE}
# The application id of a side on a device is this with the name of the side: both stay installed.
DEVICE_APPLICATION = "org.ferroui.framebenchmarks"
# The file a copy of the sources made by `scripts/windows/vm-sync.sh` names its commit in.
TREE_COMMIT_MARK = ".vm-sync-commit"
# Suites that are run only when `--only` names them: they need something the gate does not make.
OPT_IN_SUITES = ["browser"]
BROWSER_SCRIPT = Path("scripts/browser/navigation-cost.mjs")

# --- tolerances -----------------------------------------------------------------------------------
#
# A metric regresses when the candidate's median exceeds the base's by more than
# `--tolerance` times the metric's factor below, and by more than the metric's floor (a change
# smaller than the floor is below what the measurement resolves, whatever its share).
#
# - UI thread and wall time of a frame: the factor 1. The frame gate averages hundreds of frames
#   of a deterministic workload on the CPU (raster Skia), so a few percent is a real change.
# - The three times are those of a frame the surface received (`presented_frames`): the loop of
#   the benchmark does not wait for the display, and a frame of the clock that commits nothing
#   costs the render thread close to nothing. A side that presents fewer of its frames would
#   look faster by the frames it did not draw, and a side that needs two frames of the clock,
#   with two layouts, for one picture would not show it in its UI thread time
#   (desktop-performance.md, section 9.46).
# - Render thread: 1.5. The render thread runs beside the UI thread and its time moves with
#   where the scheduler puts the two threads (performance or efficiency cores) and with the state
#   of Skia's glyph caches when the measured window starts.
# - TreeDataGrid benchmarks: 2 (3 for operations under 100 ns). The gate runs the harness with
#   short iterations (`--tdg-iterations`, `--tdg-min-iteration-ms`) in a new process per run;
#   from one process to the next the layout of the heap and of the code alone moves a benchmark
#   by several percent, and the shortest operations are within reach of the timer and the loop.

FRAME_FACTORS = {"ui_ms_per_frame": 1.0, "render_ms_per_frame": 1.5, "wall_ms_per_frame": 1.0,
                 # On the surfaces of a GPU: how long the device drew a frame, where it says so, else the part of the render time a frame
                 # waited for the device (`frame_times`).
                 "device_ms_per_frame": 1.5, "device_wait_ms_per_frame": 1.5}
FRAME_FLOOR_MS = 0.05
# - A time of a scene whose instructions are counted says alone what no count sees (the GPU, a lock another thread holds, a cache that misses), and it
#   scatters: on a busy machine the rounds of one build lie 30 % apart, on a quiet one 4 to 9 %. It fails the gate only with `CONFIRM_ROUNDS` rounds of each
#   side that lie apart, this much over the base, and by more than the `scatter` of the scene in those same rounds.
TIME_TOLERANCE = 0.10
# - The time of a micro-benchmark whose instructions are the same, before a release: where a build puts its code and its data moves such a time as well, and
#   by as much as that in single rounds, so every round has to be over it, of `CONFIRM_ROUNDS` or more. In every other gate it is a warning.
RELEASE_TIME_TOLERANCE = 0.10
# - The instructions a frame retires on every thread together, and those of each part of them
#   (`THREAD_INSTRUCTIONS`): 1 %, whatever `--tolerance` is, and 3,000 instructions: a build
#   counted twice differs by up to 0.6 % on the render thread and by up to 2,449 instructions on the UI thread. The floor of the times hid 5 microseconds a frame on the UI thread of the biggest
#   still screen, and the instructions of the whole process hid them too, because the render thread
#   retires hundreds of times as many. The rounds of the two sides have to lie apart (`is_apart`).
THREAD_TOLERANCE = 0.01
THREAD_FLOOR = 3_000.0
# - What the device is given for a frame: the command buffers and the render passes in them, each a count. They are the same in every run.
DEVICE_COUNTS = {"device_commits_per_frame": " device_commits", "device_passes_per_frame": " device_passes"}
DEVICE_COUNT_TOLERANCE = 0.01
DEVICE_COUNT_FLOOR = 0.05
# - The numbers of a scene that no count confirms, on the surfaces beside the framebuffer: how far apart two runs of one and the same program lie,
#   which is main counted against itself, by the name of the number; its share of the median, and the least it is. What is within it is no change, what
#   is over it is measured again (`measured_row`).
#   PROVISIONAL: these are assumed and not measured yet. A gate that fails on one of them alone says no more than that until they are.
SCATTER: dict[str, tuple[float, float]] = {
    "ui_ms_per_frame": (0.05, 0.05),
    "render_ms_per_frame": (0.05, 0.05),
    "ui_cycles": (0.05, 50_000.0),
    "render_cycles": (0.05, 50_000.0),
    "device_ms_per_frame": (0.05, 0.05),
    "device_wait_ms_per_frame": (0.10, 0.05),
    "wall_ms_per_frame": (0.05, 0.05),
    "wall_p95_ms": (0.10, 0.20),
    "wall_p99_ms": (0.20, 0.50),
    "worst_window_ms": (0.10, 0.25),
    "build_ms": (0.10, 0.5),
    "show_ms": (0.10, 0.5),
    "first_frame_ms": (0.10, 0.5),
    "startup_ms": (0.05, 0.5),
    # Of the measured frames, which are 240: a count.
    "late_frames": (0.0, 3.0),
    "missed_refreshes": (0.0, 3.0),
}
# - The pointer alone: what a scene in which the pointer moves counts over the same scene without it (`<scene>+pointer` minus `<scene>`). A
#   content that became cheaper hides a pointer that became dearer. The difference of two counts has the noise of both: 10 %, 5,000, and the
#   share either count may move by (`THREAD_TOLERANCE`), which decides on the render thread, whose frame is hundreds of times the pointer.
POINTER = "+pointer"
POINTER_TOLERANCE = 0.10
POINTER_FLOOR = 5_000.0
# - The parts of a start, counted once a run over every thread (`START_INSTRUCTIONS`): runs of one build lie within 0.5 % on a quiet machine and
#   within 3 % on a busy one, but for single rounds: a part has to rise by more than its `scatter` as well.
START_TOLERANCE = 0.03
START_FLOOR = 50_000.0
# - What a start leaves in the folder for the next one, in bytes: the same pipelines take the same room.
KEPT_TOLERANCE = 0.03
KEPT_FLOOR = 65_536.0
# - The operations, which are counted one by one (`tests/operations.rs`): beside what one of them takes on each of the two threads, the one that
#   took the most (what is done once in a while), the instructions of the start of the content, how often the UI thread was woken and the render
#   thread was asked for a frame in all of them (both zero in a window in which nothing happens), the bytes the shown content holds, those by which
#   the allocated memory grows with an operation, and those that are left when the content has gone. A field of their line, the share it may rise by,
#   the floor and the unit.
OPERATION_COUNTS = {
    "ui_most": (0.05, 20_000.0, "count"),
    "render_most": (0.05, 50_000.0, "count"),
    "start_ui_instructions": (0.01, 50_000.0, "count"),
    "start_render_instructions": (0.02, 50_000.0, "count"),
    "woken": (0.0, 0.0, "count"),
    "ticks": (0.0, 0.0, "count"),
    "held_bytes": (0.01, 65_536.0, "bytes"),
    "growth_bytes": (0.10, 1_024.0, "bytes"),
    "left_bytes": (0.10, 262_144.0, "bytes"),
}
# - What the count of an operation follows (`follows` of its line), at its largest size over its smallest: a `change` costs the same in
#   every content, up to this share and floor; what is done to the whole of it grows with the size, up to `SCALING_TOLERANCE` more.
CHANGE_TOLERANCE = 0.25
CHANGE_FLOOR = 10_000.0
# - Over-time frame distribution metrics emitted by the Cranpose / frame gate (`tests/frame_gate.rs`):
#   averages alone hide periodic frame drops, cache/atlas eviction cliffs, and progressive slowdowns
#   (e.g. `patchwork/17`). Tail percentiles and rolling bursts gate against regressions in frame
#   stability alongside the mean.
OVERTIME_FACTORS = {
    "wall_p95_ms": (1.5, 0.20),
    "wall_p99_ms": (2.0, 0.50),
    "worst_window_ms": (1.5, 0.25),
}
# Progressive over-time slowdown (late-quarter mean / early-quarter mean) and hitch rate
# (% of frames > max(2 * p50, p50 + 4 ms)).
DRIFT_RATIO_LIMIT = 1.25
DRIFT_DELTA_MIN = 0.05
DRIFT_FLOOR_MS = 0.50
SPIKE_PCT_LIMIT = 3.0
SPIKE_PCT_DELTA = 2.0
# - The start of a scene (the frame benchmarks): its build, its show (first layout, recording
#   and commit) and, for the scenes of the start, the time from the show to the first frame are
#   measured once a run, so a round has one sample of each: 1.5 for the parts, 1 for their sum.
STARTUP_FACTORS = {"build_ms": 1.5, "show_ms": 1.5, "first_frame_ms": 1.5, "startup_ms": 1.0}
STARTUP_FLOOR_MS = 0.5
# - The memory a scene of the start adds to the process (resident megabytes): what the allocator
#   returns to the system moves the parts, their sum less: 2 for the parts, 1 for their sum, and a
#   megabyte is not a change.
MEMORY_FACTORS = {"build_mb": 2.0, "show_mb": 2.0, "first_frame_mb": 2.0, "startup_mb": 1.0,
                  # The memory the process holds after the measured frames of a scene.
                  "frames_mb": 2.0,
                  # What the measured frames added to it: what is kept of every frame shows here long
                  # before it is a share of the memory of the process.
                  # The system takes memory back when it is short of it, and gives it again: a round of
                  # ten has twice the growth of the others.
                  "footprint_growth_mb": 6.0,
                  # What the second half of them added (`late_growth`): a scene that fills its caches
                  # levels off, one that keeps something of every frame does not.
                  "late_growth_mb": 12.0}
MEMORY_FLOOR_MB = 1.0
# The share a memory may rise by whatever `--tolerance` is: two rounds of the frames of a scene differ by less than 1 %, but for the few scenes
# whose memory has two sizes, so it has to rise by more than its `scatter` as well.
MEMORY_LIMITS = {"frames_mb": 0.02}
MEMORY_FLOORS_MB = {"frames_mb": 2.0, "footprint_growth_mb": 2.0, "late_growth_mb": 1.5}
# - The sizes of the objects an element is made of (`SIZES {...}`): exact, so any growth is one.
SIZE_FACTOR = 0.0
SIZE_FLOOR_BYTES = 0.0
# - The window suite: a desktop process per scene on the GPU backend. Frame times move with the
#   display and the compositor of the system (and stop at the display's rate), the first frame
#   with the state of the disk and the shader caches: 2 for both.
WINDOW_FACTOR = 2.0
WINDOW_FRAME_FLOOR_MS = 0.5
WINDOW_FIRST_FRAME_FLOOR_MS = 20.0
# - The browser suite: the masks a page switch uploads and their pixels are counts of a
#   deterministic route, the same from run to run but for a frame more or less of an animation:
#   5 (a quarter with the default tolerance), and more than a few masks. The time to the first
#   painted frame is that of a software rasteriser in a headless browser: 10, and 50 ms.
BROWSER_COUNT_FACTOR = 5.0
BROWSER_MASKS_FLOOR = 8.0
BROWSER_MASK_PIXELS_FLOOR = 250_000.0
BROWSER_TIME_FACTOR = 10.0
BROWSER_TIME_FLOOR_MS = 50.0
TDG_FACTOR = 2.0
TDG_SHORT_FACTOR = 3.0
TDG_SHORT_NS = 100.0
TDG_FLOOR_NS = 2.0
# - The instructions of a benchmark operation (the harness reads them where the system counts
#   them): 2 %, whatever `--tolerance` is, and more than one instruction. They do not move with
#   the machine or with where a build puts the code: of 336 pairs of runs of the same build the
#   median difference was 0.01 % and the largest 0.74 %. A benchmark over this tolerance does more
#   work, whatever its time says; a benchmark whose time is over its tolerance and whose
#   instructions are not does the same work in more time. A few benchmarks count differently
#   from one process to the next (the order of a hash table follows a seed the process draws:
#   `Propagation.styles_changed` counted 13.70 to 14.51 million in four runs of one build), so
#   the instructions are over their tolerance only when every round of the candidate also
#   counted more than every round of the base, `CONFIRM_ROUNDS` of each.
INSTRUCTIONS_TOLERANCE = 0.02
INSTRUCTIONS_FLOOR = 1.0
# - A scaling pair: one benchmark of the classes below at a size and at `SCALING_FACTOR` times that
#   size (its only parameter, as in `Tiles=1000` and `Tiles=4000`), each one whole operation. The
#   metric is the instructions at the larger size over those at the smaller, and its limit is the
#   factor and 15 % more (4.6): a cost linear in the size has the factor or less (the fixed part
#   of an operation does not grow), one that grows with the size times its logarithm has 4.8 at
#   these sizes, a quadratic one 16. A pair over its limit regressed, unless the base is over it
#   too and the candidate is not further over it than the tolerance of the instructions: that is
#   a finding the base has already, shown in the table and not held against the candidate.
SCALING_CLASSES = ("trees::Scaling", "layout_subsystem::ScrollContent", "declarative::Leaving")
SCALING_FACTOR = 4
SCALING_TOLERANCE = 0.15
# - The C ABI: the times of the cases are those of micro-benchmarks (`tdg_metric`: 2, 3 under
#   100 ns, and 2 ns). A pair of a generated function and the hand-written function of the same
#   shape is measured in one process, one right after the other, so its ratio does not move with
#   the machine as the times do: its limit is 1 + the tolerance times the factor of the
#   hand-written time, and a generated function slower by less than the floor is the same.


@dataclass
class Metric:
    """One number of a run, lower is better."""

    key: str
    unit: str  # "ms", "ns", "MB", "bytes" or "count"
    factor: float
    floor: float
    # A count of work: the share it may rise by, whatever `--tolerance` is. `None` for what is measured.
    limit: float | None = None
    # Of an operation: its name with the surface before it, its size and what its count follows (`change`, `size`).
    operation: tuple[str, int, str] | None = None
    # Whether it has to rise by more than the rounds of one side lie apart (`scatter`).
    beyond_scatter: bool = False
    # Of a number that no count confirms: the share by which main lies apart from itself (`SCATTER`). `floor` is the least of it.
    known: float | None = None


@dataclass
class Timeline:
    """Over-time frame-wall distribution and sequential timeline buckets from one `GATE {...}` line."""

    bench: str
    wall_p50_ms: float
    wall_p95_ms: float
    wall_p99_ms: float
    wall_max_ms: float
    worst_window_ms: float
    early_mean_ms: float
    late_mean_ms: float
    drift_ratio: float
    spike_count: int
    spike_pct: float
    # Sequential time-ordered buckets of (bucket_mean_ms, bucket_max_ms).
    buckets: list[tuple[float, float]] = field(default_factory=list)
    # Whether the instructions of the frames were counted as well: the times then have to be confirmed (`is_confirmed_time`).
    counted: bool = False
    # Whether it is of a surface on which what cannot be told is no pass (`is_known_apart`).
    must_be_told: bool = False


@dataclass
class Side:
    name: str  # "base" or "candidate"
    root: Path
    target: Path
    label: str
    values: dict[str, list[float]] = field(default_factory=dict)
    metrics: dict[str, Metric] = field(default_factory=dict)
    failed: set[str] = field(default_factory=set)
    # The instructions of an operation of a benchmark, a value a round, by the key of its time.
    instructions: dict[str, list[float]] = field(default_factory=dict)
    # Per-benchmark over-time frame timelines, one entry per measured round.
    timelines: dict[str, list[Timeline]] = field(default_factory=dict)
    # The render backend of the frames, gauntlet and window suites (`--backend`, `--base-backend`).
    backend: str = "skia"


def adb_tool() -> str:
    """`adb` of the search path, or the one of the SDK that `ANDROID_HOME` names."""
    found = shutil.which("adb")
    if found:
        return found
    sdk = os.environ.get("ANDROID_HOME") or os.environ.get("ANDROID_SDK_ROOT")
    if sdk:
        tool = Path(sdk) / "platform-tools" / ("adb.exe" if os.name == "nt" else "adb")
        if tool.exists():
            return str(tool)
    return "adb"


@dataclass
class Device:
    """Where the window suite runs when it is not this machine: an Android device or emulator
    (`adb`), or an iOS simulator (`xcrun simctl`)."""

    kind: str  # "android" or "ios"
    id: str | None
    # Android: the ABI of the device, which names the target of the build.
    abi: str = ""

    def adb(self, *args: str) -> list[str]:
        return [adb_tool(), *(["-s", self.id] if self.id else []), *args]

    @property
    def simulator(self) -> str:
        return self.id or "booted"

    @property
    def target(self) -> str:
        return ANDROID_TARGETS[self.abi] if self.kind == "android" else IOS_TARGET

    def __str__(self) -> str:
        if self.kind == "android":
            return f"an Android device ({self.id or 'the one adb sees'}, {self.abi})"
        return f"an iOS simulator ({self.simulator}, {IOS_TARGET})"


class GateError(Exception):
    pass


# --- parsing --------------------------------------------------------------------------------------

GATE_LINE = re.compile(r"^GATE (\{.*\})\s*$")
SIZES_LINE = re.compile(r"^SIZES (\{.*\})\s*$")


# What is compared of a scene at the pace of a display: the frames that came after the refresh they were for, and the refreshes that showed the
# picture before once more.
PACED_COUNTS = ("late_frames", "missed_refreshes")


def surface_label(record: dict) -> str:
    """The label (`Surface.label`) of what the scene of a line was drawn into. A line that does not say it is of a framebuffer, or of a benchmark
    from before it did."""
    parts = [str(record.get("surface", "raster"))]
    if record.get("pipelining") == "on":
        parts.append(f"{record.get('bands')} bands")
    if record.get("paced"):
        parts.append("paced")
    return "" if parts == ["raster"] else f"[{', '.join(parts)}] "


def gate_records(output: str) -> list[dict]:
    """The `GATE {...}` lines, each `bench` with the surface before it: two surfaces of one scene are two scenes to everything that follows."""
    records = []
    for line in output.splitlines():
        if match := GATE_LINE.match(line.strip()):
            record = json.loads(match.group(1))
            records.append({**record, "bench": surface_label(record) + record["bench"]})
    return records


def check_surface(side: Side, output: str, surface: Surface) -> None:
    """A count of another surface than the one that was asked for says nothing: a benchmark that does not know the surface is not measured."""
    for record in gate_records(output):
        if not record["bench"].startswith(surface.label) or not surface.label and record["bench"].startswith("["):
            raise GateError(
                f"[{side.name}] {record['bench']}: asked for {surface.label.strip() or 'a framebuffer'}, and its line says another surface; "
                "both sides have to be measured with the same benchmarks (--copy-gate)"
            )


def is_known_apart(record: dict) -> bool:
    """Whether the times of a line are held against how far main lies from itself (`SCATTER`): on every surface but the framebuffer."""
    return record.get("surface", "raster") != "raster"


def time_metric(record: dict, name: str, factor: float, floor: float) -> Metric:
    known, least = SCATTER[name] if is_known_apart(record) and name in SCATTER else (None, floor)
    return Metric(f"{record['bench']} {name}", "ms", factor, least, known=known)


def presented_frames(record: dict) -> float:
    """What a time for a frame of the clock of `record` is multiplied by to be the time for a
    frame the surface received (all of them are: the work of the UI thread in a frame of the clock
    that committed nothing is work for the picture that followed it): the frames of the clock over
    the frames received, when the
    record counts both and fewer were received than the clock had (a record without the count,
    or with as many frames received as measured, is left as it is)."""
    frames = record.get("frames")
    rendered = record.get("rendered")
    if not isinstance(frames, (int, float)) or not isinstance(rendered, (int, float)):
        return 1.0
    if rendered <= 0 or rendered >= frames:
        return 1.0
    return float(frames) / float(rendered)


# The frames drawn of a hundred of the clock, or, for a scene in which every frame is another picture,
# those that were not drawn. A run of the same code draws one more or less, so one frame is no change.
PICTURES = " pictures"
MISSED_PICTURES = " missed pictures"
PICTURES_LIMIT = 0.01
PICTURES_FLOOR_FRAMES = 1.5

# The counts of a `GATE {...}` line that are metrics of their own (`THREAD_TOLERANCE`), by the name of
# the metric: per frame of the clock, whose number is the same on both sides. The parts of the whole of
# a frame (`frame_instructions`): the UI thread, the render thread, the threads that draw the bands, and
# every other thread of the process.
CYCLES = {"ui_cycles": "ui_cycles_per_frame", "render_cycles": "render_cycles_per_frame"}
THREAD_INSTRUCTIONS = {
    " ui_instructions": "ui_instructions_per_frame",
    " render_instructions": "render_instructions_per_frame",
    " bands_instructions": "bands_instructions_per_frame",
    " rest_instructions": "rest_instructions_per_frame",
}


def pictures(record: dict) -> tuple[Metric, float] | None:
    """The frames drawn of a hundred of the clock. The times above are those of a frame that was
    drawn, so a scene that draws frames in which nothing changed looks faster in them: this is
    the line that says so. For a scene in which every frame is another picture (`every_frame`)
    it is the frames that were left out."""
    frames, rendered = record.get("frames"), record.get("rendered")
    if not frames or not isinstance(rendered, (int, float)):
        return None
    drawn = min(100.0, 100.0 * float(rendered) / float(frames))
    every_frame = bool(record.get("every_frame"))
    key = record["bench"] + (MISSED_PICTURES if every_frame else PICTURES)
    metric = Metric(key, "count", 1.0, 100.0 * PICTURES_FLOOR_FRAMES / float(frames), PICTURES_LIMIT)
    return metric, 100.0 - drawn if every_frame else drawn


def drawn_frames(record: dict) -> float:
    """What a count of the threads that draw is multiplied by. The counts are those of a frame of the clock and not of a frame that was drawn: a
    side that draws more often does more. Only where every frame is another picture are they those of the frames that were drawn, since a frame that
    was left out is no work saved."""
    return presented_frames(record) if record.get("every_frame") else 1.0


def frame_instructions(record: dict) -> float | None:
    """What a frame takes in all, on every thread of the process and without what the benchmark itself does on them. A line from before the threads
    were told apart has everything in one number."""
    everything, harness = record.get("instructions_per_frame"), record.get("harness_instructions_per_frame")
    if not isinstance(everything, (int, float)):
        return None
    if not isinstance(harness, (int, float)):
        return float(everything) * presented_frames(record)
    ui = float(record.get("ui_instructions_per_frame", 0.0))
    return ui + (float(everything) - float(harness) - ui) * drawn_frames(record)


def instructions_of_a_frame(record: dict) -> float | None:
    """What a frame counts, of the process or of the two threads (the gauntlet counts these alone)."""
    everything = record.get("instructions_per_frame")
    threads = [record.get(name) for name in THREAD_INSTRUCTIONS.values()]
    counts = [everything] if isinstance(everything, (int, float)) else [count for count in threads if isinstance(count, (int, float))]
    return float(sum(counts)) if counts else None


def thread_instructions(record: dict) -> list[tuple[Metric, float]]:
    """The instructions of a frame: of the whole process first, since a loss is one whichever thread it moved to, and then of each part. Those of an
    operation are of the two threads, with every frame that followed from it."""
    if "operation" in record:
        of = (record["bench"].rsplit("[", 1)[0], int(record["size"]), record["follows"])
        counts = [(name, float(record[name.strip()])) for name in (" ui_instructions", " render_instructions") if name.strip() in record]
        whole = [(" instructions", sum(count for _, count in counts))] if len(counts) == 2 else []
        return [(Metric(f"{record['bench']}{name}", "count", 1.0, THREAD_FLOOR, THREAD_TOLERANCE, of), count) for name, count in whole + counts]
    found = []
    everything = frame_instructions(record)
    if everything is not None:
        limit = THREAD_TOLERANCE if "harness_instructions_per_frame" in record else INSTRUCTIONS_TOLERANCE
        found.append((Metric(f"{record['bench']} instructions", "count", 1.0, THREAD_FLOOR, limit), everything))
    for name, field_name in THREAD_INSTRUCTIONS.items():
        counted = record.get(field_name)
        if isinstance(counted, (int, float)):
            scale = 1.0 if name == " ui_instructions" else drawn_frames(record)
            metric = Metric(f"{record['bench']}{name}", "count", 1.0, THREAD_FLOOR, THREAD_TOLERANCE)
            found.append((metric, float(counted) * scale))
    return found


def frame_times(record: dict) -> list[tuple[Metric, float]]:
    """The times of a frame that was drawn. Where the window is drawn on a GPU the render thread is timed without its wait for the device: what the
    device takes is a time of its own, that of the device itself where it says so, and the wait where it does not."""
    waits = is_known_apart(record) and "device_wait_ms_per_frame" in record
    found = []
    for name, (factor, floor) in {**{name: (factor, FRAME_FLOOR_MS) for name, factor in FRAME_FACTORS.items()}, **OVERTIME_FACTORS}.items():
        if name not in record or name == "device_wait_ms_per_frame" and "device_ms_per_frame" in record:
            continue
        value = float(record[name]) - (float(record["device_wait_ms_per_frame"]) if waits and name == "render_ms_per_frame" else 0.0)
        metric = time_metric(record, name, factor, floor)
        if metric.known is not None and name.replace("_ms_", "_cycles_") in record:
            # Its cycles are judged: the same work, and not how fast the processor ran then.
            metric = replace(metric, floor=floor, known=None)
        found.append((metric, value * presented_frames(record)))
    if is_known_apart(record):
        for name, field_name in CYCLES.items():
            if isinstance(record.get(field_name), (int, float)):
                known, least = SCATTER[name]
                scale = 1.0 if name == "ui_cycles" else drawn_frames(record)
                found.append((Metric(f"{record['bench']} {name}", "count", 1.0, least, known=known), float(record[field_name]) * scale))
    return found


def device_counts(record: dict) -> list[tuple[Metric, float]]:
    """What the device was given for a frame of the clock."""
    return [
        (Metric(f"{record['bench']}{name}", "count", 1.0, DEVICE_COUNT_FLOOR, DEVICE_COUNT_TOLERANCE), float(record[field_name]) * drawn_frames(record))
        for field_name, name in DEVICE_COUNTS.items()
        if field_name in record
    ]


def operation_counts(record: dict) -> list[tuple[Metric, float]]:
    """What the line of an operation has beside the counts of the two threads (`OPERATION_COUNTS`)."""
    if "operation" not in record:
        return []
    return [
        (Metric(f"{record['bench']} {name}", unit, 1.0, floor, limit), float(record[name]))
        for name, (limit, floor, unit) in OPERATION_COUNTS.items()
        if isinstance(record.get(name), (int, float))
    ]


def late_growth(record: dict) -> dict[str, float]:
    """By how much the memory of the process grew in the second half of the measured frames."""
    timeline = record.get("footprint_timeline_mb")
    if not isinstance(timeline, list) or len(timeline) < 4:
        return {}
    return {"late_growth_mb": float(timeline[-1]) - float(timeline[len(timeline) // 2])}


def parse_gate(output: str) -> list[tuple[Metric, float]]:
    """The metrics of the `GATE {...}` and `SIZES {...}` lines of the frame gate."""
    found = []
    for line in output.splitlines():
        sizes = SIZES_LINE.match(line.strip())
        if sizes:
            for name, size in json.loads(sizes.group(1)).items():
                found.append((Metric(f"sizes/{name}", "bytes", SIZE_FACTOR, SIZE_FLOOR_BYTES), float(size)))
    for record in gate_records(output):
        bench = record["bench"]
        if record.get("paced"):
            # The clock chooses how these frames are drawn, so nothing they count is compared: only what a user sees, the frames that came late.
            for name in PACED_COUNTS:
                if name in record:
                    known, least = SCATTER[name]
                    found.append((Metric(f"{bench} {name}", "count", 1.0, least, known=known), float(record[name])))
            continue
        found += thread_instructions(record) + device_counts(record) + frame_times(record) + operation_counts(record)
        drawn = pictures(record)
        if drawn is not None:
            found.append(drawn)
        for name, factor in STARTUP_FACTORS.items():
            if name in record:
                found.append((time_metric(record, name, factor, STARTUP_FLOOR_MS), float(record[name])))
        memory = {**record, **late_growth(record)}
        for name, factor in MEMORY_FACTORS.items():
            if name in memory:
                limit = MEMORY_LIMITS.get(name)
                metric = Metric(f"{bench} {name}", "MB", factor, MEMORY_FLOORS_MB.get(name, MEMORY_FLOOR_MB), limit, beyond_scatter=limit is not None)
                found.append((metric, float(memory[name])))
        for name in START_INSTRUCTIONS:
            if isinstance(record.get(name), (int, float)):
                metric = Metric(f"{bench} {name}", "count", 1.0, START_FLOOR, START_TOLERANCE, beyond_scatter=True)
                found.append((metric, float(record[name])))
        for name in (*(f"{FIFTH}{name}" for name in START_INSTRUCTIONS), KEPT_BYTES, FIFTH + KEPT_BYTES):
            if isinstance(record.get(name), (int, float)):
                unit, floor, limit = ("bytes", KEPT_FLOOR, KEPT_TOLERANCE) if name.endswith(KEPT_BYTES) else ("count", START_FLOOR, START_TOLERANCE)
                found.append((Metric(f"{bench} {name}", unit, 1.0, floor, limit, beyond_scatter=unit == "count"), float(record[name])))
    return found


# The fields of a start that found what the one before it kept (`measure_starts_again` of the frame benchmarks): those of the second as every start
# has them, with what is in the folder after it, and those of the fifth with this before their names.
FIFTH = "fifth_"
KEPT_BYTES = "kept_bytes"


# The instructions a `GATE {...}` line counts for a part of a start that is measured once: the build,
# the taking of the content by the window, the show (for a scene of the start without the content, as
# its time is), the first frame, and their sum. Each is a metric of its own: the content has no time of
# its own, and in the sum of a start of nine billion nobody sees that it took twice as many.
START_INSTRUCTIONS = (
    "build_instructions",
    "content_instructions",
    "show_instructions",
    "first_frame_instructions",
    "startup_instructions",
)


def parse_gate_instructions(output: str) -> dict[str, float]:
    """The instructions of the `GATE {...}` lines that count them (those of every thread of the
    process), by the key of the time they belong to: those of a frame (`instructions_per_frame`)
    for every time of a frame of the record, and those of the parts of a start for the time of
    each part. A time of these is a remark: what is judged are the counts."""
    counted = {}
    for record in gate_records(output):
        if record.get("paced"):
            continue
        for name in START_INSTRUCTIONS:
            time = name.replace("_instructions", "_ms")
            if time in record and name in record:
                counted[f"{record['bench']} {time}"] = float(record[name])
        instructions = instructions_of_a_frame(record)
        if instructions is None:
            continue
        for name in (*FRAME_FACTORS, *OVERTIME_FACTORS):
            if name in record:
                counted[f"{record['bench']} {name}"] = instructions * presented_frames(record)
    return counted


def parse_gate_timelines(output: str) -> dict[str, Timeline]:
    """Parses over-time frame timelines and tail statistics from `GATE {...}` lines. At the pace of a display (`paced`) the time from frame to frame is
    that of the display: what such a scene loses is in the frames that came late, a metric of its own."""
    timelines: dict[str, Timeline] = {}
    for record in gate_records(output):
        if record.get("paced") or "timeline_ms" not in record or "wall_p95_ms" not in record:
            continue
        bench = record["bench"]
        scale = presented_frames(record)
        raw_buckets = record.get("timeline_ms") or []
        buckets: list[tuple[float, float]] = []
        for entry in raw_buckets:
            if isinstance(entry, (list, tuple)) and len(entry) >= 2:
                buckets.append((float(entry[0]) * scale, float(entry[1]) * scale))
        timelines[bench] = Timeline(
            bench=bench,
            wall_p50_ms=float(record.get("wall_p50_ms", 0.0)) * scale,
            wall_p95_ms=float(record.get("wall_p95_ms", 0.0)) * scale,
            wall_p99_ms=float(record.get("wall_p99_ms", 0.0)) * scale,
            wall_max_ms=float(record.get("wall_max_ms", 0.0)) * scale,
            worst_window_ms=float(record.get("worst_window_ms", 0.0)) * scale,
            early_mean_ms=float(record.get("early_mean_ms", 0.0)) * scale,
            late_mean_ms=float(record.get("late_mean_ms", 0.0)) * scale,
            drift_ratio=float(record.get("drift_ratio", 1.0)),
            spike_count=int(record.get("spike_count", 0)),
            spike_pct=float(record.get("spike_pct", 0.0)),
            buckets=buckets,
            counted=instructions_of_a_frame(record) is not None,
            must_be_told=is_known_apart(record),
        )
    return timelines


TIME = re.compile(r"^([0-9]+(?:\.[0-9]+)?) (ns|us|ms|s)$")
TIME_SCALE = {"ns": 1.0, "us": 1e3, "ms": 1e6, "s": 1e9}
CLASS_LINE = re.compile(r"^([A-Za-z0-9_]+)::([A-Za-z0-9_]+)$")
PROGRESS_LINE = re.compile(r"^  (\S.*?): (?:([0-9.]+ (?:ns|us|ms|s)) \(\d+ invocations an iteration\)|FAILED: (.*))$")


def parse_time(text: str) -> float | None:
    """Nanoseconds of a time as the harness formats it (`format_time`: `12.34 ns`, `1.234 us`,
    `1.234 ms`, `1.234 s`)."""
    match = TIME.match(text.strip())
    if not match:
        return None
    return float(match.group(1)) * TIME_SCALE[match.group(2)]


def tdg_metric(full_name: str, nanoseconds: float) -> Metric:
    factor = TDG_SHORT_FACTOR if nanoseconds < TDG_SHORT_NS else TDG_FACTOR
    return Metric(full_name, "ns", factor, TDG_FLOOR_NS)


def parse_tdg(output: str) -> tuple[list[tuple[Metric, float]], set[str], dict[str, float]]:
    """The median time of one operation of every benchmark of a run of the harness (or of
    several, one after the other), the benchmarks that failed, and the instructions of an
    operation of the benchmarks whose table has them.

    The harness prints a line per benchmark as it ends,

        `  treedatagrid::Class.name[Param=value]: 1.234 us (120 invocations an iteration)`
        `  treedatagrid::Class.name[Param=value]: FAILED: <message>`

    (the mean of the iterations), and then a table per class:

        treedatagrid::Class
        | Benchmark | Parameters | Mean | Median | Min | StdDev | ... | Instructions | Cycles |
        |-----------|------------|------|--------|-----|--------|
        | name      | Param=value | 1.234 us | 1.230 us | ...          |       152210 |  48211 |

    The full name is `category::Class.name`, with `[parameters]` when there are any. The median
    is taken from the table; a benchmark the table does not have (output cut short) falls back
    to the mean of its line. The columns of the processor are there where the system counts
    (`harness::processor`).
    """
    medians: dict[str, float] = {}
    instructions: dict[str, float] = {}
    means: dict[str, float] = {}
    failed: set[str] = set()

    for line in output.splitlines():
        match = PROGRESS_LINE.match(line.rstrip())
        if match:
            if match.group(3) is not None:
                failed.add(match.group(1))
            else:
                value = parse_time(match.group(2))
                if value is not None:
                    means[match.group(1)] = value

    prefix = None
    columns: list[str] | None = None
    for raw in output.splitlines():
        line = raw.strip()
        class_match = CLASS_LINE.match(line)
        if class_match:
            prefix = f"{class_match.group(1)}::{class_match.group(2)}"
            columns = None
            continue
        if prefix is None or not line.startswith("|"):
            if not line:
                prefix, columns = None, None
            continue
        cells = [cell.strip() for cell in line.strip("|").split("|")]
        if columns is None:
            columns = cells
            continue
        if all(set(cell) <= {"-"} for cell in cells):
            continue
        if len(cells) != len(columns):
            continue
        row = dict(zip(columns, cells))
        name = row.get("Benchmark", "")
        parameters = row.get("Parameters", "")
        full_name = f"{prefix}.{name}[{parameters}]" if parameters else f"{prefix}.{name}"
        if row.get("Mean", "").startswith("FAILED"):
            failed.add(full_name)
            continue
        value = parse_time(row.get("Median", "")) or parse_time(row.get("Mean", ""))
        if value is not None:
            medians[full_name] = value
        try:
            instructions[full_name] = float(row.get("Instructions", ""))
        except ValueError:
            pass

    for name, value in means.items():
        medians.setdefault(name, value)
    found = [(tdg_metric(name, value), value) for name, value in medians.items() if name not in failed]
    return found, failed, {name: value for name, value in instructions.items() if name not in failed}


CAPI_LINE = re.compile(r"^CAPI (\{.*\})\s*$")
# The two metrics of a pair, by the key of the pair.
PAIR_GENERATED = " [generated]"
PAIR_HAND_WRITTEN = " [hand-written]"


def parse_capi(output: str) -> list[tuple[Metric, float]]:
    """The metrics of the `CAPI {...}` lines of the C ABI benchmarks (`CALL_OVERHEAD_GATE=1`):

        `CAPI {"language":"rust","group":"calls","name":"write FontSize (double)","rust":28.5,"abi":34.8}`
        `CAPI {"language":"c","group":"frames","name":"frame: 100 text blocks, one changes","abi":3180.0}`
        `CAPI {"language":"rust","group":"pairs","name":"...","hand_written":20.1,"generated":19.8}`

    The key of a case is `capi/<group>/<name>` (`capi-c/...` from C) and its value the time
    through the ABI; the Rust column is not measured by the gate (the framework benchmarks are).
    A pair gives two metrics, its key with ` [generated]` and with ` [hand-written]`
    (`pair_rows`)."""
    found: list[tuple[Metric, float]] = []
    for line in output.splitlines():
        match = CAPI_LINE.match(line.strip())
        if not match:
            continue
        try:
            record = json.loads(match.group(1))
        except json.JSONDecodeError:
            continue
        language = record.get("language", "rust")
        prefix = "capi" if language == "rust" else f"capi-{language}"
        key = f"{prefix}/{record.get('group', '')}/{record.get('name', '')}"
        if isinstance(record.get("abi"), (int, float)):
            found.append((tdg_metric(key, float(record["abi"])), float(record["abi"])))
        if isinstance(record.get("generated"), (int, float)) and isinstance(record.get("hand_written"), (int, float)):
            for suffix, value in ((PAIR_GENERATED, record["generated"]), (PAIR_HAND_WRITTEN, record["hand_written"])):
                found.append((tdg_metric(key + suffix, float(value)), float(value)))
    return found


# --- running --------------------------------------------------------------------------------------


# The cargo profile of the desktop suites and the folder of its output (`--profile`).
PROFILE_FOLDER = "release"


def use_profile(profile: str) -> None:
    """Builds and runs the desktop suites with `profile` instead of `release`."""
    global PROFILE_FOLDER
    PROFILE_FOLDER = profile
    if profile == "release":
        return
    def replaced(args: list[str]) -> list[str]:
        out: list[str] = []
        for arg in args:
            out.extend(["--profile", profile] if arg == "--release" else [arg])
        return out
    for command in SCENE_SUITES.values():
        command[:] = replaced(command)
    for suite in SUITES.values():
        suite["build"] = replaced(suite["build"])
        suite["run"] = replaced(suite["run"])


# The render backends of the frames, gauntlet and window suites. `skia` is the backend of the
# build; `progpu` builds the frame benchmarks and the gauntlet's frame gate with their feature
# `progpu` and runs them with `FERROUI_RENDERER=progpu`, so that one checkout measures Skia against
# ProGPU (#1544: `--base HEAD --base-backend skia --backend progpu`). The other suites do not render
# through a backend of their choice and are the same on both.
BACKENDS = ("skia", "progpu", "progpu-rust", "quartz-metal", "vello-gpu", "vello-hybrid")
BACKEND_FEATURES = {
    "progpu": "progpu",
    "progpu-rust": "progpu-rust",
    "quartz-metal": "quartz-metal",
    "vello-gpu": "vello",
    "vello-hybrid": "vello",
}


@dataclass(frozen=True)
class Surface:
    """What the window of the frame benchmarks and of the gauntlet's frame gate is drawn into, and how the frames are drawn."""

    # The variables that choose it (`tests/FerroUI.FrameBenchmarks/tests/counting/mod.rs`).
    env: dict[str, str]
    # What stands before the name of a scene in the table: nothing for the framebuffer.
    label: str
    description: str


# How the frames are drawn is fixed wherever something is counted: what the framework chooses by the clock (whether a frame is drawn on the render
# thread or in bands on threads of its own, and in how many) is another choice in the next run. Only at the pace of a display does the clock choose.
SURFACES = {
    "raster": Surface({}, "", "a raster framebuffer (a GPU backend reads each frame back into it)"),
    "none": Surface(
        {"GATE_SURFACE": "none"}, "[none] ", "a surface that draws nothing (what the framework does for a frame before the backend draws it)"
    ),
    "metal": Surface(
        {"GATE_SURFACE": "metal", "PERF_PIPELINING": "off"},
        "[metal] ",
        "a Metal surface not on screen, drawn on the render thread (each frame waits until the device has drawn it, no readback)",
    ),
    "metal-bands": Surface(
        {"GATE_SURFACE": "metal", "PERF_PIPELINING": "on", "PERF_BANDS": "3"},
        "[metal, 3 bands] ",
        "a Metal surface not on screen, every frame drawn in 3 bands on threads of their own",
    ),
    "metal-paced": Surface(
        {"GATE_SURFACE": "metal", "GATE_PACED": "1"},
        "[metal, paced] ",
        "a Metal surface not on screen at the pace of a display of 60 Hz (its late frames are compared, and nothing it counts)",
    ),
    "vulkan": Surface(
        {"GATE_SURFACE": "vulkan", "PERF_PIPELINING": "off"},
        "[vulkan] ",
        "a Vulkan headless surface not on screen (`VK_EXT_headless_surface`, each frame waits until the device has drawn it, no readback)",
    ),
    "dawn": Surface(
        {"GATE_SURFACE": "dawn", "PERF_PIPELINING": "off"},
        "[dawn] ",
        "a Dawn (WebGPU) surface not on screen (each frame waits until the device has drawn it, no readback)",
    ),
}
# The scenes that take the most, by their tests: drawn in bands as well, and at the pace of a display.
HEAVY_SCENES = ("rows", "moves", "cards", "patchwork_tier_17", "gauntlet_tier_16")
# The surfaces of record of a Mac (`--surface record`), each with its scenes (all without them). In a framebuffer three quarters and more of what the
# render thread counts are the rasteriser, which no window on a GPU runs, so a loss of the framework is a quarter of its size there: two scenes stay.
RECORD_SURFACES: dict[str, tuple[str, ...] | None] = {
    "none": None,
    "metal": None,
    "metal-bands": HEAVY_SCENES,
    "metal-paced": HEAVY_SCENES,
    "raster": ("text", "patchwork_tier_17"),
}
SURFACE_FEATURES = {
    "dawn": "graphite-dawn",
}


def measured_surfaces(choice: str | None, backends: set[str]) -> dict[str, tuple[str, ...] | None]:
    """The surfaces `--surface` names, each with the scenes it is measured with (all without them)."""
    if choice is None:
        # The others have no window on Metal, or no threads whose instructions are counted.
        choice = "record" if sys.platform == "darwin" and backends == {"skia"} else "raster"
    return RECORD_SURFACES if choice == "record" else {choice: None}


def surfaces_of(suite: str, surfaces: dict[str, tuple[str, ...] | None]) -> dict[str, tuple[str, ...] | None]:
    """Those of `surfaces` that `suite` is measured on. The operations have two, each with all of them: into nothing the render thread counts what the
    framework does, into a framebuffer what the backend keeps for it is counted as well."""
    if suite != "operations":
        return surfaces
    return {name: None for name in ("none", "raster") if name in surfaces} or {"none": None}


def surface_args(surface: str, args: list[str]) -> list[str]:
    """`args` with the Cargo feature required by `surface`, for a command of the frame benchmarks
    or of the gauntlet's frame gate."""
    package = next((name for name in (FRAMES_PACKAGE, GATE_PACKAGE) if name in args), None)
    feature = SURFACE_FEATURES.get(surface)
    if feature is None or package is None:
        return args
    at = args.index(package) + 1
    return [*args[:at], "--features", feature, *args[at:]]


def backend_args(side: Side, args: list[str]) -> list[str]:
    """`args` with the feature of the backend of `side`, for a command of the frame benchmarks or
    of the gauntlet's frame gate."""
    package = next((name for name in (FRAMES_PACKAGE, GATE_PACKAGE) if name in args), None)
    feature = BACKEND_FEATURES.get(side.backend)
    if feature is None or package is None:
        return args
    at = args.index(package) + 1
    return [*args[:at], "--features", feature, *args[at:]]


def backend_env(side: Side) -> dict[str, str]:
    """The variables that select the backend of `side` in the frame benchmarks."""
    return {} if side.backend == "skia" else {"FERROUI_RENDERER": side.backend}


def backend_label(backend: str) -> str:
    """What the label of a side says of its backend: nothing for Skia."""
    return "" if backend == "skia" else f" [{backend}]"


def cargo_command() -> list[str]:
    return shlex.split(os.environ.get("FERROUI_CARGO", "cargo"))


def git(root: Path, *args: str, check: bool = True) -> str:
    try:
        result = subprocess.run(["git", "-C", str(root), *args], capture_output=True, text=True)
    except FileNotFoundError:
        # A machine without git measures two source trees (`--base-dir`).
        if check:
            raise GateError(f"git {' '.join(args)}: git is not installed") from None
        return ""
    if check and result.returncode != 0:
        raise GateError(f"git {' '.join(args)}: {result.stderr.strip()}")
    return result.stdout.strip()


def checkout_root(folder: Path) -> Path | None:
    """`folder` when it is the top of a git checkout, else nothing (a copy of the sources, also one
    that lies inside the checkout of something else)."""
    top = git(folder, "rev-parse", "--show-toplevel", check=False)
    return folder if top and Path(top).resolve() == folder.resolve() else None


def tree_commit(folder: Path) -> str | None:
    """The commit a source tree was made from: what its mark says (a copy), else its HEAD (a
    checkout), else nothing."""
    mark = folder / TREE_COMMIT_MARK
    if mark.is_file():
        return mark.read_text(encoding="utf-8").strip() or None
    if checkout_root(folder) is not None:
        return git(folder, "rev-parse", "HEAD", check=False) or None
    return None


def run_tool(command: list[str], env: dict[str, str] | None = None, cwd: Path | None = None, log: Path | None = None) -> str:
    """Runs a tool of a device (adb, simctl, a packaging script) and returns its output."""
    try:
        result = subprocess.run(
            command, cwd=cwd, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace"
        )
    except FileNotFoundError:
        raise GateError(f"{command[0]} is not installed, or not in PATH") from None
    if log is not None:
        log.parent.mkdir(parents=True, exist_ok=True)
        log.write_text(result.stdout, encoding="utf-8")
    if result.returncode != 0:
        tail = "\n".join(result.stdout.strip().splitlines()[-8:])
        raise GateError(f"{' '.join(shlex.quote(part) for part in command)} failed with status {result.returncode}:\n{tail}")
    return result.stdout


# A run that measures prints a line for every benchmark or scene it finishes. One that prints
# nothing for this long is stuck (it has happened: a process that cannot page in its own program
# from the drive spins there for ever), and is stopped and started once more.
STALL_SECONDS = 360.0


class Stalled(Exception):
    """A measuring run printed nothing for `STALL_SECONDS`."""


# The folder in which the framework keeps the pipelines of a process for its next start.
SHADER_FOLDER = "FERROUI_SHADER_CACHE_DIR"


@contextlib.contextmanager
def empty_shader_folder(env: dict[str, str]) -> Iterator[dict[str, str]]:
    """`env` with an empty folder for what the framework keeps of a run, which is gone after it: no run depends on what was run before it, and none
    writes among the caches of the user. A folder that `env` names already stays."""
    if SHADER_FOLDER in env:
        yield env
        return
    # Not `TemporaryDirectory`: the Python of the system on a Mac has no `ignore_cleanup_errors`.
    folder = tempfile.mkdtemp(prefix="ferroui-gate-shaders-")
    try:
        yield {**env, SHADER_FOLDER: folder}
    finally:
        shutil.rmtree(folder, ignore_errors=True)


def run_cargo_once(side: Side, args: list[str], env: dict[str, str], log: Path, echo: bool, stall: float | None) -> str:
    with empty_shader_folder({**os.environ, **env, "CARGO_TARGET_DIR": str(side.target)}) as full_env:
        return run_cargo_with(side, args, full_env, log, echo, stall)


def run_cargo_with(side: Side, args: list[str], full_env: dict[str, str], log: Path, echo: bool, stall: float | None) -> str:
    command = [*cargo_command(), *args]
    print(f"[{side.name}] {' '.join(shlex.quote(part) for part in command)}", flush=True)
    log.parent.mkdir(parents=True, exist_ok=True)
    with open(log, "w", encoding="utf-8") as out:
        # A session of its own: a run that is stuck is stopped with what it started.
        process = subprocess.Popen(
            command,
            cwd=side.root,
            env=full_env,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            start_new_session=stall is not None,
        )
        lines = []
        assert process.stdout is not None
        printed: queue.Queue[str | None] = queue.Queue()

        def pump(stream=process.stdout) -> None:
            for line in stream:
                printed.put(line)
            printed.put(None)

        threading.Thread(target=pump, daemon=True).start()
        while True:
            try:
                line = printed.get(timeout=stall)
            except queue.Empty:
                try:
                    os.killpg(process.pid, 9)
                except OSError:
                    process.kill()
                process.wait()
                raise Stalled from None
            if line is None:
                break
            out.write(line)
            lines.append(line)
            if echo or line.startswith(("GATE ", "error")) or "panicked" in line:
                sys.stdout.write(f"  {line}")
        status = process.wait()
    if status != 0:
        raise GateError(f"[{side.name}] cargo {' '.join(args)} failed with status {status}; the log is {log}")
    return "".join(lines)


# The folder of `--resume`: what each measuring run printed is kept there, and a run that is
# there is not made again. A gate that was stopped half way (the machine, a drive that left) is
# started again with the same folder and goes on where it was.
RESUME: Path | None = None

# How long a measuring run waits for the source tree of its side to be there again when the
# system says the files cannot be read (a drive that left and comes back), and how often.
DRIVE_WAIT_SECONDS = 600.0
DRIVE_ATTEMPTS = 3


def kept_output(side: Side, args: list[str], env: dict[str, str], log: Path) -> Path | None:
    """Where `--resume` keeps the output of this run: by its log, and by what was run (the
    side and its commit, the arguments, the environment), so that another gate finds nothing."""
    if RESUME is None:
        return None
    identity = "\n".join([side.label, *args, *(f"{name}={value}" for name, value in sorted(env.items()))])
    return RESUME / f"{log.stem}-{hashlib.sha256(identity.encode()).hexdigest()[:12]}.out"


def shared_output(folder: Path | None, args: list[str], env: dict[str, str]) -> Path | None:
    """Where the output of this run of the base is kept for the next gates on the same base
    (`--batch`): `folder` belongs to one commit and one toolchain."""
    if folder is None:
        return None
    identity = "\n".join([*args, *(f"{name}={value}" for name, value in sorted(env.items()))])
    return folder / f"{hashlib.sha256(identity.encode()).hexdigest()[:16]}.out"


def keep_output(path: Path, output: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_suffix(".tmp")
    temporary.write_text(output, encoding="utf-8")
    temporary.replace(path)


def base_cache_folder(scratch: Path, base: Side, base_sha: str) -> Path | None:
    """The folder of the base's micro-benchmark runs: by its commit and the compiler that builds
    it, which is what the instructions they count depend on."""
    try:
        result = subprocess.run(["rustc", "-vV"], cwd=base.root, capture_output=True, text=True)
    except OSError:
        return None
    if result.returncode != 0:
        return None
    return scratch / "base-cache" / hashlib.sha256(f"{base_sha}\n{result.stdout}".encode()).hexdigest()[:16]


def wait_for_drive(side: Side, error: OSError) -> None:
    print(f"[{side.name}] {error}: waiting for {side.root} to be there again", flush=True)
    until = time.monotonic() + DRIVE_WAIT_SECONDS
    while time.monotonic() < until:
        try:
            if (side.root / "Cargo.toml").is_file() and side.target.is_dir():
                # What comes back is given a moment before it is read from.
                time.sleep(15)
                return
        except OSError:
            pass
        time.sleep(5)
    raise GateError(f"[{side.name}] {side.root} did not come back in {DRIVE_WAIT_SECONDS / 60:g} minutes ({error})")


def run_cargo(
    side: Side,
    args: list[str],
    env: dict[str, str],
    log: Path,
    echo: bool,
    measuring: bool = False,
    shared: Path | None = None,
) -> str:
    """Runs cargo for `side`. A run that measures (`measuring`) and prints nothing for
    `STALL_SECONDS` is stopped and run once more, and one whose files cannot be read waits for
    them and runs again; a build is given the time it takes. With `--resume` the output of a
    measuring run is kept, and a run that was kept is not made again. `shared` is the folder of
    the runs of this base that later gates reuse (`base_cache_folder`)."""
    # The backend and GPU surface of the side are part of the command and of what a kept run is found by.
    args = surface_args(env.get("GATE_SURFACE", "raster"), backend_args(side, args))
    env = {**env, **backend_env(side)}
    if not measuring:
        return run_cargo_once(side, args, env, log, echo, None)
    kept = kept_output(side, args, env, log)
    if kept is not None and kept.is_file():
        print(f"[{side.name}] kept from the run before: {log.name}", flush=True)
        return kept.read_text(encoding="utf-8")
    reused = shared_output(shared, args, env)
    if reused is not None and reused.is_file():
        print(f"[{side.name}] measured before on this commit: {log.name}", flush=True)
        output = reused.read_text(encoding="utf-8")
        log.parent.mkdir(parents=True, exist_ok=True)
        log.write_text(output, encoding="utf-8")
        return output
    stalls = 0
    faults = 0
    while True:
        try:
            output = run_cargo_once(side, args, env, log, echo, STALL_SECONDS)
            break
        except Stalled:
            stalls += 1
            if stalls == 2:
                raise GateError(
                    f"[{side.name}] cargo {' '.join(args)} printed nothing for {STALL_SECONDS / 60:g} minutes, twice; "
                    f"the log is {log}"
                ) from None
            print(
                f"[{side.name}] nothing printed for {STALL_SECONDS / 60:g} minutes: "
                "the run was stopped and is started again",
                flush=True,
            )
        except OSError as error:
            faults += 1
            if faults > DRIVE_ATTEMPTS:
                raise GateError(f"[{side.name}] cargo {' '.join(args)}: {error}; the log is {log}") from None
            wait_for_drive(side, error)
    if kept is not None:
        keep_output(kept, output)
    if reused is not None:
        keep_output(reused, output)
    return output


def frame_tests(side: Side, env: dict[str, str], log: Path, echo: bool, suite: str = "frames") -> list[str]:
    """The tests the frame benchmarks (or the gauntlet, or the operations) of `side` measure with (a base may have fewer)."""
    output = run_cargo(side, [*SCENE_SUITES[suite], "--list", "--ignored"], env, log, echo)
    names = (line.removesuffix(": test").strip() for line in output.splitlines() if line.endswith(": test"))
    return sorted(names)


def filtered_scenes(tests: list[str], spec: str | None) -> list[str]:
    """The scenes of `tests` that `spec` (`--frames-filter`, `--operations-filter`) names, in their order; all without one.
    A pattern is a scene name, or a prefix ending in `*`. A filter that names no scene is an error,
    so that a typing mistake does not pass a gate that measured nothing."""
    if not spec:
        return tests
    patterns = [pattern.strip() for pattern in spec.split(",") if pattern.strip()]

    def named(test: str) -> bool:
        return any(test.startswith(p[:-1]) if p.endswith("*") else test == p for p in patterns)

    kept = [test for test in tests if named(test)]
    if not kept:
        sys.exit(f"gate: the filter {spec!r} names none of the scenes: {', '.join(tests)}")
    return kept


# The tests that start a scene again and again in one folder (`measure_starts_again` of the frame benchmarks), and the surface whose device has
# pipelines the framework keeps for the next start.
STARTS_AGAIN = "starts_again_"
KEEPS_PIPELINES = "metal"


def scene_runs(tests: list[str], surfaces: dict[str, tuple[str, ...] | None]) -> list[tuple[str, str]]:
    """The surface and the test of each run of a scene suite. The sizes of the objects are the same on every surface and are printed once, and only a
    device has pipelines to keep for another start."""
    return [
        (surface, test)
        for index, (surface, scenes) in enumerate(surfaces.items())
        for test in tests
        if (scenes is None or test in scenes) and (index == 0 or not test.startswith("sizes_")) and (surface == KEEPS_PIPELINES or not test.startswith(STARTS_AGAIN))
    ]


def run_frames(side: Side, tests: list[str], env: dict[str, str], log: Path, echo: bool, suite: str = "frames") -> str:
    """Each test of the frame benchmarks (or of the gauntlet, or of the operations) in a process of its own."""
    output = ""
    for test in tests:
        test_log = log.with_name(f"{log.stem}-{test}{log.suffix}")
        output += run_cargo(side, [*SCENE_SUITES[suite], test, "--exact", *TEST_ARGS], env, test_log, echo, measuring=True)
    return output


LISTED_NAME = re.compile(r"(?:^|\.\.\. )([A-Za-z0-9_]+::[A-Za-z0-9_]+)\.\S")


def runs_one_class(side: Side) -> bool:
    """Whether the benchmark harness of `side` can run one class of the selected benchmarks (a
    base from before it could cannot)."""
    harness = side.root / FRAMEWORK_CRATE / "harness.rs"
    return harness.is_file() and BENCH_CLASS in harness.read_text(encoding="utf-8")


def benchmark_classes(side: Side, suite: str, env: dict[str, str], log: Path, echo: bool) -> list[str]:
    """The classes (`category::Class`) of the benchmarks the run of `suite` selects on `side`, in
    the order of the harness."""
    output = run_cargo(side, SUITES[suite]["run"], {**env, BENCH_LIST: "1"}, log, echo)
    # The first name follows the line of the test (`test ... run_benchmarks ... `) when the
    # output is not captured.
    classes = [match.group(1) for match in map(LISTED_NAME.search, output.splitlines()) if match]
    return list(dict.fromkeys(classes))


def run_benchmarks(
    side: Side,
    suite: str,
    classes: list[str] | None,
    env: dict[str, str],
    log: Path,
    echo: bool,
    shared: Path | None = None,
) -> str:
    """The benchmarks of `suite`: each of `classes` in a process of its own, or all of them in
    one when there is no list of classes."""
    if classes is None:
        return run_cargo(side, SUITES[suite]["run"], env, log, echo, measuring=True, shared=shared)
    output = ""
    for name in classes:
        class_log = log.with_name(f"{log.stem}-{name.replace('::', '-')}{log.suffix}")
        output += run_cargo(side, SUITES[suite]["run"], {**env, BENCH_CLASS: name}, class_log, echo, measuring=True, shared=shared)
    return output


def checkout_base(root: Path, scratch: Path, base: str) -> Path:
    """Checks out `base`, detached, in the worktree of the scratch folder (created on first use),
    and returns the worktree."""
    worktree = scratch / "base"
    common = Path(git(root, "rev-parse", "--path-format=absolute", "--git-common-dir")).resolve()
    if worktree.exists():
        theirs = git(worktree, "rev-parse", "--path-format=absolute", "--git-common-dir", check=False)
        if not theirs or Path(theirs).resolve() != common:
            raise GateError(f"{worktree} exists and is not a worktree of this repository; remove it or pass --scratch")
        # What an earlier run copied in is dropped before the checkout.
        git(worktree, "reset", "--hard", "-q")
        git(worktree, "clean", "-fdq")
        git(worktree, "checkout", "--detach", "-q", base)
    else:
        scratch.mkdir(parents=True, exist_ok=True)
        # --force: the path may be registered from an earlier scratch folder that was deleted.
        git(root, "worktree", "add", "--force", "--detach", str(worktree), base)
    checkout_submodules(root, worktree)
    return worktree


def checkout_submodules(root: Path, worktree: Path) -> None:
    """Fills the submodules of the base worktree that the candidate has checked out (the ProGPU
    engine the workspace builds) from the candidate's own copies: a clone that shares their objects,
    at the commit the base pins, not recursive. Nothing is fetched from the network; a submodule
    whose pinned commit the candidate's copy lacks is an error that says so."""
    for line in git(worktree, "ls-files", "-s").splitlines():
        mode, sha, _stage_path = line.split(" ", 2)
        if mode != "160000":
            continue
        path = _stage_path.split("\t", 1)[1]
        source = root / path
        if not (source / ".git").exists():
            continue
        if not git(source, "cat-file", "-t", f"{sha}^{{commit}}", check=False):
            raise GateError(f"the base pins {path} at {sha[:10]}, which the candidate's copy of it does not have; fetch it there")
        target = worktree / path
        if not (target / ".git").exists():
            if target.exists():
                shutil.rmtree(target)
            subprocess.run(["git", "clone", "-q", "--shared", "--no-checkout", str(source), str(target)], check=True)
        elif not git(target, "cat-file", "-t", f"{sha}^{{commit}}", check=False):
            git(target, "fetch", "-q", str(source), sha)
        git(target, "checkout", "--detach", "-q", "--force", sha)


def is_same_folder(one: Path, other: Path) -> bool:
    """Whether two folders hold the same files with the same content."""

    def files(folder: Path) -> dict[Path, Path]:
        return {path.relative_to(folder): path for path in folder.rglob("*") if path.is_file()}

    ours, theirs = files(one), files(other)
    return ours.keys() == theirs.keys() and all(path.read_bytes() == theirs[name].read_bytes() for name, path in ours.items())


def copy_benchmarks(root: Path, worktree: Path, suites: list[str], copy_gate: bool, device: Device | None) -> list[str]:
    """Copies into the source tree of the base the candidate's benchmark code the measured suites
    need when the base has none of it or `copy_gate` asks for it: the frame gate of the gauntlet,
    the frame benchmarks, their host on a device (the window suite with `--window-device`; with a
    host that is copied the frame benchmarks are copied as well, since the host is written for
    them), the framework benchmarks (when the base lacks one of their categories). The scenes are
    also copied when the base has others: what is counted on the two sides has to be one program,
    and a number that was given another meaning is no change of the framework. The frame gate and
    the frame benchmarks go together, since they count with the same code. Returns the folders
    copied."""
    wanted: list[tuple[Path, bool]] = []
    scenes = {"gauntlet", "frames", "operations"} & set(suites)
    if "gauntlet" in suites:
        wanted.append((GATE_SAMPLE, is_same_folder(root / GATE_SAMPLE, worktree / GATE_SAMPLE)))
    if scenes or "window" in suites:
        host = DEVICE_CRATES[device.kind] if device is not None and "window" in suites else None
        host_present = host is None or (worktree / host / "Cargo.toml").is_file()
        with_scenes = not scenes or is_same_folder(root / FRAMES_CRATE, worktree / FRAMES_CRATE)
        wanted.append((FRAMES_CRATE, host_present and with_scenes and (worktree / FRAMES_CRATE / "Cargo.toml").is_file()))
        if host is not None:
            wanted.append((host, host_present))
    if "framework" in suites:
        present = all((worktree / FRAMEWORK_CRATE / category).is_dir() for category in FRAMEWORK_CATEGORIES)
        wanted.append((FRAMEWORK_CRATE, present))

    copied = []
    for folder, present in wanted:
        if present and not copy_gate:
            continue
        target = worktree / folder
        if target.exists():
            shutil.rmtree(target)
        shutil.copytree(root / folder, target)
        manifest = worktree / "Cargo.toml"
        text = manifest.read_text(encoding="utf-8")
        member = f'"{folder.as_posix()}"'
        if member not in text:
            text, count = re.subn(r"(?m)^members = \[\n", f"members = [\n    {member},\n", text, count=1)
            if count != 1:
                raise GateError(f"cannot add {folder} to the members of {manifest}")
            manifest.write_text(text, encoding="utf-8")
        copied.append(folder.as_posix())
    if "capi" in suites:
        # Not crates of the workspace: the benchmarks of the crate, and the C twin with its makefile.
        bench = worktree / CAPI_BENCHES / "call_overhead.rs"
        if copy_gate or not bench.is_file() or CAPI_PROTOCOL not in bench.read_text(encoding="utf-8"):
            shutil.rmtree(worktree / CAPI_BENCHES, ignore_errors=True)
            shutil.copytree(root / CAPI_BENCHES, worktree / CAPI_BENCHES)
            copied.append(CAPI_BENCHES.as_posix())
        twin = worktree / CAPI_C_FILES[0]
        if copy_gate or not twin.is_file() or CAPI_PROTOCOL not in twin.read_text(encoding="utf-8"):
            for path in CAPI_C_FILES:
                shutil.copy2(root / path, worktree / path)
                copied.append(path.as_posix())
    return copied


@dataclass
class PerfReport:
    """What the `PERF` lines of a run of the frame benchmarks said, with the times in
    milliseconds from its start."""

    first_frame: float | None = None
    second_frame: float | None = None
    rates: list[float] = field(default_factory=list)
    # The scene the program says it shows (`PERF scene`; a program before that line says none).
    scene: str | None = None


class AndroidClock:
    """The times of the lines of `logcat -v threadtime`, by the clock of the device and from the
    start of the process of `application` (the `Start proc` line of the activity manager):
    neither the time the command that starts it takes nor the time a line takes to reach this
    machine is in them."""

    LINE = re.compile(r"^\d\d-\d\d (\d\d):(\d\d):(\d\d)\.(\d\d\d)\s+(\d+)\s+\d+\s+\w\s+(.*?)\s*: (.*)$")

    def __init__(self, application: str):
        self.started = re.compile(rf"^Start proc (\d+):{re.escape(application)}/")
        self.process: str | None = None
        self.start = 0.0

    def __call__(self, line: str) -> tuple[float, str] | None:
        """The time of `line` in milliseconds from the start of the process and what it says, or
        nothing for a line that is not of the process (one of a run before it among them)."""
        found = self.LINE.match(line)
        if found is None:
            return None
        hours, minutes, seconds, thousandths, process, tag, text = found.groups()
        at = ((int(hours) * 60 + int(minutes)) * 60 + int(seconds)) * 1000.0 + int(thousandths)
        if tag == ANDROID_SYSTEM_TAG:
            started = self.started.match(text)
            if started is not None:
                self.process, self.start = started.group(1), at
            return None
        if self.process is None or process != self.process or tag != ANDROID_TAG:
            return None
        # The line has the time of the day: a run over midnight goes on in the next one.
        return (at - self.start) % 86_400_000.0, text


def read_perf(
    command: list[str], env: dict[str, str] | None, cwd: Path | None, seconds: float, log: Path, echo: bool, launch=None, clock=None
) -> PerfReport:
    """Runs `command` for `seconds` and returns what its `PERF` lines said. `launch`, when given,
    is called once the command runs and starts what the command reports (on a device the command
    is the stream of its log); the run then lasts `seconds` from that call. The times count from
    the start of the command, with the time each line was read at, by a thread of its own
    (neither a pipe that blocks nor one that does not is the same on every system); or, with
    `clock`, they are what it says of each line (`AndroidClock`), and the log has the time each
    line was read at in front of it."""
    report = PerfReport()
    log.parent.mkdir(parents=True, exist_ok=True)
    lines: queue.Queue[tuple[float, str]] = queue.Queue()
    with open(log, "w", encoding="utf-8") as out:
        try:
            process = subprocess.Popen(
                command, cwd=cwd, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace"
            )
        except FileNotFoundError:
            raise GateError(f"{command[0]} cannot be started: it is not built, not installed or not in PATH") from None
        assert process.stdout is not None

        def pump(stream=process.stdout) -> None:
            for line in stream:
                lines.put((time.monotonic(), line.rstrip("\r\n")))

        threading.Thread(target=pump, daemon=True).start()
        try:
            start = time.monotonic()
            if launch is not None:
                launch()
            while True:
                left = start + seconds - time.monotonic()
                if left <= 0:
                    break
                try:
                    stamp, line = lines.get(timeout=min(left, 0.1))
                except queue.Empty:
                    if process.poll() is not None:
                        break
                    continue
                at = (stamp - start) * 1000.0
                out.write(line + "\n" if clock is None else f"{at:9.1f} {line}\n")
                if echo:
                    sys.stdout.write(f"  {line}\n")
                if clock is not None:
                    told = clock(line)
                    if told is None:
                        continue
                    at, line = told
                elif stamp < start:
                    continue
                if line.startswith("PERF scene "):
                    report.scene = line.split()[2]
                elif line.startswith("PERF first_frame") and report.first_frame is None:
                    report.first_frame = at
                elif line.startswith("PERF second_frame") and report.second_frame is None:
                    report.second_frame = at
                elif line.startswith("PERF fps "):
                    report.rates.append(float(line.split()[2]))
        finally:
            process.kill()
            process.wait()
    return report


def window_metrics(side: Side, scene: str, report: PerfReport, seconds: float, log: Path) -> list[tuple[Metric, float]]:
    """The metrics of a scene in a window: its first frame (the time from the start to its first
    animation frame), its second frame where the program reports one (the first frame is not
    drawn yet when it is reported: the second is the time by which the scene is on the screen)
    and its time a frame (from the median of its `PERF fps` lines after the first three)."""
    if report.scene is not None and report.scene != scene:
        raise GateError(f"[{side.name}] the program showed {report.scene} where {scene} was asked for; the log is {log}")
    if report.first_frame is None or len(report.rates) < 5:
        raise GateError(f"[{side.name}] {scene} drew no frames in {seconds:g} s; the log is {log}")
    rate = statistics.median(report.rates[3:])
    found = [
        (Metric(f"window/{scene} ms_per_frame", "ms", WINDOW_FACTOR, WINDOW_FRAME_FLOOR_MS), 1000.0 / rate),
        (Metric(f"window/{scene} first_frame_ms", "ms", WINDOW_FACTOR, WINDOW_FIRST_FRAME_FLOOR_MS), report.first_frame),
    ]
    if report.second_frame is not None:
        found.append(
            (Metric(f"window/{scene} second_frame_ms", "ms", WINDOW_FACTOR, WINDOW_FIRST_FRAME_FLOOR_MS), report.second_frame)
        )
    return found


def run_window(side: Side, scene: str, seconds: float, log: Path, echo: bool) -> list[tuple[Metric, float]]:
    """Opens `scene` in the desktop program of the frame benchmarks for `seconds` and returns its
    metrics (`window_metrics`)."""
    binary = side.target / PROFILE_FOLDER / (FRAMES_BINARY + (".exe" if os.name == "nt" else ""))
    env = {**os.environ, "FRAMES_SCENE": scene, "PERF_REPORT": "1", **backend_env(side)}
    # A program before the fonts were part of it reads them from this folder.
    env.setdefault("PERF_FONTS", str(side.root / "src/FerroUI.Themes.Material/Assets"))
    print(f"[{side.name}] {binary.name} {scene} for {seconds:g} s", flush=True)
    with empty_shader_folder(env) as env:
        report = read_perf([str(binary)], env, side.root, seconds, log, echo)
    return window_metrics(side, scene, report, seconds, log)


def capi_features(root: Path) -> list[str]:
    """The Cargo features of the areas of the C ABI of a tree: those the areas of its model name
    (`areas[].features`, or `feature`) that `ferroui-capi` declares in its `[features]`."""
    try:
        model = json.loads((root / CAPI_MODEL).read_text(encoding="utf-8"))
        manifest = (root / CAPI_MANIFEST).read_text(encoding="utf-8")
    except (OSError, ValueError):
        return []
    table = re.search(r"(?ms)^\[features\]\s*$(.*?)(?=^\[|\Z)", manifest)
    declared = set(re.findall(r"(?m)^([A-Za-z0-9_-]+)\s*=", table.group(1))) if table else set()
    wanted = set()
    for area in model.get("areas", []):
        features = area.get("features")
        if features is None:
            features = [area["feature"]] if area.get("feature") else []
        wanted.update(features)
    return sorted(wanted & declared)


def capi_args(side: Side, args: list[str]) -> list[str]:
    """`args` of the Rust benchmark of the C ABI with the features of the areas of `side`."""
    features = capi_features(side.root)
    return [*args, "--features", ",".join(features)] if features else list(args)


def capi_c_cargo_flags(side: Side) -> str:
    """The cargo flags of the library of the C twin of `side`: the tables of types and the
    features of its areas."""
    return CAPI_C_CARGO_FLAGS + "".join(f",{feature}" for feature in capi_features(side.root))


def capi_c_target(side: Side) -> Path:
    """The target folder of the C twin of a side: the library it links is built with other
    features than the Rust benchmark's, and the two builds would replace each other's library."""
    return side.target.with_name(side.target.name + "-capi-c")


def capi_c_available() -> bool:
    """Whether the C twin can be built here: make and a C compiler, not on Windows."""
    compiler = shlex.split(os.environ.get("CC", "cc"))[:1]
    return os.name != "nt" and shutil.which("make") is not None and bool(compiler) and shutil.which(compiler[0]) is not None


def capi_csharp_available(root: Path) -> bool:
    """Whether the C# call_overhead twin can be built and run for `root`."""
    return capi_c_available() and shutil.which("dotnet") is not None and (root / CAPI_CSHARP_PROJECT).is_file()


def capi_c_library(side: Side) -> Path:
    """The dynamic ferroui_capi library built beside the C twin of `side`."""
    suffix = "dylib" if platform.system() == "Darwin" else "so"
    return capi_c_target(side) / "release" / f"libferroui_capi.{suffix}"


def capi_csharp_dll(side: Side) -> Path:
    """The compiled C# call_overhead assembly built under the C twin target of `side`."""
    return capi_c_target(side) / "capi" / "csharp_call_overhead" / "call_overhead.dll"


def build_capi_csharp(side: Side, log: Path, echo: bool) -> None:
    """Builds the C# call_overhead benchmark reusing the dynamic library already built by `build_capi_c`."""
    out_dir = capi_csharp_dll(side).parent
    obj_dir = capi_c_target(side) / "capi" / "csharp_call_overhead_obj"
    out_dir.mkdir(parents=True, exist_ok=True)
    command = [
        "dotnet",
        "build",
        str(side.root / CAPI_CSHARP_PROJECT),
        "-c",
        "Release",
        f"-p:BaseIntermediateOutputPath={obj_dir}{os.sep}",
        "-o",
        str(out_dir),
    ]
    print(f"[{side.name}] {' '.join(shlex.quote(part) for part in command)}", flush=True)
    output = run_tool(command, env=dict(os.environ), cwd=side.root, log=log)
    if echo:
        sys.stdout.write(output)


def build_capi_c(side: Side, log: Path, echo: bool) -> None:
    """Builds the C twin of the benchmark of `side` (`make bench-build`), with the cargo of the
    gate for its library."""
    command = [
        "make",
        "-C",
        str(side.root / CAPI_SAMPLE),
        "bench-build",
        f"CARGO={shlex.join(cargo_command())}",
        f"CARGO_FLAGS={capi_c_cargo_flags(side)}",
        "PROFILE=release",
    ]
    env = {**os.environ, "CARGO_TARGET_DIR": str(capi_c_target(side))}
    print(f"[{side.name}] {' '.join(shlex.quote(part) for part in command)}", flush=True)
    output = run_tool(command, env=env, cwd=side.root, log=log)
    if echo:
        sys.stdout.write(output)


def run_capi(side: Side, env: dict[str, str], log: Path, echo: bool, with_c: bool, with_csharp: bool = False) -> str:
    """A run of the C ABI suite on `side`: the Rust benchmark, then the C and C# twins when built."""
    output = run_cargo(side, capi_args(side, SUITES["capi"]["run"]), env, log, echo, measuring=True)
    if not with_c:
        return output
    c_log = log.with_name(f"{log.stem}-c{log.suffix}")
    kept = kept_output(side, ["capi-c"], env, c_log)
    if kept is not None and kept.is_file():
        print(f"[{side.name}] kept from the run before: {c_log.name}", flush=True)
        output += kept.read_text(encoding="utf-8")
    else:
        binary = capi_c_target(side) / "capi" / "call_overhead"
        print(f"[{side.name}] {binary}", flush=True)
        try:
            result = subprocess.run(
                [str(binary)],
                cwd=side.root,
                env={**os.environ, **env},
                stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT,
                text=True,
                errors="replace",
                timeout=STALL_SECONDS,
            )
        except (OSError, subprocess.TimeoutExpired) as error:
            raise GateError(f"[{side.name}] {binary}: {error}") from None
        c_log.parent.mkdir(parents=True, exist_ok=True)
        c_log.write_text(result.stdout, encoding="utf-8")
        if echo:
            sys.stdout.write(result.stdout)
        if result.returncode != 0:
            raise GateError(f"[{side.name}] {binary} failed with status {result.returncode}; the log is {c_log}")
        if kept is not None:
            keep_output(kept, result.stdout)
        output += result.stdout
    if not with_csharp or not capi_csharp_dll(side).is_file():
        return output
    cs_log = log.with_name(f"{log.stem}-csharp{log.suffix}")
    kept_cs = kept_output(side, ["capi-csharp"], env, cs_log)
    if kept_cs is not None and kept_cs.is_file():
        print(f"[{side.name}] kept from the run before: {cs_log.name}", flush=True)
        return output + kept_cs.read_text(encoding="utf-8")
    dll = capi_csharp_dll(side)
    cs_env = {**os.environ, **env, "FERROUI_LIBRARY": str(capi_c_library(side))}
    print(f"[{side.name}] dotnet {dll}", flush=True)
    try:
        result = subprocess.run(
            ["dotnet", str(dll)],
            cwd=side.root,
            env=cs_env,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            errors="replace",
            timeout=STALL_SECONDS,
        )
    except (OSError, subprocess.TimeoutExpired) as error:
        raise GateError(f"[{side.name}] dotnet {dll}: {error}") from None
    cs_log.parent.mkdir(parents=True, exist_ok=True)
    cs_log.write_text(result.stdout, encoding="utf-8")
    if echo:
        sys.stdout.write(result.stdout)
    if result.returncode != 0:
        raise GateError(f"[{side.name}] dotnet {dll} failed with status {result.returncode}; the log is {cs_log}")
    if kept_cs is not None:
        keep_output(kept_cs, result.stdout)
    return output + result.stdout


def find_device(kind: str, identifier: str | None) -> Device:
    """The device of the window suite: an Android device or emulator that is running (its ABI is
    asked of it), or an iOS simulator that is booted."""
    device = Device(kind, identifier)
    if kind == "android":
        device.abi = run_tool(device.adb("shell", "getprop", "ro.product.cpu.abi")).strip()
        if device.abi not in ANDROID_TARGETS:
            raise GateError(f"the ABI of the Android device is {device.abi or 'unknown'}: one of {', '.join(ANDROID_TARGETS)} is needed")
        # A screen that is off draws no frames.
        run_tool(device.adb("shell", "input", "keyevent", "KEYCODE_WAKEUP"))
    else:
        run_tool(["xcrun", "simctl", "bootstatus", device.simulator])
    return device


def android_environment(root: Path) -> dict[str, str]:
    """The environment `scripts/android/env.sh` of a source tree sets for a build: the linker and
    the compilers of the NDK. The SDK is the one of ANDROID_HOME."""
    script = root / "scripts/android/env.sh"
    dump = "import json, os; print(json.dumps(dict(os.environ)))"
    output = run_tool(["bash", "-c", 'source "$1" >/dev/null && exec "$2" -c "$3"', "_", str(script), sys.executable, dump])
    return json.loads(output.strip().splitlines()[-1])


def device_application(side: Side) -> str:
    return f"{DEVICE_APPLICATION}.{side.name}"


def device_build_args(side: Side, device: Device) -> list[str]:
    extra = [] if side.backend == "skia" else ["--no-default-features", "--features", side.backend]
    if device.kind == "android":
        return ["build", "-p", ANDROID_PACKAGE, "--lib", "--target", device.target, "--release", *extra]
    return ["build", "-p", IOS_PACKAGE, "--target", device.target, "--release", "--bin", IOS_BINARY, *extra]


def build_device(side: Side, device: Device, scratch: Path, logs: Path, echo: bool) -> None:
    """Builds the host of the frame benchmarks of `side` for the device, packages it with the
    script of the platform (which is told that the build is done: the build goes through
    `run_cargo` like every other) and installs it, with an application id of the side."""
    out = scratch / f"device-{side.name}"
    application = device_application(side)
    name = f"Frames {side.name}"
    if device.kind == "android":
        env = android_environment(side.root)
        run_cargo(side, device_build_args(side, device), env, logs / f"build-window-{side.name}.log", echo)
        command = [
            "bash", str(side.root / "scripts/android/apk.sh"), "package", "--package", ANDROID_PACKAGE, "--release",
            "--abi", device.abi, "--application-id", application, "--label", name, "--out", str(out), "--no-cargo",
        ]  # fmt: skip
        output = run_tool(command, {**env, "CARGO_TARGET_DIR": str(side.target)}, side.root, logs / f"package-window-{side.name}.log")
        last = output.strip().splitlines()[-1] if output.strip() else ""
        if not last.startswith("APK: "):
            raise GateError(f"[{side.name}] apk.sh did not name its package; the log is {logs / f'package-window-{side.name}.log'}")
        package = last.removeprefix("APK: ").strip()
        print(f"[{side.name}] adb install {package}", flush=True)
        run_tool(device.adb("install", "-r", package), log=logs / f"install-window-{side.name}.log")
    else:
        sdk = run_tool(["xcrun", "--sdk", "iphonesimulator", "--show-sdk-path"]).strip()
        run_cargo(side, device_build_args(side, device), {"SDKROOT": sdk}, logs / f"build-window-{side.name}.log", echo)
        command = [
            "bash", str(side.root / "scripts/ios/bundle.sh"), "--package", IOS_PACKAGE, "--bin", IOS_BINARY,
            "--target", device.target, "--profile", "release", "--bundle-id", application, "--name", name,
            "--out", str(out), "--no-build",
        ]  # fmt: skip
        env = {**os.environ, "CARGO_TARGET_DIR": str(side.target)}
        output = run_tool(command, env, side.root, logs / f"package-window-{side.name}.log")
        bundle = output.strip().splitlines()[-1] if output.strip() else ""
        if not Path(bundle).is_dir():
            raise GateError(f"[{side.name}] bundle.sh did not name its bundle; the log is {logs / f'package-window-{side.name}.log'}")
        print(f"[{side.name}] simctl install {bundle}", flush=True)
        run_tool(["xcrun", "simctl", "install", device.simulator, bundle], log=logs / f"install-window-{side.name}.log")


def warm_device(side: Side, device: Device, scene: str) -> None:
    """Starts the application of `side` on the device with `scene` and stops it again, with
    nothing measured. An application started after another one ran starts later, before a line of
    its code runs (the system reads its pages again), and the second launch does not: the first
    scene of a side would be timed by which side went before it, so each side begins its scenes
    with a launch that does not count."""
    application = device_application(side)
    print(f"[{side.name}] {application} {scene} for {DEVICE_WARM_SECONDS:g} s, not measured", flush=True)
    if device.kind == "android":
        run_tool(device.adb("shell", "am", "force-stop", application))
        activity = f"{application}/{ANDROID_ACTIVITY}"
        run_tool(device.adb("shell", "am", "start", "-n", activity, "--es", "FRAMES_SCENE", scene))
        time.sleep(DEVICE_WARM_SECONDS)
        run_tool(device.adb("shell", "am", "force-stop", application))
    else:
        env = {**os.environ, "SIMCTL_CHILD_FRAMES_SCENE": scene}
        run_tool(["xcrun", "simctl", "launch", "--terminate-running-process", device.simulator, application], env)
        time.sleep(DEVICE_WARM_SECONDS)
        subprocess.run(["xcrun", "simctl", "terminate", device.simulator, application], capture_output=True)


def run_device_window(side: Side, device: Device, scene: str, seconds: float, log: Path, echo: bool) -> list[tuple[Metric, float]]:
    """Starts the application of `side` on the device with `scene` for `seconds` and returns its
    metrics (`window_metrics`). Android: the scene is an extra of the intent, and the lines are
    read from the log of the device, which is emptied first; the times are those of the device,
    from the start of the process (`AndroidClock`). iOS: the scene is in the environment of the
    process, and the lines are its standard output on the console of `simctl launch`; the times
    are from that command."""
    application = device_application(side)
    print(f"[{side.name}] {application} {scene} for {seconds:g} s", flush=True)
    if device.kind == "android":
        run_tool(device.adb("shell", "am", "force-stop", application))
        run_tool(device.adb("logcat", "-c"))
        start = device.adb("shell", "am", "start", "-n", f"{application}/{ANDROID_ACTIVITY}", "--es", "FRAMES_SCENE", scene)
        stream = device.adb("logcat", "-v", "threadtime", "-s", f"{ANDROID_TAG}:I", f"{ANDROID_SYSTEM_TAG}:I")
        clock = AndroidClock(application)
        try:
            report = read_perf(stream, None, None, seconds, log, echo, lambda: run_tool(start), clock)
        finally:
            run_tool(device.adb("shell", "am", "force-stop", application))
        if clock.process is None:
            raise GateError(
                f"[{side.name}] the log of the device does not say when the process of {application} started "
                f"(no `Start proc` line of {ANDROID_SYSTEM_TAG}); the log is {log}"
            )
    else:
        env = {**os.environ, "SIMCTL_CHILD_FRAMES_SCENE": scene, "SIMCTL_CHILD_PERF_REPORT": "1"}
        if side.backend != "skia":
            env["SIMCTL_CHILD_FERROUI_RENDERER"] = side.backend
        launch = ["xcrun", "simctl", "launch", "--console-pty", "--terminate-running-process", device.simulator, application]
        try:
            report = read_perf(launch, env, None, seconds, log, echo)
        finally:
            subprocess.run(["xcrun", "simctl", "terminate", device.simulator, application], capture_output=True)
    return window_metrics(side, scene, report, seconds, log)


def counter_check_args(package: str, features: str, test_filter: str, build: bool) -> list[str]:
    args = ["test", "-p", package, "--features", features, "--lib"]
    return [*args, "--no-run"] if build else [*args, test_filter]


TEST_RESULT = re.compile(r"^test result: \w+\. (\d+) passed; (\d+) failed;")


def run_counter_checks(candidate: Side, logs: Path, echo: bool) -> list[Row]:
    """Runs the counter-asserting tests of `COUNTER_CHECKS` on the candidate and returns a row of
    the table for each: the number of tests that passed, or FAILED (a test failed, or the filter
    selected none). A build that fails is an error of the gate, like the build of a suite."""
    rows = []
    for package, features, test_filter in COUNTER_CHECKS:
        name = f"{package}-{test_filter}"
        key = f"counters/{package} {test_filter}"
        run_cargo(candidate, counter_check_args(package, features, test_filter, True), {}, logs / f"build-counters-{name}.log", echo)
        log = logs / f"counters-{name}.log"
        try:
            run_cargo(candidate, counter_check_args(package, features, test_filter, False), {}, log, echo)
            succeeded = True
        except GateError:
            succeeded = False
        passed = failed = 0
        for line in log.read_text(encoding="utf-8").splitlines():
            match = TEST_RESULT.match(line.strip())
            if match:
                passed += int(match.group(1))
                failed += int(match.group(2))
        if succeeded and failed == 0 and passed > 0:
            rows.append(Row(key, "-", f"{passed} passed", "", "", "ok", False))
        else:
            reason = f"{failed} of {passed + failed} tests failed" if failed else "no test ran" if succeeded else "the run failed"
            print(f"[{candidate.name}] counters: {key}: {reason}; the log is {log}", flush=True)
            rows.append(Row(key, "-", "FAILED", "", "", "FAILED", True))
    return rows


def run_browser(root: Path, name: str, site: str, log: Path, echo: bool) -> tuple[list[tuple[Metric, float]], dict]:
    """Runs the page switches of `BROWSER_SCRIPT` on `site` (a folder or an address) in headless
    Chromium and returns, for every page and visit of its route, the masks the switch uploads,
    their pixels and the time to its first painted frame, and the whole result of the script
    (with `budget` and `over`, the switches over their budget)."""
    node = shutil.which("node")
    if node is None:
        raise GateError("the browser suite needs node on the PATH")
    if not re.match(r"^https?:", site) and not (Path(site) / "index.html").is_file():
        raise GateError(f"no site at {site}: build it with scripts/build-browser.sh control-catalog-browser")
    command = [node, str(root / BROWSER_SCRIPT), site, "--json"]
    print(f"[{name}] {' '.join(shlex.quote(part) for part in command)}", flush=True)
    log.parent.mkdir(parents=True, exist_ok=True)
    done = subprocess.run(command, cwd=root, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, check=False)
    log.write_text(done.stdout, encoding="utf-8")
    if echo:
        print(done.stdout, flush=True)
    lines = [line for line in done.stdout.splitlines() if line.startswith("{")]
    if done.returncode != 0 or not lines:
        raise GateError(f"[{name}] the page switches of {site} were not measured; the log is {log}")
    result = json.loads(lines[-1])
    found = []
    for visit in ("first", "again"):
        for page, numbers in result[visit].items():
            key = f"browser/{page} {'first visit' if visit == 'first' else 'shown again'}"
            found.append((Metric(f"{key} masks", "count", BROWSER_COUNT_FACTOR, BROWSER_MASKS_FLOOR), float(numbers["masks"])))
            found.append(
                (Metric(f"{key} mask pixels", "count", BROWSER_COUNT_FACTOR, BROWSER_MASK_PIXELS_FLOOR), float(numbers["maskPixels"]))
            )
            if numbers.get("paintedMs") is not None:
                found.append((Metric(f"{key} painted", "ms", BROWSER_TIME_FACTOR, BROWSER_TIME_FLOOR_MS), float(numbers["paintedMs"])))
    return found, result


def run_browser_budget(candidate: Side, site: str, logs: Path, echo: bool) -> list[Row]:
    """Checks the page switches of the candidate's site against the budget of `BROWSER_SCRIPT` and
    returns a row of the table for each budget: what the switch uploaded, what it may upload."""
    _, result = run_browser(candidate.root, candidate.name, site, logs / "browser-budget.log", echo)
    over = result.get("over", [])
    rows = []
    for visit, pages in result["budget"].items():
        for page, limits in pages.items():
            numbers = result[visit].get(page)
            label = f"{page} {'first visit' if visit == 'first' else 'shown again'}"
            for name, limit in limits.items():
                key = f"browser/{label} budget of {'masks' if name == 'masks' else 'mask pixels'}"
                if numbers is None:
                    rows.append(Row(key, "-", "FAILED", "", f"{limit:,.0f}", "FAILED", True))
                    continue
                kept = numbers[name] <= limit
                rows.append(
                    Row(key, "-", format_value(float(numbers[name]), "count"), "", f"{limit:,.0f}", "ok" if kept else "OVER BUDGET", not kept)
                )
    for line in over:
        print(f"[{candidate.name}] browser: over the budget: {line}", flush=True)
    return rows


def record(
    side: Side,
    found: list[tuple[Metric, float]],
    instructions: dict[str, float] | None = None,
    timelines: dict[str, Timeline] | None = None,
) -> None:
    for metric, value in found:
        side.metrics[metric.key] = metric
        side.values.setdefault(metric.key, []).append(value)
    for key, value in (instructions or {}).items():
        side.instructions.setdefault(key, []).append(value)
    for bench, timeline in (timelines or {}).items():
        side.timelines.setdefault(bench, []).append(timeline)


# --- the comparison -------------------------------------------------------------------------------


def format_value(value: float, unit: str) -> str:
    if unit == "ms":
        return f"{value:.3f} ms"
    if unit == "MB":
        return f"{value:.1f} MB"
    if unit == "bytes":
        return f"{value:.0f} bytes"
    if unit == "count":
        return f"{value:,.0f}" if value == int(value) else f"{value:,.1f}"
    if value < 1e3:
        return f"{value:.2f} ns"
    if value < 1e6:
        return f"{value / 1e3:.3f} us"
    if value < 1e9:
        return f"{value / 1e6:.3f} ms"
    return f"{value / 1e9:.3f} s"


@dataclass
class Row:
    key: str
    base: str
    candidate: str
    change: str
    tolerance: str
    verdict: str
    regressed: bool
    # The change of the instructions of an operation, for a benchmark both sides counted them for.
    instructions: str = ""
    # Whether what regressed is a time that decides: more rounds can then tell a disturbed round
    # from a change.
    measured: bool = False
    # Whether the median is over what a count, a picture, a memory or a time of a counted scene may rise by: it is measured again
    # until there are `CONFIRM_ROUNDS` rounds, also when the first ones do not lie apart.
    is_over: bool = False
    # The metrics a derived row is made of (default: its own key).
    of: tuple[str, ...] = ()
    # The rounds each side has when a row that `is_over` is decided.
    wanted: int = CONFIRM_ROUNDS

    def metrics(self) -> tuple[str, ...]:
        return self.of or (self.key,)


def quantile(values: list[float], share: float) -> float:
    ordered = sorted(values)
    place = share * (len(ordered) - 1)
    low = int(place)
    return ordered[low] + (ordered[min(low + 1, len(ordered) - 1)] - ordered[low]) * (place - low)


def is_apart(lower: list[float], higher: list[float]) -> bool:
    """Whether the rounds of two sides lie apart: three quarters of the one above three quarters of the
    other. One round in which the system took memory back, or drew three frames more, is not all of them."""
    return quantile(higher, 0.25) > quantile(lower, 0.75)


def scatter(*sides: list[float]) -> float:
    """How far a number moves with nothing changed: the widest two rounds of one and the same program."""
    return max(max(rounds) - min(rounds) for rounds in sides)


def is_confirmed_time(base: list[float], candidate: list[float]) -> bool:
    """Whether a time that is over its tolerance is a loss although the instructions are the same: both sides have the rounds to say so, the
    rounds lie apart, and the medians by more than the scatter of either side."""
    if min(len(base), len(candidate)) < CONFIRM_ROUNDS or not is_apart(base, candidate):
        return False
    return statistics.median(candidate) - statistics.median(base) > scatter(base, candidate)


def count_row(key: str, metric: Metric, limit: float, base: list[float], candidate: list[float]) -> Row:
    """The row of a count of work, of the pictures or of a memory: more of it is a regression whatever
    the times say, when the rounds of the two sides lie apart (`is_apart`)."""
    b, c = statistics.median(base), statistics.median(candidate)
    allowed = max(limit * abs(b), metric.floor)
    more, less = c - b > allowed, b - c > allowed
    apart = is_apart(base, candidate) if more else is_apart(candidate, base)
    apart = apart and (not metric.beyond_scatter or abs(c - b) > scatter(base, candidate))
    kind = "pictures" if PICTURES in key else "device" if key.endswith(tuple(DEVICE_COUNTS.values())) else "memory" if metric.unit in ("bytes", "MB") else "instructions"
    if (more or less) and not apart:
        verdict = "within the spread of its rounds"
    else:
        verdict = f"REGRESSED ({kind})" if more else "ok" if not less else "less memory" if kind == "memory" else "less work"
    change = f"{(c - b) / b * 100:+.2f} %" if b > 0 else ""
    return Row(key, format_value(b, metric.unit), format_value(c, metric.unit), change, f"{limit * 100:g} %", verdict, more and apart, is_over=more)


def pointer_rows(base: Side, candidate: Side) -> list[Row]:
    """A row for each scene with a pointer and each thread: what the pointer alone counts (`POINTER`), the median of the scene with it minus
    that of the scene without it."""
    rows = []
    for key in candidate.values:
        bench, _, name = key.rpartition(" ")
        still = f"{bench.removesuffix(POINTER)} {name}"
        if not bench.endswith(POINTER) or f" {name}" not in THREAD_INSTRUCTIONS:
            continue
        if not all(side.values.get(of) for side in (base, candidate) for of in (key, still)):
            continue
        b, c = (statistics.median(side.values[key]) - statistics.median(side.values[still]) for side in (base, candidate))
        noise = THREAD_TOLERANCE * statistics.median(base.values[key])
        more = c - b > max(POINTER_TOLERANCE * abs(b), POINTER_FLOOR, noise)
        verdict = "REGRESSED (instructions)" if more else "ok"
        change = f"{(c - b) / b * 100:+.1f} %" if b > 0 else ""
        cells_of = format_value(b, "count"), format_value(c, "count")
        rows.append(Row(f"{bench} alone {name}", *cells_of, change, f"{POINTER_TOLERANCE * 100:g} %", verdict, more, is_over=more, of=(key, still)))
    return rows


def later_start_rows(candidate: Side) -> list[Row]:
    """A row for each number of the candidate's fifth start in one folder, against its second (the first of the two columns): both find what the start
    before them kept, so the fifth must not take more, and must not leave more. What the base does is no excuse: a loss that comes with every start
    has no end."""
    rows = []
    for key, metric in candidate.metrics.items():
        bench, _, name = key.rpartition(" ")
        second = f"{bench} {name.removeprefix(FIFTH)}"
        if not name.startswith(FIFTH) or not candidate.values.get(key) or not candidate.values.get(second):
            continue
        row = count_row(f"{bench}: fifth start over the second, {name.removeprefix(FIFTH)}", metric, metric.limit or 0.0, candidate.values[second], candidate.values[key])
        row.of = (key, second)
        if row.regressed:
            row.verdict = "REGRESSED (more with every start)"
        rows.append(row)
    return rows


def is_slower_in_every_round(base: list[float], candidate: list[float], floor: float) -> bool:
    """Whether every round of the candidate took more than `RELEASE_TIME_TOLERANCE` and more than `floor` longer than the one of the base beside it."""
    return all(c > b * (1 + RELEASE_TIME_TOLERANCE) and c - b > floor for b, c in zip(base, candidate))


SLOWER_ALONE = "slower (time alone)"
# Of a number whose rounds lie further apart than main lies from itself: nobody knows, and the gate does not pass.
NOT_MEASURED = "NOT MEASURED (busy machine)"
# Of a number that is over what it may be and has not had the rounds to say whether that is a loss.
TOO_FEW_ROUNDS = "NOT MEASURED (too few rounds)"


@dataclass(frozen=True)
class FirstCount:
    """What a scene took when it was first kept, and the commit that was."""

    count: float
    commit: str


def read_first_counts(root: Path, build: str) -> dict[str, FirstCount]:
    path = root / FIRST_COUNTS
    if not path.is_file():
        return {}
    kept = json.loads(path.read_text(encoding="utf-8")).get(build, {})
    return {key: FirstCount(float(of["count"]), of["commit"]) for key, of in kept.items()}


def keep_first_counts(root: Path, build: str, commit: str, base: Side, candidate: Side) -> list[str]:
    """Writes the counts of the scenes only the candidate has that have none yet, and returns their names."""
    path = root / FIRST_COUNTS
    kept = json.loads(path.read_text(encoding="utf-8")) if path.is_file() else {}
    of_build = kept.setdefault(build, {})
    new = [key for key in new_counts(base, candidate) if key not in of_build]
    for key in new:
        of_build[key] = {"count": round(statistics.median(candidate.values[key]), 1), "commit": commit}
    if new:
        path.write_text(json.dumps(kept, indent=1, sort_keys=True) + "\n", encoding="utf-8")
    return new


def new_counts(base: Side, candidate: Side) -> list[str]:
    """The counts and memories of the scenes the base does not have. A time is not among them: it is that of a machine in an hour."""
    return [key for key, metric in candidate.metrics.items() if key not in base.values and key not in base.failed and candidate.values.get(key)
            and (metric.limit is not None or metric.unit == "MB")]


def counting_build(root: Path, profile: str, backend: str, frames: int | None, warmup: int | None) -> str | None:
    """What the counts of one and the same commit depend on besides: the build, the backend that draws, and how many frames are counted after how many
    others, since the work of the first frames and the memory are shared among them."""
    try:
        result = subprocess.run(["rustc", "-vV"], cwd=root, capture_output=True, text=True)
    except OSError:
        return None
    of = dict(line.split(": ", 1) for line in result.stdout.splitlines() if ": " in line)
    if result.returncode != 0 or not {"host", "release"} <= of.keys():
        return None
    return f"{profile}, {backend}, {frames or FRAMES} frames after {WARM_UP if warmup is None else warmup}, {of['host']}, rustc {of['release']}"


def against_scatter(metric: Metric, base: list[float], candidate: list[float]) -> str:
    """What the rounds of two sides say of a number that no count confirms: `higher` or `lower` by more than main lies from itself, `same`, or
    `busy` when the middle half of the rounds of one side is wider than that and does not lie apart from the other's."""
    b, c = statistics.median(base), statistics.median(candidate)
    known = max((metric.known or 0.0) * abs(b), metric.floor)
    if c - b > known and is_apart(base, candidate):
        return "higher"
    if any(quantile(rounds, 0.75) - quantile(rounds, 0.25) > known for rounds in (base, candidate)):
        return "busy"
    return "higher" if c - b > known else "lower" if b - c > known else "same"


def measured_row(key: str, metric: Metric, base: list[float], candidate: list[float], first: int | None, instructions: str) -> Row:
    """The row of a number that no count confirms. What the `first` rounds do not show to be the same is measured again `CONFIRM_ROUNDS` times, and
    these rounds alone decide: the first ones are what it was chosen by. Until they are there, and when they lie too far apart to say anything, the
    number is not measured, which is no pass."""
    if first is not None and min(len(base), len(candidate)) >= first:
        said = against_scatter(metric, base[:first], candidate[:first])
        base, candidate = (base[first:], candidate[first:]) if said in ("higher", "busy") else (base[:first], candidate[:first])
    else:
        said = against_scatter(metric, base, candidate)
    is_open = said in ("higher", "busy")
    is_decided = not is_open or min(len(base), len(candidate)) >= CONFIRM_ROUNDS
    if is_open and is_decided:
        said = against_scatter(metric, base, candidate)
    b, c = (statistics.median(rounds) if rounds else math.nan for rounds in (base, candidate))
    kind = "cycles" if key.endswith(tuple(CYCLES)) else "late frames" if metric.unit == "count" else "device" if "device" in key else "time"
    failed = not is_decided or said in ("higher", "busy")
    verdict = NOT_MEASURED if not is_decided or said == "busy" else f"REGRESSED ({kind})" if failed else "ok" if said == "same" else "faster"
    change = f"{(c - b) / b * 100:+.1f} %" if b > 0 and c == c else ""
    allowed = f"{metric.known * 100:g} %" if metric.known else format_value(metric.floor, metric.unit)
    cells_of = (format_value(value, metric.unit) if value == value else "-" for value in (b, c))
    return Row(key, *cells_of, change, allowed, verdict, failed, instructions, is_over=not is_decided, wanted=(first or 0) + CONFIRM_ROUNDS)


def compare(
    base: Side, candidate: Side, tolerance: float, first: int | None = None, kept: dict[str, FirstCount] | None = None, is_release: bool = False
) -> list[Row]:
    """The rows of all metrics. `first` is how many rounds each side was measured before anything was measured again, `kept` the first counts of the
    scenes the base does not have."""
    rows = []
    keys = list(dict.fromkeys([*candidate.metrics, *base.metrics, *sorted(candidate.failed | base.failed)]))
    for key in keys:
        metric = candidate.metrics.get(key) or base.metrics.get(key)
        if PICTURES in key and key not in candidate.metrics and key not in candidate.failed:
            # Only the candidate says that every frame of the scene is another picture.
            continue
        b = statistics.median(base.values[key]) if key in base.values else None
        c = statistics.median(candidate.values[key]) if key in candidate.values else None
        unit = metric.unit if metric else "ns"
        limit = tolerance if metric is None else tolerance * metric.factor if metric.limit is None else metric.limit
        cell_b = format_value(b, unit) if b is not None else ("FAILED" if key in base.failed else "-")
        cell_c = format_value(c, unit) if c is not None else ("FAILED" if key in candidate.failed else "-")
        if key in candidate.failed:
            rows.append(Row(key, cell_b, "FAILED", "", "", "FAILED", True))
            continue
        if b is None and c is not None and metric is not None and key not in base.failed and key in (kept or {}):
            was = kept[key]
            row = count_row(key, metric, limit, [was.count] * CONFIRM_ROUNDS, candidate.values[key])
            row.base += f" (first count, {was.commit})"
            rows.append(row)
            continue
        if b is None or c is None or metric is None:
            verdict = "new" if b is None else "missing"
            rows.append(Row(key, cell_b, cell_c, "", f"{limit * 100:g} %", verdict, c is None))
            continue
        change = (c - b) / b if b > 0 else 0.0
        counted = key in base.instructions and key in candidate.instructions
        if metric.known is not None:
            more = statistics.median(candidate.instructions[key]) / statistics.median(base.instructions[key]) - 1 if counted else 0.0
            rows.append(measured_row(key, metric, base.values[key], candidate.values[key], first, f"{more * 100:+.2f} %" if counted else ""))
            continue
        if metric.limit is not None or metric.unit == "MB":
            rows.append(count_row(key, metric, limit, base.values[key], candidate.values[key]))
            continue
        # The instructions of a scene are metrics of their own; those of a benchmark stand on the line of its time.
        is_scene = metric.unit == "ms"
        counts_b = statistics.median(base.instructions[key]) if counted else 0.0
        counts_c = statistics.median(candidate.instructions[key]) if counted else 0.0
        counts = (counts_c - counts_b) / counts_b if counts_b > 0 else 0.0
        more_work = (
            not is_scene
            and counts > INSTRUCTIONS_TOLERANCE
            and counts_c - counts_b > INSTRUCTIONS_FLOOR
            and min(candidate.instructions[key]) > max(base.instructions[key])
        )
        less_work = counted and counts < -INSTRUCTIONS_TOLERANCE and (
            max(candidate.instructions[key]) < min(base.instructions[key])
        )
        slower = change > limit and c - b > metric.floor
        # Of a scene, the same work in more time is measured again until it is known to be more than what the scene scatters by.
        much_slower = slower and counted and is_scene and change > TIME_TOLERANCE
        # Of a micro-benchmark only before a release, and only what no round contradicts.
        always_slower = is_release and counted and not is_scene and is_slower_in_every_round(base.values[key], candidate.values[key], metric.floor)
        if more_work:
            verdict, regressed = ("REGRESSED" if slower else "REGRESSED (instructions)"), True
        elif much_slower and is_confirmed_time(base.values[key], candidate.values[key]):
            verdict, regressed = "REGRESSED (time)", True
        elif always_slower and min(len(base.values[key]), len(candidate.values[key])) >= CONFIRM_ROUNDS:
            verdict, regressed = "REGRESSED (time)", True
        elif (slower or always_slower) and counted:
            # A build against itself has such lines.
            verdict, regressed = SLOWER_ALONE, False
        elif slower:
            verdict, regressed = "REGRESSED", True
        elif change < -limit and b - c > metric.floor:
            # Less time for the same work is what a quieter round looks like, and what a change of
            # the memory or of the layout of the code looks like: the line says which it cannot be.
            verdict, regressed = ("faster (time alone)" if counted and not less_work else "faster"), False
        else:
            verdict, regressed = "ok", False
        rows.append(
            Row(
                key,
                cell_b,
                cell_c,
                f"{change * 100:+.1f} %",
                f"{limit * 100:g} %",
                verdict,
                regressed,
                f"{counts * 100:+.2f} %" if counted else "",
                measured=regressed and not more_work and not much_slower and not always_slower,
                is_over=more_work or much_slower or always_slower,
            )
        )
    return rows


SIZED_KEY = re.compile(r"^(?P<name>[\w:]+\.\w+)\[(?P<parameter>\w+)=(?P<size>\d+)\]$")


def scaling_metrics(key: str) -> tuple[str, ...]:
    """The two benchmarks of a scaling pair, by its key."""
    sizes = re.match(r"^scaling/(.+\[\w+=)(\d+)\.\.(\d+)\]$", key)
    return tuple(f"{sizes[1]}{size}]" for size in (sizes[2], sizes[3])) if sizes else ()


def scaling_pairs(instructions: dict[str, list[float]]) -> dict[str, float]:
    """The scaling pairs among the benchmarks a side counted the instructions of: by the key of
    the pair (`scaling/<benchmark>[<parameter>=<size>..<larger size>]`), the instructions at the
    larger size over those at the smaller."""
    sized: dict[tuple[str, str], dict[int, float]] = {}
    for key, values in instructions.items():
        match = SIZED_KEY.match(key)
        if match and values and match["name"].rsplit(".", 1)[0] in SCALING_CLASSES:
            sized.setdefault((match["name"], match["parameter"]), {})[int(match["size"])] = statistics.median(values)
    pairs = {}
    for (name, parameter), sizes in sized.items():
        for size, counted in sizes.items():
            larger = sizes.get(size * SCALING_FACTOR)
            if larger is not None and counted > 0:
                pairs[f"scaling/{name}[{parameter}={size}..{size * SCALING_FACTOR}]"] = larger / counted
    return pairs


def scaling_rows(base: Side, candidate: Side) -> list[Row]:
    """A row for each scaling pair of the candidate: the ratio of the base, that of the candidate,
    and whether the candidate is over the limit of a pair (see `SCALING_CLASSES`)."""
    limit = SCALING_FACTOR * (1 + SCALING_TOLERANCE)
    ratios_b, ratios_c = scaling_pairs(base.instructions), scaling_pairs(candidate.instructions)
    rows = []
    for key, c in ratios_c.items():
        b = ratios_b.get(key)
        change = f"{(c - b) / b * 100:+.1f} %" if b else ""
        if c <= limit:
            verdict, regressed = "ok", False
        elif b is not None and b > limit and c <= b * (1 + INSTRUCTIONS_TOLERANCE):
            verdict, regressed = "over its limit (as the base)", False
        else:
            verdict, regressed = "REGRESSED (scaling)", True
        cells_of = f"{b:.2f}x" if b else "-", f"{c:.2f}x"
        rows.append(Row(key, *cells_of, change, f"{limit:g}x", verdict, regressed, is_over=regressed, of=scaling_metrics(key)))
    return rows


def follow_rows(base: Side, candidate: Side) -> list[Row]:
    """A row for each operation and thread: what it counts at its largest size over the smallest, on each side, against
    what the operation says its count follows (`CHANGE_TOLERANCE`)."""

    def ratios(side: Side) -> dict[tuple[str, str], tuple[float, float, float, tuple[str, ...]]]:
        sized: dict[tuple[str, str, str], dict[int, float]] = {}
        for key, metric in side.metrics.items():
            if metric.operation is not None and side.values.get(key):
                name, size, follows = metric.operation
                sized.setdefault((name, key.rsplit(" ", 1)[1], follows), {})[size] = statistics.median(side.values[key])
        found = {}
        for (name, thread, follows), sizes in sized.items():
            small, large = min(sizes), max(sizes)
            if small < large and sizes[small] > 0:
                key = f"{name.replace('operations/', 'follows/', 1)}[{small}..{large}] {thread}"
                of = tuple(f"{name}[{size}] {thread}" for size in (small, large))
                found[key, follows] = (sizes[large] / sizes[small], sizes[large] - sizes[small], large / small, of)
        return found

    ratios_b, ratios_c = ratios(base), ratios(candidate)
    rows = []
    for (key, follows), (c, more, larger, of) in ratios_c.items():
        b = ratios_b[key, follows][0] if (key, follows) in ratios_b else None
        limit = 1 + CHANGE_TOLERANCE if follows == "change" else larger * (1 + SCALING_TOLERANCE)
        if c <= limit or follows == "change" and more <= CHANGE_FLOOR:
            verdict, regressed = "ok", False
        elif b is not None and b > limit and c <= b * (1 + SCALING_TOLERANCE):
            verdict, regressed = "over its limit (as the base)", False
        else:
            verdict, regressed = f"REGRESSED (follows the {'size' if follows == 'change' else 'size more than once'})", True
        change = f"{(c - b) / b * 100:+.1f} %" if b else ""
        cells_of = f"{b:.2f}x" if b is not None else "-", f"{c:.2f}x"
        rows.append(Row(key, *cells_of, change, f"{limit:g}x", verdict, regressed, is_over=regressed, of=of))
    return rows


def pair_rows(base: Side, candidate: Side, tolerance: float) -> list[Row]:
    """A row for each pair of the C ABI benchmark the candidate measured: the generated function
    over the hand-written function of the same shape, on each side. Over 1 + `tolerance` times the
    factor of the hand-written time, and slower by more than the floor, is a regression, unless
    the base is over the limit as well and the candidate is not further over it than that
    tolerance: a finding the base has already."""

    def times(side: Side, key: str) -> tuple[float, float] | None:
        generated, hand_written = side.values.get(key + PAIR_GENERATED), side.values.get(key + PAIR_HAND_WRITTEN)
        if not generated or not hand_written:
            return None
        return statistics.median(generated), statistics.median(hand_written)

    rows = []
    keys = [key[: -len(PAIR_GENERATED)] for key in candidate.values if key.endswith(PAIR_GENERATED)]
    for key in keys:
        name = "pair/" + key.split("/", 2)[-1]
        c = times(candidate, key)
        if c is None:
            continue
        b = times(base, key)
        factor = TDG_SHORT_FACTOR if c[1] < TDG_SHORT_NS else TDG_FACTOR
        limit = 1 + tolerance * factor

        def over(pair: tuple[float, float]) -> bool:
            return pair[1] > 0 and pair[0] / pair[1] > limit and pair[0] - pair[1] > TDG_FLOOR_NS

        ratio_c = c[0] / c[1] if c[1] > 0 else 0.0
        ratio_b = b[0] / b[1] if b is not None and b[1] > 0 else None
        if over(c) and b is not None and over(b) and ratio_b is not None and ratio_c <= ratio_b * limit:
            verdict, regressed = "over its limit (as the base)", False
        elif over(c):
            verdict, regressed = "REGRESSED (pair)", True
        else:
            verdict, regressed = "ok", False
        rows.append(
            Row(
                name,
                f"{ratio_b:.3f} x" if ratio_b is not None else "-",
                f"{ratio_c:.3f} x",
                f"{(ratio_c / ratio_b - 1) * 100:+.1f} %" if ratio_b else "",
                f"{limit:.2f} x",
                verdict,
                regressed,
            )
        )
    return rows


def aggregate_timeline(rounds: list[Timeline]) -> Timeline:
    """Element-wise median across measured rounds of a benchmark's over-time timeline."""
    if len(rounds) == 1:
        return rounds[0]
    bucket_count = min((len(t.buckets) for t in rounds), default=0)
    buckets = [
        (
            statistics.median(t.buckets[i][0] for t in rounds),
            statistics.median(t.buckets[i][1] for t in rounds),
        )
        for i in range(bucket_count)
    ]
    return Timeline(
        bench=rounds[0].bench,
        wall_p50_ms=statistics.median(t.wall_p50_ms for t in rounds),
        wall_p95_ms=statistics.median(t.wall_p95_ms for t in rounds),
        wall_p99_ms=statistics.median(t.wall_p99_ms for t in rounds),
        wall_max_ms=statistics.median(t.wall_max_ms for t in rounds),
        worst_window_ms=statistics.median(t.worst_window_ms for t in rounds),
        early_mean_ms=statistics.median(t.early_mean_ms for t in rounds),
        late_mean_ms=statistics.median(t.late_mean_ms for t in rounds),
        drift_ratio=statistics.median(t.drift_ratio for t in rounds),
        spike_count=int(round(statistics.median(t.spike_count for t in rounds))),
        spike_pct=statistics.median(t.spike_pct for t in rounds),
        buckets=buckets,
        counted=all(t.counted for t in rounds),
        must_be_told=all(t.must_be_told for t in rounds),
    )


def overtime_rows(base: Side, candidate: Side, tolerance: float) -> list[Row]:
    """Over-time stability checks for every benchmark that emitted a timeline: progressive drift
    (`drift_ratio` = late/early quarter mean) and frame-drop hitch rate (`spike_pct`). They are times:
    of a scene that is counted they are confirmed as those are (`is_confirmed_time`), against the
    limit itself where the base has no such scene."""

    def judged(name: str, limit: float, verdict: str) -> tuple[str, bool]:
        if not must_confirm:
            return verdict, True
        before = [getattr(timeline, name) for timeline in b_rounds] if b_rounds else [limit] * CONFIRM_ROUNDS
        is_loss = is_confirmed_time(before, [getattr(timeline, name) for timeline in c_rounds])
        return (verdict, True) if is_loss else (NOT_MEASURED, True) if c.must_be_told else (SLOWER_ALONE, False)

    rows: list[Row] = []
    benches = list(dict.fromkeys([*candidate.timelines, *base.timelines]))
    for bench in benches:
        c_rounds = candidate.timelines.get(bench)
        if not c_rounds:
            continue
        c = aggregate_timeline(c_rounds)
        b_rounds = base.timelines.get(bench)
        b = aggregate_timeline(b_rounds) if b_rounds else None
        must_confirm = c.counted and (b is None or b.counted)
        of = (f"{bench} wall_ms_per_frame",)

        # 1. Progressive over-time drift (late-quarter mean / early-quarter mean).
        late_delta = c.late_mean_ms - c.early_mean_ms
        drift_change = f"{(c.drift_ratio - b.drift_ratio) / b.drift_ratio * 100:+.1f} %" if b and b.drift_ratio > 0 else ""
        if c.drift_ratio <= DRIFT_RATIO_LIMIT or late_delta <= DRIFT_FLOOR_MS:
            verdict, regressed = "ok", False
        elif b is not None and b.drift_ratio > DRIFT_RATIO_LIMIT and (
            c.drift_ratio <= b.drift_ratio * (1.0 + tolerance * 2.0) or c.drift_ratio - b.drift_ratio <= DRIFT_DELTA_MIN
        ):
            verdict, regressed = "over its limit (as the base)", False
        else:
            verdict, regressed = judged("drift_ratio", DRIFT_RATIO_LIMIT, "REGRESSED (over-time drift)")
        rows.append(
            Row(
                f"{bench} drift_ratio",
                f"{b.drift_ratio:.2f}x" if b else "-",
                f"{c.drift_ratio:.2f}x",
                drift_change,
                f"<= {DRIFT_RATIO_LIMIT:.2f}x",
                verdict,
                regressed,
                is_over=must_confirm and (regressed or verdict == SLOWER_ALONE),
                of=of,
            )
        )

        # 2. Frame-drop hitch rate (% of frames > max(2*p50, p50 + 4ms)).
        spike_change = f"{c.spike_pct - b.spike_pct:+.1f} pp" if b is not None else ""
        if c.spike_pct <= SPIKE_PCT_LIMIT:
            verdict, regressed = "ok", False
        elif b is not None and b.spike_pct > SPIKE_PCT_LIMIT and c.spike_pct <= b.spike_pct + SPIKE_PCT_DELTA:
            verdict, regressed = "over its limit (as the base)", False
        else:
            verdict, regressed = judged("spike_pct", SPIKE_PCT_LIMIT, "REGRESSED (frame spikes)")
        rows.append(
            Row(
                f"{bench} spike_pct",
                f"{b.spike_pct:.1f} %" if b is not None else "-",
                f"{c.spike_pct:.1f} %",
                spike_change,
                f"<= {SPIKE_PCT_LIMIT:.1f} %",
                verdict,
                regressed,
                is_over=must_confirm and (regressed or verdict == SLOWER_ALONE),
                of=of,
            )
        )
    return rows


SPARK_BLOCKS = "▁▂▃▄▅▆▇█"


def sparkline(values: list[float], lo: float | None = None, hi: float | None = None) -> str:
    """Maps a sequential series of frame times onto Unicode block characters."""
    if not values:
        return ""
    mn = min(values) if lo is None else lo
    mx = max(values) if hi is None else hi
    span = mx - mn
    if span <= 1e-6:
        return SPARK_BLOCKS[0] * len(values)
    out = []
    for v in values:
        idx = int(round((v - mn) / span * (len(SPARK_BLOCKS) - 1)))
        out.append(SPARK_BLOCKS[max(0, min(len(SPARK_BLOCKS) - 1, idx))])
    return "".join(out)


def text_timelines(base: Side, candidate: Side) -> str:
    """Terminal over-time frame graphs (shared-scale sparklines + tail/drift/spike summary)."""
    benches = list(dict.fromkeys([*candidate.timelines, *base.timelines]))
    if not benches:
        return ""
    lines = ["Over-time frame wall graphs (24 sequential buckets, shared scale per scene, lower is better):"]
    for bench in benches:
        b = aggregate_timeline(base.timelines[bench]) if base.timelines.get(bench) else None
        c = aggregate_timeline(candidate.timelines[bench]) if candidate.timelines.get(bench) else None
        series_all = [m for t in (b, c) if t for m, _ in t.buckets]
        lo = min(series_all) if series_all else 0.0
        hi = max(series_all) if series_all else 1.0
        lines.append(f"  {bench} (scale {lo:.2f}..{hi:.2f} ms):")
        for label, tl in (("base     ", b), ("candidate", c)):
            if tl is None:
                continue
            bar = sparkline([m for m, _ in tl.buckets], lo, hi)
            lines.append(
                f"    {label} [{bar}] p50={tl.wall_p50_ms:.2f} p95={tl.wall_p95_ms:.2f} "
                f"p99={tl.wall_p99_ms:.2f} max={tl.wall_max_ms:.2f} worst16={tl.worst_window_ms:.2f} ms "
                f"drift={tl.drift_ratio:.2f}x ({tl.early_mean_ms:.2f}->{tl.late_mean_ms:.2f}) "
                f"spikes={tl.spike_count} ({tl.spike_pct:.1f}%)"
            )
    return "\n".join(lines)


def markdown_timelines(base: Side, candidate: Side) -> str:
    """Markdown over-time summary table plus native GitHub Mermaid `xychart-beta` frame-time graphs."""
    benches = list(dict.fromkeys([*candidate.timelines, *base.timelines]))
    if not benches:
        return ""
    out = [
        "#### Over-time frame stability & graphs",
        "",
        "| Scene | Side | p50 | p95 | p99 | Max | Worst 16f | Early -> Late (Drift) | Spikes | Timeline |",
        "|---|---|---:|---:|---:|---:|---:|---:|---:|---|",
    ]
    for bench in benches:
        b = aggregate_timeline(base.timelines[bench]) if base.timelines.get(bench) else None
        c = aggregate_timeline(candidate.timelines[bench]) if candidate.timelines.get(bench) else None
        series_all = [m for t in (b, c) if t for m, _ in t.buckets]
        lo = min(series_all) if series_all else 0.0
        hi = max(series_all) if series_all else 1.0
        for label, tl in (("base", b), ("candidate", c)):
            if tl is None:
                continue
            bar = sparkline([m for m, _ in tl.buckets], lo, hi)
            out.append(
                f"| `{bench}` | {label} | {tl.wall_p50_ms:.2f} ms | {tl.wall_p95_ms:.2f} ms | "
                f"{tl.wall_p99_ms:.2f} ms | {tl.wall_max_ms:.2f} ms | {tl.worst_window_ms:.2f} ms | "
                f"{tl.early_mean_ms:.2f} -> {tl.late_mean_ms:.2f} ms ({tl.drift_ratio:.2f}x) | "
                f"{tl.spike_count} ({tl.spike_pct:.1f}%) | `{bar}` |"
            )
    for bench in benches:
        b = aggregate_timeline(base.timelines[bench]) if base.timelines.get(bench) else None
        c = aggregate_timeline(candidate.timelines[bench]) if candidate.timelines.get(bench) else None
        ref = c or b
        if ref is None or not ref.buckets:
            continue
        n = len(ref.buckets)
        ymax = max(
            [mx for t in (b, c) if t for _, mx in t.buckets] + [1.0]
        )
        ymax_round = round(ymax * 1.15, 2)
        xs = ", ".join(str(i + 1) for i in range(n))
        out.extend([
            "",
            "```mermaid",
            "xychart-beta",
            f'    title "{bench} frame wall time over time (ms, lower is better)"',
            f"    x-axis [{xs}]",
            f'    y-axis "ms / frame" 0 --> {ymax_round}',
        ])
        if b and b.buckets:
            vals = ", ".join(f"{m:.2f}" for m, _ in b.buckets[:n])
            out.append(f"    line [{vals}]")
        if c and c.buckets:
            vals = ", ".join(f"{m:.2f}" for m, _ in c.buckets[:n])
            out.append(f"    line [{vals}]")
            peaks = ", ".join(f"{mx:.2f}" for _, mx in c.buckets[:n])
            out.append(f"    line [{peaks}]")
        out.append("```")
        legend_parts = []
        if b and b.buckets:
            legend_parts.append("series 1: base bucket mean")
        if c and c.buckets:
            idx = 2 if (b and b.buckets) else 1
            legend_parts.append(f"series {idx}: candidate bucket mean")
            legend_parts.append(f"series {idx + 1}: candidate bucket max")
        out.append(f"_{bench} chart legend ({'; '.join(legend_parts)})._")
    return "\n".join(out)


def write_svg_graph(path: Path, base: Side, candidate: Side) -> None:
    """Writes a standalone multi-panel SVG graph of frame wall time over time (no third-party deps)."""
    benches = list(dict.fromkeys([*candidate.timelines, *base.timelines]))
    if not benches:
        return
    width = 960
    panel_h = 230
    pad_l, pad_r, pad_t, pad_b = 64, 24, 42, 34
    plot_w = width - pad_l - pad_r
    plot_h = panel_h - pad_t - pad_b
    total_h = 44 + len(benches) * panel_h
    parts = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{total_h}" viewBox="0 0 {width} {total_h}">',
        '<style>text{font-family:-apple-system,BlinkMacSystemFont,Segoe UI,sans-serif;fill:#1f2937}'
        '.title{font-size:15px;font-weight:600}.sub{font-size:12px;fill:#4b5563}.axis{font-size:11px;fill:#6b7280}</style>',
        f'<rect width="{width}" height="{total_h}" fill="#ffffff"/>',
        '<text x="20" y="26" class="title">FerroUI Over-Time Frame Wall Latency (ms, lower is better)</text>',
        '<text x="540" y="26" class="sub">Blue: candidate mean | Red dotted: candidate max | Slate dashed: base mean</text>',
    ]
    for idx, bench in enumerate(benches):
        y0 = 40 + idx * panel_h
        b = aggregate_timeline(base.timelines[bench]) if base.timelines.get(bench) else None
        c = aggregate_timeline(candidate.timelines[bench]) if candidate.timelines.get(bench) else None
        all_vals = [v for t in (b, c) if t for pair in t.buckets for v in pair]
        ymax = max(all_vals, default=1.0) * 1.15
        if ymax <= 0:
            ymax = 1.0
        parts.append(f'<rect x="{pad_l}" y="{y0 + pad_t}" width="{plot_w}" height="{plot_h}" fill="#f9fafb" stroke="#e5e7eb"/>')
        summary_bits = []
        if b:
            summary_bits.append(f"base p95={b.wall_p95_ms:.2f}ms drift={b.drift_ratio:.2f}x")
        if c:
            summary_bits.append(
                f"cand p50={c.wall_p50_ms:.2f} p95={c.wall_p95_ms:.2f} p99={c.wall_p99_ms:.2f} "
                f"max={c.wall_max_ms:.2f}ms drift={c.drift_ratio:.2f}x spikes={c.spike_pct:.1f}%"
            )
        parts.append(f'<text x="{pad_l}" y="{y0 + 26}" class="title">{bench}</text>')
        parts.append(f'<text x="{pad_l + 150}" y="{y0 + 26}" class="sub">{" | ".join(summary_bits)}</text>')
        for step in range(5):
            gy = y0 + pad_t + plot_h * step / 4.0
            val = ymax * (1.0 - step / 4.0)
            parts.append(f'<line x1="{pad_l}" y1="{gy:.1f}" x2="{pad_l + plot_w}" y2="{gy:.1f}" stroke="#e5e7eb" stroke-dasharray="2,3"/>')
            parts.append(f'<text x="{pad_l - 8}" y="{gy + 4:.1f}" text-anchor="end" class="axis">{val:.1f}</text>')

        def polyline(series: list[float], color: str, stroke_w: float, dash: str = "") -> str:
            if not series:
                return ""
            n = max(1, len(series) - 1)
            pts = " ".join(
                f"{pad_l + plot_w * i / n:.1f},{y0 + pad_t + plot_h * (1.0 - min(v, ymax) / ymax):.1f}"
                for i, v in enumerate(series)
            )
            dash_attr = f' stroke-dasharray="{dash}"' if dash else ""
            return f'<polyline fill="none" stroke="{color}" stroke-width="{stroke_w}"{dash_attr} points="{pts}"/>'

        if b and b.buckets:
            parts.append(polyline([m for m, _ in b.buckets], "#64748b", 2.0, "6,4"))
        if c and c.buckets:
            parts.append(polyline([mx for _, mx in c.buckets], "#ef4444", 1.5, "3,3"))
            parts.append(polyline([m for m, _ in c.buckets], "#2563eb", 2.5))
        parts.append(f'<text x="{pad_l}" y="{y0 + pad_t + plot_h + 18}" class="axis">Start of measured frames</text>')
        parts.append(f'<text x="{pad_l + plot_w}" y="{y0 + pad_t + plot_h + 18}" text-anchor="end" class="axis">End of measured frames</text>')
    parts.append("</svg>\n")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("\n".join(parts), encoding="utf-8")


HEADER = ("Metric", "Base", "Candidate", "Change", "Instructions", "Tolerance", "Verdict")
INSTRUCTIONS_COLUMN = HEADER.index("Instructions")


def is_within_spread(base: Side, candidate: Side, key: str) -> bool:
    """Whether the change of a metric's median is smaller than the spread of its rounds on either
    side: then one disturbed round can account for it, and more rounds are needed to tell."""
    b, c = base.values.get(key), candidate.values.get(key)
    if not b or not c or len(b) < 2 or len(c) < 2:
        return False
    change = statistics.median(c) - statistics.median(b)
    return change < max(max(b) - min(b), max(c) - min(c))


@dataclass
class Judge:
    """The rows that decide, and what is measured again before they do."""

    base: Side
    candidate: Side
    tolerance: float
    # The suite each metric came from.
    suite_of: dict[str, str]
    batch: bool
    # Measures a round of some suites, of them the scenes and classes of some metrics: its index, the suites, the rounds there are then, the metrics.
    measure: Callable[[int, list[str], int, set[str]], None]
    # The rounds every line has before a line is measured again.
    first: int | None = None
    # The first counts of the scenes the base does not have.
    kept: dict[str, FirstCount] = field(default_factory=dict)
    is_release: bool = False

    def rows(self) -> list[Row]:
        return [
            *compare(self.base, self.candidate, self.tolerance, self.first, self.kept, self.is_release),
            *pointer_rows(self.base, self.candidate),
            *later_start_rows(self.candidate),
            *scaling_rows(self.base, self.candidate),
            *follow_rows(self.base, self.candidate),
            *overtime_rows(self.base, self.candidate, self.tolerance),
        ]

    def verdicts(self) -> list[Row]:
        """The rows when nothing is measured any more. A line that is over what it may be, that no verdict calls a loss and that has not had its rounds is
        not measured: nobody has looked."""
        rows = self.rows()
        for row in rows:
            if row.is_over and not row.regressed and 0 < self.rounds_of_row(row) < row.wanted:
                row.verdict, row.regressed = TOO_FEW_ROUNDS, True
        return rows

    def rounds_of(self, key: str) -> int:
        """The rounds both sides have of a metric (the count of a benchmark stands beside its time); those of the candidate where the base does not
        have it, which is then held against a limit or a first count."""
        of_base, of_candidate = (len(side.values.get(key, side.instructions.get(key, []))) for side in (self.base, self.candidate))
        return min(of_base, of_candidate) if of_base else of_candidate

    def rounds_of_row(self, row: Row) -> int:
        return min(self.rounds_of(key) for key in row.metrics())

    def is_doubtful(self, row: Row) -> bool:
        rounds = self.rounds_of_row(row)
        if row.is_over or row.regressed and self.batch and self.suite_of.get(row.key) in HARNESS_SUITES:
            return 0 < rounds < row.wanted
        return row.measured and is_within_spread(self.base, self.candidate, row.key)

    def confirm(self, done: int, most: int, wanted: set[str] | None = None) -> int:
        """Measures the lines that are not decided again (of the rows `wanted`, or all) until they are, at `most` that many rounds, and
        returns how many there are then."""
        while done < most:
            rows = [row for row in self.rows() if (wanted is None or row.key in wanted) and self.is_doubtful(row)]
            keys = {key for row in rows for key in row.metrics() if key in self.suite_of}
            if not keys:
                break
            print(f"not decided yet: {', '.join(row.key for row in rows)}; measuring their scenes and classes again", flush=True)
            self.measure(done, list(dict.fromkeys(self.suite_of[key] for key in sorted(keys))), done + 1, keys)
            done += 1
        return done

    def more_work(self) -> list[str]:
        """The benchmarks and scaling pairs that take more instructions."""
        return [row.key for row in self.rows() if row.is_over and all(self.suite_of.get(key) in HARNESS_SUITES for key in row.metrics())]


def cells(row: Row) -> tuple[str, ...]:
    return (row.key, row.base, row.candidate, row.change, row.instructions, row.tolerance, row.verdict)


def table_of(rows: list[Row]) -> list[tuple[str, ...]]:
    """The header and the lines of `rows`, without the column of the instructions when no row
    has them."""
    table = [HEADER, *(cells(row) for row in rows)]
    if any(row.instructions for row in rows):
        return table
    return [line[:INSTRUCTIONS_COLUMN] + line[INSTRUCTIONS_COLUMN + 1 :] for line in table]


def text_table(rows: list[Row]) -> str:
    table = table_of(rows)
    widths = [max(len(line[column]) for line in table) for column in range(len(table[0]))]
    out = []
    for index, line in enumerate(table):
        out.append(
            "  ".join(
                cell.ljust(widths[column]) if column == 0 else cell.rjust(widths[column])
                for column, cell in enumerate(line)
            )
        )
        if index == 0:
            out.append("  ".join("-" * width for width in widths))
    return "\n".join(out)


def markdown_table(rows: list[Row]) -> str:
    header, *lines = table_of(rows)
    out = ["| " + " | ".join(header) + " |", "|---|" + "---:|" * (len(header) - 2) + "---|"]
    for key, *rest in lines:
        out.append("| `" + key + "` | " + " | ".join(rest) + " |")
    return "\n".join(out)


# --- main -----------------------------------------------------------------------------------------


def arguments(given: list[str]) -> argparse.Namespace:
    """The options of a command, with what follows from them."""
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--base", help="the base commit (default: the merge-base of HEAD with origin/main)")
    parser.add_argument(
        "--backend",
        choices=BACKENDS,
        default="skia",
        help="the render backend of the candidate in the frames, gauntlet and window suites (default skia)",
    )
    parser.add_argument(
        "--base-backend",
        choices=BACKENDS,
        help="the render backend of the base in the frames, gauntlet and window suites (default: that of --backend); with "
        "--base HEAD and another --backend, one checkout is measured on two backends",
    )
    parser.add_argument("--rounds", type=int, default=3, help="measured rounds per side (default 3)")
    parser.add_argument(
        "--max-rounds",
        type=int,
        help="the rounds per side up to which a metric over its tolerance is measured again (default 9, and as many as its last "
        f"{CONFIRM_ROUNDS} rounds need; a count that is over it is decided by {CONFIRM_ROUNDS}); never less than --rounds and {CONFIRM_ROUNDS} more, "
        "which a loss of time needs to be told",
    )
    parser.add_argument(
        "--resume",
        help="a folder that keeps what each measuring run printed: a gate that was stopped half way is started "
        "again with the same folder and does not measure again what it has (a folder for one gate: the same base, "
        "the same candidate, the same options)",
    )
    parser.add_argument(
        "--keep-going",
        action="store_true",
        help="measure every round although a line takes more instructions after the first (the gate stops there: "
        "instructions do not change from round to round)",
    )
    parser.add_argument(
        "--only",
        default="all",
        help="what to measure, comma separated: counters, gauntlet, frames, framework, tdg, capi, window, or all (default all); "
        "browser only when it is named",
    )
    parser.add_argument(
        "--browser-site",
        help="the ControlCatalog site of the candidate for the browser suite: a folder built by scripts/build-browser.sh or an address",
    )
    parser.add_argument("--browser-base-site", help="the site of the base, to measure the two against each other as well")
    parser.add_argument(
        "--capi-filter",
        help="CALL_OVERHEAD_FILTER of the C ABI benchmarks: parts of `<group>/<case>`, comma separated (frames/,signals/); "
        "default: every case. For a narrow change; a full gate runs every case",
    )
    parser.add_argument("--framework-filter", default=FRAMEWORK_FILTER, help=f"FERROUI_BENCH_FILTER of the framework run (default {FRAMEWORK_FILTER})")
    parser.add_argument("--window-seconds", type=float, default=12.0, help="how long the window suite runs each scene (default 12)")
    parser.add_argument(
        "--window-scenes",
        default=",".join(WINDOW_SCENES),
        help=f"the scenes of the window suite (default {','.join(WINDOW_SCENES)}; the PDF scenes {','.join(PDF_SCENES)} when named)",
    )
    parser.add_argument(
        "--window-device",
        choices=sorted(DEVICE_CRATES),
        help="run the window suite on a device instead of this machine: an Android device or emulator that is running, or an iOS simulator that is booted",
    )
    parser.add_argument("--device-id", help="the device of --window-device: the serial of adb, or the identifier of the simulator (default: the one that runs)")
    parser.add_argument(
        "--base-dir",
        help="the source tree of the base, as it is, instead of a worktree the gate checks out; needed where the candidate is not a git checkout",
    )
    parser.add_argument("--tolerance", type=float, default=0.05, help="the allowed slowdown, as a fraction (default 0.05)")
    parser.add_argument("--tdg-filter", help="FERROUI_BENCH_FILTER of the TreeDataGrid run: parts of names, comma separated")
    parser.add_argument("--tdg-iterations", type=int, default=7, help="FERROUI_BENCH_ITERATIONS of the TreeDataGrid run (default 7)")
    parser.add_argument("--tdg-warmup", type=int, default=2, help="FERROUI_BENCH_WARMUP of the TreeDataGrid run (default 2)")
    parser.add_argument(
        "--tdg-min-iteration-ms", type=int, default=250, help="FERROUI_BENCH_MIN_ITERATION_MS of the TreeDataGrid run (default 250)"
    )
    parser.add_argument("--frames", type=int, help="GATE_FRAMES of the frame gate (its default: 240)")
    parser.add_argument(
        "--quick",
        action="store_true",
        help=f"a reduced gate of a narrow change: 2 rounds (up to {2 + CONFIRM_ROUNDS} for what is over its tolerance), "
        "120 frames a scene; with --frames-filter, --framework-filter and --capi-filter naming what "
        "the change can move. Instructions decide; the full gate runs on the top of the stack",
    )
    parser.add_argument(
        "--profile",
        choices=("release", "dist"),
        default="release",
        help="the cargo profile of the desktop suites (default release). The gate before a release (--release) uses dist, "
        "the build that ships; its first run in a target folder builds native Skia there",
    )
    parser.add_argument(
        "--release",
        action="store_true",
        help=f"the gate before a release: every suite with --profile dist in {CONFIRM_ROUNDS} rounds; a micro-benchmark that takes more than "
        f"{RELEASE_TIME_TOLERANCE * 100:g} %% longer in every round fails it with the same instructions as well",
    )
    parser.add_argument(
        "--keep-first-counts",
        action="store_true",
        help=f"write what the scenes count that the base does not have into {FIRST_COUNTS}, with this commit: from then on they are held against it",
    )
    parser.add_argument(
        "--batch",
        action="store_true",
        help="the gate of a batch of stacks merged together: frames and framework, 3 timed rounds of the "
        "frame scenes at 120 frames, 1 round of the micro-benchmarks; a micro-benchmark line that takes more "
        "instructions is measured again alone, and so is a scene that is slower; a micro-benchmark that moved in time alone does not fail the gate",
    )
    parser.add_argument(
        "--no-base-cache",
        action="store_true",
        help="with --batch: measure the base's micro-benchmarks although a gate on the same commit kept them",
    )
    parser.add_argument(
        "--operations-filter",
        help="comma-separated operations to count (a test of `tests/operations.rs`, or a prefix ending in *; default: all)",
    )
    parser.add_argument(
        "--frames-filter",
        help="comma-separated scenes of the frame gate to measure (a name, or a prefix ending in *: "
        "startup*,cards); default: every scene. For a narrow change; a full gate runs every scene",
    )
    parser.add_argument("--warmup", type=int, help="GATE_WARMUP of the frame gate (its default: 60)")
    parser.add_argument(
        "--surface",
        choices=["record", *SURFACES],
        help="what the window of the frame gate is drawn into. record (the default on a Mac with Skia): metal with every scene, metal-bands and "
        "metal-paced with the scenes that take the most, none with every scene and raster with two. metal (macOS: a Metal texture not on screen, drawn as "
        "the window of the platform is, on the render thread, each frame waiting until the device has drawn it, without a readback); metal-bands (every "
        "frame in 3 bands on threads of their own); metal-paced (at the pace of a display of 60 Hz: reports the late frames, judges nothing); none (a "
        "surface that draws nothing: what the framework does before the backend draws); raster (the default elsewhere: a framebuffer in memory; a GPU "
        "backend reads every frame back into it); vulkan (cross-platform: a VK_EXT_headless_surface Vulkan swapchain not on screen); or dawn (a Dawn / "
        "WebGPU texture not on screen with Skia Graphite Dawn)",
    )
    parser.add_argument("--scratch", help="the folder of the base worktree, the target folders and the logs (default: ../ferroui-gate-scratch)")
    parser.add_argument("--copy-gate", action="store_true", help="copy the candidate's frame gate into the base even when the base has one")
    parser.add_argument("--markdown", help="also write the table and over-time graphs as Markdown to this file, for the description of a pull request")
    parser.add_argument("--graph", help="also write a standalone multi-panel SVG over-time frame latency graph to this file")
    parser.add_argument("--verbose", action="store_true", help="echo the whole output of cargo and the benchmarks")
    parser.add_argument("--dry-run", action="store_true", help="print the plan and the commands, run nothing")
    options = parser.parse_args(given)

    def is_given(name: str) -> bool:
        return any(part == name or part.startswith(name + "=") for part in given)

    if options.release:
        if options.quick or options.batch:
            parser.error("--release, --quick and --batch are different gates")
        if not is_given("--profile") and not options.window_device:
            options.profile = "dist"
        if not is_given("--rounds"):
            options.rounds = CONFIRM_ROUNDS
    if options.quick:
        if not is_given("--rounds"):
            options.rounds = 2
        if options.frames is None:
            options.frames = 120
    if options.batch:
        if options.quick:
            parser.error("--batch and --quick are two different gates")
        if not is_given("--only"):
            options.only = "frames,framework"
        if not is_given("--rounds"):
            options.rounds = 3
        if options.frames is None:
            options.frames = 120
    if options.profile != "release" and options.window_device:
        parser.error("--profile applies to the desktop suites; a device build uses release")
    if options.rounds < 1:
        parser.error("--rounds must be at least 1")
    needed = options.rounds + CONFIRM_ROUNDS
    if options.max_rounds is None:
        options.max_rounds = needed if options.quick or options.batch else max(9, needed)
    if options.max_rounds < options.rounds:
        parser.error("--max-rounds must be at least --rounds")
    if options.max_rounds < needed:
        print(f"--max-rounds {options.max_rounds} is too few to tell a loss of time from the machine: {needed} are measured where a line is over its tolerance")
        options.max_rounds = needed
    return options


def main() -> int:
    options = arguments(sys.argv[1:])
    use_profile(options.profile)
    try:
        return gate(options)
    except GateError as error:
        print(f"gate: {error}", file=sys.stderr)
        return 2


def surface_description(surface: str) -> str:
    """What a surface of the frame gate is, for a report in Markdown."""
    return SURFACES[surface].description


def gate(options: argparse.Namespace) -> int:
    # The candidate is the source tree this script is in: a git checkout, or a copy of one (on a
    # machine that gets its sources copied; the base is then a copy as well, `--base-dir`).
    root = Path(__file__).resolve().parents[2]
    checkout = checkout_root(root) is not None
    if options.resume:
        global RESUME
        RESUME = Path(options.resume).resolve()
    scratch = Path(options.scratch).resolve() if options.scratch else (root.parent / "ferroui-gate-scratch")
    base_dir = Path(options.base_dir).resolve() if options.base_dir else None
    if base_dir is not None:
        if not (base_dir / "Cargo.toml").is_file():
            raise GateError(f"--base-dir: {base_dir} is not a source tree of the workspace")
        base_sha = tree_commit(base_dir) or base_dir.name
        base_ref = options.base or f"the tree {base_dir.name}"
    elif not checkout:
        raise GateError(f"{root} is not a git checkout: pass the source tree of the base with --base-dir")
    else:
        base_ref = options.base
        if base_ref is None:
            if not git(root, "rev-parse", "--verify", "-q", "origin/main", check=False):
                raise GateError("origin/main is unknown here: pass --base")
            base_ref = git(root, "merge-base", "HEAD", "origin/main")
        base_sha = git(root, "rev-parse", "--verify", f"{base_ref}^{{commit}}")
    if checkout:
        head_sha = git(root, "rev-parse", "HEAD")
        dirty = bool(git(root, "status", "--porcelain", "--untracked-files=no"))
    else:
        head_sha = tree_commit(root) or root.name
        dirty = False
    candidate_label = head_sha[:10] + (" with uncommitted changes" if dirty else "")
    if options.keep_first_counts and dirty:
        raise GateError("--keep-first-counts names the commit that was counted: commit the changes first")
    suites = ALL_SUITES if options.only == "all" else [suite.strip() for suite in options.only.split(",") if suite.strip()]
    unknown = [suite for suite in suites if suite not in SUITES]
    if unknown:
        raise GateError(f"unknown suites: {', '.join(unknown)} (known: {', '.join([*ALL_SUITES, *OPT_IN_SUITES])})")
    if "browser" in suites and not options.browser_site:
        raise GateError("the browser suite needs --browser-site: the gate does not build browser sites")
    window_scenes = [scene.strip() for scene in options.window_scenes.split(",") if scene.strip()]
    if any(scene.startswith(PDF_SCENE_PREFIX) for scene in window_scenes):
        if options.window_device:
            raise GateError("the PDF scenes run in a desktop window only, not with --window-device")
        if not any(os.environ.get(name) for name in ("FERROUI_PDFIUM_DIR", "FERROUI_PDFIUM_ARCHIVE", "FERROUI_PDFIUM_DOWNLOAD")):
            raise GateError("the PDF scenes need a PDFium: set FERROUI_PDFIUM_DIR (docs/pdf.md, section 6)")
        SUITES["window"]["build"] = [*SUITES["window"]["build"], "--features", PDF_FEATURE]
    if options.window_device and "window" not in suites:
        raise GateError("--window-device is the device of the window suite, which is not among the suites")
    if options.device_id and not options.window_device:
        raise GateError("--device-id names the device of --window-device")

    bench_env = {
        "FERROUI_BENCH_ITERATIONS": str(options.tdg_iterations),
        "FERROUI_BENCH_WARMUP": str(options.tdg_warmup),
        "FERROUI_BENCH_MIN_ITERATION_MS": str(options.tdg_min_iteration_ms),
    }
    env = {
        "gauntlet": {},
        "frames": {},
        "operations": {},
        "framework": {**bench_env, "FERROUI_BENCH_FILTER": options.framework_filter},
        "window": {},
        "browser": {},
        "capi": {CAPI_PROTOCOL: "1", **({"CALL_OVERHEAD_FILTER": options.capi_filter} if options.capi_filter else {})},
        "tdg": {
            "FERROUI_BENCH_ITERATIONS": str(options.tdg_iterations),
            "FERROUI_BENCH_WARMUP": str(options.tdg_warmup),
            "FERROUI_BENCH_MIN_ITERATION_MS": str(options.tdg_min_iteration_ms),
        },
    }
    if options.tdg_filter:
        env["tdg"]["FERROUI_BENCH_FILTER"] = options.tdg_filter
    surfaces = measured_surfaces(options.surface, {options.backend, options.base_backend or options.backend})
    for name in surfaces:
        if name in SURFACE_FEATURES:
            # A feature of the build as well: it is measured alone, and every command has it.
            env["frames"]["GATE_SURFACE"] = env["gauntlet"]["GATE_SURFACE"] = name
    for suite in ("gauntlet", "frames"):
        if options.frames is not None:
            env[suite]["GATE_FRAMES"] = str(options.frames)
        if options.warmup is not None:
            env[suite]["GATE_WARMUP"] = str(options.warmup)

    # The browser suite is measured only against a site of the base; its budget needs none.
    browser = "browser" in suites
    if browser and not options.browser_base_site:
        suites = [suite for suite in suites if suite != "browser"]
    timed = [suite for suite in suites if suite != "counters"]
    once = [suite for suite in timed if suite == "operations" or options.batch and suite in HARNESS_SUITES]
    repeated = [suite for suite in timed if suite not in once]
    what = [f"{options.rounds} rounds of {', '.join(repeated)}"] if repeated else []
    if once:
        what.append(f"1 round of {', '.join(once)} (its instructions decide)")
    if browser:
        what.insert(0, "the budget of the page switches in a browser")
    if "counters" in suites:
        what.insert(0, "the counter checks")
    print(f"base: {base_ref} ({base_sha[:10]}), candidate: {candidate_label}, {' and '.join(what)}")
    print(f"profile: {options.profile}; scratch: {scratch}; cargo: {' '.join(cargo_command())}")
    device = None
    if options.window_device and options.dry_run:
        device = Device(options.window_device, options.device_id, "arm64-v8a")
    elif options.window_device:
        device = find_device(options.window_device, options.device_id)
    if device is not None:
        print(f"the window suite runs on {device}")
    if base_sha == head_sha:
        print("note: the base is HEAD; the comparison shows the uncommitted changes, or the noise of the machine")

    # The counter checks come first and are taken out of the measured suites: they need no base
    # and no rounds.
    counters = "counters" in suites
    suites = [suite for suite in suites if suite != "counters"]
    logs = scratch / "logs" / datetime.datetime.now().strftime("%Y%m%d-%H%M%S")
    base_backend = options.base_backend or options.backend
    candidate = Side("candidate", root, scratch / "target-candidate", candidate_label + backend_label(options.backend), backend=options.backend)
    if base_backend != options.backend and [suite for suite in suites if suite not in ("frames", "gauntlet", "window")]:
        print("note: the backends apply to the frames, gauntlet and window suites; the other suites measure the same code on both sides")
    check_rows: list[Row] = []
    if counters and options.dry_run:
        for check in COUNTER_CHECKS:
            print(f"build: {' '.join(cargo_command() + counter_check_args(*check, True))}")
            print(f"run:   {' '.join(cargo_command() + counter_check_args(*check, False))}")
    elif counters:
        check_rows = run_counter_checks(candidate, logs, options.verbose)
    if browser and options.dry_run:
        print(f"run:   node {BROWSER_SCRIPT} {options.browser_site} --json (the budget of the page switches)")
    elif browser:
        check_rows += run_browser_budget(candidate, options.browser_site, logs, options.verbose)
    if check_rows and not suites:
        failures = [row for row in check_rows if row.regressed]
        print()
        print(text_table(check_rows))
        print()
        print(f"{len(check_rows)} checks, {len(failures)} failed" if failures else f"{len(check_rows)} checks, none failed")
        print(f"logs: {logs}")
        return 1 if failures else 0

    if options.dry_run:
        if any(b in BACKEND_FEATURES for b in (base_backend, options.backend)):
            def described(backend: str) -> str:
                feature = BACKEND_FEATURES.get(backend)
                return "skia" if feature is None else f"{backend} (--features {feature}, FERROUI_RENDERER={backend})"
            print(f"backends of the frames, gauntlet and window suites: base {described(base_backend)}, candidate {described(options.backend)}")
        for suite in suites:
            variables = " ".join(f"{name}={value}" for name, value in env[suite].items())
            if suite == "browser":
                print(f"run:   node {BROWSER_SCRIPT} <site> --json, on {options.browser_base_site} and {options.browser_site} in turn")
                continue
            if suite == "window" and device is not None:
                script = "scripts/android/apk.sh package --no-cargo" if device.kind == "android" else "scripts/ios/bundle.sh --no-build"
                print(f"build: {' '.join(cargo_command() + device_build_args(device))}, then {script} and the install on the device")
                print(f"run:   {DEVICE_APPLICATION}.<side> on the device with FRAMES_SCENE={','.join(window_scenes)}, {options.window_seconds:g} s each")
                continue
            print(f"build: {' '.join(cargo_command() + SUITES[suite]['build'])}")
            if suite == "capi":
                features = capi_features(root)
                print(f"features of the areas (candidate): {', '.join(features) if features else 'none'}")
                print(f"run:   {variables} {' '.join(cargo_command() + SUITES[suite]['run'])}"
                      + (f" --features {','.join(features)}" if features else ""))
                if capi_c_available():
                    print(f"build: make -C {CAPI_SAMPLE} bench-build CARGO_FLAGS=\"{CAPI_C_CARGO_FLAGS}\" PROFILE=release, CARGO_TARGET_DIR=<target>-capi-c")
                    print(f"run:   {variables} <target>-capi-c/capi/call_overhead")
                else:
                    print("note: no make or C compiler here (or Windows): the C twin is not measured")
                continue
            if suite == "window":
                print(f"run:   {FRAMES_BINARY} with FRAMES_SCENE={','.join(window_scenes)}, {options.window_seconds:g} s each")
            elif suite in SCENE_SUITES:
                for name, scenes in surfaces_of(suite, surfaces).items():
                    with_surface = " ".join([variables, *(f"{key}={value}" for key, value in SURFACES[name].env.items() if key not in env[suite])]).strip()
                    which = "each test" if scenes is None else f"each of {', '.join(scenes)} it has"
                    print(f"run:   {name}, {which} in a process of its own: {with_surface + ' ' if with_surface else ''}{' '.join(cargo_command() + SCENE_SUITES[suite])} <test> --exact {' '.join(TEST_ARGS)}")
            else:
                print(f"run:   {variables + ' ' if variables else ''}{' '.join(cargo_command() + SUITES[suite]['run'])}")
                if suite in HARNESS_SUITES:
                    print(f"run:   each class of the benchmarks in a process of its own, with {BENCH_CLASS}=<category::Class>")
        return 0

    # The browser suite runs the candidate's script on two sites that exist: no worktree of the base.
    built = [suite for suite in suites if SUITES[suite]["build"]]
    base_root, copied = root, []
    if built:
        base_root = base_dir if base_dir is not None else checkout_base(root, scratch, base_sha)
        copied = copy_benchmarks(root, base_root, suites, options.copy_gate, device)
    if copied:
        reason = "--copy-gate" if options.copy_gate else "the base has none or other ones"
        print(f"note: {reason}: the candidate's {', '.join(copied)} were copied into the base, so both sides run the same benchmark code")

    base = Side("base", base_root, scratch / "target-base", f"{base_ref} ({base_sha[:10]})" + backend_label(base_backend), backend=base_backend)

    # Both sides are built before anything is measured: a build does not run beside a measurement.
    capi_c = "capi" in suites and capi_c_available()
    if "capi" in suites and not capi_c:
        print("note: no make or C compiler here (or Windows): the C twin of the C ABI benchmark is not measured")
    for suite in built:
        for side in (base, candidate):
            if suite == "window" and device is not None:
                build_device(side, device, scratch, logs, options.verbose)
            elif suite == "capi":
                run_cargo(side, capi_args(side, SUITES[suite]["build"]), env[suite], logs / f"build-{suite}-{side.name}.log", options.verbose)
            else:
                run_cargo(side, SUITES[suite]["build"], env[suite], logs / f"build-{suite}-{side.name}.log", options.verbose)
            if suite == "capi" and capi_c:
                build_capi_c(side, logs / f"build-capi-c-{side.name}.log", options.verbose)
                if capi_csharp_available(side.root):
                    build_capi_csharp(side, logs / f"build-capi-csharp-{side.name}.log", options.verbose)

    # The runs of each scene suite, a side: a surface and a test.
    frames: dict[tuple[str, str], list[tuple[str, str]]] = {}
    filters = {"frames": options.frames_filter, "operations": options.operations_filter}
    for suite in SCENE_SUITES:
        for side in (base, candidate) if suite in suites else ():
            tests = filtered_scenes(frame_tests(side, env[suite], logs / f"list-{suite}-{side.name}.log", options.verbose, suite), filters.get(suite))
            frames[suite, side.name] = scene_runs(tests, surfaces_of(suite, surfaces))

    # The classes of the benchmarks of each harness suite, a side: each runs in a process of its
    # own, when the harness of both sides can run one class (else both run all in one process,
    # so that the two are measured the same way).
    classes: dict[tuple[str, str], list[str] | None] = {}
    for suite in suites:
        if suite not in HARNESS_SUITES:
            continue
        one_class = runs_one_class(base) and runs_one_class(candidate)
        if not one_class:
            print(f"note: the harness of a side cannot run one class ({BENCH_CLASS}): the {suite} benchmarks of both run in one process")
        for side in (base, candidate):
            classes[suite, side.name] = (
                benchmark_classes(side, suite, env[suite], logs / f"list-{suite}-{side.name}.log", options.verbose)
                if one_class
                else None
            )

    suite_of: dict[str, str] = {}
    # The surface and the test of the frame benchmarks each of their metrics came from.
    scene_of: dict[str, tuple[str, str]] = {}
    # What gates on the same base reuse: only the first round of its micro-benchmarks, and only of
    # a base that runs its own benchmark code.
    base_cache = None
    if options.batch and not options.no_base_cache and base_dir is None and not copied:
        base_cache = base_cache_folder(scratch, base, base_sha)

    def measure(round_index: int, measured: list[str], of: int, only: set[str] | None = None) -> None:
        """A round of the suites `measured`, or with `only` the scenes and the benchmark classes
        of those metrics."""
        # The side that goes first changes with the round: what a run leaves behind (the caches
        # of the system, the heat of the machine) is then not always the other side's start.
        sides = (base, candidate) if round_index % 2 == 0 else (candidate, base)
        for suite in measured:
            for side in sides:
                print(f"round {round_index + 1} of {of}: {suite}, {side.name}", flush=True)
                log = logs / f"{suite}-{side.name}-{round_index + 1}.log"
                if suite == "browser":
                    site = options.browser_base_site if side is base else options.browser_site
                    found, _ = run_browser(root, side.name, site, log, options.verbose)
                    record(side, found)
                    suite_of.update((metric.key, suite) for metric, _ in found)
                    continue
                if suite == "window":
                    if device is not None:
                        warm_device(side, device, window_scenes[0])
                    for scene in window_scenes:
                        scene_log = logs / f"window-{scene.replace('+', '-')}-{side.name}-{round_index + 1}.log"
                        if device is not None:
                            found = run_device_window(side, device, scene, options.window_seconds, scene_log, options.verbose)
                        else:
                            found = run_window(side, scene, options.window_seconds, scene_log, options.verbose)
                        record(side, found)
                        suite_of.update((metric.key, suite) for metric, _ in found)
                    continue
                if suite == "capi":
                    found = parse_capi(run_capi(side, env[suite], log, options.verbose, capi_c, capi_csharp_available(side.root)))
                    if not found and only is None:
                        raise GateError(f"[{side.name}] the capi run printed no CAPI line; the log is {log}")
                    record(side, found)
                    suite_of.update((metric.key, suite) for metric, _ in found)
                    continue
                if suite in SCENE_SUITES:
                    wanted = None if only is None else {scene_of[key] for key in only if suite_of.get(key) == suite and key in scene_of}
                    output = ""
                    for surface, test in frames[suite, side.name]:
                        if wanted is None or (surface, test) in wanted:
                            # A log for each surface: the name of the framebuffer's is what it was.
                            surface_log = log if surface == "raster" else log.with_name(f"{log.stem}-{surface}{log.suffix}")
                            ran = run_frames(side, [test], {**env[suite], **SURFACES[surface].env}, surface_log, options.verbose, suite)
                            check_surface(side, ran, SURFACES[surface])
                            scene_of.update((metric.key, (surface, test)) for metric, _ in parse_gate(ran))
                            output += ran
                elif suite in HARNESS_SUITES:
                    names = classes[suite, side.name]
                    if only is not None and names is not None:
                        wanted = {key.split(".", 1)[0] for key in only if suite_of.get(key) == suite}
                        names = [name for name in names if name in wanted]
                    shared = base_cache if side is base and round_index == 0 else None
                    output = run_benchmarks(side, suite, names, env[suite], log, options.verbose, shared)
                else:
                    output = run_cargo(side, SUITES[suite]["run"], env[suite], log, options.verbose, measuring=True)
                if suite in ("gauntlet", "frames", "operations"):
                    found = parse_gate(output)
                    if not found and only is None:
                        raise GateError(f"[{side.name}] the {suite} run printed no GATE line; the log is {log}")
                    record(side, found, parse_gate_instructions(output), parse_gate_timelines(output))
                    suite_of.update((metric.key, suite) for metric, _ in found)
                else:
                    found, failed, instructions = parse_tdg(output)
                    if not found and not failed and only is None:
                        raise GateError(f"[{side.name}] the {suite} run printed no result; the log is {log}")
                    record(side, found, instructions)
                    suite_of.update((metric.key, suite) for metric, _ in found)
                    side.failed |= failed

    build = counting_build(root, options.profile, options.backend, options.frames, options.warmup)
    judge = Judge(
        base, candidate, options.tolerance, suite_of, options.batch, measure, options.rounds, read_first_counts(root, build) if build else {}, options.release
    )

    # The instructions of a benchmark are the same from round to round: one that takes more of them after the
    # first round and in the rounds that confirm it takes more of them after the last. The gate says so then, and
    # not an hour later. The counts of a scene move with the frames that were drawn together: all rounds judge them.
    stopped_early: list[str] = []
    rounds = 0
    for round_index in range(options.rounds):
        this_round = [s for s in suites if round_index == 0 or s not in once]
        if this_round:
            measure(rounds, this_round, options.rounds)
        rounds += 1
        if round_index == 0 and options.rounds > 1 and not options.keep_going and not options.batch:

            if found := judge.more_work():
                rounds = judge.confirm(rounds, options.max_rounds, set(found))
                stopped_early = [key for key in judge.more_work() if key in found]
            if stopped_early:
                print(
                    f"more instructions in every round: {', '.join(stopped_early)}; "
                    "the other rounds would say the same and are not measured (--keep-going measures them)",
                    flush=True,
                )
                break
    if not stopped_early:
        rounds = judge.confirm(rounds, options.max_rounds)

    rows = [
        *check_rows,
        *judge.verdicts(),
        *pair_rows(base, candidate, options.tolerance),
    ]
    failures = [row for row in rows if row.regressed]
    not_measured = sum(row.verdict == NOT_MEASURED for row in failures)
    too_few = sum(row.verdict == TOO_FEW_ROUNDS for row in failures)
    slower_alone = sum(row.verdict == SLOWER_ALONE for row in rows)
    regressed = len(failures) - not_measured - too_few
    summary = f"{len(rows)} metrics, {regressed} regressed beyond their tolerance" if regressed else f"{len(rows)} metrics, none regressed beyond its tolerance"
    if not_measured:
        summary += f"; NOT MEASURED, which is no pass: {not_measured} (the rounds of a side lie further apart than main lies from itself: a quiet machine is needed)"
    if too_few:
        summary += f"; NOT MEASURED often enough, which is no pass: {too_few}"
    if slower_alone:
        summary += f"; WARNING, slower with the same instructions, not confirmed: {slower_alone}"
    if options.keep_first_counts and build:
        written = keep_first_counts(root, build, head_sha[:10], base, candidate)
        summary += f"; {len(written)} first counts written to {FIRST_COUNTS}"
    elif unknown := [key for key in new_counts(base, candidate) if key not in judge.kept]:
        summary += f"; held against nothing, since the base does not have them and no first count was kept (--keep-first-counts): {len(unknown)}"
    if stopped_early:
        summary += "; stopped early: the lines that take more instructions take them in every round"
    print()
    print(text_table(rows))
    overtime_text = text_timelines(base, candidate)
    if overtime_text:
        print()
        print(overtime_text)
    print()
    print(summary)
    print(f"logs: {logs}")

    if options.graph and (candidate.timelines or base.timelines):
        graph_path = Path(options.graph)
        write_svg_graph(graph_path, base, candidate)
        print(f"graph: {graph_path}")

    if options.markdown:
        machine = f"{platform.system()} {platform.machine()}, Python {platform.python_version()}"
        notes = []
        if options.profile != "release":
            notes.append(f"Built with the `{options.profile}` profile.")
        if options.batch:
            notes.append(
                "Batch gate: the frame scenes in 3 rounds, the micro-benchmarks in one round decided by their "
                "instructions (a line that takes more is measured again; a time of theirs alone fails nothing)."
            )
        if options.release:
            notes.append(
                f"Release gate: a micro-benchmark that took more than {RELEASE_TIME_TOLERANCE * 100:g} % longer in every round fails it, with the same instructions as well."
            )
        if device is not None:
            notes.append(f"The window suite ran on {device}.")
        if copied:
            notes.append(f"The candidate's {', '.join(f'`{folder}`' for folder in copied)} were copied into the base, so both sides run the same benchmark code.")
        if "capi" in suites:
            notes.append(
                "C ABI: `benches/call_overhead.rs` of `ferroui-capi` (the `bench` profile, without default features)"
                + (" and its C twin `samples/CApi/call_overhead.c` (release, with the tables of types)" if capi_c else "")
                + ": the median of 9 samples of an operation, per run; `pair/` rows are a generated function over the "
                "hand-written one of the same shape (docs/c-abi.md, section 13.5)."
            )
        overtime_md = markdown_timelines(base, candidate)
        lines = [
            "### Local performance gate",
            "",
            f"Base `{base_sha[:10]}` ({base_ref}), candidate `{candidate_label}`; {options.rounds} rounds"
            + (f" (up to {rounds} where a metric was over its tolerance)" if rounds > options.rounds else "")
            + ", the two sides alternately and each first in turn, "
            f"median of the rounds; tolerance {options.tolerance * 100:.0f} % times the factor of the metric "
            "(`scripts/perf/gate.py`). Frame gate: 1280 x 820 at a scaling of 2, render-thread mode, "
            + "; ".join(surface_description(name) + (f" ({', '.join(f'`{scene}`' for scene in scenes)})" if scenes else "") for name, scenes in surfaces.items())
            + f". Backends: base {base_backend}, candidate {options.backend}. "
            f"TreeDataGrid: median time of an operation, {options.tdg_iterations} iterations of at least "
            f"{options.tdg_min_iteration_ms} ms after {options.tdg_warmup} of warm-up"
            + (f", filter `{options.tdg_filter}`" if options.tdg_filter else "")
            + (
                ". Benchmarks: a process per class; Instructions is the change of the instructions an "
                f"operation retires (tolerance {INSTRUCTIONS_TOLERANCE * 100:g} %), and a time over its "
                f"tolerance with instructions within theirs is `{SLOWER_ALONE}`; of a scene it fails when {CONFIRM_ROUNDS} rounds confirm it"
                if any(row.instructions for row in rows)
                else ""
            )
            + f". Machine: {machine}.",
            "",
            *([*notes, ""] if notes else []),
            markdown_table(rows),
            "",
            *([overtime_md, ""] if overtime_md else []),
            summary + ".",
            "",
        ]
        path = Path(options.markdown)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("\n".join(lines), encoding="utf-8")
        print(f"markdown: {path}")

    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
