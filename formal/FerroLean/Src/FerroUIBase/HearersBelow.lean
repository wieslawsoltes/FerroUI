/-!
  # FerroLean.Src.FerroUIBase.HearersBelow

  Who is told that resources changed (`StyledElement::hear_resources`, `notify_resources_changed`). An element with
  somebody who hears it, at itself or below, has a mark; one without is not told and passes nothing on. A mark is set from
  the hearer up, and stops at the first element that has one already; an element with a mark that comes below another one
  sets it there, too. Marks stay where the last hearer goes.

  Whoever hears is told, whatever was moved or heard before.
-/

namespace FerroLean.Src.FerroUIBase.HearersBelow

structure Tree where
  parent : Nat → Option Nat := fun _ => none
  hears : Nat → Prop := fun _ => False
  mark : Nat → Prop := fun _ => False

/-- `Above t o x`: `x` is `o`, or above it. -/
inductive Above (t : Tree) (o : Nat) : Nat → Prop where
  | self : Above t o o
  | up {x p : Nat} : Above t o x → t.parent x = some p → Above t o p

structure Kept (t : Tree) : Prop where
  own : ∀ o, t.hears o → t.mark o
  up : ∀ o p, t.parent o = some p → t.mark o → t.mark p

inductive Step where
  | hear (o : Nat)
  | hush (o : Nat)
  | attach (o p : Nat)
  | detach (o : Nat)

/-- The mark comes to an element and to all above it. -/
def marked (t : Tree) (o : Nat) : Tree := { t with mark := fun x => t.mark x ∨ Above t o x }

def step (t : Tree) : Step → Tree
  | .hear o => let t := marked t o; { t with hears := fun x => t.hears x ∨ x = o }
  | .hush o => { t with hears := fun x => t.hears x ∧ x ≠ o }
  | .attach o p =>
    let there : Tree := { t with parent := fun x => if x = o then some p else t.parent x }
    { there with mark := fun x => t.mark x ∨ (t.mark o ∧ Above there p x) }
  | .detach o => { t with parent := fun x => if x = o then none else t.parent x }

theorem same_ways (t : Tree) (h m : Nat → Prop) (o x : Nat) : Above t o x → Above { t with hears := h, mark := m } o x := by
  intro a
  induction a with
  | self => exact .self
  | up _ hp ih => exact .up ih hp

theorem step_is_kept (t : Tree) (k : Kept t) (a : Step) : Kept (step t a) := by
  cases a with
  | hear o =>
    refine ⟨fun x hx => ?_, fun x p hp hm => ?_⟩
    · rcases hx with hx | hx
      · exact .inl (k.own x hx)
      · subst hx; exact .inr .self
    · rcases hm with hm | hm
      · exact .inl (k.up x p hp hm)
      · exact .inr (.up hm hp)
  | hush o => exact ⟨fun x hx => k.own x hx.1, k.up⟩
  | attach o p =>
    refine ⟨fun x hx => .inl (k.own x hx), fun x q hq hm => ?_⟩
    rcases hm with hm | ⟨hm, above⟩
    · by_cases c : x = o
      · subst c
        simp [step] at hq
        subst hq
        exact .inr ⟨hm, .self⟩
      · simp [step, c] at hq
        exact .inl (k.up x q hq hm)
    · exact .inr ⟨hm, .up above hq⟩
  | detach o =>
    refine ⟨k.own, fun x p hp hm => ?_⟩
    by_cases c : x = o
    · simp [step, c] at hp
    · simp [step, c] at hp; exact k.up x p hp hm

/-- What is above an element with a mark has one: the way up may stop there. -/
theorem a_mark_is_on_all_above (t : Tree) (k : Kept t) (o x : Nat) (m : t.mark o) (a : Above t o x) : t.mark x := by
  induction a with
  | self => exact m
  | up _ hp ih => exact k.up _ _ hp ih

/-- After every history, all from one that hears up to the root have a mark, so a walk that passes by those without one comes to it. -/
theorem whoever_hears_is_told (steps : List Step) (o x : Nat) : let t := steps.foldl step {}; t.hears o → Above t o x → t.mark x := by
  have all : ∀ (steps : List Step) (t : Tree), Kept t → Kept (steps.foldl step t) := by
    intro steps
    induction steps with
    | nil => exact fun t k => k
    | cons a rest ih => exact fun t k => ih _ (step_is_kept t k a)
  intro t h a
  have k : Kept t := all steps {} ⟨fun _ h => h.elim, fun _ _ h => by simp at h⟩
  exact a_mark_is_on_all_above t k o x (k.own o h) a

end FerroLean.Src.FerroUIBase.HearersBelow
