"""Tests of capi_conventions.py: python3 -m unittest discover -s scripts/release -p 'test_*.py'."""

import contextlib
import io
import json
import os
import re
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import capi_conventions as conventions  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]

HEADER = """#ifndef FERROUI_H
#define FERROUI_H
// The version.
#define FERRO_ABI_VERSION 1
// Not found.
#define FERRO_NOT_FOUND -5
// The result of a call.
typedef int32_t FerroStatus;
// A handler, with its token.
typedef int64_t (*FerroEventFn)(int64_t token, int64_t arg);
#ifdef __cplusplus
extern "C" {
#endif  // __cplusplus
%s
#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus
#endif  /* FERROUI_H */
"""


def declarations(text):
    found, unread = conventions.read_header(HEADER % text)
    assert not unread, unread
    return found


def findings(text):
    header = HEADER % text
    found, _ = conventions.read_header(header)
    return {(finding.name, finding.rule) for finding in conventions.lint_all(found, conventions.error_codes(header))}


GOOD = """// Sets a number. UI thread only.
FerroStatus ferro_value_set(int64_t object, double value);"""


class LintTests(unittest.TestCase):
    def test_a_function_that_follows_every_rule_has_no_finding(self):
        self.assertEqual(findings(GOOD), set())

    def test_a_function_without_a_comment(self):
        self.assertIn(("ferro_value_set", "doc"), findings("FerroStatus ferro_value_set(int64_t object);"))

    def test_the_thread_is_named(self):
        self.assertIn(("ferro_value_set", "threading"), findings("// Sets a number.\nFerroStatus ferro_value_set(int64_t object);"))
        self.assertEqual(findings("// Sets a number. Any thread.\nFerroStatus ferro_value_set(int64_t object);"), set())

    def test_a_value_result_says_what_a_failure_returns(self):
        self.assertIn(("ferro_value_get", "status"), findings("// A number. UI thread only.\ndouble ferro_value_get(int64_t object);"))
        for said in ("`0` on a failure, recorded", "a negative status", "Never fails", "[`FERRO_NOT_FOUND`] when none"):
            text = f"// A number; {said}. UI thread only.\ndouble ferro_value_get(int64_t object);"
            self.assertEqual(findings(text), set(), said)

    def test_a_handle_says_whether_it_is_counted(self):
        text = "// A child, or `0` on a failure. UI thread only.\nFerroHandle ferro_panel_child(int64_t index);"
        self.assertIn(("ferro_panel_child", "ownership"), findings(text))
        counted = text.replace("A child,", "A child with one reference counted,")
        self.assertEqual(findings(counted), set())

    def test_a_pointer_says_who_owns_it(self):
        text = "// The text, never fails. UI thread only.\nconst char *ferro_value_text(void);"
        self.assertIn(("ferro_value_text", "ownership"), findings(text))
        owned = text.replace("The text,", "The text, owned by the library until the next call,")
        self.assertEqual(findings(owned), set())

    def test_strings_come_with_lengths(self):
        text = "// Sets a text. UI thread only.\nFerroStatus ferro_value_set_text(int64_t object, const char *text);"
        self.assertIn(("ferro_value_set_text", "string-length"), findings(text))
        sized = text.replace("const char *text)", "const char *text, int64_t length)")
        self.assertEqual(findings(sized), set())
        bytes_ = "// Commits bytes. UI thread only.\nFerroStatus ferro_frame_put(const uint8_t *data, double scale);"
        self.assertIn(("ferro_frame_put", "string-length"), findings(bytes_))

    def test_out_parameters_come_last(self):
        text = "// Reads. UI thread only.\nFerroStatus ferro_value_read(int64_t object, double *result, int64_t flags);"
        self.assertIn(("ferro_value_read", "out-last"), findings(text))
        last = "// Reads. UI thread only.\nFerroStatus ferro_value_read(int64_t object, int64_t flags, double *result);"
        self.assertEqual(findings(last), set())
        buffer = ("// Reads. UI thread only.\nFerroStatus ferro_value_read(int64_t object, char *buffer, int64_t capacity, "
                  "int64_t *length);")
        self.assertEqual(findings(buffer), set(), "a buffer, its capacity and then its length")

    def test_a_buffer_of_any_element_type_may_have_its_capacity_next(self):
        for buffer in ("float* buffer", "double *values", "int64_t *items", "uint8_t *pixels", "FerroHandle *handles"):
            text = (f"// Reads into a buffer of the caller. UI thread only.\n"
                    f"FerroStatus ferro_series_read(int64_t object, {buffer}, int64_t capacity, int64_t *length);")
            self.assertEqual(findings(text), set(), buffer)
            counted = text.replace("int64_t capacity", "int64_t count")
            self.assertEqual(findings(counted), set(), f"{buffer}, count")
        flags = "// Reads. UI thread only.\nFerroStatus ferro_series_read(float* buffer, int64_t flags);"
        self.assertIn(("ferro_series_read", "out-last"), findings(flags), "an integer that is not the size of the buffer")
        late = ("// Reads. UI thread only.\n"
                "FerroStatus ferro_series_read(float* buffer, int64_t capacity, double scale);")
        self.assertIn(("ferro_series_read", "out-last"), findings(late), "a value after the buffer and its capacity")

    def test_callbacks_carry_user_data(self):
        text = "// A callback.\ntypedef void (*FerroTickFn)(double elapsed);"
        self.assertIn(("FerroTickFn", "callback-user-data"), findings(text))
        self.assertEqual(findings("// A callback.\ntypedef void (*FerroTickFn)(void *data, double elapsed);"), set())
        self.assertEqual(findings("// A callback.\ntypedef void (*FerroTickFn)(int64_t token, double elapsed);"), set())

    def test_names(self):
        self.assertIn(("ferro_create", "naming"), findings("// Creates. UI thread only.\nFerroStatus ferro_create(int64_t type);"))
        self.assertIn(("ferro_Value_set", "naming"), findings("// Sets. UI thread only.\nFerroStatus ferro_Value_set(int64_t object);"))
        self.assertIn(("FerroTick", "naming"), findings("// A callback.\ntypedef void (*FerroTick)(void *data);"))
        self.assertIn(("Ticks", "naming"), findings("typedef int64_t Ticks;"))

    def test_the_header_is_read_whole(self):
        kinds = {declaration.name: declaration.kind for declaration in declarations(GOOD)}
        self.assertEqual(
            kinds,
            {"FERRO_ABI_VERSION": "constant", "FERRO_NOT_FOUND": "constant", "FerroStatus": "type",
             "FerroEventFn": "callback", "ferro_value_set": "function"},
        )
        text = (ROOT / conventions.HEADER).read_text(encoding="utf-8")
        found, unread = conventions.read_header(text)
        self.assertEqual(unread, [])
        self.assertGreater(sum(1 for declaration in found if declaration.kind == "function"), 500)

    def test_the_model_is_linted_like_the_header(self):
        model = {"abi": {"functions": [
            {"name": "ferro_value_set_text", "returns": "status", "doc": "Sets. UI thread only.",
             "params": [{"name": "text", "type": "utf8"}, {"name": "flags", "type": "f64"}]},
            {"name": "ferro_value_read", "returns": "status", "doc": "Reads. UI thread only.",
             "params": [{"name": "result", "type": "out_f64"}, {"name": "flags", "type": "i64"}]},
        ]}, "classes": [{"name": "ferro_button_click", "generated": True, "returns": "i64", "doc": "Clicks.", "params": []}]}
        found = {(finding.name, finding.rule) for finding in conventions.lint_all(conventions.read_model(model))}
        self.assertEqual(
            found,
            {("ferro_value_set_text", "string-length"), ("ferro_value_read", "out-last"),
             ("ferro_button_click", "threading"), ("ferro_button_click", "status")},
        )


