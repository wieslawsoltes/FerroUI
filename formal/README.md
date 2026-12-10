# FerroLean — Lean 4 Formal Verification Suite for FerroUI

`FerroLean` formally verifies core FerroUI invariants using **Lean 4.14.0**, connected directly to production Rust code through source-contract drift guards, an automated kernel axiom auditor, an auto-generated law catalog (`LAWS.md`), and a compiled native Lean 4 executable oracle (`ferroui-oracle`) cross-validated against live Rust differential tests.

Inspired by Dashbit's [Formal verification of Elixir's set-theoretic types](https://dashbit.co/blog/formal-verification-of-elixir-set-theoretic-types) and [Lynx](https://github.com/josevalim/lynx).

## Quickstart

```bash
# Full verification pipeline (build with --wfail, kernel axiom audit, contract drift check, oracle tests)
python3 formal/tools/verify.py --all

# Regenerate LAWS.md and laws-manifest.json
python3 formal/tools/verify.py --write-laws

# Run Rust differential tests against the compiled Lean 4 oracle (using fcargo on macOS)
CARGO_TARGET_DIR=/Volumes/1TB-macOS/ferroui-target-val /Volumes/1TB-macOS/fcargo test -p ferroui-base --lib lean_formal
CARGO_TARGET_DIR=/Volumes/1TB-macOS/ferroui-target-val /Volumes/1TB-macOS/fcargo test -p ferroui-view --lib lean_formal

# Clean temporary Lean build artifacts
python3 formal/tools/verify.py --clean
```

## Covered Core Subsystems

| Subsystem | Lean Module | Production Rust Targets |
|---|---|---|
| Property System | `FerroLean/Core/Types.lean`, `FerroLean/Properties/ValueStore.lean` | `binding_priority.rs`, `frame_priority.rs`, `effective_value.rs`, `value_store.rs`, `ferro_property.rs` |
| Layout Engine | `FerroLean/Layout/Core.lean`, `FerroLean/Layout/Panels.lean` | `min_max.rs`, `measure_hold.rs`, `layout_helper.rs`, `layoutable.rs`, `layout_queue.rs`, `layout_manager.rs`, `stack_panel.rs`, `dock_panel.rs`, `grid.rs` |
| Data Binding | `FerroLean/Binding/Engine.lean` | `binding_value.rs`, `binding_expression.rs`, `multi_binding_expression.rs`, `binding_expression_grammar.rs` |
| Reactive & Reconciler | `FerroLean/Reactive/SignalsAndReconciler.lean` | `FerroUI.View/reactive.rs`, `FerroUI.View/mount.rs` |
| XAML, Styling & Resources | `FerroLean/Xaml/MarkupAndStyling.lean` | `selector_match.rs`, `nth_child_selector.rs`, `resource_dictionary.rs`, `XamlX/parsers/*` |
| Trees & Routed Events | `FerroLean/Architecture/TreeAndEvents.lean` | `visual.rs`, `styled_element.rs`, `routed_event.rs`, `event_route.rs`, `focus_manager.rs`, `pointer.rs` |

See [`ARCHITECTURE.md`](ARCHITECTURE.md), [`LAWS.md`](LAWS.md), and [`EXTENDING.md`](EXTENDING.md).
