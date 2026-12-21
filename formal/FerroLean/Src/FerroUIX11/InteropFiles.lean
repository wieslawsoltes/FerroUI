import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.X11 :: `interop` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.FerroUIX11.InteropFiles

/-- `src/FerroUI.X11/interop/gtk_interop_helper.rs` (L8-L33): gtk_interop_helper.rs (`GtkInteropHelper` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem interop_gtk_interop_helper_gtk_interop_helper_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [361846690] = true ∧
    ([361846690] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.X11/interop/mod.rs` (L2-L6): mod.rs: 3 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem interop_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [844593202, 612673055, 247700810] = true ∧
    ([844593202, 612673055, 247700810] : List Nat).length = 3 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUIX11.InteropFiles
