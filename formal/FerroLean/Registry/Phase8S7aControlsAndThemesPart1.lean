import FerroLean.Core.LawEntry

namespace FerroLean.Registry

def lawsPhase8S7aControlsAndThemesPart1 : List LawEntry := [
  { theoremName := "FerroLean.FerroBoardControls.Services.clipboard_monitor_baseline_priming_and_dedup"
    subsystem   := "FerroBoard Clipboard Monitor"
    sourceFile  := "components/FerroBoard/src/FerroBoard.Controls/services/clipboard_monitor.rs"
    sourceLines := "L94-L148"
    summary     := "ClipboardMonitor suppresses first sample after init/stop (baseline capture), ignores empty/None, and suppresses consecutive duplicates." },
  { theoremName := "FerroLean.FerroBoardControls.Views.view_helper_align_field_exact_max_length"
    subsystem   := "FerroBoard View Field Alignment"
    sourceFile  := "components/FerroBoard/src/FerroBoard.Controls/views/view_helpers.rs"
    sourceLines := "L113-L122"
    summary     := "format_one padded alignment preserves text without truncation and yields exact length max(width, text.length) for both left and right." },
  { theoremName := "FerroLean.FerroBoardControls.Themes.keyboard_theme_registry_upsert_preserves_index_bounds"
    subsystem   := "FerroBoard Theme Registry"
    sourceFile  := "components/FerroBoard/src/FerroBoard.Controls/themes/keyboard_themes.rs"
    sourceLines := "L81-L105"
    summary     := "KeyboardThemes Registry upsert updates in-place without growing length or appends at len, keeping all mapped indices < themes.length." },
  { theoremName := "FerroLean.FerroBoardControls.Primitives.uniform_wrap_panel_columns_pos_and_grid_divmod"
    subsystem   := "FerroBoard UniformWrapPanel"
    sourceFile  := "components/FerroBoard/src/FerroBoard.Controls/primitives/uniform_wrap_panel.rs"
    sourceLines := "L43-L121"
    summary     := "UniformWrapPanel columns >= 1 unconditionally (capped by maxCols when > 0) so grid indexing (i/cols, i%cols) never traps." },
  { theoremName := "FerroLean.FerroBoardControls.Input.text_box_input_replace_clamp_and_max_length_bound"
    subsystem   := "FerroBoard TextBox Input Target"
    sourceFile  := "components/FerroBoard/src/FerroBoard.Controls/input/text_box_input_target.rs"
    sourceLines := "L217-L246"
    summary     := "TextBoxInputTarget clamps replacement range into [0, curLen] and truncates insertion to respect max_length." },
  { theoremName := "FerroLean.FerroBoardControls.Icons.icon_factory_none_excluded_and_register_invalidates"
    subsystem   := "FerroBoard IconFactory Cache"
    sourceFile  := "components/FerroBoard/src/FerroBoard.Controls/icons/icon_factory.rs"
    sourceLines := "L73-L92"
    summary     := "IconFactory excludes KeyIcon::None (0) unconditionally, invalidates stale parsed cache on register, and exposes registered non-zero icons." },
  { theoremName := "FerroLean.FerroBoardCore.Text.utf16_surrogate_pair_decode_range_and_injective"
    subsystem   := "FerroBoard Grapheme UTF-16"
    sourceFile  := "components/FerroBoard/src/FerroBoard.Core/text/grapheme.rs"
    sourceLines := "L13-L31"
    summary     := "UTF-16 surrogate pair decoding maps valid (high, low) injectively into supplementary Unicode scalars [0x10000, 0x10FFFF]." },
  { theoremName := "FerroLean.FerroBoardCore.Layouts.key_rect_deflate_nonneg_and_subset_containment"
    subsystem   := "FerroBoard KeyRect Geometry"
    sourceFile  := "components/FerroBoard/src/FerroBoard.Core/layouts/computed_keyboard.rs"
    sourceLines := "L41-L72"
    summary     := "KeyRect::deflate yields non-negative dimensions, every point in deflated rect lies inside original rect, and empty rects contain no points." },
  { theoremName := "FerroLean.FerroBoardCore.Engine.engine_shift_state_capslock_sticky_and_double_tap"
    subsystem   := "FerroBoard ShiftState Automaton"
    sourceFile  := "components/FerroBoard/src/FerroBoard.Core/engine/shift_state.rs"
    sourceLines := "L54-L147"
    summary     := "EngineShiftState keeps CapsLock sticky across characters, freezes state while held, and transitions Unshifted->ShiftedManual->CapsLock on double tap." },
  { theoremName := "FerroLean.FerroBoardCore.Editor.editor_undo_redo_roundtrip_and_max_steps_bound"
    subsystem   := "FerroBoard Editor Undo Stack"
    sourceFile  := "components/FerroBoard/src/FerroBoard.Core/editor/editor_controller.rs"
    sourceLines := "L512-L564"
    summary     := "EditorController undo/redo are exact inverses conserving total stack depth, and recordUndo caps undo <= maxSteps while clearing redo." },
  { theoremName := "FerroLean.FerroBoardCore.Emoji.emoji_history_mru_cap_and_fitzpatrick_bijection"
    subsystem   := "FerroBoard Emoji History & Tones"
    sourceFile  := "components/FerroBoard/src/FerroBoard.Core/emoji/emoji_history.rs"
    sourceLines := "L70-L94"
    summary     := "EmojiHistory::add deduplicates, caps length <= maxRecent with head=emoji (maxRecent>=1), and Fitzpatrick skin tones biject onto 1..5." },
  { theoremName := "FerroLean.FerroBoardCore.Keys.key_code_character_internal_disjoint_and_subranges"
    subsystem   := "FerroBoard KeyCode Partition"
    sourceFile  := "components/FerroBoard/src/FerroBoard.Core/keys/key_code.rs"
    sourceLines := "L5-L113"
    summary     := "KeyCode character [1..0x10FFFF] and internal [-9999..-1] ranges are disjoint, 0 is neither, currency slots lie in internal, spaces in character." },
  { theoremName := "FerroLean.FerroBoardCore.Root.shared_event_monotonic_token_fresh_and_wf"
    subsystem   := "FerroBoard SharedEvent Tokens"
    sourceFile  := "components/FerroBoard/src/FerroBoard.Core/events.rs"
    sourceLines := "L13-L44"
    summary     := "SharedEvent monotonic token allocator yields strictly positive fresh tokens outside all active handlers while preserving bound < nextId." },
  { theoremName := "FerroLean.FerroBoardCore.Input.pointer_map_slot_freelist_conservation"
    subsystem   := "FerroBoard PointerMap Freelist"
    sourceFile  := "components/FerroBoard/src/FerroBoard.Core/input/keyboard_touch_processor.rs"
    sourceLines := "L149-L196"
    summary     := "PointerMap conserves active + free = total_slots across both freelist reuse, append, and removal while strictly bumping version." },
  { theoremName := "FerroLean.FerroBoardCore.Resources.embedded_resources_bom_skip_in_bounds_and_utf32_priority"
    subsystem   := "FerroBoard Embedded BOM Decode"
    sourceFile  := "components/FerroBoard/src/FerroBoard.Core/resources/embedded_resources.rs"
    sourceLines := "L73-L93"
    summary     := "decode_text BOM classifier guarantees skip <= bytes.length, width in {1,2,4}, and UTF-32LE beats UTF-16LE prefix." },
  { theoremName := "FerroLean.FerroBoardCore.Settings.keyboard_settings_clamp_bounds_idempotent_dedup"
    subsystem   := "FerroBoard Keyboard Settings"
    sourceFile  := "components/FerroBoard/src/FerroBoard.Core/settings/keyboard_settings.rs"
    sourceLines := "L433-L498"
    summary     := "KeyboardSettings delay clamp pins values into [lo, hi] idempotently and suppresses duplicate PropertyChanged notifications." },
  { theoremName := "FerroLean.FerroBoardCore.Glide.glide_gesture_trail_cap_500_preserved"
    subsystem   := "FerroBoard Glide Trail Buffer"
    sourceFile  := "components/FerroBoard/src/FerroBoard.Core/glide/glide_typing_classifier.rs"
    sourceLines := "L93-L98"
    summary     := "Gesture::add bounds trail points to <= 500 across any input stream, growing strictly below 500 and saturating at 500." },
  { theoremName := "FerroLean.FerroBoardCore.Serialization.strict_json_last_member_wins_and_frame_preserved"
    subsystem   := "FerroBoard Strict JSON Lookup"
    sourceFile  := "components/FerroBoard/src/FerroBoard.Core/serialization/strict_json.rs"
    sourceLines := "L90-L97"
    summary     := "StrictJsonValue::get reverse-scan resolves duplicate keys to the last member while leaving other keys unchanged." },
  { theoremName := "FerroLean.FerroRibbon.Controls.ribbon_dialog_deferral_oneshot_and_generation_fence"
    subsystem   := "FerroRibbon Dialog Lifecycle"
    sourceFile  := "components/FerroRibbon/src/FerroRibbon/controls/ribbon_dialog_lifecycle.rs"
    sourceLines := "L42-L101"
    summary     := "RibbonDialog closing deferrals are one-shot and generation-fenced so stale deferrals after generation bump never close a new dialog." },
  { theoremName := "FerroLean.FerroRibbon.Metadata.ribbon_visibility_converter_retraction_and_idempotent"
    subsystem   := "FerroRibbon Visibility Converter"
    sourceFile  := "components/FerroRibbon/src/FerroRibbon/metadata/input_template_values.rs"
    sourceLines := "L11-L40"
    summary     := "VisibilityConverter maps Visible(0)<->true, Collapsed(1)<->false as right-inverse and idempotently normalizes non-zero values to 1." },
  { theoremName := "FerroLean.FerroRibbon.Primitives.ribbon_popup_placement_stays_inside_4px_margins"
    subsystem   := "FerroRibbon Popup Placement"
    sourceFile  := "components/FerroRibbon/src/FerroRibbon/primitives/ribbon_popup_placement.rs"
    sourceLines := "L81-L104"
    summary     := "RibbonPopupPlacement clamps and flips popup coordinates to stay strictly within 4px margins whenever the popup fits the window." },
  { theoremName := "FerroLean.FerroRibbon.Mvvm.ribbon_template_resource_lookup_precedence_and_null_stop"
    subsystem   := "FerroRibbon Template Resources"
    sourceFile  := "components/FerroRibbon/src/FerroRibbon/mvvm/custom_template_resources.rs"
    sourceLines := "L40-L74"
    summary     := "CustomTemplateResources honors strict precedence own (including present-null Some None) > merged > theme > system fallback." },
  { theoremName := "FerroLean.FerroRibbon.Compat.ribbon_slider_closest_step_bounds_and_tie_break"
    subsystem   := "FerroRibbon Slider Step Math"
    sourceFile  := "components/FerroRibbon/src/FerroRibbon/compat/slider_math.rs"
    sourceLines := "L22-L34"
    summary     := "Slider closest_step picks the nearest grid step within [lo, hi] and breaks equidistant ties to previous." },
  { theoremName := "FerroLean.FerroRibbon.Root.ribbon_enum_declarations_contiguous_zero_based"
    subsystem   := "FerroRibbon Enum Declarations"
    sourceFile  := "components/FerroRibbon/src/FerroRibbon/enum_declarations.rs"
    sourceLines := "L8-L134"
    summary     := "FerroRibbon exported enum declarations assign contiguous zero-based pairwise-distinct ABI discriminants." },
  { theoremName := "FerroLean.FerroRibbon.Theming.shared_theme_host_refcount_notify_edges_and_roundtrip"
    subsystem   := "FerroRibbon SharedThemeInclude"
    sourceFile  := "components/FerroRibbon/src/FerroRibbon/theming/shared_theme_include.rs"
    sourceLines := "L39-L70"
    summary     := "SharedThemeInclude attach/detach fires notifications solely on 0->1 and 1->0 transitions and preserves refcount >= 0." },
  { theoremName := "FerroLean.FerroRibbon.Localization.ribbon_culture_invariant_never_fails_missing_data"
    subsystem   := "FerroRibbon Culture Guard"
    sourceFile  := "components/FerroRibbon/src/FerroRibbon/localization/mod.rs"
    sourceLines := "L146-L172"
    summary     := "RibbonFrameworkCulture never fails with missing locale data under invariant culture and requires number data for negatives/floats." },
  { theoremName := "FerroLean.FerroRibbon.Search.ribbon_culture_compare_rules_most_specific_wins"
    subsystem   := "FerroRibbon Culture Search Chain"
    sourceFile  := "components/FerroRibbon/src/FerroRibbon/search/culture_bridge.rs"
    sourceLines := "L9-L19"
    summary     := "current_compare_rules returns None on invariant root and picks the most-specific non-invariant culture rules along the parent chain." },
  { theoremName := "FerroLean.FerroRibbonCore.Model.ribbon_model_merger_ordered_insert_preserves_sorted"
    subsystem   := "FerroRibbon Model Merger"
    sourceFile  := "components/FerroRibbon/src/FerroRibbon.Core/model/ribbon_model_merger.rs"
    sourceLines := "L167-L184"
    summary     := "RibbonModelMerger::insert preserves non-decreasing order and increases list length by 1." },
  { theoremName := "FerroLean.FerroRibbonCore.Root.ribbon_customization_move_target_always_in_bounds"
    subsystem   := "FerroRibbon Customization Editor"
    sourceFile  := "components/FerroRibbon/src/FerroRibbon.Core/customization_editor.rs"
    sourceLines := "L736-L751"
    summary     := "move_ids clamps target = clamp(index + delta, 0, n - 1) strictly into [0, n) for every non-empty list." },
  { theoremName := "FerroLean.FerroRibbonCore.Localization.ribbon_registry_gate_reentrant_depth_owner_invariant"
    subsystem   := "FerroRibbon RegistryGate Lock"
    sourceFile  := "components/FerroRibbon/src/FerroRibbon.Core/localization/registry.rs"
    sourceLines := "L95-L136"
    summary     := "RegistryGate enter/drop preserves (depth = 0 <-> owner = none), releasing owner solely on outermost drop (depth 1 -> 0)." },
  { theoremName := "FerroLean.FerroRibbonCore.State.ribbon_state_entries_vacant_slot_conservation"
    subsystem   := "FerroRibbon State Entries Map"
    sourceFile  := "components/FerroRibbon/src/FerroRibbon.Core/state/ribbon_state_entries.rs"
    sourceLines := "L54-L81"
    summary     := "RibbonStateEntries conserves live + vacant = capacity across vacant-reuse insert, append insert, update, remove, and clear." },
  { theoremName := "FerroLean.FerroRibbonCore.Theming.ribbon_color_argb_pack_unpack_exact_bijection"
    subsystem   := "FerroRibbon Color ARGB Pack"
    sourceFile  := "components/FerroRibbon/src/FerroRibbon.Core/theming/ribbon_color.rs"
    sourceLines := "L50-L89"
    summary     := "RibbonColor 32-bit ARGB pack/unpack is an exact bijection on bytes < 256 and normalizes 3/6/8-digit hex to 8 digits." },
  { theoremName := "FerroLean.FerroRibbonCore.Commands.ribbon_modifier_meta_as_control_idempotent_and_preserves"
    subsystem   := "FerroRibbon KeyGesture Modifiers"
    sourceFile  := "components/FerroRibbon/src/FerroRibbon.Core/commands/ribbon_key_gesture.rs"
    sourceLines := "L198-L205"
    summary     := "RibbonModifierKeys Meta-as-Control normalization clears META, sets CONTROL, preserves SHIFT/ALT, and is idempotent." },
  { theoremName := "FerroLean.FerroRibbonCore.Search.ribbon_search_recent_mru_nodup_and_bounded"
    subsystem   := "FerroRibbon Search MRU"
    sourceFile  := "components/FerroRibbon/src/FerroRibbon.Core/search/ribbon_search_engine.rs"
    sourceLines := "L223-L245"
    summary     := "RibbonSearchEngine::mark_used preserves Nodup, caps recent length <= max(maxRecent, 0), and puts id at head when maxRecent >= 1." },
  { theoremName := "FerroLean.FerroRibbonCore.Text.ordinal_ascii_fold_idempotent_and_hash_sound"
    subsystem   := "FerroRibbon Ordinal Text Fold"
    sourceFile  := "components/FerroRibbon/src/FerroRibbon.Core/text/ordinal.rs"
    sourceLines := "L24-L58"
    summary     := "OrdinalKey ASCII case folding is idempotent and yields an equivalence relation sound with respect to hash inputs." }
]

end FerroLean.Registry
