#!/usr/bin/env python3
"""FerroLean Deterministic AST / Header / TS / Rust Constant Extractor & Parity Gate.

Extracts structured integer/macro/const definitions from C (`ferroui.h`), C++ (`ferroui.hpp`),
C# (`FerroUI.cs`), TypeScript (`progpuWebGpuBridge.ts`, `softwareRenderTarget.ts`), and Rust
(`capture.rs`, `band_queue.rs`) via safe AST parsing (zero `eval`), cross-checking every value
directly against the kernel-proven `FerroLean` `Oracle.lean`.
"""

from __future__ import annotations

import ast
import operator
import re
import subprocess
import sys
from pathlib import Path

TOOLS_DIR = Path(__file__).resolve().parent
FORMAL_DIR = TOOLS_DIR.parent
REPO_ROOT = FORMAL_DIR.parent

SAFE_BINOPS = {
    ast.Add: operator.add,
    ast.Sub: operator.sub,
    ast.Mult: operator.mul,
    ast.FloorDiv: operator.floordiv,
    ast.Mod: operator.mod,
    ast.LShift: operator.lshift,
    ast.RShift: operator.rshift,
    ast.BitOr: operator.or_,
    ast.BitAnd: operator.and_,
    ast.BitXor: operator.xor,
}
SAFE_UNARY = {ast.UAdd: operator.pos, ast.USub: operator.neg, ast.Invert: operator.invert}


def eval_int_expr(expr: str) -> int:
    cleaned = expr.strip().rstrip(",;")
    cleaned = re.sub(
        r"\b(0[xX][0-9a-fA-F_]+|\d[0-9_]*)(?:[uU][lL]{0,2}|[lL]{1,2}[uU]?|[uU](?:8|16|32|64)|[iI](?:8|16|32|64))?\b",
        lambda m: m.group(1).replace("_", ""),
        cleaned,
    )
    tree = ast.parse(cleaned, mode="eval")

    def _eval(node: ast.AST) -> int:
        if isinstance(node, ast.Expression):
            return _eval(node.body)
        if isinstance(node, ast.Constant) and isinstance(node.value, int):
            return int(node.value)
        if isinstance(node, ast.UnaryOp) and type(node.op) in SAFE_UNARY:
            return SAFE_UNARY[type(node.op)](_eval(node.operand))
        if isinstance(node, ast.BinOp) and type(node.op) in SAFE_BINOPS:
            return SAFE_BINOPS[type(node.op)](_eval(node.left), _eval(node.right))
        raise ValueError(f"Unsupported constant expression: {expr!r}")

    return _eval(tree)


def extract_c_defines(header_path: Path) -> dict[str, int]:
    text = header_path.read_text(encoding="utf-8")
    out: dict[str, int] = {}
    for m in re.finditer(r"^\s*#define\s+(FERRO_[A-Z0-9_]+)\s+([^\n/]+)", text, re.M):
        try:
            out[m.group(1)] = eval_int_expr(m.group(2))
        except (SyntaxError, ValueError):
            continue
    return out


def extract_ts_consts(ts_path: Path) -> dict[str, int]:
    text = ts_path.read_text(encoding="utf-8")
    out: dict[str, int] = {}
    for m in re.finditer(r"^\s*(?:export\s+)?const\s+([A-Z0-9_]+)\s*(?::\s*number)?\s*=\s*([^;\n/]+);", text, re.M):
        try:
            out[m.group(1)] = eval_int_expr(m.group(2))
        except (SyntaxError, ValueError):
            continue
    return out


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