class BaselineTests(unittest.TestCase):
    FINDING = conventions.Finding("ferro_create", "naming", "a function is ferro_<area>_<verb>")

    def test_a_listed_finding_is_kept(self):
        baseline = {"entries": [{"name": "ferro_create", "rules": ["naming"], "reason": "a core verb"}]}
        self.assertEqual(conventions.apply_baseline([self.FINDING], baseline), ([], []))

    def test_an_entry_needs_a_reason_and_a_known_rule(self):
        _, problems = conventions.apply_baseline([self.FINDING], {"entries": [{"name": "ferro_create", "rules": ["naming"]}]})
        self.assertEqual(len(problems), 1)
        _, problems = conventions.apply_baseline([], {"entries": [{"name": "x", "rules": ["speed"], "reason": "r"}]})
        self.assertTrue(any("unknown rule" in problem for problem in problems))

    def test_an_entry_that_finds_nothing_fails(self):
        baseline = {"entries": [{"name": "ferro_create", "rules": ["naming"], "reason": "a core verb"}]}
        _, problems = conventions.apply_baseline([], baseline)
        self.assertTrue(problems and "no longer found" in problems[0])

    def test_a_finding_that_is_not_listed_stays(self):
        self.assertEqual(conventions.apply_baseline([self.FINDING], {"entries": []})[0], [self.FINDING])


