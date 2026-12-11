#!/usr/bin/env python3
"""Unit tests for scripts/release/vsix.py."""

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

    def test_verify_package_rejects_mismatched_target_or_version(self):
        identity = vsix.read_identity()
        with tempfile.TemporaryDirectory() as tmp:
            pkg = Path(tmp) / "bad.vsix"
            write_fake_vsix(pkg, identity, "linux-x64")
            with self.assertRaises(ValueError):
                vsix.verify_package(pkg, "darwin-arm64", identity)
            with self.assertRaises(ValueError):
                vsix.verify_package(pkg, "linux-x64", {**identity, "version": "9.9.9"})


if __name__ == "__main__":
    unittest.main()
