/-!
  # FerroLean.Src.FerroUISystem.Task
-/

namespace FerroLean.Src.FerroUISystem.Task

structure OneshotState where
  receivers : Nat
  complete : Bool
  val : Option Nat
  wakers : List Nat
  deriving DecidableEq

def completeOneshot (s : OneshotState) (v : Nat) : Bool × OneshotState :=
  if s.receivers = 0 then (false, s)
  else (true, ⟨s.receivers, true, some v, []⟩)

theorem oneshot_complete_rejects_zero_receivers_and_drains (s : OneshotState) (v : Nat) :
    (s.receivers = 0 → (completeOneshot s v).1 = false ∧ (completeOneshot s v).2 = s) ∧
    (0 < s.receivers → (completeOneshot s v).1 = true ∧
      (completeOneshot s v).2.complete = true ∧
      (completeOneshot s v).2.wakers = []) := by
  unfold completeOneshot
  refine ⟨fun h => by simp [h], fun h => ?_⟩
  have hne : s.receivers ≠ 0 := by omega
  simp [hne]

end FerroLean.Src.FerroUISystem.Task
