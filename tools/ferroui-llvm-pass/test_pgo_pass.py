#!/usr/bin/env python3
"""End-to-end verification tests for PGO-guided passes in tools/ferroui-llvm-pass (#2236).

Runs `opt --load-pass-plugin=<libferroui_size_pass.{dylib,so}>` over synthetic LLVM IR with
`!prof !"function_entry_count"` metadata and verifies:
  1. `ferroui-merge-similar` skips hot functions (entry_count >= threshold) and merges
     structurally-similar zero-count cold functions into a shared `__ferroui_merged_*` core.
  2. `ferroui-pgo-cold-opt` marks zero-count local functions `minsize` + `cold` and strips
     `inlinehint` without touching hot functions.
  3. `ferroui-emit-order` emits surviving functions with entry_count > 0 sorted descending
     by exact `F.getName()`, with automatic Mach-O `_` vs ELF empty prefix.
"""

from __future__ import annotations

import argparse
import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


IR_TEMPLATE = """\
target triple = "{triple}"

@g_hot_a = internal constant i64 1001
@g_hot_b = internal constant i64 1002
@g_cold_a = internal constant i64 2001
@g_cold_b = internal constant i64 2002
@g_cold_c = internal constant i64 2003

define internal i64 @hot_dup_a(i64 %x) #0 !prof !0 {{
entry:
  %p = load i64, ptr @g_hot_a, align 8
  %a = add i64 %x, %p
  %b = mul i64 %a, 3
  %c = xor i64 %b, 17
  %d = add i64 %c, %p
  %e = sub i64 %d, 5
  %f = mul i64 %e, 7
  %g = xor i64 %f, %a
  %h = add i64 %g, %p
  %i = sub i64 %h, 11
  %j = add i64 %i, %b
  ret i64 %j
}}

define internal i64 @hot_dup_b(i64 %x) #0 !prof !1 {{
entry:
  %p = load i64, ptr @g_hot_b, align 8
  %a = add i64 %x, %p
  %b = mul i64 %a, 3
  %c = xor i64 %b, 17
  %d = add i64 %c, %p
  %e = sub i64 %d, 5
  %f = mul i64 %e, 7
  %g = xor i64 %f, %a
  %h = add i64 %g, %p
  %i = sub i64 %h, 11
  %j = add i64 %i, %b
  ret i64 %j
}}

define internal i64 @cold_dup_a(i64 %x) #0 !prof !2 {{
entry:
  %p = load i64, ptr @g_cold_a, align 8
  %a = add i64 %x, %p
  %b = mul i64 %a, 3
  %c = xor i64 %b, 17
  %d = add i64 %c, %p
  %e = sub i64 %d, 5
  %f = mul i64 %e, 7
  %g = xor i64 %f, %a
  %h = add i64 %g, %p
  %i = sub i64 %h, 11
  %j = add i64 %i, %b
  ret i64 %j
}}

define internal i64 @cold_dup_b(i64 %x) #0 !prof !2 {{
entry:
  %p = load i64, ptr @g_cold_b, align 8
  %a = add i64 %x, %p
  %b = mul i64 %a, 3
  %c = xor i64 %b, 17
  %d = add i64 %c, %p
  %e = sub i64 %d, 5
  %f = mul i64 %e, 7
  %g = xor i64 %f, %a
  %h = add i64 %g, %p
  %i = sub i64 %h, 11
  %j = add i64 %i, %b
  ret i64 %j
}}

define internal i64 @cold_dup_c(i64 %x) #0 !prof !2 {{
entry:
  %p = load i64, ptr @g_cold_c, align 8
  %a = add i64 %x, %p
  %b = mul i64 %a, 3
  %c = xor i64 %b, 17
  %d = add i64 %c, %p
  %e = sub i64 %d, 5
  %f = mul i64 %e, 7
  %g = xor i64 %f, %a
  %h = add i64 %g, %p
  %i = sub i64 %h, 11
  %j = add i64 %i, %b
  ret i64 %j
}}

define internal i64 @warm_helper(i64 %x) #0 !prof !3 {{
entry:
  %y = add i64 %x, 42
  ret i64 %y
}}

define i64 @entry_main(i64 %x) !prof !4 {{
entry:
  %r1 = call i64 @hot_dup_a(i64 %x)
  %r2 = call i64 @hot_dup_b(i64 %r1)
  %r3 = call i64 @cold_dup_a(i64 %r2)
  %r4 = call i64 @cold_dup_b(i64 %r3)
  %r5 = call i64 @cold_dup_c(i64 %r4)
  %r6 = call i64 @warm_helper(i64 %r5)
  ret i64 %r6
}}

attributes #0 = {{ inlinehint }}

!0 = !{{!"function_entry_count", i64 5000}}
!1 = !{{!"function_entry_count", i64 3000}}
!2 = !{{!"function_entry_count", i64 0}}
!3 = !{{!"function_entry_count", i64 42}}
!4 = !{{!"function_entry_count", i64 1}}
"""