class CoreTests(unittest.TestCase):
    def setUp(self):
        self.header = declarations(GOOD + "\n// An entry. Never fails. Any thread.\nint64_t ferro_type_button(void);")
        self.core = {"functions": ["ferro_value_set"], "types": ["FerroStatus", "FerroEventFn"],
                     "constants": ["FERRO_ABI_VERSION", "FERRO_NOT_FOUND"]}
        self.files = {
            Path("values.rs"): '#[no_mangle]\npub extern "C" fn ferro_value_set(object: i64, value: f64) -> FerroStatus {}\n'
                               "pub const FERRO_ABI_VERSION: i32 = 1;\npub const FERRO_NOT_FOUND: i32 = -5;\n",
            Path("api_types.rs"): '// @generated by a test: do not edit.\n#[no_mangle]\npub extern "C" fn ferro_type_button() -> i64 {}\n',
        }

    def test_hand_written_and_generated_apart(self):
        self.assertEqual(conventions.check_core(self.core, self.header, self.files, []), [])

    def test_generated_output_may_not_declare_a_hand_written_name(self):
        self.files[Path("api_types.rs")] += '#[no_mangle]\npub extern "C" fn ferro_value_set() -> i64 {}\n'
        problems = conventions.check_core(self.core, self.header, self.files, [])
        self.assertTrue(any("generated output declares it" in problem for problem in problems), problems)

    def test_a_generated_model_entry_may_not_shadow_the_core(self):
        model = conventions.read_model({"abi": {"functions": []}, "classes": [
            {"name": "ferro_value_set", "generated": True, "params": [], "returns": "status", "doc": "x"}]})
        problems = conventions.check_core(self.core, self.header, self.files, model)
        self.assertTrue(any("generated entry" in problem for problem in problems), problems)

    def test_a_new_hand_written_function_is_added_to_the_core(self):
        header = declarations(GOOD + "\n// Gets. Never fails. UI thread only.\ndouble ferro_value_get(int64_t object);")
        files = {Path("values.rs"): self.files[Path("values.rs")] + '#[no_mangle]\npub extern "C" fn ferro_value_get() -> f64 {}\n'}
        problems = conventions.check_core(self.core, header, files, [])
        self.assertEqual(problems, ["ferro_value_get: a function of the header in neither bindings/model/hand-written.json "
                                    "nor a generated file (add a hand-written one to the core)"])

    def test_a_core_name_that_is_gone_or_twice(self):
        self.core["functions"] += ["ferro_value_gone", "ferro_value_set"]
        problems = conventions.check_core(self.core, self.header, self.files, [])
        self.assertIn("ferro_value_gone: listed in bindings/model/hand-written.json but not declared in "
                      "src/FerroUI.CApi/include/ferroui.h", problems)
        self.assertIn("ferro_value_set: listed twice in bindings/model/hand-written.json", problems)


def check(root):
    """`conventions.check` with its report kept out of the output of the tests."""
    with contextlib.redirect_stdout(io.StringIO()):
        return conventions.check(root)


def copy_core(root):
    """The header, the model, the core list and the baseline of the checkout, and its core crate
    (`src/FerroUI.CApi`), into `root`. The area crates of the checkout are not copied, so the names
    of the core list that only they declare (the views of `src/FerroUI.CApi.Base/memory.rs`) are
    left out of the copy of the list."""
    for path in (conventions.HEADER, conventions.MODEL, conventions.CORE, conventions.BASELINE):
        (root / path).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(ROOT / path, root / path)
    shutil.copytree(ROOT / conventions.CRATE, root / conventions.CRATE, dirs_exist_ok=True,
                    ignore=shutil.ignore_patterns("include", "tests", "benches"))
    header = (ROOT / conventions.HEADER).read_text(encoding="utf-8")
    core = json.loads((ROOT / conventions.CORE).read_text(encoding="utf-8"))
    for section in conventions.CORE_SECTIONS:
        core[section] = [entry for entry in core.get(section, [])
                         if re.search(rf"\b{re.escape(entry if isinstance(entry, str) else entry['name'])}\b", header)]
    (root / conventions.CORE).write_text(json.dumps(core, indent=2) + "\n", encoding="utf-8")


