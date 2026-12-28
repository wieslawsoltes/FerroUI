"""Tests of scripts/dotnet_handwritten.py: python3 -m unittest scripts/test_dotnet_handwritten.py"""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import dotnet_handwritten as handwritten  # noqa: E402


class Handwritten(unittest.TestCase):
    def test_what_is_generated_does_not_count(self):
        self.assertTrue(handwritten.is_handwritten("bindings/dotnet/src/Avalonia.Base/Runtime/InputRuntime.cs"))
        for path in ("bindings/dotnet/src/Avalonia.Base/Generated/Avalonia.Base.g.cs", "bindings/dotnet/src/A/Generated/B.cs",
                     "bindings/dotnet/src/A/B.g.cs", "bindings/dotnet/src/A/A.csproj"):
            self.assertFalse(handwritten.is_handwritten(path), path)

    def test_counts_lines_imports_and_unsafe_places(self):
        text = 'unsafe class A\n{\n    [LibraryImport("x")] static partial void F();\n    [ DllImport("x")] static extern void G();\n}'
        self.assertEqual(handwritten.count(text), {"lines": 5, "imports": 2, "unsafe": 1})
        self.assertEqual(handwritten.count(""), {"lines": 0, "imports": 0, "unsafe": 0})

    def test_only_more_is_a_problem(self):
        recorded = {"lines": 10, "imports": 2, "unsafe": 3}
        self.assertEqual(handwritten.problems(recorded, {"lines": 9, "imports": 2, "unsafe": 0}), [])
        self.assertEqual(handwritten.problems(recorded, {"lines": 1, "imports": 3, "unsafe": 0}), ["imports: 3, recorded are 2"])


if __name__ == "__main__":
    unittest.main()
