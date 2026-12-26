/-!
  # FerroLean.Src.FerroUIBase.LanguageBinding

  When a binding of another language may write a value itself (`src/FerroUI.Base/language_binding.rs`): `effects_on`
  answers with what a change makes invalid, and with nothing when anybody does more than that; `watched_by` has a bit
  for what the object itself hears.
-/

namespace FerroLean.Src.FerroUIBase.LanguageBinding

/-- Measure, arrange, render. -/
abbrev Effects := BitVec 3

/-- A handler of a property: the class it is for, all classes without one, and what it makes invalid, when that is known
    to be all it does. -/
structure Handler where
  target : Option Nat
  effect : Option Effects

/-- Whether a handler runs for an object whose class derives from `classes`, itself among them. -/
def runs (classes : List Nat) (h : Handler) : Bool := match h.target with
  | none => true
  | some t => classes.contains t

/-- `FerroPropertyChanged::effects_on`. -/
def effectsOf (classes : List Nat) : List Handler → Option Effects
  | [] => some 0
  | h :: rest =>
    if runs classes h then
      match h.effect, effectsOf classes rest with
      | some e, some others => some (e ||| others)
      | _, _ => none
    else effectsOf classes rest

/-- The whole question: no coercion and no inheritance (`plain`), and no class of the object that reacts itself, but for
    those the binding answers for. -/
def effectsOn (plain : Bool) (classes : List Nat) (reacts isOwn : Nat → Bool) (handlers : List Handler) : Option Effects :=
  if plain && classes.all (fun c => isOwn c || !reacts c) then effectsOf classes handlers else none

private theorem or_contains_left (a b : Effects) : a &&& (a ||| b) = a := by
  apply BitVec.eq_of_getLsbD_eq; intro i _; simp only [BitVec.getLsbD_and, BitVec.getLsbD_or]; cases a.getLsbD i <;> simp

private theorem or_contains_right (a b c : Effects) (h : c &&& b = c) : c &&& (a ||| b) = c := by
  apply BitVec.eq_of_getLsbD_eq
  intro i _
  have := congrArg (fun x => x.getLsbD i) h
  simp only [BitVec.getLsbD_and, BitVec.getLsbD_or] at *
  cases hc : c.getLsbD i
  · simp
  · rw [hc] at this
    simp only [Bool.true_and] at this
    simp [this]

/-- An answer speaks for every handler that runs: each one only makes something invalid, and the answer has it. -/
theorem an_answer_has_the_effect_of_every_handler (classes : List Nat) (handlers : List Handler) (e : Effects)
    (answer : effectsOf classes handlers = some e) (h : Handler) (here : h ∈ handlers) (does : runs classes h = true) :
    ∃ own, h.effect = some own ∧ own &&& e = own := by
  induction handlers generalizing e with
  | nil => cases here
  | cons first rest ih =>
    unfold effectsOf at answer
    rcases List.mem_cons.mp here with rfl | later
    · simp only [does, ite_true] at answer
      split at answer
      · rename_i own others known _
        simp only [Option.some.injEq] at answer
        exact ⟨own, known, by rw [← answer]; exact or_contains_left own others⟩
      · cases answer
    · split at answer
      · split at answer
        · rename_i own others _ tail
          simp only [Option.some.injEq] at answer
          obtain ⟨mine, known, inside⟩ := ih others tail later
          exact ⟨mine, known, by rw [← answer]; exact or_contains_right own others mine inside⟩
        · cases answer
      · exact ih e answer later

/-- One handler that may do anything else, and there is no answer: the binding has to call. -/
theorem an_unknown_handler_gives_no_answer (classes : List Nat) (handlers : List Handler) (h : Handler) (here : h ∈ handlers)
    (does : runs classes h = true) (unknown : h.effect = none) : effectsOf classes handlers = none := by
  cases answer : effectsOf classes handlers with
  | none => rfl
  | some e =>
    obtain ⟨own, known, _⟩ := an_answer_has_the_effect_of_every_handler classes handlers e answer h here does
    rw [unknown] at known
    cases known

/-- A class that reacts and is not one of the binding gives no answer either. -/
theorem a_class_that_reacts_gives_no_answer (plain : Bool) (classes : List Nat) (reacts isOwn : Nat → Bool) (handlers : List Handler)
    (c : Nat) (here : c ∈ classes) (does : reacts c = true) (foreign_ : isOwn c = false) :
    effectsOn plain classes reacts isOwn handlers = none := by
  unfold effectsOn
  rw [ite_eq_right]
  simp only [Bool.and_eq_true, List.all_eq_true, not_and]
  intro _ all
  have := all c here
  simp [does, foreign_] at this

/-- What a class states of its handler for a property: that it does nothing with a change, that it reacts, or a question that says so for an object. -/
inductive Reaction where
  | never
  | always
  | asks (question : Nat)

