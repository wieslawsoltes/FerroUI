#!/usr/bin/env python3
"""Tests of scripts/dotnet_published.py: an application that does not draw is not one that starts."""

import contextlib
import io
import os
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import dotnet_published as published  # noqa: E402


@unittest.skipIf(os.name == "nt", "Windows starts no script as a program")
class StartTests(unittest.TestCase):
    """Scripts in the place of published applications: `SAMPLE_SHOWN` is the file an application writes when a frame was drawn."""

    def setUp(self) -> None:
        self.folder = Path(self.enterContext(tempfile.TemporaryDirectory()))

    def program(self, name: str, does: str) -> Path:
        path = self.folder / name / name.split("-")[0]
        path.parent.mkdir(exist_ok=True)
        path.write_text(f"#!/bin/sh\n{does}\n", encoding="utf-8")
        path.chmod(0o755)
        return path

    def test_what_an_application_says(self) -> None:
        shown, drawn = published.run(self.program("A-aot-ours", """printf 'shown 4x3, a button\\n%s000000' $(($(date +%s) + 5)) > "$SAMPLE_SHOWN" """))
        self.assertEqual(shown, "shown 4x3, a button")
        self.assertTrue(3000 < drawn < 6000, drawn)
        for does, expected in (("exit 3", "drew no frame in ten seconds"), ("exit 0", "status 0: "), ("echo Unhandled exception >&2; exit 134", "status 134: Unhandled exception")):
            with self.subTest(does=does):
                self.assertEqual(published.run(self.program("B-aot-ours", does)), (expected, None))

    def test_the_starts_fail_with_one_that_draws_nothing(self) -> None:
        self.program("A-aot-ours", """printf 'shown\\n%s000000' $(date +%s) > "$SAMPLE_SHOWN" """)
        (self.folder / "A-linked-ours").mkdir()  # One that was not published.
        lines, do_all = published.starts(self.folder, ["A"], 2)
        self.assertTrue(do_all)
        self.assertEqual([(published.FIRST_STARTS, 2)], [tuple(len(cell.split(",")) for cell in line.split("|")[5:7]) for line in lines if line.startswith("| A | aot-ours |")])
        self.assertEqual(["A-aot-ours", "A-linked-ours"], sorted(path.name for path in self.folder.iterdir()), "no copy stays")
        self.program("A-aot-official", "exit 3")
        with contextlib.redirect_stderr(io.StringIO()) as said:
            lines, do_all = published.starts(self.folder, ["A"], 2)
        self.assertFalse(do_all)
        self.assertIn("A-aot-official: drew no frame in ten seconds", said.getvalue())


if __name__ == "__main__":
    unittest.main()
