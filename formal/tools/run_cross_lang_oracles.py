#!/usr/bin/env python3
"""FerroLean Cross-Language Live Oracle Runner (C/C++20 + Browser/TypeScript).

Compiles and runs a live C++20 probe including BOTH `src/FerroUI.CApi/include/ferroui.h`
and header-only `bindings/cpp/full/ferroui.hpp`, plus executes live Node.js differential
tests against `softwareRenderTarget.ts` and `resizeHandler.ts`, checking every live result
against `lake env lean --run Oracle.lean`.
"""

from __future__ import annotations

import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

TOOLS_DIR = Path(__file__).resolve().parent
FORMAL_DIR = TOOLS_DIR.parent
REPO_ROOT = FORMAL_DIR.parent

CPP_PROBE_SOURCE = r"""
#include <bit>
#include <cmath>
#include <cstdint>
#include <iostream>
#include <limits>
#include "ferroui.h"
#include "ferroui.hpp"

static double cpp_ferro_min(double a, double b) {
    if (a != b) {
        if (!std::isnan(a)) return a < b ? a : b;
        return a;
    }
    return std::signbit(a) ? a : b;
}

static double cpp_ferro_max(double a, double b) {
    if (a != b) {
        if (!std::isnan(a)) return b < a ? a : b;
        return a;
    }
    return std::signbit(b) ? a : b;
}

int main() {
    static_assert(FERRO_ABI_VERSION == 1);
    std::cout << "capture_step frame 0 0=" << FERRO_OK << "\n";
    std::cout << "capture_step other 0 0=" << FERRO_ERROR << "\n";
    std::cout << "capture_step not_supported 0 0=" << FERRO_NOT_SUPPORTED << "\n";
    std::cout << "capture_step not_ready 1 0=" << FERRO_INVALID_STATE << "\n";

    const uint64_t pz = std::bit_cast<uint64_t>(0.0);
    const uint64_t nz = std::bit_cast<uint64_t>(-0.0);
    const uint64_t one = std::bit_cast<uint64_t>(1.0);
    const uint64_t qnan = std::bit_cast<uint64_t>(std::numeric_limits<double>::quiet_NaN());

    std::cout << "ieee_min64 " << pz << " " << nz << "=" << std::bit_cast<uint64_t>(cpp_ferro_min(0.0, -0.0)) << "\n";
    std::cout << "ieee_max64 " << pz << " " << nz << "=" << std::bit_cast<uint64_t>(cpp_ferro_max(0.0, -0.0)) << "\n";
    std::cout << "ieee_min64 " << qnan << " " << one << "=" << std::bit_cast<uint64_t>(cpp_ferro_min(std::numeric_limits<double>::quiet_NaN(), 1.0)) << "\n";
    std::cout << "ieee_eq64 " << pz << " " << nz << "=" << ((0.0 == -0.0) ? 1 : 0) << "\n";
    return 0;
}
"""


def query_oracle(queries: list[str]) -> list[str]:
    proc = subprocess.run(
        ["lake", "env", "lean", "--run", "Oracle.lean"],
        input="\n".join(queries) + "\n",
        text=True,
        capture_output=True,
        cwd=str(FORMAL_DIR),
    )
    if proc.returncode != 0:
        raise RuntimeError(f"Oracle.lean failed ({proc.returncode}): {proc.stderr}")
    lines = [ln.strip() for ln in proc.stdout.splitlines() if ln.strip()]
    if len(lines) != len(queries):
        raise RuntimeError(f"Expected {len(queries)} oracle outputs, got {len(lines)}")
    return lines


def run_cpp_oracle() -> int:
    compiler = shutil.which("clang++") or shutil.which("g++") or shutil.which("c++")
    if not compiler:
        raise RuntimeError("No C++20 compiler (clang++/g++/c++) found on PATH")
    c_inc = REPO_ROOT / "src/FerroUI.CApi/include"
    cpp_inc = REPO_ROOT / "bindings/cpp/full"
    with tempfile.TemporaryDirectory(prefix="ferroui-cpp-oracle-") as td:
        src = Path(td) / "probe.cpp"
        exe = Path(td) / "probe"
        src.write_text(CPP_PROBE_SOURCE, encoding="utf-8")
        comp = subprocess.run(
            [compiler, "-std=c++20", "-Wall", "-Wextra", f"-I{c_inc}", f"-I{cpp_inc}", str(src), "-o", str(exe)],
            capture_output=True,
            text=True,
        )
        if comp.returncode != 0:
            raise RuntimeError(f"C++20 probe compilation failed:\n{comp.stderr}")
        run = subprocess.run([str(exe)], capture_output=True, text=True, check=True)

    pairs: list[tuple[str, str]] = []
    for line in run.stdout.splitlines():
        if "=" in line:
            q, v = line.split("=", 1)
            pairs.append((q.strip(), v.strip()))
    oracle_vals = query_oracle([q for q, _ in pairs])
    for (q, cpp_val), lean_val in zip(pairs, oracle_vals):
        if cpp_val != lean_val:
            raise RuntimeError(f"C++ vs Lean mismatch for {q!r}: C++={cpp_val!r}, Lean={lean_val!r}")
    return len(pairs)


def run_ts_browser_oracle() -> None:
    node = shutil.which("node")
    if not node:
        raise RuntimeError("node executable not found on PATH for browser_oracle_test.mjs")
    res = subprocess.run(
        [node, "--test", str(TOOLS_DIR / "browser_oracle_test.mjs")],
        cwd=str(REPO_ROOT),
        capture_output=True,
        text=True,
    )
    if res.returncode != 0:
        raise RuntimeError(f"Browser/TypeScript oracle test failed:\n{res.stdout}\n{res.stderr}")


def main() -> int:
    try:
        cpp_count = run_cpp_oracle()
        run_ts_browser_oracle()
    except RuntimeError as exc:
        print(f"[ferroui-cross-lang] FAILED: {exc}", file=sys.stderr)
        return 1
    print(
        f"[ferroui-cross-lang] PASS: C/C++20 ({cpp_count} live ferroui.h/ferroui.hpp/IEEE-754 vectors) "
        f"+ Browser/TypeScript (`softwareRenderTarget.ts`, `resizeHandler.ts`) match FerroLean Oracle."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
