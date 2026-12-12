#!/usr/bin/env python3
"""Three-stage LLVM IRPGO and hybrid thin-LTO + PGO build pipeline for FerroUI (#2235).

Automates:
  Stage 1: Build an instrumented binary with `-C profile-generate=<profraw>`.
  Stage 2: Run startup and full training workloads, merge `.profraw` into
           `startup.profdata` (Tier 1) and `full.profdata` (Tier 2), and report a
           cold-function execution census.
  Stage 3: Rebuild with `-C profile-use=<full.profdata>` (optionally combining
           thin-LTO with per-crate `opt-level="z"` on cold crates and/or a linker
           symbol order file), measure binary and `__text`/`.text` sizes, and clean
           temporary `.profraw` / instrumented target directories automatically.

Example:
  python3 scripts/perf/pgo_build.py \\
    --package ferroui-gui-bench --bin ferroui-gui-bench \\
    --no-default-features --features quartz \\
    --startup-cmd '{bin} --backend quartz --surface raster --only app:30' \\
    --train-cmd '{bin} --backend quartz --surface raster --only app:300' \\
    --hybrid-cold-crates ferroui-themes-winui,ferroui-controls \\
    --cargo /Volumes/1TB-macOS/fcargo \\
    --work-dir /Volumes/1TB-macOS/pgo-work
"""

from __future__ import annotations

import argparse
import glob
import json
import os
import platform
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import time
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Sequence


DEFAULT_COLD_CRATES = (
    "ferroui-themes-winui",
    "ferroui-themes-fluent",
    "ferroui-themes-simple",
)


@dataclass
class ProfdataCensus:
    total_functions: int
    executed_functions: int
    cold_functions: int
    cold_percent: float
    max_entry_count: int


@dataclass
class CrateCensus:
    crate: str
    total_functions: int
    executed_functions: int
    cold_functions: int
    cold_percent: float
    max_entry_count: int


@dataclass
class StageResult:
    stage: str
    seconds: float
    binary: str
    raw_bytes: int
    stripped_bytes: int | None
    text_bytes: int | None


def parse_rustc_llvm_major(version_verbose: str) -> int | None:
    """Extracts the LLVM major version from `rustc -vV` output."""
    match = re.search(r"LLVM version:\s*(\d+)\.", version_verbose)
    return int(match.group(1)) if match else None


def probe_llvm_profdata_major(tool: str) -> int | None:
    """Returns the LLVM major version reported by `<tool> --version`, or None."""
    try:
        out = subprocess.check_output([tool, "--version"], text=True, stderr=subprocess.STDOUT)
    except (OSError, subprocess.CalledProcessError):
        return None
    match = re.search(r"(?:LLVM|clang)\s+version\s+(\d+)\.", out, re.I)
    if match:
        return int(match.group(1))
    # Apple LLVM reports e.g. `Apple LLVM version 17.0.0` (compatible with upstream LLVM 19-20).
    if "Apple LLVM" in out:
        return 0
    return None


