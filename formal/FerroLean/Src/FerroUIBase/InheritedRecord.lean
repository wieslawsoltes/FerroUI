/-!
  # FerroLean.Src.FerroUIBase.InheritedRecord

  What everything below a holder of inherited values inherits (`property_store::inherited_record`). The holder keeps the
  nearest value of each property that it has, or that one above it has. The record is used again while nothing changed at
  all, or while the holders above are the same and none of them has another value than then; if not, it is made anew.

  An object that comes below the holder is told what a walk up finds, whatever was changed, moved and told before. Who of
  a class may hear a property is asked once; an object is asked for those properties alone, and for those it listens to.
-/

namespace FerroLean.Src.FerroUIBase.InheritedRecord

/-- The nearest value of a property in a chain of holders. -/
def walk (has : Nat → Nat → Option Nat) (property : Nat) : List Nat → Option Nat
  | [] => none
  | holder :: above => (has holder property).or (walk has property above)

/-- A record: the holders with the generations of their values, the version of everything, and the values of then. -/
structure Record where
  chain : List Nat
  generation : Nat → Nat
  version : Nat
  has : Nat → Nat → Option Nat

structure World where
  chain : List Nat := []
  has : Nat → Nat → Option Nat := fun _ _ => none
  generation : Nat → Nat := fun _ => 0
  version : Nat := 0
  record : Option Record := none

def made (w : World) : Record := ⟨w.chain, w.generation, w.version, w.has⟩

def holds (w : World) (r : Record) : Prop := r.version = w.version ∨ (r.chain = w.chain ∧ ∀ h ∈ r.chain, r.generation h = w.generation h)

open Classical in
/-- The record an object that comes or goes is told from. -/
noncomputable def used (w : World) : Record :=
  match w.record with
  | none => made w
  | some r => if holds w r then { r with version := w.version } else made w

inductive Step where
  /-- A holder gets, changes or loses a value. -/
  | change (holder : Nat) (values : Nat → Option Nat)
  /-- Other holders are above. -/
  | move (chain : List Nat)
  | tell

noncomputable def step (w : World) : Step → World
  | .change holder values =>
    { w with
      has := fun h => if h = holder then values else w.has h
      generation := fun h => if h = holder then w.generation h + 1 else w.generation h
      version := w.version + 1 }
  | .move chain => { w with chain := chain, version := w.version + 1 }
  | .tell => { w with record := some (used w) }

structure Fits (w : World) (r : Record) : Prop where
  old : r.version ≤ w.version
  older : ∀ h, r.generation h ≤ w.generation h
  same : ∀ h, r.generation h = w.generation h → r.has h = w.has h
  now : r.version = w.version → r.chain = w.chain ∧ ∀ h ∈ r.chain, r.has h = w.has h

theorem what_is_made_fits (w : World) : Fits w (made w) :=
  ⟨Nat.le_refl _, fun _ => Nat.le_refl _, fun _ _ => rfl, fun _ => ⟨rfl, fun _ _ => rfl⟩⟩

theorem a_walk_of_the_same (a b : Nat → Nat → Option Nat) (property : Nat) :
    ∀ chain : List Nat, (∀ h ∈ chain, a h = b h) → walk a property chain = walk b property chain := by
  intro chain
  induction chain with
  | nil => intro _; rfl
  | cons h above ih =>
    intro all
    simp only [walk]
    rw [all h (by simp), ih (fun x hx => all x (by simp [hx]))]

/-- What is used is what a walk finds, for a record that fits. -/
theorem used_is_a_walk (w : World) (k : ∀ r, w.record = some r → Fits w r) (property : Nat) :
    walk (used w).has property (used w).chain = walk w.has property w.chain := by
  unfold used
  cases h : w.record with
  | none => rfl
  | some r =>
    have f := k r h
    by_cases c : holds w r
    · simp only [ite_eq_left c]
      rcases c with c | ⟨chain, same⟩
      · rw [← (f.now c).1]
        exact a_walk_of_the_same _ _ property r.chain (f.now c).2
      · rw [← chain]
        exact a_walk_of_the_same _ _ property r.chain (fun x hx => f.same x (same x hx))
    · simp only [ite_eq_right c]
      rfl

