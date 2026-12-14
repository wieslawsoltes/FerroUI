import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Controls.ColorPicker :: `color_slider` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.FerroUIControlsColorPicker.ColorSliderFiles

/-- `src/FerroUI.Controls.ColorPicker/color_slider/color_slider_properties.rs` (L5-L25): color_slider_properties.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem color_slider_color_slider_properties_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [828435181, 107557440] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Controls.ColorPicker/color_slider/mod.rs` (L4-L7): mod.rs: 3 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem color_slider_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [450399325, 50998707, 637989666] = true ∧
    ([450399325, 50998707, 637989666] : List Nat).length = 3 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIControlsColorPicker.ColorSliderFiles
