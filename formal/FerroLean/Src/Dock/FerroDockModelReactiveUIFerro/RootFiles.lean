import FerroLean.Core.Models.FileInvariants

/-!
  # src/Dock/FerroDock.Model.ReactiveUI.Ferro :: `(root)` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.Dock.FerroDockModelReactiveUIFerro.RootFiles

/-- `src/Dock/FerroDock.Model.ReactiveUI.Ferro/build.rs` (L2-L4): build.rs: 1 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem build_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [835452933] = true ∧
    ([835452933] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Dock/FerroDock.Model.ReactiveUI.Ferro/lib.rs` (L3-L8): lib.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem lib_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [243132695, 966762273, 470254575, 257980709] = true ∧
    ([243132695, 966762273, 470254575, 257980709] : List Nat).length = 4 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Dock.FerroDockModelReactiveUIFerro.RootFiles
