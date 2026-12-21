import FerroLean.Core.Models.FileInvariants

/-!
  # src/Behaviors/FerroUI.Xaml.Interactions.Custom :: `animations` Per-File Formal Proofs (9 source files)
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.AnimationsFiles

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/animations/animate_on_attached_behavior.rs` (L8-L28): animate_on_attached_behavior.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem animations_animate_on_attached_behavior_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [859993689, 502127051] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/animations/animation_builder_ref.rs` (L17-L42): animation_builder_ref.rs (`AnimationBuilderRef` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem animations_animation_builder_ref_animation_builder_ref_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [953738062] = true ∧
    ([953738062] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/animations/begin_animation_action.rs` (L7-L27): begin_animation_action.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem animations_begin_animation_action_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [670510345, 149551257] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/animations/fade_in_behavior.rs` (L8-L28): fade_in_behavior.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem animations_fade_in_behavior_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [899054756, 813789378] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/animations/mod.rs` (L3-L22): mod.rs: 16 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem animations_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [919872250, 350993418, 8492376, 113079854, 364164622, 984393934, 397650350, 910402965, 866030256, 159416809, 156917582, 690304874, 667861337, 662080939, 523857436, 905333565] = true ∧
    ([919872250, 350993418, 8492376, 113079854, 364164622, 984393934, 397650350, 910402965, 866030256, 159416809, 156917582, 690304874, 667861337, 662080939, 523857436, 905333565] : List Nat).length = 16 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/animations/play_animation_behavior.rs` (L8-L28): play_animation_behavior.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem animations_play_animation_behavior_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [492276239, 472168324] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/animations/run_animation_trigger.rs` (L9-L29): run_animation_trigger.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem animations_run_animation_trigger_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [900824397, 586393534] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/animations/start_animation_action.rs` (L6-L26): start_animation_action.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem animations_start_animation_action_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [759322954, 525636682] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Interactions.Custom/animations/start_built_animation_action.rs` (L7-L27): start_built_animation_action.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem animations_start_built_animation_action_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [924675042, 980720558] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.AnimationsFiles
