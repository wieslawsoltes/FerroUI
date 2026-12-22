/-!
  # FerroLean.Bindings.Avalonia.ListsFollowed

  The transitions of an object are a list of .NET, and FerroUI has one beside it (`ferro_avalonia_transitions_set`). It is given the list at
  every change and goes through it once: an entry it has is moved to its place, one it has not is made there, and what is left at the end goes.
  A transition that stays is the object it was, so that what it runs goes on.
-/

namespace FerroLean.Bindings.Avalonia.ListsFollowed

/-- A transition by its handle in .NET, and the object FerroUI has for it. -/
abbrev Entry := Nat × Nat

/-- The first entry of a handle, and the others in their order: what a move to the front leaves behind it. -/
def take (handle : Nat) : List Entry → Option (Entry × List Entry)
  | [] => none
  | one :: rest =>
    if one.1 = handle then some (one, rest)
    else match take handle rest with
      | some (found, others) => some (found, one :: others)
      | none => none

/-- The list from the place on where the loop is; `make` gives a new object. -/
def follow (make : Nat → Nat) : List Nat → List Entry → List Entry
  | [], _ => []
  | handle :: rest, known =>
    match take handle known with
    | some (one, others) => one :: follow make rest others
    | none => (handle, make handle) :: follow make rest known

theorem what_is_taken (handle : Nat) (known : List Entry) : ∀ (one : Entry) (others : List Entry),
    take handle known = some (one, others) → one.1 = handle ∧ ∀ e, e ∈ known ↔ e = one ∨ e ∈ others := by
  induction known with
  | nil => intro one others h; simp [take] at h
  | cons head rest ih =>
    intro one others h
    simp only [take] at h
    split at h
    · rename_i same
      simp only [Option.some.injEq, Prod.mk.injEq] at h
      obtain ⟨rfl, rfl⟩ := h
      exact ⟨same, fun e => List.mem_cons⟩
    · split at h
      · rename_i found left taken
        simp only [Option.some.injEq, Prod.mk.injEq] at h
        obtain ⟨rfl, rfl⟩ := h
        obtain ⟨has, all⟩ := ih _ _ taken
        refine ⟨has, fun e => ?_⟩
        rw [List.mem_cons, List.mem_cons, all e]
        constructor
        · intro h
          cases h with
          | inl h => exact .inr (.inl h)
          | inr h => cases h with
            | inl h => exact .inl h
            | inr h => exact .inr (.inr h)
        · intro h
          cases h with
          | inl h => exact .inr (.inl h)
          | inr h => cases h with
            | inl h => exact .inl h
            | inr h => exact .inr (.inr h)
      · exact absurd h (by simp)

theorem nothing_is_taken (handle : Nat) (known : List Entry) :
    take handle known = none → ∀ e ∈ known, e.1 ≠ handle := by
  induction known with
  | nil => intro _ e h; simp at h
  | cons head rest ih =>
    intro h e there
    simp only [take] at h
    split at h
    · exact absurd h (by simp)
    · rename_i other
      split at h
      · exact absurd h (by simp)
      · rename_i missing
        cases List.mem_cons.mp there with
        | inl same => rw [same]; exact other
        | inr there => exact ih missing e there

/-- The list has the transitions of .NET in their order, whatever was in it. -/
theorem the_list_is_the_one_given (make : Nat → Nat) (handles : List Nat) :
    ∀ known : List Entry, (follow make handles known).map (·.1) = handles := by
  induction handles with
  | nil => intro known; simp [follow]
  | cons handle rest ih =>
    intro known
    simp only [follow]
    split
    · rename_i one others taken
      rw [List.map_cons, ih, (what_is_taken handle known one others taken).1]
    · rw [List.map_cons, ih]

/-- A transition that stays is the object it was, where each is in the list once. -/
theorem one_that_stays_is_the_same (make : Nat → Nat) (handles : List Nat) :
    ∀ known : List Entry, (∀ a ∈ known, ∀ b ∈ known, a.1 = b.1 → a = b) →
      ∀ e ∈ known, e.1 ∈ handles → e ∈ follow make handles known := by
  induction handles with
  | nil => intro known _ e _ h; simp at h
  | cons handle rest ih =>
    intro known once e there wanted
    simp only [follow]
    split
    · rename_i one others taken
      obtain ⟨has, all⟩ := what_is_taken handle known one others taken
      by_cases same : e = one
      · rw [same]; exact List.mem_cons.mpr (.inl rfl)
      · have left : e ∈ others := ((all e).mp there).resolve_left same
        have other : e.1 ≠ handle := fun handle => same (once e there one ((all one).mpr (.inl rfl)) (handle.trans has.symm))
        have further : e.1 ∈ rest := (List.mem_cons.mp wanted).resolve_left other
        exact List.mem_cons.mpr (.inr (ih others
          (fun a ha b hb => once a ((all a).mpr (.inr ha)) b ((all b).mpr (.inr hb))) e left further))
    · rename_i missing
      have other : e.1 ≠ handle := nothing_is_taken handle known missing e there
      have further : e.1 ∈ rest := (List.mem_cons.mp wanted).resolve_left other
      exact List.mem_cons.mpr (.inr (ih known once e there further))

/-- A list that is emptied and filled again has the same transitions, and none of the objects that ran. -/
theorem filled_again_loses_what_runs :
    follow (100 + ·) [2, 1] [(1, 10), (2, 20)] = [(2, 20), (1, 10)] ∧ follow (100 + ·) [2, 1] [] = [(2, 102), (1, 101)] := by
  decide

end FerroLean.Bindings.Avalonia.ListsFollowed
