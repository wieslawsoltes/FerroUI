#!/usr/bin/env python3
"""Unit tests of the C ABI suite of scripts/perf/gate.py (docs/c-abi.md, section 13.5):
python3 -m unittest discover -s scripts/perf -p 'test_gate_*.py'."""

from __future__ import annotations

import importlib.util
import json
import sys
import tempfile
import unittest
from pathlib import Path

GATE_PATH = Path(__file__).resolve().parent / "gate.py"
SPEC = importlib.util.spec_from_file_location("perf_gate_capi", GATE_PATH)
assert SPEC is not None and SPEC.loader is not None
gate = importlib.util.module_from_spec(SPEC)
sys.modules["perf_gate_capi"] = gate
SPEC.loader.exec_module(gate)

OUTPUT = """call_overhead: 100000 operations per sample, the median of 9 samples
write FontSize (double)                      rust      28.5 ns/op   abi      34.8 ns/op   overhead      6.3 ns
CAPI {"language":"rust","group":"calls","name":"write FontSize (double)","rust":28.5,"abi":34.8}
CAPI {"language":"rust","group":"frames","name":"frame: 100 text blocks, one changes","rust":73.6,"abi":3180}
CAPI {"language":"rust","group":"pairs","name":"type ID of TextBlock (entry, ferro_type_id)","hand_written":20.0,"generated":21.0}
call_overhead (C): the median of 9 samples
CAPI {"language":"c","group":"frames","name":"frame: 100 text blocks, one changes","abi":3200.000}
CAPI {not json}
"""


def side(name: str, rounds: list[str]) -> "gate.Side":
    result = gate.Side(name, Path("."), Path("target"), name)
    for output in rounds:
        gate.record(result, gate.parse_capi(output))
    return result


def pair_output(hand_written: float, generated: float) -> str:
    return (
        'CAPI {"language":"rust","group":"pairs","name":"p","hand_written":%s,"generated":%s}\n'
        % (hand_written, generated)
    )


class ParseTests(unittest.TestCase):
    def test_the_lines_of_the_gate_are_the_metrics(self):
        found = {metric.key: value for metric, value in gate.parse_capi(OUTPUT)}
        self.assertEqual(
            found,
            {
                "capi/calls/write FontSize (double)": 34.8,
                "capi/frames/frame: 100 text blocks, one changes": 3180.0,
                "capi/pairs/type ID of TextBlock (entry, ferro_type_id) [generated]": 21.0,
                "capi/pairs/type ID of TextBlock (entry, ferro_type_id) [hand-written]": 20.0,
                "capi-c/frames/frame: 100 text blocks, one changes": 3200.0,
            },
        )

    def test_the_factors_are_those_of_the_micro_benchmarks(self):
        metrics = {metric.key: metric for metric, _ in gate.parse_capi(OUTPUT)}
        self.assertEqual(metrics["capi/calls/write FontSize (double)"].factor, gate.TDG_SHORT_FACTOR)
        self.assertEqual(metrics["capi/frames/frame: 100 text blocks, one changes"].factor, gate.TDG_FACTOR)
        self.assertEqual(metrics["capi/calls/write FontSize (double)"].floor, gate.TDG_FLOOR_NS)

    def test_a_case_that_is_gone_regresses_and_a_new_one_does_not(self):
        base = side("base", [OUTPUT])
        candidate = side("candidate", [OUTPUT.replace("write FontSize", "write MinWidth")])
        verdicts = {row.key: (row.verdict, row.regressed) for row in gate.compare(base, candidate, 0.05)}
        self.assertEqual(verdicts["capi/calls/write FontSize (double)"], ("missing", True))
        self.assertEqual(verdicts["capi/calls/write MinWidth (double)"], ("new", False))

    def test_a_slower_case_regresses(self):
        base = side("base", [OUTPUT])
        candidate = side("candidate", [OUTPUT.replace('"abi":3180', '"abi":3800')])
        verdicts = {row.key: row.verdict for row in gate.compare(base, candidate, 0.05)}
        self.assertEqual(verdicts["capi/frames/frame: 100 text blocks, one changes"], "REGRESSED")
        self.assertEqual(verdicts["capi/calls/write FontSize (double)"], "ok")


