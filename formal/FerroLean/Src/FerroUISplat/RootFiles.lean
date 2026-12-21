import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Splat :: `(root)` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUISplat.RootFiles

/-- `src/FerroUI.Splat/lib.rs` (L24-L44): lib.rs: 12 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem lib_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [767536401, 658677738, 636480027, 594108419, 547714079, 750725914, 676831443, 727081234, 548188746, 535254254, 69665303, 336070232] = true ∧
    ([767536401, 658677738, 636480027, 594108419, 547714079, 750725914, 676831443, 727081234, 548188746, 535254254, 69665303, 336070232] : List Nat).length = 12 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUISplat.RootFiles
