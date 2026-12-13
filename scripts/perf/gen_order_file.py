#!/usr/bin/env python3
"""Generate hash-mapped linker symbol order files from LLVM PGO profiles (#2237).

Why hash-mapping is required for Rust:
  `rustc` hashes `RUSTFLAGS` (including `-C profile-generate` vs `-C profile-use`) into the
  trailing `17h<16hex>E` disambiguator of legacy-mangled symbols (and crate disambiguators in v0
  mangling). Passing raw `llvm-profdata` function names directly to Apple `ld64 -Wl,-order_file`
  or LLD `-Wl,--symbol-ordering-file` matches <0.1% of symbols across PGO stages.

  This tool strips symbol disambiguator hashes and LTO `.llvm.<hex>` suffixes to map two-tier
  `startup.profdata` (Tier 1: cold-start hot path) and `full.profdata` (Tier 2: interactive hot
  path) onto the exact defined text symbols of the target unstripped binary (`nm -n`).

Usage:
  # Generate a two-tier order file for a target binary
  python3 scripts/perf/gen_order_file.py \\
    --binary target/release/ferroui-gui-bench \\
    --startup-profdata pgo/startup.profdata \\
    --full-profdata pgo/full.profdata \\
    --out pgo/startup.order

  # Measure hot __text address span & distinct OS pages before vs after relinking
  python3 scripts/perf/gen_order_file.py \\
    --measure-span target/release/ferroui-gui-bench pgo/startup.order \\
    --page-size 16384

  # Print the recommended llvm-bolt invocation for Linux/Android ELF binaries
  python3 scripts/perf/gen_order_file.py \\
    --bolt-cmd target/release/ferroui-gui-bench \\
    --bolt-prof perf.fdata \\
    --bolt-out target/release/ferroui-gui-bench.bolt
"""

from __future__ import annotations

import argparse
import json
import os
import platform
import re
import shlex
import subprocess
import sys
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Sequence

SCRIPT_DIR = Path(__file__).resolve().parent
if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

from pgo_build import find_llvm_profdata  # noqa: E402


# Trailing Rust legacy mangling hash (`17h0123456789abcdefE`) and LLVM LTO promotion suffix.
_LLVM_PROMO_RE = re.compile(r"\.llvm\.[0-9a-fA-F]+$")
_RUST_LEGACY_HASH_RE = re.compile(r"17h[0-9a-fA-F]{16}E$")
# Rust v0 mangling crate disambiguator `Cs<base62>_` (e.g. `_RNvCs4aB9_5crate4func`).
_RUST_V0_CRATE_HASH_RE = re.compile(r"(?<=Cs)[0-9a-zA-Z]+(?=_)")


@dataclass
class MatchStats:
    total_profdata_hot: int
    raw_exact_matched: int
    hash_mapped_matched: int
    emitted_symbols: int
    tier1_symbols: int
    tier2_symbols: int
    match_rate_percent: float


@dataclass
class SpanReport:
    binary: str
    order_file: str
    page_size: int
    order_entries: int
    matched_symbols: int
    min_addr: int
    max_addr: int
    span_bytes: int
    span_mb: float
    distinct_pages: int


def canonical_symbol_key(symbol: str) -> str:
    """Normalizes a symbol name across Mach-O/ELF prefix and Rust/LLVM hash suffixes."""
    sym = symbol.strip().lstrip("_")
    sym = _LLVM_PROMO_RE.sub("", sym)
    sym = _RUST_LEGACY_HASH_RE.sub("", sym)
    if sym.startswith("R"):
        sym = _RUST_V0_CRATE_HASH_RE.sub("", sym)
    return sym


def parse_profdata_counts(text: str) -> dict[str, int]:
    """Parses `llvm-profdata show --all-functions --counts` into `{symbol: peak_count}`.

    Handles LLVM IR PGO internal symbol prefixes (`<cgu>;<symbol>` and `<file>:<symbol>`) and
    `entry_first = 0` MST instrumentation where `Block counts[0]` may be a cold edge while other
    blocks in the function executed.
    """
    counts: dict[str, int] = {}
    current_sym: str | None = None
    for raw in text.splitlines():
        if raw.startswith("  ") and not raw.startswith("    ") and raw.rstrip().endswith(":"):
            candidate = raw.strip()[:-1]
            # LLVM IR PGO prefixes internal/static functions with `<module-or-cgu>;<symbol>`.
            if ";" in candidate:
                _, suffix = candidate.rsplit(";", 1)
                if suffix:
                    candidate = suffix
            elif ":" in candidate and not candidate.startswith("_Z") and not candidate.startswith("_R"):
                _, suffix = candidate.rsplit(":", 1)
                if suffix:
                    candidate = suffix
            current_sym = candidate
            continue
        line = raw.strip()
        if current_sym and line.startswith("Block counts:"):
            match = re.search(r"\[([^\]]*)\]", line)
            vals = [int(x.strip()) for x in match.group(1).split(",") if x.strip().isdigit()] if match else []
            peak = max(vals) if vals else 0
            if peak > 0:
                prev = counts.get(current_sym, 0)
                if peak > prev:
                    counts[current_sym] = peak
            current_sym = None
    return counts


