"""Tests of scripts/dotnet_official_failures.py: python3 -m unittest scripts/test_dotnet_official_failures.py"""

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import dotnet_official_failures as failures  # noqa: E402

LOG = """    \x1b[31;1mA.B.ListTests.Opens(count: 1, text: "a.b") [FAIL]\x1b[0m
    A.B.ListTests.Opens(count: 2, text: "c") [FAIL]
    A.B.GridTests+Inner.Closes [FAIL]
    A.B.GridTests+Inner.Closes [FAIL]
      Assert.True() Failure
"""


class Failures(unittest.TestCase):
    def test_a_failure_is_found_once(self):
        found = failures.failures(LOG)
        self.assertEqual([failures.short(test) for test in found], ["Inner.Closes", "ListTests.Opens", "ListTests.Opens"])

    def test_a_reason_is_for_a_method_or_a_class(self):
        found, unknown, idle = failures.by_reason(failures.failures(LOG), {"rows": ["ListTests.*"], "other": ["Inner.Opens", "Inner.Closes"]})
        self.assertEqual((dict(found), unknown, idle), ({"rows": 2, "other": 1}, [], ["Inner.Opens"]))
        self.assertEqual(failures.by_reason(["A.Other.Opens"], {"rows": ["ListTests.*"]})[1:], (["A.Other.Opens"], ["ListTests.*"]))


if __name__ == "__main__":
    unittest.main()
