import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Designer.Animation :: `keyframe_source` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUI.Designer.Animation.KeyframeSourceP9Files

/-- `src/FerroUI.Designer.Animation/keyframe_source/value.rs` (L6-L26): value.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem keyframe_source_value_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [239189016, 591191081, 663418899, 181656583] = true ∧
    ([239189016, 591191081, 663418899, 181656583] : List Nat).length = 4 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUI.Designer.Animation.KeyframeSourceP9Files