def parse_nm_text_symbols(nm_output: str) -> list[tuple[int, str]]:
    """Parses `nm -n` output into `[(address, symbol_name)]` for defined text (`T`/`t`) symbols."""
    symbols: list[tuple[int, str]] = []
    for line in nm_output.splitlines():
        parts = line.strip().split(None, 2)
        if len(parts) != 3:
            continue
        addr_hex, kind, name = parts
        if kind not in ("T", "t"):
            continue
        try:
            addr = int(addr_hex, 16)
        except ValueError:
            continue
        symbols.append((addr, name))
    return symbols


def read_nm_text_symbols(binary: Path, nm_tool: str = "nm") -> list[tuple[int, str]]:
    """Reads defined text symbols and addresses from `binary` via `nm -n`."""
    proc = subprocess.run([nm_tool, "-n", str(binary)], text=True, capture_output=True, check=False)
    if proc.returncode != 0:
        raise SystemExit(f"gen_order_file: `{nm_tool} -n {binary}` failed:\n{proc.stderr}")
    return parse_nm_text_symbols(proc.stdout)


def read_profdata_counts(profdata: Path, llvm_profdata: str) -> dict[str, int]:
    """Runs `llvm-profdata show --all-functions --counts` and returns hot `{symbol: count}`."""
    proc = subprocess.run(
        [llvm_profdata, "show", "--all-functions", "--counts", str(profdata)],
        text=True,
        capture_output=True,
        check=False,
    )
    if proc.returncode != 0:
        raise SystemExit(f"gen_order_file: `{llvm_profdata} show` failed:\n{proc.stderr}")
    return parse_profdata_counts(proc.stdout)


def resolve_format(fmt: str = "auto", system: str | None = None) -> str:
    """Resolves `auto` linker format to `macho` (Darwin), `coff` (Windows), or `elf`."""
    if fmt != "auto":
        return fmt
    sys_name = system or platform.system()
    if sys_name == "Darwin":
        return "macho"
    if sys_name == "Windows":
        return "coff"
    return "elf"


def format_order_symbol(symbol: str, fmt: str) -> str:
    """Ensures `symbol` matches the linker's expected prefix (`_` for Mach-O, unprefixed for ELF/COFF)."""
    if fmt == "macho":
        return symbol if symbol.startswith("_") else "_" + symbol
    if fmt in ("elf", "coff"):
        if symbol.startswith("__ZN") or symbol.startswith("__R"):
            return symbol[1:]
        return symbol
    return symbol


def link_arg_for_order_file(order_file: Path | str, fmt: str = "auto", system: str | None = None) -> str:
    """Returns the platform linker flag for `order_file` (suitable for `rustc -C link-arg=...`)."""
    resolved_fmt = resolve_format(fmt, system=system)
    resolved_path = str(Path(order_file).resolve())
    if resolved_fmt == "macho":
        return f"-Wl,-order_file,{resolved_path}"
    if resolved_fmt == "coff":
        return f"/ORDER:@{resolved_path}"
    return f"-Wl,--symbol-ordering-file={resolved_path}"


