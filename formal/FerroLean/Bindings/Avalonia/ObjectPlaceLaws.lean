import FerroLean.Bindings.Avalonia.ObjectPlaceInvariant

/-!
  # FerroLean.Bindings.Avalonia.ObjectPlaceLaws

  What follows for `managed_object.rs` and `FerroHeld.cs`, for every history and every rule: a copy finds its object or
  nothing, the list empties the places of its own forms only, and an object whose last copy went is let go when the list
  is taken. The rule for freeing a weak handle decides one thing: whether .NET is asked for the `Target` of a handle
  that is not given out.
-/

namespace FerroLean.Bindings.Avalonia.ObjectPlaceLaws
open FerroLean.Bindings.Avalonia.ObjectPlaces FerroLean.Bindings.Avalonia.ObjectPlaceInvariant

variable {s : State}

theorem drop_is_sound (h : Sound s) (rule : Rule) (t : Token) : Sound (step rule s (.drop t)) := by
  simp only [step]
  split
  · rename_i here
    have not_freed : t ∉ s.freed := fun f => h.apart t f here
    by_cases left : t ∈ s.copies.erase t
    · simp only [left, ite_true]
      refine same_forms_are_sound h _ _ ?_ h.freedOnce (fun u hu hc => h.apart u hu (List.mem_of_mem_erase hc))
      intro u
      constructor
      · rintro (a | a)
        · exact .inl (List.mem_of_mem_erase a)
        · exact .inr a
      · rintro (a | a)
        · by_cases e : u = t
          · subst e; exact .inl left
          · exact .inl ((List.mem_erase_of_ne e).mpr a)
        · exact .inr a
    · simp only [left, ite_false]
      refine same_forms_are_sound h _ _ ?_ ?_ ?_
      · intro u
        constructor
        · rintro (a | a)
          · exact .inl (List.mem_of_mem_erase a)
          · rcases List.mem_append.mp a with b | b
            · exact .inr b
            · rw [List.mem_singleton.mp b]; exact .inl here
        · rintro (a | a)
          · by_cases e : u = t
            · exact .inr (List.mem_append.mpr (.inr (List.mem_singleton.mpr e)))
            · exact .inl ((List.mem_erase_of_ne e).mpr a)
          · exact .inr (List.mem_append.mpr (.inl a))
      · refine List.nodup_append.mpr ⟨h.freedOnce, (by simp), ?_⟩
        intro a ha b hb e
        rw [List.mem_singleton.mp hb] at e
        exact not_freed (e ▸ ha)
      · intro u hu hc
        rcases List.mem_append.mp hu with a | a
        · exact h.apart u a (List.mem_of_mem_erase hc)
        · rw [List.mem_singleton.mp a] at hc; exact left hc
  · exact h

theorem copy_is_sound (h : Sound s) (rule : Rule) (t : Token) : Sound (step rule s (.copy t)) := by
  simp only [step]
  split
  · rename_i here
    refine same_forms_are_sound h _ _ ?_ h.freedOnce ?_
    · intro u
      constructor
      · rintro (a | a)
        · rcases List.mem_cons.mp a with b | b
          · rw [b]; exact .inl here
          · exact .inl b
        · exact .inr a
      · exact fun a => a.imp (List.mem_cons_of_mem _) id
    · intro u hu hc
      rcases List.mem_cons.mp hc with b | b
      · exact h.apart u hu (b ▸ here)
      · exact h.apart u hu b
  · exact h

/-- What emptying the place of a form does: nothing, or the place of that very form is empty. -/
theorem empty_cases (h : Sound s) (t : Token) (here : t ∈ s.copies ∨ t ∈ s.freed) :
    empty s t = { s with kept := (empty s t).kept } ∧
    (∀ l p k, (empty s t).kept l p = some k ↔
      s.kept l p = some k ∧ ¬(s.target t.handle = some t.life ∧ l = t.life ∧ p = t.place)) := by
  unfold empty
  split
  · rename_i gone
    exact ⟨rfl, fun l p k => ⟨fun a => ⟨a, by simp [gone]⟩, fun a => a.1⟩⟩
  · rename_i life found
    split
    · rename_i known object there_
      split
      · rename_i same
        subst same
        have own := h.named t life t.place object here there_
        refine ⟨rfl, fun l p k => ?_⟩
        rw [found, ← own.1]
        by_cases e : l = life ∧ p = t.place <;> simp [e]
      · rename_i other
        refine ⟨rfl, fun l p k => ⟨fun a => ⟨a, ?_⟩, fun a => a.1⟩⟩
        rintro ⟨e, -, -⟩
        rw [found] at e
        have := h.there t here (by rw [found, e])
        rw [← Option.some.inj e, there_] at this
        exact other (congrArg Prod.fst (Option.some.inj this))
    · rename_i nothing
      refine ⟨rfl, fun l p k => ⟨fun a => ⟨a, ?_⟩, fun a => a.1⟩⟩
      rintro ⟨e, -, -⟩
      rw [found] at e
      have := h.there t here (by rw [found, e])
      rw [← Option.some.inj e, nothing] at this
      cases this