class AreaTests(unittest.TestCase):
    """The headers and the generated files of the crates of the areas (#2107)."""

    def make(self, folder, area_header, area_rust):
        root = Path(folder)
        copy_core(root)
        area = root / "src" / "FerroUI.CApi.Series"
        (area / "include").mkdir(parents=True)
        (area / "Cargo.toml").write_text('[package]\nname = "ferroui-capi-series"\n', encoding="utf-8")
        (area / "include" / "ferroui_series.h").write_text(area_header, encoding="utf-8")
        (area / "generated.rs").write_text(area_rust, encoding="utf-8")
        return root

    HEADER = """/* The generated C ABI of an area. */
#ifndef FERROUI_SERIES_H
#define FERROUI_SERIES_H
#include "ferroui.h"
#ifdef __cplusplus
extern "C" {
#endif
// Reads the values into a buffer of the caller. UI thread only.
FerroStatus ferro_series_read(FerroHandle object, float* buffer, int64_t capacity, int64_t* length);
#ifdef __cplusplus
}
#endif
#endif
"""
    RUST = '// @generated by a test: do not edit.\n#[no_mangle]\npub extern "C" fn ferro_series_read() -> i32 { 0 }\n'

    def test_a_generated_area_that_follows_the_rules_passes(self):
        with tempfile.TemporaryDirectory() as folder:
            self.assertEqual(check(self.make(folder, self.HEADER, self.RUST)), 0)

    def test_the_header_of_an_area_is_linted(self):
        bad = self.HEADER.replace("// Reads the values into a buffer of the caller. UI thread only.\n", "")
        with tempfile.TemporaryDirectory() as folder:
            root = self.make(folder, bad, self.RUST)
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                self.assertEqual(conventions.check(root), 1)
            self.assertIn("ferro_series_read: doc", out.getvalue())

    def test_what_only_an_area_header_declares_is_generated(self):
        header = self.HEADER.replace("#ifdef __cplusplus\nextern", "/* The members of an enumeration. */\n"
                                     "#define FERRO_SERIES_KIND_LINE 0\n#ifdef __cplusplus\nextern")
        with tempfile.TemporaryDirectory() as folder:
            self.assertEqual(check(self.make(folder, header, self.RUST)), 0)

    def test_a_hand_written_function_of_an_area_is_in_the_core(self):
        with tempfile.TemporaryDirectory() as folder:
            root = self.make(folder, self.HEADER, "// @generated by a test: do not edit.\n")
            (root / "src" / "FerroUI.CApi.Series" / "memory.rs").write_text(
                '#[no_mangle]\npub extern "C" fn ferro_series_read() -> i32 { 0 }\n', encoding="utf-8")
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                self.assertEqual(conventions.check(root), 1)
            self.assertIn("ferro_series_read: a function of the header in neither", out.getvalue())

    def test_an_area_may_not_declare_a_hand_written_name(self):
        rust = self.RUST + '#[no_mangle]\npub extern "C" fn ferro_set_f64() -> i32 { 0 }\n'
        with tempfile.TemporaryDirectory() as folder:
            root = self.make(folder, self.HEADER, rust)
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                self.assertEqual(conventions.check(root), 1)
            self.assertIn("ferro_set_f64: hand-written, and generated output declares it", out.getvalue())


class CheckoutTests(unittest.TestCase):
    def test_the_checkout_passes(self):
        self.assertEqual(check(ROOT), 0)

    def test_a_new_function_that_breaks_a_rule_fails_the_checkout(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            copy_core(root)
            header = root / conventions.HEADER
            text = header.read_text(encoding="utf-8").replace(
                '}  // extern "C"', '// Reads a text.\nFerroStatus ferro_value_read(char *buffer, int64_t flags);\n\n}  // extern "C"'
            )
            header.write_text(text, encoding="utf-8")
            self.assertEqual(check(root), 1)
            model = json.loads((root / conventions.MODEL).read_text(encoding="utf-8"))
            model["abi_version"] = 2
            (root / conventions.MODEL).write_text(json.dumps(model), encoding="utf-8")
            self.assertEqual(check(root), 1)


if __name__ == "__main__":
    unittest.main()