def match_symbols_two_tier(
    binary_symbols: Sequence[str],
    tier1_counts: dict[str, int],
    tier2_counts: dict[str, int] | None = None,
    fmt: str = "auto",
) -> tuple[list[str], MatchStats]:
    """Maps Tier-1 startup and Tier-2 interactive PGO counts onto exact `binary_symbols`.

    Tier-1 symbols always precede Tier-2 symbols; within each tier symbols are sorted by
    descending entry count (and name for determinism).
    """
    resolved_fmt = resolve_format(fmt)

    exact_set = set(binary_symbols)
    by_canonical: dict[str, list[str]] = {}
    for sym in binary_symbols:
        by_canonical.setdefault(canonical_symbol_key(sym), []).append(sym)

    emitted: list[str] = []
    emitted_set: set[str] = set()
    raw_matched = 0
    hash_mapped = 0
    all_hot_keys = set(tier1_counts.keys()) | set((tier2_counts or {}).keys())

    def emit_tier(counts: dict[str, int]) -> int:
        nonlocal raw_matched, hash_mapped
        added = 0
        ordered = sorted(counts.items(), key=lambda kv: (-kv[1], kv[0]))
        for prof_sym, _ in ordered:
            formatted = format_order_symbol(prof_sym, resolved_fmt)
            targets: list[str] = []
            if prof_sym in exact_set:
                targets = [prof_sym]
                raw_matched += 1
            elif formatted in exact_set:
                targets = [formatted]
                raw_matched += 1
            else:
                canon = canonical_symbol_key(prof_sym)
                cands = by_canonical.get(canon)
                if cands:
                    targets = cands
                    hash_mapped += 1
            for target in targets:
                out_sym = format_order_symbol(target, resolved_fmt)
                if out_sym not in emitted_set:
                    emitted_set.add(out_sym)
                    emitted.append(out_sym)
                    added += 1
        return added

    tier1_added = emit_tier(tier1_counts)
    tier2_added = emit_tier(tier2_counts or {}) if tier2_counts else 0
    total_hot = len(all_hot_keys)
    matched_unique = min(total_hot, raw_matched + hash_mapped)
    rate = round((100.0 * matched_unique / total_hot), 2) if total_hot > 0 else 0.0
    stats = MatchStats(
        total_profdata_hot=total_hot,
        raw_exact_matched=raw_matched,
        hash_mapped_matched=hash_mapped,
        emitted_symbols=len(emitted),
        tier1_symbols=tier1_added,
        tier2_symbols=tier2_added,
        match_rate_percent=rate,
    )
    return emitted, stats


