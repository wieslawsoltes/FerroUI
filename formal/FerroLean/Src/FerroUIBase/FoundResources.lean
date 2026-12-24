/-!
  # FerroLean.Src.FerroUIBase.FoundResources

  The setters of styles that follow a resource (`styling::engine::found`). An element goes to a state with the resources
  it finds. One that asks at a place and for a theme variant that were asked for before gets the same state without a
  look, while nothing changed since (`shared_lookups::version`): every change of a resource, or of who has it, has a number
  of its own. A place is the element itself, where it may have resources, and the record of the hosts above it
  (`shared_lookups::Place`). One that is moved is at another place then, and nothing changed for anybody
  (`Surroundings.what_is_found_at_a_place_is_the_same`).

  Whoever asks has what a look would find now, whatever was changed and asked before.

  A change of resources is told in the order in which the setters first gave the element a value. Its state knows that
  order (`found::History`), and says nothing where it is the order of a look at those that give a value now.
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

/-- A state is noted as the answer of a question where all of its resources were looked for (`StyleState::was_looked_for`). Until something changes, who
has it and asks that question gets it again, and may stay without asking. -/
theorem who_has_the_answer_stays (w : World) (k : Kept w) (q : Question) (a : Answer) (known : a ∈ w.known) (of : a.1 = q) (now : a.2.1 = w.version) :
    asked w q = a.2.2 := by
  rw [who_asks_has_it w k q, ← of]
  exact (k.now a known now).symm

/-- What a state knows: the setters of resources that give a value now, in the order of a look, and the order in which
setters were told, where that is another one. -/
structure Known where
  gives : List Nat
  history : Option (List Nat)

/-- The order in which the setters of an element were told. -/
def Known.told (k : Known) : List Nat := k.history.getD k.gives

/-- Setters give a value, one after the other: each has its place from the first time on. -/
def add (told : List Nat) : List Nat → List Nat
  | [] => told
  | a :: rest => add (if a ∈ told then told else told ++ [a]) rest

/-- The state an element goes to, where the setters `next` give a value on the way and `gives` do then. -/
def reached (k : Known) (gives next : List Nat) : Known :=
  { gives := gives, history := if add k.told next = gives then none else some (add k.told next) }

theorem told_of_reached (k : Known) (gives next : List Nat) : (reached k gives next).told = add k.told next := by
  show ((if add k.told next = gives then none else some (add k.told next)).getD gives) = add k.told next
  by_cases c : add k.told next = gives
  · rw [ite_eq_left c]; exact c.symm
  · rw [ite_eq_right c]; rfl

/-- Where all that give a value did so before, the order stays, and nothing has to be written down. -/
theorem nothing_new_leaves_the_order (told next : List Nat) (all : ∀ a ∈ next, a ∈ told) : add told next = told := by
  induction next with
  | nil => rfl
  | cons a rest ih =>
    unfold add
    rw [ite_eq_left (all a (by simp))]
    exact ih (fun b hb => all b (by simp [hb]))

/-- Whatever way an element came, its state knows the order in which entries of its own would have been made. -/
theorem told_as_entries_were_made (ways : List (List Nat × List Nat)) :
    (ways.foldl (fun k way => reached k way.1 way.2) ⟨[], none⟩).told = ways.foldl (fun told way => add told way.2) [] := by
  have all : ∀ (ways : List (List Nat × List Nat)) (k : Known),
      (ways.foldl (fun k way => reached k way.1 way.2) k).told = ways.foldl (fun told way => add told way.2) k.told := by
    intro ways
    induction ways with
    | nil => intro k; rfl
    | cons way rest ih => intro k; rw [List.foldl_cons, List.foldl_cons, ih, told_of_reached]
  exact all ways ⟨[], none⟩

/-- What a set has after a look for a state: the setters that give a value (`follows`) and have none yet are asked (`StyleSet::misses`, `complete`). -/
def completed (follows : Nat → Bool) (find : Nat → Nat) (known : Nat → Option Nat) (at_ : Nat) : Option Nat :=
  if follows at_ = true ∧ known at_ = none then some (find at_) else known at_

/-- Every setter that gives a value has one then. -/
theorem who_gives_a_value_has_one (follows : Nat → Bool) (find : Nat → Nat) (known : Nat → Option Nat) (a : Nat) (gives : follows a = true) :
    completed follows find known a ≠ none := by
  unfold completed
  by_cases c : known a = none
  · rw [ite_eq_left ⟨gives, c⟩]; exact Option.some_ne_none _
  · rw [ite_eq_right (fun h => c h.2)]; exact c

/-- A setter that a stronger rule covers is not asked: what the set knows of it does not depend on what a look would find. -/
theorem who_is_covered_is_not_asked (follows : Nat → Bool) (find other : Nat → Nat) (known : Nat → Option Nat) (a : Nat) (covered : follows a = false) :
    completed follows find known a = completed follows other known a := by
  have no : ¬(follows a = true ∧ known a = none) := fun h => by rw [covered] at h; exact Bool.noConfusion h.1
  unfold completed
  rw [ite_eq_right no, ite_eq_right no]

end FerroLean.Src.FerroUIBase.FoundResources