/-- `find_settled`: what an object is asked, nothing where no class states a question; no answer where a class reacts, or two have a question. -/
def questionOf : List Reaction → Option (Option Nat)
  | [] => some none
  | .never :: rest => questionOf rest
  | .always :: _ => none
  | .asks q :: rest => match questionOf rest with
    | some none => some (some q)
    | _ => none

/-- Whether a class does something with a change of an object that gives these answers. -/
def reactsWith (answers : Nat → Bool) : Reaction → Bool
  | .never => false
  | .always => true
  | .asks q => answers q

/-- What the object answers is what its classes would do: one question speaks for all of them. -/
theorem the_question_speaks_for_every_class (classes : List Reaction) (answers : Nat → Bool) (q : Option Nat)
    (known : questionOf classes = some q) : classes.any (reactsWith answers) = q.any answers := by
  induction classes generalizing q with
  | nil =>
    simp only [questionOf, Option.some.injEq] at known
    subst known
    rfl
  | cons first rest ih =>
    cases first with
    | never =>
      simp only [questionOf] at known
      simp only [List.any_cons, reactsWith, Bool.false_or]
      exact ih q known
    | always => simp [questionOf] at known
    | asks n =>
      simp only [questionOf] at known
      split at known
      · rename_i nobody
        simp only [Option.some.injEq] at known
        subst known
        have below := ih none nobody
        simp [reactsWith, below]
      · cases known

/-- `Marks::low` of `listened_properties`: the bits of the properties somebody was added for, all of them for a listener of every one. -/
def listened : List (Option Nat) → BitVec 64
  | [] => 0#64
  | none :: rest => BitVec.allOnes 64 ||| listened rest
  | some id :: rest => 1#64 <<< (id % 64) ||| listened rest

/-- Whoever listens has the bit of the property: a change of it is never kept from a listener. -/
theorem a_listener_has_its_bit (listeners : List (Option Nat)) (id : Nat) (here : none ∈ listeners ∨ some id ∈ listeners) :
    (listened listeners).getLsbD (id % 64) = true := by
  have small : id % 64 < 64 := Nat.mod_lt _ (by decide)
  induction listeners with
  | nil => simp at here
  | cons first rest ih =>
    cases first with
    | none => simp only [listened, BitVec.getLsbD_or, BitVec.getLsbD_allOnes, small, decide_true, Bool.true_or]
    | some other =>
      simp only [listened, BitVec.getLsbD_or, Bool.or_eq_true]
      rcases here with all | one
      · exact Or.inr (ih (Or.inl (by simpa using all)))
      · rcases List.mem_cons.mp one with same | later
        · left
          simp only [Option.some.injEq] at same
          subst same
          simp [small]
        · exact Or.inr (ih (Or.inr later))

/-- `Marks::have`: the mark of the lower part of the number is set, and the one of the upper part; a listener of every property has all. -/
def marked (listeners : List (Option Nat)) (p : Nat) : Prop :=
  (none ∈ listeners ∨ ∃ q, some q ∈ listeners ∧ q % 64 = p % 64) ∧
  (none ∈ listeners ∨ ∃ q, some q ∈ listeners ∧ q / 64 % 32 = p / 64 % 32)

/-- What somebody hears is never written without a call. -/
theorem what_is_heard_is_marked (listeners : List (Option Nat)) (p : Nat) (here : none ∈ listeners ∨ some p ∈ listeners) :
    marked listeners p := by
  rcases here with all | one
  · exact ⟨.inl all, .inl all⟩
  · exact ⟨.inr ⟨p, one, rfl⟩, .inr ⟨p, one, rfl⟩⟩

/-- The listener of one property makes no other one heard. -/
theorem one_listener_marks_one (p q : Nat) (hp : p < 2048) (hq : q < 2048) : marked [some q] p ↔ p = q := by
  simp only [marked, List.mem_singleton, reduceCtorEq, false_or, Option.some.injEq, exists_eq_left]
  omega

/-- With the lower part alone it did: 64 numbers further is another property with the same mark. -/
theorem the_lower_part_is_shared (q : Nat) : (q + 64) % 64 = q % 64 ∧ q + 64 ≠ q := by omega

/-- Two listeners may mark a third property, which nobody hears: `is_watched` looks at the listeners where that costs a call. -/
theorem two_listeners_may_mark_a_third (p : Nat) :
    marked [some (p + 64), some (p / 64 * 64 + (p + 1) % 64)] p ∧ p ≠ p + 64 ∧ p ≠ p / 64 * 64 + (p + 1) % 64 := by
  refine ⟨⟨.inr ⟨p + 64, by simp, by omega⟩, .inr ⟨p / 64 * 64 + (p + 1) % 64, by simp, by omega⟩⟩, by omega, by omega⟩

end FerroLean.Src.FerroUIBase.LanguageBinding
