#!/usr/bin/env python3
"""Comprehensive unit tests for FerroUI's Shipped-Code Change-Proof Gate."""

from __future__ import annotations

import json
import pathlib
import subprocess
import sys
import tempfile
import unittest

TOOLS_DIR = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(TOOLS_DIR))
import check_change_proof_gate as gate  # noqa: E402


def _git(cwd: pathlib.Path, *args: str) -> None:
    subprocess.run(
        ["git", *args],
        cwd=str(cwd),
        check=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )


def _write(path: pathlib.Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


def _commit_all(repo: pathlib.Path, msg: str) -> str:
    _git(repo, "add", "-A")
    _git(repo, "commit", "-m", msg)
    return subprocess.run(
        ["git", "rev-parse", "HEAD"], cwd=str(repo), check=True, text=True, capture_output=True
    ).stdout.strip()


def _make_fixture_repo(tmp: pathlib.Path) -> tuple[pathlib.Path, str]:
    repo = tmp / "ferroui-fixture"
    repo.mkdir()
    _git(repo, "init", "-b", "main")
    _git(repo, "config", "user.name", "Test")
    _git(repo, "config", "user.email", "test@example.com")

    _write(
        repo / "Cargo.toml",
        '[workspace]\nmembers = ["src/FerroUI.Alpha", "components/Demo/src/Demo.Core", "samples/DemoApp"]\n',
    )
    _write(repo / "src" / "FerroUI.Alpha" / "Cargo.toml", '[package]\nname = "ferroui-alpha"\nversion = "0.1.0"\n')
    _write(repo / "src" / "FerroUI.Alpha" / "lib.rs", "pub const MAX_ITEMS: usize = 64;\n")
    _write(repo / "components" / "Demo" / "src" / "Demo.Core" / "Cargo.toml", '[package]\nname = "demo-core"\nversion = "0.1.0"\n')
    _write(repo / "components" / "Demo" / "src" / "Demo.Core" / "lib.rs", "pub const BUDGET: usize = 35;\n")
    _write(repo / "samples" / "DemoApp" / "Cargo.toml", '[package]\nname = "demo-app"\nversion = "0.1.0"\npublish = false\n')
    _write(repo / "samples" / "DemoApp" / "main.rs", "fn main() {}\n")
    _write(repo / "docs" / "guide.md", "# Guide\n")

    _write(
        repo / "formal" / "FerroLean" / "AlphaProofs.lean",
        "namespace FerroLean.Alpha\ntheorem alpha_max_pos : 0 < 64 := by decide\nend FerroLean.Alpha\n",
    )
    _write(
        repo / "formal" / "FerroLean" / "DemoProofs.lean",
        "namespace FerroLean.Demo\ntheorem demo_budget_pos : 0 < 35 := by decide\nend FerroLean.Demo\n",
    )
    _write(
        repo / "formal" / "FerroLean" / "Catalogs" / "CodebaseCatalog.lean",
        'def units := ["src/FerroUI.Alpha", "components/Demo/src/Demo.Core"]\n',
    )
    _write(
        repo / "formal" / "codebase_manifest.json",
        json.dumps(
            {
                "unitCount": 2,
                "units": [
                    {
                        "path": "src/FerroUI.Alpha",
                        "domain": "coreFramework",
                        "fileCount": 1,
                        "primaryLaw": "FerroLean.Alpha.alpha_max_pos",
                    },
                    {
                        "path": "components/Demo/src/Demo.Core",
                        "domain": "controlsAndThemes",
                        "fileCount": 1,
                        "primaryLaw": "FerroLean.Demo.demo_budget_pos",
                    },
                ],
            },
            indent=2,
        ),
    )
    _write(
        repo / "formal" / "laws-manifest.json",
        json.dumps(
            {
                "laws": [
                    {
                        "theorem": "FerroLean.Alpha.alpha_max_pos",
                        "sourceFile": "src/FerroUI.Alpha/lib.rs",
                    },
                    {
                        "theorem": "FerroLean.Demo.demo_budget_pos",
                        "sourceFile": "components/Demo/src/Demo.Core/lib.rs",
                    },
                ]
            },
            indent=2,
        ),
    )
    _write(
        repo / "formal" / "contracts.json",
        json.dumps(
            {
                "contracts": [
                    {
                        "id": "alpha.max_items",
                        "file": "src/FerroUI.Alpha/lib.rs",
                        "pattern": "MAX_ITEMS: usize = (64);",
                        "expected": "64",
                    }
                ]
            },
            indent=2,
        ),
    )
    _write(
        repo / "formal" / "proof_attestations.json",
        json.dumps({"schemaVersion": 1, "attestations": []}, indent=2),
    )
    base = _commit_all(repo, "initial")
    return repo, base


class FerroUiChangeProofGateTests(unittest.TestCase):
    def test_1_non_shipped_docs_samples_and_tests_only_pass(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            repo, base = _make_fixture_repo(pathlib.Path(td))
            _write(repo / "docs" / "guide.md", "# Updated Guide\n")
            _write(repo / "samples" / "DemoApp" / "main.rs", "fn main() { println!(\"hi\"); }\n")
            _write(repo / "src" / "FerroUI.Alpha" / "alpha_tests.rs", "#[test] fn t() {}\n")
            _write(repo / "src" / "FerroUI.Alpha" / "lean_formal_tests.rs", "// oracle test\n")
            _commit_all(repo, "non-shipped changes only")
            code, report = gate.check_gate(repo, base_ref=base, head_ref="HEAD")
            self.assertEqual(code, 0, report)
            self.assertEqual(report["diffGate"]["shippedFilesAffected"], 0)

    def test_2_shipped_crate_change_without_formal_update_fails(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            repo, base = _make_fixture_repo(pathlib.Path(td))
            _write(repo / "src" / "FerroUI.Alpha" / "lib.rs", "pub const MAX_ITEMS: usize = 128;\n")
            _commit_all(repo, "shipped crate edit without proof")
            code, report = gate.check_gate(repo, base_ref=base, head_ref="HEAD")
            self.assertEqual(code, 1, report)
            self.assertTrue(any("src/FerroUI.Alpha" in f for f in report["failures"]), report)

    def test_3_comment_only_lean_edit_fails_antigaming(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            repo, base = _make_fixture_repo(pathlib.Path(td))
            _write(repo / "src" / "FerroUI.Alpha" / "lib.rs", "pub const MAX_ITEMS: usize = 128;\n")
            _write(
                repo / "formal" / "FerroLean" / "AlphaProofs.lean",
                "-- dummy comment\n/- block comment -/\nnamespace FerroLean.Alpha\ntheorem alpha_max_pos : 0 < 64 := by decide\nend FerroLean.Alpha\n",
            )
            _commit_all(repo, "comment-only lean edit")
            code, report = gate.check_gate(repo, base_ref=base, head_ref="HEAD")
            self.assertEqual(code, 1, report)

    def test_4_unrelated_lean_module_edit_fails_antigaming(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            repo, base = _make_fixture_repo(pathlib.Path(td))
            _write(repo / "src" / "FerroUI.Alpha" / "lib.rs", "pub const MAX_ITEMS: usize = 128;\n")
            _write(
                repo / "formal" / "FerroLean" / "DemoProofs.lean",
                "namespace FerroLean.Demo\ntheorem demo_budget_pos : 0 < 35 := by decide\ntheorem demo_extra : 2 + 2 = 4 := rfl\nend FerroLean.Demo\n",
            )
            _commit_all(repo, "unrelated module edit")
            code, report = gate.check_gate(repo, base_ref=base, head_ref="HEAD")
            self.assertEqual(code, 1, report)
            self.assertTrue(any("src/FerroUI.Alpha" in f for f in report["failures"]), report)

    def test_5_matching_substantive_lean_edit_passes(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            repo, base = _make_fixture_repo(pathlib.Path(td))
            _write(repo / "components" / "Demo" / "src" / "Demo.Core" / "lib.rs", "pub const BUDGET: usize = 40;\n")
            _write(
                repo / "formal" / "FerroLean" / "DemoProofs.lean",
                "namespace FerroLean.Demo\ntheorem demo_budget_pos : 0 < 40 := by decide\nend FerroLean.Demo\n",
            )
            _commit_all(repo, "matching component proof update")
            code, report = gate.check_gate(repo, base_ref=base, head_ref="HEAD")
            self.assertEqual(code, 0, report)
            self.assertIn("lean_proof(", report["diffGate"]["unitVerdicts"]["components/Demo/src/Demo.Core"])

    def test_6_matching_contract_update_passes(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            repo, base = _make_fixture_repo(pathlib.Path(td))
            _write(repo / "components" / "Demo" / "src" / "Demo.Core" / "lib.rs", "pub const BUDGET: usize = 42;\n")
            contracts = json.loads((repo / "formal" / "contracts.json").read_text())
            contracts["contracts"].append(
                {
                    "id": "demo.budget",
                    "file": "components/Demo/src/Demo.Core/lib.rs",
                    "pattern": "BUDGET: usize = (42);",
                    "expected": "42",
                }
            )
            _write(repo / "formal" / "contracts.json", json.dumps(contracts, indent=2))
            _commit_all(repo, "matching contract update")
            code, report = gate.check_gate(repo, base_ref=base, head_ref="HEAD")
            self.assertEqual(code, 0, report)
            self.assertIn("contract(", report["diffGate"]["unitVerdicts"]["components/Demo/src/Demo.Core"])

    def test_7_valid_refactor_attestation_passes_and_replay_fails(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            repo, base = _make_fixture_repo(pathlib.Path(td))
            _write(repo / "src" / "FerroUI.Alpha" / "lib.rs", "// formatted\npub const MAX_ITEMS: usize = 64;\n")
            _write(
                repo / "formal" / "proof_attestations.json",
                json.dumps(
                    {
                        "schemaVersion": 1,
                        "attestations": [
                            {
                                "unit": "src/FerroUI.Alpha",
                                "files": ["src/FerroUI.Alpha/lib.rs"],
                                "laws": ["FerroLean.Alpha.alpha_max_pos"],
                                "reason": "Pure rustfmt formatting cleanup; alpha_max_pos holds unchanged.",
                            }
                        ],
                    },
                    indent=2,
                ),
            )
            c1 = _commit_all(repo, "refactor with attestation")
            code1, report1 = gate.check_gate(repo, base_ref=base, head_ref=c1)
            self.assertEqual(code1, 0, report1)
            self.assertEqual(report1["diffGate"]["unitVerdicts"]["src/FerroUI.Alpha"], "refactor_attestation")

            # Subsequent edit to same file without updating attestation MUST fail
            _write(repo / "src" / "FerroUI.Alpha" / "lib.rs", "pub const MAX_ITEMS: usize = 9999;\n")
            c2 = _commit_all(repo, "subsequent unproved edit")
            code2, report2 = gate.check_gate(repo, base_ref=c1, head_ref=c2)
            self.assertEqual(code2, 1, report2)

    def test_8_invalid_attestation_unaudited_or_cross_crate_fails(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            repo, base = _make_fixture_repo(pathlib.Path(td))
            _write(repo / "src" / "FerroUI.Alpha" / "lib.rs", "pub const MAX_ITEMS: usize = 65;\n")
            _write(
                repo / "formal" / "proof_attestations.json",
                json.dumps(
                    {
                        "schemaVersion": 1,
                        "attestations": [
                            {
                                "unit": "src/FerroUI.Alpha",
                                "files": ["src/FerroUI.Alpha/lib.rs"],
                                "laws": ["FerroLean.Demo.demo_budget_pos"],
                                "reason": "Citing theorem from a different crate must fail.",
                            }
                        ],
                    },
                    indent=2,
                ),
            )
            _commit_all(repo, "cross-crate attestation")
            code, report = gate.check_gate(repo, base_ref=base, head_ref="HEAD")
            self.assertEqual(code, 1, report)
            self.assertTrue(any("not linked to unit" in f for f in report["failures"]), report)

    def test_9_new_shipped_crate_uncataloged_fails(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            repo, base = _make_fixture_repo(pathlib.Path(td))
            _write(
                repo / "Cargo.toml",
                '[workspace]\nmembers = ["src/FerroUI.Alpha", "src/FerroUI.Gamma", "components/Demo/src/Demo.Core", "samples/DemoApp"]\n',
            )
            _write(repo / "src" / "FerroUI.Gamma" / "Cargo.toml", '[package]\nname = "ferroui-gamma"\nversion = "0.1.0"\n')
            _write(repo / "src" / "FerroUI.Gamma" / "lib.rs", "pub fn hello() -> usize { 1 }\n")
            _commit_all(repo, "add brand new publishable crate without proofs")
            code, report = gate.check_gate(repo, base_ref=base, head_ref="HEAD")
            self.assertEqual(code, 1, report)
            self.assertTrue(any("FerroUI.Gamma" in f for f in report["failures"]), report)

    def test_10_stale_source_pointer_after_rename_fails(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            repo, base = _make_fixture_repo(pathlib.Path(td))
            (repo / "components" / "Demo" / "src" / "Demo.Core" / "lib.rs").rename(
                repo / "components" / "Demo" / "src" / "Demo.Core" / "core.rs"
            )
            _commit_all(repo, "rename source file without updating laws-manifest")
            code, report = gate.check_gate(repo, base_ref=base, head_ref="HEAD")
            self.assertEqual(code, 1, report)
            self.assertTrue(any("Stale sourceFile pointers" in f for f in report["failures"]), report)

    def test_11_proxy_cross_crate_primary_law_fails(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            repo, base = _make_fixture_repo(pathlib.Path(td))
            mpath = repo / "formal" / "codebase_manifest.json"
            manifest = json.loads(mpath.read_text())
            manifest["units"][1]["primaryLaw"] = "FerroLean.Alpha.alpha_max_pos"
            _write(mpath, json.dumps(manifest, indent=2))
            _commit_all(repo, "borrow proxy primaryLaw from another crate")
            code, report = gate.check_gate(repo, base_ref=base, head_ref="HEAD")
            self.assertEqual(code, 1, report)
            self.assertTrue(any("proxy/cross-crate primaryLaw" in f for f in report["failures"]), report)

    def test_12_block_comment_addition_inside_existing_comment_fails(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            repo, _ = _make_fixture_repo(pathlib.Path(td))
            _write(
                repo / "formal" / "FerroLean" / "AlphaProofs.lean",
                "/- Existing\n   block comment\n-/\nnamespace FerroLean.Alpha\ntheorem alpha_max_pos : 0 < 64 := by decide\nend FerroLean.Alpha\n",
            )
            base2 = _commit_all(repo, "add existing block comment")
            _write(repo / "src" / "FerroUI.Alpha" / "lib.rs", "pub const MAX_ITEMS: usize = 256;\n")
            _write(
                repo / "formal" / "FerroLean" / "AlphaProofs.lean",
                "/- Existing\n   fake code line inside comment: theorem sneaky : True := trivial\n   block comment\n-/\nnamespace FerroLean.Alpha\ntheorem alpha_max_pos : 0 < 64 := by decide\nend FerroLean.Alpha\n",
            )
            _commit_all(repo, "edit inside existing block comment")
            code, report = gate.check_gate(repo, base_ref=base2, head_ref="HEAD")
            self.assertEqual(code, 1, report)
            self.assertTrue(any("src/FerroUI.Alpha" in f for f in report["failures"]), report)

    def test_13_cosmetic_contract_note_edit_fails_antigaming(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            repo, base = _make_fixture_repo(pathlib.Path(td))
            _write(repo / "src" / "FerroUI.Alpha" / "lib.rs", "pub const MAX_ITEMS: usize = 128;\n")
            cpath = repo / "formal" / "contracts.json"
            contracts = json.loads(cpath.read_text())
            contracts["contracts"][0]["note"] = "cosmetic note edit only"
            _write(cpath, json.dumps(contracts, indent=2))
            _commit_all(repo, "cosmetic note edit on contract")
            code, report = gate.check_gate(repo, base_ref=base, head_ref="HEAD")
            self.assertEqual(code, 1, report)
            self.assertTrue(any("src/FerroUI.Alpha" in f for f in report["failures"]), report)

    def test_14_cargo_declared_test_target_is_not_shipped_but_bin_target_is(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            repo, base = _make_fixture_repo(pathlib.Path(td))
            crate = repo / "src" / "FerroUI.Alpha"
            _write(
                crate / "Cargo.toml",
                '[package]\nname = "ferroui-alpha"\nversion = "0.1.0"\n\n'
                '[[test]]\nname = "scenarios"\npath = "scenario_runs/main.rs"\nharness = false\n\n'
                '[[bin]]\nname = "alpha-tool"\npath = "tool/main.rs"\n',
            )
            base2 = _commit_all(repo, "declare a test and a bin target")
            # The test binary is not shipped: changing it needs no proof.
            _write(crate / "scenario_runs" / "main.rs", "fn main() { assert_eq!(1, 1); }\n")
            _commit_all(repo, "test binary only")
            code, report = gate.check_gate(repo, base_ref=base2, head_ref="HEAD")
            self.assertEqual(code, 0, report)
            self.assertEqual(report["diffGate"]["shippedFilesAffected"], 0, report)
            self.assertTrue(gate.is_test_or_non_prod_file("src/FerroUI.Alpha/scenario_runs/main.rs", repo))
            # A declared binary ships: changing it still needs a proof of the crate.
            _write(crate / "tool" / "main.rs", "fn main() { println!(\"tool\"); }\n")
            _commit_all(repo, "shipped bin change without proof")
            code, report = gate.check_gate(repo, base_ref=base2, head_ref="HEAD")
            self.assertEqual(code, 1, report)
            self.assertFalse(gate.is_test_or_non_prod_file("src/FerroUI.Alpha/tool/main.rs", repo))

    def test_15_vendored_external_source_file_is_not_a_crate_but_publishable_subcrate_is(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            repo, base = _make_fixture_repo(pathlib.Path(td))
            # A direct file inside a vendored third-party crate's `src/` (not a workspace crate
            # nested at `external/<repo>/src/<Crate>/Cargo.toml`) is not misclassified as a crate.
            _write(repo / "external" / "third-party-bindings" / "src" / "shim.cpp", "extern \"C\" void f() {}\n")
            _commit_all(repo, "vendored external C++ shim")
            code, report = gate.check_gate(repo, base_ref=base, head_ref="HEAD")
            self.assertEqual(code, 0, report)
            self.assertEqual(report["diffGate"]["shippedFilesAffected"], 0, report)
            # A brand-new publishable crate nested at `external/<repo>/src/<Crate>/` IS gated.
            _write(
                repo / "external" / "NewExt" / "src" / "NewCrate" / "Cargo.toml",
                '[package]\nname = "new-crate"\nversion = "0.1.0"\n',
            )
            _write(repo / "external" / "NewExt" / "src" / "NewCrate" / "lib.rs", "pub fn f() -> u32 { 1 }\n")
            _commit_all(repo, "brand new publishable external crate without registration")
            code, report = gate.check_gate(repo, base_ref=base, head_ref="HEAD")
            self.assertEqual(code, 1, report)
            self.assertTrue(any("external/NewExt/src/NewCrate" in f for f in report["failures"]), report)


if __name__ == "__main__":
    unittest.main()
