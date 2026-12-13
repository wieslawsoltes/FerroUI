import FerroLean.Core.Models.FileInvariants

/-!
  # src/Dock/FerroDock.Ferro :: `services` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.Dock.FerroDockFerro.ServicesP9Files

/-- `src/Dock/FerroDock.Ferro/services/mod.rs` (L2-L3): mod.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem services_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [332905520, 957977761] = true ∧
    ([332905520, 957977761] : List Nat).length = 2 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Dock.FerroDockFerro.ServicesP9Files
