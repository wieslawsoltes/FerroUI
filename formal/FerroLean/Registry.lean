import FerroLean.Core.Types

/-!
  # FerroLean.Registry

  Canonical registry of all formally verified FerroUI laws, mapping each Lean 4
  theorem name directly to its Rust source-code anchor. Used by `ferroui-audit`
  (`Audit.lean`) to verify kernel axioms, detect missing or `sorry`-tainted laws,
  and auto-generate `formal/laws-manifest.json` and `formal/LAWS.md`.
-/

namespace FerroLean.Registry

private def lawsChunk0 : List LawEntry := [
  { theoremName := "FerroLean.BindingPriority.toI32_injective"
    subsystem   := "Properties"
    sourceFile  := "src/FerroUI.Base/data/binding_priority.rs"
    sourceLines := "L1-L40"
    summary     := "BindingPriority discriminants are unique across all 7 variants." },
  { theoremName := "FerroLean.BindingPriority.order_iso_toI32"
    subsystem   := "Properties"
    sourceFile  := "src/FerroUI.Base/data/binding_priority.rs"
    sourceLines := "L1-L40"
    summary     := "Compact priority rank is order-isomorphic to Rust #[repr(i32)] values." },
  { theoremName := "FerroLean.BindingPriority.le_total"
    subsystem   := "Properties"
    sourceFile  := "src/FerroUI.Base/data/binding_priority.rs"
    sourceLines := "L1-L40"
    summary     := "BindingPriority forms a total order with Animation as minimum and Unset as maximum." },
  { theoremName := "FerroLean.BindingPriority.animation_is_min"
    subsystem   := "Properties"
    sourceFile  := "src/FerroUI.Base/data/binding_priority.rs"
    sourceLines := "L1-L40"
    summary     := "Animation has strictly highest precedence over every priority level." },
  { theoremName := "FerroLean.BindingPriority.unset_is_max"
    subsystem   := "Properties"
    sourceFile  := "src/FerroUI.Base/data/binding_priority.rs"
    sourceLines := "L1-L40"
    summary     := "Unset has lowest precedence beneath every priority level." },
  { theoremName := "FerroLean.framePriority_valid_range"
    subsystem   := "Properties"
    sourceFile  := "src/FerroUI.Base/property_store/frame_priority.rs"
    sourceLines := "L1-L70"
    summary     := "FramePriority maps valid frame domains (Animation, StyleTrigger, Template, Style) x FrameType into [0, 11]." },
  { theoremName := "FerroLean.framePriority_roundtrip"
    subsystem   := "Properties"
    sourceFile  := "src/FerroUI.Base/property_store/frame_priority.rs"
    sourceLines := "L1-L70"
    summary     := "FramePriority encoding/decoding is a lossless bijection on valid frame priorities." },
  { theoremName := "FerroLean.framePriority_lex_order"
    subsystem   := "Properties"
    sourceFile  := "src/FerroUI.Base/property_store/frame_priority.rs"
    sourceLines := "L1-L70"
    summary     := "FramePriority numeric order equals lexicographic (BindingPriority, FrameType) order." },
  { theoremName := "FerroLean.framePriority_inherited_collapses_to_style"
    subsystem   := "Properties"
    sourceFile  := "src/FerroUI.Base/property_store/frame_priority.rs"
    sourceLines := "L1-L70"
    summary     := "Documents domain boundary: Inherited (12) decodes back to Style outside the valid frame domain." },
  { theoremName := "FerroLean.FVal.valueEquals_refl"
    subsystem   := "Properties"
    sourceFile  := "src/FerroUI.Base/ferro_property.rs"
    sourceLines := "L1-L80"
    summary     := "value_equals is reflexive including NaN == NaN (prevents spurious Width/Height notifications)." }
]

private def lawsChunk1 : List LawEntry := [
  { theoremName := "FerroLean.FVal.valueEquals_symm"
    subsystem   := "Properties"
    sourceFile  := "src/FerroUI.Base/ferro_property.rs"
    sourceLines := "L1-L80"
    summary     := "value_equals is symmetric." },
  { theoremName := "FerroLean.FVal.valueEquals_trans"
    subsystem   := "Properties"
    sourceFile  := "src/FerroUI.Base/ferro_property.rs"
    sourceLines := "L1-L80"
    summary     := "value_equals is transitive, completing a true equivalence relation." },
  { theoremName := "FerroLean.Properties.init_wellFormed"
    subsystem   := "Properties"
    sourceFile  := "src/FerroUI.Base/property_store/effective_value.rs"
    sourceLines := "L150-L220"
    summary     := "Newly initialized EffectiveValue satisfies the dual-slot priority invariant." },
  { theoremName := "FerroLean.Properties.setValue_preserves_wellFormed"
    subsystem   := "Properties"
    sourceFile  := "src/FerroUI.Base/property_store/effective_value.rs"
    sourceLines := "L150-L220"
    summary     := "EffectiveValue::set_and_raise preserves priority <= basePriority and localValue <= basePriority." },
  { theoremName := "FerroLean.Properties.setValue_higher_priority_wins"
    subsystem   := "Properties"
    sourceFile  := "src/FerroUI.Base/property_store/effective_value.rs"
    sourceLines := "L150-L220"
    summary     := "Any write with p <= current.priority immediately updates the effective value and priority." },
  { theoremName := "FerroLean.Properties.animation_preserves_local_base"
    subsystem   := "Properties"
    sourceFile  := "src/FerroUI.Base/property_store/effective_value.rs"
    sourceLines := "L150-L220"
    summary     := "Applying an Animation over a LocalValue preserves the underlying LocalValue in the base slot." },
  { theoremName := "FerroLean.Properties.non_animation_under_animation_updates_base_only"
    subsystem   := "Properties"
    sourceFile  := "src/FerroUI.Base/property_store/effective_value.rs"
    sourceLines := "L165-L175"
    summary     := "Updating a LocalValue underneath an active Animation updates baseValue without clobbering the animated value." },
  { theoremName := "FerroLean.Properties.buggy_reevaluate_destroys_local_under_animation"
    subsystem   := "Properties"
    sourceFile  := "src/FerroUI.Base/property_store/value_store.rs"
    sourceLines := "L1635-L1643"
    summary     := "Formal witness of real FerroUI bug: multi-property reevaluation without remove_animation destroys LocalValue." },
  { theoremName := "FerroLean.Properties.fixed_reevaluate_preserves_local_under_animation"
    subsystem   := "Properties"
    sourceFile  := "src/FerroUI.Base/property_store/value_store.rs"
    sourceLines := "L1635-L1645"
    summary     := "Fixed reevaluate_effective_values restores the exact underlying LocalValue when an animation frame is removed." },
  { theoremName := "FerroLean.Properties.finishReevalFixed_restores_any_local_base"
    subsystem   := "Properties"
    sourceFile  := "src/FerroUI.Base/property_store/value_store.rs"
    sourceLines := "L1550-L1645"
    summary     := "Universal proof that fixed post-reevaluation promotes any LocalValue base slot and preserves WellFormed." }
]

private def lawsChunk2 : List LawEntry := [
  { theoremName := "FerroLean.Properties.lookupInheritedFast_eq_spec"
    subsystem   := "Properties"
    sourceFile  := "src/FerroUI.Base/property_store/value_store.rs"
    sourceLines := "L200-L350"
    summary     := "Skip-pointer inheritance_ancestor lookup is exact equivalent to full ancestor chain traversal." },
  { theoremName := "FerroLean.Properties.getValue_own_dominates"
    subsystem   := "Properties"
    sourceFile  := "src/FerroUI.Base/property_store/value_store.rs"
    sourceLines := "L400-L460"
    summary     := "Own effective value always takes precedence over inherited and default values." },
  { theoremName := "FerroLean.Properties.getValue_inherited_dominates_default"
    subsystem   := "Properties"
    sourceFile  := "src/FerroUI.Base/property_store/value_store.rs"
    sourceLines := "L400-L460"
    summary     := "Inherited value takes precedence over property default when own value is absent." },
  { theoremName := "FerroLean.Layout.clampUnchecked_ge_min"
    subsystem   := "Layout"
    sourceFile  := "src/FerroUI.Base/layout/min_max.rs"
    sourceLines := "L1-L65"
    summary     := "clamp_unchecked always returns a result >= minVal." },
  { theoremName := "FerroLean.Layout.clampUnchecked_min_wins_over_max"
    subsystem   := "Layout"
    sourceFile  := "src/FerroUI.Base/layout/min_max.rs"
    sourceLines := "L1-L65"
    summary     := "MinWidth/MinHeight always wins over MaxWidth/MaxHeight when min > max." },
  { theoremName := "FerroLean.Layout.clampUnchecked_in_bounds"
    subsystem   := "Layout"
    sourceFile  := "src/FerroUI.Base/layout/min_max.rs"
    sourceLines := "L1-L65"
    summary     := "When min <= max, clamp_unchecked always lands inside [min, max]." },
  { theoremName := "FerroLean.Layout.calcMinMax_ordered"
    subsystem   := "Layout"
    sourceFile  := "src/FerroUI.Base/layout/min_max.rs"
    sourceLines := "L1-L65"
    summary     := "calc_min_max universally guarantees 0 <= min <= max across finite and NaN inputs." },
  { theoremName := "FerroLean.Layout.applyConstraint_idempotent"
    subsystem   := "Layout"
    sourceFile  := "src/FerroUI.Base/layout/layout_helper.rs"
    sourceLines := "L1-L80"
    summary     := "Applying layout MinMax constraints twice equals applying them once." },
  { theoremName := "FerroLean.Layout.applyConstraint_monotone"
    subsystem   := "Layout"
    sourceFile  := "src/FerroUI.Base/layout/layout_helper.rs"
    sourceLines := "L1-L80"
    summary     := "Layout constraint clamping is monotone in available size." },
  { theoremName := "FerroLean.Layout.HoldAxis.contains_intersect"
    subsystem   := "Layout"
    sourceFile  := "src/FerroUI.Base/layout/measure_hold.rs"
    sourceLines := "L1-L130"
    summary     := "MeasureHold intersection satisfies x in (a ∩ b) iff x in a and x in b." }
]

private def lawsChunk3 : List LawEntry := [
  { theoremName := "FerroLean.Layout.HoldAxis.any_contains_nonNeg"
    subsystem   := "Layout"
    sourceFile  := "src/FerroUI.Base/layout/measure_hold.rs"
    sourceLines := "L1-L130"
    summary     := "HoldAxis.any contains every non-negative finite or infinite dimension." },
  { theoremName := "FerroLean.Layout.HoldAxis.measure_cache_sound"
    subsystem   := "Layout"
    sourceFile  := "src/FerroUI.Base/layout/measure_hold.rs"
    sourceLines := "L1-L130"
    summary     := "MeasureHold cache hits are mathematically equivalent to fresh measure computation." },
  { theoremName := "FerroLean.Layout.deflateAxis_nonNeg"
    subsystem   := "Layout"
    sourceFile  := "src/FerroUI.Base/size.rs"
    sourceLines := "L80-L130"
    summary     := "Size::deflate always clamps to non-negative dimensions." },
  { theoremName := "FerroLean.Layout.alignOffset_within_bounds"
    subsystem   := "Layout"
    sourceFile  := "src/FerroUI.Base/layout/layoutable.rs"
    sourceLines := "L395-L445"
    summary     := "All 4 alignment modes place a fitting child strictly within [0, avail]." },
  { theoremName := "FerroLean.Layout.enqueueItem_bounded"
    subsystem   := "Layout"
    sourceFile  := "src/FerroUI.Base/layout/layout_queue.rs"
    sourceLines := "L1-L90"
    summary     := "LayoutQueue enqueue count never exceeds max_enqueue_count_per_loop." },
  { theoremName := "FerroLean.Layout.enqueueItem_deduplicates_active"
    subsystem   := "Layout"
    sourceFile  := "src/FerroUI.Base/layout/layout_queue.rs"
    sourceLines := "L1-L90"
    summary     := "LayoutQueue deduplicates already-active items without inflating enqueue count." },
  { theoremName := "FerroLean.Layout.enqueueItem_accepted_strictly_increases"
    subsystem   := "Layout"
    sourceFile  := "src/FerroUI.Base/layout/layout_manager.rs"
    sourceLines := "L1-L120"
    summary     := "Every accepted re-enqueue strictly increases counter toward MAX_PASSES, guaranteeing cycle termination." },
  { theoremName := "FerroLean.Layout.Panels.stackMeasure_cross_ge_visible"
    subsystem   := "Layout"
    sourceFile  := "src/FerroUI.Controls/stack_panel.rs"
    sourceLines := "L1-L120"
    summary     := "StackPanel cross dimension is at least every visible child's cross size." },
  { theoremName := "FerroLean.Layout.Panels.stackMeasure_invisible_transparent"
    subsystem   := "Layout"
    sourceFile  := "src/FerroUI.Controls/stack_panel.rs"
    sourceLines := "L1-L120"
    summary     := "Invisible children contribute zero size and zero spacing to StackPanel." },
  { theoremName := "FerroLean.Layout.Panels.dockRemaining_le_initial"
    subsystem   := "Layout"
    sourceFile  := "src/FerroUI.Controls/dock_panel.rs"
    sourceLines := "L80-L150"
    summary     := "DockPanel remaining width and height monotonically shrink across all docked children." }
]

private def lawsChunk4 : List LawEntry := [
  { theoremName := "FerroLean.Layout.Panels.clampGridSpan_in_bounds"
    subsystem   := "Layout"
    sourceFile  := "src/FerroUI.Controls/grid.rs"
    sourceLines := "L1233-L1265"
    summary     := "Grid cell index/span clamping guarantees index < count, 1 <= span, and index + span <= count." },
  { theoremName := "FerroLean.Layout.Panels.grid_four_group_partition"
    subsystem   := "Layout"
    sourceFile  := "src/FerroUI.Controls/grid.rs"
    sourceLines := "L1265-L1310"
    summary     := "Grid 4-group cell classification is a complete pairwise-disjoint partition of all cells." },
  { theoremName := "FerroLean.Layout.Panels.distributeSpan_conserves_total"
    subsystem   := "Layout"
    sourceFile  := "src/FerroUI.Controls/grid.rs"
    sourceLines := "L1676-L1770"
    summary     := "Grid span distribution conserves total size + remainder with zero pixel loss." },
  { theoremName := "FerroLean.Layout.Panels.distributeSpan_zero_remainder"
    subsystem   := "Layout"
    sourceFile  := "src/FerroUI.Controls/grid.rs"
    sourceLines := "L1676-L1770"
    summary     := "When span headroom covers delta, Grid span distribution leaves zero remainder." },
  { theoremName := "FerroLean.Layout.Panels.allocateStars_conserves_budget"
    subsystem   := "Layout"
    sourceFile  := "src/FerroUI.Controls/grid.rs"
    sourceLines := "L1912-L2234"
    summary     := "WPF 4.7 Grid star allocation distributes the exact available budget with zero rounding drift." },
  { theoremName := "FerroLean.Layout.Panels.allocateStars_length"
    subsystem   := "Layout"
    sourceFile  := "src/FerroUI.Controls/grid.rs"
    sourceLines := "L1912-L2234"
    summary     := "Grid star allocation preserves exact row/column definition count." },
  { theoremName := "FerroLean.Binding.bindingValueType_flags_consistent"
    subsystem   := "Binding"
    sourceFile  := "src/FerroUI.Base/data/binding_value.rs"
    sourceLines := "L1-L70"
    summary     := "BindingValueType bitflags (HAS_VALUE, HAS_ERROR, fallback variants) are mutually consistent." },
  { theoremName := "FerroLean.Binding.pipeline_doNothing_never_publishes"
    subsystem   := "Binding"
    sourceFile  := "src/FerroUI.Base/data/core/binding_expression.rs"
    sourceLines := "L427-L520"
    summary     := "DoNothing binding input aborts pipeline without publishing to target." },
  { theoremName := "FerroLean.Binding.pipeline_converter_doNothing_aborts"
    subsystem   := "Binding"
    sourceFile  := "src/FerroUI.Base/data/core/binding_expression.rs"
    sourceLines := "L427-L520"
    summary     := "Converter returning DoNothing suppresses target publication." },
  { theoremName := "FerroLean.Binding.pipeline_targetNull_skips_stringFormat"
    subsystem   := "Binding"
    sourceFile  := "src/FerroUI.Base/data/core/binding_expression.rs"
    sourceLines := "L465-L495"
    summary     := "TargetNullValue substitutes cleanly without being overwritten by StringFormat." }
]