PLUGIN_PATH = ""
OPT_PATH = ""


def extract_function_body(ir: str, name: str) -> str:
    match = re.search(rf"define [^{{]*@{re.escape(name)}\([^)]*\)[^{{]*\{{(.*?)\n\}}", ir, re.S)
    assert match is not None, f"function @{name} not found in IR"
    return match.group(0)


def extract_attr_groups(ir: str) -> dict[str, str]:
    return dict(re.findall(r"^attributes (#\d+) = \{([^}]*)\}", ir, re.M))


class PgoPassTests(unittest.TestCase):
    def run_pipeline(self, triple: str, extra_args: list[str] | None = None) -> tuple[str, str, list[str]]:
        with tempfile.TemporaryDirectory(prefix="ferroui-pass-test-") as tmp:
            inp = Path(tmp) / "input.ll"
            out = Path(tmp) / "output.ll"
            order = Path(tmp) / "startup.order"
            inp.write_text(IR_TEMPLATE.format(triple=triple), encoding="utf-8")
            cmd = [
                OPT_PATH,
                f"--load-pass-plugin={PLUGIN_PATH}",
                f"-ferroui-emit-order-file={order}",
                "-ferroui-order-prefix=auto",
                "-passes=ferroui-size-pipeline,verify",
                "-S",
                *(extra_args or []),
                str(inp),
                "-o",
                str(out),
            ]
            proc = subprocess.run(cmd, text=True, capture_output=True, check=False)
            self.assertEqual(proc.returncode, 0, f"opt failed:\n{proc.stderr}")
            order_lines = [line.strip() for line in order.read_text(encoding="utf-8").splitlines() if line.strip()]
            return out.read_text(encoding="utf-8"), proc.stderr, order_lines

    def test_pgo_gates_hot_merges_marks_cold_minsize_and_emits_macos_order(self):
        ir, stderr, order = self.run_pipeline("arm64-apple-macosx15.0.0")

        # 1. Hot functions must NOT be merged into __ferroui_merged_0.
        hot_a = extract_function_body(ir, "hot_dup_a")
        hot_b = extract_function_body(ir, "hot_dup_b")
        self.assertNotIn("__ferroui_merged_", hot_a)
        self.assertNotIn("__ferroui_merged_", hot_b)

        # 2. Cold duplicates MUST be merged into a shared core.
        self.assertIn("define internal fastcc i64 @__ferroui_merged_0(", ir)
        for name in ("cold_dup_a", "cold_dup_b", "cold_dup_c"):
            body = extract_function_body(ir, name)
            self.assertIn("call fastcc i64 @__ferroui_merged_0(", body, name)

        # 3. Cold local functions get minsize + cold (and lose inlinehint); hot functions stay hot.
        groups = extract_attr_groups(ir)
        def attrs_of(fn_name: str) -> str:
            header = extract_function_body(ir, fn_name).splitlines()[0]
            m = re.search(r"(#\d+)", header)
            return groups.get(m.group(1), "") if m else ""

        self.assertIn("minsize", attrs_of("cold_dup_a"))
        self.assertIn("cold", attrs_of("cold_dup_a"))
        self.assertNotIn("inlinehint", attrs_of("cold_dup_a"))
        self.assertNotIn("minsize", attrs_of("hot_dup_a"))
        self.assertNotIn("cold", attrs_of("hot_dup_a"))

        # 4. Exact post-pass order file sorted descending by entry count, Mach-O '_' prefix, no cold symbols.
        self.assertEqual(order, ["_hot_dup_a", "_hot_dup_b", "_warm_helper", "_entry_main"])
        self.assertIn("hot_skipped=2", stderr)
        self.assertIn("marked 3 cold local functions minsize+cold", stderr)

    def test_elf_triple_emits_unprefixed_order_and_zero_threshold_merges_all(self):
        ir, _, order = self.run_pipeline("x86_64-unknown-linux-gnu", extra_args=["-ferroui-pgo-hot-threshold=0"])
        # With threshold=0, all 5 structurally similar functions merge into __ferroui_merged_0,
        # which inherits the aggregate entry count (5000 + 3000 = 8000) and orders first (unprefixed ELF).
        self.assertEqual(order, ["__ferroui_merged_0", "hot_dup_a", "hot_dup_b", "warm_helper", "entry_main"])
        self.assertIn("call fastcc i64 @__ferroui_merged_0(", extract_function_body(ir, "hot_dup_a"))

    def test_non_pgo_module_preserves_legacy_behavior(self):
        # Without !prof metadata: all duplicates merge (hot_skipped=0), no function gets minsize/cold,
        # and the order file is created empty cleanly.
        non_pgo_ir = re.sub(r"\s*!prof !\d+", "", IR_TEMPLATE.format(triple="arm64-apple-macosx15.0.0"))
        non_pgo_ir = re.sub(r"^!\d+ = !\{.*\}\n?", "", non_pgo_ir, flags=re.M)
        with tempfile.TemporaryDirectory(prefix="ferroui-pass-nopgo-") as tmp:
            inp = Path(tmp) / "input.ll"
            out = Path(tmp) / "output.ll"
            order = Path(tmp) / "startup.order"
            inp.write_text(non_pgo_ir, encoding="utf-8")
            cmd = [
                OPT_PATH,
                f"--load-pass-plugin={PLUGIN_PATH}",
                f"-ferroui-emit-order-file={order}",
                "-ferroui-order-prefix=auto",
                "-passes=ferroui-size-pipeline,verify",
                "-S",
                str(inp),
                "-o",
                str(out),
            ]
            proc = subprocess.run(cmd, text=True, capture_output=True, check=False)
            self.assertEqual(proc.returncode, 0, f"opt failed:\n{proc.stderr}")
            ir = out.read_text(encoding="utf-8")
            self.assertIn("define internal fastcc i64 @__ferroui_merged_0(", ir)
            for name in ("hot_dup_a", "hot_dup_b", "cold_dup_a", "cold_dup_b", "cold_dup_c"):
                self.assertIn("call fastcc i64 @__ferroui_merged_0(", extract_function_body(ir, name), name)
            groups = extract_attr_groups(ir)
            for group_attrs in groups.values():
                self.assertNotIn("minsize", group_attrs)
                self.assertNotIn("cold", group_attrs)
            self.assertEqual(order.read_text(encoding="utf-8").strip(), "")
            self.assertIn("hot_skipped=0", proc.stderr)

    def test_v0_mangled_oop_trim_and_ferro_object_type(self):
        # Rust v0 mangled symbols:
        # - `_RNvMs_NtCs1234_12ferroui_base14property_store11StyledCodec10unregister`
        # - `_RNvNtCs1234_12ferroui_base11type_system17FERRO_OBJECT_TYPE`
        # - `_RNvNtCs1234_12ferroui_base8metadata6MARKUP`
        v0_ir = """\
target triple = "x86_64-unknown-linux-gnu"

@_RNvNtCs1234_12ferroui_base8metadata6MARKUP = internal constant i64 99
@_RNvNtCs1234_12ferroui_base11type_system17FERRO_OBJECT_TYPE = internal constant { ptr, i64 } {
  ptr @_RNvNtCs1234_12ferroui_base8metadata6MARKUP,
  i64 1
}

define internal void @_RNvMs_NtCs1234_12ferroui_base14property_store11StyledCodec10unregister(ptr %p) {
entry:
  store i64 42, ptr %p, align 8
  ret void
}

define ptr @keep_roots(ptr %p) {
entry:
  call void @_RNvMs_NtCs1234_12ferroui_base14property_store11StyledCodec10unregister(ptr %p)
  ret ptr @_RNvNtCs1234_12ferroui_base11type_system17FERRO_OBJECT_TYPE
}
"""
        with tempfile.TemporaryDirectory(prefix="ferroui-pass-v0-") as tmp:
            inp = Path(tmp) / "v0.ll"
            out = Path(tmp) / "v0_out.ll"
            inp.write_text(v0_ir, encoding="utf-8")
            cmd = [
                OPT_PATH,
                f"--load-pass-plugin={PLUGIN_PATH}",
                "-passes=ferroui-oop-trim,globaldce,verify",
                "-S",
                str(inp),
                "-o",
                str(out),
            ]
            proc = subprocess.run(cmd, text=True, capture_output=True, check=False)
            self.assertEqual(proc.returncode, 0, f"opt failed:\n{proc.stderr}")
            ir = out.read_text(encoding="utf-8")
            self.assertIn("nulled_markup_slots=1", proc.stderr)
            self.assertIn("cut_unregister_routes=1", proc.stderr)
            self.assertNotIn("MARKUP", ir)
            self.assertNotIn("store i64 42", ir)

    def test_vfe_wpd_elides_noop_devirtualizes_monomorphic_and_nulls_dead_slots(self):
        vfe_ir = """\
target triple = "x86_64-unknown-linux-gnu"

%VTable = type { ptr, ptr, ptr }

define internal void @slot0_noop(ptr %self) {
entry:
  ret void
}

define internal i64 @slot1_mono(ptr %self, i64 %x) {
entry:
  %r = add i64 %x, 7
  ret i64 %r
}

define internal void @slot2_dead(ptr %self) {
entry:
  store i64 999, ptr %self, align 8
  ret void
}

@MyClass_VTABLE = internal constant %VTable {
  ptr @slot0_noop,
  ptr @slot1_mono,
  ptr @slot2_dead
}

define i64 @dispatch(ptr %self, i64 %x) {
entry:
  %s0_ptr = getelementptr inbounds %VTable, ptr @MyClass_VTABLE, i32 0, i32 0
  %f0 = load ptr, ptr %s0_ptr, align 8
  call void %f0(ptr %self)
  %s1_ptr = getelementptr inbounds %VTable, ptr @MyClass_VTABLE, i32 0, i32 1
  %f1 = load ptr, ptr %s1_ptr, align 8
  %res = call i64 %f1(ptr %self, i64 %x)
  ret i64 %res
}
"""
        with tempfile.TemporaryDirectory(prefix="ferroui-pass-vfe-") as tmp:
            inp = Path(tmp) / "vfe.ll"
            out = Path(tmp) / "vfe_out.ll"
            inp.write_text(vfe_ir, encoding="utf-8")
            cmd = [
                OPT_PATH,
                f"--load-pass-plugin={PLUGIN_PATH}",
                "-passes=ferroui-vfe-wpd,globaldce,verify",
                "-S",
                str(inp),
                "-o",
                str(out),
            ]
            proc = subprocess.run(cmd, text=True, capture_output=True, check=False)
            self.assertEqual(proc.returncode, 0, f"opt failed:\n{proc.stderr}")
            ir = out.read_text(encoding="utf-8")
            self.assertIn("noop_calls_elided=1", proc.stderr)
            self.assertIn("devirt_calls=1", proc.stderr)
            self.assertIn("call i64 @slot1_mono(", ir)
            self.assertNotIn("define internal void @slot2_dead", ir)

    def test_relative_vtables_lowers_to_pc_relative_i32_table(self):
        rvt_ir = """\
target triple = "x86_64-unknown-linux-gnu"

%FlatVTable = type { ptr, ptr, ptr }

define internal i64 @impl_a(i64 %x) {
entry:
  %r = add i64 %x, 1
  ret i64 %r
}

define internal i64 @impl_b(i64 %x) {
entry:
  %r = add i64 %x, 2
  ret i64 %r
}

@Leaf_VTABLE = internal constant %FlatVTable {
  ptr @impl_a,
  ptr @impl_b,
  ptr null
}

define i64 @call_both(i64 %x) {
entry:
  %p0 = getelementptr inbounds %FlatVTable, ptr @Leaf_VTABLE, i32 0, i32 0
  %f0 = load ptr, ptr %p0, align 8
  %a = call i64 %f0(i64 %x)
  %p1 = getelementptr inbounds %FlatVTable, ptr @Leaf_VTABLE, i32 0, i32 1
  %f1 = load ptr, ptr %p1, align 8
  %b = call i64 %f1(i64 %a)
  ret i64 %b
}
"""
        with tempfile.TemporaryDirectory(prefix="ferroui-pass-rvt-") as tmp:
            inp = Path(tmp) / "rvt.ll"
            out = Path(tmp) / "rvt_out.ll"
            inp.write_text(rvt_ir, encoding="utf-8")
            cmd = [
                OPT_PATH,
                f"--load-pass-plugin={PLUGIN_PATH}",
                "-passes=ferroui-relative-vtables,verify",
                "-S",
                str(inp),
                "-o",
                str(out),
            ]
            proc = subprocess.run(cmd, text=True, capture_output=True, check=False)
            self.assertEqual(proc.returncode, 0, f"opt failed:\n{proc.stderr}")
            ir = out.read_text(encoding="utf-8")
            self.assertIn("lowered 1 VTables (3 ptr->i32 slots", proc.stderr)
            self.assertIn("@Leaf_VTABLE.relvt = internal unnamed_addr constant [3 x i32]", ir)
            self.assertIn("@llvm.load.relative.i32", ir)
            self.assertNotIn("@Leaf_VTABLE = internal constant", ir)

    def test_vfe_wpd_preserves_non_call_loads_during_devirt(self):
        vfe_ir = """\
target triple = "x86_64-unknown-linux-gnu"

%VTable = type { ptr, ptr }

define internal i64 @slot0_mono(i64 %x) {
entry:
  %r = add i64 %x, 1
  ret i64 %r
}

define internal void @slot1_identity(ptr %p) {
entry:
  ret void
}

@CmpClass_VTABLE = internal constant %VTable {
  ptr @slot0_mono,
  ptr @slot1_identity
}

define i1 @devirt_and_compare(i64 %x, ptr %expected) {
entry:
  %p0 = getelementptr inbounds %VTable, ptr @CmpClass_VTABLE, i32 0, i32 0
  %f0 = load ptr, ptr %p0, align 8
  %v = call i64 %f0(i64 %x)
  %p1 = getelementptr inbounds %VTable, ptr @CmpClass_VTABLE, i32 0, i32 1
  %f1 = load ptr, ptr %p1, align 8
  %eq = icmp eq ptr %f1, %expected
  ret i1 %eq
}
"""
        with tempfile.TemporaryDirectory(prefix="ferroui-pass-vfe-noncall-") as tmp:
            inp = Path(tmp) / "vfe_nc.ll"
            out = Path(tmp) / "vfe_nc_out.ll"
            inp.write_text(vfe_ir, encoding="utf-8")
            cmd = [
                OPT_PATH,
                f"--load-pass-plugin={PLUGIN_PATH}",
                "-passes=ferroui-vfe-wpd,verify",
                "-S",
                str(inp),
                "-o",
                str(out),
            ]
            proc = subprocess.run(cmd, text=True, capture_output=True, check=False)
            self.assertEqual(proc.returncode, 0, f"opt failed:\n{proc.stderr}")
            ir = out.read_text(encoding="utf-8")
            # Slot 0 devirtualizes, while slot 1 (non-call identity load) MUST stay @slot1_identity, NOT null!
            self.assertIn("call i64 @slot0_mono(", ir)
            self.assertIn("ptr @slot1_identity", ir)

    def test_relative_vtables_skips_macho(self):
        macho_ir = """\
target triple = "arm64-apple-macosx15.0.0"

%FlatVTable = type { ptr, ptr }

define internal i64 @impl_a(i64 %x) {
entry:
  ret i64 %x
}

define internal i64 @impl_b(i64 %x) {
entry:
  ret i64 %x
}

@Leaf_VTABLE = internal constant %FlatVTable {
  ptr @impl_a,
  ptr @impl_b
}

define i64 @call_a(i64 %x) {
entry:
  %p0 = getelementptr inbounds %FlatVTable, ptr @Leaf_VTABLE, i32 0, i32 0
  %f0 = load ptr, ptr %p0, align 8
  %r = call i64 %f0(i64 %x)
  ret i64 %r
}
"""
        with tempfile.TemporaryDirectory(prefix="ferroui-pass-rvt-macho-") as tmp:
            inp = Path(tmp) / "rvt_macho.ll"
            out = Path(tmp) / "rvt_macho_out.ll"
            inp.write_text(macho_ir, encoding="utf-8")
            cmd = [
                OPT_PATH,
                f"--load-pass-plugin={PLUGIN_PATH}",
                "-passes=ferroui-relative-vtables,verify",
                "-S",
                str(inp),
                "-o",
                str(out),
            ]
            proc = subprocess.run(cmd, text=True, capture_output=True, check=False)
            self.assertEqual(proc.returncode, 0, f"opt failed:\n{proc.stderr}")
            ir = out.read_text(encoding="utf-8")
            self.assertNotIn(".relvt", ir)
            self.assertIn("@Leaf_VTABLE = internal constant", ir)


def main() -> int:
    global PLUGIN_PATH, OPT_PATH
    parser = argparse.ArgumentParser(description=__doc__.split("\n", maxsplit=1)[0])
    parser.add_argument("--plugin", required=True, help="Path to libferroui_size_pass.{dylib,so}")
    parser.add_argument("--opt", required=True, help="Path to matching LLVM opt binary")
    args, remaining = parser.parse_known_args()
    PLUGIN_PATH = os.path.abspath(args.plugin)
    OPT_PATH = os.path.abspath(args.opt)
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(PgoPassTests)
    result = unittest.TextTestRunner(verbosity=2).run(suite)
    return 0 if result.wasSuccessful() else 1


if __name__ == "__main__":
    sys.exit(main())
