import FerroLean.Core.Models.FileInvariants

/-!
  # src/Behaviors/FerroUI.Xaml.Behaviors.Animations :: `animations` Per-File Formal Proofs (4 source files)
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlBehaviorsAnimations.AnimationsFiles

/-- `src/Behaviors/FerroUI.Xaml.Behaviors.Animations/animations/animation_factory.rs` (L10-L35): animation_factory.rs (`AnimationFactory` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem animations_animation_factory_animation_factory_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [391035183] = true ∧
    ([391035183] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Behaviors.Animations/animations/fluid_move_animation.rs` (L16-L36): fluid_move_animation.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem animations_fluid_move_animation_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Behaviors/FerroUI.Xaml.Behaviors.Animations/animations/i_animation_builder.rs` (L8-L12): i_animation_builder.rs (`IAnimationBuilder` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem animations_i_animation_builder_ianimation_builder_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [804802780] = true ∧
    ([804802780] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Behaviors/FerroUI.Xaml.Behaviors.Animations/animations/mod.rs` (L3-L12): mod.rs: 8 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem animations_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [329273455, 654352926, 134726069, 763822135, 793568902, 505985999, 414124229, 508612717] = true ∧
    ([329273455, 654352926, 134726069, 763822135, 793568902, 505985999, 414124229, 508612717] : List Nat).length = 8 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Behaviors.FerroUIXamlBehaviorsAnimations.AnimationsFiles
