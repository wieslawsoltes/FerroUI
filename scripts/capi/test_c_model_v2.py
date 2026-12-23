#!/usr/bin/env python3
"""Unit tests for the shared model-format-2 header parser (`scripts/capi/c_model_v2.py`, #2105)."""

from __future__ import annotations

import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import c_model_v2 as cm


class CModelV2Tests(unittest.TestCase):
    def test_parses_showcase_selection_from_model(self) -> None:
        model = json.loads((cm.ROOT / "bindings/model/ferroui-api.json").read_text(encoding="utf-8"))
        structs, defines, functions = cm.select_generated(cm.ROOT, model, include_showcase=True)
        struct_names = {s.name for s in structs}
        fn_names = {f.name for f in functions}
        define_names = {d.name for d in defines}

        for expected in cm.SHOWCASE_STRUCTS:
            self.assertIn(expected, struct_names)
        for expected in cm.SHOWCASE_FUNCTIONS:
            self.assertIn(expected, fn_names)
        self.assertIn("FERRO_CONTROLS_CLICK_MODE_PRESS", define_names)

        # Verify `_view` and `_subscribe_` classification and field parsing.
        fn_by_name = {f.name: f for f in functions}
        self.assertTrue(fn_by_name["ferro_sharpen_effect_kernel_view"].is_view)
        self.assertTrue(fn_by_name["ferro_button_subscribe_click"].is_event_subscription)
        self.assertEqual(fn_by_name["ferro_border_set_border_thickness"].thread, "ui")

        struct_by_name = {s.name: s for s in structs}
        color_matrix = struct_by_name["FerroBaseColorMatrix"]
        self.assertTrue(any(f.array_dims for f in color_matrix.fields))

        ferro_slice = struct_by_name["FerroSlice"]
        self.assertEqual([f.name for f in ferro_slice.fields], ["data", "count", "item_size", "token"])

    def test_not_supported_message_names_manifest_and_symbol(self) -> None:
        msg = cm.not_supported_message("ferro_operation_status")
        self.assertIn("ferro_operation_status", msg)
        self.assertIn("ferroui.json", msg)

    def test_manifest_custom_function_selection_resolves_transitive_structs(self) -> None:
        model = json.loads((cm.ROOT / "bindings/model/ferroui-api.json").read_text(encoding="utf-8"))
        structs, _, functions = cm.select_generated(
            cm.ROOT,
            model,
            functions=["ferro_border_set_border_thickness"],
            include_showcase=False,
        )
        self.assertEqual([f.name for f in functions], ["ferro_border_set_border_thickness"])
        self.assertIn("FerroBaseThickness", {s.name for s in structs})


if __name__ == "__main__":
    unittest.main()
