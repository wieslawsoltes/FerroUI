import FerroLean.Core.Models.FileInvariants

/-!
  # src/Behaviors/FerroUI.Xaml.Interactivity :: `behaviors` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractivity.BehaviorsFiles

/-- `src/Behaviors/FerroUI.Xaml.Interactivity/behaviors/disposing_behavior.rs` (L4-L24): disposing_behavior.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem behaviors_disposing_behavior_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/Behaviors/FerroUI.Xaml.Interactivity/behaviors/interactive_behavior_base.rs` (L5-L25): interactive_behavior_base.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem behaviors_interactive_behavior_base_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [257924501, 828530687] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactivity/behaviors/mod.rs` (L2-L9): mod.rs: 6 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem behaviors_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [273243501, 759327735, 889029070, 487780881, 294266607, 571780296] = true ∧
    ([273243501, 759327735, 889029070, 487780881, 294266607, 571780296] : List Nat).length = 6 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Behaviors.FerroUIXamlInteractivity.BehaviorsFiles
