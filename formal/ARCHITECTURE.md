# FerroLean Architecture & Trust Boundaries

## 1. Closed-Loop Code-Connected Architecture

1. **Kernel-Checked Proofs (`formal/FerroLean/**`)**:
   - Compiled with `lake build --wfail` on pure `leanprover/lean4:v4.14.0` (zero external Mathlib downloads).
   - Every law is checked by Lean's small trusted kernel with zero `sorry`s.
2. **Kernel Axiom Auditor (`formal/Audit.lean` → `ferroui-audit`)**:
   - Uses Lean's `importModules` + `CollectAxioms.collect` over BOTH every registered law in `FerroLean.Registry.allLaws` AND every theorem in the entire `FerroLean` namespace.
   - Rejects `sorryAx`, `Lean.trustCompiler`, `Lean.ofReduceBool`, and any custom axiom. Only standard Lean axioms (`propext`, `Classical.choice`, `Quot.sound`) or constructive zero-axiom proofs are permitted.
   - Emits `formal/laws-manifest.json` and `formal/LAWS.md`.
3. **Source-Contract Drift Guard (`formal/contracts.json` + `formal/tools/check_contracts.py`)**:
   - Directly scans production `.rs` files for enum discriminants, bitflags, `FramePriority` formulas, `MAX_PASSES`, `SHORT_LIST`, and XAML nesting limits so spec/code drift fails immediately.
4. **Executable Native Oracle (`formal/Oracle.lean` → `ferroui-oracle`)**:
   - Compiles the *exact proven Lean functions* into a fast native binary answering line-delimited queries.
   - Live Rust tests in `ferroui-base` and `ferroui-view` execute real FerroUI types against `ferroui-oracle` across deterministic corner cases and randomized inputs.

## 2. Real Bugs Found & Fixed via Formalization

1. **`ValueStore::reevaluate_effective_values` (`src/FerroUI.Base/property_store/value_store.rs`)**:
   - Multi-property reevaluation called `remove_effective_value` + `dispose_and_raise_unset` whenever `value.can_remove()` returned true, omitting the `base_priority() == BindingPriority::Unset` guard present in `reevaluate_effective_value`. Removing an animation frame silently destroyed an underlying `LocalValue`.
   - Formally witnessed by `buggy_reevaluate_destroys_local_under_animation`, proven fixed by `fixed_reevaluate_preserves_local_under_animation` & `finishReevalFixed_restores_any_local_base`, and fixed in Rust with regression + oracle tests.
2. **`Host::patch_list` (`src/FerroUI.View/mount.rs`)**:
   - Matching `Placed::Value` entries via `.iter().position(...)` always hit the first equal element. Duplicate values caused extra items / `usize` underflow on shrink (`["A", "A"] → ["A"]`) and silent dropped inserts on grow (`["A"] → ["A", "A"]`).
   - Formally witnessed by `buggy_patchList_fails_on_duplicate_shrink` / `grow`, proven fixed by occurrence-indexed matching (`fixed_patchList_exact_for_all_lists`), and fixed in Rust with regression + oracle tests.

## 3. Trust Boundaries

Assuming soundness of (a) Lean 4.14.0's kernel, (b) the correspondence checked by `check_contracts.py` and the Rust differential oracle suites, and (c) the Rust compiler, all proved laws hold for production FerroUI execution on the modeled domains.
