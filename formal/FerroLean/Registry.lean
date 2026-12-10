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
  lawsChunk10

end FerroLean.Registry