class PairTests(unittest.TestCase):
    def test_a_generated_function_as_fast_as_the_hand_written_one_passes(self):
        rows = gate.pair_rows(side("base", [pair_output(20, 20)]), side("candidate", [pair_output(20, 21)]), 0.05)
        self.assertEqual([(row.key, row.verdict, row.regressed) for row in rows], [("pair/p", "ok", False)])

    def test_a_slower_generated_function_regresses(self):
        rows = gate.pair_rows(side("base", [pair_output(20, 20)]), side("candidate", [pair_output(20, 26)]), 0.05)
        self.assertEqual((rows[0].verdict, rows[0].regressed), ("REGRESSED (pair)", True))

    def test_a_pair_the_base_has_over_its_limit_is_a_finding(self):
        rows = gate.pair_rows(side("base", [pair_output(20, 30)]), side("candidate", [pair_output(20, 30.5)]), 0.05)
        self.assertEqual((rows[0].verdict, rows[0].regressed), ("over its limit (as the base)", False))
        rows = gate.pair_rows(side("base", [pair_output(20, 30)]), side("candidate", [pair_output(20, 40)]), 0.05)
        self.assertEqual((rows[0].verdict, rows[0].regressed), ("REGRESSED (pair)", True))

    def test_a_difference_under_the_floor_is_the_same_time(self):
        rows = gate.pair_rows(side("base", [pair_output(2, 2)]), side("candidate", [pair_output(2, 3.5)]), 0.05)
        self.assertEqual((rows[0].verdict, rows[0].regressed), ("ok", False))

    def test_a_new_pair_has_no_base(self):
        rows = gate.pair_rows(side("base", []), side("candidate", [pair_output(20, 20)]), 0.05)
        self.assertEqual((rows[0].base, rows[0].verdict), ("-", "ok"))

    def test_the_median_of_the_rounds_decides(self):
        candidate = side("candidate", [pair_output(20, 20), pair_output(20, 40), pair_output(20, 20.5)])
        rows = gate.pair_rows(side("base", [pair_output(20, 20)]), candidate, 0.05)
        self.assertEqual(rows[0].verdict, "ok")


class SuiteTests(unittest.TestCase):
    def test_the_suite_is_part_of_the_full_gate_and_runs_in_the_bench_profile(self):
        self.assertIn("capi", gate.ALL_SUITES)
        self.assertEqual(gate.SUITES["capi"]["run"][0], "bench")
        self.assertIn("--no-default-features", gate.SUITES["capi"]["run"])

    def test_the_benchmarks_build_with_the_features_of_the_areas_a_side_has(self):
        import json
        import tempfile

        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "src" / "FerroUI.CApi").mkdir(parents=True)
            (root / "bindings" / "model").mkdir(parents=True)
            side = gate.Side("candidate", root, root / "target", "candidate")
            self.assertEqual(gate.capi_features(root), [], "a tree without a model or a manifest")
            (root / gate.CAPI_MANIFEST).write_text(
                '[package]\nname = "ferroui-capi"\n\n[features]\ndefault = ["desktop"]\noperations = []\n'
                'collections = []\ndesktop = []\n\n[dependencies]\nferroui-base = { workspace = true }\n',
                encoding="utf-8")
            areas = [{"name": "frames", "features": []}, {"name": "operations", "features": ["operations"]},
                     {"name": "collections", "feature": "collections"}, {"name": "theming", "features": ["theming"]}]
            (root / gate.CAPI_MODEL).write_text(json.dumps({"areas": areas}), encoding="utf-8")
            self.assertEqual(gate.capi_features(root), ["collections", "operations"], "only the declared ones")
            self.assertEqual(gate.capi_args(side, gate.SUITES["capi"]["run"])[-2:], ["--features", "collections,operations"])
            self.assertEqual(gate.capi_c_cargo_flags(side),
                             "--release --no-default-features --features type-tables,collections,operations")

    def test_a_side_without_areas_builds_as_before(self):
        # A tree whose areas name no feature (the tree of this repository has some since #2081).
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "src" / "FerroUI.CApi").mkdir(parents=True)
            (root / "bindings" / "model").mkdir(parents=True)
            (root / gate.CAPI_MANIFEST).write_text('[package]\nname = "ferroui-capi"\n\n[features]\ndesktop = []\n',
                                                    encoding="utf-8")
            (root / gate.CAPI_MODEL).write_text(json.dumps({"areas": [{"name": "frames", "features": []}]}),
                                                encoding="utf-8")
            side = gate.Side("base", root, Path("target"), "base")
            self.assertEqual(gate.capi_args(side, gate.SUITES["capi"]["run"]), gate.SUITES["capi"]["run"])
            self.assertEqual(gate.capi_c_cargo_flags(side), gate.CAPI_C_CARGO_FLAGS)

    def test_the_c_target_is_beside_the_side_target(self):
        candidate = gate.Side("candidate", Path("."), Path("/scratch/target-candidate"), "candidate")
        self.assertEqual(gate.capi_c_target(candidate), Path("/scratch/target-candidate-capi-c"))
        self.assertEqual(
            gate.capi_csharp_dll(candidate),
            Path("/scratch/target-candidate-capi-c/capi/csharp_call_overhead/call_overhead.dll"),
        )

    def test_csharp_capi_lines_parse_with_language_prefix(self):
        line = 'CAPI {"language":"csharp","group":"signals","name":"signal: 100 stores and one apply","abi":216.000}\n'
        found = {metric.key: value for metric, value in gate.parse_capi(line)}
        self.assertEqual(found, {"capi-csharp/signals/signal: 100 stores and one apply": 216.0})


if __name__ == "__main__":
    unittest.main()
