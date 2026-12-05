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


if __name__ == "__main__":
    unittest.main()
