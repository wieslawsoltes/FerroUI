#!/usr/bin/env python3
"""Unit tests for over-time frame gating, counts of work, parsing, and graph rendering in scripts/perf/gate.py."""

from __future__ import annotations

import contextlib
import importlib.util
import io
import json
import tempfile
import unittest
from pathlib import Path

GATE_PATH = Path(__file__).resolve().parent / "gate.py"
SPEC = importlib.util.spec_from_file_location("perf_gate", GATE_PATH)
assert SPEC is not None and SPEC.loader is not None
gate = importlib.util.module_from_spec(SPEC)
import sys
sys.modules["perf_gate"] = gate
SPEC.loader.exec_module(gate)


def sample_gate_line(
    bench: str,
    *,
    wall_ms: float = 5.0,
    p50: float = 4.8,
    p95: float = 6.0,
    p99: float = 7.0,
    wall_max: float = 8.0,
    worst_window: float = 5.8,
    early: float = 4.8,
    late: float = 5.0,
    spike_count: int = 0,
    spike_pct: float = 0.0,
    buckets: list[list[float]] | None = None,
) -> str:
    if buckets is None:
        buckets = [[early + (late - early) * i / 23.0, wall_max] for i in range(24)]
    payload = {
        "bench": bench,
        "frames": 240,
        "warmup": 60,
        "ui_ms_per_frame": wall_ms * 0.4,
        "render_ms_per_frame": wall_ms * 0.6,
        "wall_ms_per_frame": wall_ms,
        "wall_p50_ms": p50,
        "wall_p95_ms": p95,
        "wall_p99_ms": p99,
        "wall_max_ms": wall_max,
        "worst_window_ms": worst_window,
        "early_mean_ms": early,
        "late_mean_ms": late,
        "drift_ratio": late / early if early > 0 else 1.0,
        "spike_count": spike_count,
        "spike_pct": spike_pct,
        "timeline_ms": buckets,
        "rendered": 240,
    }
    return "GATE " + json.dumps(payload)


