# FerroLean: Lean 4 Formal Verification Suite for FerroUI

Machine-checked **Lean 4 (`v4.36.0`)** formal verification suite connected directly to FerroUI's Rust, C-ABI, shader, browser TypeScript, and cross-language bindings codebase via strict compiler flags, independent kernel replay, live source-contract drift detection, kernel axiom auditing, coverage & shipped-code proof gates, deterministic conformance fixtures, and executable Lean-to-Rust differential testing.

## Quickstart

Requires [Lean 4 / elan](https://github.com/leanprover/elan) (auto-selects `leanprover/lean4:v4.36.0` from `formal/lean-toolchain`, zero external Lake packages) and Python 3.

```bash
# Run full formal verification pipeline (build --wfail, axiom audit, conformance zero-drift,
# contracts, 100% coverage, naming/organization, change-proof gate, AST parity, oracle tests)
python3 formal/tools/verify.py --all --kernel-check --base-ref origin/main

# Run independent kernel verification directly
cd formal && lake build --wfail && lake env leanchecker --fresh FerroLean

# Regenerate deterministic conformance fixtures and proof-derived Rust/XAML bindings
cd formal && lake exe export_conformance --write conformance_vectors.json
cd formal && lake exe export_conformance --verified-bindings ..

# Run live Rust <-> Lean 4 differential & conformance replay tests
FERROUI_REQUIRE_LEAN_ORACLE=1 cargo test --locked -p xamlx --lib lean_formal_tests
FERROUI_REQUIRE_LEAN_ORACLE=1 cargo test --locked -p ferroui-markup-xaml-loader --lib lean_formal_tests
FERROUI_REQUIRE_LEAN_ORACLE=1 cargo test --locked -p ferroui-base --lib lean_formal_tests
FERROUI_REQUIRE_LEAN_ORACLE=1 cargo test --locked -p ferroui-view --lib lean_formal_tests
cargo test --locked -p ferroui-edit-core --lib lean_formal_tests
FERROUI_REQUIRE_LEAN_ORACLE=1 cargo test --locked -p ferroui-verified --features xaml --lib lean_formal_tests

# Clean local Lean and generated report build artifacts
python3 formal/tools/verify.py --clean
```

Generated reports (`laws-manifest.json`, `LAWS.md`, `proof-coverage.json`, `PROOF_COVERAGE.md`, `api-coverage.json`, `API_COVERAGE.md`) are written into the gitignored `formal/build/` directory on every run.

## Trust Boundary & 5-Layer Defense in Depth

Formal proofs check mathematical models of FerroUI subsystems; **soundness of the end-to-end guarantee** rests on five distinct layers, each enforced automatically in CI:

1. **Strict Lean 4.36.0 Compiler & Zero External Dependencies (`formal/lakefile.toml`, `formal/lake-manifest.json`)**:
   - Compiled with `autoImplicit = false`, `relaxedAutoImplicit = false`, `warningAsError = true`, `warn.sorry = true`, and `--wfail`, eliminating accidental undeclared implicit variables and silent warnings.
   - Zero external Lake packages (`"packages": []` in `lake-manifest.json`), keeping the proof TCB strictly limited to the pinned Lean 4 core + standard library.
2. **Independent Kernel Replay & Full-Environment Axiom Audit (`formal/Audit.lean`, `leanchecker`, `axiom-audit`)**:
   - `Audit.lean` dynamically prints `Lean.versionString`, checks every registered law in `FerroLean.Registry.allLaws`, and sweeps **every** `.thmInfo`, `.defnInfo`, and `.opaqueInfo` declaration in `FerroLean.*` via `Lean.collectAxioms` while rejecting any custom `.axiomInfo`, `sorryAx`, `Lean.trustCompiler`, or `Lean.ofReduceBool`.
   - CI additionally replays the compiled `.olean` environment through the independent bundled `leanchecker` binary and `axiom-audit` (`--allow propext,Classical.choice,Quot.sound`).
3. **Executable Conformance Fixtures & Proof-Generated Bindings (`formal/ExportConformance.lean` -> `formal/conformance_vectors.json`, `src/FerroUI.Verified/`)**:
   - Evaluates the kernel-verified executable Lean specifications directly to deterministic JSON fixtures and checked Rust/XAML bindings (`verified_bindings.rs`, `xaml/VerifiedStateMachines.xaml`, `xaml/VerifiedLayoutAndFocus.xaml`) verified for zero drift by `verify.py --conformance` and replayed against live Rust implementations in `cargo test`.
4. **Live Rust/C++/TS/WGSL Differential Oracle (`formal/Oracle.lean`)**:
   - Executes live randomized & edge-case differential suites across Rust (`ferroui-base`, `ferroui-view`, `xamlx`, `ferroui-markup-xaml-loader`, `ferroui-verified`), C/C++20 (`ferroui.h` + `ferroui.hpp`), and Browser TypeScript (`softwareRenderTarget.ts`, `resizeHandler.ts`).
5. **Executable Source Contracts, AST Parity & 100% Coverage/Change-Proof Gates (`formal/contracts.json`, `formal/tools/`)**:
   - `check_contracts.py` anchors comment-stripped and `#[cfg(test)]`-stripped executable source tokens and safety guards directly to audited Lean theorems.
   - `check_shader_coverage.py`, `check_text_stack_coverage.py`, `check_codebase_coverage.py`, `proof_coverage.py`, `api_coverage.py`, `check_ast_constants.py`, `check_naming_and_organization.py`, and `check_change_proof_gate.py` enforce 100% codebase/API/shader/text coverage and proof updates on every shipped change.

**Explicit Non-Goals / Boundary**: Lean proofs do not verify `rustc`/LLVM code generation, OS kernel syscalls, GPU driver compilers, or `unsafe` FFI memory layouts beyond the verified ABI stride/offset equations and live differential tests.

## High-Risk Subsystem Traceability Matrix

| Audited Subsystem | Rust Source(s) | Lean 4 Proof Module (`formal/FerroLean/`) | Key Verified Theorems | Conformance / Live Rust Test |
|---|---|---|---|---|
| **1. Property ValueStore Coercion & Inheritance** | `src/FerroUI.Base/property_store/effective_value.rs`, `value_store.rs` | `Src/FerroUIBase/ValueStoreCoercionAndInheritance.lean` | `coercion_equal_output_zero_notifications`, `frame_removal_recoerces_lower_and_inheriting_unset_witness`, `set_current_value_preserves_frame_stack`, `inherited_pruning_preserves_deep_descendants`, `stale_heard_mask_suppresses_newly_attached_listener` | `valueStoreCoercion` -> `ferroui-base::lean_formal_tests::replay_lean_conformance_vectors_base` |
| **2. Keyed Reconciler & Static Owner Elision** | `src/FerroUI.View/mount.rs` | `Src/FerroUIView/KeyedReconcilerAndOwnerElision.lean` | `for_reconcile_owner_conservation_and_dup_key_safe`, `patch_list_lis_move_count_exact_and_no_underflow`, `static_owner_elision_sound_and_barrier` | `keyedReconcilerAndOwnerElision` -> `ferroui-view::lean_formal_tests::replay_lean_conformance_vectors_view` |
| **3. Routed Events & Re-entrancy** | `src/FerroUI.Base/interactivity/event_route.rs` | `Src/FerroUIBase/RoutedEventReentrancy.lean` | `pooled_route_reentrancy_isolates_outer_buffer`, `direct_route_skips_second_target_class_handlers`, `handled_events_too_receives_handled_events`, `reentrant_same_args_restores_outer_route_strategy` | `routedEventReentrancy` -> `ferroui-base::lean_formal_tests::replay_lean_conformance_vectors_base` |
| **4. Compositor Damage, 64-Item Chunking & NaN** | `src/FerroUI.Base/platform/ltrb_rect.rs`, `rendering/composition/server/dirty_rects/i_dirty_rect_tracker.rs`, `server_composition_visual/update.rs`, `server_composition_visual_collection.rs` | `Src/FerroUIBase/CompositorDamageAndCulling.lean` | `damage_collapse_over_approximates_all_rects`, `chunk64_culling_covers_every_item_including_partial_tail`, `ieee754_nan_counterexample_and_aabb_fallback`, `outward_pixel_snap_encloses_all_intervals` | `compositorDamageAndCulling` -> `ferroui-base::lean_formal_tests::replay_lean_conformance_vectors_base` |
| **5. Layout Convergence & Idle Resting Release** | `src/FerroUI.Base/layout/layout_manager.rs`, `utilities/resting.rs` | `Src/FerroUIBase/LayoutIdleRelease.lean` | `layout_pass_acyclic_converges_and_cyclic_bounded`, `resting_idle_job_deduplicated_and_drains`, `resting_panic_guard_preserves_remaining_holders`, `reentrant_layout_pass_preserves_queued_flag` | `layoutIdleRelease` -> `ferroui-base::lean_formal_tests::replay_lean_conformance_vectors_base` |
| **6. Dispatcher Priority & Async Interleaving** | `src/FerroUI.Base/threading/dispatcher_queue.rs`, `dispatcher_operation.rs`, `src/FerroUI.System/task/executor.rs`, `src/FerroUI.View/async_data.rs` | `Src/FerroUISystem/ExecutorRepollProtocol.lean`, `Src/FerroUIBase/DispatcherPriorityAtomicity.lean`, `Src/FerroUIView/AsyncDataStaleImmunity.lean` | `executor_repoll_protocol_lost_wake_free`, `atomic_set_priority_eliminates_starvation_race`, `use_future_stale_completion_immune_and_empty_ready_distinct` | `dispatcherAsyncInterleaving` -> `ferroui-base` & `ferroui-view` `lean_formal_tests` |
| **7. UTF-16 Rope CRLF Monoid & Arena Anchors** | `src/FerroUI.Edit.Core/utils/rope.rs`, `document/text_anchor_tree.rs`, `document/text_document.rs` | `Src/FerroUIEditCore/RopeCrlfAndArenaAnchors.lean` | `rope_crlf_monoid_homomorphism_exact`, `lazy_anchor_tree_matches_eager_offset_map`, `document_reentrant_rejected_and_end_update_unwind_safe` | `ropeCrlfAndArenaAnchors` -> `ferroui-edit-core::utils::rope::lean_formal_tests::replay_lean_conformance_vectors_edit_core` |
| **8. Opt-In Verified Layout, Focus, State Machines & Rust/XAML Bindings** ([`docs/verified-specs.md`](../docs/verified-specs.md)) | `src/FerroUI.Verified/*.rs`, `src/FerroUI.Verified/xaml/*.xaml` | `Src/FerroUIVerified/*.lean`, `Interconnected/VerifiedSpecsEndToEndBridge.lean` | `check_non_overlapping_sound_complete`, `cyclic_layout_terminates_within_max_passes`, `cycle_mode_wraps_never_escapes_and_reversible`, `all_verified_state_machines_well_formed`, `codegen_xaml_transitions_closed_under_group_states` | `verifiedSpecs` -> `ferroui-verified::lean_formal_tests` |

## Directory Layout & Adding Proofs

Proof modules must follow the canonical naming & organization conventions enforced by `check_naming_and_organization.py` and `proof_coverage.py --require-aligned` and stay within the **300-line** per-file budget:

| Prefix | Purpose |
|---|---|
| `formal/FerroLean/Core/Models/` | Shared foundational models (`LawEntry`, properties, layout, panels, binding, reactive, markup/styling, text, shaders, IEEE-754, file invariants) |
| `formal/FerroLean/Src/`, `Components/`, `External/`, `Native/`, `Tools/` | Crate-aligned proofs mirroring `src/`, `components/`, `external/`, `native/`, `tools/` via 1-to-1 `canonical_unit_dir(unit_path)` (e.g., `Src/FerroUIBase/`, `Src/Skia/FerroUISkia/`) |
| `formal/FerroLean/Bindings/` | Cross-language C-ABI and bindings proofs mirroring `bindings/` |
| `formal/FerroLean/Api/`, `Interconnected/`, `Performance/` | Public API, cross-subsystem soundness, and complexity/memory/rendering proofs |
| `formal/FerroLean/Catalogs/` | Machine-checked `CodebaseCatalog.lean`, `ShaderCatalog.lean`, and `TextStackCatalog.lean` |
| `formal/FerroLean/Registry/` | Domain-aligned law registries (`Registry/<Domain>[Part01..NN].lean`, `<= 350` lines each) aggregated by `formal/FerroLean/Registry.lean` |

To add a proof for new or changed code:
1. Place the PascalCase `.lean` module under the crate's canonical directory (e.g., `formal/FerroLean/Src/<Crate>/<Topic>.lean`, `<= 300` lines, exact single `namespace FerroLean.<ModulePath>`, lowercase `snake_case` theorem names, no `Phase*`/`P*`/`Wave*`/`Deep`/`Fixes` tags) and import it from its directory barrel `<Crate>.lean`.
2. Register each theorem in the matching domain registry under `formal/FerroLean/Registry/<Domain>[PartNN].lean` (aggregated by `Registry.lean`).
3. Add or update executable source contract(s) in `formal/contracts.json` using dotted lowercase `snake_case` IDs (`<area>.<unit>.<invariant>`), plus conformance vectors in `formal/ExportConformance.lean` or oracle commands in `formal/Oracle.lean` where applicable.
4. Run `python3 formal/tools/verify.py --all --kernel-check --base-ref origin/main`.

See [PROOF_GATE.md](PROOF_GATE.md) for the full shipped-code proof gate specification and pure-refactor attestation schema.
