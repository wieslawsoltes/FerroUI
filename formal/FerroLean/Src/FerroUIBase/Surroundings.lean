/-!
  # FerroLean.Src.FerroUIBase.Surroundings

  What is above an element (`styling::surroundings`). An element keeps what a walk up found, and an element that has it
  knows that all above it have theirs, and that they were asked (`Place::asked`). One that gets another parent, or that
  becomes a host, forgets what it has, and so do those below it: the way down goes only to elements that have something,
  and only through elements that were asked (`StyledElement::forget_below`).

  Whoever has something has what a walk finds now, whatever was moved, changed and asked before. So a look for a resource
  that goes up the hosts finds the same for all that have the same record, also where one of them was asked before the others
  were moved (`shared_lookups::Place`).
-/

namespace FerroLean.Src.FerroUIBase.Surroundings

structure Tree where
  parent : Nat → Option Nat := fun _ => none
  /-- What an element adds for those below it: its styles, its resources, or that it is a root. -/
  host : Nat → Nat := fun _ => 0
  /-- What an element keeps, if it does. -/
  known : Nat → List Nat → Prop := fun _ _ => False
  asked : Nat → Prop := fun _ => False

/-- What a walk up from an element finds, the nearest first. -/
inductive Finds (t : Tree) : Nat → List Nat → Prop where
  | top {x : Nat} : t.parent x = none → Finds t x []
  | up {x p : Nat} {r : List Nat} : t.parent x = some p → Finds t p r → Finds t x (t.host p :: r)

/-- The way down from an element, as it is taken. -/
inductive Reached (t : Tree) (o : Nat) : Nat → Prop where
  | child {x : Nat} {r : List Nat} : t.asked o → t.parent x = some o → t.known x r → Reached t o x
  | down {x y : Nat} {r : List Nat} : Reached t o y → t.asked y → t.parent x = some y → t.known x r → Reached t o x

structure Kept (t : Tree) : Prop where
  right : ∀ x r, t.known x r → Finds t x r
  up : ∀ x r p, t.known x r → t.parent x = some p → t.asked p ∧ ∃ s, t.known p s

/-- An element that has another parent, or adds something else, and what is forgotten then. -/
def changed (t : Tree) (o : Nat) (parent : Option Nat) (host : Nat) : Tree where
  parent := fun x => if x = o then parent else t.parent x
  host := fun x => if x = o then host else t.host x
  known := fun x r => t.known x r ∧ x ≠ o ∧ ¬ Reached t o x
  asked := fun x => t.asked x ∧ x ≠ o ∧ ¬ Reached t o x

inductive Step (t : Tree) : Tree → Prop where
  /-- Somebody asks through an element that has something itself. -/
  | through (p : Nat) : Step t { t with asked := fun x => t.asked x ∨ x = p }
  /-- An element keeps what the one above it gives it. -/
  | keep (o : Nat) (r : List Nat) : Finds t o r → (∀ p, t.parent o = some p → t.asked p ∧ ∃ s, t.known p s) →
      Step t { t with known := fun x s => t.known x s ∨ (x = o ∧ s = r) }
  | change (o : Nat) (parent : Option Nat) (host : Nat) : Step t (changed t o parent host)
  /-- The count of the moves, for all of them. -/
  | all : Step t { t with known := fun _ _ => False }

inductive History : Tree → Prop where
  | start : History {}
  | next {t u : Tree} : History t → Step t u → History u

/-- Another record or mark changes nothing for a walk. -/
theorem same_walk (t : Tree) (k : Nat → List Nat → Prop) (a : Nat → Prop) (x : Nat) (r : List Nat) (f : Finds t x r) :
    Finds { t with known := k, asked := a } x r := by
  induction f with
  | top h => exact .top h
  | up h _ ih => exact .up h ih

/-- The one above an element that keeps what it has does so as well: the way down comes to everybody it has to. -/
theorem above_is_kept (t : Tree) (k : Kept t) (o x p : Nat) (r : List Nat) (n : t.known x r ∧ x ≠ o ∧ ¬ Reached t o x) (h : t.parent x = some p) :
    (t.asked p ∧ ∃ s, t.known p s) ∧ p ≠ o ∧ ¬ Reached t o p := by
  obtain ⟨a, s, b⟩ := k.up x r p n.1 h
  refine ⟨⟨a, s, b⟩, fun e => ?_, fun q => n.2.2 (.down q a h n.1)⟩
  subst e
  exact n.2.2 (.child a h n.1)

