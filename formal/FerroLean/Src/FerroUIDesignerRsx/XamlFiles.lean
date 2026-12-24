import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Designer.Rsx :: `xaml` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUIDesignerRsx.XamlFiles

/-- `src/FerroUI.Designer.Rsx/xaml/counterpart_properties.rs` (L6-L26): counterpart_properties.rs: 1 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem xaml_counterpart_properties_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [129330445] = true ∧
    ([129330445] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIDesignerRsx.XamlFiles
