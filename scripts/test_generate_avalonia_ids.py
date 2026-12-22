#!/usr/bin/env python3
"""What generate_avalonia_ids.py writes for the library: python3 scripts/test_generate_avalonia_ids.py"""

import json
import sys
import unittest

from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import generate_avalonia_ids as ids  # noqa: E402

MODEL = {"classes": [
    {"id": 1, "name": "Border", "entry": "ferro_type_border"},
    {"id": 2, "name": "InfoBadge", "entry": "ferro_type_info_badge"},
    {"id": 3, "name": "Hidden", "entry": None},
]}


def row(number: int) -> str:
    return f'[assembly: global::System.Runtime.InteropServices.TypeMap<global::FerroUI.Avalonia.Interop.FerroClassMap>("{number}", typeof(X), typeof(Y))]\n'


class NamedEntries(unittest.TestCase):
    def test_a_class_without_a_counterpart_is_not_entered(self):
        self.assertEqual(ids.named_entries(MODEL, [row(1)]), ["ferro_type_border"])

    def test_a_list_that_does_not_fit_the_model_is_an_error(self):
        for maps in ([], [row(3)], [row(1), row(4)]):
            with self.assertRaises(SystemExit):
                ids.named_entries(MODEL, maps)

    def test_the_packages_and_the_model_fit(self):
        maps = [path.read_text(encoding="utf-8-sig") for path in ids.ROOT.glob(ids.CLASSES)]
        entries = ids.named_entries(json.loads(ids.MODEL.read_text(encoding="utf-8")), maps)
        self.assertIn("ferro_type_button", entries)
        self.assertNotIn("ferro_type_info_badge", entries)


if __name__ == "__main__":
    unittest.main()
