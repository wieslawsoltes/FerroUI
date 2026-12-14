/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractivity.FerroObject
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractivity.FerroObject

structure BehLife where
  host : Option Nat
  logical : Bool
  visual : Bool
  init_ : Bool
  loaded : Bool
  deriving DecidableEq

def BehLife.detach (_b : BehLife) : BehLife := ⟨none, false, false, false, false⟩
def BehLife.attach (b : BehLife) (h : Nat) : Bool × BehLife :=
  match b.host with
  | none => (true, { b with host := some h })
  | some old => if old = h then (true, b) else (false, b)

theorem behavior_attach_exclusive_and_detach_clears_all_flags (b : BehLife) (h1 h2 : Nat) (hne : h1 ≠ h2) :
    b.detach = ⟨none, false, false, false, false⟩ ∧
    ((b.detach.attach h1).2.attach h2).1 = false ∧
    ((b.detach.attach h1).2.detach.attach h2).1 = true := by
  simp [BehLife.detach, BehLife.attach, hne]

end FerroLean.Src.Behaviors.FerroUIXamlInteractivity.FerroObject
