#!/usr/bin/env python3
"""Unit and live end-to-end Rust PGO order-file tests for scripts/perf/gen_order_file.py (#2237)."""

from __future__ import annotations

import importlib.util
import os
import platform
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT_PATH = Path(__file__).resolve().parent / "gen_order_file.py"
SPEC = importlib.util.spec_from_file_location("gen_order_file", SCRIPT_PATH)
assert SPEC is not None and SPEC.loader is not None
gen_order = importlib.util.module_from_spec(SPEC)
sys.modules["gen_order_file"] = gen_order
SPEC.loader.exec_module(gen_order)


SAMPLE_RUST_SRC = """\
#[inline(never)]
fn startup_hot(n: u64) -> u64 {
    let mut acc = 1u64;
    for i in 1..=n {
        acc = acc.wrapping_mul(31).wrapping_add(i);
    }
    acc
}

#[inline(never)]
fn startup_init(x: u64) -> u64 {
    startup_hot(x) ^ 0x55aa
}

#[inline(never)]
fn cold_rare_path(n: u64) -> u64 {
    let mut s = 0u64;
    for i in 0..n {
        s = s.wrapping_add(i.wrapping_mul(i));
    }
    s
}

fn main() {
    let arg = std::env::args().nth(1).and_then(|s| s.parse::<u64>().ok()).unwrap_or(50);
    let out = if arg == 999999 { cold_rare_path(arg) } else { startup_init(arg) };
    println!("{out}");
}
"""


