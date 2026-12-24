#!/usr/bin/env python3
"""Unit tests for the Dawn offscreen surface (`--surface dawn`) in scripts/perf/gate.py:
python3 -m unittest discover -s scripts/perf -p 'test_gate_*.py'."""

from __future__ import annotations

import importlib.util
import sys
import unittest
from pathlib import Path

GATE_PATH = Path(__file__).resolve().parent / "gate.py"
SPEC = importlib.util.spec_from_file_location("perf_gate_dawn", GATE_PATH)
assert SPEC is not None and SPEC.loader is not None
gate = importlib.util.module_from_spec(SPEC)
sys.modules["perf_gate_dawn"] = gate
SPEC.loader.exec_module(gate)


class DawnSurfaceTests(unittest.TestCase):
    def test_dawn_is_a_supported_surface(self):
        self.assertIn("dawn", gate.SURFACES)
        self.assertEqual(gate.SURFACE_FEATURES["dawn"], "graphite-dawn")

    def test_surface_args_injects_graphite_dawn_for_frame_suites(self):
        frames_build = gate.surface_args("dawn", gate.SUITES["frames"]["build"])
        self.assertEqual(
            frames_build,
            ["test", "-p", gate.FRAMES_PACKAGE, "--features", "graphite-dawn", "--release", "--test", "frames", "--no-run"],
        )
        gauntlet_run = gate.surface_args("dawn", gate.SUITES["gauntlet"]["run"])
        self.assertIn("--features", gauntlet_run)
        self.assertIn("graphite-dawn", gauntlet_run)

    def test_surface_args_leaves_other_surfaces_and_suites_unchanged(self):
        self.assertEqual(gate.surface_args("raster", gate.SUITES["frames"]["build"]), gate.SUITES["frames"]["build"])
        self.assertEqual(gate.surface_args("metal", gate.SUITES["gauntlet"]["run"]), gate.SUITES["gauntlet"]["run"])
        self.assertEqual(gate.surface_args("dawn", gate.SUITES["tdg"]["build"]), gate.SUITES["tdg"]["build"])

    def test_parse_gate_records_device_wait_from_dawn_surface(self):
        line = (
            'GATE {"bench":"gauntlet/16","frames":60,"warmup":20,"ui_ms_per_frame":1.5,'
            '"render_ms_per_frame":2.0,"wall_ms_per_frame":2.2,"rendered":60,"device_wait_ms_per_frame":0.8}\n'
        )
        metrics = {metric.key: value for metric, value in gate.parse_gate(line)}
        self.assertAlmostEqual(metrics["gauntlet/16 device_wait_ms_per_frame"], 0.8)


if __name__ == "__main__":
    unittest.main()
