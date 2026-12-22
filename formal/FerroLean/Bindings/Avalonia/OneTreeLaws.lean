import FerroLean.Bindings.Avalonia.OneTree

/-!
  # FerroLean.Bindings.Avalonia.OneTreeLaws

  The list of children that .NET has and the one of FerroUI are the same after every sequence of changes of both, also when handlers change them
  meanwhile (`OneTree`). Without any of the three rules they are not: there is a history for each.
-/

namespace FerroLean.Bindings.Avalonia.OneTreeLaws
open FerroLean.Bindings.Avalonia.OneTree

/-- Those at the place are what comes, and the rest is where it was. -/
theorem told_by_its_place (c : Change) (l : Children) (p : Nat) (hp : p = min c.place l.length) :
    (l.take p ++ l.drop (p + c.gone)).take p ++ ((c.apply l).drop p).take c.came.length ++ (l.take p ++ l.drop (p + c.gone)).drop p = c.apply l := by
  have size : (l.take p).length = p := by rw [List.length_take]; omega
  have same : c.apply l = l.take p ++ c.came ++ l.drop (p + c.gone) := by
    unfold Change.apply
    by_cases inside : c.place ≤ l.length
    · rw [hp, Nat.min_eq_left inside]
    · have over : l.length ≤ c.place := by omega
      rw [hp, Nat.min_eq_right over, List.take_of_length_le over, List.take_of_length_le (Nat.le_refl _),
        List.drop_eq_nil_of_le (by omega : l.length ≤ c.place + c.gone), List.drop_eq_nil_of_le (by omega : l.length ≤ l.length + c.gone)]
  rw [same]
  clear same hp
  generalize l.drop (p + c.gone) = d
  generalize l.take p = a at size ⊢
  subst size
  simp

/-- What FerroUI tells makes the lists the same, if they were before the change or there is something more to tell. -/
theorem told_lists_are_the_same (c : Change) (place : Nat) (heard reading : Sides → Sides) (first : Sides)
    (quiet : ∀ s, (heard s).told = s.told → heard s = s) (giving : first.giving = false)
    (next : first.changes = first.seen + 1 → first.ferro = c.apply first.net ∧ place = min c.place first.net.length) :
    (tell {} c place heard reading first).net = (tell {} c place heard reading first).ferro := by
  simp only [tell]
  rw [ite_eq_right (by rw [giving]; exact Bool.false_ne_true)]
  split
  · rename_i isNext
    obtain ⟨made, at'⟩ := next (isNext.resolve_right (by decide))
    split
    · rename_i nobody
      rw [quiet _ (nobody.resolve_right (by decide))]
      show _ = first.ferro
      simp only
      rw [made]
      exact told_by_its_place c first.net place at'
    · rfl
  · rfl

/-- The two lists agree, and .NET is told of every change. -/
def Agree (s : Sides) : Prop := s.giving = false ∧ s.net = s.ferro ∧ s.seen = s.changes

theorem lists_that_agree_stay_the_same (r : Raises) : ∀ s, Agree s → Agree (run {} r s) := by
  induction r with
  | none => exact fun _ h => h
  | ferro c before heard reading after rest ihb ihh ihr iha iht =>
    intro s ⟨giving, same, seen⟩
    refine iht _ (iha _ ?_)
    have b := run_keeps {} before (raised c s)
    have t := tell_keeps {} c (min c.place s.ferro.length) _ _ _ _ (run_keeps {} heard) (run_keeps {} reading) (run {} before (raised c s))
    refine ⟨t.1.trans (b.1.trans giving), told_lists_are_the_same c _ _ _ _ (quiet_is_nothing {} heard) (b.1.trans giving) ?_, t.2.2⟩
    intro isNext
    by_cases some : (raised c s).told < (run {} before (raised c s)).told
    · have := what_was_told_is_seen {} before _ some
      omega
    · rw [quiet_is_nothing {} before (raised c s) (Nat.le_antisymm (Nat.le_of_not_lt some) (Nat.le_trans (Nat.le_add_right _ _) b.2.1))]
      exact ⟨by simp only [raised, same], by simp only [raised, same]⟩
  | net steps reading rest ihs ihr iht =>
    intro s ⟨giving, same, seen⟩
    refine iht _ ?_
    have b := gave_keeps {} steps.own.length _ _ (run_keeps {} reading) s (run {} steps (start steps s))
    refine ⟨b.1.trans giving, ?_, b.2.2 ((run_keeps {} steps (start steps s)).2.2 seen)⟩
    simp only [gave]
    rw [show (if True then steps.own.length else 2) = steps.own.length from rfl]
    split
    · rfl
    · rename_i few
      have most : ¬ steps.own.length < (run {} steps (start steps s)).told - s.told := fun more => few ⟨giving, more⟩
      have told : (start steps s).told = s.told := rfl
      have made := as_many_are_the_same {} steps (start steps s) rfl (by omega)
      show (run {} steps (start steps s)).net = (run {} steps (start steps s)).ferro
      rw [made.1, made.2]
      simp only [start, same]

/-- Whatever either side changes, and whatever handlers of both change meanwhile, both lists are the same afterwards. -/
theorem one_tree (r : Raises) : (run {} r {}).net = (run {} r {}).ferro := (lists_that_agree_stay_the_same r {} ⟨rfl, rfl, rfl⟩).2.1

private def then_comes (n : Nat) (later : Raises := .none) : Raises := .ferro { came := [n] } .none .none .none later .none

/-- Counterexample: a handler that hears of a change before .NET changes the list again. Told by their places, the two come in the wrong order. -/
theorem places_alone_are_wrong :
    let s := run { nextOnly := false } (.ferro { came := [1] } (then_comes 2) .none .none .none .none) {}
    s.ferro = [2, 1] ∧ s.net = [2, 2] := by decide

/-- Counterexample: .NET gives one, and a handler of it makes one more. Two changes were told, as for one that goes and one that comes. -/
theorem two_may_be_one_too_many :
    let s := run { ownOnly := false } (.net (then_comes 1 (then_comes 2)) .none .none) {}
    s.ferro = [2, 1] ∧ s.net = [1] := by decide

/-- Counterexample: a handler of the one that goes puts another in, before the one that comes is there. -/
theorem a_change_in_between_is_missed :
    let s := run { between := false } (.ferro { gone := 1, came := [1] } .none (then_comes 2) .none .none .none) { ferro := [5], net := [5] }
    s.ferro = [2, 1] ∧ s.net = [2, 2] := by decide

end FerroLean.Bindings.Avalonia.OneTreeLaws
