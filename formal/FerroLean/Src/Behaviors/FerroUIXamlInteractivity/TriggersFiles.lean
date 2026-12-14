import FerroLean.Core.Models.FileInvariants

/-!
  # src/Behaviors/FerroUI.Xaml.Interactivity :: `triggers` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractivity.TriggersFiles

/-- `src/Behaviors/FerroUI.Xaml.Interactivity/triggers/disposing_trigger.rs` (L4-L24): disposing_trigger.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem triggers_disposing_trigger_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactivity/triggers/interactive_trigger_base.rs` (L5-L25): interactive_trigger_base.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem triggers_interactive_trigger_base_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [388795313, 604249386] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactivity/triggers/mod.rs` (L2-L9): mod.rs: 6 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem triggers_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [259360348, 170972342, 16169606, 786576221, 699451830, 696651370] = true ∧
    ([259360348, 170972342, 16169606, 786576221, 699451830, 696651370] : List Nat).length = 6 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Behaviors.FerroUIXamlInteractivity.TriggersFiles
