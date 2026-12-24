#!/usr/bin/env python3
"""Unit tests for the C ABI coverage gate (`scripts/capi/coverage_gate.py`, #2103)."""

from __future__ import annotations

import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import coverage_gate as cg


def sample_report(uncovered: list[dict] | None = None, excluded_without_reason: list[dict] | None = None) -> dict:
    uncovered = uncovered or []
    excluded_without_reason = excluded_without_reason or []
    crates_map: dict[str, dict] = {
        "ferroui_base": {
            "crate": "ferroui_base",
            "package": "ferroui-base",
            "dir": "src/FerroUI.Base",
            "items": 100,
            "generated": 80,
            "covered": 10,
            "exportable": 0,
            "pending": 0,
            "excluded": 10,
            "reached_percent": "100.0",
        },
        "ferroui_build": {
            "crate": "ferroui_build",
            "package": "ferroui-build",
            "dir": "src/FerroUI.Build",
            "items": 0,
            "generated": 0,
            "covered": 0,
            "exportable": 0,
            "pending": 0,
            "excluded": 0,
            "reached_percent": "0.0",
        },
    }
    for item in uncovered:
        row = crates_map[item["crate"]]
        row[item["status"]] += 1
        row["items"] += 1
    totals = {k: sum(r[k] for r in crates_map.values()) for k in ("items", "generated", "covered", "exportable", "pending", "excluded")}
    return {
        "format": 1,
        "totals": totals,
        "by_kind": {"method": {"generated": 80}},
        "crates": list(crates_map.values()),
        "uncovered": uncovered,
        "excluded_without_reason": excluded_without_reason,
    }


def sample_exclusions(**overrides) -> dict:
    base = {
        "format": 1,
        "crates": [
            {"crate": "ferroui_build", "reason": "Build-script helper crate."},
        ],
        "rules": [
            {
                "id": "deprecated-item",
                "status": "exportable",
                "match": {"deprecated": True},
                "max_items": 1,
                "reason": "Deprecated Rust API.",
            }
        ],
        "items": [],
    }
    base.update(overrides)
    return base


