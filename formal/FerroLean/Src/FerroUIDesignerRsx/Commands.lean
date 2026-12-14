/-!
  # FerroLean.Src.FerroUIDesignerRsx.Commands
-/

namespace FerroLean.Src.FerroUIDesignerRsx.Commands

def slotMembers (binding : Nat) (param : Option Nat) : List Nat :=
  match param with
  | none => [binding]
  | some p => [binding, p]

theorem rsx_command_slot_members_bounds_and_head_binding (b : Nat) (p : Option Nat) :
    1 ≤ (slotMembers b p).length ∧ (slotMembers b p).length ≤ 2 ∧
    (slotMembers b p).head? = some b ∧
    ((slotMembers b p).length = 2 ↔ p.isSome = true) := by
  cases p <;> simp [slotMembers]

end FerroLean.Src.FerroUIDesignerRsx.Commands
