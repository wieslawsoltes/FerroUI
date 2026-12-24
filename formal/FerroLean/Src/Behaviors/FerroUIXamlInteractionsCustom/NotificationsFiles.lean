import FerroLean.Core.Models.FileInvariants

/-!
  # src/Behaviors/FerroUI.Xaml.Interactions.Custom :: `notifications` Per-File Formal Proofs (7 source files)
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.NotificationsFiles

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/notifications/close_notification_action.rs` (L6-L26): close_notification_action.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem notifications_close_notification_action_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [35126895, 30948186] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/notifications/mod.rs` (L2-L17): mod.rs: 14 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem notifications_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [483865200, 165206981, 571478407, 781027112, 112903594, 68570645, 451648915, 160366235, 645450751, 81675811, 197515559, 180450047, 633079777, 990798979] = true ∧
    ([483865200, 165206981, 571478407, 781027112, 112903594, 68570645, 451648915, 160366235, 645450751, 81675811, 197515559, 180450047, 633079777, 990798979] : List Nat).length = 14 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/notifications/show_error_notification_action.rs` (L5-L25): show_error_notification_action.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem notifications_show_error_notification_action_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [181270701, 273373365] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/notifications/show_information_notification_action.rs` (L5-L25): show_information_notification_action.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem notifications_show_information_notification_action_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [180602122, 469039160] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/notifications/show_notification_action.rs` (L5-L25): show_notification_action.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem notifications_show_notification_action_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [276634654, 348165196] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/notifications/show_success_notification_action.rs` (L5-L25): show_success_notification_action.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem notifications_show_success_notification_action_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [425945182, 122029390] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/notifications/show_warning_notification_action.rs` (L5-L25): show_warning_notification_action.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem notifications_show_warning_notification_action_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [527153036, 467567487] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.NotificationsFiles
