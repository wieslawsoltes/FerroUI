# FerroLean: Lean 4 Formal Verification Suite for FerroUI

Machine-checked **Lean 4 (`v4.14.0`)** formal verification suite connected directly to FerroUI's Rust, C-ABI, shader, browser TypeScript, and cross-language bindings codebase via live source-contract drift detection, kernel axiom auditing, coverage & shipped-code proof gates, and executable Lean-to-Rust differential testing.

## Quickstart

Requires [Lean 4 / elan](https://github.com/leanprover/elan) (auto-selects `leanprover/lean4:v4.14.0` from `formal/lean-toolchain`) and Python 3.

```bash
# Run full formal verification pipeline (build, axiom audit, contracts, coverage, change-proof gate, oracle tests)
python3 formal/tools/verify.py --all --base-ref origin/main

# Run Rust differential tests against the live Lean 4 oracle
FERROUI_REQUIRE_LEAN_ORACLE=1 cargo test -p ferroui-base --lib lean_formal_tests
FERROUI_REQUIRE_LEAN_ORACLE=1 cargo test -p ferroui-view --lib lean_formal_tests

# Clean local Lean and generated report build artifacts
python3 formal/tools/verify.py --clean
```

Generated reports (`laws-manifest.json`, `LAWS.md`, `proof-coverage.json`, `PROOF_COVERAGE.md`, `api-coverage.json`, `API_COVERAGE.md`) are written into the gitignored `formal/build/` directory on every run.

## Architecture & Verification Loop

1. **Kernel-Checked Lean 4 Proofs (`formal/FerroLean/`)**: Pure `lean4:v4.14.0` core + stdlib (zero external Mathlib dependencies), compiled with `lake build --wfail`.
2. **Kernel Axiom Auditor (`formal/Audit.lean`)**: Runs via `lake env lean --run Audit.lean write`, rejecting `sorryAx`, `Lean.trustCompiler`, custom axioms, duplicate registrations, and non-theorems across every registered law and every theorem in `FerroLean.*`.
3. **Live Source Contracts (`formal/contracts.json`, `formal/tools/check_contracts.py`)**: Verifies comment-stripped and `#[cfg(test)]`-stripped executable Rust, WGSL/HLSL/Metal, C-ABI, and TS/Java code tokens against audited Lean theorems.
4. **100% Coverage & Hygiene Gates (`formal/tools/`)**:
   - `check_shader_coverage.py` — 100% standalone & inline shader coverage (`shader_manifest.json` & `Catalogs/ShaderCatalog.lean`).
   - `check_text_stack_coverage.py` — 100% text-stack unit coverage across all 19 implementations (`text_stack_manifest.json` & `Catalogs/TextStackCatalog.lean`).
   - `check_codebase_coverage.py` — 100% crate coverage with self-anchored laws and strict file counts (`codebase_manifest.json` & `CodebaseCatalog.lean`).
   - `proof_coverage.py` — 100% shipped submodule/file/symbol proof coverage and `<= 300`-line aligned module hygiene.
   - `api_coverage.py` — 100% public API coverage across `bindings/model/ferroui-api.json`, `src/FerroUI.CApi/include/ferroui.h` (`ferro_*` cross-file parity), all 8 cross-language bindings, all workspace Rust crates, and auxiliary APIs.
   - `check_change_proof_gate.py` (+ `test_change_proof_gate.py`) — shipped-code diff gate enforcing proof/contract/attestation updates on every PR (see [PROOF_GATE.md](PROOF_GATE.md)).
   - `check_ast_constants.py` — deterministic AST/header/TS/Rust constant & binding-safety parity gate across `ferroui.h`, `ferroui.hpp`, `FerroUI.cs`, browser TypeScript, and Rust against `Oracle.lean`.
5. **Executable Cross-Language Lean Oracle (`formal/Oracle.lean`)**: Runs via `lake env lean --run Oracle.lean` for `verify.py --oracle-test`, live C/C++20 (`ferroui.h` + `ferroui.hpp`) & Browser/TypeScript (`softwareRenderTarget.ts`, `resizeHandler.ts`) differential tests (`run_cross_lang_oracles.py`, `browser_oracle_test.mjs`), and live Rust differential tests in `src/FerroUI.Base/lean_formal_tests.rs` and `src/FerroUI.View/lean_formal_tests.rs` (executed with `FERROUI_REQUIRE_LEAN_ORACLE=1` in CI).

## Directory Layout & Adding Proofs

Proof modules must follow the aligned directory prefixes enforced by `proof_coverage.py --require-aligned` and stay within the **300-line** per-file budget:

| Prefix | Purpose |
|---|---|
| `formal/FerroLean/Core/Models/` | Shared foundational models (properties, layout, panels, binding, reactive, markup/styling, text, shaders, file invariants) |
| `formal/FerroLean/Src/`, `Components/`, `External/`, `Native/`, `Tools/` | Crate-aligned proofs mirroring `src/`, `components/`, `external/`, `native/`, `tools/` |
| `formal/FerroLean/Bindings/` | Cross-language C-ABI and bindings proofs mirroring `bindings/` |
| `formal/FerroLean/Api/`, `Interconnected/`, `Performance/` | Public API, cross-subsystem soundness, and complexity/memory/rendering proofs |
| `formal/FerroLean/Catalogs/`, `CodebaseCatalog.lean` | Machine-checked shader, text-stack, and codebase catalogs |
| `formal/FerroLean/Registry/` | Sharded law registries imported by `formal/FerroLean/Registry.lean` (`<= 350` lines each) |

To add a proof for new or changed code:
1. Place the `.lean` module under the matching aligned directory (e.g., `formal/FerroLean/Src/<Crate>/...`, `<= 300` lines) and import it from `formal/FerroLean.lean`.
2. Register each theorem in a sharded registry module under `formal/FerroLean/Registry/` (imported by `Registry.lean`).
3. Add or update executable source contract(s) in `formal/contracts.json` (and oracle commands in `formal/Oracle.lean` + `formal/tools/verify.py` where applicable).
4. Run `python3 formal/tools/verify.py --all --base-ref origin/main`.

See [PROOF_GATE.md](PROOF_GATE.md) for the full shipped-code proof gate specification and pure-refactor attestation schema.
