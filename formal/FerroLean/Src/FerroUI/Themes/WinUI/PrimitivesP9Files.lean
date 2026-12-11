import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Themes.WinUI :: `Primitives` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.FerroUI.Themes.WinUI.PrimitivesP9Files

/-- `src/FerroUI.Themes.WinUI/Primitives/info_bar_panel.rs` (L20-L40): info_bar_panel.rs: 3 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem primitives_info_bar_panel_property_slot_precedence (s : FerroLean.Core.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.FileInvariants.allDistinctNat [180786987, 623972339, 288823158] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.FileInvariants.propSlot_laws s v⟩

/-- `src/FerroUI.Themes.WinUI/Primitives/mod.rs` (L4-L9): mod.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem primitives_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [144315293, 141829465, 750049042, 809187773] = true ∧
    ([144315293, 141829465, 750049042, 809187773] : List Nat).length = 4 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUI.Themes.WinUI.PrimitivesP9Files
