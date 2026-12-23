#!/usr/bin/env python3
"""Unit tests for scripts/release/nuget_packages.py and multi-version push_nuget_suite.py DAG logic."""

from __future__ import annotations

import json
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent.parent
sys.path.insert(0, str(REPO_ROOT / "scripts"))
sys.path.insert(0, str(REPO_ROOT / "scripts" / "release"))

import nuget_packages as npkg  # noqa: E402
import push_nuget_suite as push  # noqa: E402


class NuGetPackagesReleaseTests(unittest.TestCase):
    def test_check_all_passes(self) -> None:
        self.assertEqual(npkg.check_all(), [])

    def test_catalog_contains_all_managed_native_and_slim_packages(self) -> None:
        matrix = npkg.load_matrix()
        groups = npkg.catalog_packages(matrix)
        all_ids = [pkg["id"] for _, members in groups for pkg in members]
        self.assertEqual(len(all_ids), len(set(all_ids)), "Duplicate NuGet package IDs in README catalog")
        self.assertGreaterEqual(len(all_ids), 90)
        for required in (
            "FerroUI.Avalonia",
            "FerroUI.Avalonia.Desktop",
            "FerroUI.Avalonia.Backends",
            "FerroUI.Avalonia.Crates",
            "FerroUI.SkiaSharp",
            "FerroUI.Avalonia.Native",
            "FerroUI.Avalonia.Native.Runtime",
            "FerroUI.Avalonia.Native.linux-x64",
            "FerroUI.Avalonia.Native.android-arm",
            "FerroUI.Avalonia.Native.Vello.android-arm",
            "FerroUI.Avalonia.Native.browser-wasm",
            "FerroUI.Avalonia.Native.Headless",
            "FerroUI.Avalonia.Native.Headless.linux-x64",
            "FerroUI.SkiaSharp.Native",
            "FerroUI.SkiaSharp.Native.android-arm",
            "FerroUI.SkiaSharp.Native.osx-arm64",
        ):
            self.assertIn(required, all_ids)

    def test_render_table_has_shields_badges_for_every_package(self) -> None:
        matrix = npkg.load_matrix()
        table = npkg.render_table(matrix)
        self.assertIn("| Package | Description | Version | Downloads | Documentation |", table)
        self.assertIn("https://img.shields.io/nuget/vpre/FerroUI.Avalonia.svg", table)
        self.assertIn("https://img.shields.io/nuget/dt/FerroUI.SkiaSharp.svg", table)
        self.assertIn("https://ferroui.com/docs/next/dotnet/skiasharp-shim/", table)

    def test_set_versions_roundtrip_on_isolated_copies(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tdir = Path(tmp)
            orig_matrix = npkg.MATRIX_PATH
            orig_av = npkg.AVALONIA_PROPS
            orig_sk = npkg.SKIA_PROPS
            try:
                npkg.MATRIX_PATH = tdir / "native-platforms.json"
                npkg.AVALONIA_PROPS = tdir / "avalonia.Directory.Build.props"
                npkg.SKIA_PROPS = tdir / "skia.Directory.Build.props"
                shutil.copy2(orig_matrix, npkg.MATRIX_PATH)
                shutil.copy2(orig_av, npkg.AVALONIA_PROPS)
                shutil.copy2(orig_sk, npkg.SKIA_PROPS)

                npkg.set_versions(None, None, None, "ferroui.9")
                m = npkg.load_matrix()
                self.assertEqual(m["avalonia_package_version"], "12.2.1-ferroui.9")
                self.assertEqual(m["skia_package_version"], "3.119.4-ferroui.9")
                self.assertEqual(m["skia_v4_package_version"], "4.159.0-ferroui.9")
                self.assertEqual(npkg.check_all(), [])
            finally:
                npkg.MATRIX_PATH = orig_matrix
                npkg.AVALONIA_PROPS = orig_av
                npkg.SKIA_PROPS = orig_sk

    def test_push_order_tracks_id_and_version_for_dual_skiasharp(self) -> None:
        manifest = {
            "packages": [
                {"id": "FerroUI.SkiaSharp.Native", "version": "3.119.4-ferroui.1", "file": "native.nupkg", "dependencies": {}},
                {
                    "id": "FerroUI.SkiaSharp",
                    "version": "3.119.4-ferroui.1",
                    "file": "skia-v3.nupkg",
                    "dependencies": {"net11.0": [{"id": "FerroUI.SkiaSharp.Native", "version": "3.119.4-ferroui.1"}]},
                },
                {
                    "id": "FerroUI.SkiaSharp",
                    "version": "4.159.0-ferroui.1",
                    "file": "skia-v4.nupkg",
                    "dependencies": {"net11.0": [{"id": "FerroUI.SkiaSharp.Native", "version": "3.119.4-ferroui.1"}]},
                },
                {
                    "id": "FerroUI.Avalonia.Desktop",
                    "version": "12.2.1-ferroui.1",
                    "file": "desktop.nupkg",
                    "dependencies": {"net11.0": [{"id": "FerroUI.SkiaSharp", "version": "3.119.4-ferroui.1"}]},
                },
            ],
            "push_order": ["native.nupkg", "skia-v3.nupkg", "skia-v4.nupkg", "desktop.nupkg"],
        }
        ordered = push.verify_push_order(manifest)
        self.assertEqual([p["file"] for p in ordered], ["native.nupkg", "skia-v3.nupkg", "skia-v4.nupkg", "desktop.nupkg"])

        # Reversing skia-v3 after desktop MUST fail even if skia-v4 came first!
        bad_manifest = dict(manifest, push_order=["native.nupkg", "skia-v4.nupkg", "desktop.nupkg", "skia-v3.nupkg"])
        with self.assertRaises(RuntimeError):
            push.verify_push_order(bad_manifest)


if __name__ == "__main__":
    unittest.main()
