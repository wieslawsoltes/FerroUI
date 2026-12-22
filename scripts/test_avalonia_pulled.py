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

    def test_types_are_found_with_what_can_see_them(self):
        text = "namespace A\n{\n    internal static class Outer\n    {\n        public struct Inner { }\n        public static int Twice(this int one) => one * 2;\n    }\n}\n"
        self.assertEqual([(modifiers.strip(), name) for _, modifiers, name in pulled.TYPE.findall(text)], [("internal static", "Outer"), ("public", "Inner")])
        self.assertEqual(pulled.EXTENSION.findall(text), ["Twice"])
        self.assertEqual(pulled.EXTENSION.findall("public static IEnumerable<T> Each<T>(this IList<T> all) => all;"), ["Each"])
        self.assertEqual(pulled.TYPE.findall(pulled.ASIDE.sub("", "#if !BUILDTASK\n    public\n#endif\n    static class Seen { } // class Aside"))[0][1].split(), ["public", "static"])


if __name__ == "__main__":
    unittest.main()
