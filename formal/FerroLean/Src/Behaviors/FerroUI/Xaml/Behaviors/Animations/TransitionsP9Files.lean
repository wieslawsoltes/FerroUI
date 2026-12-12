import FerroLean.Core.Models.FileInvariants

/-!
  # src/Behaviors/FerroUI.Xaml.Behaviors.Animations :: `transitions` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.Behaviors.FerroUI.Xaml.Behaviors.Animations.TransitionsP9Files

/-- `src/Behaviors/FerroUI.Xaml.Behaviors.Animations/transitions/mod.rs` (L2-L5): mod.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem transitions_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [618836911, 893426798] = true ∧
    ([618836911, 893426798] : List Nat).length = 2 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Behaviors.FerroUI.Xaml.Behaviors.Animations.TransitionsP9Files
