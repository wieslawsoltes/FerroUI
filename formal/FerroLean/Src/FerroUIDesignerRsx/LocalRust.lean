/-!
  # FerroLean.Src.FerroUIDesignerRsx.LocalRust
-/

namespace FerroLean.Src.FerroUIDesignerRsx.LocalRust

inductive LocalBinding | known (id : Nat) | opaque deriving DecidableEq

def addBinding (cur : Option LocalBinding) (b : LocalBinding) : LocalBinding :=
  match cur with
  | none => b
  | some _ => .opaque

theorem rsx_local_rust_duplicate_binding_collapses_to_opaque (b1 b2 : LocalBinding) :
    addBinding none b1 = b1 ∧
    addBinding (some b1) b2 = .opaque ∧
    addBinding (some .opaque) b2 = .opaque := by
  simp [addBinding]

end FerroLean.Src.FerroUIDesignerRsx.LocalRust