private def lawsChunk5 : List LawEntry := [
  { theoremName := "FerroLean.Binding.pipeline_fallback_recovers_unset"
    subsystem   := "Binding"
    sourceFile  := "src/FerroUI.Base/data/core/binding_expression.rs"
    sourceLines := "L495-L520"
    summary     := "FallbackValue recovers Unset or conversion failures." },
  { theoremName := "FerroLean.Binding.pipeline_valid_value_not_overwritten_by_fallback"
    subsystem   := "Binding"
    sourceFile  := "src/FerroUI.Base/data/core/binding_expression.rs"
    sourceLines := "L495-L520"
    summary     := "Valid converted values are never clobbered by FallbackValue." },
  { theoremName := "FerroLean.Binding.twoWay_cycle_terminates_at_fixed_point"
    subsystem   := "Binding"
    sourceFile  := "src/FerroUI.Base/data/core/binding_expression.rs"
    sourceLines := "L780-L810"
    summary     := "TwoWay identity_equals suppression + publishing guard reaches fixed point without echo cycles." },
  { theoremName := "FerroLean.Binding.multiBinding_waits_for_all"
    subsystem   := "Binding"
    sourceFile  := "src/FerroUI.Base/data/core/multi_binding_expression.rs"
    sourceLines := "L1-L120"
    summary     := "MultiBinding never invokes converter while any child input is uninitialized." },
  { theoremName := "FerroLean.Binding.multiBinding_fires_when_all_ready"
    subsystem   := "Binding"
    sourceFile  := "src/FerroUI.Base/data/core/multi_binding_expression.rs"
    sourceLines := "L1-L120"
    summary     := "MultiBinding evaluates deterministically once every child input is ready." },
  { theoremName := "FerroLean.Binding.grammar_error_absorbing"
    subsystem   := "Binding"
    sourceFile  := "src/FerroUI.Base/data/core/parsers/binding_expression_grammar.rs"
    sourceLines := "L1-L160"
    summary     := "BindingExpressionGrammar FSM error state is strictly absorbing." },
  { theoremName := "FerroLean.Reactive.generational_no_aba"
    subsystem   := "Reactive"
    sourceFile  := "src/FerroUI.View/reactive.rs"
    sourceLines := "L1-L140"
    summary     := "Generational arena NodeId prevents ABA reuse after disposal and reallocation." },
  { theoremName := "FerroLean.Reactive.sweepSubscribers_sound"
    subsystem   := "Reactive"
    sourceFile  := "src/FerroUI.View/reactive.rs"
    sourceLines := "L140-L240"
    summary     := "Lazy SHORT_LIST subscriber sweep retains only non-stale live subscribers." },
  { theoremName := "FerroLean.Reactive.sweepSubscribers_complete"
    subsystem   := "Reactive"
    sourceFile  := "src/FerroUI.View/reactive.rs"
    sourceLines := "L140-L240"
    summary     := "Lazy subscriber sweep never drops any live non-stale subscriber." },
  { theoremName := "FerroLean.Reactive.sweepSubscribers_idempotent"
    subsystem   := "Reactive"
    sourceFile  := "src/FerroUI.View/reactive.rs"
    sourceLines := "L140-L240"
    summary     := "Lazy subscriber sweep is idempotent." }
]

private def lawsChunk6 : List LawEntry := [
  { theoremName := "FerroLean.Reactive.diamond_glitch_free"
    subsystem   := "Reactive"
    sourceFile  := "src/FerroUI.View/reactive.rs"
    sourceLines := "L350-L430"
    summary     := "Lazy dirty-memo pulling guarantees glitch-free reads across diamond signal graphs." },
  { theoremName := "FerroLean.Reactive.disposeCleanups_contains_all"
    subsystem   := "Reactive"
    sourceFile  := "src/FerroUI.View/reactive.rs"
    sourceLines := "L240-L320"
    summary     := "Reverse owner disposal executes every registered cleanup." },
  { theoremName := "FerroLean.Reactive.lisValues_strictlyIncreasing"
    subsystem   := "Reactive"
    sourceFile  := "src/FerroUI.View/mount.rs"
    sourceLines := "L1671-L1690"
    summary     := "LIS reconciler output is always strictly increasing." },
  { theoremName := "FerroLean.Reactive.buggy_patchList_fails_on_duplicate_shrink"
    subsystem   := "Reactive"
    sourceFile  := "src/FerroUI.View/mount.rs"
    sourceLines := "L232-L321"
    summary     := "Formal witness of real FerroUI bug: naive patch_list corrupts duplicate Placed::Value on shrink." },
  { theoremName := "FerroLean.Reactive.buggy_patchList_fails_on_duplicate_grow"
    subsystem   := "Reactive"
    sourceFile  := "src/FerroUI.View/mount.rs"
    sourceLines := "L232-L321"
    summary     := "Formal witness of real FerroUI bug: naive patch_list silently drops duplicate Placed::Value on grow." },
  { theoremName := "FerroLean.Reactive.untag_tagOccurrences"
    subsystem   := "Reactive"
    sourceFile  := "src/FerroUI.View/mount.rs"
    sourceLines := "L232-L321"
    summary     := "Occurrence-indexed tagging round-trips identically for all lists including duplicates." },
  { theoremName := "FerroLean.Reactive.fixed_patchList_exact_for_all_lists"
    subsystem   := "Reactive"
    sourceFile  := "src/FerroUI.View/mount.rs"
    sourceLines := "L232-L321"
    summary     := "Fixed occurrence-indexed reconciler transforms any old list into any new list (including duplicates)." },
  { theoremName := "FerroLean.Xaml.SelectorMatchResult.meet_comm"
    subsystem   := "XAML/Styling"
    sourceFile  := "src/FerroUI.Base/styling/selector_match.rs"
    sourceLines := "L1-L90"
    summary     := "SelectorMatchResult conjunction (meet) is commutative." },
  { theoremName := "FerroLean.Xaml.SelectorMatchResult.meet_assoc"
    subsystem   := "XAML/Styling"
    sourceFile  := "src/FerroUI.Base/styling/selector_match.rs"
    sourceLines := "L1-L90"
    summary     := "SelectorMatchResult conjunction (meet) is associative." },
  { theoremName := "FerroLean.Xaml.SelectorMatchResult.distributive_meet_join"
    subsystem   := "XAML/Styling"
    sourceFile  := "src/FerroUI.Base/styling/selector_match.rs"
    sourceLines := "L1-L90"
    summary     := "5-valued SelectorMatchResult forms a distributive lattice." }
]

private def lawsChunk7 : List LawEntry := [
  { theoremName := "FerroLean.Xaml.SelectorMatchResult.meet_top_identity"
    subsystem   := "XAML/Styling"
    sourceFile  := "src/FerroUI.Base/styling/selector_match.rs"
    sourceLines := "L1-L90"
    summary     := "AlwaysThisType is the identity element of selector conjunction." },
  { theoremName := "FerroLean.Xaml.SelectorMatchResult.meet_bot_annihilator"
    subsystem   := "XAML/Styling"
    sourceFile  := "src/FerroUI.Base/styling/selector_match.rs"
    sourceLines := "L1-L90"
    summary     := "NeverThisType is the absorbing annihilator of selector conjunction." },
  { theoremName := "FerroLean.Xaml.SelectorMatchResult.demorgan_meet"
    subsystem   := "XAML/Styling"
    sourceFile  := "src/FerroUI.Base/styling/selector_match.rs"
    sourceLines := "L1-L90"
    summary     := "Selector negation obeys De Morgan's law over conjunction/disjunction." },
  { theoremName := "FerroLean.Xaml.SelectorMatchResult.demoteCombinator_monotone"
    subsystem   := "XAML/Styling"
    sourceFile  := "src/FerroUI.Base/styling/selector.rs"
    sourceLines := "L1-L120"
    summary     := "Combinator demotion (Child/Descendant/Template) is order-preserving and idempotent." },
  { theoremName := "FerroLean.Xaml.nthChildEval_step_zero"
    subsystem   := "XAML/Styling"
    sourceFile  := "src/FerroUI.Base/styling/nth_child_selector.rs"
    sourceLines := "L1-L90"
    summary     := "NthChildSelector::evaluate_index is division-by-zero free at step = 0 and matches idx == offset." },
  { theoremName := "FerroLean.Xaml.nthChildEval_step_pos"
    subsystem   := "XAML/Styling"
    sourceFile  := "src/FerroUI.Base/styling/nth_child_selector.rs"
    sourceLines := "L1-L90"
    summary     := "For step > 0, NthChild matches iff idx >= offset and (idx - offset) % step == 0." },
  { theoremName := "FerroLean.Xaml.nthLastChild_duality"
    subsystem   := "XAML/Styling"
    sourceFile  := "src/FerroUI.Base/styling/nth_child_selector.rs"
    sourceLines := "L1-L90"
    summary     := "nth-last-child index reversal is an exact bijection with 1-based nth-child indexing." },
  { theoremName := "FerroLean.Xaml.resourceDict_own_wins"
    subsystem   := "XAML/Styling"
    sourceFile  := "src/FerroUI.Base/controls/resource_dictionary.rs"
    sourceLines := "L182-L226"
    summary     := "ResourceDictionary own entries always take precedence over theme and merged dictionaries." },
  { theoremName := "FerroLean.Xaml.resourceDict_theme_beats_merged"
    subsystem   := "XAML/Styling"
    sourceFile  := "src/FerroUI.Base/controls/resource_dictionary.rs"
    sourceLines := "L182-L226"
    summary     := "Theme dictionary chain takes precedence over merged dictionaries." },
  { theoremName := "FerroLean.Xaml.resourceDict_last_merged_wins"
    subsystem   := "XAML/Styling"
    sourceFile  := "src/FerroUI.Base/controls/resource_dictionary.rs"
    sourceLines := "L182-L226"
    summary     := "Merged dictionaries resolve in reverse order so the last merged dictionary wins." }
]

private def lawsChunk8 : List LawEntry := [
  { theoremName := "FerroLean.Xaml.xaml_depth_bound_rejects_overflow"
    subsystem   := "XAML/Styling"
    sourceFile  := "external/XamlX/src/XamlX/parsers/x_document_xaml_parser.rs"
    sourceLines := "L1-L80"
    summary     := "XAML parser depth bounds (256 elements / 128 extensions) strictly reject nesting overflow." },
  { theoremName := "FerroLean.Xaml.ns_pop_push"
    subsystem   := "XAML/Styling"
    sourceFile  := "external/XamlX/src/XamlX/ast/namespace_scope.rs"
    sourceLines := "L1-L70"
    summary     := "XAML namespace scope stack pop strictly restores the previous scope." },
  { theoremName := "FerroLean.Xaml.ns_inner_shadows_outer"
    subsystem   := "XAML/Styling"
    sourceFile  := "external/XamlX/src/XamlX/ast/namespace_scope.rs"
    sourceLines := "L1-L70"
    summary     := "Inner xmlns declarations shadow outer declarations for the same prefix." },
  { theoremName := "FerroLean.Xaml.meArgs_rejects_positional_after_named"
    subsystem   := "XAML/Styling"
    sourceFile  := "external/XamlX/src/XamlX/parsers/system_xaml_markup_extension_parser/system_xaml_markup_extension_parser.rs"
    sourceLines := "L1-L120"
    summary     := "Markup extension parser forbids positional arguments after named properties." },
  { theoremName := "FerroLean.Xaml.meArgs_accepts_positional_then_named"
    subsystem   := "XAML/Styling"
    sourceFile  := "external/XamlX/src/XamlX/parsers/system_xaml_markup_extension_parser/system_xaml_markup_extension_parser.rs"
    sourceLines := "L1-L120"
    summary     := "Any sequence of positional arguments followed by named arguments is accepted." },
  { theoremName := "FerroLean.Architecture.unguarded_attach_allows_two_node_cycle"
    subsystem   := "Architecture"
    sourceFile  := "src/FerroUI.Base/visual.rs"
    sourceLines := "L1530-L1550"
    summary     := "Documents cycle-check gap: checking only parent.is_none() permits a 2-node parent cycle." },
  { theoremName := "FerroLean.Architecture.guarded_attach_rejects_two_node_cycle"
    subsystem   := "Architecture"
    sourceFile  := "src/FerroUI.Base/visual.rs"
    sourceLines := "L1530-L1550"
    summary     := "Ancestor-checked attach rejects the 2-node cycle witness." },
  { theoremName := "FerroLean.Architecture.guarded_attach_rejects_self_parent"
    subsystem   := "Architecture"
    sourceFile  := "src/FerroUI.Base/visual.rs"
    sourceLines := "L1530-L1550"
    summary     := "Ancestor-checked attach universally rejects self-parenting." },
  { theoremName := "FerroLean.Architecture.computeEffVis_eq_and_all"
    subsystem   := "Architecture"
    sourceFile  := "src/FerroUI.Base/visual.rs"
    sourceLines := "L2875-L2900"
    summary     := "Visual::is_effectively_visible equals the conjunction of visibility across all ancestors." },
  { theoremName := "FerroLean.Architecture.hidden_ancestor_hides_descendant"
    subsystem   := "Architecture"
    sourceFile  := "src/FerroUI.Base/visual.rs"
    sourceLines := "L2875-L2900"
    summary     := "Any hidden ancestor forces effective visibility of every descendant to false." }
]

private def lawsChunk9 : List LawEntry := [
  { theoremName := "FerroLean.Architecture.routingStrategies_disjoint"
    subsystem   := "Architecture"
    sourceFile  := "src/FerroUI.Base/interactivity/routed_event.rs"
    sourceLines := "L1-L50"
    summary     := "RoutingStrategies bitflags (DIRECT, TUNNEL, BUBBLE) are pairwise disjoint." },
  { theoremName := "FerroLean.Architecture.runHandlers_handled_monotone"
    subsystem   := "Architecture"
    sourceFile  := "src/FerroUI.Base/interactivity/event_route.rs"
    sourceLines := "L94-L185"
    summary     := "Once RoutedEventArgs.handled becomes true, it never reverts to false along the route." },
  { theoremName := "FerroLean.Architecture.runHandlers_skips_normal_when_handled"
    subsystem   := "Architecture"
    sourceFile  := "src/FerroUI.Base/interactivity/event_route.rs"
    sourceLines := "L140-L185"
    summary     := "Normal handlers (handledEventsToo = false) are skipped after handled = true." },
  { theoremName := "FerroLean.Architecture.runHandlers_invokes_handledEventsToo"
    subsystem   := "Architecture"
    sourceFile  := "src/FerroUI.Base/interactivity/event_route.rs"
    sourceLines := "L140-L185"
    summary     := "Handlers registered with handledEventsToo = true still execute after handled = true." },
  { theoremName := "FerroLean.Architecture.raiseRoutedEvent_direct_source_only"
    subsystem   := "Architecture"
    sourceFile  := "src/FerroUI.Base/interactivity/event_route.rs"
    sourceLines := "L140-L160"
    summary     := "DIRECT routing strategy invokes at most the single event source." },
  { theoremName := "FerroLean.Architecture.canFocus_requires_all_three"
    subsystem   := "Architecture"
    sourceFile  := "src/FerroUI.Base/input/focus_manager.rs"
    sourceLines := "L1-L100"
    summary     := "FocusManager::can_focus holds iff focusable, effectively enabled, and visible." },
  { theoremName := "FerroLean.Architecture.lcaFromPaths_symm"
    subsystem   := "Architecture"
    sourceFile  := "src/FerroUI.Base/input/pointer.rs"
    sourceLines := "L1-L120"
    summary     := "Pointer capture LCA computation is symmetric in old and new capture targets." },
  { theoremName := "FerroLean.Architecture.lcaFromPaths_self"
    subsystem   := "Architecture"
    sourceFile  := "src/FerroUI.Base/input/pointer.rs"
    sourceLines := "L1-L120"
    summary     := "LCA of a node path with itself is that node." }
]

