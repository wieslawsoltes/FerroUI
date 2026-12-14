/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Composition
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Composition

def stepOrbit (st : Int × Int) (p : Int) : Int × Int :=
  (st.1 + (p - st.2), p)

theorem orbit_effect_drag_delta_telescopes_and_release_freezes (p0 : Int) (ps : List Int) :
    let fin := ps.foldl stepOrbit (0, p0)
    fin.1 = fin.2 - p0 := by
  suffices ∀ acc last, (ps.foldl stepOrbit (acc, last)).1 - (ps.foldl stepOrbit (acc, last)).2 = acc - last by
    have h := this 0 p0; omega
  induction ps with
  | nil => intro acc last; rfl
  | cons p tl ih =>
    intro acc last
    simp only [List.foldl_cons, stepOrbit]
    have h := ih (acc + (p - last)) p
    omega

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Composition
