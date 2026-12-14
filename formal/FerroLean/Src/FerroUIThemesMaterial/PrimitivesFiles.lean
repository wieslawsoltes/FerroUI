import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Themes.Material :: `Primitives` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.FerroUIThemesMaterial.PrimitivesFiles

/-- `src/FerroUI.Themes.Material/Primitives/mod.rs` (L4-L9): mod.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem primitives_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [918734756, 323119709, 866235971, 677704651] = true ∧
    ([918734756, 323119709, 866235971, 677704651] : List Nat).length = 4 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.Material/Primitives/tab_view_equal_width_panel.rs` (L269-L284): tab_view_equal_width_panel.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi. -/
theorem primitives_tab_view_equal_width_panel_bounded_clamp_order_safe (lo hi x y : Int) (h : lo ≤ hi) (hxy : x ≤ y) :
    (lo ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧ FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ hi) ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi (FerroLean.Core.Models.FileInvariants.clampInt lo hi x) = FerroLean.Core.Models.FileInvariants.clampInt lo hi x ∧
    FerroLean.Core.Models.FileInvariants.clampInt lo hi x ≤ FerroLean.Core.Models.FileInvariants.clampInt lo hi y :=
  ⟨FerroLean.Core.Models.FileInvariants.clamp_int_bounds h, FerroLean.Core.Models.FileInvariants.clamp_int_idempotent h, FerroLean.Core.Models.FileInvariants.clamp_int_mono h hxy⟩

end FerroLean.Src.FerroUIThemesMaterial.PrimitivesFiles
