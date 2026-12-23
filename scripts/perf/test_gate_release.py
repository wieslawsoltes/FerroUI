#!/usr/bin/env python3
"""Unit tests of scripts/perf/gate.py: that a gate can fail on every loss it has seen. The rounds a loss needs to be told, the gate before a release,
the scenes the base does not have, and the micro-benchmarks that take longer with the same instructions."""

from __future__ import annotations

import contextlib
import io
import json
import re
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import gate

NOTES = Path(__file__).resolve().parents[2] / "docs" / "porting" / "desktop-performance.md"
M = 1_000_000


def line(ms: float, drift: float = 1.0, bench: str = "gauntlet/16", ui: int = 56 * M) -> str:
    """The line of a scene on the framebuffer."""
    return "GATE " + json.dumps({
        "bench": bench, "frames": 240, "rendered": 240, "wall_ms_per_frame": ms, "render_ms_per_frame": ms, "ui_ms_per_frame": 0.4,
        "ui_instructions_per_frame": ui, "render_instructions_per_frame": 373 * M, "wall_p50_ms": ms, "wall_p95_ms": ms,
        "early_mean_ms": ms, "late_mean_ms": ms * drift, "drift_ratio": drift, "spike_pct": 0.0, "timeline_ms": [[ms, ms]] * 4,
    })


def options_of(command: str) -> gate.argparse.Namespace:
    with contextlib.redirect_stdout(io.StringIO()):
        return gate.arguments(command.split())


def release_command() -> str:
    """The options of the gate before a release, as the notes give them."""
    row = re.search(r"^\| 3 \| a release \| `([^`]+)`", NOTES.read_text(encoding="utf-8"), re.MULTILINE)
    assert row is not None, "the notes name the command of the gate before a release first in its row"
    return row[1]


def judged(options: gate.argparse.Namespace, base: list[str], candidate: list[str], kept: dict[str, gate.FirstCount] | None = None) -> dict[str, gate.Row]:
    """The rows of a whole gate with these options, whose runs print these lines in turn."""
    sides = [gate.Side(name, Path("."), Path("."), name) for name in ("base", "candidate")]
    suite_of: dict[str, str] = {}

    def measure(index: int, *_: object) -> None:
        for side, lines in zip(sides, (base, candidate)):
            if lines:
                output = lines[index % len(lines)]
                found = gate.parse_gate(output)
                gate.record(side, found, gate.parse_gate_instructions(output), gate.parse_gate_timelines(output))
                suite_of.update((metric.key, "frames") for metric, _ in found)

    for index in range(options.rounds):
        measure(index)
    judge = gate.Judge(*sides, options.tolerance, suite_of, options.batch, measure, options.rounds, kept or {}, options.release)
    with contextlib.redirect_stdout(io.StringIO()):
        judge.confirm(options.rounds, options.max_rounds)
    return {row.key: row for row in judge.verdicts()}


QUIET = [line(32.4), line(32.5), line(32.3)]
SLOW = [line(64.8), line(65.0), line(64.6)]


class RoundsTests(unittest.TestCase):
    def test_the_gate_of_a_release_fails_on_twice_the_time(self) -> None:
        options = options_of(release_command())
        self.assertTrue(options.release)
        self.assertEqual(("dist", "all", gate.CONFIRM_ROUNDS), (options.profile, options.only, options.rounds))
        row = judged(options, QUIET, SLOW)["gauntlet/16 render_ms_per_frame"]
        self.assertEqual(("REGRESSED (time)", True), (row.verdict, row.regressed))
        self.assertFalse(judged(options, QUIET, QUIET)["gauntlet/16 render_ms_per_frame"].regressed)

    def test_every_gate_has_the_rounds_a_loss_of_time_needs(self) -> None:
        for command in ("", "--quick", "--batch", "--release", "--rounds 3 --max-rounds 4", "--rounds 1 --max-rounds 1", "--quick --max-rounds=3"):
            with self.subTest(command):
                options = options_of(command)
                self.assertGreaterEqual(options.max_rounds, options.rounds + gate.CONFIRM_ROUNDS)
                self.assertTrue(judged(options, QUIET, SLOW)["gauntlet/16 render_ms_per_frame"].regressed)

    def test_what_is_over_and_was_not_measured_often_enough_is_no_pass(self) -> None:
        options = options_of("")
        options.max_rounds = 4
        row = judged(options, QUIET, SLOW)["gauntlet/16 render_ms_per_frame"]
        self.assertEqual((gate.TOO_FEW_ROUNDS, True), (row.verdict, row.regressed))

    def test_options_with_an_equals_sign_are_given_as_well(self) -> None:
        self.assertEqual(("release", 6), (options_of("--release --profile=release").profile, options_of("--release --rounds=6").rounds))

    def test_a_device_build_keeps_its_profile_before_a_release(self) -> None:
        self.assertEqual("release", options_of("--release --only window --window-device ios").profile)


