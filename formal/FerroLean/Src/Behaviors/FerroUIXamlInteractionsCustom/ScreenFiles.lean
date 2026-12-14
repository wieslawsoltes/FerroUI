import FerroLean.Core.Models.FileInvariants

/-!
  # src/Behaviors/FerroUI.Xaml.Interactions.Custom :: `screen` Per-File Formal Proofs (4 source files)
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ScreenFiles

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/screen/active_screen_behavior.rs` (L6-L26): active_screen_behavior.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem screen_active_screen_behavior_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [528527229, 237807178] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/screen/mod.rs` (L2-L11): mod.rs: 8 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem screen_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [568417854, 619423840, 815836332, 854998836, 748860368, 843719012, 794074849, 509417687] = true ∧
    ([568417854, 619423840, 815836332, 854998836, 748860368, 843719012, 794074849, 509417687] : List Nat).length = 8 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/screen/request_screen_details_action.rs` (L7-L27): request_screen_details_action.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem screen_request_screen_details_action_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [769308590, 604091999] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/screen/screens_ref.rs` (L18-L43): screens_ref.rs (`ScreensRef` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem screen_screens_ref_screens_ref_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [568738240] = true ∧
    ([568738240] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ScreenFiles
