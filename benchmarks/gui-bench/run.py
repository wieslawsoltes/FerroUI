#!/usr/bin/env python3
"""Cross-platform, all-backend runner for FerroUI's `gui-bench` suite (`benchmarks/gui-bench`).

Examples:
    python3 benchmarks/gui-bench/run.py --backends skia,progpu,progpu-rust,quartz-metal,vello-gpu
    python3 benchmarks/gui-bench/run.py --backends skia,progpu-rust --app-rows 30,300,1000,3000 --list-rows 10000,1000000
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent


def default_binary() -> Path:
    target = Path(os.environ.get("CARGO_TARGET_DIR") or HERE / "target")
    name = "ferroui-gui-bench.exe" if os.name == "nt" else "ferroui-gui-bench"
    return target / "release" / name


def build_binary(features: str) -> Path:
    cargo = os.environ.get("FERROUI_CARGO", "cargo")
    target = Path(os.environ.get("CARGO_TARGET_DIR") or HERE / "target")
    cmd = [
        cargo,
        "build",
        "--release",
        "--manifest-path",
        str(HERE / "Cargo.toml"),
        "--target-dir",
        str(target),
        "--features",
        features,
    ]
    print(f"[build] {' '.join(cmd)}", flush=True)
    res = subprocess.run(cmd)
    if res.returncode != 0:
        sys.exit(res.returncode)
    return default_binary()


def run_cell(
    binary: Path,
    scenario: str,
    rows: int,
    backend: str,
    surface: str,
    iterations: int,
    out_dir: Path,
    verify_pixels: bool,
    dump_frame: bool,
) -> dict:
    json_path = out_dir / f"{scenario}_{rows}_{backend}_{surface}.json"
    cmd = [
        str(binary),
        "--bench",
        "--scenario",
        scenario,
        "--rows",
        str(rows),
        "--backend",
        backend,
        "--surface",
        surface,
        "--iterations",
        str(iterations),
        "--json",
        str(json_path),
    ]
    if verify_pixels:
        cmd.append("--verify-pixels")
    if dump_frame:
        cmd.extend(["--dump-frame", str(out_dir / f"{scenario}_{rows}_{backend}_{surface}.pam")])
    env = dict(os.environ)
    env["FERROUI_RENDERER"] = backend
    print(f"[run] {scenario} rows={rows} backend={backend} surface={surface}", flush=True)
    res = subprocess.run(cmd, env=env, text=True, capture_output=True)
    if res.returncode != 0:
        print(res.stdout)
        print(res.stderr, file=sys.stderr)
        return {"error": res.stderr.strip() or f"exit {res.returncode}", "scenario": scenario, "rows": rows, "backend": backend}
    print(res.stdout.rstrip())
    return json.loads(json_path.read_text())


def step_map(report: dict) -> dict[str, dict]:
    return {s["step"]: s for s in report.get("steps", [])}


def print_summary(reports: list[dict]) -> None:
    app_reports = [r for r in reports if r.get("scenario") == "app" and "error" not in r]
    if app_reports:
        cols = [
            ("hover-nav", "h-nav"),
            ("hover-row", "h-row"),
            ("click-compare", "cmp"),
            ("click-filter", "filt"),
            ("click-sort", "sort"),
            ("click-menu", "menu"),
            ("key-search", "srch"),
            ("page-messages", "p-msg"),
            ("page-overview", "p-ovw"),
            ("resize", "rsz"),
            ("resize-messages", "rsz-m"),
            ("scroll", "scrl"),
            ("live", "live"),
        ]
        print("\n=== FerroUI gui-bench APP Summary (p50 ms) ===")
        header = f"{'backend':>13} {'rows':>5} {'start':>7} {'rssMB':>6} {'px':>4} " + " ".join(
            f"{lbl:>6}" for _, lbl in cols
        )
        print(header)
        print("-" * len(header))
        for r in app_reports:
            sm = step_map(r)
            px = "OK" if r.get("pixel_checks_passed") else "FAIL"
            vals = []
            for key, _ in cols:
                s = sm.get(key)
                vals.append(f"{s['p50_ms']:6.2f}" if s else f"{'--':>6}")
            print(
                f"{r['backend']:>13} {r['rows']:5d} {r['startup_total_ms']:7.1f} {r['rss_mb']:6.1f} {px:>4} "
                + " ".join(vals)
            )

    list_reports = [r for r in reports if r.get("scenario") == "list" and "error" not in r]
    if list_reports:
        lcols = [("hover-row", "h-row"), ("click-sort", "sort"), ("scroll", "scrl"), ("scroll-fling", "fling")]
        print("\n=== FerroUI gui-bench LIST Summary (p50 ms) ===")
        header = f"{'backend':>13} {'rows':>8} {'start':>7} {'rssMB':>6} {'px':>4} " + " ".join(
            f"{lbl:>7}" for _, lbl in lcols
        )
        print(header)
        print("-" * len(header))
        for r in list_reports:
            sm = step_map(r)
            px = "OK" if r.get("pixel_checks_passed") else "FAIL"
            vals = [f"{sm[k]['p50_ms']:7.2f}" if k in sm else f"{'--':>7}" for k, _ in lcols]
            print(
                f"{r['backend']:>13} {r['rows']:8d} {r['startup_total_ms']:7.1f} {r['rss_mb']:6.1f} {px:>4} "
                + " ".join(vals)
            )


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--build", action="store_true")
    parser.add_argument("--features", default="all-macos" if sys.platform == "darwin" else "all-linux")
    parser.add_argument("--backends", default="skia,progpu,progpu-rust,quartz-metal,vello-gpu")
    parser.add_argument("--app-rows", default="30,300,1000,3000")
    parser.add_argument("--list-rows", default="10000,1000000")
    parser.add_argument("--surface", default="metal" if sys.platform == "darwin" else "raster")
    parser.add_argument("--iterations", type=int, default=5)
    parser.add_argument("--verify-pixels", action="store_true")
    parser.add_argument("--dump-frame", action="store_true")
    parser.add_argument("--output", default=str(HERE / "results"))
    args = parser.parse_args()

    binary = build_binary(args.features) if args.build else default_binary()
    if not binary.is_file():
        binary = build_binary(args.features)

    out_dir = Path(args.output)
    out_dir.mkdir(parents=True, exist_ok=True)
    backends = [b.strip() for b in args.backends.split(",") if b.strip()]
    app_rows = [int(x) for x in args.app_rows.split(",") if x.strip()]
    list_rows = [int(x) for x in args.list_rows.split(",") if x.strip()]

    reports = []
    for rows in app_rows:
        for backend in backends:
            surf = "raster" if backend in ("vello", "quartz") else args.surface
            reports.append(
                run_cell(binary, "app", rows, backend, surf, args.iterations, out_dir, args.verify_pixels, args.dump_frame)
            )
    for rows in list_rows:
        for backend in backends:
            surf = "raster" if backend in ("vello", "quartz") else args.surface
            reports.append(
                run_cell(binary, "list", rows, backend, surf, args.iterations, out_dir, args.verify_pixels, args.dump_frame)
            )

    (out_dir / "summary.json").write_text(json.dumps(reports, indent=2))
    print_summary(reports)


if __name__ == "__main__":
    main()
