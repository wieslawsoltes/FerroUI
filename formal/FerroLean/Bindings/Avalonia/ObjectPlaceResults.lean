import FerroLean.Bindings.Avalonia.ObjectPlaceLaws

/-!
  # FerroLean.Bindings.Avalonia.ObjectPlaceResults

  The laws of object places as the code may use them (`managed_object.rs`, `FerroHeld.cs`), and the rule for weak
  handles that makes each question to the collector a defined one.
-/

namespace FerroLean.Bindings.Avalonia.ObjectPlaceResults
open FerroLean.Bindings.Avalonia.ObjectPlaces FerroLean.Bindings.Avalonia.ObjectPlaceInvariant
open FerroLean.Bindings.Avalonia.ObjectPlaceLaws

variable (rule : Rule) (ops : List Op)

/-- As long as a copy is left and its holder is there, .NET finds the object: nothing has to be kept apart for a value
    below an animation, a coerced one, or the old one of an event. -/
theorem a_copy_finds_its_object (t : Token) (here : t ∈ (run rule ops).copies)
    (holder : (run rule ops).target t.handle = some t.life) :
    read (run rule ops) t.handle t.place t.serial = some t.object := by
  simp [ObjectPlaces.read, holder, (every_history_is_sound rule ops).there t (.inl here) holder]

/-- A form that is not used up never gives another object, whoever has its weak handle now. -/
theorem a_form_never_finds_another_object (t : Token) (here : t ∈ (run rule ops).copies ∨ t ∈ (run rule ops).freed) :
    read (run rule ops) t.handle t.place t.serial = none ∨
    read (run rule ops) t.handle t.place t.serial = some t.object := by
  unfold ObjectPlaces.read
  split
  · exact .inl rfl
  · rename_i life _
    split
    · rename_i known object found
      split
      · rename_i same
        subst same
        rw [((every_history_is_sound rule ops).named t life t.place object here found).2.2]
        exact .inr rfl
      · exact .inl rfl
    · exact .inl rfl

/-- A place whose form waits in the list is not given out: `Keep` refuses it until the list is taken. -/
theorem a_freed_place_is_not_given_out (t : Token) (waits : t ∈ (run rule ops).freed)
    (holder : (run rule ops).target t.handle = some t.life) (object : Nat) :
    step rule (run rule ops) (.keep t.handle t.place object) = run rule ops := by
  simp [step, holder, (every_history_is_sound rule ops).there t (.inr waits) holder]

/-- When the list is empty, what a holder keeps is what FerroUI has copies of: nothing stays for ever. -/
theorem nothing_is_kept_without_a_copy (taken : (run rule ops).freed = []) (handle life place : Nat) (k : Nat × Nat)
    (holder : (run rule ops).target handle = some life) (kept : (run rule ops).kept life place = some k) :
    ∃ t, t ∈ (run rule ops).copies ∧ t.life = life ∧ t.place = place ∧ t.serial = k.1 := by
  obtain ⟨t, here, rest⟩ := (every_history_is_sound rule ops).needed handle life place k holder kept
  rcases here with a | a
  · exact ⟨t, a, rest⟩
  · rw [taken] at a; cases a

/-- A form comes into the list once. -/
theorem a_form_is_freed_once : (run rule ops).freed.Nodup := (every_history_is_sound rule ops).freedOnce

/-- `target` says nothing of a handle that is not given out, and every form names one that is. -/
def Defined (s : State) : Prop :=
  (∀ h l, s.target h = some l → s.used h = true) ∧ ∀ t, t ∈ s.copies ∨ t ∈ s.freed → s.used t.handle = true

theorem defined_step (s : State) (h : Defined s) (op : Op) : Defined (step afterLastForm s op) := by
  cases op with
  | make handle =>
    simp only [step]; split
    · exact h
    · refine ⟨fun x l hx => ?_, fun t ht => ?_⟩
      · simp only at hx ⊢; split
        · rfl
        · rename_i e; simp only [e, ite_false] at hx; exact h.1 x l hx
      · simp only; split
        · rfl
        · exact h.2 t ht
  | keep handle place object =>
    simp only [step]; split
    · exact h
    · rename_i life found
      split
      · exact h
      · refine ⟨h.1, fun t ht => ?_⟩
        rcases ht with ht | ht
        · rcases List.mem_cons.mp ht with e | e
          · rw [e]; exact h.1 handle life found
          · exact h.2 t (.inl e)
        · exact h.2 t (.inr ht)
  | copy t =>
    simp only [step]; split
    · rename_i here
      refine ⟨h.1, fun u hu => ?_⟩
      rcases hu with hu | hu
      · rcases List.mem_cons.mp hu with e | e
        · rw [e]; exact h.2 t (.inl here)
        · exact h.2 u (.inl e)
      · exact h.2 u (.inr hu)
    · exact h
  | drop t =>
    simp only [step]; split
    · rename_i here
      refine ⟨h.1, fun u hu => ?_⟩
      rcases hu with hu | hu
      · exact h.2 u (.inl (List.mem_of_mem_erase hu))
      · simp only at hu; split at hu
        · exact h.2 u (.inr hu)
        · rcases List.mem_append.mp hu with e | e
          · exact h.2 u (.inr e)
          · rw [List.mem_singleton.mp e]; exact h.2 t (.inl here)
    · exact h
  | takeOne =>
    simp only [step]; split
    · exact h
    · rename_i t rest list
      have same : (empty s t).target = s.target ∧ (empty s t).used = s.used ∧ (empty s t).copies = s.copies := by
        unfold empty; repeat' split
        all_goals exact ⟨rfl, rfl, rfl⟩
      refine ⟨fun x l hx => ?_, fun u hu => ?_⟩
      · simp only [same] at hx ⊢; exact h.1 x l hx
      · simp only [same] at hu ⊢
        exact h.2 u (hu.imp id (fun a => list ▸ List.mem_cons_of_mem _ a))
  | collect handle =>
    refine ⟨fun x l hx => ?_, h.2⟩
    simp only [step] at hx ⊢; split at hx
    · cases hx
    · exact h.1 x l hx
  | freeHandle handle =>
    simp only [step]; split
    · rename_i free
      have other : ∀ t, t ∈ s.copies ∨ t ∈ s.freed → t.handle ≠ handle := by
        intro t ht
        have := List.all_eq_true.mp free t (List.mem_append.mpr ht)
        simpa using this
      refine ⟨fun x l hx => ?_, fun t ht => ?_⟩
      · simp only at hx ⊢; split at hx
        · cases hx
        · rename_i e; simp only [e, ite_false]; exact h.1 x l hx
      · simp only [other t ht, ite_false]; exact h.2 t ht
    · exact h

/-- The rule that needs no promise of .NET: a weak handle is freed when no form with it is left, in FerroUI or in the
    list. Then every handle that is asked for its `Target` is given out. FerroUI can count the forms of a holder. -/
theorem every_question_is_defined (ops : List Op) : asksFreedHandle (run afterLastForm ops) = false := by
  have all : Defined (run afterLastForm ops) := by
    suffices ∀ s, Defined s → Defined (ops.foldl (step afterLastForm) s) from
      this _ ⟨by simp [start], by simp [start]⟩
    induction ops with
    | nil => exact fun _ h => h
    | cons op rest ih => exact fun _ h => ih _ (defined_step _ h op)
  simp only [asksFreedHandle, List.any_eq_false]
  intro t ht
  simp [all.2 t (List.mem_append.mp ht)]

end FerroLean.Bindings.Avalonia.ObjectPlaceResults
