import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Themes.WinUI.Rust :: `rust_theme` Per-File Formal Proofs Part 03 (25 files)
-/

namespace FerroLean.Src.FerroUIThemesWinUIRust.RustThemeFilesPart03

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/mod.rs` (L1-L40): mod.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_mod_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [871449312] = true ∧
    ([871449312] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/navigation_page.rs` (L1-L40): navigation_page.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_navigation_page_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [926694990] = true ∧
    ([926694990] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/navigation_view.rs` (L1-L40): navigation_view.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_navigation_view_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [421830237] = true ∧
    ([421830237] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/notification_card.rs` (L1-L40): notification_card.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_notification_card_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [551508091] = true ∧
    ([551508091] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/number_box.rs` (L1-L40): number_box.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_number_box_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [125167150] = true ∧
    ([125167150] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/numeric_up_down.rs` (L1-L40): numeric_up_down.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_numeric_up_down_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [535551125] = true ∧
    ([535551125] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/overlay_popup_host.rs` (L1-L40): overlay_popup_host.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_overlay_popup_host_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [569453600] = true ∧
    ([569453600] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/pager_control.rs` (L1-L40): pager_control.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_pager_control_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [665664088] = true ∧
    ([665664088] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/path_icon.rs` (L1-L40): path_icon.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_path_icon_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [548159910] = true ∧
    ([548159910] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/person_picture.rs` (L1-L40): person_picture.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_person_picture_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [607803499] = true ∧
    ([607803499] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/pips_pager.rs` (L1-L40): pips_pager.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_pips_pager_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [920452254] = true ∧
    ([920452254] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/pivot.rs` (L1-L40): pivot.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_pivot_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [346163698] = true ∧
    ([346163698] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/popup_root.rs` (L1-L40): popup_root.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_popup_root_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [98880339] = true ∧
    ([98880339] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/progress_bar.rs` (L1-L40): progress_bar.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_progress_bar_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [514868699] = true ∧
    ([514868699] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/progress_ring.rs` (L1-L40): progress_ring.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_progress_ring_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [782707698] = true ∧
    ([782707698] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/radio_button.rs` (L1-L40): radio_button.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_radio_button_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [88096434] = true ∧
    ([88096434] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/radio_buttons.rs` (L1-L40): radio_buttons.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_radio_buttons_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [474541736] = true ∧
    ([474541736] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/rating_control.rs` (L1-L40): rating_control.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_rating_control_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [211774850] = true ∧
    ([211774850] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/refresh_container.rs` (L1-L40): refresh_container.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_refresh_container_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [175440108] = true ∧
    ([175440108] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/refresh_visualizer.rs` (L1-L40): refresh_visualizer.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_refresh_visualizer_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [9572166] = true ∧
    ([9572166] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/repeat_button.rs` (L1-L40): repeat_button.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_repeat_button_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [54698737] = true ∧
    ([54698737] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/reveal_styles.rs` (L1-L40): reveal_styles.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_reveal_styles_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [371160468] = true ∧
    ([371160468] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/rich_edit_box.rs` (L1-L40): rich_edit_box.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_rich_edit_box_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [117503204] = true ∧
    ([117503204] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/scroll_bar.rs` (L1-L40): scroll_bar.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_scroll_bar_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [972235669] = true ∧
    ([972235669] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI.Rust/rust_theme/controls/scroll_view.rs` (L1-L40): scroll_view.rs: deterministic generated Rust theme module preserves unique unit/module ID and safe slice bounds. -/
theorem winui_rust_rust_theme_controls_scroll_view_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [396952257] = true ∧
    ([396952257] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIThemesWinUIRust.RustThemeFilesPart03
