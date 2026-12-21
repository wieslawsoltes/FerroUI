"""Unit tests for scripts/ci/ferro_ci.py."""

from __future__ import annotations

from collections import namedtuple
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))

import ferro_ci as fc  # noqa: E402

DiskUsage = namedtuple("DiskUsage", ["total", "used", "free"])


def _gb(n: float) -> int:
    return int(n * (1024 ** 3))


class PruneTargetTests(unittest.TestCase):
    def test_prunes_when_below_threshold_and_writes_sentinel(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            target = root / "target"
            (target / "debug").mkdir(parents=True)
            (target / "debug" / "artifact.rlib").write_bytes(b"hello")
            gh_env = root / "github.env"

            res = fc.prune_target(
                target,
                min_free_gb=20.0,
                env={},
                github_env=gh_env,
                disk_usage_fn=lambda _: DiskUsage(_gb(100), _gb(90), _gb(10)),
            )

            self.assertEqual(res["action"], "pruned")
            self.assertEqual(res["removed_entries"], 1)
            self.assertTrue(target.is_dir())
            self.assertEqual(list(target.iterdir()), [])
            self.assertIn("FERROUI_DISK_PRUNED=1\n", gh_env.read_text(encoding="utf-8"))

    def test_sentinel_prevents_second_prune_even_when_disk_low(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            target = root / "target"
            (target / "debug").mkdir(parents=True)
            artifact = target / "debug" / "step1.rlib"
            artifact.write_bytes(b"built-in-step-1")

            res = fc.prune_target(
                target,
                min_free_gb=50.0,
                env={"FERROUI_DISK_PRUNED": "1"},
                disk_usage_fn=lambda _: DiskUsage(_gb(100), _gb(95), _gb(5)),
            )

            self.assertEqual(res["action"], "already-checked")
            self.assertTrue(artifact.exists())

    def test_no_prune_when_free_space_sufficient(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            target = root / "target"
            (target / "release").mkdir(parents=True)
            artifact = target / "release" / "keep.rlib"
            artifact.write_bytes(b"keep")
            gh_env = root / "github.env"

            res = fc.prune_target(
                target,
                min_free_gb=15.0,
                env={},
                github_env=gh_env,
                disk_usage_fn=lambda _: DiskUsage(_gb(100), _gb(60), _gb(40)),
            )

            self.assertEqual(res["action"], "disk-ok")
            self.assertTrue(artifact.exists())
            self.assertIn("FERROUI_DISK_PRUNED=1\n", gh_env.read_text(encoding="utf-8"))


class TargetDirTests(unittest.TestCase):
    def test_sanitizes_runner_and_key_and_writes_github_env(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            gh_env = root / "github.env"
            result = fc.compute_target_dir(
                root / "targets",
                runner="mac-mini / worker #1",
                key="desktop debug",
                github_env=gh_env,
            )
            self.assertTrue(result.is_dir())
            self.assertEqual(result.name, "mac-mini-worker-1-desktop-debug")
            self.assertEqual(
                gh_env.read_text(encoding="utf-8").strip(),
                f"CARGO_TARGET_DIR={result}",
            )


class SccacheEnvTests(unittest.TestCase):
    def test_exports_worktree_safe_flags_and_deduplicates_basedirs(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            ws = root / "app"
            ws.mkdir()
            td = ws / "target"
            ferro = root / "FerroUI"
            ferro.mkdir()
            cache = root / "sccache-dir"
            uds = root / "sccache.sock"

            env = fc.build_sccache_env(
                ws,
                target_dir=td,
                ferroui=ferro,
                sccache_bin="/usr/local/bin/sccache",
                cache_dir=cache,
                cache_size="12G",
                uds=uds,
                pathsep=":",
            )

            self.assertEqual(env["RUSTC_WRAPPER"], "/usr/local/bin/sccache")
            self.assertEqual(env["CARGO_INCREMENTAL"], "0")
            self.assertEqual(
                env["SCCACHE_BASEDIRS_VERBATIM_ENV_DEPS"],
                "CARGO_MANIFEST_DIR,CARGO_MANIFEST_PATH",
            )
            self.assertEqual(env["SCCACHE_IGNORE_SERVER_IO_ERROR"], "1")
            self.assertEqual(env["SCCACHE_BASEDIRS"], f"{ws}:{td}:{ferro}")
            self.assertEqual(env["SCCACHE_DIR"], str(cache))
            self.assertEqual(env["SCCACHE_CACHE_SIZE"], "12G")
            self.assertEqual(env["SCCACHE_SERVER_UDS"], str(uds))


class WasmFingerprintAndSealTests(unittest.TestCase):
    def _init_git_repo(self, path: Path) -> None:
        path.mkdir(parents=True, exist_ok=True)
        (path / "README.md").write_text("ferroui\n", encoding="utf-8")
        subprocess.run(["git", "-C", str(path), "init", "-q"], check=True)
        subprocess.run(["git", "-C", str(path), "config", "user.email", "ci@example.com"], check=True)
        subprocess.run(["git", "-C", str(path), "config", "user.name", "CI"], check=True)
        subprocess.run(["git", "-C", str(path), "add", "."], check=True)
        subprocess.run(["git", "-C", str(path), "commit", "-q", "-m", "init"], check=True)

    def test_fingerprint_tracks_rust_and_xaml_but_ignores_excluded_paths(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            ws = root / "app"
            (ws / "src").mkdir(parents=True)
            (ws / "docs").mkdir()
            (ws / "server").mkdir()
            (ws / "Cargo.toml").write_text('[package]\nname = "demo"\n', encoding="utf-8")
            (ws / "src" / "main.rs").write_text("fn main() {}\n", encoding="utf-8")
            (ws / "src" / "App.xaml").write_text("<Application/>\n", encoding="utf-8")
            (ws / "docs" / "guide.md").write_text("v1\n", encoding="utf-8")
            (ws / "server" / "index.ts").write_text("export const v = 1;\n", encoding="utf-8")

            ferroui = ws / "FerroUI"
            self._init_git_repo(ferroui)

            fp1 = fc.compute_wasm_fingerprint(
                ws, "demo", ferroui=ferroui, excludes=["server/**"]
            )["fingerprint"]

            # Docs and excluded server files do not alter the fingerprint.
            (ws / "docs" / "guide.md").write_text("v2\n", encoding="utf-8")
            (ws / "server" / "index.ts").write_text("export const v = 2;\n", encoding="utf-8")
            fp2 = fc.compute_wasm_fingerprint(
                ws, "demo", ferroui=ferroui, excludes=["server/**"]
            )["fingerprint"]
            self.assertEqual(fp1, fp2)

            # Changing XAML invalidates.
            (ws / "src" / "App.xaml").write_text("<Application Name=\"x\"/>\n", encoding="utf-8")
            fp3 = fc.compute_wasm_fingerprint(
                ws, "demo", ferroui=ferroui, excludes=["server/**"]
            )["fingerprint"]
            self.assertNotEqual(fp1, fp3)

            # Changing build option (brotli / features) invalidates.
            fp4 = fc.compute_wasm_fingerprint(
                ws, "demo", ferroui=ferroui, brotli=True, excludes=["server/**"]
            )["fingerprint"]
            self.assertNotEqual(fp3, fp4)

            # Changing FerroUI submodule commit invalidates.
            (ferroui / "README.md").write_text("ferroui-v2\n", encoding="utf-8")
            subprocess.run(["git", "-C", str(ferroui), "add", "."], check=True)
            subprocess.run(["git", "-C", str(ferroui), "commit", "-q", "-m", "v2"], check=True)
            fp5 = fc.compute_wasm_fingerprint(
                ws, "demo", ferroui=ferroui, excludes=["server/**"]
            )["fingerprint"]
            self.assertNotEqual(fp3, fp5)

    def test_seal_and_verify_detects_missing_extra_and_corrupt_files(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            site = root / "site"
            (site / "assets").mkdir(parents=True)
            (site / "index.html").write_text("<html>ok</html>", encoding="utf-8")
            (site / "app.wasm").write_bytes(b"\x00asm\x01\x00\x00\x00")
            (site / "assets" / "logo.txt").write_text("logo", encoding="utf-8")
            manifest = root / "site.sha256.json"

            sealed = fc.seal_wasm_site(site, manifest)
            self.assertEqual(sealed["file_count"], 3)
            self.assertTrue(json.loads(manifest.read_text(encoding="utf-8"))["files"]["app.wasm"])

            ok, errors = fc.verify_wasm_site(site, manifest)
            self.assertTrue(ok, errors)

            # Corrupt one byte.
            (site / "app.wasm").write_bytes(b"\x00asm\x02\x00\x00\x00")
            ok, errors = fc.verify_wasm_site(site, manifest)
            self.assertFalse(ok)
            self.assertTrue(any("checksum mismatch: app.wasm" in e for e in errors))

            # Restore and add an unexpected file.
            (site / "app.wasm").write_bytes(b"\x00asm\x01\x00\x00\x00")
            (site / "extra.js").write_text("x", encoding="utf-8")
            ok, errors = fc.verify_wasm_site(site, manifest)
            self.assertFalse(ok)
            self.assertTrue(any("unexpected file: extra.js" in e for e in errors))

            # Remove extra and delete an expected file.
            (site / "extra.js").unlink()
            (site / "assets" / "logo.txt").unlink()
            ok, errors = fc.verify_wasm_site(site, manifest)
            self.assertFalse(ok)
            self.assertTrue(any("missing file: assets/logo.txt" in e for e in errors))


if __name__ == "__main__":
    unittest.main()
