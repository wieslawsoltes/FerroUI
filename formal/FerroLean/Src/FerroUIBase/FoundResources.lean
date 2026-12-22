/-!
  # FerroLean.Src.FerroUIBase.FoundResources

  The setters of styles that follow a resource (`styling::engine::found`). An element goes to a state with the resources
  it finds. One that asks at a place and for a theme variant that were asked for before gets the same state without a
  look, while nothing changed since (`shared_lookups::versions`): every change of a resource, of who has it, or of a place
  above elements has a number of its own.

  Whoever asks has what a look would find now, whatever was changed and asked before.
-/

namespace FerroLean.Src.FerroUIBase.FoundResources

/-- A question: the place of the element, and the theme variant. -/
abbrev Question := Nat × Nat

/-- What was found for a question, and when: the question, the number of the last change, and what a look found. -/
abbrev Answer := Question × Nat × Nat

structure World where
  /-- What a look finds now. -/
  find : Question → Nat := fun _ => 0
  version : Nat := 0
  known : List Answer := []

inductive Step where
  | change (find : Question → Nat)
  | ask (q : Question)

def answer (q : Question) (version : Nat) : List Answer → Option Nat
  | [] => none
  | a :: rest => if a.1 = q ∧ a.2.1 = version then some a.2.2 else answer q version rest

/-- What an element that asks gets. -/
def asked (w : World) (q : Question) : Nat := (answer q w.version w.known).getD (w.find q)

def step (w : World) : Step → World
  | .change find => { w with find := find, version := w.version + 1 }
  | .ask q => { w with known := (q, w.version, asked w q) :: w.known }

structure Kept (w : World) : Prop where
  old : ∀ a ∈ w.known, a.2.1 ≤ w.version
  now : ∀ a ∈ w.known, a.2.1 = w.version → a.2.2 = w.find a.1

theorem an_answer_is_found (w : World) (q : Question) (x : Nat) :
    ∀ known : List Answer, (∀ a ∈ known, a.2.1 = w.version → a.2.2 = w.find a.1) → answer q w.version known = some x → x = w.find q := by
  intro known
  induction known with
  | nil => intro _ h; simp [answer] at h
  | cons a rest ih =>
    intro all h
    unfold answer at h
    by_cases c : a.1 = q ∧ a.2.1 = w.version
    · rw [ite_eq_left c] at h
      have e : a.2.2 = x := Option.some.inj h
      rw [← e, all a (by simp) c.2, c.1]
    · rw [ite_eq_right c] at h
      exact ih (fun b hb => all b (by simp [hb])) h

theorem who_asks_has_it (w : World) (k : Kept w) (q : Question) : asked w q = w.find q := by
  unfold asked
  cases h : answer q w.version w.known with
  | none => rfl
  | some x => exact an_answer_is_found w q x w.known k.now h

theorem step_is_kept (w : World) (k : Kept w) (s : Step) : Kept (step w s) := by
  cases s with
  | change find =>
    refine ⟨fun a ha => Nat.le_succ_of_le (k.old a ha), fun a ha h => ?_⟩
    have := k.old a ha
    simp only [step] at h
    omega
  | ask q =>
    refine ⟨fun a ha => ?_, fun a ha h => ?_⟩
    · rcases List.mem_cons.mp ha with ha | ha
      · subst ha; exact Nat.le_refl _
      · exact k.old a ha
    · rcases List.mem_cons.mp ha with ha | ha
      · subst ha; exact who_asks_has_it w k q
      · exact k.now a ha h

/-- After every history of changes and questions, an element that asks has what a look finds then. -/
theorem what_is_shared_is_what_a_look_finds (steps : List Step) (q : Question) : let w := steps.foldl step {}; asked w q = w.find q := by
  have all : ∀ (steps : List Step) (w : World), Kept w → Kept (steps.foldl step w) := by
    intro steps
    induction steps with
    | nil => exact fun w k => k
    | cons s rest ih => exact fun w k => ih _ (step_is_kept w k s)
  exact who_asks_has_it _ (all steps {} ⟨fun _ h => by simp at h, fun _ h => by simp at h⟩) q

end FerroLean.Src.FerroUIBase.FoundResources