class CoverageGateTests(unittest.TestCase):
    def test_clean_pass_reports_100_percent_exportable_coverage(self) -> None:
        report = sample_report(
            uncovered=[
                {
                    "crate": "ferroui_build",
                    "kind": "function",
                    "path": "ferroui_build::compile",
                    "status": "exportable",
                    "reason": "",
                },
                {
                    "crate": "ferroui_base",
                    "kind": "method",
                    "path": "ferroui_base::Old::call",
                    "status": "exportable",
                    "reason": "not generated yet: deprecated item",
                    "deprecated": True,
                },
            ]
        )
        evaluation = cg.evaluate_coverage(report, sample_exclusions())
        self.assertEqual(evaluation.problems, [])
        self.assertEqual(evaluation.documented_total, 2)
        self.assertEqual(evaluation.unaccounted_total, 0)
        self.assertEqual(evaluation.exportable_percent, "100.0")

        md = cg.render_markdown(evaluation)
        self.assertIn("# C ABI Coverage Report", md)
        self.assertIn("| `ferroui_base` |", md)
        self.assertIn("100.0%", md)

        payload = cg.render_json(evaluation)
        self.assertTrue(payload["ok"])
        self.assertEqual(payload["totals"]["unaccounted"], 0)
        self.assertEqual(payload["totals"]["exportable_percent"], "100.0")

    def test_unaccounted_exportable_item_fails(self) -> None:
        report = sample_report(
            uncovered=[
                {
                    "crate": "ferroui_build",
                    "kind": "function",
                    "path": "ferroui_build::compile",
                    "status": "exportable",
                    "reason": "",
                },
                {
                    "crate": "ferroui_base",
                    "kind": "method",
                    "path": "ferroui_base::Old::call",
                    "status": "exportable",
                    "reason": "not generated yet: deprecated item",
                    "deprecated": True,
                },
                {
                    "crate": "ferroui_base",
                    "kind": "method",
                    "path": "ferroui_base::NewWidget::frobnicate",
                    "status": "exportable",
                    "reason": "not generated yet: unknown shape",
                },
            ]
        )
        evaluation = cg.evaluate_coverage(report, sample_exclusions())
        self.assertEqual(evaluation.unaccounted_total, 1)
        self.assertTrue(any("ferroui_base::NewWidget::frobnicate" in p for p in evaluation.problems))

    def test_rule_ratchet_prevents_silent_growth(self) -> None:
        report = sample_report(
            uncovered=[
                {
                    "crate": "ferroui_build",
                    "kind": "function",
                    "path": "ferroui_build::compile",
                    "status": "exportable",
                    "reason": "",
                },
                {
                    "crate": "ferroui_base",
                    "kind": "method",
                    "path": "ferroui_base::Old::one",
                    "status": "exportable",
                    "reason": "not generated yet: deprecated item",
                    "deprecated": True,
                },
                {
                    "crate": "ferroui_base",
                    "kind": "method",
                    "path": "ferroui_base::Old::two",
                    "status": "exportable",
                    "reason": "not generated yet: deprecated item",
                    "deprecated": True,
                },
            ]
        )
        evaluation = cg.evaluate_coverage(report, sample_exclusions())
        self.assertTrue(any("grew above max_items (2 > 1;" in p for p in evaluation.problems))

    def test_explicit_item_exclusion_takes_precedence_over_rule_ratchet(self) -> None:
        report = sample_report(
            uncovered=[
                {
                    "crate": "ferroui_build",
                    "kind": "function",
                    "path": "ferroui_build::compile",
                    "status": "exportable",
                    "reason": "",
                },
                {
                    "crate": "ferroui_base",
                    "kind": "method",
                    "path": "ferroui_base::Old::one",
                    "status": "exportable",
                    "reason": "not generated yet: deprecated item",
                    "deprecated": True,
                },
                {
                    "crate": "ferroui_base",
                    "kind": "method",
                    "path": "ferroui_base::Old::two",
                    "status": "exportable",
                    "reason": "not generated yet: deprecated item",
                    "deprecated": True,
                },
            ]
        )
        exclusions = sample_exclusions(
            items=[
                {
                    "path": "ferroui_base::Old::two",
                    "kind": "method",
                    "reason": "Explicitly excluded legacy compatibility shim.",
                }
            ]
        )
        evaluation = cg.evaluate_coverage(report, exclusions)
        self.assertEqual(evaluation.problems, [])
        self.assertEqual(evaluation.rule_matches["deprecated-item"], 1)
        self.assertEqual(evaluation.item_matches[("ferroui_base::Old::two", "method")], 1)

    def test_stale_crate_rule_and_item_fail(self) -> None:
        report = sample_report(uncovered=[])
        exclusions = sample_exclusions(
            items=[{"path": "ferroui_base::Gone::method", "kind": "method", "reason": "No longer exists."}]
        )
        evaluation = cg.evaluate_coverage(report, exclusions)
        self.assertTrue(any("stale excluded crate `ferroui_build`" in p for p in evaluation.problems))
        self.assertTrue(any("stale exclusion rule `deprecated-item`" in p for p in evaluation.problems))
        self.assertTrue(any("stale item exclusion `method ferroui_base::Gone::method`" in p for p in evaluation.problems))

    def test_empty_reason_and_intrinsic_missing_reason_fail(self) -> None:
        report = sample_report(
            uncovered=[],
            excluded_without_reason=[
                {"crate": "ferroui_base", "kind": "function", "path": "ferroui_base::mystery"}
            ],
        )
        bad_exclusions = sample_exclusions(
            crates=[{"crate": "ferroui_build", "reason": "   "}],
            rules=[],
        )
        evaluation = cg.evaluate_coverage(report, bad_exclusions)
        self.assertTrue(any("empty reason" in p for p in evaluation.problems))

        # Also verify intrinsic missing reason is caught when schema is valid.
        valid_exclusions = {"format": 1, "crates": [], "rules": [], "items": []}
        evaluation2 = cg.evaluate_coverage(report, valid_exclusions)
        self.assertTrue(any("intrinsic exclusion without reason" in p for p in evaluation2.problems))

    def test_repository_exclusions_schema_is_valid(self) -> None:
        path = cg.ROOT / cg.EXCLUSIONS
        exclusions = json.loads(path.read_text(encoding="utf-8"))
        self.assertEqual(cg.validate_exclusions_schema(exclusions), [])


if __name__ == "__main__":
    unittest.main()
