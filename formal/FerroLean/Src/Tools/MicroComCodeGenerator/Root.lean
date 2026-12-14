/-!
  # FerroLean.Src.Tools.MicroComCodeGenerator.Root
-/

namespace FerroLean.Src.Tools.MicroComCodeGenerator.Root

-- 29. src/tools/MicroCom.CodeGenerator (`rust.rs:L448-498`)
def comVtableSlots (baseSlots ownMethods : Nat) : Nat := baseSlots + ownMethods

theorem microcom_codegen_vtable_slots_monotone_ge_iunknown (base own : Nat) (hb : 3 ≤ base) :
    3 ≤ comVtableSlots base own ∧ base ≤ comVtableSlots base own := by
  unfold comVtableSlots; omega

end FerroLean.Src.Tools.MicroComCodeGenerator.Root
