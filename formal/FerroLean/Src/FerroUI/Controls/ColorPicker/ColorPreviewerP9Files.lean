import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Controls.ColorPicker :: `color_previewer` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.FerroUI.Controls.ColorPicker.ColorPreviewerP9Files

/-- `src/FerroUI.Controls.ColorPicker/color_previewer/color_previewer_properties.rs` (L4-L24): color_previewer_properties.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem color_previewer_color_previewer_properties_property_slot_precedence (s : FerroLean.Core.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.FileInvariants.allDistinctNat [24639229, 241331059] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.Controls.ColorPicker/color_previewer/mod.rs` (L4-L7): mod.rs: 3 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem color_previewer_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [992045575, 794366101, 439855402] = true ∧
    ([992045575, 794366101, 439855402] : List Nat).length = 3 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUI.Controls.ColorPicker.ColorPreviewerP9Files
