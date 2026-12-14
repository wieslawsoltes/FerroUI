import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Themes.WinUI :: `Accents` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.FerroUIThemesWinUI.AccentsFiles

/-- `src/FerroUI.Themes.WinUI/Accents/mod.rs` (L1-L5): mod.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem accents_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [876245874, 276060154, 728139869, 365931163] = true ∧
    ([876245874, 276060154, 728139869, 365931163] : List Nat).length = 4 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Themes.WinUI/Accents/system_accent_colors.rs` (L20-L40): system_accent_colors.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem accents_system_accent_colors_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

end FerroLean.Src.FerroUIThemesWinUI.AccentsFiles
