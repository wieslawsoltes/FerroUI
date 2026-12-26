"""Tests of scripts/check_constructors.py."""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import check_constructors as check  # noqa: E402

BASES = {"Control": "StyledElement", "Border": "Control", "Brush": "FerroObject"}


def found(text):
    return [(number + 1, owner, what) for number, owner, what in check.findings(text, BASES)]


class Findings(unittest.TestCase):
    def test_an_element_needs_the_attribute_and_the_macro(self):
        text = "impl Border {\n    /// Text.\n    pub fn construct() -> Self {\n        Self { base: Control::construct() }\n    }\n" \
               "    pub fn new() -> Ref<Self> {\n        instantiate(Self::construct())\n    }\n}\n"
        self.assertEqual(found(text), [(3, "Border", "attribute"), (7, "Border", "macro")])
        text = text.replace("    pub fn construct", "    #[ferroui_base::constructor]\n    #[inline]\n    pub fn construct").replace("instantiate(", "instantiate!(")
        self.assertEqual(found(text), [])

    def test_what_is_no_element_may_be_copied(self):
        self.assertEqual(found("impl Brush {\n    pub fn construct() -> Self {\n        todo!()\n    }\n    fn new() {\n        instantiate(Self::construct())\n    }\n}\n"), [])
        self.assertEqual(found("impl Border {\n    fn brush() {\n        instantiate(Brush { base })\n    }\n    fn construct_text(&self) {}\n}\n"), [])

    def test_an_element_made_elsewhere_is_found(self):
        self.assertEqual(found("impl Brush {\n    fn shown() {\n        instantiate(Border::construct())\n    }\n}\n"), [(3, "Border", "macro")])

    def test_tests_may_copy(self):
        self.assertEqual(found("#[cfg(test)]\nmod tests {\n    impl Border {\n        fn construct() -> Self {\n        }\n    }\n}\n"), [])

    def test_the_sources_of_the_framework(self):
        texts = [path.read_text(encoding="utf-8") for _, path in check.sources()]
        bases = {}
        for text in texts:
            for name, base in check.CLASS.findall(text):
                bases.setdefault(name, base.split("::")[-1])
        self.assertTrue(check.is_below("TextBox", bases) and not check.is_below("SolidColorBrush", bases))


if __name__ == "__main__":
    unittest.main()
