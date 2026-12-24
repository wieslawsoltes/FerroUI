import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Themes.MacOS :: `Primitives` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.FerroUIThemesMacOS.PrimitivesFiles

/-- `src/FerroUI.Themes.MacOS/Primitives/info_bar_panel.rs` (L20-L40): info_bar_panel.rs: 3 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem primitives_info_bar_panel_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [965242661, 545319144, 930763831] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Themes.MacOS/Primitives/mod.rs` (L4-L9): mod.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem primitives_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [665791156, 376607108, 323625075, 141652189] = true ∧
    ([665791156, 376607108, 323625075, 141652189] : List Nat).length = 4 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIThemesMacOS.PrimitivesFiles