def candidate_llvm_profdata_paths(rustc: str = "rustc", explicit: str | None = None) -> list[str]:
    """Ordered candidate paths for `llvm-profdata`, preferring rustc-matched toolchains."""
    candidates: list[str] = []
    if explicit:
        candidates.append(explicit)

    # 1. rustup's llvm-tools component (exact LLVM match for rustc).
    try:
        sysroot = subprocess.check_output([rustc, "--print", "sysroot"], text=True).strip()
        host_info = subprocess.check_output([rustc, "-vV"], text=True)
        host_match = re.search(r"^host:\s*(\S+)", host_info, re.M)
        if sysroot and host_match:
            ext = ".exe" if os.name == "nt" else ""
            candidates.append(os.path.join(sysroot, "lib", "rustlib", host_match.group(1), "bin", f"llvm-profdata{ext}"))
        llvm_major = parse_rustc_llvm_major(host_info)
    except (OSError, subprocess.CalledProcessError):
        llvm_major = None

    # 2. Xcode's llvm-profdata on macOS (verified compatible with rustc LLVM 20.x).
    if platform.system() == "Darwin":
        candidates.append(
            "/Applications/Xcode.app/Contents/Developer/Toolchains/XcodeDefault.xctoolchain/usr/bin/llvm-profdata"
        )

    # 3. Versioned Homebrew / Linux LLVM matching rustc's major (or major+1).
    if llvm_major is not None:
        for major in (llvm_major, llvm_major + 1, llvm_major - 1):
            candidates.extend([
                f"/opt/homebrew/opt/llvm@{major}/bin/llvm-profdata",
                f"/usr/local/opt/llvm@{major}/bin/llvm-profdata",
                f"/usr/lib/llvm-{major}/bin/llvm-profdata",
                f"/usr/bin/llvm-profdata-{major}",
            ])

    # 4. Generic PATH lookup and default Homebrew LLVM.
    candidates.extend([
        "/opt/homebrew/opt/llvm/bin/llvm-profdata",
        "/usr/local/opt/llvm/bin/llvm-profdata",
    ])
    on_path = shutil.which("llvm-profdata")
    if on_path:
        candidates.append(on_path)

    deduped: list[str] = []
    seen: set[str] = set()
    for path in candidates:
        if path and path not in seen:
            seen.add(path)
            deduped.append(path)
    return deduped


def find_llvm_profdata(rustc: str = "rustc", explicit: str | None = None) -> str:
    """Finds a usable `llvm-profdata` executable matching the active `rustc` LLVM version."""
    for cand in candidate_llvm_profdata_paths(rustc=rustc, explicit=explicit):
        if os.path.isfile(cand) and os.access(cand, os.X_OK):
            return cand
    raise SystemExit(
        "pgo_build: could not find `llvm-profdata`. Install `rustup component add llvm-tools` "
        "or pass --llvm-profdata /path/to/llvm-profdata."
    )


def _strip_internal_prefix(symbol: str) -> str:
    """Strips LLVM IR PGO internal prefixes (`<cgu>;<symbol>` or `<file>:<symbol>`)."""
    candidate = symbol.strip()
    if ";" in candidate:
        _, suffix = candidate.rsplit(";", 1)
        if suffix:
            candidate = suffix
    elif ":" in candidate and not candidate.startswith("_Z") and not candidate.startswith("_R"):
        _, suffix = candidate.rsplit(":", 1)
        if suffix:
            candidate = suffix
    return candidate


def extract_crate_from_symbol(symbol: str) -> str:
    """Best-effort Rust crate attribution from a raw `llvm-profdata` symbol name.

    Handles Mach-O leading `_`, LLVM IR `<cgu>;` prefixes, legacy Rust mangling (`_ZN<len><crate>...`
    including `_$LT$crate..Type$u20$as$u20$...$GT$` trait impls), Rust v0 mangling (`_R...Cs<id>_<len><crate>`),
    and already-demangled `crate::module::fn` paths.
    """
    sym = _strip_internal_prefix(symbol)
    while sym.startswith("__"):
        sym = sym[1:]
    if sym.startswith("_ZN"):
        m = re.match(r"^_ZN(\d+)", sym)
        if m:
            seg_len = int(m.group(1))
            seg = sym[m.end():m.end() + seg_len]
            if seg.startswith("_$LT$"):
                inner = seg[len("_$LT$"):]
                for prefix in ("$RF$", "$u26$", "mut$u20$", "dyn$u20$"):
                    while inner.startswith(prefix):
                        inner = inner[len(prefix):]
                crate_m = re.match(r"^([A-Za-z_][A-Za-z0-9_]*)", inner)
                if crate_m:
                    return crate_m.group(1)
            elif re.match(r"^[A-Za-z_][A-Za-z0-9_]*$", seg):
                return seg
    if sym.startswith("_R"):
        m = re.search(r"C(?:s[0-9a-zA-Z]+_)?(\d+)([A-Za-z_][A-Za-z0-9_]*)", sym)
        if m:
            seg_len = int(m.group(1))
            return m.group(2)[:seg_len]
    if "::" in sym:
        head = sym.split("::", 1)[0].lstrip("<&").strip()
        if head.startswith("mut "):
            head = head[4:].strip()
        if re.match(r"^[A-Za-z_][A-Za-z0-9_]*$", head):
            return head
    return "<native/other>"


