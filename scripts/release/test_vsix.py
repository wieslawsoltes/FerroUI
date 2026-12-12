#!/usr/bin/env python3
"""Unit tests for scripts/release/vsix.py."""

import subprocess
import tempfile
import unittest
from pathlib import Path
from zipfile import ZipFile

from scripts.release import vsix


def write_fake_vsix(path: Path, identity: dict[str, str], target: str) -> None:
    package_json = (
        f'{{"name": "{identity["name"]}", '
        f'"publisher": "{identity["publisher"]}", '
        f'"version": "{identity["version"]}"}}\n'
    )
    manifest_xml = (
        '<?xml version="1.0" encoding="utf-8"?>'
        '<PackageManifest Version="2.0.0" xmlns="http://schemas.microsoft.com/developer/vsx-schema/2011">'
        "<Metadata>"
        f'<Identity Language="en-US" Id="{identity["name"]}" Version="{identity["version"]}" '
        f'Publisher="{identity["publisher"]}" TargetPlatform="{target}" />'
        "</Metadata>"
        "</PackageManifest>"
    )
    with ZipFile(path, "w") as archive:
        archive.writestr("extension/package.json", package_json)
        archive.writestr("extension.vsixmanifest", manifest_xml)


def build_recorded_release_dir(root: Path, identity: dict[str, str], version: str, revision: str) -> Path:
    all_dir = root / "all"
    all_dir.mkdir()
    for target in vsix.TARGETS:
        staged = root / f"staged-{target}.vsix"
        write_fake_vsix(staged, identity, target)
        out_dir = root / f"rec-{target}"
        vsix.record(staged, target, out_dir, version, revision, identity)
        for item in out_dir.iterdir():
            (all_dir / item.name).write_bytes(item.read_bytes())
    return all_dir


class VsixTests(unittest.TestCase):
    def test_read_identity_matches_manifest_and_lockfile(self):
        identity = vsix.read_identity()
        self.assertEqual(identity["name"], "ferroui")
        self.assertEqual(identity["publisher"], "FerroUI")
        self.assertRegex(identity["version"], vsix.EXTENSION_VERSION)

    def test_record_verify_and_replay_roundtrip(self):
        identity = vsix.read_identity()
        revision = "a" * 40
        version = "0.7.0-preview.1"
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            all_dir = root / "all"
            all_dir.mkdir()
            for target in vsix.TARGETS:
                staged = root / f"staged-{target}.vsix"
                write_fake_vsix(staged, identity, target)
                out_dir = root / f"rec-{target}"
                vsix.record(staged, target, out_dir, version, revision, identity)
                replay = vsix.verify_replay(out_dir, target, revision, identity)
                self.assertEqual(Path(replay["path"]).parent, out_dir.resolve())
                for item in out_dir.iterdir():
                    (all_dir / item.name).write_bytes(item.read_bytes())
            vsix.verify(all_dir, version, revision, identity)

    def test_record_and_replay_support_extra_targets(self):
        identity = vsix.read_identity()
        revision = "b" * 40
        version = "0.7.0-preview.1"
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for target in vsix.EXTRA_TARGETS:
                staged = root / f"staged-{target}.vsix"
                write_fake_vsix(staged, identity, target)
                out_dir = root / f"rec-{target}"
                vsix.record(staged, target, out_dir, version, revision, identity)
                replay = vsix.verify_replay(out_dir, target, revision, identity)
                self.assertTrue(replay["path"].endswith(f"-{target}.vsix"))

    def test_verify_package_rejects_mismatched_target_or_version(self):
        identity = vsix.read_identity()
        with tempfile.TemporaryDirectory() as tmp:
            pkg = Path(tmp) / "bad.vsix"
            write_fake_vsix(pkg, identity, "linux-x64")
            with self.assertRaises(ValueError):
                vsix.verify_package(pkg, "darwin-arm64", identity)
            with self.assertRaises(ValueError):
                vsix.verify_package(pkg, "linux-x64", {**identity, "version": "9.9.9"})

    def test_publish_dry_run_verifies_without_invoking_registries(self):
        identity = vsix.read_identity()
        revision = "c" * 40
        version = "0.7.0-preview.1"
        called = []
        with tempfile.TemporaryDirectory() as tmp:
            all_dir = build_recorded_release_dir(Path(tmp), identity, version, revision)
            summary = vsix.publish(
                all_dir,
                version,
                revision,
                identity,
                dry_run=True,
                env={},
                runner=lambda cmd, **_kw: called.append(cmd) or subprocess.CompletedProcess(cmd, 0),
            )
            self.assertEqual(called, [])
            self.assertEqual(summary, {"prerelease": True, "dry_run": True, "marketplace": "dry-run", "openvsx": "dry-run"})

    def test_publish_skips_missing_tokens_unless_required(self):
        identity = vsix.read_identity()
        revision = "d" * 40
        version = "0.7.0"
        with tempfile.TemporaryDirectory() as tmp:
            all_dir = build_recorded_release_dir(Path(tmp), identity, version, revision)
            summary = vsix.publish(all_dir, version, revision, identity, env={})
            self.assertEqual(summary["marketplace"], "skipped")
            self.assertEqual(summary["openvsx"], "skipped")
            self.assertFalse(summary["prerelease"])
            with self.assertRaises(ValueError):
                vsix.publish(all_dir, version, revision, identity, env={}, require_tokens=True)

    def test_publish_invokes_vsce_and_ovsx_with_env_tokens_and_prerelease_flag(self):
        identity = vsix.read_identity()
        revision = "e" * 40
        version = "0.7.0-preview.2"
        calls: list[tuple[list[str], dict[str, str]]] = []

        def fake_runner(cmd, *, cwd=None, env=None, check=False):
            calls.append((cmd, dict(env or {})))
            return subprocess.CompletedProcess(cmd, 0)

        with tempfile.TemporaryDirectory() as tmp:
            all_dir = build_recorded_release_dir(Path(tmp), identity, version, revision)
            summary = vsix.publish(
                all_dir,
                version,
                revision,
                identity,
                env={"VSCE_PAT": "secret-vsce", "OVSX_PAT": "secret-ovsx"},
                runner=fake_runner,
            )
            self.assertEqual(summary["marketplace"], "published")
            self.assertEqual(summary["openvsx"], "published")
            self.assertTrue(summary["prerelease"])
            self.assertEqual(len(calls), len(vsix.TARGETS) * 2)
            for cmd, env in calls:
                self.assertIn("--pre-release", cmd)
                self.assertIn("--skip-duplicate", cmd)
                # Tokens must only travel via environment, never command-line arguments.
                self.assertFalse(any("secret-" in part for part in cmd))
                if "--packagePath" in cmd:
                    self.assertEqual(env["VSCE_PAT"], "secret-vsce")
                else:
                    self.assertEqual(env["OVSX_PAT"], "secret-ovsx")


if __name__ == "__main__":
    unittest.main()