theorem take_is_sound (h : Sound s) (rule : Rule) : Sound (step rule s .takeOne) := by
  simp only [step]
  split
  · exact h
  · rename_i t rest list
    have here : t ∈ s.copies ∨ t ∈ s.freed := .inr (by rw [list]; exact List.mem_cons_self ..)
    obtain ⟨shape, places⟩ := empty_cases h t here
    have once : t ∉ rest ∧ rest.Nodup := List.nodup_cons.mp (list ▸ h.freedOnce)
    have still : ∀ u, (u ∈ s.copies ∨ u ∈ rest) → (u ∈ s.copies ∨ u ∈ s.freed) :=
      fun u hu => hu.imp id (fun a => list ▸ List.mem_cons_of_mem _ a)
    have differs : ∀ u, (u ∈ s.copies ∨ u ∈ rest) → u ≠ t := by
      rintro u (a | a) e
      · exact h.apart t (by rw [list]; exact List.mem_cons_self ..) (e ▸ a)
      · exact once.1 (e ▸ a)
    rw [shape]
    constructor
    · intro u hu; exact h.serials u (still u hu)
    · intro l p k hk; exact h.keptSerials l p k ((places l p k).mp hk).1
    · intro l p k hk; exact h.keptLives l p k ((places l p k).mp hk).1
    · exact h.lives
    · exact h.oneHandle
    · intro u x hu hx; exact h.ownHandle u x (still u hu) hx
    · intro u hu hx
      have kept_ := h.there u (still u hu) hx
      refine (places _ _ _).mpr ⟨kept_, ?_⟩
      rintro ⟨known, a, b⟩
      have mine := h.there t here known
      rw [← a, ← b, kept_] at mine
      exact differs u hu (h.oneToken u t (still u hu) here (congrArg Prod.fst (Option.some.inj mine)))
    · intro u l p o hu hk; exact h.named u l p o (still u hu) ((places _ _ _).mp hk).1
    · intro x l p k hx hk
      obtain ⟨old, other⟩ := (places l p k).mp hk
      obtain ⟨u, hu, a, b, c⟩ := h.needed x l p k hx old
      have ne : u ≠ t := by
        intro e
        subst e
        refine other ⟨?_, a.symm, b.symm⟩
        rw [← h.ownHandle u x hu (by rw [a]; exact hx), a]; exact hx
      refine ⟨u, ?_, a, b, c⟩
      rcases hu with d | d
      · exact .inl d
      · rw [list] at d; exact .inr ((List.mem_cons.mp d).resolve_left ne)
    · intro u v hu hv; exact h.oneToken u v (still u hu) (still v hv)
    · exact once.2
    · intro u hu; exact h.apart u (list ▸ List.mem_cons_of_mem _ hu)

theorem step_is_sound (h : Sound s) (rule : Rule) (op : Op) : Sound (step rule s op) := by
  have fewer : ∀ handle x l, (if x = handle then none else s.target x) = some l → s.target x = some l := by
    intro handle x l hx
    split at hx
    · cases hx
    · exact hx
  cases op with
  | make handle => exact make_is_sound h rule handle
  | keep handle place object => exact keep_is_sound h rule handle place object
  | copy t => exact copy_is_sound h rule t
  | drop t => exact drop_is_sound h rule t
  | takeOne => exact take_is_sound h rule
  | collect handle => exact fewer_targets_are_sound h _ _ (fewer handle)
  | freeHandle handle =>
    simp only [step]
    split
    · exact fewer_targets_are_sound h _ _ (fewer handle)
    · exact h

/-- Every history, with every rule for freeing handles. -/
theorem every_history_is_sound (rule : Rule) (ops : List Op) : Sound (run rule ops) := by
  suffices ∀ s, Sound s → Sound (ops.foldl (step rule) s) from this _ start_is_sound
  induction ops with
  | nil => exact fun _ h => h
  | cons op rest ih => exact fun _ h => ih _ (step_is_sound h rule op)

end FerroLean.Bindings.Avalonia.ObjectPlaceLaws