class OverTimeGateTests(unittest.TestCase):
    def test_parse_gate_and_timelines_extracts_tail_and_buckets(self) -> None:
        output = sample_gate_line("patchwork/17", wall_ms=6.0, p95=9.5, p99=12.0, worst_window=8.4)
        metrics = dict((m.key, v) for m, v in gate.parse_gate(output))
        self.assertAlmostEqual(metrics["patchwork/17 wall_ms_per_frame"], 6.0)
        self.assertAlmostEqual(metrics["patchwork/17 wall_p95_ms"], 9.5)
        self.assertAlmostEqual(metrics["patchwork/17 wall_p99_ms"], 12.0)
        self.assertAlmostEqual(metrics["patchwork/17 worst_window_ms"], 8.4)

        timelines = gate.parse_gate_timelines(output)
        self.assertIn("patchwork/17", timelines)
        tl = timelines["patchwork/17"]
        self.assertEqual(len(tl.buckets), 24)
        self.assertAlmostEqual(tl.wall_p95_ms, 9.5)
        self.assertAlmostEqual(tl.worst_window_ms, 8.4)

    def test_overtime_rows_catches_progressive_drift_and_spikes(self) -> None:
        base = gate.Side("base", Path("."), Path("."), "base")
        cand = gate.Side("candidate", Path("."), Path("."), "cand")

        base_out = sample_gate_line("patchwork/17", early=5.0, late=5.1, spike_count=1, spike_pct=0.4)
        cand_out = sample_gate_line(
            "patchwork/17",
            wall_ms=6.5,
            p50=5.2,
            p95=14.0,
            p99=22.0,
            wall_max=28.0,
            worst_window=12.5,
            early=5.0,
            late=7.8,
            spike_count=18,
            spike_pct=7.5,
        )
        gate.record(base, gate.parse_gate(base_out), None, gate.parse_gate_timelines(base_out))
        gate.record(cand, gate.parse_gate(cand_out), None, gate.parse_gate_timelines(cand_out))

        rows = {r.key: r for r in gate.overtime_rows(base, cand, 0.05)}
        self.assertTrue(rows["patchwork/17 drift_ratio"].regressed)
        self.assertEqual(rows["patchwork/17 drift_ratio"].verdict, "REGRESSED (over-time drift)")
        self.assertTrue(rows["patchwork/17 spike_pct"].regressed)
        self.assertEqual(rows["patchwork/17 spike_pct"].verdict, "REGRESSED (frame spikes)")

    def test_overtime_rows_passes_stable_frames_and_matches_base_over_limit(self) -> None:
        base = gate.Side("base", Path("."), Path("."), "base")
        cand = gate.Side("candidate", Path("."), Path("."), "cand")

        # Stable scene passes cleanly.
        stable = sample_gate_line("wall/20", early=1.5, late=1.6, spike_count=0, spike_pct=0.0)
        gate.record(base, gate.parse_gate(stable), None, gate.parse_gate_timelines(stable))
        gate.record(cand, gate.parse_gate(stable), None, gate.parse_gate_timelines(stable))

        # Scene where base already drifted 1.4x and candidate did not worsen.
        base_drift = sample_gate_line("patchwork/17", early=4.0, late=5.6, spike_count=12, spike_pct=5.0)
        cand_drift = sample_gate_line("patchwork/17", early=4.0, late=5.5, spike_count=11, spike_pct=4.6)
        gate.record(base, gate.parse_gate(base_drift), None, gate.parse_gate_timelines(base_drift))
        gate.record(cand, gate.parse_gate(cand_drift), None, gate.parse_gate_timelines(cand_drift))

        rows = {r.key: r for r in gate.overtime_rows(base, cand, 0.05)}
        self.assertFalse(rows["wall/20 drift_ratio"].regressed)
        self.assertFalse(rows["wall/20 spike_pct"].regressed)
        self.assertFalse(rows["patchwork/17 drift_ratio"].regressed)
        self.assertEqual(rows["patchwork/17 drift_ratio"].verdict, "over its limit (as the base)")
        self.assertFalse(rows["patchwork/17 spike_pct"].regressed)
        self.assertEqual(rows["patchwork/17 spike_pct"].verdict, "over its limit (as the base)")

    def test_graph_outputs_text_markdown_and_svg(self) -> None:
        base = gate.Side("base", Path("."), Path("."), "base")
        cand = gate.Side("candidate", Path("."), Path("."), "cand")
        out_b = sample_gate_line("patchwork/17", early=5.0, late=7.0, p95=10.0)
        out_c = sample_gate_line("patchwork/17", early=4.5, late=4.6, p95=5.2)
        gate.record(base, gate.parse_gate(out_b), None, gate.parse_gate_timelines(out_b))
        gate.record(cand, gate.parse_gate(out_c), None, gate.parse_gate_timelines(out_c))

        txt = gate.text_timelines(base, cand)
        self.assertIn("patchwork/17", txt)
        self.assertIn("drift=", txt)

        md = gate.markdown_timelines(base, cand)
        self.assertIn("```mermaid", md)
        self.assertIn("xychart-beta", md)
        self.assertIn("patchwork/17", md)

        with tempfile.TemporaryDirectory() as tmp:
            svg_path = Path(tmp) / "overtime.svg"
            gate.write_svg_graph(svg_path, base, cand)
            svg = svg_path.read_text(encoding="utf-8")
            self.assertIn("<svg ", svg)
            self.assertIn("patchwork/17", svg)
            self.assertIn("<polyline ", svg)

    def test_vulkan_surface_description_and_device_wait_parsing(self) -> None:
        self.assertIn("VK_EXT_headless_surface", gate.surface_description("vulkan"))
        self.assertIn("Metal surface", gate.surface_description("metal"))
        self.assertIn("raster framebuffer", gate.surface_description("raster"))

        payload = {
            "bench": "gauntlet/16",
            "frames": 240,
            "warmup": 60,
            "ui_ms_per_frame": 3.0,
            "render_ms_per_frame": 4.2,
            "wall_ms_per_frame": 5.0,
            "device_wait_ms_per_frame": 1.15,
            "rendered": 240,
        }
        metrics = dict((m.key, v) for m, v in gate.parse_gate("GATE " + json.dumps(payload)))
        self.assertAlmostEqual(metrics["gauntlet/16 device_wait_ms_per_frame"], 1.15)
        self.assertAlmostEqual(metrics["gauntlet/16 render_ms_per_frame"], 4.2)


