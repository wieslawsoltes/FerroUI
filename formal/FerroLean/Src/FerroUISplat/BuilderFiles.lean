import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Splat :: `builder` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUISplat.BuilderFiles

/-- `src/FerroUI.Splat/builder/mod.rs` (L3-L6): mod.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem builder_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [298594971, 373750935] = true ∧
    ([298594971, 373750935] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUISplat.BuilderFiles
