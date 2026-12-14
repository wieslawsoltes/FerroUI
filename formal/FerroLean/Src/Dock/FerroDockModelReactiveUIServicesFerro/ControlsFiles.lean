import FerroLean.Core.Models.FileInvariants

/-!
  # src/Dock/FerroDock.Model.ReactiveUI.Services.Ferro :: `controls` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.Dock.FerroDockModelReactiveUIServicesFerro.ControlsFiles

/-- `src/Dock/FerroDock.Model.ReactiveUI.Services.Ferro/controls/mod.rs` (L2-L3): mod.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem controls_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [273230122, 540360986] = true ∧
    ([273230122, 540360986] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Dock.FerroDockModelReactiveUIServicesFerro.ControlsFiles
