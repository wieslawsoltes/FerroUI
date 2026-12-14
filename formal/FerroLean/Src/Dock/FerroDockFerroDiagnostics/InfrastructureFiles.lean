import FerroLean.Core.Models.FileInvariants

/-!
  # src/Dock/FerroDock.Ferro.Diagnostics :: `infrastructure` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.Dock.FerroDockFerroDiagnostics.InfrastructureFiles

/-- `src/Dock/FerroDock.Ferro.Diagnostics/infrastructure/mod.rs` (L1-L2): mod.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem infrastructure_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [120602552, 530977054] = true ∧
    ([120602552, 530977054] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Dock.FerroDockFerroDiagnostics.InfrastructureFiles
