# FerroUI Shipped-Code Formal Proof Gate

Every change that **adds, modifies, or refactors shipped FerroUI code** (all publishable crates.io workspace crates under `src/`, `components/*/src/*`, and `external/*/src/*`, plus `native/FerroUI.Native`) is machine-checked by **`formal/tools/check_change_proof_gate.py`** and enforced automatically on every PR and push to `main` via `.github/workflows/lean-formal-verification.yml`.

## What Counts as Shipped Code

- **Included (Gated)**:
  - Every Cargo workspace member whose `Cargo.toml` defines `[package]` without `publish = false` (matching `scripts/release/crates.py`), including all crates in `src/`, `components/FerroBoard/src/*`, `components/FerroRibbon/src/*`, and `external/XamlX/src/XamlX`.
  - All library crates under `src/` (excluding `publish = false` internal tools under `src/tools/`).
  - The native platform host library under `native/FerroUI.Native/`.
- **Excluded (Not Gated)**:
  - Documentation (`docs/`, `*.md`), CI scripts and composite actions (`scripts/`, `.github/`, including `scripts/ci/check_feature_coherence.py`, `scripts/ci/ferro_ci.py`, and `.github/actions/setup-ferro/`), samples (`samples/`, `components/*/samples/`), benchmarks (`benchmarks/`), and tests (`tests/`, `components/*/tests/`, `*_tests.rs`, `*_test.rs`, `lean_formal_tests.rs`).
  - Note: `publish = false` internal tools under `src/tools/` (such as `src/tools/cargo-ferro`) are excluded from the shipped-crate diff gate above, while still covered by 100% direct codebase and public API proof coverage (`check_codebase_coverage.py` and `api_coverage.py`).

## Three Enforced Gates

1. **100% Direct Shipped Crate Inventory Audit** (always runs):
   Every publishable crate and shipped native library must be registered in `formal/codebase_manifest.json` and `formal/FerroLean/Catalogs/CodebaseCatalog.lean`, linked to a **self-anchored** kernel-audited Lean 4 `primaryLaw` in `formal/build/laws-manifest.json` (`sourceFile` inside that exact crate — zero proxy/borrowed laws, `0 sorry`, `0` custom axioms), AND covered by ≥ 1 direct live source contract in `formal/contracts.json`.
2. **Zero-Stale Proof Pointer Audit** (always runs):
   Every `sourceFile` in `formal/build/laws-manifest.json`, `file` in `formal/contracts.json`, and `files` entry in `formal/proof_attestations.json` must exist on disk. Renaming or deleting a proven file without updating its proof anchor fails immediately.
3. **Added / Changed / Refactored Shipped-Code Diff Gate** (`--base-ref <ref>`):
   For every shipped crate modified in the diff, the PR must include **at least one crate-linked formal verification update**:
   - **Substantive Lean 4 proof update** (preferred for new features, bug fixes, or behavioral changes): add or update a theorem/proof in a `.lean` module under `formal/FerroLean/` that defines an audited law anchored to that crate (comment-only or unrelated-module edits are rejected).
   - **Live source contract update**: add or update a regex/value contract in `formal/contracts.json` anchored to a file in that crate (verified live by `check_contracts.py`).
   - **Audited refactor attestation** (for pure non-semantic refactors/renames/formatting): add a new/updated entry in `formal/proof_attestations.json` covering the refactored files and citing existing kernel-audited theorems for that exact crate.
4. **Naming & Organization Gate** (`formal/tools/check_naming_and_organization.py --require-laws-manifest`, tested by `test_naming_and_organization.py`):
   - **Layout & Barrels**: Root `formal/FerroLean.lean` imports only top-level category barrels (`Core`, `Catalogs`, `Api`, `Interconnected`, `Performance`, `Bindings`, `Components`, `External`, `Native`, `Src`, `Tools`, `Registry`); every `.lean` file is transitively reachable (0 orphans) with exact POSIX case parity; all catalogs reside under `Catalogs/`; all scripts in `formal/tools/` are lowercase `snake_case`.
   - **File Naming & Sharding**: Strict `PascalCase` directory/file segments; zero chronological or ad-hoc tags (`Phase*`, `P8`..`P99`, `Wave*`, `*Fixes`, `*Deep`, `*Chunks*`, `Batch*`, `CoverageP*`); contiguous 2-digit zero-padded sharding (`Part01`..`PartNN`, `NN >= 2`); line budgets (`<= 300L` proofs, `<= 350L` registry, `<= 600L` catalogs).
   - **Organization-as-Files**: Every codebase proof file anchors at most 1 crate/unit and lives inside that unit's deterministic `canonical_unit_dir(unit_path)`; every `Registry/<Domain>[PartNN].lean` file matches a canonical domain and defines `def laws : List LawEntry` inside `namespace FerroLean.Registry.<Module>` with domain-bucket purity.
   - **Proof, Namespace & Contract Names**: Every non-barrel module declares exact single `namespace FerroLean.<ModulePath>` matching its file path; every `theorem`/`lemma` is lowercase `snake_case` (`^[a-z][a-z0-9_]*$`) with zero phase/wave tags or 6-hex hash infixes; every contract ID in `formal/contracts.json` is dotted lowercase `snake_case` (`<area>.<unit>.<invariant>`).

## Adding a Brand-New Shipped Crate

1. Add Lean 4 proofs for its core invariants under the crate's canonical path in `formal/FerroLean/` (`<= 300` lines per proof file, exact module namespace, `snake_case` theorems) and register the theorems in `formal/FerroLean/Registry/<Domain>[PartNN].lean` (aggregated by `formal/FerroLean/Registry.lean`).
2. Add the crate to `formal/codebase_manifest.json` and `formal/FerroLean/Catalogs/CodebaseCatalog.lean` (maintaining strict alphabetical order).
3. Add live source contract(s) in `formal/contracts.json` and oracle vector(s) in `formal/Oracle.lean` + `formal/tools/verify.py`.
4. Run full verification locally:
   ```bash
   python3 formal/tools/verify.py --all --base-ref origin/main
   ```

## Pure Refactor Attestation Schema (`formal/proof_attestations.json`)

```json
{
  "schemaVersion": 1,
  "attestations": [
    {
      "unit": "src/FerroUI.Base",
      "files": ["src/FerroUI.Base/property_store/value_store.rs"],
      "laws": ["FerroLean.Src.FerroUIBase.PropertyStorePart01.fixed_reevaluate_preserves_local_under_animation"],
      "reason": "Internal helper extraction preserving exact effective value reevaluation semantics."
    }
  ]
}
```

Attestations are diff-scoped (an attestation from an earlier PR does not exempt future changes to the same file) and strictly checked against `formal/build/laws-manifest.json` and live paths on disk.
