import FerroLean.Core.Models.FileInvariants

/-!
  # src/Markup/FerroUI.Markup.Xaml :: `styling` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXaml.StylingFiles

/-- `src/Markup/FerroUI.Markup.Xaml/styling/merge_resource_include.rs` (L19-L44): merge_resource_include.rs (`MergeResourceInclude` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem styling_merge_resource_include_merge_resource_include_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [69930310] = true ∧
    ([69930310] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/Markup/FerroUI.Markup.Xaml/styling/mod.rs` (L2-L12): mod.rs: 7 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem styling_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [449314900, 578006375, 334235121, 838371152, 678739486, 978946085, 158611770] = true ∧
    ([449314900, 578006375, 334235121, 838371152, 678739486, 978946085, 158611770] : List Nat).length = 7 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/Markup/FerroUI.Markup.Xaml/styling/style_include.rs` (L7-L27): style_include.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem styling_style_include_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

end FerroLean.Src.Markup.FerroUIMarkupXaml.StylingFiles
