#!/usr/bin/env python3
"""CI build-hygiene helpers for FerroUI and FerroUI applications.

Provides deterministic, stdlib-only helpers used by `.github/actions/setup-ferro`
and `.github/workflows/app.yml`:

- `prune-target`: Check free disk space at most once per job (guarded by an
  environment sentinel so later steps never wipe artifacts built by earlier
  steps) and clear the target directory only when free space is below the
  requested GiB threshold.
- `target-dir`: Compute a sanitized per-runner isolated `CARGO_TARGET_DIR`
  under a shared base directory to eliminate Cargo lock-file contention across
  concurrent self-hosted runners.
- `sccache-env`: Export worktree-safe sccache environment variables
  (`RUSTC_WRAPPER`, `CARGO_INCREMENTAL=0`, `SCCACHE_BASEDIRS`,
  `SCCACHE_BASEDIRS_VERBATIM_ENV_DEPS=CARGO_MANIFEST_DIR,CARGO_MANIFEST_PATH`,
  `SCCACHE_IGNORE_SERVER_IO_ERROR=1`, plus optional cache directory, size limit,
  and Unix domain socket).
- `wasm-fingerprint`: Compute a deterministic SHA-256 fingerprint over browser
  build options, FerroUI revision, and workspace build inputs (with optional
  exclusion globs for files that do not affect the compiled WebAssembly bundle).
- `wasm-seal` / `wasm-verify`: Write and verify a sorted SHA-256 manifest for
  every file in a built browser site so cached WebAssembly artifacts are only
  reused after byte-level integrity verification.
"""

from __future__ import annotations

import argparse
import fnmatch
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import socket
import subprocess
import sys

DEFAULT_SENTINEL_ENV = "FERROUI_DISK_PRUNED"
DEFAULT_SKIP_DIRS = frozenset({
    ".git",
    "target",
    "node_modules",
    ".venv",
    "__pycache__",
})
DEFAULT_WASM_EXCLUDES = (
    ".github/**",
    "docs/**",
    "**/*.md",
)
MANIFEST_FORMAT = "ferroui-wasm-manifest-v1"
SAFE_NAME_RE = re.compile(r"[^A-Za-z0-9._-]+")


