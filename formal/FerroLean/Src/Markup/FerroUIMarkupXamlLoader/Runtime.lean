/-!
  # FerroLean.Src.Markup.FerroUIMarkupXamlLoader.Runtime
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXamlLoader.Runtime

inductive GridUnit | auto | pixel | star deriving DecidableEq, Repr

def GridUnit.toNat : GridUnit → Nat | .auto => 0 | .pixel => 1 | .star => 2
def GridUnit.ofNat? : Nat → Option GridUnit
  | 0 => some .auto | 1 => some .pixel | 2 => some .star | _ => none

theorem grid_length_unit_discriminant_bijection_0_to_2 (u : GridUnit) (v : Nat) :
    GridUnit.ofNat? u.toNat = some u ∧ (3 ≤ v → GridUnit.ofNat? v = none) := by
  constructor
  · cases u <;> rfl
  · intro hv
    match v with
    | 0 | 1 | 2 => omega
    | n + 3 => rfl

end FerroLean.Src.Markup.FerroUIMarkupXamlLoader.Runtime