private def lawsChunk10 : List LawEntry := [
  { theoremName := "FerroLean.Layout.roundUpToPixelGrid_ge"
    subsystem   := "Layout"
    sourceFile  := "src/FerroUI.Base/layout/layout_helper.rs"
    sourceLines := "L90-L150"
    summary     := "Ceiling pixel-grid layout rounding never shrinks below the unrounded size (zero clipping)." },
  { theoremName := "FerroLean.Layout.roundUpToPixelGrid_monotone"
    subsystem   := "Layout"
    sourceFile  := "src/FerroUI.Base/layout/layout_helper.rs"
    sourceLines := "L90-L150"
    summary     := "Ceiling pixel-grid layout rounding is monotone in input size." },
  { theoremName := "FerroLean.Xaml.style_cascade_frameType_precedence"
    subsystem   := "XAML/Styling"
    sourceFile  := "src/FerroUI.Base/styled_element.rs"
    sourceLines := "L1157-L1266"
    summary     := "Style cascade strictly orders FrameType::Style < TemplatedParentTheme < Theme within every priority." }
]

private def lawsChunk11 : List LawEntry := [
  { theoremName := "FerroLean.Shaders.srcOver_valid"
    subsystem   := "Shaders"
    sourceFile  := "src/FerroUI.Base/media/effects/custom_effect_shader.rs"
    sourceLines := "L515-L645"
    summary     := "Cross-backend Porter-Duff SourceOver preserves premultiplied alpha invariant c <= a <= 255." },
  { theoremName := "FerroLean.Shaders.srcOver_transparent_left"
    subsystem   := "Shaders"
    sourceFile  := "src/FerroUI.Base/media/effects/custom_effect_shader.rs"
    sourceLines := "L515-L645"
    summary     := "Transparent source is a left identity for SourceOver on valid premultiplied pixels." },
  { theoremName := "FerroLean.Shaders.blend_screen_multiply_demorgan"
    subsystem   := "Shaders"
    sourceFile  := "src/Quartz/FerroUI.Quartz/shaders.metal"
    sourceLines := "L155-L205"
    summary     := "W3C Screen and Multiply satisfy exact De Morgan duality Screen(a,b) = 1 - Multiply(1-a, 1-b)." },
  { theoremName := "FerroLean.Shaders.blend_overlay_hardlight_duality"
    subsystem   := "Shaders"
    sourceFile  := "src/Quartz/FerroUI.Quartz/shaders.metal"
    sourceLines := "L155-L205"
    summary     := "W3C Overlay and HardLight satisfy exact argument-swap duality Overlay(d,s) = HardLight(s,d)." },
  { theoremName := "FerroLean.Shaders.blend_separable_bounded"
    subsystem   := "Shaders"
    sourceFile  := "src/FerroUI.Base/media/effects/library/shaders.rs"
    sourceLines := "L1-L120"
    summary     := "Separable W3C blend modes preserve the [0, 255] unit channel interval." },
  { theoremName := "FerroLean.Shaders.scene3d_fsResolve_premultiplied"
    subsystem   := "Shaders"
    sourceFile  := "src/FerroUI.Rendering3D/shaders/scene3d.wgsl"
    sourceLines := "L433-L436"
    summary     := "scene3d.wgsl fs_resolve alpha = max(a, r, g, b) guarantees premultiplied output in [0, 1]." },
  { theoremName := "FerroLean.Shaders.vello_reductionFor_pos"
    subsystem   := "Shaders"
    sourceFile  := "src/Vello/FerroUI.Vello/shadow_gaussian.rs"
    sourceLines := "L1-L135"
    summary     := "Vello shadow_gaussian reduction_for(d) always returns a positive power-of-2 factor >= 1." },
  { theoremName := "FerroLean.Shaders.vello_reductionFor_satisfies_bound"
    subsystem   := "Shaders"
    sourceFile  := "src/Vello/FerroUI.Vello/shadow_gaussian.rs"
    sourceLines := "L1-L135"
    summary     := "Vello shadow_gaussian reduction_for(d) reduces deviation so d / r <= 4.0." },
  { theoremName := "FerroLean.Shaders.vello_shadow_radius_in_bounds"
    subsystem   := "Shaders"
    sourceFile  := "src/Vello/FerroUI.Vello/gpu/shadow_blur.rs"
    sourceLines := "L1-L60"
    summary     := "Vello shadow Gaussian tap radius < WEIGHTS (16) stays strictly <= 15." },
  { theoremName := "FerroLean.Shaders.std140_alignUp_dvd"
    subsystem   := "Shaders"
    sourceFile  := "src/ProGPU/FerroUI.ProGPU/effects.rs"
    sourceLines := "L253-L268"
    summary     := "ProGPU std140 uniform alignUp produces offsets divisible by alignment." }
]

private def lawsChunk12 : List LawEntry := [
  { theoremName := "FerroLean.Shaders.std140_consecutive_fields_disjoint"
    subsystem   := "Shaders"
    sourceFile  := "src/ProGPU/FerroUI.ProGPU/effects.rs"
    sourceLines := "L253-L268"
    summary     := "Consecutive std140 uniform block fields never overlap." },
  { theoremName := "FerroLean.Shaders.bt1886_srgb_junction_in_unit"
    subsystem   := "Shaders"
    sourceFile  := "src/FerroUI.Rendering3D/shaders/scene3d.wgsl"
    sourceLines := "L400-L405"
    summary     := "Cross-backend BT.1886 -> sRGB linear junction value 12.92 * 0.0031308 stays strictly inside [0, 1]." },
  { theoremName := "FerroLean.Shaders.bt1886_srgb_linear_segment_monotone"
    subsystem   := "Shaders"
    sourceFile  := "src/FerroUI.Media.Android/java/org/ferroui/media/SurfaceFrames.java"
    sourceLines := "L68-L74"
    summary     := "Cross-backend BT.1886 -> sRGB linear segment is strictly monotone." },
  { theoremName := "FerroLean.Shaders.metal_gaussian_bug_and_fix"
    subsystem   := "Shaders"
    sourceFile  := "src/Quartz/FerroUI.Quartz/shaders.metal"
    sourceLines := "L504-L518"
    summary     := "Bug proof & fix: guarding axis.z <= 0 in Quartz gaussian_pass eliminates 0/0 = NaN." },
  { theoremName := "FerroLean.Shaders.vello_skia_light_perspective_bug_and_fix"
    subsystem   := "Shaders"
    sourceFile  := "src/Vello/FerroUI.Vello/gpu/effect_passes.rs"
    sourceLines := "L165-L175"
    summary     := "Bug proof & fix: guarding abs(w) < 1e-12 in Vello/WebGL/Skia lighting prevents horizon div-by-zero." },
  { theoremName := "FerroLean.Shaders.hlsl_conic_zero_stops_underflow"
    subsystem   := "Shaders"
    sourceFile  := "src/Windows/FerroUI.Direct2D/effects.hlsl"
    sourceLines := "L88-L98"
    summary     := "Bug witness: Direct2D conic gradient with stops = 0 underflows uint stops - 1 to 0xFFFFFFFF." },
  { theoremName := "FerroLean.Shaders.hlsl_conic_duplicate_leading_stop_bug_and_fix"
    subsystem   := "Shaders"
    sourceFile  := "src/Windows/FerroUI.Direct2D/effects.hlsl"
    sourceLines := "L88-L98"
    summary     := "Bug proof & fix: adding t <= v[5].x early-out returns stop[0] for duplicate leading offsets." },
  { theoremName := "FerroLean.Shaders.customEffect_overlay_bug_and_fix"
    subsystem   := "Shaders"
    sourceFile  := "src/FerroUI.Base/media/effects/custom_effect_shader.rs"
    sourceLines := "L455-L480"
    summary     := "Bug proof & fix: enforcing min(source.rgb, source.a) in custom shader overlay preserves premul alpha." },
  { theoremName := "FerroLean.Shaders.ferroui_shader_catalog_count"
    subsystem   := "Shaders"
    sourceFile  := "formal/FerroLean/Shaders/AllShaders.lean"
    sourceLines := "L225-L275"
    summary     := "100% FerroUI shader catalog covers all 25 shader sources (5 standalone files + 20 inline modules)." },
  { theoremName := "FerroLean.Shaders.ferroui_shader_catalog_unique_and_mapped"
    subsystem   := "Shaders"
    sourceFile  := "formal/FerroLean/Shaders/AllShaders.lean"
    sourceLines := "L225-L275"
    summary     := "All 25 FerroUI shader catalog paths are unique and mapped to kernel-audited Lean theorems." }
]

private def lawsChunk13 : List LawEntry := [
  { theoremName := "FerroLean.Animation.directedProgress_bounded"
    subsystem   := "Animation"
    sourceFile  := "src/FerroUI.Base/animation/playback_direction.rs"
    sourceLines := "L1-L30"
    summary     := "PlaybackDirection folding always keeps animation progress inside [0, 1]." },
  { theoremName := "FerroLean.Animation.directedProgress_alternate_period2"
    subsystem   := "Animation"
    sourceFile  := "src/FerroUI.Base/animation/playback_direction.rs"
    sourceLines := "L1-L30"
    summary     := "Alternate and AlternateReverse playback directions have exact period 2 across iterations." },
  { theoremName := "FerroLean.Animation.fillMode_holds_end_iff"
    subsystem   := "Animation"
    sourceFile  := "src/FerroUI.Base/animation/fill_mode.rs"
    sourceLines := "L1-L25"
    summary     := "FillMode holds the final frame iff Forward or Both (bit 0 = 1)." },
  { theoremName := "FerroLean.Animation.timelineTiming_duration_bug_witness"
    subsystem   := "Animation"
    sourceFile  := "src/FerroUI.Base/animation/timeline_timing.rs"
    sourceLines := "L213-L227"
    summary     := "Bug witness: RepeatBehavior::Duration multiplied limit by duration (seconds^2), truncating 0.1s x 5s to 0.5s." },
  { theoremName := "FerroLean.Animation.timelineTiming_autoReverse_bug_always_zero"
    subsystem   := "Animation"
    sourceFile  := "src/FerroUI.Base/animation/timeline_timing.rs"
    sourceLines := "L300-L312"
    summary     := "Bug proof: auto_reverse double-flip on expiration collapses every odd half-iteration endpoint to 0." },
  { theoremName := "FerroLean.Animation.timelineTiming_autoReverse_fixed_parity"
    subsystem   := "Animation"
    sourceFile  := "src/FerroUI.Base/animation/timeline_timing.rs"
    sourceLines := "L300-L312"
    summary     := "Fixed auto_reverse expiration holds 1.0 on odd half-iterations and 0.0 on even round-trips." },
  { theoremName := "FerroLean.Animation.timeline_warp_c0_continuity_at_knots"
    subsystem   := "Animation"
    sourceFile  := "src/FerroUI.Base/animation/timeline_timing.rs"
    sourceLines := "L348-L375"
    summary     := "TimelineTiming acceleration/deceleration warp is algebraically C0-continuous at both knot boundaries." },
  { theoremName := "FerroLean.Animation.bounceEase_exact_c0_continuity_and_endpoints"
    subsystem   := "Animation"
    sourceFile  := "src/FerroUI.Base/animation/utils/bounce_ease_utils.rs"
    sourceLines := "L1-L40"
    summary     := "BounceEaseUtils::bounce satisfies exact rational C0 continuity at 4/11, 8/11, 9/10 and endpoints 0, 1." },
  { theoremName := "FerroLean.Animation.quadInOut_symmetric"
    subsystem   := "Animation"
    sourceFile  := "src/FerroUI.Base/animation/easings/quadratic_ease_in_out.rs"
    sourceLines := "L1-L30"
    summary     := "QuadraticEaseInOut satisfies exact point symmetry easeInOut(1 - p) = 1 - easeInOut(p)." },
  { theoremName := "FerroLean.Animation.exponentialEaseInOut_unguarded_endpoints_violated"
    subsystem   := "Animation"
    sourceFile  := "src/FerroUI.Base/animation/easings/exponential_ease_in_out.rs"
    sourceLines := "L16-L24"
    summary     := "Bug witness: unguarded ExponentialEaseInOut yields 1/2048 at p=0 and 2047/2048 at p=1." }
]

private def lawsChunk14 : List LawEntry := [
  { theoremName := "FerroLean.Animation.gradientBrushAnimator_empty_stops_unsafe"
    subsystem   := "Animation"
    sourceFile  := "src/FerroUI.Base/animation/animators/gradient_brush_animator.rs"
    sourceLines := "L147-L164"
    summary     := "Bug witness: GradientBrushAnimator::interpolate_stops panics on empty stop lists without guard." },
  { theoremName := "FerroLean.Input.hitLt_eq_paintLt_swap"
    subsystem   := "Input"
    sourceFile  := "src/FerroUI.Base/visual_tree/visual_extensions.rs"
    sourceLines := "L492-L497"
    summary     := "Hit-test Z-order sort is the exact reverse of paint Z-order." },
  { theoremName := "FerroLean.Input.paintLt_trans"
    subsystem   := "Input"
    sourceFile  := "src/FerroUI.Base/visual_tree/visual_extensions.rs"
    sourceLines := "L492-L497"
    summary     := "Z-order (zIndex, childIndex) comparator is transitive (strict total order)." },
  { theoremName := "FerroLean.Input.transform_to_visual_bug_counterexample"
    subsystem   := "Input"
    sourceFile  := "src/FerroUI.Base/visual_tree/visual_extensions.rs"
    sourceLines := "L522-L539"
    summary     := "Critical bug witness: reversed that_offset_inverted * this_offset gives 110 instead of 70 under RTL mirror." },
  { theoremName := "FerroLean.Input.transform_to_visual_fixed_sound"
    subsystem   := "Input"
    sourceFile  := "src/FerroUI.Base/visual_tree/visual_extensions.rs"
    sourceLines := "L522-L539"
    summary     := "Fixed this_offset * that_offset_inverted universally satisfies exact common-ancestor coordinate invariance." },
  { theoremName := "FerroLean.Input.hitTest_invisible_blocks_all"
    subsystem   := "Input"
    sourceFile  := "src/FerroUI.Base/rendering/managed_hit_tester.rs"
    sourceLines := "L35-L105"
    summary     := "Invisible visuals prune both self and subtree hits in ManagedHitTester." },
  { theoremName := "FerroLean.Input.hitTest_clip_blocks_outside"
    subsystem   := "Input"
    sourceFile  := "src/FerroUI.Base/rendering/managed_hit_tester.rs"
    sourceLines := "L35-L105"
    summary     := "ClipToBounds prevents points outside local bounds from hitting self or descendants." },
  { theoremName := "FerroLean.Input.pointerCapture_preserves_wf"
    subsystem   := "Input"
    sourceFile  := "src/FerroUI.Base/input/pointer.rs"
    sourceLines := "L130-L282"
    summary     := "Pointer::capture_core preserves the disposal/capture well-formedness invariant across all transitions." },
  { theoremName := "FerroLean.Input.pointerCapture_handled_preserves_state"
    subsystem   := "Input"
    sourceFile  := "src/FerroUI.Base/input/pointer.rs"
    sourceLines := "L150-L230"
    summary     := "Canceling PointerCaptureChanging preserves the existing pointer capture unchanged." },
  { theoremName := "FerroLean.Input.tabNavigation_focused_element_dead_branch"
    subsystem   := "Input"
    sourceFile  := "src/FerroUI.Base/input/navigation/tab_navigation.rs"
    sourceLines := "L200-L208"
    summary     := "Bug proof: TabNavigation::focused_element checks p && !(p || q), which is tautologically false." }
]

