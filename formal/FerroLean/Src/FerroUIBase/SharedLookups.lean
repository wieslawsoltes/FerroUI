/-!
  # FerroLean.Src.FerroUIBase.SharedLookups

  What an element answered for a key of a resource (`src/FerroUI.Base/controls/shared_lookups.rs`): the elements below it
  that follow the same resource find it once. An answer is kept until a resource changes (`changed` takes all of them), and an
  answer during whose lookup something changed or a resource was made anew (`is_made_anew`) is not kept at all.

  The model: `world` is what a lookup through the dictionaries finds now, `answers` what is kept. The laws say that what is kept
  is always what a lookup would find, so a shared answer never differs from the reference that looks every time.
-/

namespace FerroLean.Src.FerroUIBase.SharedLookups

/-- What a lookup finds now, for each key, and the answers that are kept. -/
structure State where
  world : Nat → Nat
  answers : List (Nat × Nat)

/-- A resource changes (the world is another one, all answers go), or a key is asked for; `madeAnew` says that something changed
    during the lookup, or that the resource is made for each question. -/
inductive Step where
  | change (world : Nat → Nat)
  | find (key : Nat) (madeAnew : Bool)

/-- What `find` answers: the kept answer, or what a lookup finds. -/
def answer (s : State) (key : Nat) : Nat :=
  match s.answers.lookup key with
  | some v => v
  | none => s.world key

def step (s : State) : Step → State
  | .change w => { world := w, answers := [] }
  | .find k madeAnew =>
    match s.answers.lookup k with
    | some _ => s
    | none => if madeAnew then s else { s with answers := (k, s.world k) :: s.answers }

def run (s : State) : List Step → State
  | [] => s
  | e :: es => run (step s e) es

/-- Every kept answer is what a lookup finds. -/
def Sound (s : State) : Prop := ∀ k v, (k, v) ∈ s.answers → v = s.world k

theorem mem_of_lookup : ∀ (l : List (Nat × Nat)) (k v : Nat), l.lookup k = some v → (k, v) ∈ l
  | [], k, v, h => by simp [List.lookup] at h
  | (a, b) :: t, k, v, h => by
    by_cases hk : k = a
    · subst hk
      simp [List.lookup] at h
      subst h
      simp
    · have hne : (k == a) = false := by simpa using hk
      simp [List.lookup, hne] at h
      exact List.mem_cons_of_mem _ (mem_of_lookup t k v h)

/-- Nothing is kept at the start. -/
theorem an_empty_store_is_sound (w : Nat → Nat) : Sound ⟨w, []⟩ := by
  intro k v hm
  simp at hm

/-- A kept answer is what a lookup finds. -/
theorem a_kept_answer_is_what_a_lookup_finds (s : State) (h : Sound s) (k : Nat) : answer s k = s.world k := by
  unfold answer
  cases hl : s.answers.lookup k with
  | none => rfl
  | some v => exact h k v (mem_of_lookup _ _ _ hl)

/-- A change takes every answer, and an answer is kept only from a lookup that nothing disturbed. -/
theorem a_step_keeps_the_answers_sound (s : State) (h : Sound s) : ∀ e, Sound (step s e)
  | .change w => by
    intro k v hm
    simp [step] at hm
  | .find k madeAnew => by
    cases hl : s.answers.lookup k with
    | some v => simpa [step, hl] using h
    | none =>
      cases madeAnew with
      | true => simpa [step, hl] using h
      | false =>
        intro k' v' hm
        simp [step, hl] at hm
        rcases hm with ⟨rfl, rfl⟩ | hm
        · simp [step, hl]
        · simpa [step, hl] using h k' v' hm

/-- Whatever steps come, the kept answers stay what a lookup finds. -/
theorem kept_answers_hold_until_a_change (s : State) (h : Sound s) : ∀ steps, Sound (run s steps)
  | [] => h
  | e :: es => kept_answers_hold_until_a_change _ (a_step_keeps_the_answers_sound s h e) es

/-- A shared answer is never another than the one of the reference, which looks through the dictionaries each time. -/
theorem every_shared_answer_is_a_fresh_lookup (w : Nat → Nat) (steps : List Step) (k : Nat) :
    answer (run ⟨w, []⟩ steps) k = (run ⟨w, []⟩ steps).world k :=
  a_kept_answer_is_what_a_lookup_finds _ (kept_answers_hold_until_a_change _ (an_empty_store_is_sound w) steps) k

end FerroLean.Src.FerroUIBase.SharedLookups
