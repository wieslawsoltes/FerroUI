/-!
  # FerroLean.Src.Browser.FerroUIBrowser.Interop
-/

namespace FerroLean.Browser.Interop

def settle (cur : Option Nat) (v : Nat) : Bool × Option Nat :=
  match cur with
  | none => (true, some v)
  | some old => (false, some old)

theorem browser_promise_completion_single_shot_immutable (v1 v2 : Nat) :
    let (ok1, s1) := settle none v1
    let (ok2, s2) := settle s1 v2
    ok1 = true ∧ s1 = some v1 ∧ ok2 = false ∧ s2 = some v1 := by
  simp [settle]

end FerroLean.Browser.Interop
