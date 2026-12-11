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
    sourceFile  := "src/FerroUI.Base/media/text_formatting/unicode/bidi_reorderer.rs"
    sourceLines := "L155-L175"
    summary     := "UAX #9 Rule L1 resolves TextEndOfLine to paragraph embedding level (1 in RTL, 0 in LTR)." },
  { theoremName := "FerroLean.Text.bidi_implicit_bounded_126"
    subsystem   := "Text/Unicode"
    sourceFile  := "src/FerroUI.Base/media/text_formatting/unicode/bidi_algorithm.rs"
    sourceLines := "L1-L120"
    summary     := "UAX #9 implicit level resolution from explicit level <= 125 stays <= 126." },
  { theoremName := "FerroLean.Text.bidi_l2_reverse_involutive"
    subsystem   := "Text/Unicode"
    sourceFile  := "src/FerroUI.Base/media/text_formatting/unicode/bidi_reorderer.rs"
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
  lawsChunk20

end FerroLean.Registry
