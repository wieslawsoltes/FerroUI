/-!
  # FerroLean.Src.FerroUI.DesignerRsx.Registered
-/

namespace FerroLean.DesignerRsx.Registered

def lookupProp (explicit base : Option Nat) (claimedByExplicit : Bool) : Option Nat :=
  match explicit with
  | some v => some v
  | none => if claimedByExplicit then none else base

theorem rsx_registered_explicit_property_shadows_base (v : Nat) (base : Option Nat) (c : Bool) :
    lookupProp (some v) base c = some v ∧
    lookupProp none base true = none ∧
    lookupProp none base false = base := by
  simp [lookupProp]

end FerroLean.DesignerRsx.Registered
