/-!
  # FerroLean.Src.FerroUIX11.Selections
-/

namespace FerroLean.Src.FerroUIX11.Selections

def xdndEffectsToAction (copy move_ link : Nat) (hasCopy hasMove hasLink : Bool) : Nat :=
  if hasCopy then copy else if hasMove then move_ else if hasLink then link else 0

def xdndActionToEffects (copy move_ link a : Nat) : Bool × Bool × Bool :=
  (decide (a = copy), decide (a = move_), decide (a = link))

theorem x11_xdnd_action_priority_and_singleton_roundtrip (c m l : Nat)
    (hcm : c ≠ m) (hcl : c ≠ l) (hml : m ≠ l) :
    (let e := xdndActionToEffects c m l c; xdndEffectsToAction c m l e.1 e.2.1 e.2.2 = c) ∧
    (let e := xdndActionToEffects c m l m; xdndEffectsToAction c m l e.1 e.2.1 e.2.2 = m) ∧
    (let e := xdndActionToEffects c m l l; xdndEffectsToAction c m l e.1 e.2.1 e.2.2 = l) ∧
    xdndEffectsToAction c m l true true true = c := by
  simp [xdndEffectsToAction, xdndActionToEffects, hcm.symm, hcl.symm, hml.symm]

end FerroLean.Src.FerroUIX11.Selections