def measure_symbol_span(
    binary_symbols: Sequence[tuple[int, str]],
    order_symbols: Sequence[str],
    *,
    binary: str = "",
    order_file: str = "",
    page_size: int = 16384,
) -> SpanReport:
    """Computes hot `__text` address span and distinct OS pages touched by `order_symbols`."""
    addr_by_sym: dict[str, int] = {}
    for addr, sym in binary_symbols:
        addr_by_sym.setdefault(sym, addr)
        if sym.startswith("_"):
            addr_by_sym.setdefault(sym[1:], addr)
        else:
            addr_by_sym.setdefault("_" + sym, addr)

    addrs: list[int] = []
    for sym in order_symbols:
        if sym in addr_by_sym:
            addrs.append(addr_by_sym[sym])
    if not addrs:
        return SpanReport(
            binary=binary,
            order_file=order_file,
            page_size=page_size,
            order_entries=len(order_symbols),
            matched_symbols=0,
            min_addr=0,
            max_addr=0,
            span_bytes=0,
            span_mb=0.0,
            distinct_pages=0,
        )
    lo = min(addrs)
    hi = max(addrs)
    pages = len({a // page_size for a in addrs})
    span = hi - lo
    return SpanReport(
        binary=binary,
        order_file=order_file,
        page_size=page_size,
        order_entries=len(order_symbols),
        matched_symbols=len(addrs),
        min_addr=lo,
        max_addr=hi,
        span_bytes=span,
        span_mb=round(span / 1e6, 3),
        distinct_pages=pages,
    )


def bolt_command(
    binary: str,
    profile_fdata: str,
    output: str,
    bolt_bin: str = "llvm-bolt",
) -> list[str]:
    """Builds the recommended `llvm-bolt` optimization command for Linux/Android ELF binaries.

    Requires linking the input binary with `-C link-arg=-Wl,--emit-relocs`.
    """
    return [
        bolt_bin,
        binary,
        "-o", output,
        f"-data={profile_fdata}",
        "-reorder-blocks=ext-tsp",
        "-reorder-functions=hfsort+",
        "-split-functions",
        "-split-all-cold",
        "-icf=1",
        "-dyno-stats",
    ]


def parse_args(argv: Sequence[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__.split("\n", maxsplit=1)[0])
    parser.add_argument("--binary", default="", help="Target unstripped binary whose nm table provides exact symbols")
    parser.add_argument("--startup-profdata", default="", help="Tier-1 startup .profdata path")
    parser.add_argument("--full-profdata", default="", help="Optional Tier-2 full-corpus .profdata path")
    parser.add_argument("--out", default="", help="Output order file path")
    parser.add_argument("--format", choices=("auto", "macho", "elf", "coff"), default="auto",
                        help="Linker symbol format (default: auto)")
    parser.add_argument("--print-link-flag", action="store_true",
                        help="Print the rustc `-C link-arg=...` flag for --out and --format")
    parser.add_argument("--llvm-profdata", default="", help="Explicit path to llvm-profdata")
    parser.add_argument("--nm", default="nm", help="nm executable (default: nm)")
    parser.add_argument("--measure-span", nargs=2, metavar=("BINARY", "ORDER_FILE"),
                        help="Measure hot __text span and distinct pages for BINARY + ORDER_FILE")
    parser.add_argument("--page-size", type=int, default=16384,
                        help="OS page size in bytes for --measure-span (default: 16384)")
    parser.add_argument("--bolt-cmd", default="", help="Emit recommended llvm-bolt command for ELF BINARY")
    parser.add_argument("--bolt-prof", default="perf.fdata", help="BOLT fdata profile path")
    parser.add_argument("--bolt-out", default="", help="BOLT output binary path")
    parser.add_argument("--json", action="store_true", help="Print JSON output")
    return parser.parse_args(argv)


def main(argv: Sequence[str] | None = None) -> int:
    opts = parse_args(argv)

    if opts.bolt_cmd:
        out_bin = opts.bolt_out or (opts.bolt_cmd + ".bolt")
        cmd = bolt_command(opts.bolt_cmd, opts.bolt_prof, out_bin)
        if opts.json:
            print(json.dumps({"command": cmd, "shell": shlex.join(cmd)}, indent=2))
        else:
            print(shlex.join(cmd))
        return 0

    if opts.measure_span:
        bin_path = Path(opts.measure_span[0])
        ord_path = Path(opts.measure_span[1])
        nm_syms = read_nm_text_symbols(bin_path, nm_tool=opts.nm)
        order_syms = [line.strip() for line in ord_path.read_text(encoding="utf-8").splitlines() if line.strip()]
        report = measure_symbol_span(
            nm_syms,
            order_syms,
            binary=str(bin_path),
            order_file=str(ord_path),
            page_size=opts.page_size,
        )
        if opts.json:
            print(json.dumps(asdict(report), indent=2))
        else:
            print(
                f"matched={report.matched_symbols}/{report.order_entries} "
                f"span={report.span_mb:.3f} MB ({report.span_bytes} B) "
                f"pages={report.distinct_pages} ({report.page_size} B pages)"
            )
        return 0

    if opts.print_link_flag and not (opts.binary or opts.startup_profdata or opts.full_profdata):
        if not opts.out:
            raise SystemExit("gen_order_file: --print-link-flag requires --out <order-file>")
        flag = link_arg_for_order_file(opts.out, fmt=opts.format)
        if opts.json:
            print(json.dumps({"format": resolve_format(opts.format), "link_arg": flag, "rustc_flag": f"-C link-arg={flag}"}, indent=2))
        else:
            print(f"-C link-arg={flag}")
        return 0

    if not opts.binary or not (opts.startup_profdata or opts.full_profdata) or not opts.out:
        raise SystemExit("gen_order_file: provide --binary, --startup-profdata/--full-profdata, and --out (or --measure-span / --bolt-cmd / --print-link-flag)")

    llvm_profdata = opts.llvm_profdata or find_llvm_profdata()
    nm_syms = read_nm_text_symbols(Path(opts.binary), nm_tool=opts.nm)
    bin_names = [sym for _, sym in nm_syms]

    tier1 = read_profdata_counts(Path(opts.startup_profdata), llvm_profdata) if opts.startup_profdata else {}
    tier2 = read_profdata_counts(Path(opts.full_profdata), llvm_profdata) if opts.full_profdata else {}

    order, stats = match_symbols_two_tier(bin_names, tier1, tier2, fmt=opts.format)
    out_path = Path(opts.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text("\n".join(order) + ("\n" if order else ""), encoding="utf-8")
    link_flag = link_arg_for_order_file(out_path, fmt=opts.format)

    if opts.json:
        print(json.dumps({"out": str(out_path), "link_arg": link_flag, "stats": asdict(stats)}, indent=2))
    elif opts.print_link_flag:
        print(f"-C link-arg={link_flag}")
    else:
        print(
            f"wrote {out_path}: {stats.emitted_symbols} symbols "
            f"(tier1={stats.tier1_symbols}, tier2={stats.tier2_symbols}; "
            f"raw={stats.raw_exact_matched}, hash_mapped={stats.hash_mapped_matched}, "
            f"match_rate={stats.match_rate_percent:.1f}%)"
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
