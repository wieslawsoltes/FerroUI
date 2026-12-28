#!/usr/bin/env python3
"""Tests of the generators of the bindings: the API model (`generate_api_model.py`), its C++
backend (`generate_cpp_bindings.py`), its Osprey
backend (`generate_osprey_bindings.py`) and the selection of an application they share with the
generator of its library (`ferroui_selection.py`).

    python3 scripts/test_generate_bindings.py

Standard library only; it reads the sources and the generated files of the repository and
writes nothing.
"""

import glob
import importlib.util
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest

SCRIPTS = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, SCRIPTS)


def load(name):
    spec = importlib.util.spec_from_file_location(name, os.path.join(SCRIPTS, f"{name}.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


import ferroui_selection  # noqa: E402

MODEL = load("generate_api_model")
OSPREY = load("generate_osprey_bindings")
CPP = load("generate_cpp_bindings")
GO = load("generate_go_bindings")
DART = load("generate_dart_bindings")
CSHARP = load("generate_csharp_bindings")
PYTHON = load("generate_python_bindings")
SWIFT = load("generate_swift_bindings")
ZIG = load("generate_zig_bindings")
LEAN4 = load("generate_lean4_bindings")
LUA = load("generate_lua_bindings")
BLOOD = load("generate_blood_bindings")
sys.path.insert(0, os.path.join(SCRIPTS, "capi"))
_collect = importlib.util.spec_from_file_location("collect_manifest", os.path.join(SCRIPTS, "capi", "collect_manifest.py"))
COLLECT = importlib.util.module_from_spec(_collect)
_collect.loader.exec_module(COLLECT)


class ModelTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.document, cls.tables = MODEL.build()

    def test_names_are_words(self):
        self.assertEqual(MODEL.words("FontSize"), ["font", "size"])
        self.assertEqual(MODEL.words("IsHitTestVisible"), ["is", "hit", "test", "visible"])
        self.assertEqual(MODEL.words("Grid.Row"), ["grid", "row"])

    def test_value_kinds(self):
        model = MODEL.meta.Model()
        model.enums["ClickMode"] = {"members": [], "crate": "", "doc": ""}
        self.assertEqual(MODEL.value_of(model, "f64")["kind"], "number")
        self.assertEqual(MODEL.value_of(model, "Option<String>")["kind"], "string")
        self.assertEqual(MODEL.value_of(model, "ClickMode")["kind"], "enum")
        self.assertEqual(MODEL.value_of(model, "Option<Ref<Control>>")["kind"], "object")
        self.assertEqual(MODEL.value_of(model, "Option<BoxedValue>")["kind"], "content")
        self.assertEqual(MODEL.value_of(model, "Thickness")["kind"], "parsed")
        self.assertEqual(MODEL.value_of(model, "Option<Rc<dyn ICommand>>")["kind"], "unsupported")

    def test_ids_are_the_order_of_the_tables(self):
        types, properties, events, fingerprint = self.tables
        for key, table in (("classes", types), ("properties", properties), ("events", events)):
            for entry in self.document[key]:
                self.assertEqual(entry["id"], table.index(entry["name"]) + 1, entry["name"])
            ids = [entry["id"] for entry in self.document[key]]
            self.assertEqual(ids, sorted(ids), key)
        self.assertEqual(self.document["fingerprint"], fingerprint)

    def test_the_id_tables_only_grow(self):
        names = ["A", "C"]
        self.assertEqual(MODEL.extend_table(names, {"C", "B", "A", "D"}), ["A", "C", "B", "D"])
        self.assertEqual(MODEL.table_text("types", ["A", "B"]).splitlines()[1:], ["1\tA", "2\tB"])

    def test_format_2_commits_only_the_generated_abi(self):
        self.assertEqual(self.document["format"], 2)
        # What the generated ABI does not depend on is not in the committed model.
        self.assertNotIn("crates", self.document)
        self.assertNotIn("coverage", self.document)
        self.assertFalse(os.path.isdir(os.path.join(MODEL.ROOT, "bindings", "model", "crates")))
        tables = sorted(os.listdir(os.path.join(MODEL.ROOT, "bindings", "model", "ids")))
        self.assertIn("ferroui_controls.txt", tables)
        self.assertIn("ferroui_view.txt", tables)
        self.assertNotIn("ferroui_build.txt", tables, "a crate with no generated item has no ID table")
        header = MODEL.meta.read(os.path.join(MODEL.ROOT, "src", "FerroUI.CApi.Controls", "include", "ferroui_controls.h"))
        self.assertNotIn("Defines the `ClickMode` property", header, "doc comments of the framework stay out")

    def test_the_areas_list_their_generated_functions(self):
        areas = {area["name"]: area for area in self.document["generated_areas"]}
        self.assertEqual(areas["controls"]["crate"], "ferroui-capi-controls")
        self.assertEqual(areas["controls"]["feature"], "area-controls")
        self.assertEqual(areas["controls"]["uses"], ["base"])
        self.assertIn("ferro_border_set_border_thickness", areas["controls"]["functions"])
        self.assertIn("FerroBaseThickness", areas["base"]["structs"])
        header = {f["name"] for f in self.document["abi"]["functions"]}
        # The generated functions are in the headers of their areas, not in ferroui.h.
        self.assertNotIn("ferro_border_set_border_thickness", header)

    def test_the_model_knows_the_controls_of_the_samples(self):
        classes = {c["name"]: c for c in self.document["classes"]}
        self.assertTrue(classes["Button"]["creatable"])
        self.assertEqual(classes["StackPanel"]["children"], "children")
        self.assertEqual(classes["Button"]["children"], "content")
        self.assertEqual(classes["Border"]["children"], "child")
        properties = {p["name"]: p for p in self.document["properties"]}
        self.assertIn("Grid.Row", properties)
        self.assertEqual(properties["Grid.Row"]["declarations"][0]["kind"], "attached")
        events = {e["name"]: e for e in self.document["events"]}
        self.assertEqual(events["TextChanged"]["value_property"], "Text")
        self.assertTrue(any(d["raisable"] for d in events["Click"]["declarations"]))
        enums = {e["name"]: e for e in self.document["enums"]}
        self.assertEqual([m["name"] for m in enums["Orientation"]["members"]], ["Horizontal", "Vertical"])

    def test_the_abi_comes_from_the_header(self):
        functions = {f["name"]: f for f in self.document["abi"]["functions"]}
        self.assertEqual(functions["ferro_set_f64"]["params"][2], {"name": "value", "type": "f64"})
        self.assertEqual(functions["ferro_frame_commit"]["returns"], "status")
        self.assertIn("ferro_api_fingerprint", functions)
        statuses = {s["name"]: s["value"] for s in self.document["abi"]["statuses"]}
        self.assertEqual(statuses["FERRO_WRONG_THREAD"], -7)

    def test_the_frame_layout_matches_the_library(self):
        source = MODEL.meta.read(os.path.join(MODEL.ROOT, "src", "FerroUI.CApi", "frame.rs"))
        for record in self.document["frame"]["records"]:
            constant = re.search(r"pub\(crate\) const OP_" + record["name"].upper() + r": u32 = (\d+);", source)
            self.assertIsNotNone(constant, record["name"])
            self.assertEqual(int(constant.group(1)), record["op"], record["name"])
            self.assertIn(f"pub extern \"C\" fn {record['writer']}(", source.replace("unsafe extern", "extern"))

    def test_the_model_has_one_line_for_a_function_that_computes(self):
        document = {"format": 2, "pure": [{"path": "a::B::c", "body": [["return", 1]]}]}
        text = MODEL.document_text(document)
        self.assertEqual(json.loads(text), document)
        self.assertIn('\n  {"path":"a::B::c","body":[["return",1]]}\n', text)
        self.assertEqual(json.loads(MODEL.document_text({"format": 2})), {"format": 2, "pure": []})

    def test_the_generated_files_are_up_to_date(self):
        text = MODEL.document_text(self.document)
        self.assertEqual(MODEL.meta.read(MODEL.MODEL), text,
                         "bindings/model/ferroui-api.json is stale: python3 scripts/generate_api_model.py")
        self.assertEqual(MODEL.meta.read(MODEL.ID_TABLE), MODEL.id_table(*self.tables),
                         "src/FerroUI.CApi/api_ids.rs is stale: python3 scripts/generate_api_model.py")


class CppTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        with open(CPP.MODEL, encoding="utf-8") as file:
            cls.model = json.load(file)
        cls.text = CPP.generate(cls.model)

    def test_names_follow_cpp(self):
        self.assertEqual(CPP.snake(["font", "size"]), "font_size")
        self.assertEqual(CPP.safe("template"), "template_")
        self.assertEqual(CPP.safe("handle"), "handle_")
        self.assertEqual(CPP.safe("font_size"), "font_size")

    def test_accessors_chain_and_call_constants(self):
        self.assertRegex(self.text, r"double font_size\(\) const \{ return detail::get_f64\(this->handle\(\), \d+\); \}")
        self.assertRegex(self.text, r"Self& font_size\(double value_\) \{ detail::check\(ferro_set_f64\(this->handle\(\), \d+, value_\)\); return this->self\(\); \}")
        self.assertNotIn("ferro_property_id(", self.text, "no name is looked up at run time")
        self.assertIn("class Button final : public ButtonApi<Button>", self.text)
        self.assertIn("static void set_row(const Object& target, std::int64_t value_)", self.text)
        self.assertIn("Self& on_click(Handler&& handler)", self.text)

    def test_a_selection_has_its_classes_and_their_bases(self):
        text = CPP.generate(self.model, {"classes": ["Button"]})
        self.assertIn("class Button final", text)
        self.assertIn("class ContentControl final", text, "a base of the class")
        self.assertNotIn("class Grid final", text)
        self.assertIn("ferro_type_button();", text)

    def test_the_generated_files_are_up_to_date(self):
        for directory, manifest_path in CPP.targets():
            manifest = None
            if manifest_path:
                with open(manifest_path, encoding="utf-8") as file:
                    manifest = json.load(file)
            with open(os.path.join(directory, CPP.FILE), encoding="utf-8") as file:
                self.assertEqual(file.read(), CPP.generate(self.model, manifest),
                                 f"{directory} is stale: python3 scripts/generate_cpp_bindings.py")

    @unittest.skipUnless(shutil.which("c++"), "no C++ compiler")
    def test_every_accessor_compiles(self):
        # A member of a class template is checked when it is instantiated.
        lines = ['#include "ferroui.hpp"']
        lines += [f"template class ferroui::{c['name']}Api<ferroui::{c['name']}>;" for c in self.model["classes"]]
        with tempfile.TemporaryDirectory() as directory:
            source = os.path.join(directory, "all.cpp")
            with open(source, "w", encoding="utf-8") as file:
                file.write("\n".join(lines) + "\n")
            include = os.path.join(MODEL.ROOT, "src", "FerroUI.CApi", "include")
            result = subprocess.run(["c++", "-std=c++17", "-fsyntax-only", f"-I{CPP.OUT}", f"-I{include}", source],
                                    capture_output=True, text=True, check=False)
        self.assertEqual(result.returncode, 0, result.stderr[:2000])

    def test_full_abi_surface_and_lazy_trimming(self):
        abi_dir = os.path.join(CPP.OUT, "abi")
        headers = sorted(p for p in os.listdir(abi_dir) if p.endswith(".hpp"))
        self.assertGreaterEqual(len(headers), 25)
        parts = []
        for h in headers:
            with open(os.path.join(abi_dir, h), encoding="utf-8") as fh:
                parts.append(fh.read())
        combined = "\n".join(parts)
        for fn in self.model["abi"]["functions"]:
            self.assertIn(fn["name"], combined, f"missing C ABI function {fn['name']} in C++ abi/*.hpp")
        with open(os.path.join(abi_dir, "drawing.hpp"), encoding="utf-8") as fh:
            drawing_hpp = fh.read()
        self.assertIn("resolve_cached<decltype(&::ferro_draw_linear_gradient)>", drawing_hpp)
        self.assertIn("class SignalTable", self.text)
        self.assertIn("class BatchScope", self.text)
        self.assertIn("class FrameEncoder", self.text)


class OspreyTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.files, cls.counts = OSPREY.outputs()
        cls.text = dict(cls.files)

    def test_names_follow_osprey(self):
        self.assertEqual(OSPREY.camel(["font", "size"]), "fontSize")
        self.assertEqual(OSPREY.pascal(["vertical", "alignment"]), "VerticalAlignment")
        self.assertEqual(OSPREY.safe("match", "Of"), "matchOf")

    def test_setters_chain_and_call_constants(self):
        objects = self.text["objects.osp"]
        self.assertRegex(objects, r"// fontSize\(object: int, value: float\) -> int: sets FontSize")
        self.assertRegex(objects, r"fn fontSize\(object, value\) = \{\n"
                                  r"    let _ = ferro_set_f64\(object: object, property: \d+, value: value\)\n    object\n\}")
        self.assertIn("fn button() = ferro_create(typeId: ", objects)
        self.assertNotIn("ferro_property_id", objects, "no name is looked up at run time")
        self.assertRegex(objects, r"fn onClick\(object, tag\) = ")

    def test_generated_functions_carry_no_redundant_annotations(self):
        # The lint of Osprey on redundant annotations is slow on a large file (docs/osprey.md,
        # section 5): generated functions name their types in the comment only.
        for name, text in self.files:
            for line in text.split("\n"):
                if line.startswith("fn "):
                    self.assertNotRegex(line.split("=")[0], r":|->", f"{name}: {line}")

    def test_views_have_elements_attributes_and_messages(self):
        views = self.text["views.osp"]
        self.assertRegex(views, r"// stackPanel\(attrs: List<Attr<M>>, children: List<Element<M>>\) -> Element<M>")
        self.assertIn("fn stackPanel(attrs, children) = Element {", views)
        self.assertIn("fn textBlock(attrs) = Element {", views)
        self.assertRegex(views, r"fn onClick\(message\) = AttrOn ")
        self.assertRegex(views, r"fn onTextChanged\(message\) = AttrOnValue ")

    def test_enums_are_unions_named_apart(self):
        abi = self.text["abi.osp"]
        self.assertIn("type Orientation = OrientationHorizontal | OrientationVertical", abi)
        self.assertIn(f"fn apiFingerprint() = {OSPREY_MODEL()['fingerprint']}", abi)

    def test_abi_declares_every_function_of_the_header(self):
        header = OSPREY.read_header()
        abi = self.text["abi.osp"]
        self.assertEqual(OSPREY.missing_functions(abi, header), ([], []))
        self.assertEqual(len(OSPREY.declared_externs(abi)), len(OSPREY.header_functions(header)) + 1)
        # A function left out fails the generation (and so `--check`).
        dropped = re.sub(r"^extern fn ferro_set_str16\(.*\n", "", abi, flags=re.M)
        self.assertEqual(OSPREY.missing_functions(dropped, header), (["ferro_set_str16"], []))

    def test_c11_bool_is_bool_and_passes_through(self):
        abi = self.text["abi.osp"]
        self.assertIn("extern fn ferro_set_bool(object: int, property: int, value: bool) -> int32", abi)
        self.assertIn("extern fn ferro_get_bool_or(object: int, property: int, fallback: bool) -> bool", abi)
        self.assertIn("extern fn ferro_is_ui_thread() -> bool", abi)
        runtime = [OSPREY.read_runtime(name) for name in ("core.osp", "runtime.osp")]
        for text in [text for _, text in self.files] + runtime:
            self.assertNotRegex(text, r"\bint8\b|toInt8", "a C11 bool is an Osprey bool, with no conversion")
        objects = self.text["objects.osp"]
        self.assertRegex(objects, r"ferro_set_bool\(object: object, property: \d+, value: value\)")
        self.assertRegex(objects, r"ferro_get_bool_or\(object: object, property: \d+, fallback: false\)\n")

    def test_pointers_and_callbacks_are_typed(self):
        abi = self.text["abi.osp"]
        self.assertIn("extern fn ferro_subscribe_data(object: int, event: int, function: fn(Ptr, int, int) -> int,"
                      " userData: Ptr, release: fn(Ptr) -> Unit) -> int", abi)
        self.assertIn("extern fn ferro_app_set_wake(wake: fn(int) -> Unit, token: int) -> int32", abi)
        self.assertIn("extern fn ferro_class_on_measure(classId: int, callback: fn(Ptr, int, float, float, Ptr, Ptr)"
                      " -> int32) -> int32", abi)
        self.assertIn("extern fn ferro_get_str(object: int, property: int, buffer: Ptr, capacity: int, length: Ptr)"
                      " -> int32", abi)
        self.assertIn("extern fn ferro_get_cstr(object: int, property: int) -> Ptr", abi)
        self.assertIn("extern fn ferro_view_native_handle(view: int, handleArg: Ptr) -> int32", abi)
        self.assertIn("extern fn ferro_type_button() -> int", abi)

    def test_imports_name_what_each_file_uses(self):
        abi = self.text["abi.osp"]
        provided = OSPREY.provided_names(abi)
        runtime = OSPREY.read_runtime("runtime.osp")
        for name, text in [("objects.osp", self.text["objects.osp"]), ("views.osp", self.text["views.osp"]),
                           ("runtime.osp", runtime)]:
            self.assertNotIn("import ferroui::*", text, name)
            imported = OSPREY.imported_names(text)
            self.assertTrue(imported, name)
            code = OSPREY.code_of(re.sub(r"^import .*$", "", text, flags=re.M))
            for member in imported:
                self.assertIn(member, provided, f"{name} imports {member}, which ferroui does not declare")
                self.assertRegex(code, rf"(?<![\w.]){member}\b", f"{name} imports {member} and does not use it")
        self.assertIn("ferro_frame_bool", OSPREY.imported_names(runtime))
        self.assertIn("failure", OSPREY.imported_names(runtime))
        # Every selection declares what the shared runtime imports.
        model, names = OSPREY.load_model()
        for _, manifest_path in OSPREY.targets()[1:]:
            with open(manifest_path, encoding="utf-8") as f:
                files, _ = OSPREY.outputs(json.load(f), model, names)
            missing = set(OSPREY.imported_names(runtime)) - OSPREY.provided_names(dict(files)["abi.osp"])
            self.assertFalse(missing, manifest_path)
        for path, text in OSPREY.runtime_outputs(model, names):
            with open(path, encoding="utf-8") as f:
                self.assertEqual(f.read(), text, f"{path}: its import is stale")

    def test_an_area_without_calls_and_the_groups_of_the_runtime(self):
        model, names = OSPREY.load_model()
        runtime_groups = ["frames", "signals", "controls"]
        # An area that extends the calls of another (`extends`): a manifest that names it declares them.
        for extending in (a for a in model.get("areas", []) if a.get("calls") is False and a.get("extends")):
            files, _ = OSPREY.outputs({"layers": ["objects"], "classes": ["Window"],
                                       "abi": runtime_groups + [extending["name"]]}, model, names)
            declared = OSPREY.declared_externs(dict(files)["abi.osp"])
            for name in extending["extends"]:
                self.assertIn(name, declared, f"{name}, which the area {extending['name']} extends")
        area = next((a for a in model.get("areas", []) if a.get("calls") is False and a.get("classes")), None)
        if area is None:
            self.skipTest("the model has no area without calls that its classes select")
        # Selected by one of its classes: the area is a group of the selection, which declares no
        # call for it and still builds.
        manifest = {"layers": ["objects", "views"], "classes": ["Window", "Button", area["classes"][0]]}
        self.assertIn(area["name"], OSPREY.Selection(model, manifest).groups)
        files, _ = OSPREY.outputs(manifest, model, names)
        self.assertIn("abi.osp", dict(files))
        # A manifest whose `abi` leaves out the groups the runtime calls is refused with them named.
        with self.assertRaises(SystemExit) as refused:
            OSPREY.outputs({"layers": ["objects"], "classes": ["Window"], "abi": [area["name"]]}, model, names)
        self.assertIn("frames", str(refused.exception))
        files, _ = OSPREY.outputs({"layers": ["objects"], "classes": ["Window"],
                                   "abi": runtime_groups + [area["name"]]}, model, names)
        self.assertIn("objects.osp", dict(files))

    def test_the_runtime_keeps_only_the_annotations_inference_needs(self):
        # The analyzer of Osprey reports an annotation that inference derives, and an unused
        # binding. The ones kept: a value only interpolated or only converted with `toInt`/
        # `toInt32` (inference would widen it), the unused token of a callback (its C type), and
        # an element read by field (`element.elementType`).
        kept = {"report": {"what", "result"}, "dispatchStart": {"_token"}, "run": {"registered"},
                "controlClass": {"base"}, "writeFull": {"element"}, "writeElement": {"element"},
                "seekElement": {"element"}}
        for name in ("core.osp", "runtime.osp"):
            for line in OSPREY.read_runtime(name).split("\n"):
                found = re.match(r"fn (\w+)(?:<\w+>)?\((.*?)\)(.*?)=", line)
                if not found:
                    continue
                function, params, rest = found.groups()
                self.assertNotIn("->", rest, f"{name}: the return type of {function} is inferred")
                annotated = {p.split(":")[0].strip() for p in re.split(r",\s*(?![^<]*>)", params) if ":" in p}
                self.assertEqual(annotated, kept.get(function, set()), f"{name}: {line}")
            text = OSPREY.read_runtime(name)
            self.assertNotRegex(text, r"\b(?:overflow|divideByZero|remainderByZero) (?:op|lhs)\b",
                                "an unused handler parameter starts with `_`")
            self.assertNotIn("Success { value } =>", text, "an unused field of a pattern is `_`")

    def test_full_constants_and_signal_helpers(self):
        header = OSPREY.read_header()
        expected_constants = OSPREY.header_constants(header)
        self.assertGreaterEqual(len(expected_constants), 319)
        self.assertIn("constants.osp", self.text)
        constants_osp = self.text["constants.osp"]
        self.assertIn("fn ferroOk() = 0", constants_osp)
        self.assertIn("fn ferroNotSupported() = -12", constants_osp)
        self.assertIn("fn ferroWakeNone() = 9223372036854775807", constants_osp)
        # Selections stay pay-for-use: constants.osp is omitted unless opted in.
        model, names = OSPREY.load_model()
        sel_files, _ = OSPREY.outputs({"layers": ["objects"], "classes": ["Window", "Button"]}, model, names, header)
        self.assertNotIn("constants.osp", dict(sel_files))
        opt_files, _ = OSPREY.outputs(
            {"layers": ["objects"], "classes": ["Window", "Button"], "constants": True}, model, names, header
        )
        self.assertIn("constants.osp", dict(opt_files))
        # Runtime equality short-circuiting & lifecycle helpers.
        core = OSPREY.read_runtime("core.osp")
        for helper in (
            "fn signalSetTextIfChanged(",
            "fn signalSetNumberIfChanged(",
            "fn signalSetIntegerIfChanged(",
            "fn signalSetBoolIfChanged(",
            "fn signalFree(",
            "fn signalBindId(",
            "fn signalWatchId(",
            "fn signalUnbind(",
            "fn signalTakeChanged(",
            "fn integerProperty(",
            "fn boolProperty(",
        ):
            self.assertIn(helper, core)
        runtime = OSPREY.read_runtime("runtime.osp")
        for helper in ("fn stringKey(", "fn eventNumber(", "fn clearFrame("):
            self.assertIn(helper, runtime)

    def test_the_generated_files_are_up_to_date(self):
        model, names = OSPREY.load_model()
        for directory, manifest_path in OSPREY.targets():
            manifest = None
            if manifest_path:
                with open(manifest_path, encoding="utf-8") as f:
                    manifest = json.load(f)
            files, _ = OSPREY.outputs(manifest, model, names)
            for name, text in files:
                path = os.path.join(directory, name)
                with open(path, encoding="utf-8") as f:
                    self.assertEqual(f.read(), text, f"{path} is stale: python3 scripts/generate_osprey_bindings.py")


class GoTests(unittest.TestCase):
    """What can be checked without a Go toolchain; the job of capi.yml compiles and runs it."""

    @classmethod
    def setUpClass(cls):
        with open(GO.MODEL, encoding="utf-8") as file:
            cls.model = json.load(file)
        cls.files = dict(GO.generate(cls.model))
        cls.api = cls.files["api.go"]

    def test_accessors_are_on_their_class(self):
        self.assertIn("type Button struct{ ContentControl }", self.api)
        self.assertRegex(self.api, r"func \(o TextBlock\) SetText\(value string\) error \{ return setString\(o\.h, \d+, value\) \}")
        self.assertRegex(self.api, r"func GridSetRow\(target Wrapper, value int64\) error")
        self.assertRegex(self.api, r"func \(o Button\) OnClick\(handler func\(Button\)\) \(Subscription, error\)")
        self.assertNotIn('import "C"', self.api, "only the runtime and the entries use cgo")

    def test_names_do_not_collide(self):
        methods = re.findall(r"^func \(o (\w+)\) (\w+)\(", self.api, re.M)
        self.assertEqual(len(methods), len(set(methods)))
        names = re.findall(r"^(?:func|type) (\w+)", self.api, re.M) + re.findall(r"^\t(\w+) \w+ = ", self.api, re.M)
        self.assertEqual(len(names), len(set(names)))
        embedded = dict(re.findall(r"^type (\w+) struct\{ (\w+) \}", self.api, re.M))
        self.assertEqual([m for m in methods if embedded.get(m[0]) == m[1]], [], "a method named as its embedded base")

    def test_a_selection_registers_its_classes(self):
        files = dict(GO.generate(self.model, {"classes": ["Button"]}))
        self.assertIn("C.ferro_type_button()", files["entries.go"])
        self.assertIn("type ContentControl struct", files["api.go"])
        self.assertNotIn("type Grid struct", files["api.go"])
        self.assertNotIn('import "C"', self.files["entries.go"], "the full bindings register nothing")

    def test_the_generated_files_are_up_to_date(self):
        for directory, manifest_path in GO.targets():
            manifest = None
            if manifest_path:
                with open(manifest_path, encoding="utf-8") as file:
                    manifest = json.load(file)
            for name, text in GO.generate(self.model, manifest):
                with open(os.path.join(directory, name), encoding="utf-8") as file:
                    self.assertEqual(file.read(), text, f"{directory}/{name} is stale: python3 scripts/generate_go_bindings.py")

    def test_full_abi_surface_and_pay_for_use_subpackages(self):
        abi_files = {k: v for k, v in self.files.items() if k.startswith("abi/") and k != "abi/constants/constants.go"}
        self.assertGreaterEqual(len(abi_files), 25)
        combined = "\n".join(abi_files.values())
        for fn in self.model["abi"]["functions"]:
            self.assertIn(f'"{fn["name"]}"', combined, f"missing C ABI function {fn['name']} in Go abi subpackages")
        self.assertIn("FERRO_ABI_VERSION int64 = 1", self.files["abi/constants/constants.go"])
        self.assertIn("type SignalTable struct", self.files["signals.go"])
        self.assertIn("type FrameEncoder struct", self.files["signals.go"])


class DartTests(unittest.TestCase):
    """What can be checked without a Dart SDK; the job of capi.yml analyzes and runs it."""

    @classmethod
    def setUpClass(cls):
        with open(DART.MODEL, encoding="utf-8") as file:
            cls.model = json.load(file)
        cls.text = DART.generate(cls.model)

    def test_names_follow_dart(self):
        self.assertEqual(DART.camel(["font", "size"]), "fontSize")
        self.assertEqual(DART.safe("default"), "defaultValue")
        self.assertEqual(DART.safe("fontSize"), "fontSize")

    def test_properties_are_getters_and_setters(self):
        self.assertIn("extension type Button._(int handle) implements ContentControl {", self.text)
        self.assertRegex(self.text, r"double get fontSize => _getF64\(handle, \d+\);")
        self.assertRegex(self.text, r"set fontSize\(double value\) => _setF64\(handle, \d+, value\);")
        self.assertRegex(self.text, r"static void setRow\(FerroObject target, int value\)")
        self.assertIn("Subscription onClick(void Function(Button sender) handler)", self.text)

    def test_only_reads_are_leaf_calls(self):
        # A write can raise an event whose handler is Dart code, which a leaf call cannot run.
        for name in ("ferro_set_f64", "ferro_set_str", "ferro_set_bool", "ferro_set_handle", "ferro_raise", "ferro_app_run"):
            found = re.search(r"'" + name + r"'([^)]*)\)", self.text)
            self.assertIsNotNone(found, name)
            self.assertNotIn("isLeaf", found.group(1), name)
        self.assertIn("'ferro_get_f64_or', isLeaf: true", self.text)

    def test_members_do_not_collide(self):
        for name, body in re.findall(r"^extension type (?:const )?(\w+)[^\n]*\{\n(.*?)^\}", self.text, re.M | re.S):
            getters = re.findall(r"^  (?:static )?[\w<>?]+ get (\w+) =>", body, re.M)
            self.assertEqual(len(getters), len(set(getters)), name)
            statics = re.findall(r"^  static const \w+ (\w+) =", body, re.M)
            self.assertEqual(len(statics), len(set(statics)), name)

    def test_a_selection_registers_its_classes(self):
        text = DART.generate(self.model, {"classes": ["Button"]})
        self.assertIn("'ferro_type_button'", text)
        self.assertIn("extension type ContentControl._", text)
        self.assertNotIn("extension type Grid._", text)

    def test_the_generated_files_are_up_to_date(self):
        for directory, manifest_path in DART.targets():
            manifest = None
            if manifest_path:
                with open(manifest_path, encoding="utf-8") as file:
                    manifest = json.load(file)
            with open(os.path.join(directory, DART.FILE), encoding="utf-8") as file:
                self.assertEqual(file.read(), DART.generate(self.model, manifest),
                                 f"{directory} is stale: python3 scripts/generate_dart_bindings.py")

    def test_full_abi_surface_and_lazy_caches(self):
        for fn in self.model["abi"]["functions"]:
            self.assertIn(f"'{fn['name']}'", self.text, f"missing C ABI function {fn['name']} in ferroui.dart")
        self.assertIn("abstract final class FerroAbiCore {", self.text)
        self.assertIn("abstract final class FerroConstants {", self.text)
        self.assertIn("static const int FERRO_ABI_VERSION = 1;", self.text)
        self.assertIn("class FerroSignalTable {", self.text)
        self.assertIn("class FerroFrameEncoder {", self.text)
        self.assertIn("static late final _", self.text)


def up_to_date(test, backend):
    for directory, manifest_path in backend.targets():
        manifest = None
        if manifest_path:
            with open(manifest_path, encoding="utf-8") as file:
                manifest = json.load(file)
        with open(os.path.join(directory, backend.FILE), encoding="utf-8") as file:
            test.assertEqual(file.read(), backend.generate(test.model, manifest),
                             f"{directory} is stale: python3 scripts/{backend.__name__}.py")


class PythonTests(unittest.TestCase):
    """The generated module compiles and has the members of each kind; capi.yml runs it."""

    @classmethod
    def setUpClass(cls):
        with open(PYTHON.MODEL, encoding="utf-8") as file:
            cls.model = json.load(file)
        cls.text = PYTHON.generate(cls.model)

    def test_names_follow_python(self):
        self.assertEqual(PYTHON.snake(["font", "size"]), "font_size")
        self.assertEqual(PYTHON.safe("class"), "class_value")
        self.assertEqual(PYTHON.safe("handle"), "handle_value")

    def test_the_module_compiles(self):
        compile(self.text, "ferroui/__init__.py", "exec")

    def test_members(self):
        self.assertIn("class Button(ContentControl):", self.text)
        self.assertRegex(self.text, r"def font_size\(self\) -> float:\n(?:.*\n)*?\s+return _get_f64\(self.handle, \d+\)")
        self.assertRegex(self.text, r"def set_row\(target: \"FerroObject\", value: int\) -> None:")
        self.assertIn("def on_click(self, handler) -> Subscription:", self.text)
        self.assertIn("class HorizontalAlignment(_enum.IntEnum):", self.text)
        self.assertIn('_markup_load = _fn("ferro_markup_load", _H, _c.c_char_p, _I)', self.text)

    def test_a_selection_registers_its_classes(self):
        text = PYTHON.generate(self.model, {"classes": ["Button"]})
        self.assertIn('"ferro_type_button"', text)
        self.assertIn("class ContentControl(", text)
        self.assertNotIn("class Grid(", text)

    def test_the_generated_files_are_up_to_date(self):
        up_to_date(self, PYTHON)

    def test_full_abi_surface_and_lazy_submodules(self):
        abi_dir = os.path.join(PYTHON.OUT, "abi")
        mods = sorted(p for p in os.listdir(abi_dir) if p.endswith(".py") and p not in ("__init__.py", "constants.py"))
        self.assertGreaterEqual(len(mods), 25)
        parts = []
        for m in mods:
            with open(os.path.join(abi_dir, m), encoding="utf-8") as fh:
                parts.append(fh.read())
        combined = "\n".join(parts)
        for fn in self.model["abi"]["functions"]:
            self.assertIn(f'"{fn["name"]}"', combined, f"missing C ABI function {fn['name']} in Python abi/*.py")
        with open(os.path.join(abi_dir, "constants.py"), encoding="utf-8") as fh:
            consts = fh.read()
        self.assertIn("FERRO_ABI_VERSION = 1", consts)
        self.assertIn("class SignalTable:", self.text)
        self.assertIn("class BatchScope:", self.text)
        self.assertIn("class FrameEncoder:", self.text)


class SwiftTests(unittest.TestCase):
    """What can be checked without a Swift toolchain; capi.yml builds and runs it."""

    @classmethod
    def setUpClass(cls):
        with open(SWIFT.MODEL, encoding="utf-8") as file:
            cls.model = json.load(file)
        cls.text = SWIFT.generate(cls.model)

    def test_members(self):
        self.assertIn("public protocol ButtonProtocol: ContentControlProtocol {}", self.text)
        self.assertIn("public struct Button: ButtonProtocol, Hashable {", self.text)
        self.assertRegex(self.text, r"public var fontSize: Double \{\n\s+get \{ ferroGetF64Value\(handle, \d+\) \}")
        self.assertRegex(self.text, r"public static func setRow\(_ target: some FerroObjectProtocol, _ newValue: Int64\)")
        self.assertIn("public func onClick(_ handler: @escaping (Self) -> Void) -> Subscription {", self.text)
        self.assertIn('"ferro_markup_load"', self.text)

    def test_members_do_not_collide(self):
        for name, body in re.findall(r"^extension (\w+)Protocol \{\n(.*?)^\}", self.text, re.M | re.S):
            members = re.findall(r"^    public (?:var|func) (\w+)", body, re.M)
            self.assertEqual(len(members), len(set(members)), name)

    def test_a_selection_registers_its_classes(self):
        text = SWIFT.generate(self.model, {"classes": ["Button"]})
        self.assertIn('Library.function("ferro_type_button"', text)
        self.assertNotIn("public struct Grid:", text)

    def test_the_generated_files_are_up_to_date(self):
        up_to_date(self, SWIFT)

    def test_full_abi_surface_and_lazy_caches(self):
        for fn in self.model["abi"]["functions"]:
            self.assertIn(f'"{fn["name"]}"', self.text, f"missing C ABI function {fn['name']} in FerroUI.swift")
        self.assertIn("public enum FerroAbi {", self.text)
        self.assertIn("public enum FerroConstants {", self.text)
        self.assertIn("FERRO_ABI_VERSION: Int64 = 1", self.text)
        self.assertIn("public struct FerroSignalTable {", self.text)
        self.assertIn("public final class FerroFrameEncoder {", self.text)
        self.assertIn("enum _Sym { static let fn = Library.optional(", self.text)


class ZigTests(unittest.TestCase):
    """What can be checked without a Zig toolchain."""

    @classmethod
    def setUpClass(cls):
        with open(ZIG.MODEL, encoding="utf-8") as file:
            cls.model = json.load(file)
        cls.text = ZIG.generate(cls.model)

    def test_members(self):
        self.assertRegex(self.text, r'pub const Button = Class\(\.\{ \.name = "Button", \.id = \d+, \.creatable = true, '
                                    r'\.chain = &\.\{"Button", "ContentControl", ')
        self.assertRegex(self.text, r"pub const font_size = Property\(f64, \.number, \d+, ")
        # A name of two kinds: the kind most classes have gets the name.
        self.assertRegex(self.text, r"pub const width = Property\(f64, \.number, \d+, &\.\{\"Layoutable\"\}")
        self.assertRegex(self.text, r"pub const width_text = Property\(\[\]const u8, \.text, ")
        self.assertRegex(self.text, r"pub const grid_row = Property\(i64, \.integer, \d+, &\.\{\"Grid\"\}, true, false\);")
        self.assertRegex(self.text, r"pub const click = Event\(\d+, ")
        self.assertIn("pub const HorizontalAlignment = enum(i64) {", self.text)

    def test_keywords_are_quoted(self):
        self.assertEqual(ZIG.ident("type"), '@"type"')
        self.assertEqual(ZIG.ident("font_size"), "font_size")

    def test_the_generated_files_are_up_to_date(self):
        up_to_date(self, ZIG)

    def test_full_abi_surface_and_lazy_caches(self):
        for fn in self.model["abi"]["functions"]:
            self.assertIn(f'"{fn["name"]}"', self.text, f"missing C ABI function {fn['name']} in ferroui.zig")
        self.assertIn("pub const abi = struct {", self.text)
        self.assertIn("pub const constants = struct {", self.text)
        self.assertIn("pub const FERRO_ABI_VERSION: i64 = 1;", self.text)
        self.assertIn("pub const SignalTable = struct {", self.text)
        self.assertIn("pub const BatchScope = struct {", self.text)
        self.assertIn("pub const FrameEncoder = struct {", self.text)
        self.assertIn("requireSymbolCached(", self.text)


class CSharpTests(unittest.TestCase):
    """What can be checked without a .NET SDK; the job of capi.yml compiles and runs it."""

    @classmethod
    def setUpClass(cls):
        with open(CSHARP.MODEL, encoding="utf-8") as file:
            cls.model = json.load(file)
        cls.text = CSHARP.generate(cls.model)

    def test_wrappers_and_extensions(self):
        self.assertIn("public readonly struct Button : IButton", self.text)
        self.assertIn("public interface IButton : IContentControl { }", self.text)
        self.assertIn("public static implicit operator FerroObject(Button self) => new FerroObject(self.Handle);", self.text)
        self.assertIn("public T As<T>() where T : struct, IFerroObject => Native.Wrap<T>(Handle);", self.text)
        self.assertIn("public static T AddChild<T>(this T self, FerroObject child)", self.text)
        self.assertIn("public static T RemoveChild<T>(this T self, FerroObject child)", self.text)
        self.assertIn("public static void Raise(FerroObject target, long eventId)", self.text)
        self.assertRegex(self.text, r"MethodImplOptions\.AggressiveInlining\)\]\n\s+public static T Opacity<T>\(this T self, double value\) where T : struct, IVisual")
        self.assertRegex(self.text, r"public static T Content<T>\(this T self, FerroObject value\) where T : struct, IContentControl")
        self.assertRegex(self.text, r"public static long GetRow\(FerroObject self\)")
        self.assertRegex(self.text, r"public static void SetRow\(FerroObject target, long value\)")
        self.assertRegex(self.text, r"public static Subscription OnClick<T>\(this T self, global::System\.Action<T> handler\)")

    def test_only_callback_free_leaf_calls_skip_the_gc_transition(self):
        # Only provably callback-free leaf calls may carry SuppressGCTransition.
        # Writes, ferro_release (which invokes ReleaseHandler on drop), signal apply, frame commits,
        # and lifecycle/event calls can re-enter managed [UnmanagedCallersOnly] callbacks and must
        # NEVER suppress GC transitions.
        allowed = {
            "ferro_abi_version", "ferro_api_fingerprint", "ferro_selection_fingerprint",
            "ferro_is_ui_thread", "ferro_last_error", "ferro_last_error_code", "ferro_clear_error",
            "ferro_retain", "ferro_get_f64_or", "ferro_get_i64_or", "ferro_get_bool_or",
            "ferro_get_handle", "ferro_property_id", "ferro_event_id",
            "ferro_signal_set_i64", "ferro_signal_set_f64", "ferro_signal_set_bool",
            "ferro_signal_set_handle", "ferro_signal_get_i64", "ferro_signal_get_f64",
            "ferro_signal_get_bool", "ferro_signal_version", "ferro_signal_get_cstr",
            "ferro_signal_take_changed",
            "ferro_frame_begin", "ferro_frame_open", "ferro_frame_key_str", "ferro_frame_close",
            "ferro_frame_str", "ferro_frame_str16", "ferro_frame_f64", "ferro_frame_i64",
            "ferro_frame_bool", "ferro_frame_on", "ferro_frame_bind", "ferro_frame_memo",
            "ferro_frame_reuse", "ferro_frame_event_text", "ferro_frame_event_f64",
            "ferro_frame_find",
        }
        forbidden = {
            "ferro_init", "ferro_create", "ferro_release", "ferro_add_child", "ferro_remove_child",
            "ferro_clear", "ferro_show", "ferro_close", "ferro_raise", "ferro_set_f64",
            "ferro_set_i64", "ferro_set_bool", "ferro_set_handle", "ferro_set_str16",
            "ferro_get_str", "ferro_subscribe_data", "ferro_subscribe_dispatch",
            "ferro_unsubscribe", "ferro_app_run", "ferro_quit", "ferro_post_data",
            "ferro_run_jobs", "ferro_timer_start", "ferro_timer_stop", "ferro_markup_load",
            "ferro_markup_find", "ferro_signal_table", "ferro_signals_init", "ferro_signal_new",
            "ferro_signal_free", "ferro_signal_set_str", "ferro_signal_bind", "ferro_signal_watch",
            "ferro_signal_unbind", "ferro_signals_apply", "ferro_frame_commit",
            "ferro_frame_commit_bytes", "ferro_frame_dispatcher", "ferro_frame_dispatch",
            "ferro_frame_clear", "ferro_app_init_hosted", "ferro_app_pump",
            "ferro_app_next_wake", "ferro_app_set_wake", "ferro_app_wait_handle",
            "ferro_app_loop_kind", "ferro_view_create", "ferro_view_native_handle",
            "ferro_view_set_bounds", "ferro_view_close",
        }
        suppressed = set()
        for line in self.text.split("\n"):
            if "LibraryImport" in line and "partial" in line:
                match = re.search(r"\b(ferro_\w+)\s*\(", line)
                self.assertIsNotNone(match, line)
                fn = match.group(1)
                if "SuppressGCTransition" in line:
                    suppressed.add(fn)
                    self.assertIn(fn, allowed, f"unexpected SuppressGCTransition on {fn}")
                    self.assertNotIn(fn, forbidden, f"callback-capable {fn} must not carry SuppressGCTransition")
        self.assertEqual(suppressed, allowed)

    def test_fast_path_apis_are_generated(self):
        for symbol in (
            "public readonly unsafe struct FerroSignalTable",
            "public static unsafe class FerroFrameWriter",
            "public sealed unsafe class FerroFrameBuffer",
            "public static unsafe class FerroDispatcher",
            "public readonly struct FerroTimer",
            "public static void Post(",
            "public static void RunJobs()",
            "public static FerroTimer StartTimer(",
            "public static FerroObject LoadMarkup(",
            "public static FerroObject FindMarkup(",
            "public static void Quit()",
            "public static unsafe class FerroHost",
            "public readonly unsafe struct FerroView",
        ):
            self.assertIn(symbol, self.text)

    def test_no_call_is_ambiguous(self):
        # Constraints leave one candidate per name unless a class and its ancestor both have it.
        bases = dict(re.findall(r"public interface (I\w+) : (I\w+) \{", self.text))
        signatures = {}
        pattern = r"public static class (\w+)Extensions\n    \{\n(.*?)\n    \}\n"
        for name, body in re.findall(pattern, self.text, re.S):
            found = re.findall(r"public static [\w.:<>]+ (\w+)<T>\(this T self(?:, ([^)]*))?\)", body)
            signatures["I" + name] = {(method, (parameter or "").rsplit(" ", 1)[0]) for method, parameter in found}
        for interface, own in signatures.items():
            base = bases.get(interface)
            while base:
                self.assertEqual(own & signatures.get(base, set()), set(), f"{interface} and {base}")
                base = bases.get(base)

    def test_a_selection_registers_its_classes(self):
        text = CSHARP.generate(self.model, {"classes": ["Button"]})
        self.assertIn("ferro_type_button();", text)
        self.assertIn("public readonly struct ContentControl", text)
        self.assertNotIn("public readonly struct Grid", text)

    def test_selection_gates_abi_groups(self):
        core_only = CSHARP.generate(self.model, {"classes": ["Button"], "abi": []})
        for absent in (
            "ferro_raise(",
            "public static void Raise(",
            "ferro_signal_table(",
            "FerroSignalTable",
            "ferro_frame_begin(",
            "ferro_subscribe_dispatch(",
            "FerroFrameWriter",
            "FerroFrameBuffer",
            "FerroDispatcher",
        ):
            self.assertNotIn(absent, core_only)

        signals_only = CSHARP.generate(self.model, {"classes": ["Button"], "abi": ["signals"]})
        self.assertIn("FerroSignalTable", signals_only)
        self.assertIn("ferro_signal_table(", signals_only)
        self.assertNotIn("FerroFrameWriter", signals_only)
        self.assertNotIn("ferro_raise(", signals_only)

        frames_only = CSHARP.generate(self.model, {"classes": ["Button"], "abi": ["frames"]})
        self.assertIn("FerroFrameWriter", frames_only)
        self.assertIn("FerroFrameBuffer", frames_only)
        self.assertIn("FerroDispatcher", frames_only)
        self.assertNotIn("FerroSignalTable", frames_only)
        self.assertNotIn("ferro_raise(", frames_only)

        controls_only = CSHARP.generate(self.model, {"classes": ["Button"], "abi": ["controls"]})
        self.assertIn("public static void Raise(", controls_only)
        self.assertNotIn("FerroSignalTable", controls_only)
        self.assertNotIn("FerroFrameWriter", controls_only)

    def test_the_generated_files_are_up_to_date(self):
        for directory, manifest_path in CSHARP.targets():
            manifest = None
            if manifest_path:
                with open(manifest_path, encoding="utf-8") as file:
                    manifest = json.load(file)
            with open(os.path.join(directory, CSHARP.FILE), encoding="utf-8") as file:
                self.assertEqual(file.read(), CSHARP.generate(self.model, manifest),
                                 f"{directory} is stale: python3 scripts/generate_csharp_bindings.py")


class ManifestTests(unittest.TestCase):
    """The lists of properties and events of a manifest, and a manifest collected from sources."""

    @classmethod
    def setUpClass(cls):
        cls.model, cls.names = OSPREY.load_model()

    def collect(self, name, text):
        with tempfile.TemporaryDirectory() as directory:
            path = os.path.join(directory, name)
            with open(path, "w", encoding="utf-8") as file:
                file.write(text)
            return COLLECT.collect([path], self.model, self.names)

    def test_the_lists_narrow_the_bindings_and_not_the_library(self):
        whole = {"classes": ["Button"]}
        narrow = {"classes": ["Button"], "properties": ["Content"], "events": ["Click"]}
        self.assertEqual(ferroui_selection.AppSelection(self.model, whole).fingerprint,
                         ferroui_selection.AppSelection(self.model, narrow).fingerprint)
        cpp = CPP.generate(self.model, narrow)
        self.assertIn("Self& content(std::string_view value_)", cpp)
        self.assertIn("Self& on_click(Handler&& handler)", cpp)
        self.assertNotIn(" font_size(", cpp)
        self.assertNotIn("on_pointer_pressed(", cpp)
        self.assertLess(len(cpp), len(CPP.generate(self.model, whole)))
        objects = dict(OSPREY.outputs({**narrow, "layers": ["objects"]}, self.model, self.names)[0])["objects.osp"]
        self.assertIn("fn content(object, value)", objects)
        self.assertNotIn("fn fontSize(", objects)

    def test_a_name_the_model_does_not_have_is_refused(self):
        with self.assertRaises(SystemExit):
            ferroui_selection.AppSelection(self.model, {"classes": ["Button"], "properties": ["NoSuchProperty"]})
        with self.assertRaises(SystemExit):
            ferroui_selection.AppSelection(self.model, {"classes": ["Button"], "events": ["NoSuchEvent"]})

    def test_generated_functions_are_selected_one_by_one(self):
        found = self.collect("app.c", """
            FerroHandle border = 0;
            ferro_border_new(&border);
            ferro_border_set_border_thickness(border, thickness);
        """)
        self.assertEqual(found["functions"], ["ferro_border_new", "ferro_border_set_border_thickness"])
        selection = ferroui_selection.AppSelection(self.model, {"classes": ["Border"], "functions": found["functions"]})
        # The area of the functions and the area it uses; the exports are the core and the two.
        self.assertEqual(selection.generated_areas, ["base", "controls"])
        self.assertIn("ferro_border_new", selection.exports)
        self.assertNotIn("ferro_border_border_thickness", selection.exports)
        plain = ferroui_selection.AppSelection(self.model, {"classes": ["Border"]})
        self.assertEqual(plain.generated_areas, [])
        self.assertNotEqual(plain.fingerprint, selection.fingerprint)
        self.assertEqual(len(selection.exports), len(plain.exports) + 2)
        with self.assertRaises(SystemExit):
            ferroui_selection.AppSelection(self.model, {"classes": [], "functions": ["ferro_no_such_function"]})

    def test_a_manifest_without_generated_functions_is_unchanged(self):
        found = self.collect("app.c", "int64_t t = ferro_type_button();")
        self.assertNotIn("functions", found)
        self.assertEqual(COLLECT.missing({"classes": ["Button"], "functions": ["ferro_border_new"]},
                                         {"classes": ["Button"]}), [("functions", ["ferro_border_new"])])

    def test_c_sources(self):
        found = self.collect("app.c", """
            /* TextBox in a comment is not a use. */
            // Neither is "Slider".
            int64_t t = ferro_type_button();
            int64_t p = ferro_property_id("FontSize", -1);
            int64_t e = ferro_event_id("Click", -1);
            ferro_frame_begin();
        """)
        self.assertEqual(found["classes"], ["Button"])
        self.assertEqual(found["properties"], ["FontSize"])
        self.assertEqual(found["events"], ["Click"])
        self.assertEqual(found["abi"], ["frames"])

    def test_cpp_sources(self):
        found = self.collect("app.cpp", """
            // Slider in a comment is not a use.
            auto button = Button::create();
            button.font_size(12).content("Grid in a text");
            button.on_click([](Button&) {});
            Grid::set_row(button, 1);
        """)
        self.assertEqual(found["classes"], ["Button", "Grid"])
        self.assertEqual(found["properties"], ["Content", "FontSize", "Grid.Row"])
        self.assertEqual(found["events"], ["Click"])
        self.assertEqual(found["abi"], [])

    def test_go_sources(self):
        found = self.collect("app.go", """
            // Slider in a comment is not a use.
            button, _ := ferroui.NewButton()
            button.SetFontSize(12)
            button.SetContent("Grid in a text")
            button.OnClick(func(ferroui.Button) {})
            ferroui.GridSetRow(button, 1)
        """)
        self.assertEqual(found["classes"], ["Button"])
        self.assertEqual(found["properties"], ["Content", "FontSize", "Grid.Row"])
        self.assertEqual(found["events"], ["Click"])

    def test_dart_sources(self):
        found = self.collect("app.dart", """
            // Slider in a comment is not a use.
            final button = Button()
              ..fontSize = 12
              ..content = 'Grid in a text';
            button.onClick((sender) {});
            Grid.setRow(button, 1);
        """)
        self.assertEqual(found["classes"], ["Button"])
        self.assertEqual(found["properties"], ["Content", "FontSize", "Grid.Row"])
        self.assertEqual(found["events"], ["Click"])

    def test_csharp_sources(self):
        found = self.collect("App.cs", """
            // Slider in a comment is not a use.
            var button = Button.Create().FontSize(12).Content("Grid in a text");
            button.OnClick(sender => { });
            Grid.SetRow(button, 1);
        """)
        self.assertEqual(found["classes"], ["Button"])
        self.assertEqual(found["properties"], ["Content", "FontSize", "Grid.Row"])
        self.assertEqual(found["events"], ["Click"])
        self.assertEqual(found["abi"], [])

    def test_csharp_fast_path_abi_groups(self):
        found = self.collect("Fast.cs", """
            var table = FerroSignalTable.Open();
            var frame = new FerroFrameBuffer();
            FerroDispatcher.SetHandler((t, s, a) => 0);
            Ferro.Raise(Button.Create(), 1);
        """)
        self.assertEqual(found["classes"], ["Button"])
        self.assertEqual(found["abi"], ["controls", "frames", "signals"])

    def test_osprey_sources_keep_every_group(self):
        found = self.collect("app.osp", 'let b = button() |> fontSize(12.0) |> onClick(1)\n')
        self.assertEqual(found["classes"], ["Button"])
        self.assertIn("FontSize", found["properties"])
        self.assertEqual(found["events"], ["Click"])
        self.assertNotIn("abi", found)

    def test_a_manifest_that_leaves_out_a_use_is_reported(self):
        found = {"classes": ["Button", "Grid"], "properties": ["Content"], "events": [], "abi": ["frames"]}
        self.assertEqual(COLLECT.missing(found, {"classes": ["Button"]}), [("classes", ["Grid"])])
        self.assertEqual(COLLECT.missing(found, {"classes": ["Button", "Grid"], "properties": [], "abi": []}),
                         [("properties", ["Content"]), ("abi", ["frames"])])
        self.assertEqual(COLLECT.missing(found, {"classes": ["Button", "Grid"]}), [])

    def test_the_manifests_of_the_samples_cover_their_sources(self):
        samples = os.path.join(MODEL.ROOT, "samples", "CApi")
        cases = [([os.path.join(samples, "hello_world.c")], os.path.join(samples, "hello_world.ferroui.json")),
                 ([os.path.join(samples, "gauge.c"), os.path.join(samples, "gauge.h")],
                  os.path.join(samples, "gauge.ferroui.json")),
                 ([os.path.join(samples, "pixels.c")], os.path.join(samples, "pixels.ferroui.json")),
                 ([os.path.join(samples, "knob.c"), os.path.join(samples, "knob.h")],
                  os.path.join(samples, "knob.ferroui.json"))]
        for manifest in glob.glob(os.path.join(samples, "cpp", "*", "ferroui.json")):
            if "hello_world" in manifest:
                cases.append(([os.path.dirname(manifest)], manifest))
        cases.append(([os.path.join(samples, "go", "hello_world", "main.go")],
                      os.path.join(samples, "go", "hello_world", "ferroui.json")))
        cases.append(([os.path.join(samples, "dart", "hello_world", "main.dart")],
                      os.path.join(samples, "dart", "hello_world", "ferroui.json")))
        cases.append(([os.path.join(samples, "csharp", "hello_world", "Program.cs")],
                      os.path.join(samples, "csharp", "hello_world", "ferroui.json")))
        cases.append(([os.path.join(samples, "csharp", "hosted_sample", "Program.cs")],
                      os.path.join(samples, "csharp", "hosted_sample", "ferroui.json")))
        for manifest in glob.glob(os.path.join(samples, "osprey-bindings", "*", "ferroui.json")):
            cases.append(([os.path.dirname(manifest)], manifest))
        self.assertGreater(len(cases), 5)
        for paths, manifest in cases:
            with open(manifest, encoding="utf-8") as file:
                self.assertEqual(COLLECT.missing(COLLECT.collect(paths, self.model, self.names), json.load(file)), [], manifest)


class SelectionTests(unittest.TestCase):
    """The bindings of an application are its selection: small, so that it builds in seconds."""

    # A selection of a sample stays below this many bytes of generated Osprey; the full bindings
    # are about 1.1 MB. Raise it only with a reason (docs/osprey.md, section 5).
    LIMIT = 200_000

    @classmethod
    def setUpClass(cls):
        cls.model, cls.names = OSPREY.load_model()

    def selection(self, classes, layers=("objects", "views")):
        files, _ = OSPREY.outputs({"classes": classes, "layers": list(layers)}, self.model, self.names)
        return dict(files)

    def test_a_selection_has_its_classes_their_bases_and_nothing_else(self):
        files = self.selection(["Button"], ["objects"])
        self.assertEqual(sorted(files), ["abi.osp", "objects.osp"])
        objects = files["objects.osp"]
        self.assertIn("fn button() = ", objects)
        self.assertNotIn("fn stackPanel() = ", objects)
        # Content of ContentControl and Width of Layoutable, bases of Button.
        self.assertIn("fn content(object, value) = ", objects)
        self.assertIn("fn width(object, value) = ", objects)
        self.assertNotIn("fn spacing(object, value) = ", objects)
        self.assertIn("type ClickMode = ", files["abi.osp"])
        self.assertNotIn("type Orientation = ", files["abi.osp"])

    def test_names_are_the_names_of_the_full_bindings(self):
        full = dict(OSPREY.outputs(None, self.model, self.names)[0])
        selected = self.selection(["Window", "StackPanel", "TextBox", "Button"])
        for name in ("objects.osp", "views.osp"):
            full_functions = set(re.findall(r"^fn (\w+)", full[name], re.M))
            for function in re.findall(r"^fn (\w+)", selected[name], re.M):
                self.assertIn(function, full_functions, f"{name}: {function}")

    def test_unknown_classes_and_layers_are_errors(self):
        with self.assertRaises(SystemExit):
            self.selection(["NoSuchControl"])
        with self.assertRaises(SystemExit):
            self.selection(["Button"], ["widgets"])

    def test_every_sample_has_a_small_selection(self):
        paths = glob.glob(OSPREY.SAMPLE_MANIFESTS)
        self.assertGreaterEqual(len(paths), 6)
        for path in paths:
            directory = os.path.join(os.path.dirname(path), "ferroui")
            size = sum(os.path.getsize(os.path.join(directory, name)) for name in os.listdir(directory))
            self.assertLess(size, self.LIMIT, f"{directory}: {size} bytes of generated Osprey")
            with open(os.path.join(os.path.dirname(path), "osprey.toml"), encoding="utf-8") as f:
                roots = f.read()
            self.assertIn('"ferroui"', roots, f"{path}: the project builds its selection")
            self.assertNotIn("bindings/osprey/full", roots, f"{path}: not the full bindings")

    def test_a_selection_registers_its_classes_and_has_its_fingerprint(self):
        import ferroui_selection
        manifest = {"classes": ["Window", "StackPanel", "TextBlock", "Button"], "layers": ["objects"]}
        abi = self.selection(manifest["classes"], manifest["layers"])["abi.osp"]
        for entry in ("ferro_type_window", "ferro_type_stack_panel", "ferro_type_text_block", "ferro_type_button"):
            self.assertIn(f"extern fn {entry}() -> int", abi)
            self.assertIn(f"= {entry}()", abi)
        self.assertNotIn("ferro_type_text_box", abi)
        fingerprint = ferroui_selection.AppSelection(self.model, manifest).fingerprint
        self.assertIn(f"fn selectionFingerprint() = {fingerprint}\n", abi)
        # The order of the classes and the layers do not matter; the classes and the calls do.
        same = ferroui_selection.AppSelection(self.model, {"classes": list(reversed(manifest["classes"]))})
        self.assertEqual(same.fingerprint, fingerprint)
        other = ferroui_selection.AppSelection(self.model, {**manifest, "abi": ["frames"]})
        self.assertNotEqual(other.fingerprint, fingerprint)
        full = dict(OSPREY.outputs(None, self.model, self.names)[0])["abi.osp"]
        self.assertIn("fn selectionFingerprint() = 0\n", full)
        self.assertIn("fn registerTypes() = 0\n", full)

    def test_optional_groups_are_only_in_a_manifest_that_names_them(self):
        import ferroui_selection
        plain = ferroui_selection.AppSelection(self.model, {"classes": ["Button"]})
        self.assertEqual(plain.features, [])
        for area in ferroui_selection.AREAS:
            if area.get("default"):
                continue
            group = area["name"]
            names = [function["name"] for function in self.model["abi"]["functions"]
                     if ferroui_selection.group_of(function["name"]) == group]
            if area.get("calls") is False:
                # An area without calls of its own: its feature changes existing calls. A manifest that
                # names one of its classes has it, and one that names it exports the calls it extends.
                self.assertEqual(names, [], f"the area {group} has no calls")
                self.assertTrue(area.get("classes") or area.get("extends"),
                                f"the area {group} is selected by its classes or extends calls")
                self.assertNotIn(group, plain.groups)
                if area.get("classes"):
                    by_class = ferroui_selection.AppSelection(self.model, {"classes": ["Button", area["classes"][0]]})
                    self.assertIn(group, by_class.groups)
                    self.assertEqual(by_class.features, ferroui_selection.area_features(area))
                named = ferroui_selection.AppSelection(self.model, {"classes": ["Button"], "abi": [group]})
                self.assertEqual(named.features, ferroui_selection.area_features(area))
                for name in area.get("extends", []):
                    self.assertIn(name, [f["name"] for f in self.model["abi"]["functions"]], name)
                    self.assertNotEqual(ferroui_selection.group_of(name), group, f"{name} belongs to another area")
                    self.assertIn(name, named.exports, f"{name}, which the area {group} extends")
                    self.assertNotIn(name, plain.exports, f"{name}, which the area {group} extends")
                continue
            self.assertTrue(names, f"the group {group} has calls")
            for name in names:
                self.assertNotIn(name, plain.exports, f"{name} of the optional group {group}")
            named = ferroui_selection.AppSelection(self.model, {"classes": ["Button"], "abi": [group]})
            for name in names:
                self.assertIn(name, named.exports)
            self.assertEqual(named.features, ferroui_selection.area_features(area))
        # A manifest without `abi` has the default groups.
        self.assertEqual(plain.fingerprint, ferroui_selection.AppSelection(
            self.model, {"classes": ["Button"], "abi": sorted(ferroui_selection.DEFAULT_GROUPS)}).fingerprint)

    def test_the_exports_of_a_selection(self):
        import ferroui_selection
        selection = ferroui_selection.AppSelection(self.model, {"classes": ["Button"], "abi": ["signals"]})
        self.assertIn("ferro_type_button", selection.exports)
        self.assertIn("ferro_create", selection.exports)
        self.assertIn("ferro_selection_fingerprint", selection.exports)
        self.assertIn("ferro_signal_new", selection.exports)
        self.assertNotIn("ferro_frame_open", selection.exports)
        self.assertNotIn("ferro_class_register", selection.exports)
        self.assertNotIn("ferro_type_window", selection.exports)
        with self.assertRaises(SystemExit):
            ferroui_selection.AppSelection(self.model, {"classes": ["Button"], "abi": ["widgets"]})

    def test_the_capture_area_extends_the_capture_of_a_window(self):
        import ferroui_selection
        # The area `capture` (#2257) exports `ferro_window_capture_png` without the headless calls, and
        # the area `headless` keeps it; the entry of the table is compiled with either feature.
        capture = ferroui_selection.AppSelection(self.model, {"classes": ["Window"], "abi": ["capture"]})
        self.assertIn("ferro_window_capture_png", capture.exports)
        self.assertNotIn("ferro_headless_init", capture.exports)
        self.assertEqual(capture.features, ["capture"])
        headless = ferroui_selection.AppSelection(self.model, {"classes": ["Window"], "abi": ["headless"]})
        self.assertIn("ferro_window_capture_png", headless.exports)
        self.assertEqual(headless.features, ["headless"])
        plain = ferroui_selection.AppSelection(self.model, {"classes": ["Window"]})
        self.assertNotIn("ferro_window_capture_png", plain.exports)
        self.assertNotEqual(capture.fingerprint, headless.fingerprint)
        spec = importlib.util.spec_from_file_location(
            "generate_api_table", os.path.join(SCRIPTS, "capi", "generate_api_table.py"))
        table = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(table)
        self.assertEqual(table.cfg_of("ferro_window_capture_png"), 'any(feature = "headless", feature = "capture")')
        self.assertEqual(table.cfg_of("ferro_headless_init"), 'feature = "headless"')
        self.assertIsNone(table.cfg_of("ferro_create"))


class ModelV2BindingsTests(unittest.TestCase):
    """Model format 2 codegen, lazy symbol resolution, and manifest function selection (#2105)."""

    @classmethod
    def setUpClass(cls):
        with open(CPP.MODEL, encoding="utf-8") as file:
            cls.model = json.load(file)

    def test_all_eight_generators_emit_lazy_not_supported_message_naming_manifest(self):
        python_text = PYTHON.generate(self.model)
        self.assertIn("ferroui.json", python_text)
        self.assertIn("class Operation", python_text)
        self.assertIn("class SliceView", python_text)
        self.assertIn("class OpaqueHandle", python_text)
        self.assertIn("def has_symbol(", python_text)
        self.assertIn("ferro_border_set_border_thickness", python_text)

        swift_text = SWIFT.generate(self.model)
        self.assertIn("ferroui.json", swift_text)
        self.assertIn("public final class FerroOperation", swift_text)
        self.assertIn("public final class SliceView<Element>", swift_text)
        self.assertIn("public struct OpaqueHandle", swift_text)
        self.assertIn("public func hasSymbol(", swift_text)
        self.assertIn("ferro_sharpen_effect_kernel_view", swift_text)

        dart_text = DART.generate(self.model)
        self.assertIn("ferroui.json", dart_text)
        self.assertIn("class FerroOperation", dart_text)
        self.assertIn("class SliceView", dart_text)
        self.assertIn("extension type OpaqueHandle", dart_text)
        self.assertIn("bool hasSymbol(", dart_text)
        self.assertIn("ferro_button_click_mode", dart_text)

        csharp_text = CSHARP.generate(self.model)
        self.assertIn("ferroui.json", csharp_text)
        self.assertIn("public sealed unsafe class FerroOperation", csharp_text)
        self.assertIn("public sealed unsafe class SliceView<T>", csharp_text)
        self.assertIn("public unsafe readonly struct OpaqueHandle", csharp_text)
        self.assertIn("public static unsafe class GeneratedApi", csharp_text)
        self.assertIn("ferro_border_set_border_thickness", csharp_text)

        cpp_text = CPP.generate(self.model)
        self.assertIn("ferroui.json", cpp_text)
        self.assertIn("class Operation", cpp_text)
        self.assertIn("class SliceView", cpp_text)
        self.assertIn("class OpaqueHandle", cpp_text)
        self.assertIn("class MemorySpan", cpp_text)
        self.assertIn("inline bool has_symbol(", cpp_text)
        self.assertIn("ferro_border_set_border_thickness", cpp_text)

        go_files = dict(GO.generate(self.model))
        self.assertIn("model_v2.go", go_files)
        go_v2 = go_files["model_v2.go"]
        self.assertIn("ferroui.json", go_v2)
        self.assertIn("type Operation struct", go_v2)
        self.assertIn("type SliceView[T any] struct", go_v2)
        self.assertIn("type OpaqueHandle uint64", go_v2)
        self.assertIn("func HasSymbol(", go_v2)
        self.assertIn("func RequireGeneratedSymbol(", go_v2)

        zig_text = ZIG.generate(self.model)
        self.assertIn("ferroui.json", zig_text)
        self.assertIn("pub const Operation = struct", zig_text)
        self.assertIn("pub fn SliceView(", zig_text)
        self.assertIn("pub const OpaqueHandle = struct", zig_text)
        self.assertIn("pub fn hasSymbol(", zig_text)
        self.assertIn("ferro_border_set_border_thickness", zig_text)

        osprey_core = MODEL.meta.read(os.path.join(MODEL.ROOT, "bindings", "osprey", "runtime", "core.osp"))
        self.assertIn("ferroui.json", osprey_core)
        self.assertIn("fn requireAvailable(", osprey_core)
        osprey_model, osprey_names = OSPREY.load_model()
        osprey_abi = dict(OSPREY.outputs(None, osprey_model, osprey_names)[0])["abi.osp"]
        self.assertIn("fn hasSelectedSymbol(", osprey_abi)

        lean4_files = LEAN4.generate_files(self.model)
        self.assertIn("ferroui.json", lean4_files["c/ferro_shim_common.c"])
        self.assertIn("hasSymbol", lean4_files["FerroUI/Abi/Core.lean"])
        self.assertIn("structure Operation", lean4_files["FerroUI/Generated.lean"])
        self.assertIn("structure SliceView", lean4_files["FerroUI/Generated.lean"])
        self.assertIn("structure OpaqueHandle", lean4_files["FerroUI/Generated.lean"])
        self.assertIn("structure MemorySpan", lean4_files["FerroUI/Generated.lean"])
        self.assertIn("ferro_border_set_border_thickness", lean4_files["c/ferro_shim_generated.c"])


class Lean4Tests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        with open(LEAN4.MODEL, encoding="utf-8") as file:
            cls.model = json.load(file)
        cls.files = LEAN4.generate_files(cls.model)

    def test_names_and_keywords_follow_lean4(self):
        self.assertEqual(LEAN4.safe_ident("fontSize"), "fontSize")
        self.assertEqual(LEAN4.safe_ident("match"), "match_")
        self.assertEqual(LEAN4.safe_ident("2d"), "v2d")
        self.assertEqual(LEAN4.safe_ctor("def"), "defVal")

    def test_full_package_contains_all_layers(self):
        for rel in (
            "lean-toolchain",
            "lakefile.lean",
            "c/ferro_shim_common.h",
            "c/ferro_shim_common.c",
            "c/ferro_shim_core.c",
            "c/ferro_shim_frames.c",
            "c/ferro_shim_signals.c",
            "c/ferro_shim_controls.c",
            "c/ferro_shim_drawing.c",
            "c/ferro_shim_headless.c",
            "c/ferro_shim_generated.c",
            "FerroUI.lean",
            "FerroUI/Abi.lean",
            "FerroUI/Abi/Types.lean",
            "FerroUI/Abi/Constants.lean",
            "FerroUI/Abi/Core.lean",
            "FerroUI/Abi/Frames.lean",
            "FerroUI/Abi/Signals.lean",
            "FerroUI/Abi/Controls.lean",
            "FerroUI/Abi/Drawing.lean",
            "FerroUI/Abi/Headless.lean",
            "FerroUI/Generated.lean",
            "FerroUI/Enums.lean",
            "FerroUI/Ids.lean",
            "FerroUI/Frame.lean",
            "FerroUI/Signals.lean",
            "FerroUI/Controls.lean",
            "FerroUI/Handles.lean",
            "FerroUI/Builders.lean",
            "FerroUI/View.lean",
            "FerroUI/Syntax.lean",
            "FerroUI/Verified.lean",
        ):
            self.assertIn(rel, self.files)
        self.assertIn("abbrev Handle := UInt64", self.files["FerroUI/Abi/Types.lean"])
        self.assertIn("def abiVersion : Int32 := 1", self.files["FerroUI/Abi/Types.lean"])
        self.assertIn("FERRO_ABI_VERSION", self.files["FerroUI/Abi/Constants.lean"])
        self.assertIn("abbrev Button.build", self.files["FerroUI/Builders.lean"])
        self.assertIn("abbrev StackPanel := HandleOf ClassIds.StackPanel", self.files["FerroUI/Handles.lean"])
        self.assertIn("theorem netBalance_eq_zero", self.files["FerroUI/Frame.lean"])
        self.assertIn("syntax \"rsx!\"", self.files["FerroUI/Syntax.lean"])
        self.assertIn("syntax \"ui!\"", self.files["FerroUI/Syntax.lean"])
        # Verify 100% of `abi.functions` (401/401) are covered across per-area C shims with zero global symbol table
        all_c = "\n".join(v for k, v in self.files.items() if k.startswith("c/ferro_shim_") and k.endswith(".c"))
        for fn in self.model["abi"]["functions"]:
            self.assertIn(f'"{fn["name"]}"', all_c, f"missing C ABI wrapper for {fn['name']}")
        self.assertNotIn("typedef struct {", self.files["c/ferro_shim_common.c"])
        self.assertIn("-ffunction-sections", self.files["lakefile.lean"])
        self.assertIn("-Wl,-dead_strip", self.files["lakefile.lean"])
        self.assertIn("-Wl,--gc-sections", self.files["lakefile.lean"])

    def test_selection_trims_classes_areas_and_registers_entries(self):
        manifest = {
            "classes": ["Window", "Button"],
            "properties": ["Title", "Content"],
            "events": ["Click"],
            "abi": ["frames"],
        }
        sel = LEAN4.generate_files(self.model, manifest, pkg_name="ferroui_sel")
        self.assertIn("abbrev Button : ClassId", sel["FerroUI/Ids.lean"])
        self.assertNotIn("abbrev DataGrid : ClassId", sel["FerroUI/Ids.lean"])
        self.assertIn('registerTypeEntry "ferro_type_button"', sel["FerroUI/Abi/Core.lean"])
        self.assertIn("c/ferro_shim_frames.c", sel)
        self.assertNotIn("c/ferro_shim_headless.c", sel)
        self.assertNotIn("c/ferro_shim_animations.c", sel)
        self.assertNotIn("c/ferro_shim_drawing.c", sel)
        self.assertNotIn("c/ferro_shim_generated.c", sel)

    def test_lean4_manifest_functions_and_generated_areas_filter_generated_surface(self):
        manifest = {
            "classes": ["Button", "Border"],
            "functions": ["ferro_button_click_mode"],
            "abi": ["frames"],
        }
        sel = LEAN4.generate_files(self.model, manifest, pkg_name="ferroui_sel")
        self.assertIn("FerroUI/Generated.lean", sel)
        self.assertIn("c/ferro_shim_generated.c", sel)
        self.assertIn('"ferro_button_click_mode"', sel["c/ferro_shim_generated.c"])
        self.assertNotIn('"ferro_sharpen_effect_kernel_view"', sel["c/ferro_shim_generated.c"])
        self.assertIn("buttonClickMode", sel["FerroUI/Generated.lean"])

    def test_collect_manifest_reads_lean4_sources(self):
        with tempfile.TemporaryDirectory() as td:
            src = os.path.join(td, "Main.lean")
            with open(src, "w", encoding="utf-8") as f:
                f.write("""
import FerroUI
open FerroUI
def view : VNode := rsx! {
  StackPanel { spacing: 8.0,
    TextBlock { text: "Hi", fontSize: 16.0 },
    Button { content: "Go", onClick: (fun _ => pure ()) }
  }
}
""")
            collected = COLLECT.collect([td])
            self.assertIn("StackPanel", collected["classes"])
            self.assertIn("TextBlock", collected["classes"])
            self.assertIn("Button", collected["classes"])
            self.assertIn("Spacing", collected["properties"])
            self.assertIn("FontSize", collected["properties"])
            self.assertIn("Click", collected["events"])
            self.assertIn("frames", collected["abi"])

    def test_generated_lean4_bindings_are_up_to_date(self):
        for directory, manifest_path in LEAN4.targets():
            manifest = None
            pkg_name = "ferroui"
            if manifest_path:
                with open(manifest_path, encoding="utf-8") as f:
                    manifest = json.load(f)
                pkg_name = "ferroui_sel"
            expected = LEAN4.generate_files(self.model, manifest, pkg_name=pkg_name)
            for rel, text in expected.items():
                path = os.path.join(directory, rel)
                self.assertTrue(os.path.exists(path), f"missing {path}")
                with open(path, encoding="utf-8") as f:
                    self.assertEqual(f.read(), text, f"{path} is stale: python3 scripts/generate_lean4_bindings.py")

    def test_manifest_functions_and_generated_areas_filter_generated_surface(self):
        manifest = {
            "classes": ["Button", "Border"],
            "functions": ["ferro_button_click_mode"],
        }
        python_sel = PYTHON.generate(self.model, manifest)
        self.assertIn('ferro_button_click_mode = _fn("ferro_button_click_mode"', python_sel)
        self.assertNotIn('ferro_sharpen_effect_kernel_view = _fn(', python_sel)

        cpp_sel = CPP.generate(self.model, manifest)
        self.assertIn("ferro_button_click_mode(", cpp_sel)
        self.assertNotIn("ferro_sharpen_effect_kernel_view(", cpp_sel)

        zig_sel = ZIG.generate(self.model, manifest)
        self.assertIn("pub fn ferro_button_click_mode(", zig_sel)
        self.assertNotIn("pub fn ferro_sharpen_effect_kernel_view(", zig_sel)

        go_sel = dict(GO.generate(self.model, manifest))["model_v2.go"]
        self.assertIn('"ferro_button_click_mode"', go_sel)
        self.assertNotIn('"ferro_sharpen_effect_kernel_view"', go_sel)


class LuaTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        with open(LUA.MODEL, encoding="utf-8") as file:
            cls.model = json.load(file)
        cls.lua_text = LUA.generate(cls.model)
        cls.luau_text = LUA.generate_luau_types(cls.model)
        cls.c_text = LUA.generate_c_module(cls.model)

    def test_identifiers_escape_lua_keywords(self):
        self.assertEqual(LUA.snake(["font", "size"]), "font_size")
        self.assertEqual(LUA.safe("end"), "end_value")
        self.assertEqual(LUA.safe("function"), "function_value")
        self.assertEqual(LUA.safe("2d"), "v_2d")

    def test_full_lua_bindings_expose_classes_and_engine_view(self):
        self.assertIn("ferro_view_create_external_dx12", self.lua_text)
        self.assertIn("ferro_view_render_wgpu", self.lua_text)
        self.assertIn("ferro_view_update", self.lua_text)
        self.assertIn("ferro_view_inject_ray3d", self.lua_text)
        self.assertIn("FerroHandle ferro_create(int64_t type_id);", self.lua_text)
        self.assertIn("M.EngineView = EngineView", self.lua_text)
        self.assertIn("M.Button = cls", self.lua_text)
        self.assertIn("--!strict", self.luau_text)
        self.assertIn("export type EngineView =", self.luau_text)
        self.assertIn("luaopen_ferroui_native", self.c_text)

    def test_lua_selection_narrows_classes(self):
        sel = LUA.generate(self.model, {"classes": ["Button"]})
        self.assertIn("M.Button = cls", sel)
        self.assertNotIn("M.DataGrid = cls", sel)

    def test_generated_lua_bindings_are_up_to_date(self):
        out_lua = os.path.join(LUA.OUT, LUA.FILE)
        self.assertTrue(os.path.exists(out_lua), f"missing {out_lua}")
        with open(out_lua, encoding="utf-8") as f:
            self.assertEqual(f.read(), self.lua_text, "bindings/lua/full/ferroui.lua is stale")


class BloodTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        with open(BLOOD.MODEL, encoding="utf-8") as file:
            cls.model = json.load(file)
        cls.files = BLOOD.generate_package(cls.model, None)

    def test_identifiers_and_keywords(self):
        self.assertEqual(BLOOD.snake(["font", "size"]), "font_size")
        self.assertEqual(BLOOD.safe_method("type"), "type_val")
        self.assertEqual(BLOOD.safe_method("self"), "self_val")
        self.assertEqual(BLOOD.safe_method("match"), "match_val")
        self.assertEqual(BLOOD.safe_method("2d"), "p_2d")

    def test_full_blood_surface_covers_all_abi_functions_and_constants(self):
        self.assertIn("package.blood", self.files)
        self.assertIn("abi_types.blood", self.files)
        self.assertIn("abi_constants.blood", self.files)
        self.assertIn("abi_service.blood", self.files)
        self.assertIn("ids.blood", self.files)
        self.assertIn("frame.blood", self.files)
        self.assertIn("signals.blood", self.files)
        self.assertIn("controls.blood", self.files)
        self.assertIn("verified.blood", self.files)
        self.assertIn("handles.blood", self.files)
        self.assertIn("builders.blood", self.files)
        self.assertIn("generated.blood", self.files)
        self.assertIn("c/ferro_shim_common.h", self.files)
        self.assertIn("c/ferro_shim_common.c", self.files)
        self.assertIn("c/ferro_shim_generated.c", self.files)
        self.assertIn(f"ABI_VERSION: i32 = {self.model['abi_version']}i32", self.files["abi_types.blood"])

        # Every single ferroui.h function in the model is covered in per-area C11 shims.
        all_c = "\n".join(text for rel, text in self.files.items() if rel.endswith(".c"))
        for fn in self.model["abi"]["functions"]:
            name = fn["name"]
            if name.startswith("ferro_type_"):
                continue
            self.assertIn(f'"{name}"', all_c, f"missing C ABI function in Blood shims: {name}")

        # Model-format-2 primitives and compile-time marker traits.
        self.assertIn("pub struct Operation", self.files["generated.blood"])
        self.assertIn("pub struct SliceView", self.files["generated.blood"])
        self.assertIn("pub struct OpaqueHandle", self.files["generated.blood"])
        self.assertIn("pub struct MemorySpan", self.files["generated.blood"])
        self.assertIn("pub trait IsLayoutable", self.files["handles.blood"])
        self.assertIn("pub fn set_width<T: IsLayoutable>", self.files["handles.blood"])
        self.assertIn("pub fn set_is_visible<T: IsVisual>", self.files["handles.blood"])
        self.assertIn("pub fn set_margin<T: IsLayoutable>", self.files["handles.blood"])
        self.assertIn("pub fn VNode.stack_panel()", self.files["builders.blood"])

    def test_selection_trims_classes_areas_and_registers_entries(self):
        manifest = {
            "classes": ["Window", "Button"],
            "properties": ["Title", "Content"],
            "events": ["Click"],
            "abi": ["frames"],
        }
        sel = BLOOD.generate_package(self.model, manifest)
        self.assertIn("pub const BUTTON: i64 =", sel["ids.blood"])
        self.assertNotIn("pub const DATA_GRID: i64 =", sel["ids.blood"])
        self.assertIn('ferroui.abi.register_type_entry("ferro_type_button")', sel["ids.blood"])
        self.assertIn("c/ferro_shim_frames.c", sel)
        self.assertNotIn("c/ferro_shim_headless.c", sel)
        self.assertNotIn("c/ferro_shim_animations.c", sel)
        self.assertNotIn("c/ferro_shim_drawing.c", sel)
        self.assertNotIn("c/ferro_shim_generated.c", sel)

    def test_blood_manifest_functions_filter_generated_surface(self):
        manifest = {
            "classes": ["Button", "Border"],
            "functions": ["ferro_button_click_mode"],
            "abi": ["frames"],
        }
        sel = BLOOD.generate_package(self.model, manifest)
        self.assertIn("generated.blood", sel)
        self.assertIn("c/ferro_shim_generated.c", sel)
        self.assertIn('"ferro_button_click_mode"', sel["c/ferro_shim_generated.c"])
        self.assertNotIn('"ferro_sharpen_effect_kernel_view"', sel["c/ferro_shim_generated.c"])
        self.assertIn("button_click_mode", sel["generated.blood"])

    def test_collect_manifest_reads_blood_sources(self):
        with tempfile.TemporaryDirectory() as td:
            src = os.path.join(td, "main.blood")
            with open(src, "w", encoding="utf-8") as f:
                f.write("""
namespace app
pub fn view() -> ferroui.VNode {
    // DataGrid in a comment must be ignored
    ferroui.VNode.stack_panel()
        .spacing(8.0)
        .child(ferroui.VNode.text_block().text("Hi").font_size(16.0))
        .child(ferroui.VNode.button().content("Go").on_click(1i64))
}
""")
            collected = COLLECT.collect([td])
            self.assertIn("StackPanel", collected["classes"])
            self.assertIn("TextBlock", collected["classes"])
            self.assertIn("Button", collected["classes"])
            self.assertNotIn("DataGrid", collected["classes"])
            self.assertIn("Spacing", collected["properties"])
            self.assertIn("FontSize", collected["properties"])
            self.assertIn("Click", collected["events"])
            self.assertIn("frames", collected["abi"])

    def test_generated_blood_bindings_are_up_to_date(self):
        for directory, manifest_path in BLOOD.targets():
            manifest = None
            if manifest_path:
                with open(manifest_path, encoding="utf-8") as f:
                    manifest = json.load(f)
            expected = BLOOD.generate_package(self.model, manifest)
            for rel, text in expected.items():
                path = os.path.join(directory, rel)
                self.assertTrue(os.path.exists(path), f"missing {path}")
                with open(path, encoding="utf-8") as f:
                    self.assertEqual(f.read(), text, f"{path} is stale: python3 scripts/generate_blood_bindings.py")


def OSPREY_MODEL():
    with open(OSPREY.MODEL, encoding="utf-8") as f:
        return json.load(f)


if __name__ == "__main__":
    unittest.main()
