/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Control
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Control

def stepDrag (st : Int × Int) (pos : Int) : Int × Int :=
  (st.1 + pos - st.2, pos)

theorem drag_control_pointer_moves_telescope_path_independent
    (tx0 px0 : Int) (moves : List Int) :
    let fin := moves.foldl stepDrag (tx0, px0)
    fin.1 - fin.2 = tx0 - px0 := by
  dsimp only
  induction moves generalizing tx0 px0 with
  | nil => rfl
  | cons p tl ih =>
    simp only [List.foldl_cons, stepDrag]
    have h := ih (tx0 + p - px0) p
    omega

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Control
