/-!
  # FerroLean.Src.FerroUIDialogs.RootPart02
-/

namespace FerroLean.Src.FerroUIDialogs.RootPart02

def trySet (cur : Option Nat) (v : Nat) : Bool × Option Nat :=
  match cur with | none => (true, some v) | some old => (false, some old)

theorem dialogs_tcs_first_writer_wins_oneshot (v1 v2 : Nat) :
    let (ok1, s1) := trySet none v1
    let (ok2, s2) := trySet s1 v2
    ok1 = true ∧ s1 = some v1 ∧ ok2 = false ∧ s2 = some v1 := by
  simp [trySet]

end FerroLean.Src.FerroUIDialogs.RootPart02