class ScenesOfTheCandidateTests(unittest.TestCase):
    KEY = "frames/new ui_instructions"

    def rows(self, ui: int, kept: dict[str, gate.FirstCount] | None = None) -> dict[str, gate.Row]:
        return judged(options_of(""), [], [line(8.0, bench="frames/new", ui=ui)], kept)

    def test_a_new_scene_that_slows_down_fails(self) -> None:
        row = judged(options_of(""), [], [line(8.0, 3.0, "frames/new")])["frames/new drift_ratio"]
        self.assertEqual(("REGRESSED (over-time drift)", True), (row.verdict, row.regressed))

    def test_a_new_scene_is_held_against_its_first_count(self) -> None:
        kept = {self.KEY: gate.FirstCount(10 * M, "abcdef1234")}
        self.assertEqual("ok", self.rows(10 * M, kept)[self.KEY].verdict)
        more = self.rows(11 * M, kept)[self.KEY]
        self.assertEqual(("REGRESSED (instructions)", True), (more.verdict, more.regressed))
        self.assertIn("abcdef1234", more.base)

    def test_without_a_first_count_it_is_new(self) -> None:
        row = self.rows(10 * M)[self.KEY]
        self.assertEqual(("new", False), (row.verdict, row.regressed))

    def test_a_scene_of_the_base_is_held_against_the_base(self) -> None:
        kept = {"gauntlet/16 ui_instructions": gate.FirstCount(1 * M, "abcdef1234")}
        self.assertEqual("ok", judged(options_of(""), QUIET, QUIET, kept)["gauntlet/16 ui_instructions"].verdict)

    def test_a_first_count_is_written_once(self) -> None:
        def side(name: str, *lines: str) -> gate.Side:
            of = gate.Side(name, Path("."), Path("."), name)
            for output in lines:
                gate.record(of, gate.parse_gate(output))
            return of

        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / gate.FIRST_COUNTS).parent.mkdir(parents=True)
            base = side("base", line(32.4))
            first, later = (side("candidate", line(32.4), line(8.0, bench="frames/new", ui=ui)) for ui in (10 * M, 20 * M))
            written = gate.keep_first_counts(root, "dist, here, rustc 1", "abcdef1234", base, first)
            self.assertIn(self.KEY, written)
            self.assertFalse([key for key in written if "ms_per_frame" in key or key.startswith("gauntlet/")])
            self.assertEqual([], gate.keep_first_counts(root, "dist, here, rustc 1", "1234abcdef", base, later))
            self.assertEqual(gate.FirstCount(10 * M, "abcdef1234"), gate.read_first_counts(root, "dist, here, rustc 1")[self.KEY])
            self.assertEqual({}, gate.read_first_counts(root, "dist, here, rustc 2"))


    def test_a_first_count_is_that_of_a_backend_and_of_a_number_of_frames(self) -> None:
        root = Path(__file__).resolve().parents[2]
        usual = gate.counting_build(root, "dist", "skia", None, None)
        if usual is None:
            self.skipTest("there is no compiler here")
        self.assertEqual(usual, gate.counting_build(root, "dist", "skia", gate.FRAMES, gate.WARM_UP))
        others = [("release", "skia", None, None), ("dist", "vello", None, None), ("dist", "skia", 120, None), ("dist", "skia", None, 0)]
        self.assertEqual(len(others) + 1, len({usual, *(gate.counting_build(root, *other) for other in others)}))


