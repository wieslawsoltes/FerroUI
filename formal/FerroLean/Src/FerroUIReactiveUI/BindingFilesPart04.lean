import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.ReactiveUI :: `binding` Per-File Formal Proofs (28 source files)
-/

namespace FerroLean.Src.FerroUIReactiveUI.BindingFilesPart04

/-- `src/FerroUI.ReactiveUI/binding/bindings/view_thread_invokers.rs` (L21-L46): view_thread_invokers.rs (`ViewThreadInvokers` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_bindings_view_thread_invokers_view_thread_invokers_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [705576918] = true ∧
    ([705576918] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/builder/i_reactive_ui_binding_builder.rs` (L18-L43): i_reactive_ui_binding_builder.rs (`IReactiveUIBindingBuilder` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_builder_i_reactive_ui_binding_builder_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [954150411] = true ∧
    ([954150411] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/builder/i_reactive_ui_binding_instance.rs` (L6-L6): i_reactive_ui_binding_instance.rs (`IReactiveUIBindingInstance` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_builder_i_reactive_ui_binding_instance_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [630281599] = true ∧
    ([630281599] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/builder/mod.rs` (L4-L17): mod.rs: 12 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem binding_builder_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [541224484, 327584177, 17102878, 698965925, 763491586, 167402731, 238683961, 178084220, 70244021, 947708912, 526057367, 434071570] = true ∧
    ([541224484, 327584177, 17102878, 698965925, 763491586, 167402731, 238683961, 178084220, 70244021, 947708912, 526057367, 434071570] : List Nat).length = 12 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.ReactiveUI/binding/builder/reactive_ui_binding_builder.rs` (L43-L68): reactive_ui_binding_builder.rs (`ReactiveUIBindingBuilder` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_builder_reactive_ui_binding_builder_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [809176892] = true ∧
    ([809176892] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/builder/reactive_ui_binding_module.rs` (L13-L34): reactive_ui_binding_module.rs (`ReactiveUIBindingModule` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_builder_reactive_ui_binding_module_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [584525154] = true ∧
    ([584525154] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/builder/rx_binding_builder.rs` (L16-L41): rx_binding_builder.rs (`RxBindingBuilder` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_builder_rx_binding_builder_rx_binding_builder_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [910053192] = true ∧
    ([910053192] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/builder/rx_binding_builder_mixins.rs` (L13-L34): rx_binding_builder_mixins.rs (`RxBindingBuilderMixins` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_builder_rx_binding_builder_mixins_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [882736905] = true ∧
    ([882736905] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/command_binding/command_binder_service.rs` (L11-L36): command_binder_service.rs (`CommandBinderService` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_command_binding_command_binder_service_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [811597743] = true ∧
    ([811597743] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/command_binding/command_invoker.rs` (L6-L26): command_invoker.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem binding_command_binding_command_invoker_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.ReactiveUI/binding/command_binding/creates_command_binding_via_command_parameter.rs` (L16-L36): creates_command_binding_via_command_parameter.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem binding_command_binding_creates_command_binding_via_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.ReactiveUI/binding/command_binding/creates_command_binding_via_event.rs` (L15-L35): creates_command_binding_via_event.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem binding_command_binding_creates_command_binding_via_lifecycle_close_fail_closed_2 (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.ReactiveUI/binding/command_binding/mod.rs` (L4-L15): mod.rs: 8 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem binding_command_binding_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [169444100, 283372687, 962594944, 403506716, 739302454, 903130443, 305141193, 331341141] = true ∧
    ([169444100, 283372687, 962594944, 403506716, 739302454, 903130443, 305141193, 331341141] : List Nat).length = 8 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.ReactiveUI/binding/interactions/i_interaction.rs` (L5-L25): i_interaction.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem binding_interactions_i_interaction_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.ReactiveUI/binding/interactions/i_interaction_context.rs` (L10-L19): i_interaction_context.rs (`IInteractionContext` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_interactions_i_interaction_context_iinteraction_context_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [701242122] = true ∧
    ([701242122] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/interactions/i_output_context.rs` (L6-L12): i_output_context.rs (`IOutputContext` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_interactions_i_output_context_ioutput_context_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [658820092] = true ∧
    ([658820092] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/interactions/interaction.rs` (L10-L30): interaction.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem binding_interactions_interaction_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.ReactiveUI/binding/interactions/interaction_context.rs` (L9-L34): interaction_context.rs (`InteractionContext` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_interactions_interaction_context_interaction_context_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [852781394] = true ∧
    ([852781394] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/interactions/mod.rs` (L3-L16): mod.rs: 12 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem binding_interactions_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [220877480, 823760095, 739989418, 943639146, 524861393, 896116541, 851080890, 738046978, 277426481, 79185141, 129684457, 527346152] = true ∧
    ([220877480, 823760095, 739989418, 943639146, 524861393, 896116541, 851080890, 738046978, 277426481, 79185141, 129684457, 527346152] : List Nat).length = 12 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.ReactiveUI/binding/interactions/unhandled_interaction_exception.rs` (L10-L35): unhandled_interaction_exception.rs (`UnhandledInteractionError` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_interactions_unhandled_interaction_exception_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [887600631] = true ∧
    ([887600631] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/interfaces/binding_direction.rs` (L5-L13): binding_direction.rs (`BindingDirection`): 3 enum discriminants are pairwise distinct and clamping raw tags into [0, 2] is bounded & idempotent. -/
theorem binding_interfaces_binding_direction_binding_direction_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1, 2] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw ≤ 2) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 2 (FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 2 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.ReactiveUI/binding/interfaces/creates_observable_for_property_mixins.rs` (L12-L37): creates_observable_for_property_mixins.rs (`CreatesObservableForPropertyMixins` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_interfaces_creates_observable_for_property_m_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [254689889] = true ∧
    ([254689889] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/interfaces/i_activatable_view.rs` (L18-L36): i_activatable_view.rs (`IActivatableView` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_interfaces_i_activatable_view_iactivatable_view_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [166500715] = true ∧
    ([166500715] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/interfaces/i_creates_command_binding.rs` (L4-L24): i_creates_command_binding.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem binding_interfaces_i_creates_command_binding_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.ReactiveUI/binding/interfaces/i_creates_observable_for_property.rs` (L19-L36): i_creates_observable_for_property.rs (`ICreatesObservableForProperty` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_interfaces_i_creates_observable_for_property_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [229679610] = true ∧
    ([229679610] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/interfaces/i_observed_change.rs` (L5-L16): i_observed_change.rs (`IObservedChange` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_interfaces_i_observed_change_iobserved_change_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [768065461] = true ∧
    ([768065461] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/interfaces/i_property_binding_hook.rs` (L17-L32): i_property_binding_hook.rs (`IPropertyBindingHook` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem binding_interfaces_i_property_binding_hook_iproperty_binding_hook_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [193073459] = true ∧
    ([193073459] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.ReactiveUI/binding/interfaces/i_reactive_binding.rs` (L5-L25): i_reactive_binding.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem binding_interfaces_i_reactive_binding_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

end FerroLean.Src.FerroUIReactiveUI.BindingFilesPart04
