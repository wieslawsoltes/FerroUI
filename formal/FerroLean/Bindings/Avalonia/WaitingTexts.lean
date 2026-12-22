/-!
  # FerroLean.Bindings.Avalonia.WaitingTexts

  A text .NET writes to a property that has another one of FerroUI beside it (`FerroChanges.Text`, `changes::text`). .NET
  puts the text behind those that wait, and its place and the time beside the value; FerroUI reads it when it takes what
  changed, for the objects that are noted, and the texts are none any more: the time is another one. A place beside a
  value may be left behind, where something else gives the property its value when FerroUI looks.

  What FerroUI reads is the text .NET wrote last to this object, or nothing. Without the time it could be the text of
  another one.
-/

namespace FerroLean.Bindings.Avalonia.WaitingTexts

structure Side where
  time : Nat := 0
  /-- The texts that wait, by their place. -/
  texts : List Nat := []
  /-- The time and the place beside the value of an object. -/
  beside : Nat → Option (Nat × Nat) := fun _ => none
  noted : List Nat := []
  /-- The text of the property of .NET, and of that of FerroUI. -/
  net : Nat → Nat := fun _ => 0
  own : Nat → Nat := fun _ => 0

def put {α : Type} (f : Nat → α) (o : Nat) (e : α) : Nat → α := fun x => if x = o then e else f x

/-- What FerroUI reads for an object; `asks`: it looks at the time. -/
def read (asks : Bool) (s : Side) (o : Nat) : Option Nat := match s.beside o with
  | some (time, place) => if time = s.time ∨ asks = false then s.texts[place]? else none
  | none => none

inductive Step where
  /-- .NET writes a text without a call. -/
  | write (o t : Nat)
  /-- It writes one with a call, which both properties get. -/
  | call (o t : Nat)
  /-- FerroUI takes what is noted, but for some objects whose value something else gives now. -/
  | take (others : List Nat)

def step (s : Side) : Step → Side
  | .write o t => { s with texts := s.texts ++ [t], beside := put s.beside o (some (s.time, s.texts.length)), noted := o :: s.noted, net := put s.net o t }
  | .call o t => { s with beside := put s.beside o none, net := put s.net o t, own := put s.own o t }
  | .take others =>
    { s with time := s.time + 1, texts := [], noted := []
             own := fun o => if o ∈ s.noted ∧ o ∉ others then (read true s o).getD (s.own o) else s.own o
             beside := fun o => if o ∈ s.noted ∧ o ∉ others then none else s.beside o }

def run (steps : List Step) : Side := steps.foldl step {}

structure Kept (s : Side) : Prop where
  past : ∀ o time place, s.beside o = some (time, place) → time ≤ s.time
  now : ∀ o place, s.beside o = some (s.time, place) → s.texts[place]? = some (s.net o)

theorem step_is_kept (s : Side) (h : Kept s) (a : Step) : Kept (step s a) := by
  cases a with
  | write o t =>
    refine ⟨fun x time place hx => ?_, fun x place hx => ?_⟩
    · by_cases c : x = o
      · subst c; simp [step, put] at hx; simp [step]; omega
      · exact h.past x time place (by simpa [step, put, c] using hx)
    · by_cases c : x = o
      · subst c; simp [step, put] at hx; subst hx; simp [step, put]
      · have known := h.now x place (by simpa [step, put, c] using hx)
        have within : place < s.texts.length := by
          rcases Nat.lt_or_ge place s.texts.length with l | l
          · exact l
          · rw [List.getElem?_eq_none l] at known; cases known
        simp only [step, put, c, ite_false]
        rw [List.getElem?_append_left within]; exact known
  | call o t =>
    refine ⟨fun x time place hx => ?_, fun x place hx => ?_⟩
    · by_cases c : x = o
      · subst c; simp [step, put] at hx
      · exact h.past x time place (by simpa [step, put, c] using hx)
    · by_cases c : x = o
      · subst c; simp [step, put] at hx
      · have := h.now x place (by simpa [step, put, c] using hx)
        simpa [step, put, c] using this
  | take others =>
    have before : ∀ x time place, (step s (.take others)).beside x = some (time, place) → s.beside x = some (time, place) := by
      intro x time place hx
      simp only [step] at hx
      split at hx
      · cases hx
      · exact hx
    refine ⟨fun x time place hx => ?_, fun x place hx => ?_⟩
    · have := h.past x time place (before x time place hx)
      simp [step]; omega
    · have := h.past x _ place (before x _ place hx)
      simp [step] at this; omega

theorem run_is_kept (steps : List Step) : Kept (run steps) := by
  have all : ∀ (steps : List Step) (s : Side), Kept s → Kept (steps.foldl step s) := by
    intro steps
    induction steps with
    | nil => exact fun s h => h
    | cons a rest ih => exact fun s h => ih _ (step_is_kept s h a)
  exact all steps {} ⟨fun _ _ _ h => by simp at h, fun _ _ h => by simp at h⟩

/-- After every history, what FerroUI reads for an object is the text .NET wrote last to it, or nothing. -/
theorem a_text_is_read_only_by_its_object (steps : List Step) (o t : Nat) (h : read true (run steps) o = some t) : t = (run steps).net o := by
  have kept := run_is_kept steps
  unfold read at h
  split at h
  · rename_i time place found
    split at h
    · rename_i same
      simp at same
      subst same
      rw [kept.now o place found] at h
      exact (Option.some.inj h).symm
    · cases h
  · cases h

/-- A text that is written has the property of FerroUI at the next take. -/
theorem the_next_take_gives_the_text (steps : List Step) (o t : Nat) (others : List Nat) (h : o ∉ others) :
    (step (step (run steps) (.write o t)) (.take others)).own o = t := by
  simp [step, put, read, h]

/-- Without the time, a place that was left behind gives an object the text of another one. -/
theorem without_the_time_it_is_the_text_of_another : read false (run [.write 1 10, .take [1], .write 2 20]) 1 = some 20 := by decide

theorem with_the_time_it_is_nothing : read true (run [.write 1 10, .take [1], .write 2 20]) 1 = none := by decide

end FerroLean.Bindings.Avalonia.WaitingTexts
