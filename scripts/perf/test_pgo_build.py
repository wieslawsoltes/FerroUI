#!/usr/bin/env python3
"""Unit tests for scripts/perf/pgo_build.py (#2235)."""

from __future__ import annotations

import importlib.util
import json
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT_PATH = Path(__file__).resolve().parent / "pgo_build.py"
SPEC = importlib.util.spec_from_file_location("pgo_build", SCRIPT_PATH)
assert SPEC is not None and SPEC.loader is not None
pgo_build = importlib.util.module_from_spec(SPEC)
sys.modules["pgo_build"] = pgo_build
SPEC.loader.exec_module(pgo_build)


SAMPLE_PROFDATA_SHOW = """\
Counters:
  _RNvCs123_4test3hot:
    Hash: 0x0000000000000001
    Counters: 2
    Block counts: [1420, 310]
  _RNvCs123_4test4cold:
    Hash: 0x0000000000000002
    Counters: 1
    Block counts: [0]
  _RNvCs123_4test5cold2:
    Hash: 0x0000000000000003
    Counters: 1
    Block counts: [0]
  _RNvCs123_4test4warm:
    Hash: 0x0000000000000004
    Counters: 1
    Block counts: [0, 0, 5]
Instrumentation level: IR  entry_first = 0
Functions shown: 4
Total functions: 4
Maximum function count: 1420
"""

SAMPLE_SIZE_MACOS = """\
Segment __PAGEZERO: 4294967296
Segment __TEXT: 18595840
\tSection __text: 13154304
\tSection __stubs: 4920
"""

SAMPLE_SIZE_LINUX = """\
binary  :
section               size      addr
.init                   27   4198400
.text             13154304   4202496
.fini                   13  17356800
"""


