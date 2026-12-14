"""Unit tests for scripts/ci/check_feature_coherence.py."""

import importlib.util
from pathlib import Path
import unittest

SPEC = importlib.util.spec_from_file_location(
    "check_feature_coherence",
    Path(__file__).with_name("check_feature_coherence.py"),
)
coherence = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(coherence)


class FeatureCoherenceTests(unittest.TestCase):
    def test_parse_tree_features_strips_paths_proc_macro_and_dedup_markers(self):
        sample = "\n".join([
            "ferroui-base v0.7.0 (/repo/src/FerroUI.Base) || markup-functions",
            "ferroui-base v0.7.0 (C:\\repo\\src\\FerroUI.Base) || markup-functions (*)",
            "ferroui-base v0.7.0 (/repo/src/FerroUI.Base) || markup-functions \x1b[33m\x1b[2m(*)\x1b[39m\x1b[22m",
            "displaydoc v0.2.7 (proc-macro) || default,std",
            "bitflags v2.13.2 || std (*)",
            "not-a-feature-line",
        ])
        parsed = coherence.parse_tree_features(sample)
        self.assertEqual(
            parsed,
            {
                "ferroui-base v0.7.0": {"markup-functions"},
                "displaydoc v0.2.7": {"default,std"},
                "bitflags v2.13.2": {"std"},
            },
        )

    def test_target_normal_coherence_detects_leaf_feature_split(self):
        subgraph = {"bitflags v2.13.2", "ferroui-base v0.7.0"}
        trees = {
            "app": {"bitflags v2.13.2": {""}, "ferroui-base v0.7.0": {"markup-functions"}},
            "desktop": {"bitflags v2.13.2": {"std"}, "ferroui-base v0.7.0": {"markup-functions"}},
        }
        problems = coherence.check_target_normal_coherence(subgraph, trees)
        self.assertEqual(len(problems), 1)
        self.assertIn("bitflags v2.13.2", problems[0])

    def test_host_preservation_allows_additional_target_instance_but_catches_invalidation(self):
        subgraph = {"syn v3.0.6", "proc-macro2 v1.0.107"}
        # Desktop adds a separate target-side proc-macro2 instance while preserving host instance.
        clean_trees = {
            "app": {
                "syn v3.0.6": {"default,full,visit-mut"},
                "proc-macro2 v1.0.107": {"default,proc-macro,span-locations"},
            },
            "desktop": {
                "syn v3.0.6": {"default,full,visit-mut", "default,full"},
                "proc-macro2 v1.0.107": {"default,proc-macro", "default,proc-macro,span-locations"},
            },
        }
        self.assertEqual(coherence.check_host_preservation(subgraph, "app", clean_trees), [])

        # Desktop widens host syn v3, invalidating app's host artifact.
        split_trees = {
            "app": {"syn v3.0.6": {"default,fold,visit"}},
            "desktop": {"syn v3.0.6": {"default,fold,full,visit,visit-mut", "default,full"}},
        }
        problems = coherence.check_host_preservation(subgraph, "app", split_trees)
        self.assertEqual(len(problems), 1)
        self.assertIn("syn v3.0.6", problems[0])

    def test_single_root_unit_detects_host_vs_target_base_split(self):
        trees = {
            "app": {
                "ferroui-base v0.7.0": {"full-reflection,full-themes,type-tables", "markup-functions"},
            },
        }
        problems = coherence.check_single_root_unit("ferroui-base", trees)
        self.assertEqual(len(problems), 1)
        self.assertIn("duplicate feature sets for ferroui-base v0.7.0", problems[0])

        unified = {"app": {"ferroui-base v0.7.0": {"markup-functions"}}}
        self.assertEqual(coherence.check_single_root_unit("ferroui-base", unified), [])

    def test_wasm_neutrality_rejects_leaked_native_features(self):
        clean = {"bitflags v2.13.2": {""}, "percent-encoding v2.3.2": {"alloc,std"}}
        self.assertEqual(coherence.check_wasm_neutrality(clean), [])

        leaked = {"bitflags v2.13.2": {"std"}, "percent-encoding v2.3.2": {"alloc,default,std"}}
        problems = coherence.check_wasm_neutrality(leaked)
        self.assertEqual(len(problems), 2)
        self.assertIn("bitflags", problems[0])
        self.assertIn("percent-encoding", problems[1])

    def test_parse_group_arg_validates_syntax(self):
        self.assertEqual(coherence.parse_group_arg("app=a,b"), ("app", ["a", "b"]))
        with self.assertRaises(coherence.argparse.ArgumentTypeError):
            coherence.parse_group_arg("missing-equals")
        with self.assertRaises(coherence.argparse.ArgumentTypeError):
            coherence.parse_group_arg("empty=")


if __name__ == "__main__":
    unittest.main()
