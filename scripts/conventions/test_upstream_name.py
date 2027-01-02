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
        for text in ("the packages of FerroUI.DotNet", "bindings/dotnet/native/src/store.rs", "import FerroLean.Bindings.DotNet.Records",
                     "libferroui_dotnet.dylib", "ferro_dotnet_store_set"):
            self.assertEqual(upstream_name.named(text), [], text)

    def test_the_pattern_of_a_contract_is_code_of_the_bindings(self):
        contract = '"file": "%s",\n"pattern": "AvaloniaList<Visual>",\n'
        self.assertEqual(upstream_name.named(contract % "bindings/dotnet/src/A.cs"), [])
        self.assertEqual(len(upstream_name.named(contract % "src/FerroUI.Base/visual.rs")), 1)

    def test_names_of_apple_are_left_alone(self):
        for text in ("static AVNumberOfChannelsKey: &NSString;", "AVFormatIDKey", "AVAudioPlayer"):
            self.assertEqual(upstream_name.named(text), [], text)

    def test_the_name_beside_one_of_the_package_is_found(self):
        self.assertEqual(upstream_name.named("FerroUI.DotNet, as Avalonia"), [(1, "FerroUI.DotNet, as Avalonia")])


if __name__ == "__main__":
    unittest.main()
