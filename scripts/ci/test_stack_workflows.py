"""Tests of scripts/ci/stack_workflows.py and of the pull request triggers of the workflows."""

import io
import re
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import stack_workflows as sw  # noqa: E402

WORKFLOWS = {p.name: p.read_text(encoding="utf-8") for p in sw.WORKFLOWS.glob("*.yml")}


class Globs(unittest.TestCase):
    def test_patterns(self):
        self.assertTrue(sw.matches(["src/Dock/**"], "src/Dock/a/b.rs"))
        self.assertFalse(sw.matches(["src/Dock/**"], "src/Docking/a.rs"))
        self.assertTrue(sw.matches(["samples/*.iOS/**"], "samples/Hello.iOS/main.rs"))
        self.assertFalse(sw.matches(["samples/*.iOS/**"], "samples/a/b.iOS/main.rs"))
        self.assertTrue(sw.matches(["src/FerroUI.Controls/rating_*"], "src/FerroUI.Controls/rating_control.rs"))
        self.assertTrue(sw.matches(["src/FerroUI.Designer*/**"], "src/FerroUI.Designer.Core/lib.rs"))
        self.assertTrue(sw.matches(["docs/porting/data/editor-*.json"], "docs/porting/data/editor-a.json"))

    def test_negation_and_order(self):
        ci = ["**", "!docs/**", "!**/*.md", "docs/porting/data/**"]
        self.assertTrue(sw.matches(ci, "src/a.rs"))
        self.assertFalse(sw.matches(ci, "docs/ci.md"))
        self.assertFalse(sw.matches(ci, "README.md"))
        self.assertFalse(sw.matches(ci, "src/x/README.md"))
        self.assertTrue(sw.matches(ci, "docs/porting/data/x.tsv"))


class Triggers(unittest.TestCase):
    def test_area_workflow(self):
        callable_, branches, paths = sw.triggers(WORKFLOWS["dock.yml"])
        self.assertTrue(callable_)
        self.assertEqual(branches, ["main"])
        self.assertIn("src/Dock/**", paths)

    def test_ci(self):
        callable_, branches, paths = sw.triggers(WORKFLOWS["ci.yml"])
        self.assertTrue(callable_)
        self.assertIsNone(branches)
        self.assertEqual(paths[:3], ["**", "!docs/**", "!**/*.md"])

    def test_lean_formal_verification(self):
        callable_, branches, paths = sw.triggers(WORKFLOWS["lean-formal-verification.yml"])
        self.assertTrue(callable_)
        self.assertIsNone(branches)
        self.assertEqual(paths, ["**"])

    def test_every_pull_request_workflow_follows_the_policy(self):
        """Every workflow started by pull requests: drafts skip (`ready_for_review` starts it), a
        concurrency group cancels superseded runs, and an area workflow (paths) is based on main
        and callable by stack-top.yml."""
        for name, text in WORKFLOWS.items():
            if not re.search(r"^  pull_request:", text, re.M) or name == "build-output-label.yml":
                continue
            with self.subTest(name=name):
                self.assertTrue("ready_for_review" in text, "ready_for_review starts the run of a draft")
                self.assertTrue(
                    re.search(r"(?m)^concurrency:\n(  #.*\n)*  group: .*\n(  #.*\n)*  cancel-in-progress: true", text),
                    "a newer run cancels the one before it")
                if name in ("ci.yml", "lean-formal-verification.yml", "stack-top.yml"):
                    continue
                callable_, branches, paths = sw.triggers(text)
                self.assertTrue(paths, "an area workflow has paths")
                self.assertEqual(branches, ["main"])
                self.assertTrue(callable_)
                self.assertTrue("uses: ./.github/actions/pr-gate" in text, "the jobs need the gate")

    def test_stack_top_calls_every_callable_workflow(self):
        top = WORKFLOWS["stack-top.yml"]
        called = set(re.findall(r"uses: \./\.github/workflows/(\S+)", top))
        callable_ = {
            name for name, text in WORKFLOWS.items()
            if sw.triggers(text)[0] and sw.triggers(text)[2] and name != "stack-top.yml"
        }
        self.assertEqual(called, callable_)
        for name in called:
            self.assertIn(f"' {name} '", top)


def plan(*args, **kwargs):
    return sw.plan(*args, log=io.StringIO(), **kwargs)


class Plan(unittest.TestCase):
    def test_a_lower_part_change_reaches_the_top(self):
        chosen = plan(WORKFLOWS, ["src/Dock/x.rs", "docs/ci.md"], ["src/Dock/x.rs"])
        self.assertIn("dock.yml", chosen)
        # ci.yml and lean-formal-verification.yml start by themselves on the own diff of the pull request.
        self.assertNotIn("ci.yml", chosen)
        self.assertNotIn("lean-formal-verification.yml", chosen)
        self.assertNotIn("ios.yml", chosen)

    def test_a_top_part_with_documentation_alone_calls_ci(self):
        chosen = plan(WORKFLOWS, ["src/iOS/x.rs", "docs/a.md"], ["docs/a.md"])
        self.assertIn("ci.yml", chosen)
        self.assertIn("ios.yml", chosen)
        self.assertNotIn("android.yml", chosen)

    def test_an_incomplete_list_calls_everything_callable(self):
        chosen = plan(WORKFLOWS, [], ["src/a.rs"], stack_incomplete=True)
        self.assertIn("vello.yml", chosen)
        self.assertNotIn("ci.yml", chosen)


if __name__ == "__main__":
    unittest.main()
