/-!
  # FerroLean.Bindings.Avalonia.TakenObjects

  FerroUI makes elements of its own, as the parts of a template. The object .NET has for one is made when somebody asks for it, and has what the
  program put into it, as handlers. The nearest element around it that .NET made keeps that object (`KeepTaken` in `TreesRuntime.cs`,
  `ferro_avalonia_owner_of`), so it lives as long as that one.

  Now and then an owner looks through those it keeps. It passes on those that have another element of .NET around them, and lets go of those that have
  none and are in no tree. Whether one is in a tree is not enough: the parts of a page that is not shown are in none.
-/

namespace FerroLean.Bindings.Avalonia.TakenObjects

structure State where
  /-- The nearest element of .NET around an element of FerroUI. -/
  around : Nat → Option Nat := fun _ => none
  /-- Whether an element is in a tree, for one of .NET and for one without any around it. The others are where the one around them is. -/
  shown : Nat → Bool := fun _ => true
  /-- The objects an element of .NET keeps. -/
  kept : Nat → List Nat := fun _ => []

def inTree (s : State) (o : Nat) : Bool := match s.around o with
  | some w => s.shown w
  | none => s.shown o

/-- What an owner keeps after a look that asks who is around each. -/
def stays (s : State) (w o : Nat) : Bool := s.around o == some w || (s.around o == none && s.shown o)

def put {α : Type} (f : Nat → α) (k : Nat) (v : α) : Nat → α := fun x => if x = k then v else f x

inductive Step where
  /-- Somebody asks for the object of an element. `looks`: its owner looks through those it keeps. -/
  | take (element : Nat) (looks : Bool)
  /-- The element comes into another one, or leaves the one it was in. -/
  | move (element : Nat) (to : Option Nat)
  /-- An element comes into a tree or leaves it. -/
  | shows (element : Nat) (is : Bool)
  /-- .NET lets go of an element it made. -/
  | ends (owner : Nat)

/-- An owner looks through those it keeps. `asksWho`: it asks who is around each of them, and not whether it is in a tree. -/
def look (asksWho : Bool) (s : State) (w : Nat) : State :=
  if asksWho then
    { s with kept := fun x => if x = w then (s.kept w).filter (stays s w)
                              else s.kept x ++ (s.kept w).filter (fun o => s.around o == some x) }
  else { s with kept := put s.kept w ((s.kept w).filter (inTree s)) }

def step (asksWho : Bool) (s : State) : Step → State
  | .take o looks => match s.around o with
    | none => s
    | some w =>
      let s := if looks then look asksWho s w else s
      { s with kept := put s.kept w (o :: s.kept w) }
  | .move o w => { s with around := put s.around o w }
  | .shows w is => { s with shown := put s.shown w is }
  | .ends w => { s with kept := put s.kept w [] }

def run (asksWho : Bool) (steps : List Step) (s : State := {}) : State := steps.foldl (step asksWho) s

/-- Nothing of this takes an element out of its owner, or ends the owner. -/
def Leaves (o w : Nat) : Step → Prop
  | .move x _ => x ≠ o
  | .ends x => x ≠ w
  | _ => True

theorem a_look_keeps_what_is_in_it (s : State) (o w x : Nat) (is : s.around o = some w) (has : o ∈ s.kept w) :
    o ∈ (look true s x).kept w := by
  simp only [look, ite_true]
  split
  · rename_i same
    subst same
    exact List.mem_filter.2 ⟨has, by simp [stays, is]⟩
  · exact List.mem_append_left _ has

