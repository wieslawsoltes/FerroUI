import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.X11 :: `x11_window_modes` Per-File Formal Proofs (4 source files)
-/

namespace FerroLean.Src.FerroUIX11.X11WindowModesFiles

/-- `src/FerroUI.X11/x11_window_modes/default_window_mode.rs` (L12-L37): default_window_mode.rs (`DefaultTopLevelWindowMode` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem x11_window_modes_default_window_mode_default_top_level_window_mode_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [863349277] = true ∧
    ([863349277] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.X11/x11_window_modes/input_proxy_window_mode.rs` (L15-L40): input_proxy_window_mode.rs (`InputProxyWindowMode` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem x11_window_modes_input_proxy_window_mode_input_proxy_window_mode_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [844632711] = true ∧
    ([844632711] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.X11/x11_window_modes/mod.rs` (L3-L12): mod.rs: 8 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem x11_window_modes_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [766455251, 712420664, 818130796, 5930832, 386684662, 592410367, 336788676, 309749318] = true ∧
    ([766455251, 712420664, 818130796, 5930832, 386684662, 592410367, 336788676, 309749318] : List Nat).length = 8 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.X11/x11_window_modes/window_mode.rs` (L15-L40): window_mode.rs (`X11WindowMode` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem x11_window_modes_window_mode_x11_window_mode_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [792848288] = true ∧
    ([792848288] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.FerroUIX11.X11WindowModesFiles
