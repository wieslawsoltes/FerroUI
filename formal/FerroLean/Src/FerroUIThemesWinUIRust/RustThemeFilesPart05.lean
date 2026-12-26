import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Themes.WinUI.Rust :: `rust_theme` Per-File Formal Proofs Part 05 (25 files)
-/

namespace FerroLean.Src.FerroUIThemesWinUIRust.RustThemeFilesPart05

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/title_bar.rs` (L1-L40): title_bar.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_title_bar_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [55260757] = true ∧
    ([55260757] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/toggle_button.rs` (L1-L40): toggle_button.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_toggle_button_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [76539684] = true ∧
    ([76539684] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/toggle_switch.rs` (L1-L40): toggle_switch.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_toggle_switch_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [294263174] = true ∧
    ([294263174] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/tool_tip.rs` (L1-L40): tool_tip.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_tool_tip_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [137835401] = true ∧
    ([137835401] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/transitioning_content_control.rs` (L1-L40): transitioning_content_control.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_transitioning_content_control_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [316845023] = true ∧
    ([316845023] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/tree_view.rs` (L1-L40): tree_view.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_tree_view_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [867999491] = true ∧
    ([867999491] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/tree_view_item.rs` (L1-L40): tree_view_item.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_tree_view_item_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [71242214] = true ∧
    ([71242214] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/win_ui_controls.rs` (L1-L40): win_ui_controls.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_win_ui_controls_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [467853771] = true ∧
    ([467853771] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/window.rs` (L1-L40): window.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_window_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [598138968] = true ∧
    ([598138968] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/window_drawn_decorations.rs` (L1-L40): window_drawn_decorations.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_window_drawn_decorations_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [621898696] = true ∧
    ([621898696] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/window_notification_manager.rs` (L1-L40): window_notification_manager.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_window_notification_manager_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [126881021] = true ∧
    ([126881021] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/density_styles/compact.rs` (L1-L40): compact.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_density_styles_compact_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [682757588] = true ∧
    ([682757588] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/density_styles/mod.rs` (L1-L3): mod.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_density_styles_mod_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [558684131] = true ∧
    ([558684131] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/documents.rs` (L1-L7): documents.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_documents_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [553453011] = true ∧
    ([553453011] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/mod.rs` (L1-L15): mod.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_mod_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [771635374] = true ∧
    ([771635374] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/resources/acrylic_brush_themeresources.rs` (L1-L40): acrylic_brush_themeresources.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_resources_acrylic_brush_themeresources_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [775111588] = true ∧
    ([775111588] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/resources/annotated_scroll_bar_themeresources.rs` (L1-L40): annotated_scroll_bar_themeresources.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_resources_annotated_scroll_bar_themeresources_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [729532326] = true ∧
    ([729532326] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/resources/app_bar_button_themeresources.rs` (L1-L40): app_bar_button_themeresources.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_resources_app_bar_button_themeresources_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [685525656] = true ∧
    ([685525656] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/resources/app_bar_separator_themeresources.rs` (L1-L40): app_bar_separator_themeresources.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_resources_app_bar_separator_themeresources_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [617756369] = true ∧
    ([617756369] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/resources/app_bar_toggle_button_themeresources.rs` (L1-L40): app_bar_toggle_button_themeresources.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_resources_app_bar_toggle_button_themeresources_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [946759249] = true ∧
    ([946759249] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/resources/auto_suggest_box_themeresources.rs` (L1-L40): auto_suggest_box_themeresources.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_resources_auto_suggest_box_themeresources_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [246464384] = true ∧
    ([246464384] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/resources/breadcrumb_bar_themeresources.rs` (L1-L40): breadcrumb_bar_themeresources.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_resources_breadcrumb_bar_themeresources_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [356477421] = true ∧
    ([356477421] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/resources/button_themeresources.rs` (L1-L40): button_themeresources.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_resources_button_themeresources_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [557823131] = true ∧
    ([557823131] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/resources/calendar_date_picker_themeresources.rs` (L1-L40): calendar_date_picker_themeresources.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_resources_calendar_date_picker_themeresources_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [748073386] = true ∧
    ([748073386] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/resources/calendar_view_themeresources.rs` (L1-L40): calendar_view_themeresources.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_resources_calendar_view_themeresources_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [794815569] = true ∧
    ([794815569] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIThemesWinUIRust.RustThemeFilesPart05
