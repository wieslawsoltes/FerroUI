"""Tests of the PDFium patch checks (`apply_patch.py`) and the revision file."""

import os
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import apply_patch  # noqa: E402
from pdfium_revision import patch_files, read_revision  # noqa: E402


class RevisionTests(unittest.TestCase):
    def test_the_revision_file_names_a_branch_a_commit_and_a_release(self):
        revision = read_revision()
        self.assertTrue(revision["branch"].startswith("chromium/"))
        self.assertEqual(40, len(revision["commit"]))
        self.assertTrue(revision["release"].startswith("pdfium-"))

    def test_a_short_commit_is_refused(self):
        with tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False) as handle:
            handle.write("branch=chromium/1\ncommit=abc\nrelease=pdfium-1\n")
        try:
            with self.assertRaises(ValueError):
                read_revision(handle.name)
        finally:
            os.unlink(handle.name)


class ReadOnlyTests(unittest.TestCase):
    def test_the_patches_of_the_repository_are_read_only(self):
        patches = patch_files()
        self.assertTrue(patches)
        for patch in patches:
            with open(patch, encoding="utf-8") as handle:
                self.assertEqual([], apply_patch.verify_read_only(handle.read(), patch))

    def test_a_removed_line_is_refused(self):
        diff = (
            "diff --git a/fpdfsdk/BUILD.gn b/fpdfsdk/BUILD.gn\n"
            "--- a/fpdfsdk/BUILD.gn\n+++ b/fpdfsdk/BUILD.gn\n@@ -1,2 +1,2 @@\n"
            '-    "fpdf_view.cpp",\n+    "fpdf_ferroui.cpp",\n'
        )
        problems = apply_patch.verify_read_only(diff)
        self.assertTrue(any("removes a line" in problem for problem in problems))

    def test_a_change_of_another_file_is_refused(self):
        diff = (
            "diff --git a/core/fpdfapi/page/cpdf_page.cpp b/core/fpdfapi/page/cpdf_page.cpp\n"
            "--- a/core/fpdfapi/page/cpdf_page.cpp\n+++ b/core/fpdfapi/page/cpdf_page.cpp\n"
            "@@ -1 +1,2 @@\n context\n+int x;\n"
        )
        problems = apply_patch.verify_read_only(diff)
        self.assertTrue(any("may not touch" in problem for problem in problems))

    def test_a_build_file_may_only_list_the_new_files(self):
        diff = (
            "diff --git a/BUILD.gn b/BUILD.gn\n--- a/BUILD.gn\n+++ b/BUILD.gn\n@@ -1 +1,2 @@\n"
            ' context\n+  defines += [ "X" ]\n'
        )
        problems = apply_patch.verify_read_only(diff)
        self.assertTrue(any("more than the new files" in problem for problem in problems))

    def test_the_new_files_may_add_anything(self):
        diff = (
            "diff --git a/public/fpdf_ferroui.h b/public/fpdf_ferroui.h\nnew file mode 100644\n"
            "--- /dev/null\n+++ b/public/fpdf_ferroui.h\n@@ -0,0 +1,2 @@\n+#ifndef X\n+#endif\n"
        )
        self.assertEqual([], apply_patch.verify_read_only(diff))


class ApplyTests(unittest.TestCase):
    """The patch applies to the two build files it extends, as they are at the pinned commit."""

    def test_the_patch_applies_once_and_is_then_recognised(self):
        if subprocess.run(["git", "--version"], capture_output=True).returncode != 0:
            self.skipTest("git is not available")
        patch = patch_files()[0]
        with open(patch, encoding="utf-8") as handle:
            text = handle.read()
        with tempfile.TemporaryDirectory() as directory:
            subprocess.run(["git", "init", "-q", directory], check=True)
            # The context of the BUILD.gn hunks, reconstructed from the patch itself.
            for path, lines in _context_files(text).items():
                full = os.path.join(directory, path)
                os.makedirs(os.path.dirname(full), exist_ok=True)
                with open(full, "w", encoding="utf-8") as handle:
                    handle.write("".join(lines))
            os.makedirs(os.path.join(directory, "public"), exist_ok=True)
            self.assertEqual(0, apply_patch.main([directory, "--any-revision"]))
            self.assertTrue(os.path.exists(os.path.join(directory, "fpdfsdk", "fpdf_ferroui.cpp")))
            # Applied again: recognised, nothing changes.
            self.assertEqual(0, apply_patch.main([directory, "--any-revision"]))


def _context_files(text):
    """The pre-image of each modified file of a diff, from its hunks' context and removed lines."""
    files, current, new_file = {}, None, False
    for line in text.splitlines(keepends=True):
        if line.startswith("diff --git "):
            current = line.split()[-1][2:]
            new_file = False
            continue
        if line.startswith("new file mode"):
            new_file = True
            continue
        if current is None or new_file or line.startswith(("---", "+++", "index ", "@@")):
            continue
        if line.startswith(" ") or line.startswith("-"):
            files.setdefault(current, []).append(line[1:])
    return files


if __name__ == "__main__":
    unittest.main()
