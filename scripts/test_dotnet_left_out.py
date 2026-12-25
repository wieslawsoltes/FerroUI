"""Tests of scripts/dotnet_left_out.py: python3 -m unittest scripts/test_dotnet_left_out.py"""

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import dotnet_left_out as left_out  # noqa: E402

FILE = """using System;
using A.Hidden;

namespace A;

// { a brace in a comment
public class Tests : Base
{
    private readonly int _one = 1;

    [Fact]
    public void Opens()
    {
        Assert.Equal("{", "[Fact]");
    }

    [Theory, InlineData(1)]
    public void Closes(int count) => Call(count);

    private class Own : Hidden
    {
        public int Size { get; set; } = 2;

        [Obsolete]
        protected internal override void Opens(int count)
        {
        }
    }

    public override string ToString() => "";
}
"""


class LeftOut(unittest.TestCase):
    def part(self, line, text=FILE):
        starts = [0, *(at + 1 for at, sign in enumerate(text) if sign == "\n")]
        return left_out.part_at(left_out.parts_of(left_out.source.plain(text)), starts[line - 1], starts[line]).name

    def test_a_line_is_in_the_innermost_part(self):
        self.assertEqual([self.part(line) for line in (2, 7, 9, 11, 14, 18, 20, 22)],
                         ["using A.Hidden", "Tests", "Tests._one", "Tests.Opens()", "Tests.Opens()", "Tests.Closes(count)", "Tests.Own", "Tests.Own.Size"])

    def test_an_override_goes_with_its_type(self):
        text = left_out.source.plain(FILE)
        starts = [0, *(at + 1 for at, sign in enumerate(text) if sign == "\n")]
        gone = [left_out.left_with(left_out.parts_of(text), starts[line - 1], starts[line], text).name for line in (2, 14, 22, 25, 26, 30)]
        self.assertEqual(gone, ["using A.Hidden", "Tests.Opens()", "Tests.Own.Size", "Tests.Own", "Tests.Own", "Tests.ToString()"])

    def test_the_other_lines_stay_where_they_are(self):
        text = left_out.without(FILE, ["Tests.Closes(count)", "using A.Hidden"])
        self.assertEqual(len(text), len(FILE))
        self.assertEqual([line for line, (one, other) in enumerate(zip(FILE.split("\n"), text.split("\n")), 1) if one != other], [2, 17, 18])
        self.assertEqual((left_out.tests_in(FILE), left_out.tests_in(text)), (2, 1))

    def test_a_type_goes_as_a_whole(self):
        text = left_out.without(FILE, ["Tests.Own"])
        self.assertNotIn("Own", text)
        self.assertTrue(text.rstrip().endswith("}"))
        self.assertEqual(left_out.tests_in(left_out.without(FILE, ["Tests"])), 0)

    def test_a_copy_names_the_official_file(self):
        with tempfile.TemporaryDirectory() as folder:
            file = Path(folder).resolve() / "Tests.cs"
            file.write_text(FILE, encoding="utf-8")
            left_out.write_parts(Path(folder) / "parts", Path(folder).resolve() / "Suite.csproj", {"Tests.cs": ["Tests.Own"]})
            copies = list((Path(folder) / "parts").iterdir())
            self.assertEqual(len(copies), 1)
            self.assertEqual(copies[0].read_text(encoding="utf-8").split("\n")[0], f'#line 1 "{file}"')

    def test_an_error_has_its_file_and_line(self):
        said = "/a/b/Tests.cs(12,5): error CS0103: The name 'x' does not exist [/a/Suite.csproj]\nTests.cs(3,1): warning CS0168: x [/a/Suite.csproj]"
        self.assertEqual(left_out.ERROR.findall(said), [("/a/b/Tests.cs", "12", "CS0103: The name 'x' does not exist")])


if __name__ == "__main__":
    unittest.main()
