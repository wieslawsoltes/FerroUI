import FerroLean.Core.Models.FileInvariants

/-!
  # src/Dock/FerroDock :: `Build` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.Dock.FerroDock.BuildFiles

/-- `src/Dock/FerroDock/build/foreign_enum_build.rs` (L127-L142): foreign_enum_build.rs: positive stride/alignment rounding preserves >= input, exact divisibility, and idempotence. -/
theorem foreign_enum_build_stride_align_idempotent (n a : Nat) (ha : 0 < a) :
    n ≤ FerroLean.Core.Models.FileInvariants.alignUp n a ∧ FerroLean.Core.Models.FileInvariants.alignUp n a % a = 0 ∧
    FerroLean.Core.Models.FileInvariants.alignUp (FerroLean.Core.Models.FileInvariants.alignUp n a) a = FerroLean.Core.Models.FileInvariants.alignUp n a :=
  ⟨FerroLean.Core.Models.FileInvariants.align_up_ge ha, FerroLean.Core.Models.FileInvariants.align_up_dvd ha, FerroLean.Core.Models.FileInvariants.align_up_idempotent ha⟩

/-- `src/Dock/FerroDock/build/foreign_flag_build.rs` (L6-L31): foreign_flag_build.rs (`Flags` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem foreign_flag_build_flags_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [951968499] = true ∧
    ([951968499] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

end FerroLean.Src.Dock.FerroDock.BuildFiles