class PicturesTests(unittest.TestCase):
    """The times of the gate are those of a frame that was drawn: a scene that draws frames in which nothing changed has a line of its own."""

    @staticmethod
    def side(name: str, bench: str, rendered: int, **fields: object) -> gate.Side:
        side = gate.Side(name, Path("."), Path("."), name)
        line = {"bench": bench, "frames": 240, "rendered": rendered, "ui_ms_per_frame": 0.01 * rendered / 12, **fields}
        gate.record(side, gate.parse_gate("GATE " + json.dumps(line)))
        return side

    def rows(self, base: gate.Side, candidate: gate.Side) -> dict[str, gate.Row]:
        return {row.key: row for row in gate.compare(base, candidate, 0.05)}

    def test_more_pictures_of_the_same_scene_are_a_regression(self) -> None:
        rows = self.rows(self.side("base", "frames/width", 12), self.side("candidate", "frames/width", 240))
        self.assertFalse(rows["frames/width ui_ms_per_frame"].regressed)
        self.assertEqual(("5", "100"), (rows["frames/width pictures"].base, rows["frames/width pictures"].candidate))
        self.assertTrue(rows["frames/width pictures"].regressed)

    def test_a_frame_more_or_less_is_none(self) -> None:
        rows = self.rows(self.side("base", "frames/deep", 239), self.side("candidate", "frames/deep", 241))
        self.assertFalse(rows["frames/deep pictures"].regressed)

    def test_a_scene_in_which_every_frame_differs_counts_those_left_out(self) -> None:
        # The candidate draws every frame, the base left thirty out: no picture too many.
        fast = self.side("candidate", "frames/cards", 240, every_frame=True)
        slow = self.side("base", "frames/cards", 210, every_frame=True)
        self.assertEqual("less work", self.rows(slow, fast)["frames/cards missed pictures"].verdict)
        self.assertTrue(self.rows(fast, slow)["frames/cards missed pictures"].regressed)

    def test_a_base_that_does_not_say_so_has_no_such_line(self) -> None:
        rows = self.rows(self.side("base", "frames/cards", 210), self.side("candidate", "frames/cards", 240, every_frame=True))
        self.assertNotIn("frames/cards pictures", rows)
        self.assertFalse(rows["frames/cards missed pictures"].regressed)


