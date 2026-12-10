"""Tests of capi_abi_check.py: python3 -m unittest discover -s scripts/release -p 'test_*.py'."""

import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import capi_abi_check as check  # noqa: E402

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
HEADER = open(os.path.join(ROOT, check.HEADER), encoding="utf-8").read()

BASE = """/* a header */
#ifndef FERROUI_H
#define FERROUI_H
#define FERRO_ABI_VERSION 1
#define FERRO_FLAG 4
typedef int32_t FerroStatus;
typedef int64_t (*FerroEventFn)(int64_t token, FerroHandle sender);
typedef struct {
  uint32_t layout;
  uint64_t *values;
} FerroTable;
#ifdef __cplusplus
extern "C" {
#endif
// The version.
int32_t ferro_abi_version(void);
FerroStatus ferro_set_f64(FerroHandle object,
                          uint32_t property,
                          double value);
#ifdef __cplusplus
}
#endif
#endif
"""


class AbiCheckTests(unittest.TestCase):
    def test_every_statement_of_the_header_is_a_declaration(self):
        found = check.declarations(HEADER)
        self.assertEqual(found["FERRO_ABI_VERSION"][0], "define")
        self.assertEqual(found["ferro_abi_version"], ("function", "int32_t(void)"))
        self.assertGreater(sum(1 for kind, _ in found.values() if kind == "function"), 500)

    def test_the_same_header_has_no_change(self):
        self.assertEqual(check.compare(HEADER, HEADER), ([], [], 1, 1))

    def test_an_addition_keeps_the_version(self):
        new = BASE.replace("int32_t ferro_abi_version(void);", "int32_t ferro_abi_version(void);\nvoid ferro_new(void);")
        additions, breaks, _, _ = check.compare(BASE, new)
        self.assertEqual((additions, breaks), (["ferro_new"], []))

    def test_a_renamed_parameter_and_other_spacing_are_no_change(self):
        new = BASE.replace("double value);", "double  new_value );").replace("int64_t token,", "int64_t t,")
        self.assertEqual(check.compare(BASE, new)[:2], ([], []))

    def test_changes_and_removals_break(self):
        changed = BASE.replace("double value);", "float value);")
        self.assertEqual(check.compare(BASE, changed)[1], ["changed function ferro_set_f64: FerroStatus(FerroHandle,uint32_t,double) -> FerroStatus(FerroHandle,uint32_t,float)"])
        removed = BASE.replace("#define FERRO_FLAG 4\n", "")
        self.assertEqual(check.compare(BASE, removed)[1], ["removed define FERRO_FLAG"])
        field = BASE.replace("uint64_t *values;", "uint64_t *values;\n  uint32_t more;")
        self.assertEqual(len(check.compare(BASE, field)[1]), 1, "a structure that grows is a break")

    def test_the_versions_are_read(self):
        raised = BASE.replace("#define FERRO_ABI_VERSION 1", "#define FERRO_ABI_VERSION 2")
        self.assertEqual(check.compare(BASE, raised)[2:], (1, 2))


class StrictTests(unittest.TestCase):
    """The strict rules (#2109): what each pair of versions and breaks is allowed."""

    def test_a_break_needs_the_version_raised_by_one(self):
        self.assertIsNotNone(check.verdict(["removed define FERRO_FLAG"], 1, 1))
        self.assertIsNone(check.verdict(["removed define FERRO_FLAG"], 1, 2))
        self.assertIsNotNone(check.verdict(["removed define FERRO_FLAG"], 1, 3))

    def test_additions_keep_the_version(self):
        self.assertIsNone(check.verdict([], 1, 1))
        self.assertIsNotNone(check.verdict([], 1, 2))

    def test_the_version_never_goes_down(self):
        self.assertIsNotNone(check.verdict([], 2, 1))
        self.assertIsNotNone(check.verdict(["removed define FERRO_FLAG"], 2, 1))

    def test_a_version_that_is_missing_fails(self):
        self.assertIsNotNone(check.verdict([], None, 1))

    def test_every_statement_of_the_header_is_read(self):
        self.assertEqual(check.unread_statements(HEADER), [])
        self.assertEqual(check.unread_statements(BASE), [])
        self.assertEqual(check.unread_statements(BASE + "\n__attribute__((weak));\n"), ["__attribute__((weak));"[:-1]])

    def test_a_changed_callback_signature_breaks(self):
        changed = BASE.replace("FerroHandle sender);", "FerroHandle sender, int64_t arg);")
        self.assertEqual(check.compare(BASE, changed)[1][0].split(":")[0], "changed function pointer FerroEventFn")

    def test_main_reports_a_raise_without_a_break(self):
        import subprocess
        import tempfile

        with tempfile.TemporaryDirectory() as folder:
            old, new = os.path.join(folder, "old.h"), os.path.join(folder, "new.h")
            with open(old, "w", encoding="utf-8") as stream:
                stream.write(BASE)
            with open(new, "w", encoding="utf-8") as stream:
                stream.write(BASE.replace("#define FERRO_ABI_VERSION 1", "#define FERRO_ABI_VERSION 2"))
            result = subprocess.run([sys.executable, check.__file__, old, new], capture_output=True, text=True)
            self.assertEqual(result.returncode, 1)
            self.assertIn("additions keep the version", result.stderr)
            result = subprocess.run([sys.executable, check.__file__, old, old], capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stderr)


if __name__ == "__main__":
    unittest.main()