private def lawsChunk15 : List LawEntry := [
  { theoremName := "FerroLean.Virtualization.coerceOffset_bounds"
    subsystem   := "Virtualization"
    sourceFile  := "src/FerroUI.Controls/scroll_viewer.rs"
    sourceLines := "L1113-L1138"
    summary     := "ScrollViewer::coerce_offset always clamps offsets into [0, max(extent - viewport, 0)]." },
  { theoremName := "FerroLean.Virtualization.coerceOffset_idempotent"
    subsystem   := "Virtualization"
    sourceFile  := "src/FerroUI.Controls/scroll_viewer.rs"
    sourceLines := "L1113-L1138"
    summary     := "ScrollViewer::coerce_offset is idempotent." },
  { theoremName := "FerroLean.Virtualization.coerceOffset_degenerate_extent"
    subsystem   := "Virtualization"
    sourceFile  := "src/FerroUI.Controls/scroll_viewer.rs"
    sourceLines := "L1113-L1138"
    summary     := "When extent <= viewport (including negative extent), coerce_offset always produces 0." },
  { theoremName := "FerroLean.Virtualization.applyZoom_focal_point_invariant"
    subsystem   := "Virtualization"
    sourceFile  := "src/FerroUI.Controls/primitives/scroll_presenter.rs"
    sourceLines := "L1224-L1233"
    summary     := "ScrollPresenter::apply_zoom keeps the content point under the zoom anchor strictly stationary." },
  { theoremName := "FerroLean.Virtualization.extendedViewport_containment_and_width"
    subsystem   := "Virtualization"
    sourceFile  := "src/FerroUI.Controls/virtualizing_stack_panel.rs"
    sourceLines := "L1802-L1849"
    summary     := "VirtualizingStackPanel extended viewport preserves exact containment and constant buffer-redistribution width." },
  { theoremName := "FerroLean.Virtualization.realizedStack_itemsReplaced_bug_witness"
    subsystem   := "Virtualization"
    sourceFile  := "src/FerroUI.Controls/utils/realized_stack_elements.rs"
    sourceLines := "L323-L344"
    summary     := "Bug witness: items_replaced skipped partial head overlaps when index < first_index." },
  { theoremName := "FerroLean.Virtualization.realizedStack_itemsReplaced_fixed_exact"
    subsystem   := "Virtualization"
    sourceFile  := "src/FerroUI.Controls/utils/realized_stack_elements.rs"
    sourceLines := "L323-L344"
    summary     := "Fixed items_replaced with start_index.max(0) replaces the exact intersection [index, index+count) cap [first, first+len)." },
  { theoremName := "FerroLean.Virtualization.virtualizingStack_anchor_tautology_vs_viewport"
    subsystem   := "Virtualization"
    sourceFile  := "src/FerroUI.Controls/virtualizing_stack_panel.rs"
    sourceLines := "L1373-L1405"
    summary     := "Bug proof: checking u <= anchor_u after u := anchor_u is a tautology diverging from u <= viewport_u_start." },
  { theoremName := "FerroLean.Virtualization.regularSnap_bug_witness"
    subsystem   := "Virtualization"
    sourceFile  := "src/FerroUI.Controls/presenters/scroll_content_presenter.rs"
    sourceLines := "L1555-L1605"
    summary     := "Bug witness: regular snap point fails to subtract snap_offset, snapping 101 to 200 instead of 100." },
  { theoremName := "FerroLean.Virtualization.regularSnap_fixed_brackets"
    subsystem   := "Virtualization"
    sourceFile  := "src/FerroUI.Controls/presenters/scroll_content_presenter.rs"
    sourceLines := "L1555-L1605"
    summary     := "Fixed regular snap floor((est - offset)/step)*step + offset universally brackets prev <= est < prev + step." }
]

private def lawsChunk16 : List LawEntry := [
  { theoremName := "FerroLean.Media.affMat_mul_assoc"
    subsystem   := "Media"
    sourceFile  := "src/FerroUI.Base/matrix.rs"
    sourceLines := "L355-L372"
    summary     := "2D affine Matrix multiplication is strictly associative." },
  { theoremName := "FerroLean.Media.affMat_det_mul"
    subsystem   := "Media"
    sourceFile  := "src/FerroUI.Base/matrix.rs"
    sourceLines := "L190-L195"
    summary     := "Matrix determinant is strictly multiplicative: det(A * B) = det(A) * det(B)." },
  { theoremName := "FerroLean.Media.affMat_mul_adj_exact"
    subsystem   := "Media"
    sourceFile  := "src/FerroUI.Base/matrix.rs"
    sourceLines := "L237-L257"
    summary     := "Exact 2D affine adjugate satisfies M * adj(M) = det(M) * I for all matrices." },
  { theoremName := "FerroLean.Media.affMat_action_homomorphism"
    subsystem   := "Media"
    sourceFile  := "src/FerroUI.Base/matrix.rs"
    sourceLines := "L199-L221"
    summary     := "Row-vector point transform satisfies (A * B).transform(p) = B.transform(A.transform(p))." },
  { theoremName := "FerroLean.Media.winuiEdgeKeypoints_ordered"
    subsystem   := "Media"
    sourceFile  := "src/FerroUI.Base/media/geometry_builder.rs"
    sourceLines := "L313-L381"
    summary     := "WinUI rounded-corner adjacent edge split always maintains 0 <= k1 <= k2 <= L with zero div-by-0." },
  { theoremName := "FerroLean.Media.roundedRect_css_scale_fits"
    subsystem   := "Media"
    sourceFile  := "src/FerroUI.Base/rounded_rect.rs"
    sourceLines := "L193-L211"
    summary     := "CSS proportional RoundedRect corner scaling ensures (tl + tr) * scale <= width." },
  { theoremName := "FerroLean.Media.colorMatrix_weights_sum_unity"
    subsystem   := "Media"
    sourceFile  := "src/FerroUI.Base/media/color_matrix.rs"
    sourceLines := "L1-L60"
    summary     := "ColorMatrix luminance, saturation(0), and grayscale RGB weights all sum exactly to 1.0." },
  { theoremName := "FerroLean.Media.colorMatrix_applyPremul_valid"
    subsystem   := "Media"
    sourceFile  := "src/FerroUI.Base/media/color_matrix.rs"
    sourceLines := "L1-L340"
    summary     := "ColorMatrix::apply_premultiplied universally satisfies 0 <= r,g,b <= a <= 255." },
  { theoremName := "FerroLean.Media.drawingContext_push_pop_roundtrip"
    subsystem   := "Media"
    sourceFile  := "src/FerroUI.Base/media/drawing_context.rs"
    sourceLines := "L436-L472"
    summary     := "DrawingContext PushedState LIFO push followed by matching pop restores exact stack depth." },
  { theoremName := "FerroLean.Media.drawingContext_out_of_order_pop_rejected"
    subsystem   := "Media"
    sourceFile  := "src/FerroUI.Base/media/drawing_context.rs"
    sourceLines := "L436-L472"
    summary     := "DrawingContext rejects out-of-order PushedState pops." }
]

private def lawsChunk17 : List LawEntry := [
  { theoremName := "FerroLean.Text.utf16_surrogate_bijection"
    subsystem   := "Text/Unicode"
    sourceFile  := "src/FerroUI.Base/media/text_formatting/unicode/codepoint.rs"
    sourceLines := "L1-L160"
    summary     := "Astral Unicode scalars [0x10000, 0x10FFFF] map bijectively to UTF-16 high/low surrogate pairs." },
  { theoremName := "FerroLean.Text.scalar_utf8_utf16_bounds"
    subsystem   := "Text/Unicode"
    sourceFile  := "src/FerroUI.Wayland/wayland_text_utils.rs"
    sourceLines := "L1-L90"
    summary     := "For every Unicode scalar, utf16_len <= utf8_len <= 3 * utf16_len." },
  { theoremName := "FerroLean.Text.char_offset_end_of_string_total"
    subsystem   := "Text/Unicode"
    sourceFile  := "src/FerroUI.Base/media/text_formatting/unicode/utf16_utils.rs"
    sourceLines := "L11-L35"
    summary     := "Utf16Utils::character_offset_to_string_offset handles off == char_count(s) totally returning total UTF-16 length." },
  { theoremName := "FerroLean.Text.text_range_normalize_ordered"
    subsystem   := "Text/Unicode"
    sourceFile  := "src/FerroUI.Controls/documents/text_position.rs"
    sourceLines := "L1-L120"
    summary     := "TextRange::normalize always produces lo <= hi." },
  { theoremName := "FerroLean.Text.text_range_intersect_comm"
    subsystem   := "Text/Unicode"
    sourceFile  := "src/FerroUI.Controls/documents/text_position.rs"
    sourceLines := "L1-L120"
    summary     := "TextRange intersection is commutative." },
  { theoremName := "FerroLean.Text.text_range_split_conserves_len"
    subsystem   := "Text/Unicode"
    sourceFile  := "src/FerroUI.Controls/documents/text_position.rs"
    sourceLines := "L1-L120"
    summary     := "Splitting a TextRange at any point conserves total length and contiguous midpoint." },
  { theoremName := "FerroLean.Text.character_hit_boundary_equiv"
    subsystem   := "Text/Unicode"
    sourceFile  := "src/FerroUI.Base/media/character_hit.rs"
    sourceLines := "L1-L60"
    summary     := "CharacterHit trailing edge of cluster [c, c+len) equals leading edge of cluster [c+len, ...)." },
  { theoremName := "FerroLean.Text.bidi_x9_removes_boundary_neutral"
    subsystem   := "Text/Unicode"
    sourceFile  := "src/FerroUI.Base/media/text_formatting/unicode/bidi_algorithm.rs"
    sourceLines := "L540-L565"
    summary     := "UAX #9 Rule X9 includes BoundaryNeutral (ZWJ/ZWNJ/ZWSP/BOM/SHY) in the removal set." },
  { theoremName := "FerroLean.Text.bidi_eol_preserves_rtl_para_level"
    subsystem   := "Text/Unicode"
    sourceFile  := "src/FerroUI.Base/media/text_formatting/unicode/bidi_algorithm.rs"
    sourceLines := "L155-L175"
    summary     := "UAX #9 Rule L1 resolves TextEndOfLine to paragraph embedding level (1 in RTL, 0 in LTR)." },
  { theoremName := "FerroLean.Text.bidi_implicit_bounded_126"
    subsystem   := "Text/Unicode"
    sourceFile  := "src/FerroUI.Base/media/text_formatting/unicode/bidi_algorithm.rs"
    sourceLines := "L1-L120"
    summary     := "UAX #9 implicit level resolution from explicit level <= 125 stays <= 126." },
  { theoremName := "FerroLean.Text.bidi_l2_reverse_involutive"
    subsystem   := "Text/Unicode"
    sourceFile  := "src/FerroUI.Base/media/text_formatting/unicode/bidi_algorithm.rs"
    sourceLines := "L1-L150"
    summary     := "UAX #9 Rule L2 visual segment reversal is an exact length-preserving involution." },
  { theoremName := "FerroLean.Text.line_break_measure_no_underflow"
    subsystem   := "Text/Unicode"
    sourceFile  := "src/FerroUI.Base/media/text_formatting/unicode/line_break_enumerator.rs"
    sourceLines := "L110-L125"
    summary     := "Clamping position_measure to [shift, position_wrap] guarantees shift <= measure <= wrap with zero underflow." },
  { theoremName := "FerroLean.Text.with_bidi_level_preserves_order"
    subsystem   := "Text/Layout"
    sourceFile  := "src/FerroUI.Base/media/text_formatting/shaped_buffer.rs"
    sourceLines := "L747-L775"
    summary     := "Reversing ShapedBuffer glyph_infos when bidi parity flips preserves cluster monotonicity and glyph count." },
  { theoremName := "FerroLean.Text.zero_glyph_split_conserves_len"
    subsystem   := "Text/Layout"
    sourceFile  := "src/FerroUI.Base/media/text_formatting/shaped_buffer.rs"
    sourceLines := "L860-L955"
    summary     := "Splitting a 0-glyph ShapedBuffer of length n at k <= n conserves k + (n - k) = n safely." }
]

private def lawsChunk18 : List LawEntry := [
  { theoremName := "FerroLean.Text.drawable_measure_strict_progress"
    subsystem   := "Text/Layout"
    sourceFile  := "src/FerroUI.Base/media/text_formatting/text_formatter_impl.rs"
    sourceLines := "L715-L735"
    summary     := "Admitting an oversized leading DrawableTextRun guarantees measured_length > 0, proving TextLayout termination." },
  { theoremName := "FerroLean.Text.caret_rect_width_nonneg"
    subsystem   := "Text/Layout"
    sourceFile  := "src/FerroUI.Base/media/text_formatting/text_layout.rs"
    sourceLines := "L800-L820"
    summary     := "HitTestTextPosition caret rectangle width is universally non-negative for both LTR and RTL runs." },
  { theoremName := "FerroLean.Text.truncated_line_excluded_from_source_length"
    subsystem   := "Text/Layout"
    sourceFile  := "src/FerroUI.Base/media/text_formatting/text_layout.rs"
    sourceLines := "L1095-L1130"
    summary     := "Lines rejected by max_height or max_lines never inflate TextLayout::text_source_length." },
  { theoremName := "FerroLean.Text.ellipsis_exact_fit_word_retained"
    subsystem   := "Text/Layout"
    sourceFile  := "src/FerroUI.Base/media/text_formatting/text_ellipsis_helper.rs"
    sourceLines := "L50-L70"
    summary     := "Word-boundary ellipsis retains a word whose break position equals measured_length exactly." },
  { theoremName := "FerroLean.Text.font_metric_symm"
    subsystem   := "Text/Fonts"
    sourceFile  := "src/FerroUI.Base/media/fonts/font_collection_base.rs"
    sourceLines := "L1470-L1585"
    summary     := "Font stretch/weight L1 distance metric is symmetric." },
  { theoremName := "FerroLean.Text.font_metric_zero_iff"
    subsystem   := "Text/Fonts"
    sourceFile  := "src/FerroUI.Base/media/fonts/font_collection_base.rs"
    sourceLines := "L1470-L1585"
    summary     := "Font stretch/weight L1 distance vanishes iff candidate equals requested value." },
  { theoremName := "FerroLean.Text.pickNearest_optimal"
    subsystem   := "Text/Fonts"
    sourceFile  := "src/FerroUI.Base/media/fonts/font_collection_base.rs"
    sourceLines := "L1470-L1585"
    summary     := "Nearest-candidate selection over [1..9] stretch and [1..1000] weight always finds the globally closest face." },
  { theoremName := "FerroLean.Text.plain_ascii_rejects_kerx_and_trak"
    subsystem   := "Text/Backends"
    sourceFile  := "src/HarfBuzz/FerroUI.HarfBuzz/harf_buzz_text_shaper.rs"
    sourceLines := "L348-L365"
    summary     := "PlainAsciiTable fast path rejects AAT kerx and trak tables to preserve macOS system font shaping parity." },
  { theoremName := "FerroLean.Text.glyph_run_offset_preserves_width"
    subsystem   := "Text/Backends"
    sourceFile  := "src/Skia/FerroUI.Skia/glyph_run_impl.rs"
    sourceLines := "L155-L175"
    summary     := "Including glyph_offset in ink bounds translates [minX, maxX] rigidly preserving exact width." },
  { theoremName := "FerroLean.Text.doc_total_length_append_para"
    subsystem   := "Text/Controls"
    sourceFile  := "src/FerroUI.Controls/documents/rich_text_document.rs"
    sourceLines := "L1-L180"
    summary     := "Appending a paragraph of length k to a non-empty RichTextDocument adds exact k + 1 UTF-16 code units." },
  { theoremName := "FerroLean.Text.doc_map_position_monotone"
    subsystem   := "Text/Controls"
    sourceFile  := "src/FerroUI.Controls/documents/rich_text_document.rs"
    sourceLines := "L1-L180"
    summary     := "DocumentTextChange::map_position is order-preserving for any fixed gravity." },
  { theoremName := "FerroLean.Text.password_select_word_isolates_secret"
    subsystem   := "Text/Controls"
    sourceFile  := "src/FerroUI.Controls/text_box.rs"
    sourceLines := "L2575-L2597"
    summary     := "TextBox::select_word in password mode always returns (0, textLen), leaking zero secret word boundaries." },
  { theoremName := "FerroLean.Text.max_length_truncate_bounded"
    subsystem   := "Text/Controls"
    sourceFile  := "src/FerroUI.Controls/text_box.rs"
    sourceLines := "L2345-L2375"
    summary     := "Surrogate-safe max_length UTF-16 truncation stays <= max_length without splitting surrogate pairs." },
  { theoremName := "FerroLean.Text.line_content_end_reachable"
    subsystem   := "Text/Controls"
    sourceFile  := "src/FerroUI.Controls/presenters/text_presenter.rs"
    sourceLines := "L1410-L1430"
    summary     := "TextPresenter line-content-end guard (caret + new_line_len == first + line_len) is reachable for new_line_len <= line_len." }
]

