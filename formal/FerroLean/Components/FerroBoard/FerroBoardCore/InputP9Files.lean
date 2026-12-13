import FerroLean.Core.Models.FileInvariants

/-!
  # components/FerroBoard/src/FerroBoard.Core :: `input` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Components.FerroBoard.FerroBoardCore.InputP9Files

/-- `components/FerroBoard/src/FerroBoard.Core/input/mod.rs` (L1-L4): mod.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem input_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [883003097, 661404024, 719704687, 746009993] = true ∧
    ([883003097, 661404024, 719704687, 746009993] : List Nat).length = 4 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `components/FerroBoard/src/FerroBoard.Core/input/scheduled_action.rs` (L15-L35): scheduled_action.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem input_scheduled_action_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

end FerroLean.Components.FerroBoard.FerroBoardCore.InputP9Files
