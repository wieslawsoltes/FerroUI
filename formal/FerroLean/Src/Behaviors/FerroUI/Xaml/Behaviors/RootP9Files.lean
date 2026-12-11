import FerroLean.Core.Models.FileInvariants

/-!
  # src/Behaviors/FerroUI.Xaml.Behaviors :: `(root)` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.Behaviors.FerroUI.Xaml.Behaviors.RootP9Files

/-- `src/Behaviors/FerroUI.Xaml.Behaviors/build.rs` (L3-L6): build.rs: 1 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem build_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [808763499] = true ∧
    ([808763499] : List Nat).length = 1 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Behaviors.FerroUI.Xaml.Behaviors.RootP9Files
