/-!
  # FerroLean.Src.FerroUI.DesignerRsx.States
-/

namespace FerroLean.DesignerRsx.States

def resolveUnique (ms : List Nat) : Option Nat :=
  match ms with
  | [x] => some x
  | _ => none

theorem rsx_state_target_resolution_requires_unique_match (ms : List Nat) :
    (resolveUnique ms).isSome = true ↔ ms.length = 1 := by
  cases ms with
  | nil => simp [resolveUnique]
  | cons x tl => cases tl <;> simp [resolveUnique]

end FerroLean.DesignerRsx.States
