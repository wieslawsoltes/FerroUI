#!/usr/bin/env python3
"""The judgements of dotnet_size_gate.py: python3 scripts/test_dotnet_size_gate.py"""

import json
import sys
import tempfile
import unittest

from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import dotnet_size_gate as gate  # noqa: E402

FULL = {"ferroui-base": {"full-reflection", "full-themes", "type-tables", "language-binding", "compiled-documents", "named-members"},
        "ferroui-capi": {"markup"}}


class SizeGate(unittest.TestCase):
    def test_a_linked_library_names_no_class(self):
        self.assertEqual(gate.judge_features("linked-macos", {"ferroui-base": {"language-binding", "compiled-documents"}}), [])
        self.assertIn("keeps every class", gate.judge_features("linked-macos", FULL)[0])

    def test_a_declaration_keeps_what_its_documents_ask_for(self):
        base = FULL["ferroui-base"]
        self.assertIn("typed-path-metadata", gate.judge_features("all-macos", FULL | {"ferroui-base": base | {"typed-path-metadata"}})[0])
        for wrong in (base - {"compiled-documents"}, base - {"named-members"}):
            self.assertIn("own-markup", gate.judge_features("all-macos", FULL | {"ferroui-base": wrong})[0])
        self.assertIn("own-markup", gate.judge_features("linked-macos", {"ferroui-base": {"compiled-documents", "named-members"}})[0])

    def test_a_loaded_library_finds_every_class(self):
        self.assertEqual(gate.judge_features("all-macos", FULL | {"ferroui-vello": set()}), [])
        self.assertTrue(gate.judge_features("all-macos", {"ferroui-base": {"type-tables"}}))

    def test_the_standard_flavor_has_one_renderer_and_two_themes(self):
        self.assertEqual(gate.judge_features("standard-linux", FULL | {"ferroui-themes-simple": set()}), [])
        self.assertIn("ferroui-vello", gate.judge_features("standard-linux", FULL | {"ferroui-vello": set()})[0])

    def test_the_compact_sets_have_the_classes_of_net(self):
        of_net = {"ferroui-base": {"language-binding", "compiled-documents"}}
        self.assertEqual(gate.judge_features("compact-macos", of_net | {"ferroui-themes-simple": set()}), [])
        self.assertIn("ferroui-quartz", gate.judge_features("compact-macos", of_net | {"ferroui-quartz": set()})[0])
        self.assertIn("keeps every class", gate.judge_features("compact-macos", FULL)[0])

    def test_a_loaded_library_loads_documents_of_ferroui_alone(self):
        without = gate.judge_features("standard-linux", {"ferroui-base": FULL["ferroui-base"] - {"named-members"}})
        self.assertIn("without own-markup", without[0])

    def test_what_ships_does_not_unwind(self):
        profiles = {"release": {"panic": "abort", "lto": "thin"}, "dist": {"inherits": "release", "lto": "fat"},
                    "dist-unwind": {"inherits": "dist", "panic": "unwind"}, "fast": {"inherits": "release", "lto": False}}
        rows = [{"rid": "a", "os": "linux", "profile": "dist"}, {"rid": "b", "os": "macos", "profile": "dist-unwind"},
                {"rid": "c", "os": "browser", "profile": "dist-unwind"}, {"rid": "d", "os": "ios", "profile": "fast"}, {"rid": "e", "os": "ios", "profile": "dev"}]
        self.assertEqual([fault.split(":")[0] for fault in gate.judge_profiles(rows, profiles)], ["b", "d", "e", "e"])

    def test_a_size_may_change_a_little(self):
        self.assertEqual(gate.judge_size("x", 1004, 1000), "")
        self.assertEqual(gate.judge_size("x", 990, 1000), "")
        self.assertIn("grew", gate.judge_size("x", 1006, 1000))
        self.assertIn("--write", gate.judge_size("x", 970, 1000))

    def test_the_libraries_of_a_stage(self):
        with tempfile.TemporaryDirectory() as folder:
            builder = (gate.ROOT / "scripts" / "native_build.py").read_text(encoding="utf-8")
            self.assertIn(f'stage_dir / "{gate.MANIFEST}"', builder)
            self.assertIn('out_stage / crate_key / effective_flavor / plat["rid"]', builder)
            place = Path(folder) / "dotnet" / "full" / "osx-arm64"
            place.mkdir(parents=True)
            files = [{"role": "shared", "size_bytes": 7}, {"role": "static", "size_bytes": 9}]
            (place / gate.MANIFEST).write_text(json.dumps({"rid": "osx-arm64", "flavor": "full", "files": files}), encoding="utf-8")
            self.assertEqual(gate.libraries(Path(folder)), {"osx-arm64": {"full": 7}})


if __name__ == "__main__":
    unittest.main()
