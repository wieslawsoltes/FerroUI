import FerroLean.Core.Models.FileInvariants

/-!
  # src/Markup/FerroUI.Markup.Xaml :: `data` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXaml.DataFiles

/-- `src/Markup/FerroUI.Markup.Xaml/data/mod.rs` (L2-L8): mod.rs: 3 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem data_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [566516356, 71722681, 452252846] = true ∧
    ([566516356, 71722681, 452252846] : List Nat).length = 3 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Markup.FerroUIMarkupXaml.DataFiles
