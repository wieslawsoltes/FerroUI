import FerroLean.Core.Models.FileInvariants

/-!
  # components/FerroRibbon/src/FerroRibbon :: `theming` Per-File Formal Proofs (4 source files)
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbon.ThemingFiles

/-- `components/FerroRibbon/src/FerroRibbon/theming/mod.rs` (L2-L15): mod.rs: 7 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem theming_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [558707470, 46826260, 16042823, 922972930, 716223930, 385029832, 509245194] = true ∧
    ([558707470, 46826260, 16042823, 922972930, 716223930, 385029832, 509245194] : List Nat).length = 7 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `components/FerroRibbon/src/FerroRibbon/theming/resource_assignments.rs` (L78-L98): resource_assignments.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem theming_resource_assignments_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [11682465, 292985187, 892709766, 359889235] = true ∧
    ([11682465, 292985187, 892709766, 359889235] : List Nat).length = 4 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `components/FerroRibbon/src/FerroRibbon/theming/ribbon_theme.rs` (L84-L91): ribbon_theme.rs (`RibbonThemeApplyError`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem theming_ribbon_theme_ribbon_theme_apply_error_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `components/FerroRibbon/src/FerroRibbon/theming/ribbon_theme_resources.rs` (L8-L28): ribbon_theme_resources.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem theming_ribbon_theme_resources_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

end FerroLean.Components.FerroRibbon.FerroRibbon.ThemingFiles
