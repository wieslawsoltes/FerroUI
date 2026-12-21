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

    def test_the_function_table_grows_at_its_end_only(self):
        # FerroApi (#2111) is size-prefixed: fields appended at its end are an addition, anything
        # else that changes it is a break, and other structures do not grow at all.
        table = "typedef struct {\n  uint32_t size;\n  int32_t version;\n  int32_t (*abi_version)(void);\n} FerroApi;\n"
        base = BASE.replace("#ifdef __cplusplus", table + "#ifdef __cplusplus", 1)
        grown = base.replace("  int32_t (*abi_version)(void);\n} FerroApi;",
                             "  int32_t (*abi_version)(void);\n  void (*clear)(void);\n  int64_t (*count)(void);\n} FerroApi;")
        self.assertEqual(check.compare(base, grown)[:2], (["FerroApi (+2 fields at its end)"], []))
        inserted = base.replace("  int32_t version;\n", "  int32_t version;\n  void (*clear)(void);\n")
        self.assertEqual(len(check.compare(base, inserted)[1]), 1, "a field inserted before the end breaks")
        reordered = base.replace("  uint32_t size;\n  int32_t version;\n", "  int32_t version;\n  uint32_t size;\n")
        self.assertEqual(len(check.compare(base, reordered)[1]), 1, "reordered fields break")
        removed = base.replace("  int32_t (*abi_version)(void);\n", "")
        self.assertEqual(len(check.compare(base, removed)[1]), 1, "a removed field breaks")
        other = base.replace("} FerroApi;", "} FerroOther;")
        other_grown = grown.replace("} FerroApi;", "} FerroOther;")
        self.assertEqual(len(check.compare(other, other_grown)[1]), 1, "only FerroApi grows")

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


AREA = """/* The generated C ABI of an area. */
#ifndef FERROUI_SERIES_H
#define FERROUI_SERIES_H
#include "ferroui.h"
typedef struct FerroSeries {
    const void* data;
    int64_t count;
} FerroSeries;
#define FERRO_SERIES_KIND_LINE 0
#ifdef __cplusplus
extern "C" {
#endif
// Reads the values. UI thread only.
FerroStatus ferro_series_read(FerroHandle object, float* buffer, int64_t capacity);
#ifdef __cplusplus
}
#endif
#endif
"""
AREA_PATH = "src/FerroUI.CApi.Series/include/ferroui_series.h"


class HeadersTests(unittest.TestCase):
    """Every header of the C ABI, `ferroui.h` and those of the areas (#2107), against a commit."""

    def check(self, old, new):
        return check.compare_headers({check.HEADER: BASE, **old}, {check.HEADER: BASE, **new})

    def test_a_new_area_header_is_all_additions(self):
        additions, breaks, _, _ = self.check({}, {AREA_PATH: AREA})
        self.assertEqual(breaks, [])
        self.assertEqual(additions, ["FERRO_SERIES_KIND_LINE", "FerroSeries", "ferro_series_read"])

    def test_a_change_or_a_removal_in_an_area_header_breaks(self):
        changed = AREA.replace("int64_t capacity)", "int32_t capacity)")
        self.assertEqual(self.check({AREA_PATH: AREA}, {AREA_PATH: changed})[1],
                         ["changed function ferro_series_read: FerroStatus(FerroHandle,float*,int64_t) -> "
                          "FerroStatus(FerroHandle,float*,int32_t)"])
        removed = AREA.replace("#define FERRO_SERIES_KIND_LINE 0\n", "")
        self.assertEqual(self.check({AREA_PATH: AREA}, {AREA_PATH: removed})[1], ["removed define FERRO_SERIES_KIND_LINE"])
        field = AREA.replace("int64_t count;", "int64_t count;\n    int64_t token;")
        self.assertEqual(len(self.check({AREA_PATH: AREA}, {AREA_PATH: field})[1]), 1, "a structure that grows")

    def test_a_header_that_is_gone_breaks_with_all_its_declarations(self):
        self.assertEqual(len(self.check({AREA_PATH: AREA}, {})[1]), 3)

    def test_a_declaration_that_moves_between_headers_is_no_change(self):
        other = "src/FerroUI.CApi.Plot/include/ferroui_plot.h"
        self.assertEqual(self.check({AREA_PATH: AREA}, {other: AREA})[:2], ([], []))

    def test_the_version_is_the_one_of_ferroui_h(self):
        raised = BASE.replace("#define FERRO_ABI_VERSION 1", "#define FERRO_ABI_VERSION 2")
        result = check.compare_headers({check.HEADER: BASE, AREA_PATH: AREA},
                                       {check.HEADER: raised, AREA_PATH: AREA.replace("int64_t capacity)", "int32_t capacity)")})
        self.assertEqual(result[2:], (1, 2))
        self.assertIsNone(check.verdict(result[1], *result[2:]))

    def test_the_headers_of_a_commit_and_of_the_working_tree(self):
        import subprocess
        import tempfile

        with tempfile.TemporaryDirectory() as root:
            def write(path, text):
                full = os.path.join(root, path)
                os.makedirs(os.path.dirname(full), exist_ok=True)
                with open(full, "w", encoding="utf-8") as stream:
                    stream.write(text)

            def git(*args):
                subprocess.run(["git", "-C", root, *args], check=True, capture_output=True)

            write(check.HEADER, BASE)
            write(AREA_PATH, AREA)
            write("src/FerroUI.CApi.Series/notes.h.txt", "not a header")
            git("init", "-q")
            git("add", ".")
            git("-c", "user.name=test", "-c", "user.email=test@example.com", "commit", "-q", "-m", "base")
            self.assertEqual(check.headers_at("HEAD", root), [AREA_PATH, check.HEADER])
            write(AREA_PATH, AREA.replace("int64_t capacity)", "int32_t capacity)"))
            write("src/FerroUI.CApi.Plot/include/ferroui_plot.h", AREA.replace("series", "plot").replace("SERIES", "PLOT")
                  .replace("FerroSeries", "FerroPlot"))
            old, new = check.check_git("HEAD", root)
            self.assertEqual(sorted(old), [AREA_PATH, check.HEADER])
            self.assertEqual(len(new), 3)
            additions, breaks, _, _ = check.compare_headers(old, new)
            self.assertEqual(additions, ["FERRO_PLOT_KIND_LINE", "FerroPlot", "ferro_plot_read"])
            self.assertEqual(len(breaks), 1)
            result = subprocess.run([sys.executable, check.__file__, "--git", "HEAD"], capture_output=True, text=True, cwd=root)
            self.assertEqual(result.returncode, 1)
            self.assertIn("changed function ferro_series_read", result.stdout)
            self.assertIn("without raising FERRO_ABI_VERSION", result.stderr)


if __name__ == "__main__":
    unittest.main()