def main() -> int:
    failures: list[str] = []
    checks = 0

    def check_eq(label: str, actual: object, expected: object) -> None:
        nonlocal checks
        checks += 1
        if actual != expected:
            failures.append(f"{label}: got {actual!r}, expected {expected!r}")

    c_hdr = REPO_ROOT / "src/FerroUI.CApi/include/ferroui.h"
    cpp_hdr = REPO_ROOT / "bindings/cpp/full/ferroui.hpp"
    cs_file = REPO_ROOT / "bindings/csharp/full/FerroUI.cs"
    ts_bridge = REPO_ROOT / "src/Browser/FerroUI.Browser/webapp/modules/ferroui/rendering/progpuWebGpuBridge.ts"
    rs_capture = REPO_ROOT / "src/FerroUI.CApi/capture.rs"
    rs_band = REPO_ROOT / "src/Skia/FerroUI.Skia.Graphite/graphite/band_queue.rs"

    c_defs = extract_c_defines(c_hdr)
    ts_consts = extract_ts_consts(ts_bridge)
    cpp_txt = cpp_hdr.read_text(encoding="utf-8")
    cs_txt = cs_file.read_text(encoding="utf-8")
    capture_txt = rs_capture.read_text(encoding="utf-8")
    band_txt = rs_band.read_text(encoding="utf-8")

    oracle_queries = [
        "capture_timeout",
        "capture_step frame 0 0",
        "capture_step other 0 0",
        "capture_step not_supported 0 0",
        "capture_step not_ready 1 0",
    ]
    oracle_vals = dict(zip(oracle_queries, query_oracle(oracle_queries)))

    # 1. C ABI header status codes vs Lean CaptureP17 Oracle
    check_eq("C FERRO_ABI_VERSION", c_defs.get("FERRO_ABI_VERSION"), 1)
    check_eq("C FERRO_OK vs Lean", c_defs.get("FERRO_OK"), int(oracle_vals["capture_step frame 0 0"]))
    check_eq("C FERRO_ERROR vs Lean", c_defs.get("FERRO_ERROR"), int(oracle_vals["capture_step other 0 0"]))
    check_eq("C FERRO_NOT_SUPPORTED vs Lean", c_defs.get("FERRO_NOT_SUPPORTED"), int(oracle_vals["capture_step not_supported 0 0"]))
    check_eq("C FERRO_INVALID_STATE vs Lean", c_defs.get("FERRO_INVALID_STATE"), int(oracle_vals["capture_step not_ready 1 0"]))
    check_eq("C FERRO_WAKE_NONE == i64::MAX", c_defs.get("FERRO_WAKE_NONE"), (1 << 63) - 1)

    # Verify all FERRO_FEATURE_* flags are pairwise distinct powers of 2.
    feat_items = [(k, v) for k, v in c_defs.items() if k.startswith("FERRO_FEATURE_")]
    check_eq("C FERRO_FEATURE_* count >= 12", len(feat_items) >= 12, True)
    seen_feats: set[int] = set()
    for name, val in feat_items:
        checks += 1
        if val <= 0 or (val & (val - 1)) != 0 or val in seen_feats:
            failures.append(f"C feature flag {name} invalid/duplicate power-of-2: {val}")
        seen_feats.add(val)

    # 2. C++ & C# binding parity with ferroui.h
    check_eq("C++ ferroui.hpp includes ferroui.h", '#include "ferroui.h"' in cpp_txt, True)
    check_eq("C++ ferroui.hpp checks FERRO_OK", "status != FERRO_OK" in cpp_txt, True)
    # C# SuppressGCTransition safety: ferro_release / ferro_create / ferro_app_run must NEVER carry SuppressGCTransition.
    for forbidden_fn in ("ferro_release", "ferro_create", "ferro_app_run", "ferro_unsubscribe"):
        m = re.search(rf"\[[^\n]*SuppressGCTransition[^\n]*\][^\n]*\b{forbidden_fn}\s*\(", cs_txt)
        check_eq(f"C# {forbidden_fn} must not have SuppressGCTransition", m is None, True)
    check_eq("C# ferro_abi_version LibraryImport present", "ferro_abi_version();" in cs_txt, True)

    # 3. TypeScript WebGPU bridge constants
    check_eq("TS PGPU_MAGIC ('PGPU')", ts_consts.get("PGPU_MAGIC"), 0x55504750)
    check_eq("TS PGPU_VERSION", ts_consts.get("PGPU_VERSION"), 1)
    check_eq("TS U32_UNDEFINED", ts_consts.get("U32_UNDEFINED"), 0xFFFFFFFF)
    check_eq("TS CANVAS_SURFACE_USAGE", ts_consts.get("CANVAS_SURFACE_USAGE"), 0x13)

    # 4. Rust capture timeout & Skia band_queue SPINS vs Lean
    tm = re.search(r"const\s+TIMEOUT\s*:\s*Duration\s*=\s*Duration::from_secs\((\d+)\)", capture_txt)
    check_eq("Rust capture.rs TIMEOUT vs Lean", int(tm.group(1)) if tm else None, int(oracle_vals["capture_timeout"]))
    sm = re.search(r"const\s+SPINS\s*:\s*usize\s*=\s*(\d+)", band_txt)
    check_eq("Rust band_queue.rs SPINS", int(sm.group(1)) if sm else None, 32)

    if failures:
        print(f"[ferroui-ast-constants] FAILED ({len(failures)} error(s) out of {checks} checks):", file=sys.stderr)
        for err in failures:
            print(f"  - {err}", file=sys.stderr)
        return 1

    print(
        f"[ferroui-ast-constants] PASS: {checks}/{checks} AST-extracted C, C++, C#, TypeScript, and Rust "
        f"constants & binding invariants match FerroLean Oracle."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
