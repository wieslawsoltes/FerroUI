#!/usr/bin/env python3
"""Dependency-ordered NuGet publisher for FerroUI.Avalonia.* and FerroUI.SkiaSharp.*.

Reads `nuget-release-manifest.json` produced by `scripts/pack_nuget_suite.py`, verifies
every package's SHA-256 digest and topological `(id, version)` dependency order (leaf
`*.Native.<rid>` packages first, then OS/flavor/Desktop/Runtime/umbrella meta-packages,
then managed bait-and-switch packages including dual-track `FerroUI.SkiaSharp` v3 and v4),
and pushes to a NuGet v3 feed with transient retry support (or runs a `--dry-run`).

Usage:
    python3 scripts/push_nuget_suite.py --dir <nuget_dir> --dry-run
    NUGET_API_KEY=... python3 scripts/push_nuget_suite.py --dir <nuget_dir> --source https://api.nuget.org/v3/index.json
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import subprocess
import sys
import time
from pathlib import Path


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def verify_push_order(manifest: dict) -> list[dict]:
    by_file = {p["file"]: p for p in manifest["packages"]}
    internal_keys = {(p["id"], p["version"]) for p in manifest["packages"]}
    ordered = [by_file[f] for f in manifest["push_order"]]
    if len(ordered) != len(manifest["packages"]):
        raise RuntimeError(
            f"push_order count ({len(ordered)}) does not match packages count ({len(manifest['packages'])})"
        )

    pushed_keys: set[tuple[str, str]] = set()
    for rec in ordered:
        for _tfm, deps in rec.get("dependencies", {}).items():
            for dep in deps:
                dep_key = (dep["id"], dep["version"])
                if dep_key in internal_keys and dep_key not in pushed_keys:
                    raise RuntimeError(
                        f"Topological push-order violation: '{rec['id']} {rec['version']}' depends on internal package "
                        f"'{dep['id']} {dep['version']}' which has not been pushed yet!"
                    )
        pushed_keys.add((rec["id"], rec["version"]))
    return ordered


def _push_with_retries(cmd: list[str], retries: int, backoff_seconds: float) -> None:
    attempt = 1
    while True:
        proc = subprocess.run(cmd, text=True, capture_output=True)
        if proc.returncode == 0:
            if proc.stdout.strip():
                print(proc.stdout.strip(), flush=True)
            return
        combined = f"{proc.stdout}\n{proc.stderr}"
        transient = any(
            token in combined.lower()
            for token in ("429", "too many requests", "502", "503", "504", "timeout", "temporarily unavailable")
        )
        if transient and attempt <= retries:
            delay = backoff_seconds * (2 ** (attempt - 1))
            print(
                f"    transient push failure (attempt {attempt}/{retries + 1}); retrying in {delay:.1f}s...",
                file=sys.stderr,
                flush=True,
            )
            time.sleep(delay)
            attempt += 1
            continue
        sys.stdout.write(proc.stdout)
        sys.stderr.write(proc.stderr)
        raise subprocess.CalledProcessError(proc.returncode, cmd)


def main() -> None:
    ap = argparse.ArgumentParser(description="Topologically ordered NuGet publisher for FerroUI suites")
    ap.add_argument("--dir", required=True, help="Directory containing .nupkg files and nuget-release-manifest.json")
    ap.add_argument("--source", default="https://api.nuget.org/v3/index.json", help="NuGet v3 push source URL or local feed")
    ap.add_argument("--api-key-env", default="NUGET_API_KEY", help="Environment variable holding the NuGet API key")
    ap.add_argument("--dotnet", default=os.environ.get("DOTNET_BIN", "dotnet"))
    ap.add_argument("--retries", type=int, default=3, help="Retries for transient HTTP 429/5xx push errors")
    ap.add_argument("--backoff", type=float, default=5.0, help="Initial retry backoff in seconds")
    ap.add_argument("--dry-run", action="store_true", help="Verify checksums & push order without pushing")
    args = ap.parse_args()

    out_dir = Path(args.dir).resolve()
    manifest_path = out_dir / "nuget-release-manifest.json"
    if not manifest_path.is_file():
        raise SystemExit(f"Missing release manifest: {manifest_path}")

    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    ordered = verify_push_order(manifest)

    # Verify every file & SHA-256 before pushing a single package
    for rec in ordered:
        pkg_path = out_dir / rec["file"]
        if not pkg_path.is_file():
            raise SystemExit(f"Package missing: {pkg_path}")
        actual = sha256_file(pkg_path)
        if actual != rec["sha256"]:
            raise SystemExit(f"SHA-256 mismatch for {pkg_path}: expected {rec['sha256']}, got {actual}")

    api_key = os.environ.get(args.api_key_env, "")
    if not args.dry_run and not api_key and args.source.startswith("http"):
        raise SystemExit(f"Environment variable '{args.api_key_env}' is required for pushing to {args.source}")

    print(
        f"[push_nuget_suite] Verified {len(ordered)} packages "
        f"(avalonia={manifest.get('avalonia_version')}, skia={manifest.get('skia_version')}, "
        f"skia_v4={manifest.get('skia_v4_version')}; checksums + (id, version) DAG order)."
    )
    for idx, rec in enumerate(ordered, start=1):
        pkg_path = out_dir / rec["file"]
        if args.dry_run:
            print(f"  [DRY-RUN {idx:2d}/{len(ordered)}] [{rec['tier']:15s}] {rec['file']} -> {args.source}")
            continue
        cmd = [args.dotnet, "nuget", "push", str(pkg_path), "--source", args.source, "--skip-duplicate"]
        if api_key:
            cmd += ["--api-key", api_key]
        print(f"  [PUSH {idx:2d}/{len(ordered)}] {rec['file']} -> {args.source}", flush=True)
        _push_with_retries(cmd, retries=args.retries, backoff_seconds=args.backoff)


if __name__ == "__main__":
    main()
