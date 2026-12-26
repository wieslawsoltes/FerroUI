import FerroLean.Src.FerroUIPlatformCore.RefusedCalls

/-!
  # FerroLean.Bindings.DotNet.Refusals

  FerroUI refuses what an object cannot do for an application, and code of .NET throws, while calls lie in each other: .NET calls FerroUI, that calls
  a handler of .NET, which calls FerroUI again. Neither may end the frames of the other side, so both are kept until the call returns.

  * A refusal belongs to the innermost call it happened in, which its number says (`FerroLean.Src.FerroUIPlatformCore.RefusedCalls`).
  * An exception is kept with the number of the calls around it (`Failed` in `FerroElementBridge.cs`). The call that ends takes the one with its own
    number (`Leave`).
-/

namespace FerroLean.Bindings.DotNet.Refusals
open FerroLean.Src.FerroUIPlatformCore.RefusedCalls (Work)

structure Calls where
  depth : Nat := 0
  /-- The number of the calls around each exception, the last first. -/
  thrown : List Nat := []
  /-- The calls that threw one, the last first. -/
  gave : List Nat := []

/-- Code of .NET threw below `depth` calls. The first of a call stays. -/
def throws (s : Calls) : Calls := match s.thrown with
  | top :: _ => if top < s.depth then { s with thrown := s.depth :: s.thrown } else s
  | [] => { s with thrown := [s.depth] }

/-- A call ends, and throws what has its number. -/
def leave (s : Calls) : Calls := match s.thrown with
  | top :: rest => if s.depth ≤ top then { depth := s.depth - 1, thrown := rest, gave := s.depth :: s.gave } else { s with depth := s.depth - 1 }
  | [] => { s with depth := s.depth - 1 }

def runs : Work → Calls → Calls
  | .done, s => s
  | .fails next, s => runs next (throws s)
  | .call body next, s => runs next (leave (runs body { s with depth := s.depth + 1 }))

/-- Whether code of .NET threw in the work itself. -/
def failsHere : Work → Bool
  | .done => false
  | .fails _ => true
  | .call _ next => failsHere next

/-- The exceptions of the calls around this one are below its own. -/
def Below (d : Nat) : List Nat → Prop
  | [] => True
  | top :: _ => top < d

/-- What a call finds when its work is done: those around it as they were, with its own above them if there is one. -/
theorem a_work_keeps_the_others : ∀ (w : Work) (s : Calls) (old : List Nat), Below s.depth old → (s.thrown = old ∨ s.thrown = s.depth :: old) →
    (runs w s).depth = s.depth ∧
      (runs w s).thrown = (if failsHere w ∨ s.thrown = s.depth :: old then s.depth :: old else old)
  | .done, s, old, below, has => by
    have differs : old ≠ s.depth :: old := fun same => by have := congrArg List.length same; simp at this
    rcases has with is | is <;> simp [runs, failsHere, is, differs]
  | .fails next, s, old, below, has => by
    have now : (throws s).depth = s.depth ∧ (throws s).thrown = s.depth :: old := by
      rcases has with is | is
      · cases old with
        | nil => simp [throws, is]
        | cons top rest => simp only [Below] at below; simp [throws, is, below]
      · simp [throws, is]
    have ⟨same, after⟩ := a_work_keeps_the_others next (throws s) old (by rw [now.1]; exact below) (.inr (by rw [now.1, now.2]))
    simp only [runs, failsHere]
    refine ⟨by rw [same, now.1], ?_⟩
    rw [after, now.1, now.2]; simp
  | .call body next, s, old, below, has => by
    have inner : Below (s.depth + 1) s.thrown := by
      rcases has with is | is
      · rw [is]; cases old with
        | nil => trivial
        | cons top rest => simp only [Below] at below ⊢; omega
      · rw [is]; simp [Below]
    have ⟨sameIn, afterIn⟩ := a_work_keeps_the_others body { s with depth := s.depth + 1 } s.thrown inner (.inl rfl)
    have left : (leave (runs body { s with depth := s.depth + 1 })).depth = s.depth ∧ (leave (runs body { s with depth := s.depth + 1 })).thrown = s.thrown := by
      by_cases own : failsHere body = true
      · have is : (runs body { s with depth := s.depth + 1 }).thrown = (s.depth + 1) :: s.thrown := by rw [afterIn]; simp [own]
        simp only [leave, is, sameIn]; simp
      · have is : (runs body { s with depth := s.depth + 1 }).thrown = s.thrown := by
          rw [afterIn]
          have differs : s.thrown ≠ (s.depth + 1) :: s.thrown := fun same => by have := congrArg List.length same; simp at this
          simp [own, differs]
        simp only [leave, is, sameIn]
        cases h : s.thrown with
        | nil => simp
        | cons top rest =>
          rw [h] at inner; simp only [Below] at inner
          have : ¬ s.depth + 1 ≤ top := by omega
          simp [this]
    have ⟨same, after⟩ := a_work_keeps_the_others next (leave (runs body { s with depth := s.depth + 1 })) old (by rw [left.1]; exact below) (by rw [left.1, left.2]; exact has)
    refine ⟨by simp only [runs]; rw [same, left.1], ?_⟩
    change (runs next (leave (runs body { s with depth := s.depth + 1 }))).thrown = if failsHere next = true ∨ s.thrown = s.depth :: old then s.depth :: old else old
    rw [after, left.1, left.2]

/-- A call throws exactly where code of .NET threw in its own work, and what is kept for the calls around it stays. -/
theorem a_call_throws_its_own (body : Work) (s : Calls) (below : Below (s.depth + 1) s.thrown) :
    let ends := runs body { s with depth := s.depth + 1 }
    (leave ends).thrown = s.thrown ∧ (leave ends).gave = (if failsHere body then [s.depth + 1] else []) ++ ends.gave := by
  have ⟨same, after⟩ := a_work_keeps_the_others body { s with depth := s.depth + 1 } s.thrown below (.inl rfl)
  by_cases own : failsHere body = true
  · have is : (runs body { s with depth := s.depth + 1 }).thrown = (s.depth + 1) :: s.thrown := by rw [after]; simp [own]
    simp only [leave, is, same]; simp [own]
  · have is : (runs body { s with depth := s.depth + 1 }).thrown = s.thrown := by
      rw [after]
      have differs : s.thrown ≠ (s.depth + 1) :: s.thrown := fun same => by have := congrArg List.length same; simp at this
      simp [own, differs]
    simp only [leave, is, same]
    cases h : s.thrown with
    | nil => simp [own]
    | cons top rest =>
      rw [h] at below; simp only [Below] at below
      have : ¬ s.depth + 1 ≤ top := by omega
      simp [this, own]

/-- Counterexample: with one place for an exception and the outermost call as the one that throws it, a handler that catches what its own call threw
catches nothing, and the program goes on behind a call that failed. -/
theorem one_place_is_thrown_too_late :
    let s := runs (.call (.call (.fails .done) .done) .done) {}
    s.gave = [2] ∧ s.thrown = [] := by decide

end FerroLean.Bindings.DotNet.Refusals
