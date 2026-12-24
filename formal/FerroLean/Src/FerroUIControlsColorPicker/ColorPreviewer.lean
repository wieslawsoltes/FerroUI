/-!
  # FerroLean.Src.FerroUIControlsColorPicker.ColorPreviewer
-/

namespace FerroLean.Src.FerroUIControlsColorPicker.ColorPreviewer

def connectEv (present : Nat) (target : Bool) (st : Bool × Nat) : Bool × Nat :=
  if target && !st.1 then (true, present)
  else if !target && st.1 then (false, 0)
  else st

theorem color_previewer_connect_events_idempotent_bounded
    (p : Nat) (t : Bool) (st : Bool × Nat) :
    connectEv p t (connectEv p t st) = connectEv p t st ∧
    (connectEv p false st).2 = (if st.1 then 0 else st.2) := by
  rcases st with ⟨c, n⟩
  cases t <;> cases c <;> simp [connectEv]

end FerroLean.Src.FerroUIControlsColorPicker.ColorPreviewer
