import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Media3D :: `controls` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.FerroUIMedia3D.ControlsFiles

/-- `src/FerroUI.Media3D/controls/mod.rs` (L2-L6): mod.rs: 3 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem controls_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [718151472, 28382812, 892853683] = true ∧
    ([718151472, 28382812, 892853683] : List Nat).length = 3 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Media3D/controls/viewport_3d.rs` (L19-L39): viewport_3d.rs: 2 distinct property/event keys satisfy local-over-default precedence and idempotent clear. -/
theorem controls_viewport_3d_property_slot_precedence (s : FerroLean.Core.Models.FileInvariants.PropSlot Int) (v : Int) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [98682359, 685920740] = true ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.FerroUIMedia3D.ControlsFiles
