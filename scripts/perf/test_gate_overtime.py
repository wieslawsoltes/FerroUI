#!/usr/bin/env python3
"""Unit tests for over-time frame gating, parsing, and graph rendering in scripts/perf/gate.py."""

from __future__ import annotations

import importlib.util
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

    def test_a_scene_in_which_every_frame_differs_has_no_such_line(self) -> None:
        rows = self.rows(self.side("base", "frames/cards", 210), self.side("candidate", "frames/cards", 240, every_frame=True))
        self.assertEqual(["frames/cards ui_ms_per_frame"], list(rows))


if __name__ == "__main__":
    unittest.main()