theorem a_walk_is_the_same (t : Tree) (k : Kept t) (o : Nat) (q : Option Nat) (host : Nat) (x : Nat) (r : List Nat) (f : Finds t x r) :
    (∃ s, (changed t o q host).known x s) → Finds (changed t o q host) x r := by
  induction f with
  | @top x h =>
    intro ⟨s, n⟩
    refine .top ?_
    simp only [changed, ite_eq_right n.2.1]
    exact h
  | @up x p r h _ ih =>
    intro ⟨s, n⟩
    obtain ⟨⟨_, u, b⟩, ne, nr⟩ := above_is_kept t k o x p s n h
    have e : (changed t o q host).host p = t.host p := by simp only [changed, ite_eq_right ne]
    rw [← e]
    refine .up ?_ (ih ⟨u, b, ne, nr⟩)
    simp only [changed, ite_eq_right n.2.1]
    exact h

theorem step_is_kept (t u : Tree) (k : Kept t) (s : Step t u) : Kept u := by
  cases s with
  | through p =>
    refine ⟨fun x r h => same_walk t _ _ x r (k.right x r h), fun x r q h hp => ?_⟩
    obtain ⟨a, b⟩ := k.up x r q h hp
    exact ⟨.inl a, b⟩
  | keep o r f above =>
    refine ⟨fun x s h => ?_, fun x s p h hp => ?_⟩
    · rcases h with h | ⟨h, e⟩
      · exact same_walk t _ _ x s (k.right x s h)
      · subst h; subst e; exact same_walk t _ _ _ _ f
    · rcases h with h | ⟨h, _⟩
      · obtain ⟨a, v, b⟩ := k.up x s p h hp
        exact ⟨a, v, .inl b⟩
      · subst h
        obtain ⟨a, v, b⟩ := above p hp
        exact ⟨a, v, .inl b⟩
  | change o q host =>
    refine ⟨fun x r h => a_walk_is_the_same t k o q host x r (k.right x r h.1) ⟨r, h⟩, fun x r p h hp => ?_⟩
    have hp : t.parent x = some p := by
      simp only [changed, ite_eq_right h.2.1] at hp
      exact hp
    obtain ⟨⟨a, s, b⟩, ne, nr⟩ := above_is_kept t k o x p r h hp
    exact ⟨⟨a, ne, nr⟩, s, b, ne, nr⟩
  | all => exact ⟨fun _ _ h => h.elim, fun _ _ _ h => h.elim⟩

theorem a_walk_finds_one (t : Tree) (x : Nat) (r : List Nat) (f : Finds t x r) : ∀ s, Finds t x s → r = s := by
  induction f with
  | top h =>
    intro s g
    cases g with
    | top _ => rfl
    | up i _ => rw [h] at i; cases i
  | up h _ ih =>
    intro s g
    cases g with
    | top i => rw [h] at i; cases i
    | up i g =>
      rw [h] at i
      cases i
      rw [ih _ g]

/-- After every history, what an element keeps is what a walk up finds. -/
theorem what_is_shared_is_what_a_walk_finds (t : Tree) (h : History t) (x : Nat) (r s : List Nat) (n : t.known x r) (f : Finds t x s) : r = s := by
  have k : Kept t := by
    clear n f
    induction h with
    | start => exact ⟨fun _ _ h => h.elim, fun _ _ _ h => h.elim⟩
    | next _ s ih => exact step_is_kept _ _ ih s
  exact a_walk_finds_one t x r (k.right x r n) s f

/-- Two elements that keep the same, one of them maybe before the tree changed, have the same hosts above them. -/
theorem who_shares_has_the_same_above (t u : Tree) (h : History t) (g : History u) (x y : Nat) (r s v : List Nat)
    (n : t.known x r) (m : u.known y r) (f : Finds t x s) (e : Finds u y v) : s = v :=
  (what_is_shared_is_what_a_walk_finds t h x r s n f).symm.trans (what_is_shared_is_what_a_walk_finds u g y r v m e)

/-- A look for a resource: what the element has itself, or what the nearest host above it has that has one. -/
def look (has : Nat → Option Nat) (own : Option Nat) (above : List Nat) : Option Nat :=
  (own.bind has).orElse fun _ => above.findSome? has

/-- What is found at a place is found by all elements there, as long as no resource changed: `has` is the same for both. -/
theorem what_is_found_at_a_place_is_the_same (t u : Tree) (h : History t) (g : History u) (x y : Nat) (r s v : List Nat)
    (n : t.known x r) (m : u.known y r) (f : Finds t x s) (e : Finds u y v) (has : Nat → Option Nat) (own : Option Nat) :
    look has own s = look has own v := by
  rw [who_shares_has_the_same_above t u h g x y r s v n m f e]

end FerroLean.Src.FerroUIBase.Surroundings
