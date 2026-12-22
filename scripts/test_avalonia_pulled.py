"""Tests of scripts/avalonia_pulled.py: python3 -m unittest scripts/test_avalonia_pulled.py"""

import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import avalonia_pulled as pulled  # noqa: E402


class Pulled(unittest.TestCase):
    def test_a_linked_file_is_found_in_every_form(self):
        text = '<Linked Include="Avalonia.Base/Rect.cs" />\n<Linked  Include="Avalonia.Base\\Size.cs"><Link>x</Link></Linked><Compile Include="A.cs" />'
        self.assertEqual(pulled.LINKED.findall(text), ["Avalonia.Base/Rect.cs", "Avalonia.Base\\Size.cs"])

    def test_a_reason_covers_the_files_of_its_pattern(self):
        files = {"Avalonia.Base/Collections/AvaloniaList.cs": 852, "Avalonia.Base/Rect.cs": 612}
        self.assertEqual(pulled.without_reason(files, {"Avalonia.Base/Collections/*": "applications derive from it"}), {"Avalonia.Base/Rect.cs": 612})
        self.assertEqual(pulled.without_reason(files, {}), files)

    def test_every_recorded_reason_is_a_sentence(self):
        record = json.loads(pulled.RECORD.read_text(encoding="utf-8"))
        for pattern, reason in record["kept"].items():
            self.assertGreater(len(reason.split()), 4, pattern)


if __name__ == "__main__":
    unittest.main()
