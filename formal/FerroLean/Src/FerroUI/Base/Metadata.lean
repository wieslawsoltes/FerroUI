/-!
  # FerroLean.Src.FerroUI.Base.Metadata
-/

namespace FerroLean.Base.Metadata

def includeMethod (isStatic : Bool) (depth : Nat) : Bool :=
  !(isStatic && decide (depth > 0))

theorem find_markup_methods_skips_inherited_statics (depth : Nat) :
    includeMethod true 0 = true ∧
    (0 < depth → includeMethod true depth = false) ∧
    includeMethod false depth = true := by
  unfold includeMethod
  refine ⟨by decide, ?_, by simp⟩
  intro h; simp [h]

end FerroLean.Base.Metadata