def parse_profdata_functions(text: str) -> list[tuple[str, int]]:
    """Parses `llvm-profdata show --all-functions --counts` into `[(symbol, peak_block_count)]`."""
    entries: list[tuple[str, int]] = []
    current_sym: str | None = None
    in_function = False
    for raw in text.splitlines():
        if raw.startswith("  ") and not raw.startswith("    ") and raw.rstrip().endswith(":"):
            current_sym = raw.strip()[:-1]
            in_function = False
            continue
        line = raw.strip()
        if line.startswith("Hash:"):
            in_function = True
            continue
        if in_function and line.startswith("Block counts:"):
            match = re.search(r"\[([^\]]*)\]", line)
            counts = [int(x.strip()) for x in match.group(1).split(",") if x.strip().isdigit()] if match else []
            peak = max(counts) if counts else 0
            entries.append((current_sym or "", peak))
            in_function = False
            current_sym = None
        elif in_function and line.startswith("Total functions:"):
            in_function = False
            current_sym = None
    return entries


def parse_profdata_census(text: str) -> ProfdataCensus:
    """Parses `llvm-profdata show --all-functions --counts` output into a cold-function census."""
    entries = parse_profdata_functions(text)
    total = len(entries)
    executed = sum(1 for _, count in entries if count > 0)
    max_count = max((count for _, count in entries), default=0)
    cold = total - executed
    cold_pct = (100.0 * cold / total) if total > 0 else 0.0
    return ProfdataCensus(
        total_functions=total,
        executed_functions=executed,
        cold_functions=cold,
        cold_percent=round(cold_pct, 2),
        max_entry_count=max_count,
    )


def parse_crate_census(text: str) -> list[CrateCensus]:
    """Aggregates `llvm-profdata show --all-functions --counts` cold/executed counts by Rust crate.

    Sorted by descending `cold_functions` to highlight cold crate candidates for `opt-level = "z"`.
    """
    stats: dict[str, list[int]] = {}
    for sym, peak in parse_profdata_functions(text):
        crate = extract_crate_from_symbol(sym)
        row = stats.setdefault(crate, [0, 0, 0])  # [total, executed, max_count]
        row[0] += 1
        if peak > 0:
            row[1] += 1
            if peak > row[2]:
                row[2] = peak
    result: list[CrateCensus] = []
    for crate, (total, executed, max_count) in stats.items():
        cold = total - executed
        cold_pct = round((100.0 * cold / total), 2) if total > 0 else 0.0
        result.append(CrateCensus(
            crate=crate,
            total_functions=total,
            executed_functions=executed,
            cold_functions=cold,
            cold_percent=cold_pct,
            max_entry_count=max_count,
        ))
    result.sort(key=lambda r: (-r.cold_functions, -r.total_functions, r.crate))
    return result


def parse_text_section_bytes(size_output: str, system: str | None = None) -> int | None:
    """Parses `__text` (macOS `size -m`) or `.text` (Linux `size -A`) size in bytes."""
    sys_name = system or platform.system()
    if sys_name == "Darwin":
        match = re.search(r"Section __text:\s*(\d+)", size_output)
        return int(match.group(1)) if match else None
    match = re.search(r"^\.text\s+(\d+)\b", size_output, re.M)
    return int(match.group(1)) if match else None


def measure_binary_metrics(binary: Path, strip_tool: str = "strip", size_tool: str = "size") -> tuple[int, int | None, int | None]:
    """Returns `(raw_bytes, stripped_bytes, text_bytes)` for `binary` without mutating it."""
    raw_bytes = binary.stat().st_size
    text_bytes: int | None = None
    if shutil.which(size_tool):
        flag = "-m" if platform.system() == "Darwin" else "-A"
        proc = subprocess.run([size_tool, flag, str(binary)], text=True, capture_output=True, check=False)
        if proc.returncode == 0:
            text_bytes = parse_text_section_bytes(proc.stdout)

    stripped_bytes: int | None = None
    if shutil.which(strip_tool):
        with tempfile.TemporaryDirectory(prefix="ferroui-pgo-strip-") as tmp:
            copy = Path(tmp) / binary.name
            shutil.copy2(binary, copy)
            strip_cmd = [strip_tool, "-x", str(copy)] if platform.system() == "Darwin" else [strip_tool, "--strip-unneeded", str(copy)]
            proc = subprocess.run(strip_cmd, capture_output=True, check=False)
            if proc.returncode == 0:
                stripped_bytes = copy.stat().st_size
    return raw_bytes, stripped_bytes, text_bytes


