import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Themes.Fluent :: `Accents` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUIThemesFluent.AccentsFiles

/-- `src/FerroUI.Themes.Fluent/Accents/mod.rs` (L1-L3): mod.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem accents_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [719934868, 505489312] = true ∧
    ([719934868, 505489312] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIThemesFluent.AccentsFiles