class CountTests(unittest.TestCase):
    """What a thread retires is judged by itself: the time of a frame and the instructions of the process say nothing of a few microseconds."""

    @staticmethod
    def side(name: str, *rounds: dict[str, object]) -> gate.Side:
        side = gate.Side(name, Path("."), Path("."), name)
        for fields in rounds:
            line = {"bench": "frames/wall", "frames": 240, "rendered": 240, "ui_ms_per_frame": 0.0136, "instructions_per_frame": 22_000_000, **fields}
            output = "GATE " + json.dumps(line)
            gate.record(side, gate.parse_gate(output), gate.parse_gate_instructions(output))
        return side

    @staticmethod
    def rows(base: gate.Side, candidate: gate.Side) -> dict[str, gate.Row]:
        return {row.key: row for row in gate.Judge(base, candidate, 0.05, {}, False, lambda *_: None).rows()}

    def ui(self, *counts: int) -> list[dict[str, object]]:
        return [{"ui_instructions_per_frame": count} for count in counts]

    def test_five_microseconds_of_the_ui_thread_are_a_regression(self) -> None:
        base = self.side("base", {"ui_instructions_per_frame": 41_000, "render_instructions_per_frame": 21_900_000})
        worse = self.side("candidate", {"ui_instructions_per_frame": 61_000, "render_instructions_per_frame": 21_880_000, "ui_ms_per_frame": 0.0188})
        rows = self.rows(base, worse)
        self.assertFalse(rows["frames/wall ui_ms_per_frame"].regressed, "the floor of the times hides them")
        self.assertEqual("REGRESSED (instructions)", rows["frames/wall ui_instructions"].verdict)
        self.assertFalse(rows["frames/wall render_instructions"].regressed)

    def test_a_faster_frame_with_more_instructions_is_one_as_well(self) -> None:
        rows = self.rows(self.side("base", *self.ui(400_000)), self.side("candidate", {"ui_instructions_per_frame": 410_000, "ui_ms_per_frame": 0.001}))
        self.assertTrue(rows["frames/wall ui_instructions"].regressed)

    def test_the_floor_and_the_share(self) -> None:
        rows = self.rows(self.side("base", *self.ui(10_000)), self.side("candidate", *self.ui(11_900)))
        self.assertEqual("ok", rows["frames/wall ui_instructions"].verdict)
        rows = self.rows(self.side("base", *self.ui(1_000_000)), self.side("candidate", *self.ui(1_009_000)))
        self.assertEqual("ok", rows["frames/wall ui_instructions"].verdict)

    def test_the_rounds_have_to_lie_apart(self) -> None:
        rows = self.rows(self.side("base", *self.ui(100_000, 101_000, 130_000)), self.side("candidate", *self.ui(110_000, 112_000, 111_000)))
        self.assertEqual("within the spread of its rounds", rows["frames/wall ui_instructions"].verdict)
        self.assertFalse(rows["frames/wall ui_instructions"].regressed)

    def test_the_render_thread_is_judged_by_the_frames_of_the_clock(self) -> None:
        # Twice the frames drawn, each for the same count.
        rows = self.rows(
            self.side("base", {"rendered": 120, "render_instructions_per_frame": 500_000}),
            self.side("candidate", {"rendered": 240, "render_instructions_per_frame": 1_000_000}),
        )
        self.assertTrue(rows["frames/wall render_instructions"].regressed)
        # Where every frame is another picture, those that were left out are no work saved.
        rows = self.rows(
            self.side("base", {"rendered": 210, "render_instructions_per_frame": 875_000, "every_frame": True}),
            self.side("candidate", {"rendered": 240, "render_instructions_per_frame": 1_000_000, "every_frame": True}),
        )
        self.assertFalse(rows["frames/wall render_instructions"].regressed)

    def test_a_time_alone_is_a_remark_until_it_is_confirmed(self) -> None:
        rows = self.rows(self.side("base", {"ui_ms_per_frame": 1.0}), self.side("candidate", {"ui_ms_per_frame": 1.2, "wall_p99_ms": 9.0}))
        self.assertEqual("slower (time alone)", rows["frames/wall ui_ms_per_frame"].verdict)
        self.assertFalse(rows["frames/wall ui_ms_per_frame"].regressed)
        self.assertTrue(rows["frames/wall ui_ms_per_frame"].is_over, "one round says nothing, and more are asked for")
        times = lambda name, *rounds: self.side(name, *({"ui_ms_per_frame": time} for time in rounds))
        rows = self.rows(times("base", 1.0, 1.02, 0.99, 1.0, 1.01), times("candidate", 1.2, 1.21, 1.19, 1.2, 1.22))
        self.assertEqual("REGRESSED (time)", rows["frames/wall ui_ms_per_frame"].verdict)
        # Ten per cent and less are a remark, however steady.
        rows = self.rows(times("base", *[1.0] * 5), times("candidate", *[1.09] * 5))
        self.assertEqual("slower (time alone)", rows["frames/wall ui_ms_per_frame"].verdict)
        self.assertFalse(rows["frames/wall ui_ms_per_frame"].is_over)
        # Where nothing is counted the time is all there is.
        uncounted = lambda name, time: self.side(name, {"ui_ms_per_frame": time, "instructions_per_frame": None})
        rows = self.rows(uncounted("base", 1.0), uncounted("candidate", 1.2))
        self.assertEqual("REGRESSED", rows["frames/wall ui_ms_per_frame"].verdict)

    @staticmethod
    def operation(name: str, size: int, follows: str, ui: int, **fields: object) -> dict[str, object]:
        bench = f"operations/{name}[{size}]"
        return {"bench": bench, "operation": name, "size": size, "follows": follows, "ui_instructions_per_frame": ui, **fields}

    def test_a_change_costs_the_same_in_every_size(self) -> None:
        def side(name: str, large: int) -> gate.Side:
            return self.side(name, self.operation("a text", 1_000, "change", 40_000), self.operation("a text", 100_000, "change", large))

        rows = self.rows(side("base", 41_000), side("candidate", 90_000))
        self.assertEqual("REGRESSED (follows the size)", rows["follows/a text[1000..100000] ui_instructions"].verdict)
        rows = self.rows(side("base", 90_000), side("candidate", 91_000))
        self.assertEqual("over its limit (as the base)", rows["follows/a text[1000..100000] ui_instructions"].verdict)
        rows = self.rows(side("base", 41_000), side("candidate", 41_000))
        self.assertEqual("ok", rows["follows/a text[1000..100000] ui_instructions"].verdict)

    def test_what_follows_the_size_follows_it_once(self) -> None:
        def side(name: str, large: int) -> gate.Side:
            return self.side(name, self.operation("a theme", 20, "size", 1_000_000), self.operation("a theme", 80, "size", large))

        rows = self.rows(side("base", 4_000_000), side("candidate", 9_000_000))
        self.assertTrue(rows["follows/a theme[20..80] ui_instructions"].regressed)
        rows = self.rows(side("base", 4_000_000), side("candidate", 4_300_000))
        self.assertFalse(rows["follows/a theme[20..80] ui_instructions"].regressed)

    def test_memory_that_grows_and_memory_that_is_left(self) -> None:
        def side(name: str, growth: int, left: int) -> gate.Side:
            return self.side(name, self.operation("a content", 1_000, "size", 1_000_000, growth_bytes_per_frame=growth, left_bytes=left))

        rows = self.rows(side("base", -200, 10_000), side("candidate", 5_000, 2_000_000))
        self.assertEqual("REGRESSED (memory)", rows["operations/a content[1000] growth_bytes_per_frame"].verdict)
        self.assertEqual("REGRESSED (memory)", rows["operations/a content[1000] left_bytes"].verdict)
        rows = self.rows(side("base", -200, 10_000), side("candidate", 300, 60_000))
        self.assertFalse(any(row.regressed for row in rows.values()))

    def test_memory_that_still_grows_in_the_second_half(self) -> None:
        """Both add 20 MB: the one fills its caches and levels off, the other adds as much in every frame."""
        filled = [100.0, 112.0, 118.0, 119.5, 119.6, 119.7, 119.8, 119.9, 120.0]
        endless = [100.0 + 2.5 * step for step in range(9)]
        side = lambda name, timeline: self.side(name, *[{"footprint_growth_mb": 20.0, "footprint_timeline_mb": timeline}] * 3)
        rows = self.rows(side("base", filled), side("candidate", endless))
        self.assertTrue(rows["frames/wall late_growth_mb"].regressed)
        self.assertFalse(rows["frames/wall footprint_growth_mb"].regressed)
        rows = self.rows(side("base", filled), side("candidate", filled))
        self.assertFalse(any(row.regressed for row in rows.values()))
        self.assertEqual({}, gate.late_growth({"footprint_growth_mb": 20.0}))


