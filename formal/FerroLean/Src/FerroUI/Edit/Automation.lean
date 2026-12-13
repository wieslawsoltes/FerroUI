/-!
  # FerroLean.Src.FerroUI.Edit.Automation
-/

namespace FerroLean.Edit.Automation

def setEndpoint (isStart : Bool) (s e pos : Nat) : Nat × Nat :=
  if isStart then (pos, max pos e) else (min s pos, pos)

theorem editor_range_set_endpoint_preserves_ordered_span (isStart : Bool) (s e pos : Nat) :
    let (ns, ne) := setEndpoint isStart s e pos
    ns ≤ ne ∧ (isStart = true → ns = pos) ∧ (isStart = false → ne = pos) := by
  unfold setEndpoint
  cases isStart <;> simp <;> omega

end FerroLean.Edit.Automation
