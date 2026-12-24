/-!
  # FerroLean.Src.FerroUIThemesWinUI.RootPart02
-/

namespace FerroLean.Src.FerroUIThemesWinUI.RootPart02

def updateHc (oldFollows newFollows : Bool) (users : Nat) : Bool × Nat :=
  if oldFollows = newFollows then (false, users)
  else if newFollows then (decide (users = 0), users + 1)
  else (decide (users = 1), users - 1)

theorem winui_high_contrast_refcount_edges_and_idempotent (f : Bool) (u : Nat) :
    updateHc f f u = (false, u) ∧
    updateHc false true 0 = (true, 1) ∧
    updateHc true false 1 = (true, 0) ∧
    (updateHc false true (u + 1)).1 = false := by
  cases f <;> simp [updateHc]

end FerroLean.Src.FerroUIThemesWinUI.RootPart02
