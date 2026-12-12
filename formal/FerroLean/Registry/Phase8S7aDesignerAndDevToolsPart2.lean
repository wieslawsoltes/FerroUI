import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsPhase8S7aDesignerAndDevToolsPart2 : List LawEntry := [
  { theoremName := "FerroLean.DesignerProject.Tasks.cargo_output_oversized_line_emits_single_omission"
    subsystem   := "Designer Project Cargo Output"
    sourceFile  := "src/FerroUI.Designer.Project/tasks/cargo_output.rs"
    sourceLines := "L7-L34"
    summary     := "Oversized Cargo output FSM suppresses subsequent chunks of an oversized line and emits strictly 1 omission marker before resetting on complete." },
  { theoremName := "FerroLean.DesignerProject.Uri.windows_uri_normalize_rejects_root_escape_and_idempotent"
    subsystem   := "Designer Project Windows URI"
    sourceFile  := "src/FerroUI.Designer.Project/uri/windows.rs"
    sourceLines := "L108-L126"
    summary     := "normalize_segments rejects '..' at empty stack (root escape) and is idempotent on normalized segment lists." },
  { theoremName := "FerroLean.DesignerRsx.Animation.rsx_animation_retime_bounds_and_collision_rejection"
    subsystem   := "Designer RSX Animation Retime"
    sourceFile  := "src/FerroUI.Designer.Rsx/animation/retime.rs"
    sourceLines := "L9-L53"
    summary     := "RsxAnimation::patch_key_times validates every destination time <= duration and rejects duplicate (property, time) collisions." },
  { theoremName := "FerroLean.DesignerRsx.Behaviors.rsx_responsive_valid_class_pseudo_disjoint_partition"
    subsystem   := "Designer RSX Responsive Class"
    sourceFile  := "src/FerroUI.Designer.Rsx/behaviors/responsive.rs"
    sourceLines := "L192-L205"
    summary     := "valid_class partitions pseudo-classes (leading ':') and style classes (no leading ':') disjointly and rejects empty tokens." },
  { theoremName := "FerroLean.DesignerRsx.Styles.rsx_resource_theme_fallback_order_nodup_and_bounds"
    subsystem   := "Designer RSX Theme Fallback Order"
    sourceFile  := "src/FerroUI.Designer.Rsx/styles/resource_theme.rs"
    sourceLines := "L43-L64"
    summary     := "ResourceTheme fallback_order over 5 PaletteLayers starts with Shared, contains itself, is Nodup, and has length 1..4." },
  { theoremName := "FerroLean.DesignerRsx.Columns.rsx_column_array_move_patch_span_exact"
    subsystem   := "Designer RSX Column Array Move"
    sourceFile  := "src/FerroUI.Designer.Rsx/columns/array.rs"
    sourceLines := "L67-L93"
    summary     := "ColumnArray::move_member returns 0 patches on from == to and touches exact span (max - min) + 1 <= n slots otherwise." },
  { theoremName := "FerroLean.DesignerRsx.States.rsx_state_target_resolution_requires_unique_match"
    subsystem   := "Designer RSX State Target Lookup"
    sourceFile  := "src/FerroUI.Designer.Rsx/states/markup.rs"
    sourceLines := "L39-L51"
    summary     := "RSX group_markup resolves a target name strictly when the matching descendant count is exactly 1 (rejecting 0 and >=2)." },
  { theoremName := "FerroLean.DesignerRsx.LocalRust.rsx_local_rust_duplicate_binding_collapses_to_opaque"
    subsystem   := "Designer RSX Local Rust Scope"
    sourceFile  := "src/FerroUI.Designer.Rsx/local_rust/collect.rs"
    sourceLines := "L70-L77"
    summary     := "Collector::add collapses any duplicate binding name to Binding::Opaque, which is permanently absorbing." },
  { theoremName := "FerroLean.DesignerRsx.Names.rsx_selector_scope_template_mixed_monotone"
    subsystem   := "Designer RSX Selector Scope"
    sourceFile  := "src/FerroUI.Designer.Rsx/names/references.rs"
    sourceLines := "L252-L278"
    summary     := "SelectorScope::children never transitions back to View once Template or Mixed is entered, and pure-view selectors preserve scope." },
  { theoremName := "FerroLean.DesignerRsx.Project.rsx_project_children_partition_conservation"
    subsystem   := "Designer RSX Child Projection"
    sourceFile  := "src/FerroUI.Designer.Rsx/project/children.rs"
    sourceLines := "L40-L67"
    summary     := "project_child_collection partitions every member exclusively into projected or opaque, conserving projected + opaque = total." },
  { theoremName := "FerroLean.DesignerRsx.PropertyTransitions.rsx_property_transition_move_len_and_noop"
    subsystem   := "Designer RSX PropertyTransition Move"
    sourceFile  := "src/FerroUI.Designer.Rsx/property_transitions/edit.rs"
    sourceLines := "L170-L190"
    summary     := "RsxPropertyTransitionEdit::Move preserves list length for valid indices and produces 0 changed slots on identity move." },
  { theoremName := "FerroLean.DesignerRsx.Registered.rsx_registered_explicit_property_shadows_base"
    subsystem   := "Designer RSX Registered Control"
    sourceFile  := "src/FerroUI.Designer.Rsx/registered/control.rs"
    sourceLines := "L83-L120"
    summary     := "Class::literal / xaml_property gives explicit registered properties strict precedence over base class fallback." },
  { theoremName := "FerroLean.DesignerRsx.Xaml.rsx_behavior_patch_enforces_shape_and_self_zero_diff"
    subsystem   := "Designer RSX XAML Behavior Patch"
    sourceFile  := "src/FerroUI.Designer.Rsx/xaml/behavior_counterpart.rs"
    sourceLines := "L176-L196"
    summary     := "patch_behavior_models requires matching behavior and action lengths and emits 0 patches when current == next." },
  { theoremName := "FerroLean.DesignerRsx.Commands.rsx_command_slot_members_bounds_and_head_binding"
    subsystem   := "Designer RSX Command Schema"
    sourceFile  := "src/FerroUI.Designer.Rsx/commands/schema.rs"
    sourceLines := "L12-L49"
    summary     := "CommandSlot::members yields [binding] or [binding, param]: length in [1,2], head is binding, and length=2 iff param is Some." },
  { theoremName := "FerroLean.DesignerRsx.ItemTemplates.rsx_view_macro_path_exact_two_accepted_forms"
    subsystem   := "Designer RSX ItemTemplate Syntax"
    sourceFile  := "src/FerroUI.Designer.Rsx/item_templates/syntax.rs"
    sourceLines := "L70-L90"
    summary     := "view_rsx accepts strictly ferroui_view::rsx or ferroui_view::prelude::rsx with empty generic arguments on every segment." },
  { theoremName := "FerroLean.DesignerRsx.LayoutEdits.rsx_removed_subtrees_skips_nested_descendants"
    subsystem   := "Designer RSX Layout Removals"
    sourceFile  := "src/FerroUI.Designer.Rsx/layout_edits/removals.rs"
    sourceLines := "L13-L33"
    summary     := "RemovedSubtrees::record skips nested indices already covered by an ancestor's [start, end) range, preventing double-counting." },
  { theoremName := "FerroLean.DesignerRsx.StateTriggers.rsx_trigger_markup_opaque_empty_and_len_le"
    subsystem   := "Designer RSX State Triggers"
    sourceFile  := "src/FerroUI.Designer.Rsx/state_triggers/markup.rs"
    sourceLines := "L9-L38"
    summary     := "TriggerMarkup::project yields [] on opaque nodes and projects only valid in-scope triggers with count <= items.length." },
  { theoremName := "FerroLean.DesignerSupport.Root.preview_fixture_registry_cap_32_and_nodup"
    subsystem   := "DesignerSupport Preview Fixtures"
    sourceFile  := "src/FerroUI.DesignerSupport/preview_fixtures.rs"
    sourceLines := "L21-L54"
    summary     := "register_preview_fixture rejects duplicates and enforces hard cap <= 32 fixtures per source, leaving entries unchanged on error." },
  { theoremName := "FerroLean.Diagnostics.Root.diagnostics_module_name_prefix_and_identifier_safe"
    subsystem   := "Diagnostics Build ModuleName"
    sourceFile  := "src/FerroUI.Diagnostics/build.rs"
    sourceLines := "L38-L55"
    summary     := "Diagnostics build.rs module_name prefixes compiled_ (len >= 9) and emits only valid lowercase/digit/underscore identifier chars." },
  { theoremName := "FerroLean.RemoteProtocol.Input.remote_physical_key_bijection_0_to_164"
    subsystem   := "Remote Protocol PhysicalKey"
    sourceFile  := "src/FerroUI.Remote.Protocol/input/physical_key.rs"
    sourceLines := "L592-L603"
    summary     := "PhysicalKey::from_value bijects onto the exact contiguous range 0..=164 (165 keys), rejecting negative and >164 codes." }
]

end FerroLean.Registry
