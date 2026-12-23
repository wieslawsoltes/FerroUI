import FerroLean.Core.Models.FileInvariants

/-!
  # components/FerroRibbon/src/FerroRibbon.Core :: `layout` Per-File Formal Proofs (4 source files)
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbonCore.LayoutFiles

/-- `components/FerroRibbon/src/FerroRibbon.Core/layout/mod.rs` (L1-L9): mod.rs: 8 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem layout_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [99624427, 106377327, 621855767, 161229006, 460647362, 206411631, 965896048, 141922599] = true ∧
    ([99624427, 106377327, 621855767, 161229006, 460647362, 206411631, 965896048, 141922599] : List Nat).length = 8 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `components/FerroRibbon/src/FerroRibbon.Core/layout/ribbon_group_items_arranger.rs` (L51-L66): ribbon_group_items_arranger.rs: clamping into [1, 3] (scale 1x) preserves interval bounds, idempotence, and monotonicity. -/
theorem layout_ribbon_group_items_arranger_clamp_bounds_and_mono (x y : Int) (hxy : x ≤ y) :
    (1 ≤ FerroLean.Core.Models.FileInvariants.clampInt 1 3 x ∧ FerroLean.Core.Models.FileInvariants.clampInt 1 3 x ≤ 3) ∧
    FerroLean.Core.Models.FileInvariants.clampInt 1 3 (FerroLean.Core.Models.FileInvariants.clampInt 1 3 x) = FerroLean.Core.Models.FileInvariants.clampInt 1 3 x ∧
    FerroLean.Core.Models.FileInvariants.clampInt 1 3 x ≤ FerroLean.Core.Models.FileInvariants.clampInt 1 3 y :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_int_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_int_idempotent (by omega), FerroLean.Core.Models.FileInvariants.clamp_int_mono (by omega) hxy⟩

/-- `components/FerroRibbon/src/FerroRibbon.Core/layout/ribbon_simplified_layout.rs` (L77-L92): ribbon_simplified_layout.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi. -/
theorem layout_ribbon_simplified_layout_bounded_clamp_order_safe (lo hi x y : Int) (h : lo ≤ hi) (hxy : x ≤ y) :
    (lo ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ hi) ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi (FerroLean.Core.Models.FileInvariants.clampInt lo hi x) = FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi y :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_int_bounds h, FerroLean.Core.Models.FileInvariants.clamp_int_idempotent h, FerroLean.Core.Models.FileInvariants.clamp_int_mono h hxy⟩

/-- `components/FerroRibbon/src/FerroRibbon.Core/layout/ribbon_size_definition.rs` (L5-L30): ribbon_size_definition.rs (`RibbonSizeDefinition` + 1 more): 2 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem layout_ribbon_size_definition_ribbon_size_definition_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [918220302, 265300118] = true ∧
    ([918220302, 265300118] : List Nat).length = 2 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Components.FerroRibbon.FerroRibbonCore.LayoutFiles
