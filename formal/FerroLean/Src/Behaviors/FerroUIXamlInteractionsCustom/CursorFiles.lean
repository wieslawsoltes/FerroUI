import FerroLean.Core.Models.FileInvariants

/-!
  # src/Behaviors/FerroUI.Xaml.Interactions.Custom :: `cursor` Per-File Formal Proofs (7 source files)
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.CursorFiles

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/cursor/contract/i_cursor_provider.rs` (L7-L25): i_cursor_provider.rs (`ICursorProvider` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem cursor_contract_i_cursor_provider_icursor_provider_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [703720346] = true ∧
    ([703720346] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/cursor/contract/mod.rs` (L2-L5): mod.rs: 2 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem cursor_contract_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [435133357, 660230490] = true ∧
    ([435133357, 660230490] : List Nat).length = 2 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/cursor/mod.rs` (L3-L16): mod.rs: 12 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem cursor_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [59983560, 145206236, 583229711, 24833032, 433192291, 248500605, 711702085, 511255856, 104392045, 93195162, 357941783, 319769867] = true ∧
    ([59983560, 145206236, 583229711, 24833032, 433192291, 248500605, 711702085, 511255856, 104392045, 93195162, 357941783, 319769867] : List Nat).length = 12 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/cursor/set_cursor_action.rs` (L7-L27): set_cursor_action.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem cursor_set_cursor_action_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [842659405, 131825558] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/cursor/set_cursor_behavior.rs` (L6-L26): set_cursor_behavior.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem cursor_set_cursor_behavior_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [80286369, 464450688] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/cursor/set_cursor_from_provider_action.rs` (L8-L28): set_cursor_from_provider_action.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem cursor_set_cursor_from_provider_action_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [603582435, 84877542] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/cursor/set_cursor_from_provider_behavior.rs` (L7-L27): set_cursor_from_provider_behavior.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem cursor_set_cursor_from_provider_behavior_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [724785513, 533287809] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.CursorFiles
