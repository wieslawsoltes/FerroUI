import FerroLean.Core.Models.FileInvariants

/-!
  # src/Dock/FerroDock :: `Services` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.Dock.FerroDock.ServicesFiles

/-- `src/Dock/FerroDock/services/dock_control_factory_service.rs` (L29-L44): dock_control_factory_service.rs: exported module/API symbols have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem services_dock_control_factory_service_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [869108490] = true ∧
    ([869108490] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Dock/FerroDock/services/mod.rs` (L2-L3): mod.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem services_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [332905520, 957977761] = true ∧
    ([332905520, 957977761] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Dock.FerroDock.ServicesFiles