class PgoBuildTests(unittest.TestCase):
    def test_parse_rustc_llvm_major(self):
        sample = "rustc 1.90.0 (1159e78c4 2025-09-14)\nhost: aarch64-apple-darwin\nLLVM version: 20.1.8\n"
        self.assertEqual(pgo_build.parse_rustc_llvm_major(sample), 20)
        self.assertIsNone(pgo_build.parse_rustc_llvm_major("rustc unknown"))

    def test_parse_profdata_census(self):
        census = pgo_build.parse_profdata_census(SAMPLE_PROFDATA_SHOW)
        self.assertEqual(census.total_functions, 4)
        self.assertEqual(census.executed_functions, 2)
        self.assertEqual(census.cold_functions, 2)
        self.assertEqual(census.cold_percent, 50.0)
        self.assertEqual(census.max_entry_count, 1420)

    def test_extract_crate_and_parse_crate_census(self):
        self.assertEqual(
            pgo_build.extract_crate_from_symbol("cgu0;_ZN20ferroui_themes_winui6styles4init17h0123456789abcdefE"),
            "ferroui_themes_winui",
        )
        self.assertEqual(
            pgo_build.extract_crate_from_symbol("__ZN55_$LT$ferroui_controls..button..Button$u20$as$u20$Eq$GT$2eq17h0123456789abcdefE"),
            "ferroui_controls",
        )
        self.assertEqual(
            pgo_build.extract_crate_from_symbol("_RNvCs4aB9_12ferroui_base6layout"),
            "ferroui_base",
        )
        self.assertEqual(
            pgo_build.extract_crate_from_symbol("plain_c_helper"),
            "<native/other>",
        )
        sample = """\
Counters:
  cgu0;_ZN20ferroui_themes_winui6styles1a17h0000000000000001E:
    Hash: 0x1
    Counters: 1
    Block counts: [0]
  cgu0;_ZN20ferroui_themes_winui6styles1b17h0000000000000002E:
    Hash: 0x2
    Counters: 1
    Block counts: [0]
  __ZN12ferroui_base6layout6render17h0000000000000003E:
    Hash: 0x3
    Counters: 2
    Block counts: [0, 950]
  _RNvCs4aB9_12ferroui_base4cold:
    Hash: 0x4
    Counters: 1
    Block counts: [0]
"""
        crates = pgo_build.parse_crate_census(sample)
        self.assertEqual(crates[0].crate, "ferroui_themes_winui")
        self.assertEqual(crates[0].cold_functions, 2)
        self.assertEqual(crates[0].executed_functions, 0)
        self.assertEqual(crates[0].cold_percent, 100.0)
        self.assertEqual(crates[1].crate, "ferroui_base")
        self.assertEqual(crates[1].total_functions, 2)
        self.assertEqual(crates[1].executed_functions, 1)
        self.assertEqual(crates[1].cold_functions, 1)
        self.assertEqual(crates[1].max_entry_count, 950)

    def test_parse_text_section_bytes(self):
        self.assertEqual(pgo_build.parse_text_section_bytes(SAMPLE_SIZE_MACOS, system="Darwin"), 13154304)
        self.assertEqual(pgo_build.parse_text_section_bytes(SAMPLE_SIZE_LINUX, system="Linux"), 13154304)

    def test_build_cargo_command_supports_fcargo_and_hybrid_cold_crates(self):
        cmd = pgo_build.build_cargo_command(
            cargo="/Volumes/1TB-macOS/fcargo",
            package="ferroui-gui-bench",
            bin_name="ferroui-gui-bench",
            profile="release",
            no_default_features=True,
            features="quartz",
            hybrid_cold_crates=("ferroui-themes-winui", "ferroui-controls"),
            lto="thin",
        )
        self.assertEqual(cmd[:7], [
            "/Volumes/1TB-macOS/fcargo", "build", "--locked", "--release",
            "-p", "ferroui-gui-bench", "--bin",
        ])
        self.assertIn("--no-default-features", cmd)
        self.assertIn('profile.release.lto="thin"', cmd)
        self.assertIn('profile.release.package.ferroui-themes-winui.opt-level="z"', cmd)
        self.assertIn('profile.release.package.ferroui-controls.opt-level="z"', cmd)

    def test_stage_rustflags_and_order_file_by_platform(self):
        with tempfile.TemporaryDirectory() as tmp:
            prof = Path(tmp) / "full.profdata"
            order = Path(tmp) / "startup.order"
            mac_flags = pgo_build.stage_rustflags(
                base_rustflags="-C target-cpu=native",
                profile_use=prof,
                order_file=order,
                system="Darwin",
            )
            self.assertIn("-C target-cpu=native", mac_flags)
            self.assertIn(f"-C profile-use={prof.resolve()}", mac_flags)
            self.assertIn("-C llvm-args=-pgo-warn-missing-function", mac_flags)
            self.assertIn(f"-C link-arg=-Wl,-order_file,{order.resolve()}", mac_flags)

            lin_flags = pgo_build.stage_rustflags(
                base_rustflags="",
                profile_use=prof,
                order_file=order,
                system="Linux",
            )
            self.assertIn(f"-C link-arg=-Wl,--symbol-ordering-file={order.resolve()}", lin_flags)

    def test_dry_run_writes_summary_and_does_not_require_cargo(self):
        with tempfile.TemporaryDirectory() as tmp:
            work = Path(tmp) / "work"
            summary_path = Path(tmp) / "summary.json"
            rc = pgo_build.main([
                "--package", "ferroui-gui-bench",
                "--bin", "ferroui-gui-bench",
                "--no-default-features",
                "--features", "quartz",
                "--hybrid-cold-crates", "default",
                "--startup-cmd", "{bin} --backend quartz --surface raster --only app:30",
                "--train-cmd", "{bin} --backend quartz --surface raster --only app:300",
                "--work-dir", str(work),
                "--json-out", str(summary_path),
                "--dry-run",
            ])
            self.assertEqual(rc, 0)
            data = json.loads(summary_path.read_text(encoding="utf-8"))
            self.assertEqual(data["package"], "ferroui-gui-bench")
            self.assertEqual(data["hybrid_cold_crates"], list(pgo_build.DEFAULT_COLD_CRATES))
            self.assertTrue(data["startup_profdata"].endswith("startup.profdata"))
            self.assertTrue(data["full_profdata"].endswith("full.profdata"))


if __name__ == "__main__":
    unittest.main()