def _append_kv_file(path: Path, pairs: list[tuple[str, str]]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a", encoding="utf-8") as handle:
        for key, value in pairs:
            if "\n" in value or "\r" in value:
                raise ValueError(f"newline is not allowed in single-line value for {key}")
            handle.write(f"{key}={value}\n")


def _sanitize_component(value: str, fallback: str = "default") -> str:
    cleaned = SAFE_NAME_RE.sub("-", value.strip()).strip("-.")
    return cleaned or fallback


def _existing_ancestor(path: Path) -> Path:
    cur = path
    while not cur.exists():
        parent = cur.parent
        if parent == cur:
            break
        cur = parent
    return cur


def _clear_directory_contents(target_dir: Path) -> int:
    """Remove all entries inside `target_dir` while preserving the directory itself."""
    removed = 0
    for child in list(target_dir.iterdir()):
        if child.is_symlink() or child.is_file():
            child.unlink()
        else:
            shutil.rmtree(child)
        removed += 1
    return removed


def prune_target(
    target_dir: Path,
    min_free_gb: float,
    *,
    env: dict[str, str] | None = None,
    sentinel_env: str = DEFAULT_SENTINEL_ENV,
    github_env: Path | None = None,
    dry_run: bool = False,
    disk_usage_fn=shutil.disk_usage,
) -> dict[str, object]:
    """Prune `target_dir` at most once per job when free disk space is low."""
    env_map = os.environ if env is None else env
    if min_free_gb <= 0:
        return {"action": "disabled", "target_dir": str(target_dir), "min_free_gb": min_free_gb}

    if env_map.get(sentinel_env) == "1":
        return {
            "action": "already-checked",
            "sentinel": sentinel_env,
            "target_dir": str(target_dir),
        }

    probe = _existing_ancestor(target_dir)
    usage = disk_usage_fn(probe)
    free_gb = usage.free / float(1024 ** 3)
    action = "disk-ok"
    removed = 0

    if free_gb < min_free_gb:
        if target_dir.exists() and target_dir.is_dir():
            if dry_run:
                action = "dry-run-prune"
            else:
                removed = _clear_directory_contents(target_dir)
                action = "pruned"
        else:
            action = "below-threshold-missing-target"

    if github_env is not None and not dry_run:
        _append_kv_file(github_env, [(sentinel_env, "1")])

    return {
        "action": action,
        "target_dir": str(target_dir),
        "probe": str(probe),
        "free_gb": round(free_gb, 3),
        "min_free_gb": min_free_gb,
        "removed_entries": removed,
        "sentinel": sentinel_env,
    }


def compute_target_dir(
    base: Path,
    runner: str | None = None,
    key: str | None = None,
    *,
    create: bool = True,
    github_env: Path | None = None,
) -> Path:
    """Compute a runner-isolated Cargo target directory under `base`."""
    raw_runner = runner or os.environ.get("RUNNER_NAME") or socket.gethostname() or "runner"
    runner_part = _sanitize_component(raw_runner, "runner")
    if key and key.strip():
        name = f"{runner_part}-{_sanitize_component(key, 'default')}"
    else:
        name = runner_part
    resolved = base.expanduser().resolve() / name
    if create:
        resolved.mkdir(parents=True, exist_ok=True)
    if github_env is not None:
        _append_kv_file(github_env, [("CARGO_TARGET_DIR", str(resolved))])
    return resolved


def build_sccache_env(
    workspace: Path,
    *,
    target_dir: Path | None = None,
    ferroui: Path | None = None,
    sccache_bin: str | None = None,
    cache_dir: Path | None = None,
    cache_size: str | None = None,
    uds: Path | None = None,
    pathsep: str | None = None,
) -> dict[str, str]:
    """Build worktree-safe sccache environment variables."""
    ws = workspace.expanduser().resolve()
    td = (target_dir if target_dir is not None else ws / "target").expanduser().resolve()
    basedirs: list[str] = []
    candidates = [ws, td]
    if ferroui is not None:
        candidates.append(ferroui.expanduser().resolve())
    for candidate in candidates:
        s = str(candidate)
        if s not in basedirs:
            basedirs.append(s)

    sep = os.pathsep if pathsep is None else pathsep
    wrapper = sccache_bin or shutil.which("sccache") or "sccache"
    result: dict[str, str] = {
        "RUSTC_WRAPPER": wrapper,
        "CARGO_INCREMENTAL": "0",
        "SCCACHE_BASEDIRS": sep.join(basedirs),
        "SCCACHE_BASEDIRS_VERBATIM_ENV_DEPS": "CARGO_MANIFEST_DIR,CARGO_MANIFEST_PATH",
        "SCCACHE_IGNORE_SERVER_IO_ERROR": "1",
    }
    if cache_dir is not None:
        result["SCCACHE_DIR"] = str(cache_dir.expanduser().resolve())
    if cache_size:
        result["SCCACHE_CACHE_SIZE"] = cache_size.strip()
    if uds is not None:
        result["SCCACHE_SERVER_UDS"] = str(uds.expanduser().resolve())
    return result


def _matches_any_glob(rel_posix: str, patterns: tuple[str, ...] | list[str]) -> bool:
    for pattern in patterns:
        pat = pattern.strip().lstrip("./")
        if not pat:
            continue
        if fnmatch.fnmatch(rel_posix, pat):
            return True
        if pat.endswith("/**"):
            prefix = pat[:-3].rstrip("/")
            if rel_posix == prefix or rel_posix.startswith(prefix + "/"):
                return True
        if pat.startswith("**/"):
            tail = pat[3:]
            if fnmatch.fnmatch(rel_posix, tail) or fnmatch.fnmatch(Path(rel_posix).name, tail):
                return True
    return False


def _git_revision_fingerprint(repo: Path) -> str:
    """Return HEAD commit SHA (plus dirty status hash) for a git checkout, or empty string."""
    if not (repo / ".git").exists():
        return ""
    head = subprocess.run(
        ["git", "-C", str(repo), "rev-parse", "HEAD"],
        capture_output=True,
        text=True,
        check=False,
    )
    if head.returncode != 0:
        return ""
    rev = head.stdout.strip()
    status = subprocess.run(
        ["git", "-C", str(repo), "status", "--porcelain=v1"],
        capture_output=True,
        text=True,
        check=False,
    )
    dirty = status.stdout.strip()
    if not dirty:
        return rev
    dirty_hash = hashlib.sha256(dirty.encode("utf-8")).hexdigest()[:16]
    return f"{rev}-dirty-{dirty_hash}"


def _file_sha256(path: Path) -> str:
    hasher = hashlib.sha256()
    with path.open("rb") as handle:
        while True:
            chunk = handle.read(65536)
            if not chunk:
                break
            hasher.update(chunk)
    return hasher.hexdigest()


def compute_wasm_fingerprint(
    workspace: Path,
    package: str,
    *,
    ferroui: Path | None = None,
    features: str = "",
    profile: str = "browser",
    brotli: bool = False,
    threads: bool = False,
    unwind: bool = False,
    excludes: list[str] | None = None,
    include_default_excludes: bool = True,
    extra_keys: list[str] | None = None,
) -> dict[str, object]:
    """Compute a deterministic SHA-256 fingerprint for a browser WASM build."""
    ws = workspace.expanduser().resolve()
    ferroui_resolved = ferroui.expanduser().resolve() if ferroui is not None else None
    ferroui_rel: Path | None = None
    ferroui_rev = ""
    if ferroui_resolved is not None and ferroui_resolved.exists():
        ferroui_rev = _git_revision_fingerprint(ferroui_resolved)
        if ferroui_resolved != ws:
            try:
                ferroui_rel = ferroui_resolved.relative_to(ws)
            except ValueError:
                ferroui_rel = None

    all_excludes: list[str] = []
    if include_default_excludes:
        all_excludes.extend(DEFAULT_WASM_EXCLUDES)
    if excludes:
        all_excludes.extend(excludes)

    normalized_features = ",".join(
        sorted(f.strip() for f in features.replace(" ", ",").split(",") if f.strip())
    )

    hasher = hashlib.sha256()
    metadata = {
        "format": "ferroui-wasm-fingerprint-v1",
        "package": package,
        "features": normalized_features,
        "profile": "browser-unwind" if unwind else profile,
        "brotli": bool(brotli),
        "threads": bool(threads),
        "unwind": bool(unwind),
        "ferroui_rev": ferroui_rev,
        "extra_keys": sorted(extra_keys or []),
    }
    hasher.update(json.dumps(metadata, sort_keys=True).encode("utf-8"))
    hasher.update(b"\n")

    hashed_files = 0
    for root, dirs, files in os.walk(ws):
        root_path = Path(root)
        rel_root = root_path.relative_to(ws)
        pruned_dirs: list[str] = []
        for d in sorted(dirs):
            if d in DEFAULT_SKIP_DIRS:
                continue
            rel_dir = rel_root / d
            if ferroui_rel is not None and rel_dir == ferroui_rel and ferroui_rev:
                continue
            rel_dir_posix = rel_dir.as_posix()
            if _matches_any_glob(rel_dir_posix + "/", all_excludes) or _matches_any_glob(
                rel_dir_posix, all_excludes
            ):
                continue
            pruned_dirs.append(d)
        dirs[:] = pruned_dirs

        for filename in sorted(files):
            rel_file = rel_root / filename
            rel_posix = rel_file.as_posix()
            if _matches_any_glob(rel_posix, all_excludes):
                continue
            full_path = root_path / filename
            if full_path.is_symlink():
                target_str = os.readlink(full_path)
                hasher.update(f"L {rel_posix} -> {target_str}\n".encode("utf-8"))
            elif full_path.is_file():
                digest = _file_sha256(full_path)
                hasher.update(f"F {rel_posix} {digest}\n".encode("utf-8"))
            else:
                continue
            hashed_files += 1

    return {
        "fingerprint": hasher.hexdigest(),
        "hashed_files": hashed_files,
        "ferroui_rev": ferroui_rev,
        "metadata": metadata,
    }


def _collect_site_hashes(site_dir: Path) -> dict[str, str]:
    root = site_dir.expanduser().resolve()
    if not root.is_dir():
        raise FileNotFoundError(f"site directory does not exist: {root}")
    entries: dict[str, str] = {}
    for dirpath, dirs, files in os.walk(root):
        dirs.sort()
        cur = Path(dirpath)
        for filename in sorted(files):
            full = cur / filename
            if not full.is_file():
                continue
            rel = full.relative_to(root).as_posix()
            entries[rel] = _file_sha256(full)
    return entries


def seal_wasm_site(site_dir: Path, manifest_path: Path) -> dict[str, object]:
    """Write a sorted SHA-256 manifest for every file in `site_dir`."""
    entries = _collect_site_hashes(site_dir)
    if not entries:
        raise ValueError(f"refusing to seal empty site directory: {site_dir}")
    manifest = {
        "format": MANIFEST_FORMAT,
        "file_count": len(entries),
        "files": entries,
    }
    manifest_path.parent.mkdir(parents=True, exist_ok=True)
    manifest_path.write_text(json.dumps(manifest, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    return manifest


def verify_wasm_site(site_dir: Path, manifest_path: Path) -> tuple[bool, list[str]]:
    """Verify every file in `site_dir` against `manifest_path`."""
    errors: list[str] = []
    if not manifest_path.is_file():
        return False, [f"manifest missing: {manifest_path}"]
    if not site_dir.is_dir():
        return False, [f"site directory missing: {site_dir}"]

    try:
        raw = json.loads(manifest_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        return False, [f"manifest unreadable: {exc}"]

    if not isinstance(raw, dict) or raw.get("format") != MANIFEST_FORMAT:
        return False, ["manifest format mismatch"]
    expected = raw.get("files")
    if not isinstance(expected, dict) or not expected:
        return False, ["manifest has no file entries"]

    actual = _collect_site_hashes(site_dir)
    expected_keys = set(expected.keys())
    actual_keys = set(actual.keys())

    for missing in sorted(expected_keys - actual_keys):
        errors.append(f"missing file: {missing}")
    for extra in sorted(actual_keys - expected_keys):
        errors.append(f"unexpected file: {extra}")
    for rel in sorted(expected_keys & actual_keys):
        if actual[rel] != expected[rel]:
            errors.append(f"checksum mismatch: {rel}")

    return len(errors) == 0, errors


def _cmd_prune_target(args: argparse.Namespace) -> int:
    target = Path(args.target_dir) if args.target_dir else Path(os.environ.get("CARGO_TARGET_DIR", "target"))
    gh_env_str = args.github_env if args.github_env is not None else os.environ.get("GITHUB_ENV", "")
    gh_env = Path(gh_env_str) if gh_env_str else None
    result = prune_target(
        target,
        args.min_free_gb,
        sentinel_env=args.sentinel_env,
        github_env=gh_env,
        dry_run=args.dry_run,
    )
    print(json.dumps(result, sort_keys=True))
    return 0


def _cmd_target_dir(args: argparse.Namespace) -> int:
    gh_env_str = args.github_env if args.github_env is not None else os.environ.get("GITHUB_ENV", "")
    gh_env = Path(gh_env_str) if gh_env_str else None
    resolved = compute_target_dir(
        Path(args.base),
        runner=args.runner,
        key=args.key,
        create=not args.no_mkdir,
        github_env=gh_env,
    )
    print(resolved)
    return 0


def _cmd_sccache_env(args: argparse.Namespace) -> int:
    target_dir = (
        Path(args.target_dir)
        if args.target_dir
        else (Path(os.environ["CARGO_TARGET_DIR"]) if "CARGO_TARGET_DIR" in os.environ else None)
    )
    env_vars = build_sccache_env(
        Path(args.workspace),
        target_dir=target_dir,
        ferroui=Path(args.ferroui) if args.ferroui else None,
        sccache_bin=args.sccache_bin,
        cache_dir=Path(args.cache_dir) if args.cache_dir else None,
        cache_size=args.cache_size,
        uds=Path(args.uds) if args.uds else None,
    )
    gh_env_str = args.github_env if args.github_env is not None else os.environ.get("GITHUB_ENV", "")
    if gh_env_str:
        _append_kv_file(Path(gh_env_str), list(env_vars.items()))
    if args.format == "json":
        print(json.dumps(env_vars, indent=2, sort_keys=True))
    else:
        for key, value in env_vars.items():
            print(f"{key}={value}")
    return 0


def _cmd_wasm_fingerprint(args: argparse.Namespace) -> int:
    excludes: list[str] = list(args.exclude or [])
    if args.exclude_lines:
        for line in args.exclude_lines.splitlines():
            stripped = line.strip()
            if stripped and not stripped.startswith("#"):
                excludes.append(stripped)
    result = compute_wasm_fingerprint(
        Path(args.workspace),
        args.package,
        ferroui=Path(args.ferroui) if args.ferroui else None,
        features=args.features,
        profile=args.profile,
        brotli=args.brotli,
        threads=args.threads,
        unwind=args.unwind,
        excludes=excludes,
        include_default_excludes=not args.no_default_excludes,
        extra_keys=args.extra_key,
    )
    gh_out_str = args.github_output if args.github_output is not None else os.environ.get("GITHUB_OUTPUT", "")
    if gh_out_str:
        _append_kv_file(
            Path(gh_out_str),
            [
                ("fingerprint", str(result["fingerprint"])),
                ("hashed_files", str(result["hashed_files"])),
                ("ferroui_rev", str(result["ferroui_rev"])),
            ],
        )
    if args.json:
        print(json.dumps(result, indent=2, sort_keys=True))
    else:
        print(result["fingerprint"])
    return 0


def _cmd_wasm_seal(args: argparse.Namespace) -> int:
    manifest = seal_wasm_site(Path(args.dir), Path(args.manifest))
    print(f"sealed {manifest['file_count']} files -> {args.manifest}")
    return 0


def _cmd_wasm_verify(args: argparse.Namespace) -> int:
    ok, errors = verify_wasm_site(Path(args.dir), Path(args.manifest))
    gh_out_str = args.github_output if args.github_output is not None else os.environ.get("GITHUB_OUTPUT", "")
    if gh_out_str:
        _append_kv_file(Path(gh_out_str), [("verified", "true" if ok else "false")])
    if ok:
        print(f"verified: {args.dir}")
        return 0
    for err in errors:
        print(f"verify-failed: {err}", file=sys.stderr)
    return 0 if args.soft else 1


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="ferro_ci.py",
        description="CI build-hygiene helpers for FerroUI and FerroUI applications.",
    )
    sub = parser.add_subparsers(dest="command", required=True)

    p_prune = sub.add_parser("prune-target", help="Prune target dir once per job when free disk space is low.")
    p_prune.add_argument("--target-dir", default="", help="Cargo target directory (default: $CARGO_TARGET_DIR or target)")
    p_prune.add_argument("--min-free-gb", type=float, required=True, help="Minimum free GiB required before pruning")
    p_prune.add_argument("--sentinel-env", default=DEFAULT_SENTINEL_ENV, help="Environment sentinel variable name")
    p_prune.add_argument("--github-env", default=None, help="Path to $GITHUB_ENV file (empty to disable)")
    p_prune.add_argument("--dry-run", action="store_true", help="Report action without deleting files")
    p_prune.set_defaults(func=_cmd_prune_target)

    p_td = sub.add_parser("target-dir", help="Compute a runner-isolated CARGO_TARGET_DIR.")
    p_td.add_argument("--base", required=True, help="Base directory for per-runner target directories")
    p_td.add_argument("--runner", default="", help="Runner name (default: $RUNNER_NAME or hostname)")
    p_td.add_argument("--key", default="", help="Optional cache/job key suffix")
    p_td.add_argument("--no-mkdir", action="store_true", help="Do not create the directory")
    p_td.add_argument("--github-env", default=None, help="Path to $GITHUB_ENV file (empty to disable)")
    p_td.set_defaults(func=_cmd_target_dir)

    p_sc = sub.add_parser("sccache-env", help="Export worktree-safe sccache environment variables.")
    p_sc.add_argument("--workspace", default=".", help="Workspace root directory")
    p_sc.add_argument("--target-dir", default="", help="Cargo target directory")
    p_sc.add_argument("--ferroui", default="", help="Optional FerroUI directory outside the workspace")
    p_sc.add_argument("--sccache-bin", default="", help="Path or command name of sccache")
    p_sc.add_argument("--cache-dir", default="", help="Optional SCCACHE_DIR")
    p_sc.add_argument("--cache-size", default="", help="Optional SCCACHE_CACHE_SIZE (e.g. 10G)")
    p_sc.add_argument("--uds", default="", help="Optional SCCACHE_SERVER_UDS socket path")
    p_sc.add_argument("--github-env", default=None, help="Path to $GITHUB_ENV file (empty to disable)")
    p_sc.add_argument("--format", choices=("env", "json"), default="env")
    p_sc.set_defaults(func=_cmd_sccache_env)

    p_fp = sub.add_parser("wasm-fingerprint", help="Compute SHA-256 fingerprint for a browser WASM build.")
    p_fp.add_argument("--workspace", default=".", help="Application workspace root")
    p_fp.add_argument("--ferroui", default="", help="FerroUI directory (submodule or root)")
    p_fp.add_argument("--package", required=True, help="Browser host package name")
    p_fp.add_argument("--features", default="", help="Cargo features string")
    p_fp.add_argument("--profile", default="browser", help="Cargo profile name")
    p_fp.add_argument("--brotli", action="store_true")
    p_fp.add_argument("--threads", action="store_true")
    p_fp.add_argument("--unwind", action="store_true")
    p_fp.add_argument("--exclude", action="append", default=[], help="Glob pattern to exclude (repeatable)")
    p_fp.add_argument("--exclude-lines", default="", help="Newline-separated exclude globs")
    p_fp.add_argument("--no-default-excludes", action="store_true")
    p_fp.add_argument("--extra-key", action="append", default=[], help="Additional string salt (repeatable)")
    p_fp.add_argument("--github-output", default=None, help="Path to $GITHUB_OUTPUT file (empty to disable)")
    p_fp.add_argument("--json", action="store_true")
    p_fp.set_defaults(func=_cmd_wasm_fingerprint)

    p_seal = sub.add_parser("wasm-seal", help="Write a SHA-256 manifest for a built browser site.")
    p_seal.add_argument("--dir", required=True, help="Built site directory")
    p_seal.add_argument("--manifest", required=True, help="Output manifest JSON path")
    p_seal.set_defaults(func=_cmd_wasm_seal)

    p_verify = sub.add_parser("wasm-verify", help="Verify a built browser site against its SHA-256 manifest.")
    p_verify.add_argument("--dir", required=True, help="Built site directory")
    p_verify.add_argument("--manifest", required=True, help="Manifest JSON path")
    p_verify.add_argument("--github-output", default=None, help="Path to $GITHUB_OUTPUT file (empty to disable)")
    p_verify.add_argument("--soft", action="store_true", help="Exit 0 even on mismatch (writes verified=false)")
    p_verify.set_defaults(func=_cmd_wasm_verify)

    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    return args.func(args)


if __name__ == "__main__":
    raise SystemExit(main())
