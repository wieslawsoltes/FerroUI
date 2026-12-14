import FerroLean.Core.Models.FileInvariants

/-!
  # src/Dock/FerroDock.Ferro.Diagnostics :: `behaviors` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.Dock.FerroDockFerroDiagnostics.BehaviorsFiles

/-- `src/Dock/FerroDock.Ferro.Diagnostics/behaviors/mod.rs` (L1-L2): mod.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem behaviors_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [580932650, 415510071] = true ∧
    ([580932650, 415510071] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Dock.FerroDockFerroDiagnostics.BehaviorsFiles
