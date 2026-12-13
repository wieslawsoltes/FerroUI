import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsPhase8S5aCoreFramework : List LawEntry := [
  { theoremName := "FerroLean.Base.Platform.pixel_format_bpp_pos_and_alpha_byte_aligned"
    subsystem   := "Core Platform"
    sourceFile  := "src/FerroUI.Base/platform/pixel_format.rs"
    sourceLines := "L42-L59"
    summary     := "PixelFormat::bits_per_pixel maps all 16 formats into [1,64] and every alpha format has bpp >= 32 and byte-aligned." },
  { theoremName := "FerroLean.Base.Reactive.composite_disposable_dispose_idempotent_and_absorbing"
    subsystem   := "Core Reactive"
    sourceFile  := "src/FerroUI.Base/reactive/composite_disposable.rs"
    sourceLines := "L35-L125"
    summary     := "CompositeDisposable dispose is idempotent, clears items, and absorbs all subsequent add calls." },
  { theoremName := "FerroLean.Base.Diagnostics.perf_counters_since_plus_monoid_laws"
    subsystem   := "Core Diagnostics"
    sourceFile  := "src/FerroUI.Base/diagnostics/perf_counters.rs"
    sourceLines := "L591-L636"
    summary     := "PerfCountersSnapshot saturating_sub `since` and `plus` obey (a+b)-b=a, a-a=0, and a<=b -> (b-a)+a=b." },
  { theoremName := "FerroLean.Base.Collections.ferro_list_reorder_preserves_length_and_identity_noop"
    subsystem   := "Core Collections"
    sourceFile  := "src/FerroUI.Base/collections/ferro_list.rs"
    sourceLines := "L430-L456"
    summary     := "FerroList::reorder_without_notify preserves list length on valid permutations and is a no-op for identity." },
  { theoremName := "FerroLean.Base.Metadata.find_markup_methods_skips_inherited_statics"
    subsystem   := "Core Metadata"
    sourceFile  := "src/FerroUI.Base/metadata/members.rs"
    sourceLines := "L36-L77"
    summary     := "find_markup_methods excludes static methods at depth > 0 while retaining own static methods at depth = 0." },
  { theoremName := "FerroLean.Base.MarkupTypes.set_list_capacity_rejects_negative_and_under_count"
    subsystem   := "Core MarkupTypes"
    sourceFile  := "src/FerroUI.Base/markup_types/plain.rs"
    sourceLines := "L41-L109"
    summary     := "set_list_capacity admits integer capacity iff capacity >= 0 and capacity >= list.count." },
  { theoremName := "FerroLean.Base.Numerics.matrix3x2_identity_det_and_multiplicative"
    subsystem   := "Core Numerics"
    sourceFile  := "src/FerroUI.Base/numerics/matrix3x2.rs"
    sourceLines := "L30-L296"
    summary     := "Matrix3x2 determinant m11*m22 - m21*m12 equals 1 on identity/translation and is multiplicative over composition." },
  { theoremName := "FerroLean.Base.Logging.string_log_sink_severity_monotone_and_fatal_enabled"
    subsystem   := "Core Logging"
    sourceFile  := "src/FerroUI.Base/logging/string_log_sink.rs"
    sourceLines := "L95-L98"
    summary     := "StringLogSink::is_enabled is upward-monotone in severity level [0..5] and always enables Fatal (5) when area matches." },
  { theoremName := "FerroLean.Base.LogicalTree.logical_ancestors_self_head_and_none_false"
    subsystem   := "Core LogicalTree"
    sourceFile  := "src/FerroUI.Base/logical_tree/logical_extensions.rs"
    sourceLines := "L66-L160"
    summary     := "get_self_and_logical_ancestors prepends self to ancestors, and is_logical_ancestor_of returns false on None target." },
  { theoremName := "FerroLean.Base.Visual.theme_shadow_caster_three_tier_precedence"
    subsystem   := "Core Visual"
    sourceFile  := "src/FerroUI.Base/visual/theme_shadow.rs"
    sourceLines := "L35-L51"
    summary     := "Visual::theme_shadow_caster enforces 3-tier precedence: delegation suppresses all, popup shadow overrides self, else self." },
  { theoremName := "FerroLean.BuildScan.Scanner.integer_range_widening_nested_and_nonempty"
    subsystem   := "Build Scan"
    sourceFile  := "src/FerroUI.Build.Scan/scanner/constants.rs"
    sourceLines := "L34-L104"
    summary     := "Build.Scan integer_range intervals satisfy strict widening containment i8 subset i16 subset i32 and u8 subset u16 subset u32." },
  { theoremName := "FerroLean.AnimatedVisuals.Visuals.frame_to_progress_zero_safe_and_monotone"
    subsystem   := "AnimatedVisuals"
    sourceFile  := "src/FerroUI.AnimatedVisuals/visuals/mod.rs"
    sourceLines := "L74-L80"
    summary     := "frame_to_progress guards zero frame_count to 0, maps frame 0 to 0, and is monotone bounded in [0,1000] on [0, frame_count]." },
  { theoremName := "FerroLean.BuildTasks.TypeSystem.model_class_assignable_reflexive_on_self_chain"
    subsystem   := "Build Tasks"
    sourceFile  := "src/FerroUI.Build.Tasks/type_system/emit_types.rs"
    sourceLines := "L73-L144"
    summary     := "ModelClass::is_assignable_from is reflexive whenever self.position is head of self.chain and transitive on suffix-closed chains." },
  { theoremName := "FerroLean.View.Behavior.scope_target_name_priority_and_unique_fallback"
    subsystem   := "View"
    sourceFile  := "src/FerroUI.View/behavior/mount.rs"
    sourceLines := "L59-L77"
    summary     := "View behavior Scope::target prioritizes NameScope hit over descendant search and requires unique match count = 1 on fallback." },
  { theoremName := "FerroLean.View.TreeDataGridColumns.cell_template_resource_key_exclusive_with_inline"
    subsystem   := "View"
    sourceFile  := "src/FerroUI.View/tree_data_grid_columns/bindings.rs"
    sourceLines := "L77-L91"
    summary     := "cell_template_resource_key clears any inline cell_template before installing Some(key), enforcing source exclusivity." },
  { theoremName := "FerroLean.View.VisualStates.visual_states_native_tick_floor_100ns_and_rule_count"
    subsystem   := "View"
    sourceFile  := "src/FerroUI.View/visual_states/styles.rs"
    sourceLines := "L11-L82"
    summary     := "Visual state animations floor duration at NATIVE_TICK = 100ns (> 0) and build_style emits states + routes rules." }
]

end FerroLean.Registry