class OverTimeOnADeviceTests(unittest.TestCase):
    """The drift and the spikes of a scene that a device draws: what cannot be told of them is no pass."""

    @staticmethod
    def on_metal(spikes: float, **more: object) -> str:
        record = json.loads(line(8.0, bench="patchwork/17").removeprefix("GATE "))
        return "GATE " + json.dumps({**record, "surface": "metal", "pipelining": "off", "spike_pct": spikes, **more})

    def test_spikes_that_come_and_go_are_not_measured(self) -> None:
        for base in ([self.on_metal(0.0)], []):
            row = judged(options_of(""), base, [self.on_metal(spikes) for spikes in (9.0, 0.0, 9.0, 9.0, 9.0)])["[metal] patchwork/17 spike_pct"]
            self.assertEqual((gate.NOT_MEASURED, True), (row.verdict, row.regressed))

    def test_spikes_in_every_round_are_a_loss(self) -> None:
        row = judged(options_of(""), [self.on_metal(0.0)], [self.on_metal(9.0)])["[metal] patchwork/17 spike_pct"]
        self.assertEqual(("REGRESSED (frame spikes)", True), (row.verdict, row.regressed))

    def test_at_the_pace_of_a_display_the_late_frames_decide(self) -> None:
        def paced(late: int) -> str:
            return self.on_metal(9.0, paced=True, pipelining="adaptive", bands=2, late_frames=late, missed_refreshes=late)

        rows = judged(options_of(""), [paced(0)], [paced(0)])
        self.assertFalse([key for key in rows if key.endswith((" spike_pct", " drift_ratio"))])
        self.assertFalse([key for key, row in rows.items() if row.regressed])
        self.assertEqual({"REGRESSED (late frames)"}, {row.verdict for row in judged(options_of(""), [paced(0)], [paced(60)]).values() if row.regressed})


class MicroBenchmarkTests(unittest.TestCase):
    KEY = "a::B.c"

    def row(self, command: str, candidate: list[float], base: float = 1000.0) -> gate.Row:
        """The row of a benchmark that takes the same instructions on both sides, of so many nanoseconds in each round."""
        options = options_of(command)
        sides = [gate.Side(name, Path("."), Path("."), name) for name in ("base", "candidate")]

        def measure(index: int, *_: object) -> None:
            for side, ns in zip(sides, (base, candidate[index % len(candidate)])):
                gate.record(side, [(gate.tdg_metric(self.KEY, ns), ns)], {self.KEY: 4000.0})

        for index in range(options.rounds):
            measure(index)
        judge = gate.Judge(*sides, options.tolerance, {self.KEY: "framework"}, options.batch, measure, options.rounds, {}, options.release)
        with contextlib.redirect_stdout(io.StringIO()):
            judge.confirm(options.rounds, options.max_rounds)
        return {row.key: row for row in judge.verdicts()}[self.KEY]

    def test_more_time_for_the_same_instructions_is_a_warning(self) -> None:
        for command in ("", "--batch", "--quick"):
            row = self.row(command, [5000.0])
            self.assertEqual((gate.SLOWER_ALONE, False), (row.verdict, row.regressed))

    def test_before_a_release_it_fails_when_every_round_has_it(self) -> None:
        for command in ("--release", "--release --rounds 3"):
            row = self.row(command, [1120.0, 1150.0, 1130.0])
            self.assertEqual(("REGRESSED (time)", True), (row.verdict, row.regressed))

    def test_one_round_without_it_leaves_the_warning(self) -> None:
        row = self.row("--release", [1300.0, 1300.0, 1090.0, 1300.0, 1300.0])
        self.assertEqual((gate.SLOWER_ALONE, False), (row.verdict, row.regressed))

    def test_a_few_nanoseconds_are_no_loss(self) -> None:
        self.assertFalse(self.row("--release", [11.5], base=10.0).regressed)


if __name__ == "__main__":
    unittest.main()