class GenOrderFileTests(unittest.TestCase):
    def test_canonical_symbol_key_strips_hashes_and_prefixes(self):
        self.assertEqual(
            gen_order.canonical_symbol_key("__ZN12ferroui_base6visual6Visual6render17h0123456789abcdefE"),
            gen_order.canonical_symbol_key("_ZN12ferroui_base6visual6Visual6render17hfedcba9876543210E.llvm.1234"),
        )
        self.assertEqual(
            gen_order.canonical_symbol_key("__RNvCs9abc123_12ferroui_base4init"),
            gen_order.canonical_symbol_key("_RNvCs7xyz999_12ferroui_base4init"),
        )

    def test_two_tier_matching_resolves_hash_drift_and_preserves_tier_order(self):
        binary_syms = [
            "__ZN3app12startup_init17hbbbbbbbbbbbbbbbbE",
            "__ZN3app11startup_hot17hccccccccccccccccE",
            "__ZN3app10warm_event17hddddddddddddddddE",
            "__ZN3app9cold_path17heeeeeeeeeeeeeeeeE",
        ]
        # Profdata came from a different RUSTFLAGS stage -> different 17h...E hashes!
        tier1 = {
            "_ZN3app11startup_hot17h1111111111111111E": 5000,
            "_ZN3app12startup_init17h2222222222222222E": 100,
        }
        tier2 = {
            "_ZN3app10warm_event17h3333333333333333E": 99999,
            "_ZN3app11startup_hot17h1111111111111111E": 5000,
        }
        order, stats = gen_order.match_symbols_two_tier(binary_syms, tier1, tier2, fmt="macho")
        self.assertEqual(
            order,
            [
                "__ZN3app11startup_hot17hccccccccccccccccE",
                "__ZN3app12startup_init17hbbbbbbbbbbbbbbbbE",
                "__ZN3app10warm_event17hddddddddddddddddE",
            ],
        )
        self.assertEqual(stats.raw_exact_matched, 0)
        self.assertEqual(stats.hash_mapped_matched, 4)
        self.assertEqual(stats.tier1_symbols, 2)
        self.assertEqual(stats.tier2_symbols, 1)
        self.assertEqual(stats.match_rate_percent, 100.0)

    def test_measure_symbol_span_counts_pages_and_span(self):
        nm_syms = [
            (0x100004000, "_hot_a"),
            (0x100004080, "_hot_b"),
            (0x100084000, "_cold"),
            (0x1000C4000, "_hot_c"),
        ]
        report = gen_order.measure_symbol_span(nm_syms, ["_hot_a", "_hot_b", "_hot_c"], page_size=16384)
        self.assertEqual(report.matched_symbols, 3)
        self.assertEqual(report.span_bytes, 0x1000C4000 - 0x100004000)
        self.assertEqual(report.distinct_pages, 2)

    def test_bolt_command(self):
        cmd = gen_order.bolt_command("app", "perf.fdata", "app.bolt")
        self.assertEqual(cmd[0], "llvm-bolt")
        self.assertIn("-reorder-blocks=ext-tsp", cmd)
        self.assertIn("-reorder-functions=hfsort+", cmd)
        self.assertIn("-split-all-cold", cmd)

    def test_coff_format_and_link_arg_by_platform(self):
        with tempfile.TemporaryDirectory() as tmp:
            order = Path(tmp) / "startup.order"
            self.assertEqual(
                gen_order.link_arg_for_order_file(order, fmt="macho"),
                f"-Wl,-order_file,{order.resolve()}",
            )
            self.assertEqual(
                gen_order.link_arg_for_order_file(order, fmt="elf"),
                f"-Wl,--symbol-ordering-file={order.resolve()}",
            )
            self.assertEqual(
                gen_order.link_arg_for_order_file(order, fmt="coff"),
                f"/ORDER:@{order.resolve()}",
            )
            self.assertEqual(gen_order.resolve_format("auto", system="Windows"), "coff")
            binary_syms = ["_ZN3app11startup_hot17hccccccccccccccccE"]
            tier1 = {"_ZN3app11startup_hot17h1111111111111111E": 500}
            emitted, stats = gen_order.match_symbols_two_tier(binary_syms, tier1, fmt="coff")
            self.assertEqual(emitted, ["_ZN3app11startup_hot17hccccccccccccccccE"])
            self.assertEqual(stats.match_rate_percent, 100.0)
            self.assertEqual(gen_order.main(["--out", str(order), "--format", "coff", "--print-link-flag"]), 0)

    @unittest.skipUnless(shutil.which("rustc") and shutil.which("nm"), "requires rustc and nm")
    def test_end_to_end_rust_pgo_order_file_relink(self):
        # Verify hash-stripped order-file generation and relinking on a real Rust PGO binary.
        try:
            llvm_profdata = gen_order.find_llvm_profdata()
        except SystemExit:
            self.skipTest("llvm-profdata not installed")

        with tempfile.TemporaryDirectory(prefix="ferroui-order-e2e-") as tmp:
            root = Path(tmp)
            src = root / "app.rs"
            src.write_text(SAMPLE_RUST_SRC, encoding="utf-8")
            profraw_dir = root / "profraw"
            profraw_dir.mkdir()
            profdata = root / "startup.profdata"
            gen_bin = root / "app_gen"
            pgo_bin = root / "app_pgo"
            ord_bin = root / "app_ordered"
            order_file = root / "startup.order"

            # Stage 1: profile-generate build and startup execution.
            subprocess.run(
                ["rustc", "-O", f"-Cprofile-generate={profraw_dir}", str(src), "-o", str(gen_bin)],
                check=True,
                capture_output=True,
                text=True,
            )
            env = {**os.environ, "LLVM_PROFILE_FILE": str(profraw_dir / "run-%p.profraw")}
            out1 = subprocess.check_output([str(gen_bin), "50"], env=env, text=True).strip()
            raws = list(profraw_dir.glob("*.profraw"))
            self.assertTrue(raws)
            subprocess.run([llvm_profdata, "merge", "-o", str(profdata), *(str(r) for r in raws)], check=True)

            # Stage 2: profile-use build (produces different RUSTFLAGS -> different Rust symbol hashes).
            subprocess.run(
                ["rustc", "-O", f"-Cprofile-use={profdata}", str(src), "-o", str(pgo_bin)],
                check=True,
                capture_output=True,
                text=True,
            )

            # Generate hash-mapped order file from profdata + Stage 2 binary's nm symbols.
            rc = gen_order.main([
                "--binary", str(pgo_bin),
                "--startup-profdata", str(profdata),
                "--llvm-profdata", llvm_profdata,
                "--out", str(order_file),
            ])
            self.assertEqual(rc, 0)
            emitted = [line.strip() for line in order_file.read_text(encoding="utf-8").splitlines() if line.strip()]
            self.assertTrue(any("startup_hot" in sym for sym in emitted), emitted)
            self.assertFalse(any("cold_rare_path" in sym for sym in emitted), emitted)

            # Stage 3: relink with linker order file (-Wl,-order_file on macOS; --symbol-ordering-file on LLD/Linux).
            if platform.system() == "Darwin":
                link_arg = f"-Clink-arg=-Wl,-order_file,{order_file}"
                subprocess.run(
                    ["rustc", "-O", f"-Cprofile-use={profdata}", link_arg, str(src), "-o", str(ord_bin)],
                    check=True,
                    capture_output=True,
                    text=True,
                )
                out2 = subprocess.check_output([str(ord_bin), "50"], text=True).strip()
                self.assertEqual(out1, out2)
                report = gen_order.measure_symbol_span(
                    gen_order.read_nm_text_symbols(ord_bin),
                    emitted,
                    page_size=16384,
                )
                self.assertGreaterEqual(report.matched_symbols, 2)
                self.assertEqual(report.distinct_pages, 1)


if __name__ == "__main__":
    unittest.main()
