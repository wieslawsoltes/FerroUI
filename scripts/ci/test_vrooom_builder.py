#!/usr/bin/env python3
"""Unit tests for scripts/ci/build-vrooom-linux.sh and vrooom-linux.version.json (#2482)."""

from __future__ import annotations

import hashlib
import json
import os
import re
import subprocess
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
SCRIPT = REPO_ROOT / "scripts" / "ci" / "build-vrooom-linux.sh"
PIN_FILE = REPO_ROOT / "scripts" / "ci" / "vrooom-linux.version.json"
NOTICE_FILE = REPO_ROOT / "NOTICE.md"


class VrooomBuilderTests(unittest.TestCase):
    def test_version_pin_has_exact_40_char_sha_and_profiles(self) -> None:
        pin = json.loads(PIN_FILE.read_text(encoding="utf-8"))
        self.assertEqual(pin["project"], "google/vrooom")
        self.assertEqual(pin["license"], "Apache-2.0")
        self.assertEqual(pin["vulkanApiVersion"], "1.4.369")
        self.assertEqual(pin["conformanceVersion"], "0.0.0.0")
        self.assertRegex(pin["commit"], r"^[0-9a-f]{40}$")
        self.assertEqual(pin["supportedRids"], ["linux-x64", "linux-arm64"])
        for profile in ("ci-fast", "ci-hardened", "desktop-fallback", "android-sphal"):
            self.assertIn(profile, pin["profiles"])
        ci_fast = pin["profiles"]["ci-fast"]["env"]
        self.assertEqual(ci_fast["VROOOM_THREADS"], "4")
        self.assertEqual(ci_fast["VROOOM_WAVE_WIDTH"], "64")
        self.assertEqual(ci_fast["VROOOM_SUPER_TILE"], "32")
        self.assertEqual(ci_fast["VROOOM_SCREEN_TILE_CACHE_MB"], "16")
        self.assertEqual(ci_fast["VROOOM_SHARED_CACHE_MB"], "16")
        self.assertEqual(ci_fast["VROOOM_SHARED_CACHE_DISCARD_ON_END"], "1")
        self.assertEqual(pin["profiles"]["ci-hardened"]["env"]["VROOOM_VERIFY_IR"], "1")

    def test_notice_records_google_vrooom_apache2(self) -> None:
        notice = NOTICE_FILE.read_text(encoding="utf-8")
        self.assertIn("Google VROOOM", notice)
        self.assertIn("Apache-2.0", notice)
        self.assertIn("Google LLC", notice)

    def test_workspace_cargo_toml_has_no_vrooom_crate_dependency(self) -> None:
        root_toml = (REPO_ROOT / "Cargo.toml").read_text(encoding="utf-8")
        self.assertNotRegex(root_toml, r"(?m)^\s*vrooom[-_a-z]*\s*=")

    def test_print_env_and_cache_key(self) -> None:
        key = subprocess.check_output(
            ["bash", str(SCRIPT), "--rid", "linux-x64", "--print-cache-key"],
            text=True,
        ).strip()
        self.assertRegex(key, r"^ferroui-vrooom-linux-x64-[0-9a-f]{12}-rustc-")

        env_fast = subprocess.check_output(
            ["bash", str(SCRIPT), "--rid", "linux-x64", "--print-env", "ci-fast"],
            text=True,
        )
        self.assertIn("release/vrooom_icd.json", env_fast)
        self.assertIn("export VROOOM_THREADS=4", env_fast)
        self.assertIn("export VROOOM_SHARED_CACHE_DISCARD_ON_END=1", env_fast)

        env_hardened = subprocess.check_output(
            ["bash", str(SCRIPT), "--rid", "linux-arm64", "--print-env", "ci-hardened"],
            text=True,
        )
        self.assertIn("linux-arm64/hardened/vrooom_icd.json", env_hardened)
        self.assertIn("export VROOOM_VERIFY_IR=1", env_hardened)

    def test_verify_detects_valid_and_tampered_payloads(self) -> None:
        pin = json.loads(PIN_FILE.read_text(encoding="utf-8"))
        with tempfile.TemporaryDirectory() as tmp:
            out_dir = Path(tmp) / "vrooom-linux"
            rid_dir = out_dir / "linux-x64"
            for variant in ("release", "hardened"):
                vdir = rid_dir / variant
                vdir.mkdir(parents=True, exist_ok=True)
                (vdir / "libvulkan_vrooom.so").write_bytes(b"\x7fELF" + variant.encode("ascii"))
                (vdir / "vrooom_icd.json").write_text(
                    json.dumps(
                        {
                            "file_format_version": pin["icdFileFormatVersion"],
                            "ICD": {
                                "library_path": "./libvulkan_vrooom.so",
                                "api_version": pin["vulkanApiVersion"],
                            },
                        },
                        indent=2,
                    )
                    + "\n",
                    encoding="utf-8",
                )
                (vdir / "BUILD-MANIFEST.txt").write_text(
                    f"commit={pin['commit']}\nvariant={variant}\n",
                    encoding="utf-8",
                )
                (vdir / "LICENSE").write_text("Apache-2.0\n", encoding="utf-8")

            lines = []
            for p in sorted(rid_dir.rglob("*")):
                if p.is_file():
                    rel = p.relative_to(rid_dir).as_posix()
                    digest = hashlib.sha256(p.read_bytes()).hexdigest()
                    lines.append(f"{digest}  {rel}")
            (rid_dir / "SHA256SUMS").write_text("\n".join(lines) + "\n", encoding="utf-8")

            ok = subprocess.run(
                ["bash", str(SCRIPT), "--rid", "linux-x64", "--out-dir", str(out_dir), "--verify"],
                capture_output=True,
                text=True,
            )
            self.assertEqual(ok.returncode, 0, ok.stderr)

            # Tamper with binary and ensure --verify fails cleanly
            (rid_dir / "hardened" / "libvulkan_vrooom.so").write_bytes(b"TAMPERED")
            bad = subprocess.run(
                ["bash", str(SCRIPT), "--rid", "linux-x64", "--out-dir", str(out_dir), "--verify"],
                capture_output=True,
                text=True,
            )
            self.assertNotEqual(bad.returncode, 0)


if __name__ == "__main__":
    unittest.main()