private def lawsChunk19 : List LawEntry := [
  { theoremName := "FerroLean.Text.evict_to_limit_bounded"
    subsystem   := "Text/Controls"
    sourceFile  := "src/FerroUI.Controls/utils/undo_redo_helper.rs"
    sourceLines := "L190-L210"
    summary     := "Looping undo/redo eviction enforces stack length <= limit after lowering undo_limit." },
  { theoremName := "FerroLean.Text.pretext_slice_preserves_first_x_offset"
    subsystem   := "Text/Pretext"
    sourceFile  := "src/Pretext/FerroUI.Pretext/pretext_layout_shaping.rs"
    sourceLines := "L435-L465"
    summary     := "Pretext slice_shaped_run origin (first.x - first.x_offset, 0) preserves first glyph x_offset and baseline y." },
  { theoremName := "FerroLean.Text.svg_end_anchor_preserves_first_dx"
    subsystem   := "Text/Svg"
    sourceFile  := "src/FerroUI.Svg/text_layout.rs"
    sourceLines := "L120-L145"
    summary     := "Excluding runs[start].dx from SVG chunk width preserves first-run dx shift under text-anchor=end/middle." },
  { theoremName := "FerroLean.Text.core_text_range_always_ordered"
    subsystem   := "Text/IME"
    sourceFile  := "src/Windows/FerroUI.WinUI/win_ui_text_input_method.rs"
    sourceLines := "L280-L330"
    summary     := "Normalizing directed FerroUI TextSelection to CoreTextRange guarantees StartCaretPosition <= EndCaretPosition <= len." },
  { theoremName := "FerroLean.Text.rope_metrics_empty_left"
    subsystem   := "Text/EditCore"
    sourceFile  := "src/FerroUI.Edit.Core/utils/rope.rs"
    sourceLines := "L1-L160"
    summary     := "RopeMetrics.empty is a left identity for Utf16Rope CRLF/surrogate-fusing combine." },
  { theoremName := "FerroLean.Text.rope_metrics_empty_right"
    subsystem   := "Text/EditCore"
    sourceFile  := "src/FerroUI.Edit.Core/utils/rope.rs"
    sourceLines := "L1-L160"
    summary     := "RopeMetrics.empty is a right identity for valid Utf16Rope metrics." },
  { theoremName := "FerroLean.Text.rope_metrics_combine_assoc"
    subsystem   := "Text/EditCore"
    sourceFile  := "src/FerroUI.Edit.Core/utils/rope.rs"
    sourceLines := "L1-L160"
    summary     := "Utf16Rope CRLF + surrogate-pair seam-fusing RopeMetrics.combine is associative across all AVL rotations." },
  { theoremName := "FerroLean.Text.line_manager_split_conserves_length"
    subsystem   := "Text/EditCore"
    sourceFile  := "src/FerroUI.Edit.Core/document/line_manager.rs"
    sourceLines := "L1-L180"
    summary     := "Splitting LineManager lines at any index strictly conserves total document UTF-16 length." },
  { theoremName := "FerroLean.Text.atomic_crlf_delim_exact"
    subsystem   := "Text/EditCore"
    sourceFile  := "src/FerroUI.Edit.Core/document/line_manager.rs"
    sourceLines := "L180-L320"
    summary     := "Atomic CRLF delimiter length is <= 2 and equals 2 iff paired CR followed by LF." },
  { theoremName := "FerroLean.Text.offset_change_entry_monotone"
    subsystem   := "Text/EditCore"
    sourceFile  := "src/FerroUI.Edit.Core/document/offset_change_map.rs"
    sourceLines := "L1-L160"
    summary     := "OffsetChangeMapEntry::get_new_offset is monotone for any fixed AnchorMovementType." },
  { theoremName := "FerroLean.Text.offset_change_before_le_after"
    subsystem   := "Text/EditCore"
    sourceFile  := "src/FerroUI.Edit.Core/document/offset_change_map.rs"
    sourceLines := "L1-L160"
    summary     := "OffsetChangeMap pointwise ordering: BeforeInsertion <= AfterInsertion for all offsets." },
  { theoremName := "FerroLean.Text.offset_change_outside_invertible"
    subsystem   := "Text/EditCore"
    sourceFile  := "src/FerroUI.Edit.Core/document/offset_change_map.rs"
    sourceLines := "L1-L160"
    summary     := "OffsetChangeMap inversion recovers exact pre-edit offsets outside the edited span." },
  { theoremName := "FerroLean.Text.anchor_tree_lazy_shift_preserves_order"
    subsystem   := "Text/EditCore"
    sourceFile  := "src/FerroUI.Edit.Core/document/text_anchor_tree.rs"
    sourceLines := "L1-L180"
    summary     := "TextAnchorTree lazy subtree shift preserves BST offset ordering." },
  { theoremName := "FerroLean.Text.segment_touches_symm"
    subsystem   := "Text/EditCore"
    sourceFile  := "src/FerroUI.Edit.Core/document/text_segment_collection.rs"
    sourceLines := "L1-L200"
    summary     := "TextSegmentCollection closed touching interval overlap predicate is symmetric." }
]

private def lawsChunk20 : List LawEntry := [
  { theoremName := "FerroLean.Text.canonical_edit_insert_before_replace"
    subsystem   := "Text/EditCore"
    sourceFile  := "src/FerroUI.Edit.Core/document/text_document.rs"
    sourceLines := "L958-L980"
    summary     := "Sorting batch edits by (offset, length) places zero-length inserts before non-empty replacements at the same offset." },
  { theoremName := "FerroLean.Text.checked_add_u32_no_wrap"
    subsystem   := "Text/WebFonts"
    sourceFile  := "src/FerroUI.Fonts.Web.Core/sfnt/tables.rs"
    sourceLines := "L220-L385"
    summary     := "Checked 32-bit/wasm32 addition prevents wraparound on untrusted SFNT/IFT table offsets." },
  { theoremName := "FerroLean.Text.checked_mul_u32_no_wrap"
    subsystem   := "Text/WebFonts"
    sourceFile  := "src/FerroUI.Fonts.Web.Core/ift/patch.rs"
    sourceLines := "L280-L390"
    summary     := "Checked 32-bit/wasm32 multiplication prevents wraparound on untrusted fvar/gvar/IFT table counts." },
  { theoremName := "FerroLean.Text.sfnt_checksum_adjustment_exact"
    subsystem   := "Text/WebFonts"
    sourceFile  := "src/FerroUI.Fonts.Web.Core/sfnt/mod.rs"
    sourceLines := "L1-L200"
    summary     := "SFNT assembly head.checkSumAdjustment yields exact OpenType magic 0xB1B0AFBA mod 2^32." },
  { theoremName := "FerroLean.Text.woff2_sanitize_face_index_zero"
    subsystem   := "Text/WebFonts"
    sourceFile  := "src/FerroUI.Fonts.Web.Core/decoder.rs"
    sourceLines := "L94-L102"
    summary     := "Post-WOFF2 single-face extraction passes face_index = 0 to Sanitizer::new." },
  { theoremName := "FerroLean.Text.ift_sparse_max_spans_fit_u64"
    subsystem   := "Text/WebFonts"
    sourceFile  := "src/FerroUI.Fonts.Web.Core/ift/sparse.rs"
    sourceLines := "L1-L94"
    summary     := "All 4 W3C IFT sparse bitset branch/height spans (2^31, 4^16, 8^11, 32^7) fit strictly inside u64." },
  { theoremName := "FerroLean.Text.ift_remove_entry_marks_all_matches"
    subsystem   := "Text/WebFonts"
    sourceFile  := "src/FerroUI.Fonts.Web.Core/ift/map.rs"
    sourceLines := "L338-L355"
    summary     := "W3C IFT PatchMap::remove_entry marks every entry matching the applied URL as IGNORED." },
  { theoremName := "FerroLean.Text.unicode_wildcard_valid_bounds"
    subsystem   := "Text/WebFonts"
    sourceFile  := "src/FerroUI.Fonts.Web.Core/css/unicode_range.rs"
    sourceLines := "L1-L130"
    summary     := "CSS unicode-range wildcard expansion satisfies lo <= hi <= 0x10FFFF whenever lo <= 0x10FFFF." },
  { theoremName := "FerroLean.Text.css_negative_oblique_preserves_italic"
    subsystem   := "Text/WebFonts"
    sourceFile  := "src/FerroUI.Fonts.Web.Core/matching.rs"
    sourceLines := "L160-L185"
    summary     := "Negative oblique CSS Fonts 4 matching mirrors Axis::Oblique while keeping Axis::Italic unmirrored." },
  { theoremName := "FerroLean.Text.css_normalized_defaults_equiv"
    subsystem   := "Text/WebFonts"
    sourceFile  := "src/FerroUI.Fonts.Web.Core/matching.rs"
    sourceLines := "L220-L245"
    summary     := "CSS composite-face descriptor normalization equates omitted/auto weight (400..400) and width (100..100)." },
  { theoremName := "FerroLean.Text.font_face_set_clear_retains_css_loading"
    subsystem   := "Text/WebFonts"
    sourceFile  := "src/FerroUI.Fonts.Web.Core/loading.rs"
    sourceLines := "L190-L215"
    summary     := "FontFaceSetState::clear retains CSS-connected faces currently in the loading set." },
  { theoremName := "FerroLean.Text.font_face_set_clear_drops_non_css_loading"
    subsystem   := "Text/WebFonts"
    sourceFile  := "src/FerroUI.Fonts.Web.Core/loading.rs"
    sourceLines := "L190-L215"
    summary     := "FontFaceSetState::clear drops non-CSS-connected script-added loading faces." },
  { theoremName := "FerroLean.Text.ferroui_text_catalog_count"
    subsystem   := "Text/Catalog"
    sourceFile  := "formal/FerroLean/Text/TextStackCatalog.lean"
    sourceLines := "L1-L220"
    summary     := "100% FerroUI text-stack catalog enumerates all 48 implementation units across all 19 implementations (884 files)." },
  { theoremName := "FerroLean.Text.ferroui_text_catalog_unique_paths"
    subsystem   := "Text/Catalog"
    sourceFile  := "formal/FerroLean/Text/TextStackCatalog.lean"
    sourceLines := "L1-L220"
    summary     := "All 48 FerroUI text-stack catalog entries have strictly unique paths (O(N) sorted proof)." },
  { theoremName := "FerroLean.Text.ferroui_text_catalog_all_valid"
    subsystem   := "Text/Catalog"
    sourceFile  := "formal/FerroLean/Text/TextStackCatalog.lean"
    sourceLines := "L1-L220"
    summary     := "Every FerroUI text-stack unit has non-empty path, positive live file count, and audited primary law." },
  { theoremName := "FerroLean.Text.ferroui_text_catalog_covers_all_implementations"
    subsystem   := "Text/Catalog"
    sourceFile  := "formal/FerroLean/Text/TextStackCatalog.lean"
    sourceLines := "L1-L220"
    summary     := "Every one of FerroUI's 19 text implementations is covered by the machine-checked text-stack catalog." }
]

private def lawsChunk21 : List LawEntry := [
  { theoremName := "FerroLean.Controls.dock_resizer_conserves_sum_and_bounds"
    subsystem   := "Dock/ProportionalStackPanel"
    sourceFile  := "src/Dock/FerroDock.Controls.ProportionalStackPanel/internal/proportion_resizer.rs"
    sourceLines := "L1-L90"
    summary     := "ProportionalStackPanel resizer conserves target + neighbor sum while respecting feasible min/max bounds." },
  { theoremName := "FerroLean.Controls.dock_safe_clamp_never_inverts"
    subsystem   := "Dock/ProportionalStackPanel"
    sourceFile  := "src/Dock/FerroDock.Controls.ProportionalStackPanel/internal/proportion_constraint_handler.rs"
    sourceLines := "L17-L35"
    summary     := "Reconciling maxProp >= minProp prevents layout panic when MinWidth > MaxWidth." },
  { theoremName := "FerroLean.Controls.dock_single_pass_conserves_pixels"
    subsystem   := "Dock/ProportionalStackPanel"
    sourceFile  := "src/Dock/FerroDock.Controls.ProportionalStackPanel/proportional_stack_panel.rs"
    sourceLines := "L235-L295"
    summary     := "Single-pass fractional error diffusion conserves total available pixels without double-mutation drift." },
  { theoremName := "FerroLean.Controls.dock_cleanup_splitters_sound"
    subsystem   := "Dock/Model"
    sourceFile  := "src/Dock/FerroDock.Model/factory_base_collection.rs"
    sourceLines := "L1-L120"
    summary     := "cleanup_orphaned_splitters removes leading, trailing, and duplicate splitters while preserving dockables." },
  { theoremName := "FerroLean.Controls.dock_capability_override_dominates"
    subsystem   := "Dock/Model"
    sourceFile  := "src/Dock/FerroDock.Model/dock_capability_resolver.rs"
    sourceLines := "L1-L80"
    summary     := "4-tier DockCapabilityResolver lattice guarantees DockableOverride dominates Dock/Root/Base." },
  { theoremName := "FerroLean.Controls.tdg_index_path_inline_roundtrip"
    subsystem   := "TreeDataGrid/Core"
    sourceFile  := "src/TreeDataGrid/FerroUI.TreeDataGrid.Core/index_path.rs"
    sourceLines := "L1-L90"
    summary     := "TreeDataGrid IndexPath inline (index + 1) encoding bijectively roundtrips single-element paths." },
  { theoremName := "FerroLean.Controls.tdg_descendants_bounded"
    subsystem   := "TreeDataGrid/Core"
    sourceFile  := "src/TreeDataGrid/FerroUI.TreeDataGrid.Core/models/hierarchical_rows.rs"
    sourceLines := "L1-L120"
    summary     := "HierarchicalRows descendant scan is bounded by the remaining flattened row list length." },
  { theoremName := "FerroLean.Controls.tdg_index_range_canonical_ordered"
    subsystem   := "TreeDataGrid/Selection"
    sourceFile  := "src/TreeDataGrid/FerroUI.TreeDataGrid.Core/selection/index_range.rs"
    sourceLines := "L1-L80"
    summary     := "Canonical IndexRange normalization swaps inverted endpoints so begin <= end always holds." },
  { theoremName := "FerroLean.Controls.tdg_items_replaced_overlap_captured"
    subsystem   := "TreeDataGrid/Controls"
    sourceFile  := "src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/primitives/realized_stack_elements.rs"
    sourceLines := "L596-L620"
    summary     := "Clamping items_replaced start_index >= 0 ensures partial-overlap batch replacements recycle stale realized rows." },
  { theoremName := "FerroLean.Controls.tdg_cell_range_end_in_bounds"
    subsystem   := "TreeDataGrid/Selection"
    sourceFile  := "src/TreeDataGrid/FerroUI.TreeDataGrid.Core/selection/tree_data_grid_cell_selection_model.rs"
    sourceLines := "L1-L90"
    summary     := "Cell selection signed range end clamping always stays within [0, max(0, size - 1)]." }
]

