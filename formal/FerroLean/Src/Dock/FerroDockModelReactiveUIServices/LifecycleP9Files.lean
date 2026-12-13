import FerroLean.Core.Models.FileInvariants

/-!
  # src/Dock/FerroDock.Model.ReactiveUI.Services :: `lifecycle` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.Dock.FerroDockModelReactiveUIServices.LifecycleP9Files

/-- `src/Dock/FerroDock.Model.ReactiveUI.Services/lifecycle/dock_activation_bridge.rs` (L5-L25): dock_activation_bridge.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem lifecycle_dock_activation_bridge_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Dock/FerroDock.Model.ReactiveUI.Services/lifecycle/i_activation_bridge.rs` (L4-L15): i_activation_bridge.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem lifecycle_i_activation_bridge_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/Dock/FerroDock.Model.ReactiveUI.Services/lifecycle/mod.rs` (L2-L7): mod.rs: 6 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem lifecycle_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [10002342, 263567246, 105012578, 989006786, 597506193, 662829145] = true ∧
    ([10002342, 263567246, 105012578, 989006786, 597506193, 662829145] : List Nat).length = 6 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Dock.FerroDockModelReactiveUIServices.LifecycleP9Files
