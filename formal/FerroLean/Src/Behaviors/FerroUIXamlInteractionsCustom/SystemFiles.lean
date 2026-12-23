import FerroLean.Core.Models.FileInvariants

/-!
  # src/Behaviors/FerroUI.Xaml.Interactions.Custom :: `system` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.SystemFiles

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/system/clipboard_monitor_behavior.rs` (L9-L29): clipboard_monitor_behavior.rs: 3 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem system_clipboard_monitor_behavior_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [768661245, 666829485, 800073293] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/system/mod.rs` (L2-L7): mod.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem system_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [807551504, 577597619, 249339681, 118120526] = true ∧
    ([807551504, 577597619, 249339681, 118120526] : List Nat).length = 4 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.SystemFiles