private def lawsChunk22 : List LawEntry := [
  { theoremName := "FerroLean.Controls.tdg_map_moved_index_forward_roundtrip"
    subsystem   := "TreeDataGrid/Controls"
    sourceFile  := "src/TreeDataGrid/FerroUI.Controls.TreeDataGrid/primitives/realized_stack_elements.rs"
    sourceLines := "L1-L120"
    summary     := "RealizedStackElements map_moved_index is a bijection reversed by moving back from newIdx to oldIdx." },
  { theoremName := "FerroLean.Controls.behaviors_drag_effects_never_none"
    subsystem   := "Behaviors/DragAndDrop"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.DragAndDrop/context_drag_behavior_base.rs"
    sourceLines := "L1-L90"
    summary     := "ContextDragBehaviorBase modifier precedence (Alt > Shift > Ctrl > Move) never yields NONE." },
  { theoremName := "FerroLean.Controls.behaviors_data_trigger_idempotent"
    subsystem   := "Behaviors/Interactions"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions/core/data_trigger_behavior.rs"
    sourceLines := "L1-L90"
    summary     := "DataTriggerBehavior revert-on-false state machine is idempotent on repeated equal condition evaluations." },
  { theoremName := "FerroLean.Controls.controls_selection_coerce_range_in_bounds"
    subsystem   := "Controls/Selection"
    sourceFile  := "src/FerroUI.Controls/selection/selection_model.rs"
    sourceLines := "L830-L850"
    summary     := "Normalizing (start, end) before clamping in SelectionModel::coerce_range guarantees 0 <= lo <= hi < count." },
  { theoremName := "FerroLean.Controls.controls_selection_shift_preserves_unset"
    subsystem   := "Controls/Selection"
    sourceFile  := "src/FerroUI.Controls/selection/selection_model.rs"
    sourceLines := "L610-L630"
    summary     := "Independent anchor index shifting preserves unset sentinel -1 on item insertion." },
  { theoremName := "FerroLean.Controls.controls_calendar_hebrew_metonic_period"
    subsystem   := "Controls/Calendar"
    sourceFile  := "src/FerroUI.Controls/calendar/calendar_system.rs"
    sourceLines := "L1-L120"
    summary     := "Hebrew calendar Metonic cycle formula advances by exactly 235 months every 19 years." },
  { theoremName := "FerroLean.Controls.controls_hsv_hsl_value_identity"
    subsystem   := "Controls/ColorPicker"
    sourceFile  := "src/FerroUI.Base/media/hsv_color.rs"
    sourceLines := "L1-L90"
    summary     := "HSV <-> HSL lightness/value transformation satisfies exact algebraic value recovery." },
  { theoremName := "FerroLean.Controls.controls_wizard_backward_always_allowed"
    subsystem   := "Controls/Wizard"
    sourceFile  := "src/FerroUI.Controls.Wizard/wizard_session.rs"
    sourceLines := "L1-L120"
    summary     := "WizardSession always allows backward review navigation to any earlier valid step." },
  { theoremName := "FerroLean.Controls.controls_markdown_blocks_unsafe_schemes"
    subsystem   := "Controls/Markdown"
    sourceFile  := "src/FerroUI.Controls.Markdown/builder.rs"
    sourceLines := "L1-L90"
    summary     := "Markdown safe link allowlist blocks javascript: and data: URIs while admitting https:." },
  { theoremName := "FerroLean.Controls.themes_material_sheet_anchors_ordered"
    subsystem   := "Themes/Material"
    sourceFile  := "src/FerroUI.Themes.Material/sheet_state.rs"
    sourceLines := "L1-L90"
    summary     := "Material bottom-sheet anchors always satisfy 0 <= expanded <= partial <= hidden = viewport." },
  { theoremName := "FerroLean.Controls.themes_winui_tab_width_min_wins"
    subsystem   := "Themes/WinUI"
    sourceFile  := "src/FerroUI.Themes.WinUI/Primitives/tab_view_equal_width_panel.rs"
    sourceLines := "L1-L90"
    summary     := "WinUI TabViewEqualWidthPanel clamping guarantees minWidth always wins when minWidth > maxWidth." }
]

private def lawsChunk23 : List LawEntry := [
  { theoremName := "FerroLean.Data.dd_cache_update_refresh_preserve_count"
    subsystem   := "DynamicData/Cache"
    sourceFile  := "src/FerroUI.DynamicData/cache/change_reason.rs"
    sourceLines := "L1-L60"
    summary     := "DynamicData cache Update, Refresh, and Moved reasons preserve exact item cardinality." },
  { theoremName := "FerroLean.Data.dd_batch_insert_sound_position"
    subsystem   := "DynamicData/List"
    sourceFile  := "src/FerroUI.DynamicData/list/change_aware_list.rs"
    sourceLines := "L225-L250"
    summary     := "Guarded ChangeAwareList AddRange batching keeps relative insertion position within [0, count]." },
  { theoremName := "FerroLean.Data.dd_batch_insert_rejects_unindexed_and_pre_index"
    subsystem   := "DynamicData/List"
    sourceFile  := "src/FerroUI.DynamicData/list/change_aware_list.rs"
    sourceLines := "L225-L250"
    summary     := "AddRange batching rejects unindexed None ranges and range_index - 1 off-by-one misplacements." },
  { theoremName := "FerroLean.Data.dd_move_within_window_safe_rel_indices"
    subsystem   := "DynamicData/List"
    sourceFile  := "src/FerroUI.DynamicData/list/i_list.rs"
    sourceLines := "L294-L305"
    summary     := "Strict AND + exclusive-end moved_within_range guarantees relative prev/curr indices stay < size without panic." },
  { theoremName := "FerroLean.Data.dd_paging_invariants"
    subsystem   := "DynamicData/Paging"
    sourceFile  := "src/FerroUI.DynamicData/list/internal/pager.rs"
    sourceLines := "L1-L110"
    summary     := "DynamicData paging guarantees pages >= 1, clamped page <= pages, and window len <= page size." },
  { theoremName := "FerroLean.Data.dd_binary_insert_pos_bounded"
    subsystem   := "DynamicData/Sort"
    sourceFile  := "src/FerroUI.DynamicData/cache/internal/index_calculator.rs"
    sourceLines := "L165-L180"
    summary     := "Handling rawIndex >= 0 in binary insert position calculation keeps index <= list.len() even at index 0." },
  { theoremName := "FerroLean.Data.rx_refcount_disposes_on_last_release"
    subsystem   := "Reactive/Disposables"
    sourceFile  := "src/FerroUI.Reactive/disposables/ref_count_disposable.rs"
    sourceLines := "L1-L90"
    summary     := "RefCountDisposable disposes the underlying resource immediately when the last child releases after primary dispose." },
  { theoremName := "FerroLean.Data.rxui_command_mutual_exclusivity"
    subsystem   := "ReactiveUI/Command"
    sourceFile  := "src/FerroUI.ReactiveUI/reactive_command/reactive_command_t_param_t_result.rs"
    sourceLines := "L1-L120"
    summary     := "ReactiveCommand can_execute and is_executing are strictly mutually exclusive for all execution counts." },
  { theoremName := "FerroLean.Data.rxui_oaph_disposal_quiescence"
    subsystem   := "ReactiveUI/Binding"
    sourceFile  := "src/FerroUI.ReactiveUI/binding/bindings/observable_as_property_helper.rs"
    sourceLines := "L447-L468"
    summary     := "Guarding scheduled OAPH delivery on disposed prevents post-disposal value mutation and notifications." },
  { theoremName := "FerroLean.Data.di_scoped_never_captured_by_singleton"
    subsystem   := "DI/Validation"
    sourceFile  := "src/FerroUI.DependencyInjection/service_provider.rs"
    sourceLines := "L1-L120"
    summary     := "DI scope validation strictly rejects resolving a Scoped service under a Singleton dependency." }
]

private def lawsChunk24 : List LawEntry := [
  { theoremName := "FerroLean.Data.di_scoped_rejected_from_root"
    subsystem   := "DI/Validation"
    sourceFile  := "src/FerroUI.DependencyInjection/service_provider.rs"
    sourceLines := "L1-L120"
    summary     := "DI scope validation rejects resolving a Scoped service directly from the root ServiceProvider." },
  { theoremName := "FerroLean.Data.system_slot_order_map_conservation"
    subsystem   := "System/Collections"
    sourceFile  := "src/FerroUI.System/collections/generic/slot_order_map.rs"
    sourceLines := "L1-L90"
    summary     := "SlotOrderMap free-list allocator conserves live + free == total across removes and reuses." },
  { theoremName := "FerroLean.Data.microcom_addref_release_roundtrip"
    subsystem   := "MicroCom/Lifetime"
    sourceFile  := "src/FerroUI.MicroCom/com_object.rs"
    sourceLines := "L1-L90"
    summary     := "MicroCom AddRef followed by Release restores exact reference count without premature destruction." },
  { theoremName := "FerroLean.Data.capi_handle_nonzero_and_roundtrip"
    subsystem   := "CApi/Handles"
    sourceFile  := "src/FerroUI.CApi/handles.rs"
    sourceLines := "L1-L90"
    summary     := "CApi generational handle (gen << 32) | (idx + 1) is always non-zero and bijectively roundtrips (idx, gen)." },
  { theoremName := "FerroLean.Data.capi_handle_aba_distinct"
    subsystem   := "CApi/Handles"
    sourceFile  := "src/FerroUI.CApi/handles.rs"
    sourceLines := "L1-L90"
    summary     := "Incrementing handle generation on release produces a strictly distinct handle (ABA protection)." },
  { theoremName := "FerroLean.Data.base_dispatcher_priority_monotone"
    subsystem   := "Base/Threading"
    sourceFile  := "src/FerroUI.Base/threading/dispatcher_priority_queue.rs"
    sourceLines := "L1-L120"
    summary     := "DispatcherPriorityQueue 17-chain index mapping [-7..9] -> [0..16] is strictly order-preserving." },
  { theoremName := "FerroLean.Data.base_bidi_dict_atomic_guard"
    subsystem   := "Base/Utilities"
    sourceFile  := "src/FerroUI.Base/utilities/bidi_dictionary.rs"
    sourceLines := "L25-L42"
    summary     := "Validating both key and value uniqueness prior to insertion preserves BidiDictionary bijection on error." },
  { theoremName := "FerroLean.Data.base_rect_intersect_comm"
    subsystem   := "Base/Geometry"
    sourceFile  := "src/FerroUI.Base/rect.rs"
    sourceLines := "L1-L90"
    summary     := "Base Rect intersection is commutative." },
  { theoremName := "FerroLean.Data.base_event_route_tunnel_bubble_symmetry"
    subsystem   := "Base/Interactivity"
    sourceFile  := "src/FerroUI.Base/interactivity/event_route.rs"
    sourceLines := "L1-L90"
    summary     := "EventRoute tunnel/bubble reversal preserves route length and is self-inverse." },
  { theoremName := "FerroLean.Data.anim_visuals_clock_bounded"
    subsystem   := "AnimatedVisuals/Clock"
    sourceFile  := "src/FerroUI.AnimatedVisuals/player.rs"
    sourceLines := "L1-L90"
    summary     := "AnimatedVisuals Clock clamping bounds playback offset within [0, length]." }
]

private def lawsChunk25 : List LawEntry := [
  { theoremName := "FerroLean.Tooling.markup_zigzag_roundtrip_int"
    subsystem   := "Markup/Operands"
    sourceFile  := "src/Markup/FerroUI.Markup/compiled_operands.rs"
    sourceLines := "L1-L90"
    summary     := "Markup compiled operand ZigZag decode(encode(v)) = v for every integer." },
  { theoremName := "FerroLean.Tooling.markup_zigzag_roundtrip_nat"
    subsystem   := "Markup/Operands"
    sourceFile  := "src/Markup/FerroUI.Markup/compiled_operands.rs"
    sourceLines := "L1-L90"
    summary     := "Markup compiled operand ZigZag encode(decode(u)) = u (exact Int <-> Nat bijection)." },
  { theoremName := "FerroLean.Tooling.markup_compact_f64_tag_bijection"
    subsystem   := "Markup/Operands"
    sourceFile  := "src/Markup/FerroUI.Markup/compiled_operands.rs"
    sourceLines := "L1-L90"
    summary     := "Compact f64 integers in [-32, 222] map bijectively into single-byte tags 0..=254." },
  { theoremName := "FerroLean.Tooling.markup_uleb128_rejects_noncanonical_and_overflow"
    subsystem   := "Markup/Operands"
    sourceFile  := "src/Markup/FerroUI.Markup/compiled_operands.rs"
    sourceLines := "L1-L90"
    summary     := "Canonical ULEB128 decoder rejects overlong trailing zeros and 5th-byte overflow (> 15)." },
  { theoremName := "FerroLean.Tooling.xaml_xbind_trigger_requires_twoway"
    subsystem   := "Markup/XBind"
    sourceFile  := "src/Markup/FerroUI.Markup.Xaml/markup_extensions/x_bind/extension.rs"
    sourceLines := "L1-L90"
    summary     := "Non-default UpdateSourceTrigger on {x:Bind} is accepted only in TwoWay mode." },
  { theoremName := "FerroLean.Tooling.xaml_style_open_close_roundtrip"
    subsystem   := "Markup/Bytecode"
    sourceFile  := "src/Markup/FerroUI.Markup.Xaml/xaml_il/runtime/theme_style_program.rs"
    sourceLines := "L1-L90"
    summary     := "TypedStyleProgram balanced Style/EndStyle nesting restores exact enclosing depth." },
  { theoremName := "FerroLean.Tooling.hotpatch_revision_monotone_and_latch_absorbing"
    subsystem   := "HotPatch/Supervisor"
    sourceFile  := "src/FerroUI.HotPatch/supervisor.rs"
    sourceLines := "L1-L120"
    summary     := "PatchSupervisor revisions are monotonically non-decreasing and restart_required is an absorbing latch." },
  { theoremName := "FerroLean.Tooling.hotreload_fail_closed_preserves_revision"
    subsystem   := "HotReload/2PC"
    sourceFile  := "src/FerroUI.HotReload/lib.rs"
    sourceLines := "L1-L120"
    summary     := "HotReload fails closed without advancing applied_revision whenever affected targets are not covered." },
  { theoremName := "FerroLean.Tooling.svl_immutable_snapshot_order_independent"
    subsystem   := "StaticViewLocator/Build"
    sourceFile  := "src/StaticViewLocator/FerroUI.StaticViewLocator.Build/generator.rs"
    sourceLines := "L690-L820"
    summary     := "Resolving StaticViewLocator fallbacks against an immutable direct-mapping snapshot is order-independent." },
  { theoremName := "FerroLean.Tooling.protranslate_bcp47_parent_terminates"
    subsystem   := "ProTranslate/Core"
    sourceFile  := "src/ProTranslate/FerroUI.ProTranslate.Core/culture.rs"
    sourceLines := "L1-L90"
    summary     := "BCP-47 Culture::parent strictly reduces tag length on every step, guaranteeing finite termination." }
]

private def lawsChunk26 : List LawEntry := [
  { theoremName := "FerroLean.Tooling.designer_crdt_causal_space_transitive"
    subsystem   := "Designer/Collaboration"
    sourceFile  := "src/FerroUI.Designer.Collaboration/document.rs"
    sourceLines := "L1-L120"
    summary     := "Neighbor causal-space slack check (l2 - l1 >= s2 - s1) is transitive across all actor operations." },
  { theoremName := "FerroLean.Tooling.designer_crdt_undo_irreflexive"
    subsystem   := "Designer/Collaboration"
    sourceFile  := "src/FerroUI.Designer.Collaboration/model.rs"
    sourceLines := "L1-L120"
    summary     := "Strict Lamport ordering on UndoAttribute forbids self-undo cycles." },
  { theoremName := "FerroLean.Tooling.designer_patch_offset_monotone"
    subsystem   := "Designer/Core"
    sourceFile  := "src/FerroUI.Designer.Core/document/editing.rs"
    sourceLines := "L1-L120"
    summary     := "Cumulative patch delta translation strictly preserves ordering of surviving source offsets." },
  { theoremName := "FerroLean.Tooling.designer_animation_endpoints_exact"
    subsystem   := "Designer/Animation"
    sourceFile  := "src/FerroUI.Designer.Animation/easing.rs"
    sourceLines := "L50-L60"
    summary     := "Uniform endpoint clamping guarantees exact 0.0 and 1.0 endpoints for all named easings including ExponentialEaseInOut." },
  { theoremName := "FerroLean.Tooling.remote_bson_checked_advance_safe"
    subsystem   := "Remote/Protocol"
    sourceFile  := "src/FerroUI.Remote.Protocol/metsys_bson.rs"
    sourceLines := "L1925-L1945"
    summary     := "Checked BSON digested accounting prevents i32 overflow/wraparound and maintains 0 <= digested < docLen." },
  { theoremName := "FerroLean.Tooling.mcp_session_automaton_sound"
    subsystem   := "Mcp/Protocol"
    sourceFile  := "src/FerroUI.Mcp/protocol.rs"
    sourceLines := "L1-L120"
    summary     := "MCP 4-state session automaton is monotone, Closed(3) is absorbing, and methods execute iff Ready(2)." },
  { theoremName := "FerroLean.Tooling.inspect_union_schema_blocks_object_and_oversize_string"
    subsystem   := "Inspect/Schema"
    sourceFile  := "src/FerroUI.Inspect/schema.rs"
    sourceLines := "L30-L130"
    summary     := "Union JSON-schema type validation rejects disallowed object payloads and strings exceeding 64 KiB." },
  { theoremName := "FerroLean.Graphics.vnc_tight_compact_len_roundtrip"
    subsystem   := "Graphics/Vnc"
    sourceFile  := "src/Headless/FerroUI.Headless.Vnc/remote_viewing/vnc/server/tight_encoder.rs"
    sourceLines := "L78-L95"
    summary     := "RFB §7.7.6 1..3-byte Tight compact-length codec is an exact bijection for all payloads < 2^22." },
  { theoremName := "FerroLean.Graphics.vnc_pixel_format_rejects_oversize_depth_and_shift"
    subsystem   := "Graphics/Vnc"
    sourceFile  := "src/Headless/FerroUI.Headless.Vnc/remote_viewing/vnc/vnc_pixel_format.rs"
    sourceLines := "L120-L140"
    summary     := "VncPixelFormat validation enforces depth <= bpp, bits <= 16, and bits + shift <= bpp." },
  { theoremName := "FerroLean.Graphics.media3d_fitted_planes_positive_ordered"
    subsystem   := "Graphics/Media3D"
    sourceFile  := "src/FerroUI.Media3D/scene_compiler.rs"
    sourceLines := "L270-L290"
    summary     := "Guarded perspective fitted_planes always satisfies 0 < fittedNear < fittedFar without inversion." }
]