def order_file_link_args(order_file: Path, system: str | None = None) -> list[str]:
    """Returns rustc `-C link-arg=...` flags for applying a linker symbol order file."""
    sys_name = system or platform.system()
    resolved = str(order_file.resolve())
    if sys_name == "Darwin":
        return ["-C", f"link-arg=-Wl,-order_file,{resolved}"]
    if sys_name == "Windows":
        return ["-C", f"link-arg=/ORDER:@{resolved}"]
    return ["-C", f"link-arg=-Wl,--symbol-ordering-file={resolved}"]


def build_cargo_command(
    *,
    cargo: str,
    package: str,
    bin_name: str,
    profile: str,
    no_default_features: bool = False,
    features: str = "",
    hybrid_cold_crates: Sequence[str] = (),
    lto: str = "",
    locked: bool = True,
    extra_cargo_args: Sequence[str] = (),
) -> list[str]:
    """Builds the Cargo invocation for Stage 1 or Stage 3."""
    cmd = [cargo, "build"]
    if locked:
        cmd.append("--locked")
    if profile == "release":
        cmd.append("--release")
    else:
        cmd.extend(["--profile", profile])
    cmd.extend(["-p", package, "--bin", bin_name])
    if no_default_features:
        cmd.append("--no-default-features")
    if features:
        cmd.extend(["--features", features])
    if lto:
        cmd.extend(["--config", f'profile.{profile}.lto="{lto}"'])
    for crate in hybrid_cold_crates:
        cleaned = crate.strip()
        if cleaned:
            cmd.extend(["--config", f'profile.{profile}.package.{cleaned}.opt-level="z"'])
    cmd.extend(extra_cargo_args)
    return cmd


def stage_rustflags(
    *,
    base_rustflags: str,
    profile_generate: Path | None = None,
    profile_use: Path | None = None,
    order_file: Path | None = None,
    system: str | None = None,
) -> str:
    """Composes `RUSTFLAGS` for Stage 1 (instrumented) or Stage 3 (profile-use)."""
    parts = shlex.split(base_rustflags) if base_rustflags.strip() else []
    if profile_generate is not None:
        parts.extend(["-C", f"profile-generate={profile_generate.resolve()}"])
    if profile_use is not None:
        parts.extend([
            "-C", f"profile-use={profile_use.resolve()}",
            "-C", "llvm-args=-pgo-warn-missing-function",
        ])
    if order_file is not None:
        parts.extend(order_file_link_args(order_file, system=system))
    return " ".join(parts)


def run_training_commands(
    commands: Sequence[str],
    binary: Path,
    profraw_dir: Path,
    cwd: Path,
    dry_run: bool = False,
) -> None:
    """Runs training workload commands with `LLVM_PROFILE_FILE` directed to `profraw_dir`."""
    profraw_dir.mkdir(parents=True, exist_ok=True)
    for idx, template in enumerate(commands):
        rendered = template.replace("{bin}", shlex.quote(str(binary)))
        env = os.environ.copy()
        env["LLVM_PROFILE_FILE"] = str(profraw_dir / f"train-{idx}-%p-%m.profraw")
        print(f"[pgo:train] {rendered}", flush=True)
        if dry_run:
            continue
        subprocess.run(rendered, shell=True, cwd=cwd, env=env, check=True)


def merge_profdata(llvm_profdata: str, inputs: Sequence[Path], output: Path, dry_run: bool = False) -> None:
    """Merges `.profraw` and/or `.profdata` files into `output`."""
    cmd = [llvm_profdata, "merge", "-o", str(output), *(str(p) for p in inputs)]
    print(f"[pgo:merge] {' '.join(shlex.quote(c) for c in cmd)}", flush=True)
    if not dry_run:
        subprocess.run(cmd, check=True)


