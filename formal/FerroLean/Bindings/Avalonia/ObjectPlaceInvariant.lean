import FerroLean.Bindings.Avalonia.ObjectPlaces

/-!
  # FerroLean.Bindings.Avalonia.ObjectPlaceInvariant

  With the serial every history is safe, whenever a weak handle is freed: a copy finds its object or nothing, the list
  empties the places of its own forms only, and an object without a copy is let go. The laws hold for every rule;
  what the rule decides is whether .NET is asked for the `Target` of a handle that is not given out.
-/

namespace FerroLean.Bindings.Avalonia.ObjectPlaceInvariant
open FerroLean.Bindings.Avalonia.ObjectPlaces

structure Sound (s : State) : Prop where
  serials : ∀ t, t ∈ s.copies ∨ t ∈ s.freed → t.serial ≤ s.serial ∧ t.life < s.lives
  keptSerials : ∀ l p k, s.kept l p = some k → k.1 ≤ s.serial
  keptLives : ∀ l p k, s.kept l p = some k → l < s.lives
  lives : ∀ h l, s.target h = some l → l < s.lives
  oneHandle : ∀ h h' l, s.target h = some l → s.target h' = some l → h = h'
  ownHandle : ∀ t h, t ∈ s.copies ∨ t ∈ s.freed → s.target h = some t.life → h = t.handle
  /-- The place of a form has its object as long as the form is not used up. -/
  there : ∀ t, t ∈ s.copies ∨ t ∈ s.freed → s.target t.handle = some t.life →
    s.kept t.life t.place = some (t.serial, t.object)
  /-- A serial names one place and one object. -/
  named : ∀ t l p o, t ∈ s.copies ∨ t ∈ s.freed → s.kept l p = some (t.serial, o) → l = t.life ∧ p = t.place ∧ o = t.object
  /-- What is kept for a holder that can be found has a form. -/
  needed : ∀ h l p k, s.target h = some l → s.kept l p = some k →
    ∃ t, (t ∈ s.copies ∨ t ∈ s.freed) ∧ t.life = l ∧ t.place = p ∧ t.serial = k.1
  oneToken : ∀ t u, (t ∈ s.copies ∨ t ∈ s.freed) → (u ∈ s.copies ∨ u ∈ s.freed) → t.serial = u.serial → t = u
  freedOnce : s.freed.Nodup
  apart : ∀ t, t ∈ s.freed → t ∉ s.copies

theorem start_is_sound : Sound start := by
  constructor <;> simp [start]

variable {s : State}

/-- A step that moves forms but uses none up. -/
theorem same_forms_are_sound (h : Sound s) (copies freed : List Token)
    (same : ∀ t, (t ∈ copies ∨ t ∈ freed) ↔ (t ∈ s.copies ∨ t ∈ s.freed)) (once : freed.Nodup)
    (apart : ∀ t, t ∈ freed → t ∉ copies) : Sound { s with copies := copies, freed := freed } where
  serials t ht := h.serials t ((same t).mp ht)
  keptSerials := h.keptSerials
  keptLives := h.keptLives
  lives := h.lives
  oneHandle := h.oneHandle
  ownHandle t x ht hx := h.ownHandle t x ((same t).mp ht) hx
  there t ht hx := h.there t ((same t).mp ht) hx
  named t l p o ht hk := h.named t l p o ((same t).mp ht) hk
  needed x l p k hx hk := by
    obtain ⟨t, ht, rest⟩ := h.needed x l p k hx hk
    exact ⟨t, (same t).mpr ht, rest⟩
  oneToken t u ht hu := h.oneToken t u ((same t).mp ht) ((same u).mp hu)
  freedOnce := once
  apart := apart

/-- A step after which handles stand for fewer holders. -/
theorem fewer_targets_are_sound (h : Sound s) (used ours : Nat → Bool) (target : Nat → Option Nat)
    (fewer : ∀ x l, target x = some l → s.target x = some l) : Sound { s with used := used, ours := ours, target := target } where
  serials := h.serials
  keptSerials := h.keptSerials
  keptLives := h.keptLives
  lives x l hx := h.lives x l (fewer x l hx)
  oneHandle x y l hx hy := h.oneHandle x y l (fewer x l hx) (fewer y l hy)
  ownHandle t x ht hx := h.ownHandle t x ht (fewer x _ hx)
  there t ht hx := h.there t ht (fewer _ _ hx)
  named := h.named
  needed x l p k hx hk := h.needed x l p k (fewer x l hx) hk
  oneToken := h.oneToken
  freedOnce := h.freedOnce
  apart := h.apart