private def lawsChunk27 : List LawEntry := [
  { theoremName := "FerroLean.Graphics.media3d_mesh_tris_div3_and_in_bounds"
    subsystem   := "Graphics/Media3D"
    sourceFile  := "src/FerroUI.Media3D/geometry_3d.rs"
    sourceLines := "L1-L90"
    summary     := "MeshGeometry3D triangle_indices filtering produces a multiple of 3 valid indices strictly < vertexCount." },
  { theoremName := "FerroLean.Graphics.media3d_bvh_face_grazing_ray_hits"
    subsystem   := "Graphics/Media3D"
    sourceFile  := "src/FerroUI.Media3D/hit_testing/bvh.rs"
    sourceLines := "L60-L80"
    summary     := "Direct axis-parallel AABB containment guard hits face-grazing rays without IEEE-754 0 * inf = NaN misses." },
  { theoremName := "FerroLean.Graphics.rendering3d_clip_polygon_bound"
    subsystem   := "Graphics/Rendering3D"
    sourceFile  := "src/FerroUI.Rendering3D/cpu/clip.rs"
    sourceLines := "L1-L90"
    summary     := "7-plane Sutherland-Hodgman clipper produces <= 10 vertices and 256-byte aligned draw uniforms." },
  { theoremName := "FerroLean.Graphics.livecharts_stacker_conservation"
    subsystem   := "Graphics/LiveCharts"
    sourceFile  := "src/FerroUI.LiveCharts/kernel/stacker.rs"
    sourceLines := "L1-L90"
    summary     := "LiveCharts Stacker conserves posSum + negSum == signedTotal with posSum >= 0 and negSum <= 0." },
  { theoremName := "FerroLean.Graphics.svg_meet_le_slice"
    subsystem   := "Graphics/Svg"
    sourceFile  := "src/FerroUI.Svg/decoder.rs"
    sourceLines := "L1-L90"
    summary     := "SVG uniform meet scaling (min) never exceeds slice scaling (max) along either axis." },
  { theoremName := "FerroLean.Graphics.vulkan_frame_ring_bounded_and_involution"
    subsystem   := "Graphics/Vulkan"
    sourceFile  := "src/FerroUI.Vulkan/interop/vulkan_display.rs"
    sourceLines := "L1-L90"
    summary     := "Vulkan FrameRing mod FRAMES_IN_FLIGHT=2 stays in {0, 1} and alternates bijectively." },
  { theoremName := "FerroLean.Graphics.vulkan_swapchain_state_monotone"
    subsystem   := "Graphics/Vulkan"
    sourceFile  := "src/FerroUI.Vulkan/interop/vulkan_display.rs"
    sourceLines := "L1-L90"
    summary     := "Vulkan SwapchainState join (Current < Suboptimal < OutOfDate) is monotonically non-decreasing." },
  { theoremName := "FerroLean.Graphics.vulkan_swapchain_image_count_valid"
    subsystem   := "Graphics/Vulkan"
    sourceFile  := "src/FerroUI.Vulkan/vulkan_khr_surface_render_target.rs"
    sourceLines := "L1-L90"
    summary     := "Vulkan SwapchainParameters clamps image count cleanly within [minImageCount, maxImageCount]." },
  { theoremName := "FerroLean.Graphics.opengl_swapchain_never_reuses_broken"
    subsystem   := "Graphics/OpenGL"
    sourceFile  := "src/FerroUI.OpenGL/controls/composition_open_gl_swapchain.rs"
    sourceLines := "L40-L60"
    summary     := "OpenGL swapchain entry selection never returns a broken/disposed texture for rendering." },
  { theoremName := "FerroLean.Graphics.skia_two_level_cache_bounded"
    subsystem   := "Graphics/Skia"
    sourceFile  := "src/Skia/FerroUI.Skia/two_level_cache.rs"
    sourceLines := "L1-L90"
    summary     := "Skia TwoLevelCache total retained items never exceed 1 + secondaryCapacity." },
  { theoremName := "FerroLean.Graphics.vello_premul_le_alpha"
    subsystem   := "Graphics/Vello"
    sourceFile  := "src/Vello/FerroUI.Vello/helpers/pixel_format_helper.rs"
    sourceLines := "L1-L90"
    summary     := "Vello integer premultiply (c*a + 127)/255 always satisfies premul <= alpha for all c <= 255." },
  { theoremName := "FerroLean.Graphics.progpu_band_count_valid"
    subsystem   := "Graphics/ProGPU"
    sourceFile  := "src/ProGPU/FerroUI.ProGPU/pipelined_layer.rs"
    sourceLines := "L1-L90"
    summary     := "ProGPU BandBalance clamps multi-band strip count strictly into [1, 8]." },
  { theoremName := "FerroLean.Graphics.direct2d_scene_fits_symmetric"
    subsystem   := "Graphics/Direct2D"
    sourceFile  := "src/Windows/FerroUI.Direct2D/presentation.rs"
    sourceLines := "L1-L60"
    summary     := "Direct2D 1-pixel cooperative resize tolerance scene_fits_window is symmetric." },
  { theoremName := "FerroLean.Graphics.region_floor_negative_outside_nonneg"
    subsystem   := "Graphics/Regions"
    sourceFile  := "src/Skia/FerroUI.Skia/skia_region_impl.rs"
    sourceLines := "L75-L95"
    summary     := "Flooring negative coordinates prevents negative points from falsely matching non-negative region rectangles." }
]

private def lawsChunk28 : List LawEntry := [
  { theoremName := "FerroLean.Graphics.media_seek_skip_in_bounds"
    subsystem   := "Media/Video"
    sourceFile  := "src/FerroUI.Media.Video.Controls/media_transport_controls.rs"
    sourceLines := "L1-L90"
    summary     := "MediaTransportControls skip clamping always keeps seek position inside [0, duration]." },
  { theoremName := "FerroLean.Graphics.media_linux_dmabuf_rejects_zero_height"
    subsystem   := "Media/Linux"
    sourceFile  := "src/FerroUI.Media.Linux/lib.rs"
    sourceLines := "L195-L215"
    summary     := "Guarding height > 0 before (rows - 1) * stride + rowBytes prevents DMA-BUF underflow on empty frames." },
  { theoremName := "FerroLean.Graphics.media_qr_plane_pixel_in_bounds"
    subsystem   := "Media/Qr"
    sourceFile  := "src/FerroUI.Media.Qr/lib.rs"
    sourceLines := "L1-L90"
    summary     := "QR AnalysisPlane::validate implies every (x, y) pixel offset y*rowStride + x*pxStride < dataLen." },
  { theoremName := "FerroLean.Platform.headless_row_bytes_aligned_and_ge"
    subsystem   := "Platform/Headless"
    sourceFile  := "src/Headless/FerroUI.Headless/headless_window_surface.rs"
    sourceLines := "L1-L90"
    summary     := "Headless framebuffer 4-byte aligned stride is >= width*bpp and divisible by 4." },
  { theoremName := "FerroLean.Platform.win32_fb_dims_positive"
    subsystem   := "Platform/Win32"
    sourceFile  := "src/Windows/FerroUI.Win32/framebuffer_manager.rs"
    sourceLines := "L1-L60"
    summary     := "Win32 framebuffer clamping guarantees strictly positive dimensions (>= 1x1)." },
  { theoremName := "FerroLean.Platform.winui_surrogate_pair_in_astral_range"
    subsystem   := "Platform/WinUI"
    sourceFile  := "src/Windows/FerroUI.WinUI/ferro_swap_chain_panel.rs"
    sourceLines := "L1-L90"
    summary     := "WinUI UTF-16 surrogate pair decoding always produces valid astral scalars in [0x10000, 0x10FFFF]." },
  { theoremName := "FerroLean.Platform.wayland_window_geom_in_bounds_and_nonempty"
    subsystem   := "Platform/Wayland"
    sourceFile  := "src/FerroUI.Wayland/server/persistent/w_surface.rs"
    sourceLines := "L1-L120"
    summary     := "Wayland compute_window_geometry produces >= 1x1 rectangles strictly contained inside the surface." },
  { theoremName := "FerroLean.Platform.wayland_minmax_protocol_valid"
    subsystem   := "Platform/Wayland"
    sourceFile  := "src/FerroUI.Wayland/server/persistent/w_surface.rs"
    sourceLines := "L1-L120"
    summary     := "Wayland xdg_toplevel min_max_size_request guarantees max > 0 -> min <= max on both axes." },
  { theoremName := "FerroLean.Platform.freedesktop_relative_to_preserves_size"
    subsystem   := "Platform/FreeDesktop"
    sourceFile  := "src/FerroUI.FreeDesktop/at_spi/handlers/at_spi_coordinate_helper.rs"
    sourceLines := "L1-L60"
    summary     := "AT-SPI coordinate origin translation preserves exact bounding rectangle width and height." },
  { theoremName := "FerroLean.Platform.android_buffer_stride_exact"
    subsystem   := "Platform/Android"
    sourceFile  := "src/Android/FerroUI.Android/platform/skia_platform/android_framebuffer.rs"
    sourceLines := "L1-L60"
    summary     := "Android framebuffer layout uses stride*2 for RGB565 and stride*4 for RGBA8888." },
  { theoremName := "FerroLean.Platform.ios_screen_bounds_preserves_area"
    subsystem   := "Platform/iOS"
    sourceFile  := "src/iOS/FerroUI.iOS/ios_screens.rs"
    sourceLines := "L1-L60"
    summary     := "iOS screen orientation normalization preserves exact pixel area w * h." },
  { theoremName := "FerroLean.Platform.browser_seqlock_write_is_odd_and_commit_is_even"
    subsystem   := "Platform/Browser"
    sourceFile  := "src/Browser/FerroUI.Browser/rendering/browser_surface_shared.rs"
    sourceLines := "L1-L80"
    summary     := "BrowserSurfaceShared seqlock marks active writes odd and stable commits even to prevent torn snapshots." },
  { theoremName := "FerroLean.Platform.browser_brotli_rejects_trailing_bytes"
    subsystem   := "Platform/Browser"
    sourceFile  := "src/Browser/FerroUI.Browser.Brotli/lib.rs"
    sourceLines := "L1-L90"
    summary     := "Browser.Brotli absorbing done latch accepts empty tail and rejects non-empty trailing bytes." },
  { theoremName := "FerroLean.Platform.native_com_weak_never_resurrects_zero"
    subsystem   := "Platform/Native"
    sourceFile  := "native/FerroUI.Native/inc/comimpl.h"
    sourceLines := "L218-L270"
    summary     := "Atomic CAS weak-to-strong COM refcount upgrade never resurrects a 0-refcount destroying object." },
  { theoremName := "FerroLean.Platform.view_async_stale_generation_ignored"
    subsystem   := "Platform/View"
    sourceFile  := "src/FerroUI.View/async_data.rs"
    sourceLines := "L1-L90"
    summary     := "FerroUI.View use_future generation token prevents stale async completions from overwriting newer state." },
  { theoremName := "FerroLean.Platform.osprey_placement_respects_zoom_cap"
    subsystem   := "Platform/OspreyNative"
    sourceFile  := "src/FerroUI.OspreyNative/surface.rs"
    sourceLines := "L1-L80"
    summary     := "OspreyNative Placement::of caps effective scale at min(wholeFit, zoom) for positive zoom." },
  { theoremName := "FerroLean.ferroui_codebase_catalog_count"
    subsystem   := "Codebase/Catalog"
    sourceFile  := "formal/FerroLean/CodebaseCatalog.lean"
    sourceLines := "L1-L460"
    summary     := "100.0% FerroUI codebase catalog enumerates all 184 crates/projects across 10 domains." },
  { theoremName := "FerroLean.ferroui_codebase_catalog_unique_paths"
    subsystem   := "Codebase/Catalog"
    sourceFile  := "formal/FerroLean/CodebaseCatalog.lean"
    sourceLines := "L1-L460"
    summary     := "All 184 FerroUI codebase catalog entries have strictly unique paths (O(N) chunked sorted proof)." },
  { theoremName := "FerroLean.ferroui_codebase_catalog_all_valid"
    subsystem   := "Codebase/Catalog"
    sourceFile  := "formal/FerroLean/CodebaseCatalog.lean"
    sourceLines := "L1-L450"
    summary     := "Every FerroUI crate has non-empty path, positive live file count, and kernel-audited primary law." },
  { theoremName := "FerroLean.ferroui_codebase_catalog_covers_all_domains"
    subsystem   := "Codebase/Catalog"
    sourceFile  := "formal/FerroLean/CodebaseCatalog.lean"
    sourceLines := "L1-L450"
    summary     := "Every one of FerroUI's 10 architectural domains is covered by the machine-checked codebase catalog." }
]

