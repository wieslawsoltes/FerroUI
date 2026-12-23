/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.RenderTarget
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.RenderTarget

def stepElapsed (start : Option Int) (now : Int) : Int × Option Int :=
  match start with
  | none => (0, some now)
  | some s => (now - s, some s)

theorem render_target_stopwatch_latch_once_and_monotone (t0 t1 t2 : Int)
    (h1 : t0 ≤ t1) (h2 : t1 ≤ t2) :
    let (e0, s1) := stepElapsed none t0
    let (e1, s2) := stepElapsed s1 t1
    let (e2, _) := stepElapsed s2 t2
    e0 = 0 ∧ s1 = some t0 ∧ s2 = some t0 ∧ 0 ≤ e1 ∧ e1 ≤ e2 := by
  dsimp only [stepElapsed]
  exact ⟨rfl, rfl, rfl, by omega, by omega⟩

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.RenderTarget