theorem make_is_sound (h : Sound s) (rule : Rule) (handle : Nat) : Sound (step rule s (.make handle)) := by
  simp only [step]
  split
  · exact h
  · have turn : ∀ x l, (if x = handle then some s.lives else s.target x) = some l →
        (x = handle ∧ l = s.lives) ∨ (x ≠ handle ∧ s.target x = some l) := by
      intro x l hx
      split at hx
      · rename_i he; exact .inl ⟨he, (Option.some.inj hx).symm⟩
      · rename_i he; exact .inr ⟨he, hx⟩
    constructor
    · intro t ht; have := h.serials t ht; exact ⟨this.1, Nat.lt_succ_of_lt this.2⟩
    · exact h.keptSerials
    · intro l p k hk; exact Nat.lt_succ_of_lt (h.keptLives l p k hk)
    · intro x l hx
      rcases turn x l hx with ⟨_, e⟩ | ⟨_, e⟩
      · subst e; exact Nat.lt_succ_self _
      · exact Nat.lt_succ_of_lt (h.lives x l e)
    · intro x y l hx hy
      rcases turn x l hx with ⟨a, e⟩ | ⟨a, e⟩ <;> rcases turn y l hy with ⟨b, f⟩ | ⟨b, f⟩
      · rw [a, b]
      · have := h.lives y l f; omega
      · have := h.lives x l e; omega
      · exact h.oneHandle x y l e f
    · intro t x ht hx
      have := (h.serials t ht).2
      rcases turn x _ hx with ⟨_, e⟩ | ⟨_, e⟩
      · omega
      · exact h.ownHandle t x ht e
    · intro t ht hx
      have := (h.serials t ht).2
      rcases turn _ _ hx with ⟨_, e⟩ | ⟨_, e⟩
      · omega
      · exact h.there t ht e
    · exact h.named
    · intro x l p k hx hk
      have := h.keptLives l p k hk
      rcases turn x l hx with ⟨_, e⟩ | ⟨_, e⟩
      · omega
      · exact h.needed x l p k e hk
    · exact h.oneToken
    · exact h.freedOnce
    · exact h.apart

theorem keep_is_sound (h : Sound s) (rule : Rule) (handle place object : Nat) :
    Sound (step rule s (.keep handle place object)) := by
  simp only [step]
  split
  · exact h
  · rename_i life found
    split
    · exact h
    · rename_i empty_
      have none_there : s.kept life place = none := by simpa using empty_
      have alive := h.lives handle life found
      have turn : ∀ l p k, (if l = life ∧ p = place then some (s.serial + 1, object) else s.kept l p) = some k →
          (l = life ∧ p = place ∧ k = (s.serial + 1, object)) ∨ (¬(l = life ∧ p = place) ∧ s.kept l p = some k) := by
        intro l p k hk
        split at hk
        · rename_i he; exact .inl ⟨he.1, he.2, (Option.some.inj hk).symm⟩
        · rename_i he; exact .inr ⟨he, hk⟩
      have old : ∀ t : Token, t ∈ (⟨handle, place, s.serial + 1, life, object⟩ :: s.copies) ∨ t ∈ s.freed →
          t = ⟨handle, place, s.serial + 1, life, object⟩ ∨ (t ∈ s.copies ∨ t ∈ s.freed) := by
        intro t ht
        rcases ht with ht | ht
        · rcases List.mem_cons.mp ht with e | e
          · exact .inl e
          · exact .inr (.inl e)
        · exact .inr (.inr ht)
      constructor
      · intro t ht
        rcases old t ht with e | e
        · subst e; exact ⟨Nat.le_refl _, alive⟩
        · have := h.serials t e; exact ⟨Nat.le_succ_of_le this.1, this.2⟩
      · intro l p k hk
        rcases turn l p k hk with ⟨_, _, e⟩ | ⟨_, e⟩
        · subst e; exact Nat.le_refl _
        · exact Nat.le_succ_of_le (h.keptSerials l p k e)
      · intro l p k hk
        rcases turn l p k hk with ⟨e, _, _⟩ | ⟨_, e⟩
        · subst e; exact alive
        · exact h.keptLives l p k e
      · exact h.lives
      · exact h.oneHandle
      · intro t x ht hx
        rcases old t ht with e | e
        · subst e; exact h.oneHandle x handle life hx found
        · exact h.ownHandle t x e hx
      · intro t ht hx
        rcases old t ht with e | e
        · subst e; simp
        · have kept_ := h.there t e hx
          have other : ¬(t.life = life ∧ t.place = place) := by
            rintro ⟨a, b⟩; rw [a, b, none_there] at kept_; cases kept_
          simp only [ite_eq_right other]; exact kept_
      · intro t l p o ht hk
        rcases old t ht with e | e
        · subst e
          rcases turn l p _ hk with ⟨a, b, c⟩ | ⟨_, f⟩
          · exact ⟨a, b, congrArg Prod.snd c⟩
          · have := h.keptSerials l p _ f; simp only at this; omega
        · rcases turn l p _ hk with ⟨_, _, c⟩ | ⟨_, f⟩
          · have := (h.serials t e).1; have := congrArg Prod.fst c; simp only at this; omega
          · exact h.named t l p o e f
      · intro x l p k hx hk
        rcases turn l p k hk with ⟨a, b, c⟩ | ⟨_, f⟩
        · exact ⟨_, .inl (List.mem_cons_self ..), a.symm, b.symm, by rw [c]⟩
        · obtain ⟨t, ht, rest⟩ := h.needed x l p k hx f
          exact ⟨t, ht.imp (List.mem_cons_of_mem _) id, rest⟩
      · intro t u ht hu same
        rcases old t ht with e | e <;> rcases old u hu with f | f
        · rw [e, f]
        · have := (h.serials u f).1; subst e; simp only at same; omega
        · have := (h.serials t e).1; subst f; simp only at same; omega
        · exact h.oneToken t u e f same
      · exact h.freedOnce
      · intro t ht hc
        rcases List.mem_cons.mp hc with e | e
        · have := (h.serials t (.inr ht)).1; rw [e] at this; simp only at this; omega
        · exact h.apart t ht e

end FerroLean.Bindings.Avalonia.ObjectPlaceInvariant
