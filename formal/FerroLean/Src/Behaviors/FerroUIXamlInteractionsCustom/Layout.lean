/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Layout
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Layout

def stepFluid (st : Int × Int) (cur : Int) : Int × Int :=
  (st.1 + (st.2 - cur), cur)

theorem fluid_move_zero_motion_suppressed_and_telescoping (p0 : Int) (ps : List Int) :
    (p0 - p0 = 0) ∧
    (let fin := ps.foldl stepFluid (0, p0); fin.1 = p0 - fin.2) := by
  refine ⟨by omega, ?_⟩
  suffices ∀ acc prev, (ps.foldl stepFluid (acc, prev)).1 + (ps.foldl stepFluid (acc, prev)).2 = acc + prev by
    have h := this 0 p0; omega
  induction ps with
  | nil => intro acc prev; rfl
  | cons p tl ih =>
    intro acc prev
    simp only [List.foldl_cons, stepFluid]
    have h := ih (acc + (prev - p)) p
    omega

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Layout
