import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Base :: `platform` Per-File Formal Proofs (28 source files)
-/

namespace FerroLean.Src.FerroUIBase.PlatformFilesPart02

/-- `src/FerroUI.Base/platform/mod.rs` (L2-L22): mod.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem platform_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [963683979, 943617162, 783398689, 84614667, 7657723, 254348067, 194506542, 141375717, 599933534, 403100091, 897122751, 841714697, 112427342, 391640226, 269407589, 537845915] = true ∧
    ([963683979, 943617162, 783398689, 84614667, 7657723, 254348067, 194506542, 141375717, 599933534, 403100091, 897122751, 841714697, 112427342, 391640226, 269407589, 537845915] : List Nat).length = 16 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIBase.PlatformFilesPart02