theorem step_keeps_it (s : State) (o w : Nat) (a : Step) (fine : Leaves o w a) (is : s.around o = some w) (has : o ∈ s.kept w) :
    (step true s a).around o = some w ∧ o ∈ (step true s a).kept w := by
  cases a with
  | take x looks =>
    simp only [step]
    split
    · exact ⟨is, has⟩
    · rename_i y _
      have after : (if looks = true then look true s y else s).around o = some w ∧ o ∈ (if looks = true then look true s y else s).kept w := by
        split
        · exact ⟨by simp only [look, ite_true]; exact is, a_look_keeps_what_is_in_it s o w y is has⟩
        · exact ⟨is, has⟩
      refine ⟨after.1, ?_⟩
      simp only [put]
      split
      · rename_i same
        subst same
        exact List.mem_cons_of_mem _ after.2
      · exact after.2
  | move x to =>
    refine ⟨?_, has⟩
    simp only [step, put]
    rw [ite_eq_right (fun same => fine same.symm)]
    exact is
  | shows x yes => exact ⟨is, has⟩
  | ends x =>
    refine ⟨is, ?_⟩
    simp only [step, put]
    rw [ite_eq_right (fun same => fine same.symm)]
    exact has

/-- An object that was taken is kept by the element of .NET around it as long as that one lives and has the element, shown or not. -/
theorem kept_as_long_as_its_owner (before after : List Step) (o w : Nat) (looks : Bool)
    (is : (run true before).around o = some w) (fine : ∀ a ∈ after, Leaves o w a) :
    o ∈ (run true (before ++ .take o looks :: after)).kept w := by
  suffices ∀ s : State, s.around o = some w → o ∈ s.kept w → o ∈ (after.foldl (step true) s).kept w by
    simp only [run, List.foldl_append, List.foldl_cons]
    simp only [run] at is
    refine this _ ?_ ?_
    · simp only [step, is]
      split
      · simp only [look, ite_true]; exact is
      · exact is
    · simp only [step, is, put, ite_true]
      exact List.mem_cons_self
  clear is
  induction after with
  | nil => exact fun _ _ has => has
  | cons a rest ih =>
    intro s is has
    have next := step_keeps_it s o w a (fine a List.mem_cons_self) is has
    exact ih (fun b hb => fine b (List.mem_cons_of_mem _ hb)) _ next.1 next.2

/-- After a look an owner keeps nothing that is in no element of .NET and in no tree, so a template that is gone goes with its parts. -/
theorem a_look_leaves_what_is_in_it (s : State) (w o : Nat) (has : o ∈ (look true s w).kept w) :
    s.around o = some w ∨ (s.around o = none ∧ s.shown o = true) := by
  simp only [look, ite_true] at has
  simpa [stays] using (List.mem_filter.1 has).2

/-- And one that moved to another element of .NET is kept by that one from then on. -/
theorem a_look_passes_on_what_moved (s : State) (w o x : Nat) (has : o ∈ s.kept w) (moved : s.around o = some x) :
    o ∈ (look true s w).kept x := by
  simp only [look, ite_true]
  split
  · rename_i same
    subst same
    exact List.mem_filter.2 ⟨has, by simp [stays, moved]⟩
  · exact List.mem_append_right _ (List.mem_filter.2 ⟨has, by simp [moved]⟩)

/-- Counterexample: an owner that asks for the tree. It is taken out of its tree with its part 1; when somebody asks for part 2, the object of the
first is let go of, with its handlers. -/
theorem parts_of_what_is_not_shown_are_lost :
    1 ∉ (run false [.move 1 (some 9), .move 2 (some 9), .take 1 false, .shows 9 false, .take 2 true]).kept 9 ∧
      1 ∈ (run true [.move 1 (some 9), .move 2 (some 9), .take 1 false, .shows 9 false, .take 2 true]).kept 9 := by decide

/-- The limit of it: one that moves to another owner is kept by the first until that one looks. It goes with the first if that ends before. -/
theorem one_that_moved_may_go_with_the_first :
    1 ∉ (run true [.move 1 (some 8), .take 1 false, .move 1 (some 9), .ends 8]).kept 9 := by decide

end FerroLean.Bindings.Avalonia.TakenObjects
