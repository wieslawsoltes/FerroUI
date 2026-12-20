"""Tests of scripts/conventions/upstream-name.py: python3 -m unittest scripts/conventions/test_upstream_name.py"""

import importlib.util
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location("upstream_name", Path(__file__).resolve().parent / "upstream-name.py")
upstream_name = importlib.util.module_from_spec(spec)
spec.loader.exec_module(upstream_name)


class UpstreamName(unittest.TestCase):
    def test_the_name_is_found_in_every_form(self):
        for text in ("as Avalonia does", "Window.axaml", "avares://app/x", "AvnString", "namespace Avalonia.Controls", "AvaloniaObject"):
            self.assertEqual(len(upstream_name.named(f"one\n{text}\n")), 1, text)

    def test_the_package_and_its_model_have_their_names(self):
        for text in ("the packages of FerroUI.Avalonia", "bindings/avalonia/native/src/store.rs", "import FerroLean.Bindings.Avalonia.Records",
                     "libferroui_avalonia.dylib", "ferro_avalonia_store_set"):
            self.assertEqual(upstream_name.named(text), [], text)

    def test_the_pattern_of_a_contract_is_code_of_the_bindings(self):
        contract = '"file": "%s",\n"pattern": "AvaloniaList<Visual>",\n'
        self.assertEqual(upstream_name.named(contract % "bindings/avalonia/src/A.cs"), [])
        self.assertEqual(len(upstream_name.named(contract % "src/FerroUI.Base/visual.rs")), 1)

    def test_the_name_beside_one_of_the_package_is_found(self):
        self.assertEqual(upstream_name.named("FerroUI.Avalonia, as Avalonia"), [(1, "FerroUI.Avalonia, as Avalonia")])


if __name__ == "__main__":
    unittest.main()
