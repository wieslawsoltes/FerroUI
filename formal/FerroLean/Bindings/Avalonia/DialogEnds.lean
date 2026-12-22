/-!
  # FerroLean.Bindings.Avalonia.DialogEnds

  Who waits for the end of a dialog hears it once.

  A window that is shown as a dialog has in FerroUI what its end does (`modal_subscription` in `window.rs`). Who asks for the end
  (`when_dialog_ends`) comes after what is there, and is called at once where the window is no dialog, or no longer: a handler may close it while
  it is being shown. .NET keeps nothing of its own for that: the task of `ShowDialog` is one of those that ask.
-/

namespace FerroLean.Bindings.Avalonia.DialogEnds

/-- A window: who its end as a dialog calls, in this order (`none`: it is no dialog), and who was called. -/
structure Window where
  waiting : Option (List Nat) := none
  called : List Nat := []

/-- What happens to a window. -/
inductive Step where
  | shows
  | asks (who : Nat)
  | ends

/-- `show_core`, `when_dialog_ends`, and the end of the dialog, however it comes. -/
def step (window : Window) : Step → Window
  | .shows =>
    match window.waiting with
    | none => { window with waiting := some [] }
    | some _ => window
  | .asks who =>
    match window.waiting with
    | none => { window with called := window.called ++ [who] }
    | some others => { window with waiting := some (others ++ [who]) }
  | .ends =>
    match window.waiting with
    | none => window
    | some all => { waiting := none, called := window.called ++ all }

def run (window : Window) (steps : List Step) : Window := steps.foldl step window

/-- Who asked, in order. -/
def asked : List Step → List Nat
  | [] => []
  | .shows :: rest => asked rest
  | .asks who :: rest => who :: asked rest
  | .ends :: rest => asked rest

/-- Who was called, and after them who waits. -/
def known (window : Window) : List Nat := window.called ++ window.waiting.getD []

theorem asked_in_parts (first second : List Step) : asked (first ++ second) = asked first ++ asked second := by
  induction first with
  | nil => simp [asked]
  | cons one rest ih => cases one <;> simp [asked, ih]

theorem a_step_adds_who_asks (window : Window) (one : Step) : known (step window one) = known window ++ asked [one] := by
  obtain ⟨waiting, called⟩ := window
  cases one <;> cases waiting <;> simp [step, known, asked]

theorem nobody_is_lost_or_told_twice (steps : List Step) : ∀ window, known (run window steps) = known window ++ asked steps := by
  induction steps with
  | nil => intro window; simp [run, asked]
  | cons one rest ih =>
    intro window
    have next := ih (step window one)
    rw [a_step_adds_who_asks, List.append_assoc, ← asked_in_parts] at next
    exact next

theorem nobody_waits_after_the_end (window : Window) : (step window .ends).waiting = none := by
  obtain ⟨waiting, called⟩ := window
  cases waiting <;> simp [step]

/-- Whatever happened to a window before, when it is no dialog any more everybody who asked was called once, in the order they asked. -/
theorem the_end_calls_everybody_once (steps : List Step) : (run {} (steps ++ [.ends])).called = asked steps := by
  have all := nobody_is_lost_or_told_twice (steps ++ [.ends]) {}
  have over : (run {} (steps ++ [.ends])).waiting = none := by
    simp only [run, List.foldl_append, List.foldl_cons, List.foldl_nil]
    exact nobody_waits_after_the_end _
  simp only [known, over, asked_in_parts, asked, Option.getD_none, List.append_nil, List.nil_append] at all
  exact all

/-- Who asks when the dialog has ended is called at once, and does not wait for the next one. -/
theorem who_asks_late_is_called_at_once (window : Window) (who : Nat) (over : window.waiting = none) :
    (step window (.asks who)).called = window.called ++ [who] := by
  simp [step, over]

/-- The other way: a place of .NET for one that waits, which the next one takes. -/
def stepOfOnePlace (window : Window) : Step → Window
  | .shows => window
  | .asks who => { window with waiting := some [who] }
  | .ends => { waiting := none, called := window.called ++ window.waiting.getD [] }

/-- Counterexample: with one place the first of two that wait hears nothing, and neither does who asks after the end. -/
theorem one_place_loses_who_waits :
    (([.shows, .asks 1, .asks 2, .ends] : List Step).foldl stepOfOnePlace {}).called = [2] ∧
      (([.shows, .ends, .asks 1] : List Step).foldl stepOfOnePlace {}).called = [] :=
  ⟨rfl, rfl⟩

end FerroLean.Bindings.Avalonia.DialogEnds