theorem step_is_kept (w : World) (k : ∀ r, w.record = some r → Fits w r) (s : Step) : ∀ r, (step w s).record = some r → Fits (step w s) r := by
  cases s with
  | change holder values =>
    intro r h
    have f := k r h
    refine ⟨Nat.le_succ_of_le f.old, fun x => ?_, fun x e => ?_, fun e => ?_⟩
    · have := f.older x
      simp only [step]
      split <;> omega
    · have := f.older x
      simp only [step] at e ⊢
      by_cases c : x = holder
      · rw [ite_eq_left c] at e; omega
      · rw [ite_eq_right c] at e ⊢; exact f.same x e
    · have := f.old
      simp only [step] at e
      omega
  | move chain =>
    intro r h
    have f := k r h
    refine ⟨Nat.le_succ_of_le f.old, f.older, f.same, fun e => ?_⟩
    have := f.old
    simp only [step] at e
    omega
  | tell =>
    intro r h
    simp only [step, Option.some.injEq] at h
    subst h
    suffices f : Fits w (used w) from ⟨f.old, f.older, f.same, f.now⟩
    unfold used
    cases h : w.record with
    | none => exact what_is_made_fits w
    | some r =>
      have f := k r h
      by_cases c : holds w r
      · simp only [ite_eq_left c]
        refine ⟨Nat.le_refl _, f.older, f.same, fun _ => ?_⟩
        rcases c with c | ⟨chain, same⟩
        · exact f.now c
        · exact ⟨chain, fun x hx => f.same x (same x hx)⟩
      · simp only [ite_eq_right c]
        exact what_is_made_fits w

/-- After every history, an object that comes or goes is told the values a walk up finds then. -/
theorem what_is_told_is_what_a_walk_finds (steps : List Step) (property : Nat) :
    let w := steps.foldl step {}
    walk (used w).has property (used w).chain = walk w.has property w.chain := by
  have all : ∀ (steps : List Step) (w : World), (∀ r, w.record = some r → Fits w r) → ∀ r, (steps.foldl step w).record = some r → Fits (steps.foldl step w) r := by
    intro steps
    induction steps with
    | nil => exact fun w k => k
    | cons s rest ih => exact fun w k => ih _ (step_is_kept w k s)
  exact used_is_a_walk _ (all steps {} fun _ h => by simp at h) property

/-- The properties an object is asked for are enough: it hears none of the others. -/
theorem who_is_asked_is_enough (may own hears : Nat → Bool) (law : ∀ p, hears p = true → may p = true ∨ own p = true) (properties : List Nat) :
    (properties.filter fun p => may p || own p).filter hears = properties.filter hears := by
  induction properties with
  | nil => rfl
  | cons p rest ih =>
    by_cases h : hears p = true
    · have a : (may p || own p) = true := by
        rcases law p h with m | m <;> simp [m]
      simp [a, h, ih]
    · by_cases a : (may p || own p) = true
      · simp [a, h, ih]
      · simp [a, h, ih]

/-- What an object finds that has no value itself (`ValueStore::try_get_inherited_value`): the nearest holders are asked one after the other, and the one
behind them has what it inherits itself, which `kept` says. -/
def asked (has : Nat → Nat → Option Nat) (kept : Nat → List Nat → Option Nat) (property : Nat) : Nat → List Nat → Option Nat
  | _, [] => none
  | 0, holder :: above => (has holder property).or (kept property above)
  | near + 1, holder :: above => (has holder property).or (asked has kept property near above)

/-- If what a holder keeps is what it inherits, everybody below it finds what a walk finds, whatever number of holders is asked before. -/
theorem asked_is_a_walk (has : Nat → Nat → Option Nat) (kept : Nat → List Nat → Option Nat) (property : Nat)
    (keeps : ∀ above, kept property above = walk has property above) :
    ∀ (near : Nat) (chain : List Nat), asked has kept property near chain = walk has property chain := by
  intro near
  induction near with
  | zero =>
    intro chain
    cases chain with
    | nil => rfl
    | cons holder above => simp only [asked, walk, keeps]
  | succ near ih =>
    intro chain
    cases chain with
    | nil => rfl
    | cons holder above => simp only [asked, walk, ih]

end FerroLean.Src.FerroUIBase.InheritedRecord
