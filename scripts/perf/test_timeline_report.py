"""Tests of `timeline_report.py`: python3 -m unittest discover -s scripts/perf -p 'test_timeline_report.py'."""

import json
import re
import sys
import unittest

from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import timeline_report as report  # noqa: E402


def a_report(*legs, subjects=("base", "candidate")):
    return {
        "subjects": [{"name": name, "label": name.title()} for name in subjects],
        "display": {"start": {"displays": [{"main": True, "refresh_hz": 120}]}},
        "scenarios": [{"scenario": "gauntlet", "extras": "tier 16", "legs": list(legs)}],
    }


def a_leg(subject="base", start="first", **more):
    return {
        "subject": subject, "start": start, "fps": 59.5, "first_frame_s": 0.4, "frame_ms": [400.0, 416.66, 450.0], "fps_by_second": [3],
        "interval_p50_ms": 25.0, "interval_p99_ms": 33.3, "cpu_ms_per_frame": 9.0, "ram_mb": 120.0, "stopped": False, "disturbed": False,
        "samples": {"t_ms": [500], "cpu_ms_per_frame": [9.0], "ram_mb": [120.0]}, **more,
    }


class TimelineReport(unittest.TestCase):
    def test_frames_are_the_first_and_the_gaps_after_it(self):
        entry = report.collect([a_report(a_leg())], {})["launches"][0]
        self.assertEqual((entry["t0"], entry["gaps"]), (400.0, [16.7, 33.3]))

    def test_a_report_is_a_round(self):
        data = report.collect([a_report(a_leg()), a_report(a_leg())], {})
        self.assertEqual([entry["run"] for entry in data["launches"]], [1, 2])
        self.assertEqual(len(data["cases"]), 1)

    def test_only_applications_with_launches_are_listed(self):
        data = report.collect([a_report(a_leg("candidate"))], {"candidate": "Branch"})
        self.assertEqual(data["apps"], [{"name": "candidate", "label": "Branch"}])

    def test_the_rate_is_that_of_the_main_display(self):
        self.assertEqual(report.collect([a_report(a_leg())], {})["hz"], 120)

    def test_a_launch_without_frames_is_kept(self):
        entry = report.collect([a_report(a_leg(frame_ms=[], samples=None, first_frame_s=None))], {})["launches"][0]
        self.assertEqual((entry["t0"], entry["gaps"], entry["t"]), (0, [], []))

    def test_too_many_applications_and_no_launch_are_refused(self):
        names = [f"app{i}" for i in range(9)]
        with self.assertRaises(ValueError):
            report.collect([a_report(*(a_leg(name) for name in names), subjects=names)], {})
        with self.assertRaises(ValueError):
            report.collect([a_report()], {})

    def test_the_page_holds_the_data_and_no_markup_of_it(self):
        page = report.render(report.collect([a_report(a_leg())], {"base": "</script><b>"}), "A & B")
        self.assertIn("<title>A &amp; B</title>", page)
        held = re.search(r'id="data">(.*?)</script>', page, re.S)[1]
        self.assertEqual(json.loads(held)["apps"][0]["label"], "</script><b>")
        self.assertNotIn("@DATA@", page)
        self.assertNotIn("http://", page.replace("http://www.w3.org/2000/svg", ""))


if __name__ == "__main__":
    unittest.main()
