"""Unit tests for scripts/capi/capi_changed_areas.py."""

import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import capi_changed_areas as cca  # noqa: E402


class CapiChangedAreasTests(unittest.TestCase):
    def test_cpp_only_pr_runs_only_cpp_jobs(self):
        out = cca.decide([
            "bindings/cpp/full/ferroui.hpp",
            "scripts/generate_cpp_bindings.py",
            "samples/CApi/cpp/binding_test/main.cpp",
            "scripts/test_generate_bindings.py",
        ])
        self.assertFalse(out["scope_all"])
        self.assertTrue(out["scope_cpp"])
        self.assertTrue(out["run_abi"])
        self.assertTrue(out["run_sample_linux"])
        self.assertFalse(out["run_sample_macos"])
        self.assertFalse(out["run_hosts"])
        self.assertFalse(out["run_hosts_browser"])
        self.assertFalse(out["run_headless_windows"])
        self.assertFalse(out["scope_go"])
        self.assertFalse(out["scope_zig"])

    def test_go_only_pr_runs_only_sample_linux(self):
        out = cca.decide([
            "bindings/go/full/api.go",
            "scripts/generate_go_bindings.py",
            "samples/CApi/go/binding_test/main.go",
        ])
        self.assertFalse(out["scope_all"])
        self.assertTrue(out["scope_go"])
        self.assertFalse(out["run_abi"])
        self.assertTrue(out["run_sample_linux"])
        self.assertFalse(out["run_sample_macos"])
        self.assertFalse(out["run_hosts"])

    def test_blood_only_pr_runs_only_sample_linux(self):
        out = cca.decide([
            "bindings/blood/full/handles.blood",
            "scripts/generate_blood_bindings.py",
            "scripts/capi/blood_abi_emit.py",
            "samples/CApi/blood/binding_test/main.blood",
            "workspace.blood",
        ])
        self.assertFalse(out["scope_all"])
        self.assertTrue(out["scope_blood"])
        self.assertFalse(out["run_abi"])
        self.assertTrue(out["run_sample_linux"])
        self.assertFalse(out["run_sample_macos"])
        self.assertFalse(out["run_hosts"])
        self.assertFalse(out["run_hosts_browser"])
        self.assertFalse(out["run_headless_windows"])

    def test_osprey_only_pr_runs_only_sample_macos(self):
        out = cca.decide([
            "bindings/osprey/full/abi.osp",
            "scripts/generate_osprey_bindings.py",
            "samples/CApi/osprey-bindings/hello/main.osp",
        ])
        self.assertFalse(out["scope_all"])
        self.assertTrue(out["scope_osprey"])
        self.assertFalse(out["run_abi"])
        self.assertFalse(out["run_sample_linux"])
        self.assertTrue(out["run_sample_macos"])
        self.assertFalse(out["run_hosts"])

    def test_docs_only_pr_runs_only_fast_gates(self):
        out = cca.decide(["docs/c-abi-guidelines.md", "bindings/README.md"])
        self.assertFalse(out["scope_all"])
        self.assertFalse(out["run_abi"])
        self.assertFalse(out["run_sample_linux"])
        self.assertFalse(out["run_sample_macos"])
        self.assertFalse(out["run_hosts"])
        self.assertFalse(out["run_hosts_browser"])
        self.assertFalse(out["run_headless_windows"])

    def test_core_capi_change_runs_everything(self):
        for path in (
            "src/FerroUI.CApi/src/lib.rs",
            "bindings/model/ferroui-api.json",
            "scripts/capi/c_model_v2.py",
            "samples/CApi/Makefile",
            ".github/workflows/capi.yml",
        ):
            out = cca.decide([path, "bindings/cpp/full/ferroui.hpp"])
            self.assertTrue(out["scope_all"], path)
            self.assertTrue(out["run_abi"], path)
            self.assertTrue(out["run_sample_linux"], path)
            self.assertTrue(out["run_sample_macos"], path)
            self.assertTrue(out["run_hosts"], path)
            self.assertTrue(out["run_hosts_browser"], path)
            self.assertTrue(out["run_headless_windows"], path)

    def test_non_pr_events_run_everything(self):
        for event in ("push", "schedule", "workflow_dispatch", "workflow_call"):
            out = cca.decide(["bindings/zig/full/ferroui.zig"], event=event)
            self.assertTrue(out["scope_all"], event)


if __name__ == "__main__":
    unittest.main()
