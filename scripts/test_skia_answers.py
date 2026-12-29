import importlib.util
import pathlib
import unittest

SPEC = importlib.util.spec_from_file_location("skia_answers", pathlib.Path(__file__).with_name("skia_answers.py"))
skia_answers = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(skia_answers)


class Answers(unittest.TestCase):
    def test_numbers_may_differ_by_what_two_versions_differ_in(self):
        self.assertTrue(skia_answers.close("SKRect {Left=3.5, Top=120.25}", "SKRect {Left=3.52, Top=120.6}"))
        self.assertFalse(skia_answers.close("SKRect {Left=3.5, Top=120.25}", "SKRect {Left=3.5, Top=122}"))

    def test_a_count_is_the_same_or_not(self):
        self.assertFalse(skia_answers.close("4", "5"))
        self.assertFalse(skia_answers.close("-4", "4"))
        self.assertTrue(skia_answers.close("4 [1, 2]", "4 [1, 2]"))

    def test_words_are_the_same(self):
        self.assertFalse(skia_answers.close("true", "false"))
        self.assertFalse(skia_answers.close("bitmap 4x4 Rgba8888 Premul", "bitmap 4x4 Bgra8888 Premul"))
        self.assertFalse(skia_answers.close("null", "null | this: null"))

    def test_colors_are_compared_part_by_part(self):
        self.assertTrue(skia_answers.close("px:ff8000ff", "px:fa8500ff"))
        self.assertFalse(skia_answers.close("px:ff8000ff", "px:ff80a0ff"))
        self.assertFalse(skia_answers.close("px:ff8000ff", "px:ff8000ffff8000ff"))

    def test_the_groups(self):
        found = skia_answers.differences(
            {"A()#0": "1", "A()#1": "2", "B()#0": "true", "C()#0": "true", "D()#0": "throws ArgumentNullException", "E()#0": "3", "F()#0": "4"},
            {"A()#0": "1", "A()#1": "3", "B()#0": "throws NotSupportedException", "C()#0": "the process ended", "D()#0": "null", "E()#0": "3"})
        self.assertEqual({name: rounds[0][0] for name, rounds in found.items()},
                         {"A()": "another answer", "B()": "refused", "C()": "ends the process", "D()": "answers where the official one does not", "F()": "not asked"})

    def test_the_sample_is_a_picture(self):
        self.assertEqual(skia_answers.picture()[:8], b"\x89PNG\r\n\x1a\n")


if __name__ == "__main__":
    unittest.main()
