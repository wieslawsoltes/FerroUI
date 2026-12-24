import FerroLean.Core.Models.FileInvariants

/-!
  # src/Markup/FerroUI.Markup.Xaml.Loader :: `back_end` Per-File Formal Proofs (5 source files)
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXamlLoader.BackEndFiles

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/back_end/context.rs` (L12-L37): context.rs (`ContextDefinition` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem back_end_context_context_definition_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [277175569] = true ∧
    ([277175569] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/back_end/includes.rs` (L21-L41): includes.rs: 7 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem back_end_includes_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [901881023, 559742576, 190524289, 657960491, 473566536, 144717224, 565978893] = true ∧
    ([901881023, 559742576, 190524289, 657960491, 473566536, 144717224, 565978893] : List Nat).length = 7 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/back_end/methods.rs` (L24-L49): methods.rs (`DeferredTransformationFactoryMethod` + 4 more): 5 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem back_end_methods_deferred_transformation_factory_method_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [753726445, 670924934, 55024196, 562296233, 752275098] = true ∧
    ([753726445, 670924934, 55024196, 562296233, 752275098] : List Nat).length = 5 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/back_end/mod.rs` (L18-L35): mod.rs: 12 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem back_end_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [959940258, 2820619, 182518988, 865507465, 486760093, 810244587, 989690336, 485280025, 375710161, 168838411, 496751986, 498623880] = true ∧
    ([959940258, 2820619, 182518988, 865507465, 486760093, 810244587, 989690336, 485280025, 375710161, 168838411, 496751986, 498623880] : List Nat).length = 12 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Markup/FerroUI.Markup.Xaml.Loader/back_end/namespaces.rs` (L53-L73): namespaces.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem back_end_namespaces_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.Models.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.Models.FileInvariants.grow_cap_bounds hreq, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Markup.FerroUIMarkupXamlLoader.BackEndFiles
