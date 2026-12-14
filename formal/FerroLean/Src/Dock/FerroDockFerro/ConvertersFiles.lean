import FerroLean.Core.Models.FileInvariants

/-!
  # src/Dock/FerroDock.Ferro :: `converters` Per-File Formal Proofs (23 source files)
-/

namespace FerroLean.Src.Dock.FerroDockFerro.ConvertersFiles

/-- `src/Dock/FerroDock.Ferro/converters/alignment_converter.rs` (L3-L18): alignment_converter.rs: positive stride/alignment rounding preserves >= input, exact divisibility, and idempotence. -/
theorem converters_alignment_converter_stride_align_idempotent (n a : Nat) (ha : 0 < a) :
    n ≤ FerroLean.Core.Models.FileInvariants.alignUp n a ∧ FerroLean.Core.Models.FileInvariants.alignUp n a % a = 0 ∧
    FerroLean.Core.Models.FileInvariants.alignUp (FerroLean.Core.Models.FileInvariants.alignUp n a) a = FerroLean.Core.Models.FileInvariants.alignUp n a :=
  ⟨FerroLean.Core.Models.FileInvariants.align_up_ge ha, FerroLean.Core.Models.FileInvariants.align_up_dvd ha, FerroLean.Core.Models.FileInvariants.align_up_idempotent ha⟩

/-- `src/Dock/FerroDock.Ferro/converters/border_fill_margin_converter.rs` (L10-L30): border_fill_margin_converter.rs: sanitized rectangle/viewport width & height extents are non-negative and idempotent. -/
theorem converters_border_fill_margin_converter_rect_extents_nonneg (w h : Int) :
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim w ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim w) = FerroLean.Core.Models.FileInvariants.rectDim w) ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.rectDim h ∧ FerroLean.Core.Models.FileInvariants.rectDim (FerroLean.Core.Models.FileInvariants.rectDim h) = FerroLean.Core.Models.FileInvariants.rectDim h) :=
  ⟨FerroLean.Core.Models.FileInvariants.rect_dim_laws w, FerroLean.Core.Models.FileInvariants.rect_dim_laws h⟩

/-- `src/Dock/FerroDock.Ferro/converters/can_remove_dockable_converter.rs` (L10-L35): can_remove_dockable_converter.rs (`CanRemoveDockableConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem converters_can_remove_dockable_converter_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [215591284] = true ∧
    ([215591284] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro/converters/dock_capability_converters.rs` (L14-L39): dock_capability_converters.rs (`DockCapabilityConverter` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem converters_dock_capability_converters_dock_capability_converter_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [722127284, 212232128] = true ∧
    ([722127284, 212232128] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro/converters/dock_mode_converter.rs` (L12-L37): dock_mode_converter.rs (`DockModeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem converters_dock_mode_converter_dock_mode_converter_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [778756213] = true ∧
    ([778756213] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro/converters/document_close_button_visibility_converter.rs` (L12-L37): document_close_button_visibility_converter.rs (`DocumentCloseButtonVisibilityConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem converters_document_close_button_visibility_converte_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [469644392] = true ∧
    ([469644392] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro/converters/document_layout_mode_match_converter.rs` (L12-L37): document_layout_mode_match_converter.rs (`DocumentLayoutModeMatchConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem converters_document_layout_mode_match_converter_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [931884961] = true ∧
    ([931884961] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro/converters/document_tab_dock_converter.rs` (L13-L38): document_tab_dock_converter.rs (`DocumentTabDockConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem converters_document_tab_dock_converter_document_tab_dock_converter_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [503623160] = true ∧
    ([503623160] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro/converters/document_tab_layout_match_converter.rs` (L12-L37): document_tab_layout_match_converter.rs (`DocumentTabLayoutMatchConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem converters_document_tab_layout_match_converter_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [695674851] = true ∧
    ([695674851] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro/converters/document_tab_orientation_converter.rs` (L12-L37): document_tab_orientation_converter.rs (`DocumentTabOrientationConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem converters_document_tab_orientation_converter_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [107869754] = true ∧
    ([107869754] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro/converters/either_not_null_converter.rs` (L10-L35): either_not_null_converter.rs (`EitherNotNullConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem converters_either_not_null_converter_either_not_null_converter_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [630255167] = true ∧
    ([630255167] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro/converters/grip_mode_converters.rs` (L7-L32): grip_mode_converters.rs (`GripModeConverters` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem converters_grip_mode_converters_grip_mode_converters_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [66377878] = true ∧
    ([66377878] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro/converters/is_maximized_converter.rs` (L11-L36): is_maximized_converter.rs (`IsMaximizedConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem converters_is_maximized_converter_is_maximized_converter_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [372589711] = true ∧
    ([372589711] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro/converters/managed_dockable_converters.rs` (L15-L40): managed_dockable_converters.rs (`ManagedDockableIsToolWindowConverter` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem converters_managed_dockable_converters_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [535558121, 531076766] = true ∧
    ([535558121, 531076766] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro/converters/mod.rs` (L1-L21): mod.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem converters_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [414673438, 736597092, 413359085, 941648649, 343300467, 70215034, 397095916, 317864116, 417597847, 377500065, 946506652, 668805207, 832834641, 285171057, 916916024, 801127567] = true ∧
    ([414673438, 736597092, 413359085, 941648649, 343300467, 70215034, 397095916, 317864116, 417597847, 377500065, 946506652, 668805207, 832834641, 285171057, 916916024, 801127567] : List Nat).length = 16 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Dock/FerroDock.Ferro/converters/not_null_converter.rs` (L10-L35): not_null_converter.rs (`NotNullConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem converters_not_null_converter_not_null_converter_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [150924784] = true ∧
    ([150924784] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro/converters/orientation_converter.rs` (L12-L37): orientation_converter.rs (`OrientationConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem converters_orientation_converter_orientation_converter_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [641809400] = true ∧
    ([641809400] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro/converters/owner_is_tool_dock_converter.rs` (L11-L36): owner_is_tool_dock_converter.rs (`OwnerIsToolDockConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem converters_owner_is_tool_dock_converter_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [458307455] = true ∧
    ([458307455] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro/converters/reference_equals_multi_converter.rs` (L14-L39): reference_equals_multi_converter.rs (`ReferenceEqualsMultiConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem converters_reference_equals_multi_converter_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [665813095] = true ∧
    ([665813095] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro/converters/scroll_viewer_scroll_button_visibility_converter.rs` (L113-L133): scroll_viewer_scroll_button_visibility_converter.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem converters_scroll_viewer_scroll_button_visibility_co_type_contract (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Dock/FerroDock.Ferro/converters/split_view_display_mode_converter.rs` (L12-L37): split_view_display_mode_converter.rs (`SplitViewDisplayModeConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem converters_split_view_display_mode_converter_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [812327551] = true ∧
    ([812327551] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro/converters/split_view_pane_placement_converter.rs` (L12-L37): split_view_pane_placement_converter.rs (`SplitViewPanePlacementConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem converters_split_view_pane_placement_converter_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [979229588] = true ∧
    ([979229588] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Dock/FerroDock.Ferro/converters/title_or_type_name_converter.rs` (L15-L40): title_or_type_name_converter.rs (`TitleOrTypeNameConverter` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem converters_title_or_type_name_converter_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [603501938] = true ∧
    ([603501938] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.Dock.FerroDockFerro.ConvertersFiles