def of_a_scene(bench: str, **rounds: list[object]) -> list[str]:
    """The lines of a scene, one a round, from the values of each field in each round."""
    count = len(next(iter(rounds.values())))
    return [
        "GATE " + json.dumps({"bench": bench, "frames": 240, "rendered": 240, **{name: values[round_index] for name, values in rounds.items()}})
        for round_index in range(count)
    ]


def growing(*late: float) -> list[object]:
    """Timelines of the memory whose second half adds `late`."""
    return [[100.0, 105.0, 110.0, 110.0 + more / 2, 110.0 + more] for more in late]


class RecordedTests(unittest.TestCase):
    """Rounds that were measured: what this branch lost against main has to be reported, main against main must not be."""

    # A round of a side: what main says of itself, and what the branch said, of runs on a quiet and on a busy machine.
    MAIN_GROWTH = [21.2, 19.9, 24.1, 21.2, 24.4, 22.1, 21.3, 47.3, 21.9, 22.5, 23.8, 22.7, 24.3, 23.1, 50.1, 21.7]
    MAIN_LATE = [4.4, 2.2, 5.8, 4.2, 6.0, 4.3, 4.2, 24.3, 3.8, 5.7, 4.1, 4.2, 5.8, 4.3, 4.3, 4.1]
    BRANCH_GROWTH = [46.7, 41.9, 46.9, 44.4, 41.0, 41.4, 41.3, 43.0, 40.1, 44.6, 42.6, 42.3, 42.4, 45.6, 50.9, 51.3]
    BRANCH_LATE = [14.0, 15.6, 18.4, 18.1, 14.5, 14.3, 14.5, 15.8, 16.6, 14.3, 17.7, 14.4, 14.1, 17.4, 14.9, 18.7]

    @staticmethod
    def judge(base: list[str], candidate: list[str], first: int = 3) -> tuple[gate.Judge, int]:
        """The sides after `first` of their rounds, and as many more as the gate asks for."""
        sides = [gate.Side(name, Path("."), Path("."), name) for name in ("base", "candidate")]
        suite_of: dict[str, str] = {}

        def measure(index: int, *_: object) -> None:
            for side, lines in zip(sides, (base, candidate)):
                line = lines[index % len(lines)]
                found = gate.parse_gate(line)
                gate.record(side, found, gate.parse_gate_instructions(line), gate.parse_gate_timelines(line))
                suite_of.update((metric.key, "frames") for metric, _ in found)

        for index in range(first):
            measure(index)
        judge = gate.Judge(*sides, 0.05, suite_of, False, measure)
        with contextlib.redirect_stdout(io.StringIO()):
            return judge, judge.confirm(first, 9)

    def reported(self, base: list[str], candidate: list[str]) -> set[str]:
        judge, _ = self.judge(base, candidate)
        return {row.key for row in judge.rows() if row.regressed}

    def test_the_memory_that_the_frames_of_patchwork_leave(self) -> None:
        main = of_a_scene("patchwork/17", footprint_growth_mb=self.MAIN_GROWTH, footprint_timeline_mb=growing(*self.MAIN_LATE))
        branch = of_a_scene("patchwork/17", footprint_growth_mb=self.BRANCH_GROWTH, footprint_timeline_mb=growing(*self.BRANCH_LATE))
        both = {"patchwork/17 footprint_growth_mb", "patchwork/17 late_growth_mb"}
        for turn in range(len(main)):
            # One round in which the system took memory back does not hide the loss, whichever it is.
            self.assertEqual(both, self.reported(main[turn:] + main[:turn], branch), turn)
            self.assertEqual(set(), self.reported(main[turn:] + main[:turn], main[8:] + main[:8]), turn)

    def test_the_memory_that_the_frames_of_the_gauntlet_leave(self) -> None:
        main = of_a_scene("gauntlet/16", footprint_growth_mb=[4.1, 4.1, 4.3, 3.8, 4.4], footprint_timeline_mb=growing(1.6, 1.5, 1.8, 1.5, 1.7))
        branch = of_a_scene("gauntlet/16", footprint_growth_mb=[9.3, 9.4, 9.8, 12.4, 9.7], footprint_timeline_mb=growing(3.8, 3.7, 3.9, 6.2, 3.6))
        self.assertEqual({"gauntlet/16 footprint_growth_mb", "gauntlet/16 late_growth_mb"}, self.reported(main, branch))
        self.assertEqual(set(), self.reported(main, main[2:] + main[:2]))

    def test_the_memory_after_the_frames_of_the_gauntlet(self) -> None:
        main = of_a_scene("gauntlet/16", frames_mb=[190.4, 190.5, 189.6, 190.5, 189.8, 190.2, 189.9, 190.6, 190.5])
        branch = of_a_scene("gauntlet/16", frames_mb=[197.9, 197.2, 197.4, 197.3, 199.6, 197.3, 197.3, 197.2, 197.3])
        self.assertEqual({"gauntlet/16 frames_mb"}, self.reported(main, branch))
        # A scene of main whose memory has two sizes.
        two = [84.8, 85.0, 88.1, 88.2, 84.4, 85.0, 84.5, 87.1, 87.7]
        for turn in range(len(two)):
            self.assertEqual(set(), self.reported(of_a_scene("frames/paragraph", frames_mb=two), of_a_scene("frames/paragraph", frames_mb=two[turn:] + two[:turn])), turn)
        small, large = [84.4, 85.0, 84.5, 84.8, 85.0], [88.1, 88.2, 87.1, 87.7, 85.0]
        self.assertEqual(set(), self.reported(of_a_scene("frames/paragraph", frames_mb=small), of_a_scene("frames/paragraph", frames_mb=large)))

    # What a frame of main took on a busy and on a quiet machine, round after round.
    RENDER_MS = [32.932, 33.181, 34.603, 37.316, 32.554, 32.423, 64.919, 33.859, 34.137, 34.302, 33.009, 32.279, 32.292, 32.405, 32.51, 32.733]
    UI_MS = [0.367, 0.384, 0.416, 0.378, 0.382, 0.37, 0.387, 0.406, 0.385, 0.504, 0.383, 0.389, 0.362, 0.358, 0.363, 0.37]
    DRIFT = [1.026, 0.992, 1.249, 1.054, 1.0, 1.068, 1.007, 1.01, 1.083, 0.494, 1.026, 1.001, 1.069, 1.041, 1.038, 1.068]

    @staticmethod
    def timed(ui: list[float], render: list[float], held: float = 0.0, drift: list[float] | None = None) -> list[str]:
        """The rounds of a scene whose instructions are the same in each of them, with `held` milliseconds a frame in which the render thread
        waits: for a lock that another thread holds, or for a device."""
        count = len(ui)
        timeline: dict[str, list[object]] = {} if drift is None else {
            "wall_p50_ms": [8.0] * count, "wall_p95_ms": [9.0] * count, "early_mean_ms": [8.0] * count, "late_mean_ms": [8.0 * ratio for ratio in drift],
            "drift_ratio": list(drift), "timeline_ms": [[[8.0, 9.0]] * 4] * count,
        }
        return of_a_scene(
            "gauntlet/16", ui_ms_per_frame=ui, render_ms_per_frame=[time + held for time in render], wall_ms_per_frame=[time + held for time in render],
            ui_instructions_per_frame=[56_400_000] * count, render_instructions_per_frame=[373_500_000] * count, **timeline,
        )

    def test_a_lock_that_is_held_on_the_render_thread(self) -> None:
        both = {"gauntlet/16 render_ms_per_frame", "gauntlet/16 wall_ms_per_frame"}
        quiet = self.timed(self.UI_MS[11:], self.RENDER_MS[11:])
        judge, rounds = self.judge(quiet, self.timed(self.UI_MS[11:], self.RENDER_MS[11:], held=5.0))
        rows = {row.key: row for row in judge.rows()}
        self.assertEqual(gate.CONFIRM_ROUNDS, rounds)
        self.assertEqual(both, {key for key, row in rows.items() if row.regressed})
        self.assertEqual({"REGRESSED (time)"}, {rows[key].verdict for key in both})
        self.assertFalse(any(row.regressed for key, row in rows.items() if "instructions" in key))
        # On a busy machine, whose rounds lie further apart, a wait has to be longer to be told from it.
        busy = self.timed(self.UI_MS[:5], self.RENDER_MS[:5])
        self.assertEqual(set(), self.reported(busy, self.timed(self.UI_MS[:5], self.RENDER_MS[:5], held=4.0)))
        self.assertEqual(both, self.reported(busy, self.timed(self.UI_MS[:5], self.RENDER_MS[:5], held=8.0)))

    def test_the_times_of_main_against_itself(self) -> None:
        main = self.timed(self.UI_MS, self.RENDER_MS, drift=self.DRIFT)
        self.assertIn("gauntlet/16 drift_ratio", {row.key for row in self.judge(main, main)[0].rows()})
        for turn in range(1, len(main)):
            self.assertEqual(set(), self.reported(main, main[turn:] + main[:turn]), turn)

    def test_a_scene_that_becomes_slower_while_it_runs(self) -> None:
        steady = self.timed(self.UI_MS[11:], self.RENDER_MS[11:], drift=self.DRIFT[11:])
        slower = self.timed(self.UI_MS[11:], self.RENDER_MS[11:], drift=[1.5, 1.52, 1.48, 1.51, 1.55])
        self.assertEqual({"gauntlet/16 drift_ratio"}, self.reported(steady, slower))
        # One round of it is a round, and not the scene.
        self.assertEqual(set(), self.reported(steady, self.timed(self.UI_MS[11:], self.RENDER_MS[11:], drift=[1.5, 1.04, 1.03, 1.04, 1.06])))

    def test_the_pointer_over_a_wall(self) -> None:
        def wall(bench: str, still: int, moved: int) -> list[str]:
            return of_a_scene(bench, ui_instructions_per_frame=[still]) + of_a_scene(bench + "+pointer", ui_instructions_per_frame=[moved])

        def reported(bench: str, main: tuple[int, int], branch: tuple[int, int]) -> set[str]:
            join = lambda counts: ["\n".join(wall(bench, *counts))] * 3
            return self.reported(join(main), join(branch))

        # The wall became cheaper by what the pointer became dearer: in the sum of the two nobody sees it.
        self.assertEqual({"frames/wall+pointer alone ui_instructions"}, reported("frames/wall", (101_941, 128_370), (89_368, 129_100)))
        self.assertIn("wall/20+pointer alone ui_instructions", reported("wall/20", (96_974, 245_531), (92_000, 339_000)))
        self.assertEqual(set(), reported("frames/wall", (101_941, 128_370), (102_400, 129_300)))
        self.assertEqual(set(), reported("wall/20", (96_974, 245_531), (90_193, 101_831)))

    def test_the_content_of_a_start(self) -> None:
        main = of_a_scene("startup/tiles", content_instructions=[213_340_597, 216_865_214, 215_996_108], startup_instructions=[9_700_000_000] * 3)
        branch = of_a_scene("startup/tiles", content_instructions=[383_668_605, 389_536_389, 387_063_126], startup_instructions=[8_600_000_000] * 3)
        self.assertEqual({"startup/tiles content_instructions"}, self.reported(main, branch))
        self.assertEqual(set(), self.reported(main, main[1:] + main[:1]))

    def test_the_threads_of_the_scenes(self) -> None:
        for bench, name, main, branch in (
            ("frames/reorder", "render_instructions", 13_900_000, 16_700_000),
            ("gauntlet/16", "ui_instructions", 56_500_000, 58_300_000),
            ("gauntlet/16", "render_instructions", 373_000_000, 379_000_000),
            ("patchwork/17", "render_instructions", 598_000_000, 606_000_000),
        ):
            field = name + "_per_frame"
            self.assertEqual({f"{bench} {name}"}, self.reported(of_a_scene(bench, **{field: [main] * 3}), of_a_scene(bench, **{field: [branch] * 3})))

    def test_pictures_in_which_nothing_changed(self) -> None:
        # A card that is replaced has to be seen: main leaves such steps out, and a branch that leaves out more is worse.
        left_out = lambda rendered: of_a_scene("frames/cards", rendered=[rendered] * 3, every_frame=[True] * 3)
        self.assertEqual({"frames/cards missed pictures"}, self.reported(left_out(240), left_out(210)))
        self.assertEqual(set(), self.reported(left_out(210), left_out(240)))
        # `frames/width` drew every frame of the clock instead of the few that differ; `frames/cards` of main draws a few more or less.
        self.assertEqual({"frames/width pictures"}, self.reported(of_a_scene("frames/width", rendered=[12] * 3), of_a_scene("frames/width", rendered=[240] * 3)))
        drawn = [211, 210, 210, 210, 213, 210, 211, 210, 211, 220]
        for turn in range(len(drawn)):
            turned = drawn[turn:] + drawn[:turn]
            self.assertEqual(set(), self.reported(of_a_scene("frames/cards", rendered=drawn), of_a_scene("frames/cards", rendered=turned)), turn)

    def test_the_noise_of_a_build_counted_twice(self) -> None:
        for name, first, second in (
            ("ui_instructions_per_frame", 98_551, 101_000), ("render_instructions_per_frame", 373_000_000, 375_238_000),
            ("startup_instructions", 2_695_000_000, 2_730_000_000), ("frames_mb", 474.0, 482.0), ("footprint_growth_mb", 47.1, 48.4),
        ):
            for base, candidate in ((first, second), (second, first)):
                self.assertEqual(set(), self.reported(of_a_scene("wall/20", **{name: [base] * 3}), of_a_scene("wall/20", **{name: [candidate] * 3})), name)

    def test_what_is_found_is_measured_again_and_nothing_else(self) -> None:
        same = of_a_scene("frames/wall", ui_instructions_per_frame=[100_000] * 9, ui_ms_per_frame=[0.1] * 9, instructions_per_frame=[4_000_000] * 9)
        slow = of_a_scene("frames/wall", ui_instructions_per_frame=[100_000] * 9, ui_ms_per_frame=[0.9] * 9, instructions_per_frame=[4_000_000] * 9)
        more = of_a_scene("frames/wall", ui_instructions_per_frame=[120_000] * 9, ui_ms_per_frame=[0.1] * 9, instructions_per_frame=[4_020_000] * 9)
        self.assertEqual(3, self.judge(same, same)[1], "what is the same is not worth another round")
        self.assertEqual(gate.CONFIRM_ROUNDS, self.judge(same, slow)[1])
        self.assertEqual(gate.CONFIRM_ROUNDS, self.judge(same, more)[1])


if __name__ == "__main__":
    unittest.main()