private def lawsChunk29 : List LawEntry := [
  { theoremName := "FerroLean.Tooling.reload_fnv1a64_append"
    subsystem   := "Tooling/ReloadProtocol"
    sourceFile  := "src/FerroUI.ReloadProtocol/lib.rs"
    sourceLines := "L9-L13"
    summary     := "FNV-1a 64-bit source fingerprinting is associative over chunk concatenation." },
  { theoremName := "FerroLean.Tooling.reload_fnv1a64_last_byte_injective"
    subsystem   := "Tooling/ReloadProtocol"
    sourceFile  := "src/FerroUI.ReloadProtocol/lib.rs"
    sourceLines := "L9-L13"
    summary     := "Invertibility of FNV-1a 64-bit prime mod 2^64 guarantees distinct final bytes yield distinct hashes." },
  { theoremName := "FerroLean.Tooling.reload_frame_id_pos_and_strict_mono"
    subsystem   := "Tooling/ReloadProtocol"
    sourceFile  := "src/FerroUI.ReloadProtocol/events.rs"
    sourceLines := "L10-L35"
    summary     := "ReloadProtocol frame request IDs starting at NEXT_FRAME = 1 are always positive and strictly monotonic." },
  { theoremName := "FerroLean.Tooling.reload_mcp_endpoint_gate_exact"
    subsystem   := "Tooling/ReloadProtocol"
    sourceFile  := "src/FerroUI.ReloadProtocol/events.rs"
    sourceLines := "L90-L100"
    summary     := "ReloadProtocol announces MCP endpoints iff debug build, env enabled, and loopback address." },
  { theoremName := "FerroLean.Tooling.view_syntax_macro_path_bounds_and_mod3"
    subsystem   := "Tooling/ViewSyntax"
    sourceFile  := "src/FerroUI.View.Syntax/macro_path.rs"
    sourceLines := "L4-L27"
    summary     := "macro_path_start terminates in <= id/3 steps with res <= id and (id - res) % 3 in {0, 2}." },
  { theoremName := "FerroLean.Tooling.view_syntax_counter_disjoint_mono"
    subsystem   := "Tooling/ViewSyntax"
    sourceFile  := "src/FerroUI.View.Syntax/lib.rs"
    sourceLines := "L23-L47"
    summary     := "RSX hot-literal Counter::take yields strictly increasing IDs disjoint from skip() spans." },
  { theoremName := "FerroLean.Tooling.view_syntax_snake_case_no_leading_underscore"
    subsystem   := "Tooling/ViewSyntax"
    sourceFile  := "src/FerroUI.View.Syntax/lib.rs"
    sourceLines := "L239-L257"
    summary     := "snake_case conversion never inserts a leading underscore at byte index 0." },
  { theoremName := "FerroLean.Tooling.markup_syntax_reader_byte_offset_sound"
    subsystem   := "Tooling/MarkupSyntax"
    sourceFile  := "src/Markup/FerroUI.Markup.Syntax/character_reader.rs"
    sourceLines := "L245-L265"
    summary     := "CharacterReader::byte_offset succeeds iff count <= chars.length and stays within UTF-8 byte length." },
  { theoremName := "FerroLean.Tooling.markup_syntax_argument_list_nonempty"
    subsystem   := "Tooling/MarkupSyntax"
    sourceFile  := "src/Markup/FerroUI.Markup.Syntax/argument_list_parser.rs"
    sourceLines := "L37-L93"
    summary     := "parse_arguments_with succeeds only with >= 1 strictly non-empty argument token." },
  { theoremName := "FerroLean.Tooling.markup_syntax_selector_not_depth_bound"
    subsystem   := "Tooling/MarkupSyntax"
    sourceFile  := "src/Markup/FerroUI.Markup.Syntax/selector_grammar.rs"
    sourceLines := "L235-L260"
    summary     := "Recursive :not( selector consumes 5 characters per level, bounding recursion depth by len/5." },
  { theoremName := "FerroLean.Tooling.markup_syntax_operand_spans_reverse_safe"
    subsystem   := "Tooling/MarkupSyntax"
    sourceFile  := "src/Markup/FerroUI.Markup.Syntax/binding_expression_grammar/spans.rs"
    sourceLines := "L60-L90"
    summary     := "Ordered non-overlapping lexical spans remain valid in bounds under reverse-order splicing." },
  { theoremName := "FerroLean.Tooling.rsx_invocation_start_after_handles_boundary"
    subsystem   := "Tooling/DesignerRsx"
    sourceFile  := "src/FerroUI.Designer.Rsx/project.rs"
    sourceLines := "L164-L176"
    summary     := "Fixed invocation_start_after shifts zero-length inserts at before..before and rejects edits crossing before." },
  { theoremName := "FerroLean.Tooling.rsx_source_map_offsets_strictly_increasing"
    subsystem   := "Tooling/DesignerRsx"
    sourceFile  := "src/FerroUI.Designer.Rsx/markup.rs"
    sourceLines := "L28-L106"
    summary     := "RsxSourceMap emits strictly increasing control offsets, ensuring binary_search_by_key completeness." },
  { theoremName := "FerroLean.Tooling.rsx_xaml_text_escape_roundtrip"
    subsystem   := "Tooling/DesignerRsx"
    sourceFile  := "src/FerroUI.Designer.Rsx/literal.rs"
    sourceLines := "L228-L234"
    summary     := "XAML brace escaping and unescaping form an exact left-inverse roundtrip for all strings." },
  { theoremName := "FerroLean.Tooling.preview_hosted_unpremul_u16_safe_and_exact"
    subsystem   := "Tooling/DesignerPreview"
    sourceFile  := "src/FerroUI.Designer.Preview/hosted_frame.rs"
    sourceLines := "L14-L45"
    summary     := "Hosted frame premul->straight unpremultiplication never overflows u16 and preserves exact 0/255 endpoints." },
  { theoremName := "FerroLean.Tooling.preview_hosted_frame_bytes_bounded"
    subsystem   := "Tooling/DesignerPreview"
    sourceFile  := "src/FerroUI.Designer.Preview/hosted_frame.rs"
    sourceLines := "L14-L45"
    summary     := "Hosted frame pixel cap <= 4,194,304 bounds RGBA byte length <= 16,777,216 without integer overflow." },
  { theoremName := "FerroLean.Tooling.preview_hosted_relay_revision_and_ack_fence"
    subsystem   := "Tooling/DesignerPreview"
    sourceFile  := "src/FerroUI.Designer.Preview/hosted_relay.rs"
    sourceLines := "L425-L695"
    summary     := "Hosted relay enforces strictly monotonic positive revisions and exact (revision, sequence) ack fencing." },
  { theoremName := "FerroLean.Tooling.preview_scenario_diff_symmetric_and_gray_bounded"
    subsystem   := "Tooling/DesignerPreview"
    sourceFile  := "src/FerroUI.Designer.Preview/scenario_images.rs"
    sourceLines := "L147-L178"
    summary     := "Scenario pixel diff is reflexive, symmetric, tolerance-antitone, and dimmed gray stays in [112, 239]." },
  { theoremName := "FerroLean.Tooling.preview_patch_reverse_tiebreak_order"
    subsystem   := "Tooling/DesignerPreview"
    sourceFile  := "src/FerroUI.Designer.Preview/edit_selection.rs"
    sourceLines := "L25-L68"
    summary     := "Reverse patch comparator (Reverse start, Reverse end) orders (a,b) before (a,a) to prevent splice corruption." },
  { theoremName := "FerroLean.Tooling.inspect_wcag_luminance_and_contrast_bounds"
    subsystem   := "Tooling/Inspect"
    sourceFile  := "src/FerroUI.Inspect/text_contrast.rs"
    sourceLines := "L15-L75"
    summary     := "WCAG 2.1 luminance lies in [0, 1] and contrast ratio is symmetric, reflexive at 1, and bounded in [1, 21]." },
  { theoremName := "FerroLean.Tooling.responsive_adaptive_interval_and_unset_guard"
    subsystem   := "Controls/Responsive"
    sourceFile  := "src/Behaviors/FerroUI.Xaml.Interactions.Responsive/adaptive_behavior.rs"
    sourceLines := "L250-L280"
    summary     := "AdaptiveBehavior rejects unset thresholds and forms a convex interval empty when min >= max." },
  { theoremName := "FerroLean.Tooling.motion_loop_total_iterations_pos_and_saturating"
    subsystem   := "Animation/Motion"
    sourceFile  := "src/FerroUI.Motion/src/timer.rs"
    sourceLines := "L83-L95"
    summary     := "LoopSpec::total_iterations is none iff infinite and stays in [1, u32::MAX] via saturating_add." },
  { theoremName := "FerroLean.Tooling.motion_random_bounds_and_mantissa_safe"
    subsystem   := "Animation/Motion"
    sourceFile  := "src/FerroUI.Motion/src/random.rs"
    sourceLines := "L44-L72"
    summary     := "RandomSpec normalizes swapped (min,max), caps decimals <= 6, and bounds 53-bit mantissa < 2^53." },
  { theoremName := "FerroLean.Tooling.motion_stagger_grid_positive"
    subsystem   := "Animation/Motion"
    sourceFile  := "src/FerroUI.Motion/src/stagger.rs"
    sourceLines := "L95-L98"
    summary     := "StaggerSpec::with_grid clamps cols and rows >= 1 preventing zero-division in grid projection." },
  { theoremName := "FerroLean.Tooling.motion_editor_timeline_rows_disjoint_and_inverse"
    subsystem   := "Designer/MotionEditor"
    sourceFile  := "src/FerroUI.Motion.Editor/src/timeline_canvas.rs"
    sourceLines := "L29-L33"
    summary     := "MotionTimelineCanvas rows partition y >= 24 into disjoint 26px bands with exact inverse hit mapping." },
  { theoremName := "FerroLean.Tooling.motion_editor_clamp_playhead_bounded_and_idempotent"
    subsystem   := "Designer/MotionEditor"
    sourceFile  := "src/FerroUI.Motion.Editor/src/session.rs"
    sourceLines := "L100-L120"
    summary     := "MotionEditorSession playhead clamp lands inside [min lo hi, max lo hi] and is idempotent." }
]

private def lawsChunk30 : List LawEntry := [
  { theoremName := "FerroLean.Controls.clipboard_partition_preserves_length"
    subsystem   := "Components/FerroBoard"
    sourceFile  := "components/FerroBoard/src/FerroBoard.Core/clipboard/clipboard_history.rs"
    sourceLines := "L151-L160"
    summary     := "ClipboardHistory::items pinned-first partition preserves exact item count." },
  { theoremName := "FerroLean.Controls.clipboard_partition_pinned_precede_unpinned"
    subsystem   := "Components/FerroBoard"
    sourceFile  := "components/FerroBoard/src/FerroBoard.Core/clipboard/clipboard_history.rs"
    sourceLines := "L151-L160"
    summary     := "ClipboardHistory::items strictly partitions pinned entries before unpinned entries." },
  { theoremName := "FerroLean.Controls.clipboard_limit_nonneg_guard"
    subsystem   := "Components/FerroBoard"
    sourceFile  := "components/FerroBoard/src/FerroBoard.Core/clipboard/clipboard_history.rs"
    sourceLines := "L76-L86"
    summary     := "ClipboardHistory rejects negative max_items limits via ClipboardError::LimitIndex." },
  { theoremName := "FerroLean.Controls.callback_token_alloc_fresh_and_wf"
    subsystem   := "Components/FerroBoard"
    sourceFile  := "components/FerroBoard/src/FerroBoard.Controls/callback_tokens.rs"
    sourceLines := "L1-L60"
    summary     := "Monotonic callback token allocation always yields a fresh ID not in the active set and preserves well-formedness." },
  { theoremName := "FerroLean.Controls.candidate_index_clamp_in_bounds"
    subsystem   := "Components/FerroBoard"
    sourceFile  := "components/FerroBoard/src/FerroBoard.Core.Ferro/candidate_metadata.rs"
    sourceLines := "L1-L40"
    summary     := "Keyboard candidate index clamping yields an in-bounds index < count whenever candidates are non-empty." },
  { theoremName := "FerroLean.Controls.tipsCompatible_symm"
    subsystem   := "Components/FerroRibbon"
    sourceFile  := "components/FerroRibbon/src/FerroRibbon.Core/keytips/ribbon_key_tip_assigner.rs"
    sourceLines := "L93-L97"
    summary     := "Ribbon KeyTip prefix-free compatibility relation is symmetric." },
  { theoremName := "FerroLean.Controls.tipsCompatible_irrefl"
    subsystem   := "Components/FerroRibbon"
    sourceFile  := "components/FerroRibbon/src/FerroRibbon.Core/keytips/ribbon_key_tip_assigner.rs"
    sourceLines := "L93-L97"
    summary     := "No Ribbon KeyTip is prefix-compatible with itself, preventing duplicate assignments." },
  { theoremName := "FerroLean.Controls.keytip_add_preserves_prefix_free"
    subsystem   := "Components/FerroRibbon"
    sourceFile  := "components/FerroRibbon/src/FerroRibbon.Core/keytips/ribbon_key_tip_assigner.rs"
    sourceLines := "L88-L122"
    summary     := "Adding any available KeyTip preserves both pairwise prefix-freedom and strict uniqueness across all assigned tips." },
  { theoremName := "FerroLean.Controls.keytip_single_budget_bounded"
    subsystem   := "Components/FerroRibbon"
    sourceFile  := "components/FerroRibbon/src/FerroRibbon.Core/keytips/ribbon_key_tip_assigner.rs"
    sourceLines := "L124-L131"
    summary     := "RibbonKeyTipAssigner single-character KeyTip budget is always clamped within [0, free]." },
  { theoremName := "FerroLean.Controls.keytip_single_budget_exact_when_fits"
    subsystem   := "Components/FerroRibbon"
    sourceFile  := "components/FerroRibbon/src/FerroRibbon.Core/keytips/ribbon_key_tip_assigner.rs"
    sourceLines := "L127-L131"
    summary     := "When pending requests <= free single-char slots, every pending item receives a single-char KeyTip budget." }
]

private def lawsChunk31 : List LawEntry := [
  { theoremName := "FerroLean.Controls.ribbon_reduction_monotone_width"
    subsystem   := "Components/FerroRibbon"
    sourceFile  := "components/FerroRibbon/src/FerroRibbon.Core/layout/ribbon_adaptive_layout.rs"
    sourceLines := "L119-L160"
    summary     := "Every RibbonAdaptiveLayout reduction step monotonically decreases or preserves total ribbon width." },
  { theoremName := "FerroLean.Controls.ribbon_reduction_respects_no_collapse"
    subsystem   := "Components/FerroRibbon"
    sourceFile  := "components/FerroRibbon/src/FerroRibbon.Core/layout/ribbon_adaptive_layout.rs"
    sourceLines := "L122-L125"
    summary     := "RibbonAdaptiveLayout never transitions a group with can_collapse = false into Collapsed state." },
  { theoremName := "FerroLean.Controls.ribbon_reentrancy_mutual_exclusion"
    subsystem   := "Components/FerroRibbon"
    sourceFile  := "components/FerroRibbon/src/FerroRibbon/commands/async_executor.rs"
    sourceLines := "L1-L60"
    summary     := "Ribbon async command execution gate prevents reentrant double-invocation while keeping lock held." },
  { theoremName := "FerroLean.Controls.ribbon_collation_order_laws"
    subsystem   := "Components/FerroRibbon"
    sourceFile  := "components/FerroRibbon/src/FerroRibbon.Platform/search_collation.rs"
    sourceLines := "L1-L60"
    summary     := "Ribbon platform search collation comparison is reflexive and antisymmetric on normalized keys." },
  { theoremName := "FerroLean.Controls.xamlNs_empty_extend_shares_parent"
    subsystem   := "Compiler/XamlX"
    sourceFile  := "external/XamlX/src/XamlX/ast/namespace_scope.rs"
    sourceLines := "L24-L36"
    summary     := "XamlNamespaceScope::new shares its parent handle unchanged when local declarations are empty." },
  { theoremName := "FerroLean.Controls.xamlNs_lookup_local_shadows_parent"
    subsystem   := "Compiler/XamlX"
    sourceFile  := "external/XamlX/src/XamlX/ast/namespace_scope.rs"
    sourceLines := "L59-L64"
    summary     := "XamlNamespaceScope::lookup resolves local namespace declarations before shadowing parent aliases." },
  { theoremName := "FerroLean.Controls.xamlNs_aliases_eq_lookup"
    subsystem   := "Compiler/XamlX"
    sourceFile  := "external/XamlX/src/XamlX/ast/namespace_scope.rs"
    sourceLines := "L59-L77"
    summary     := "XamlNamespaceScope flattened aliases() map agrees point-for-point with recursive lexical lookup at every depth." },
  { theoremName := "FerroLean.Controls.xamlNs_loadConditions_nodup"
    subsystem   := "Compiler/XamlX"
    sourceFile  := "external/XamlX/src/XamlX/ast/namespace_scope.rs"
    sourceLines := "L49-L57"
    summary     := "XamlNamespaceScope::load_conditions preserves outermost-first order with strictly unique (Nodup) conditions." }
]

def allLaws : List LawEntry :=
  lawsChunk0 ++
  lawsChunk1 ++
  lawsChunk2 ++
  lawsChunk3 ++
  lawsChunk4 ++
  lawsChunk5 ++
  lawsChunk6 ++
  lawsChunk7 ++
  lawsChunk8 ++
  lawsChunk9 ++
  lawsChunk10 ++
  lawsChunk11 ++
  lawsChunk12 ++
  lawsChunk13 ++
  lawsChunk14 ++
  lawsChunk15 ++
  lawsChunk16 ++
  lawsChunk17 ++
  lawsChunk18 ++
  lawsChunk19 ++
  lawsChunk20 ++
  lawsChunk21 ++
  lawsChunk22 ++
  lawsChunk23 ++
  lawsChunk24 ++
  lawsChunk25 ++
  lawsChunk26 ++
  lawsChunk27 ++
  lawsChunk28 ++
  lawsChunk29 ++
  lawsChunk30 ++
  lawsChunk31

end FerroLean.Registry