def parse_args(argv: Sequence[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__.split("\n", maxsplit=1)[0])
    parser.add_argument("--package", "-p", default="", help="Cargo package name")
    parser.add_argument("--bin", default="", help="Cargo binary target name")
    parser.add_argument("--profile", default="release", help="Cargo profile (default: release)")
    parser.add_argument("--no-default-features", action="store_true")
    parser.add_argument("--features", default="", help="Comma-separated Cargo features")
    parser.add_argument("--lto", choices=("", "thin", "fat"), default="", help="Optional LTO override")
    parser.add_argument(
        "--hybrid-cold-crates",
        default="",
        help="Comma-separated cold crates compiled with opt-level='z' while hot crates stay at -O3 "
             "(pass 'default' for built-in theme crates)",
    )
    parser.add_argument(
        "--startup-cmd",
        action="append",
        default=[],
        help="Tier-1 startup training command template using {bin} (repeatable)",
    )
    parser.add_argument(
        "--train-cmd",
        action="append",
        default=[],
        help="Tier-2 full interactive training command template using {bin} (repeatable)",
    )
    parser.add_argument(
        "--crate-census",
        default="",
        help="Inspect an existing .profdata file and print per-crate cold-function rankings (standalone mode)",
    )
    parser.add_argument(
        "--top",
        type=int,
        default=20,
        help="Number of crates to display in --crate-census / JSON summary (default: 20)",
    )
    parser.add_argument("--order-file", default="", help="Optional linker symbol order file for Stage 3")
    parser.add_argument("--cargo", default=os.environ.get("FERROUI_CARGO", "cargo"), help="Cargo executable (e.g. fcargo)")
    parser.add_argument("--llvm-profdata", default="", help="Explicit path to llvm-profdata")
    parser.add_argument("--work-dir", default="", help="Working directory for intermediate profraw/target artifacts")
    parser.add_argument("--target-dir", default="", help="Stage 3 CARGO_TARGET_DIR (defaults to <work-dir>/target-pgo)")
    parser.add_argument("--out-profdata-dir", default="", help="Directory to keep merged startup.profdata & full.profdata")
    parser.add_argument("--json-out", default="", help="Write structured JSON metrics summary here")
    parser.add_argument("--keep-artifacts", action="store_true", help="Do not delete temporary profraw/stage1 target dirs")
    parser.add_argument("--no-locked", action="store_true", help="Omit --locked from cargo build")
    parser.add_argument("--dry-run", action="store_true", help="Print commands without building or executing")
    return parser.parse_args(argv)


def main(argv: Sequence[str] | None = None) -> int:
    opts = parse_args(argv)
    if opts.crate_census:
        profdata_path = Path(opts.crate_census)
        llvm_profdata = opts.llvm_profdata or find_llvm_profdata()
        show = subprocess.check_output(
            [llvm_profdata, "show", "--all-functions", "--counts", str(profdata_path)],
            text=True,
        )
        overall = parse_profdata_census(show)
        crates = parse_crate_census(show)
        top_crates = crates[: max(0, opts.top)]
        payload = {
            "profdata": str(profdata_path),
            "overall": asdict(overall),
            "crates": [asdict(c) for c in top_crates],
        }
        if opts.json_out:
            out_path = Path(opts.json_out)
            out_path.parent.mkdir(parents=True, exist_ok=True)
            out_path.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
        print(
            f"[pgo:census] {overall.executed_functions}/{overall.total_functions} executed "
            f"({overall.cold_percent:.1f}% cold across {len(crates)} crates)"
        )
        for row in top_crates:
            print(
                f"  {row.crate:36s} cold={row.cold_functions:6d}/{row.total_functions:<6d} "
                f"({row.cold_percent:5.1f}% cold, executed={row.executed_functions})"
            )
        return 0

    if not opts.package or not opts.bin:
        raise SystemExit("pgo_build: specify --package and --bin (or --crate-census <profdata>)")
    if not opts.startup_cmd and not opts.train_cmd:
        raise SystemExit("pgo_build: specify at least one --startup-cmd or --train-cmd")

    cold_crates: list[str] = []
    if opts.hybrid_cold_crates == "default":
        cold_crates = list(DEFAULT_COLD_CRATES)
    elif opts.hybrid_cold_crates:
        cold_crates = [c.strip() for c in opts.hybrid_cold_crates.split(",") if c.strip()]

    repo_root = Path.cwd()
    llvm_profdata = opts.llvm_profdata or ("llvm-profdata" if opts.dry_run else find_llvm_profdata())

    temp_ctx = None
    if opts.work_dir:
        work_dir = Path(opts.work_dir).resolve()
        work_dir.mkdir(parents=True, exist_ok=True)
    else:
        temp_ctx = tempfile.TemporaryDirectory(prefix="ferroui-pgo-")
        work_dir = Path(temp_ctx.name)

    try:
        stage1_target = work_dir / "target-stage1"
        stage3_target = Path(opts.target_dir).resolve() if opts.target_dir else (work_dir / "target-pgo")
        profraw_startup = work_dir / "profraw-startup"
        profraw_full = work_dir / "profraw-full"
        profdata_dir = Path(opts.out_profdata_dir).resolve() if opts.out_profdata_dir else work_dir
        profdata_dir.mkdir(parents=True, exist_ok=True)
        startup_profdata = profdata_dir / "startup.profdata"
        full_profdata = profdata_dir / "full.profdata"

        base_rustflags = os.environ.get("RUSTFLAGS", "")
        cargo_cmd = build_cargo_command(
            cargo=opts.cargo,
            package=opts.package,
            bin_name=opts.bin,
            profile=opts.profile,
            no_default_features=opts.no_default_features,
            features=opts.features,
            hybrid_cold_crates=cold_crates,
            lto=opts.lto,
            locked=not opts.no_locked,
        )

        # Stage 1: instrumented build.
        s1_env = os.environ.copy()
        s1_env["CARGO_TARGET_DIR"] = str(stage1_target)
        s1_env["RUSTFLAGS"] = stage_rustflags(base_rustflags=base_rustflags, profile_generate=profraw_startup)
        print(f"[pgo:stage1] RUSTFLAGS={shlex.quote(s1_env['RUSTFLAGS'])} {' '.join(shlex.quote(c) for c in cargo_cmd)}", flush=True)
        t0 = time.monotonic()
        if not opts.dry_run:
            subprocess.run(cargo_cmd, cwd=repo_root, env=s1_env, check=True)
        s1_seconds = round(time.monotonic() - t0, 2)

        exe_suffix = ".exe" if os.name == "nt" else ""
        stage1_bin = stage1_target / opts.profile / f"{opts.bin}{exe_suffix}"

        # Stage 2: run training workloads & merge profdata.
        startup_census: ProfdataCensus | None = None
        full_census: ProfdataCensus | None = None
        top_cold_crates: list[CrateCensus] = []
        if opts.startup_cmd:
            run_training_commands(opts.startup_cmd, stage1_bin, profraw_startup, repo_root, dry_run=opts.dry_run)
            startup_raws = [Path(p) for p in sorted(glob.glob(str(profraw_startup / "*.profraw")))]
            if not opts.dry_run and not startup_raws:
                raise SystemExit(f"pgo_build: no .profraw files produced in {profraw_startup}")
            merge_profdata(llvm_profdata, startup_raws or [profraw_startup / "*.profraw"], startup_profdata, dry_run=opts.dry_run)
            if not opts.dry_run:
                show = subprocess.check_output([llvm_profdata, "show", "--all-functions", "--counts", str(startup_profdata)], text=True)
                startup_census = parse_profdata_census(show)
                print(
                    f"[pgo:census:startup] {startup_census.executed_functions}/{startup_census.total_functions} executed "
                    f"({startup_census.cold_percent:.1f}% cold)",
                    flush=True,
                )

        if opts.train_cmd:
            run_training_commands(opts.train_cmd, stage1_bin, profraw_full, repo_root, dry_run=opts.dry_run)
            full_raws = [Path(p) for p in sorted(glob.glob(str(profraw_full / "*.profraw")))]
            if not opts.dry_run and not full_raws:
                raise SystemExit(f"pgo_build: no .profraw files produced in {profraw_full}")
            inputs = ([startup_profdata] if opts.startup_cmd else []) + (full_raws or [profraw_full / "*.profraw"])
            merge_profdata(llvm_profdata, inputs, full_profdata, dry_run=opts.dry_run)
        else:
            if not opts.dry_run:
                shutil.copy2(startup_profdata, full_profdata)

        if not opts.dry_run and full_profdata.is_file():
            show = subprocess.check_output([llvm_profdata, "show", "--all-functions", "--counts", str(full_profdata)], text=True)
            full_census = parse_profdata_census(show)
            top_cold_crates = parse_crate_census(show)[: max(0, opts.top)]
            print(
                f"[pgo:census:full] {full_census.executed_functions}/{full_census.total_functions} executed "
                f"({full_census.cold_percent:.1f}% cold)",
                flush=True,
            )

        # Clean Stage 1 instrumented artifacts immediately to minimize disk pressure.
        if not opts.keep_artifacts and not opts.dry_run:
            shutil.rmtree(profraw_startup, ignore_errors=True)
            shutil.rmtree(profraw_full, ignore_errors=True)
            shutil.rmtree(stage1_target, ignore_errors=True)

        # Stage 3: profile-use optimized build.
        order_path = Path(opts.order_file) if opts.order_file else None
        s3_env = os.environ.copy()
        s3_env["CARGO_TARGET_DIR"] = str(stage3_target)
        s3_env["RUSTFLAGS"] = stage_rustflags(
            base_rustflags=base_rustflags,
            profile_use=full_profdata,
            order_file=order_path,
        )
        print(f"[pgo:stage3] RUSTFLAGS={shlex.quote(s3_env['RUSTFLAGS'])} {' '.join(shlex.quote(c) for c in cargo_cmd)}", flush=True)
        t1 = time.monotonic()
        if not opts.dry_run:
            subprocess.run(cargo_cmd, cwd=repo_root, env=s3_env, check=True)
        s3_seconds = round(time.monotonic() - t1, 2)

        stage3_bin = stage3_target / opts.profile / f"{opts.bin}{exe_suffix}"
        stage3_result: StageResult | None = None
        if not opts.dry_run and stage3_bin.is_file():
            raw_b, strip_b, text_b = measure_binary_metrics(stage3_bin)
            stage3_result = StageResult(
                stage="pgo-use",
                seconds=s3_seconds,
                binary=str(stage3_bin),
                raw_bytes=raw_b,
                stripped_bytes=strip_b,
                text_bytes=text_b,
            )
            print(
                f"[pgo:done] {stage3_bin}: raw={raw_b / 1e6:.2f} MB "
                f"stripped={(strip_b or 0) / 1e6:.2f} MB text={(text_b or 0) / 1e6:.2f} MB "
                f"(stage1={s1_seconds}s, stage3={s3_seconds}s)",
                flush=True,
            )

        summary = {
            "package": opts.package,
            "bin": opts.bin,
            "profile": opts.profile,
            "lto": opts.lto or "profile-default",
            "hybrid_cold_crates": cold_crates,
            "stage1_seconds": s1_seconds,
            "stage3_seconds": s3_seconds,
            "startup_profdata": str(startup_profdata),
            "full_profdata": str(full_profdata),
            "startup_census": asdict(startup_census) if startup_census else None,
            "full_census": asdict(full_census) if full_census else None,
            "top_cold_crates": [asdict(c) for c in top_cold_crates],
            "result": asdict(stage3_result) if stage3_result else None,
        }
        if opts.json_out:
            out_path = Path(opts.json_out)
            out_path.parent.mkdir(parents=True, exist_ok=True)
            out_path.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
        return 0
    finally:
        if temp_ctx is not None and not opts.keep_artifacts:
            temp_ctx.cleanup()


if __name__ == "__main__":
    sys.exit(main())
