/-!
  # FerroLean.Bindings.Avalonia.OneTree

  The children of an element are a list of FerroUI. Where somebody asks for them, .NET has a list as well, which follows it and gives its own
  changes to it (`ChildrenLink` in `TreesRuntime.cs`, `ferro_avalonia_tree_watch` and `ferro_avalonia_tree_change` in `managed_trees.rs`).

  Handlers of either list may change either list, while a change is told and as often as they like. FerroUI tells a change by its place only if it is
  the only one since the last it told; else .NET reads the whole list. .NET reads it as well where a handler changed something between the two parts
  of a change, and where FerroUI told more changes than .NET gave. Then both lists are the same after everything that is raised from outside.

  A handler that panics or throws is not in the model, nor is what .NET has in a list that is no element.
-/

namespace FerroLean.Bindings.Avalonia.OneTree

/-- Children by number, in their order. -/
abbrev Children := List Nat

/-- From a place on `gone` go, and `came` come there. A place behind the end is the end. -/
structure Change where
  place : Nat := 0
  gone : Nat := 0
  came : Children := []

def Change.apply (l : Children) (c : Change) : Children := l.take c.place ++ c.came ++ l.drop (c.place + c.gone)

/-- What happens, one after the other, with all that handlers do meanwhile. -/
inductive Raises where
  | none
  /-- The list of FerroUI changes. Handlers act before .NET is told of it (`before`), when the list of .NET has lost those that go (`heard`), while
  .NET reads the list (`reading`), and after all of that (`after`). -/
  | ferro (change : Change) (before heard reading after rest : Raises)
  /-- .NET changes its list, and FerroUI makes the same changes of its own: those at the top of `steps`. -/
  | net (steps reading rest : Raises)

/-- The changes at the top. -/
def Raises.own : Raises → List Change
  | .none => []
  | .ferro c _ _ _ _ rest => c :: rest.own
  | .net _ _ rest => rest.own

structure Sides where
  ferro : Children := []
  net : Children := []
  /-- `FerroList::changes`. -/
  changes : Nat := 0
  /-- `changes` when .NET was told the last time. -/
  seen : Nat := 0
  /-- `ChildrenLink._told`. -/
  told : Nat := 0
  /-- `ChildrenLink._isGiving`. -/
  giving : Bool := false
  deriving DecidableEq

/-- What makes the two lists agree. Without any of them there is a history after which they do not. -/
structure Rules where
  /-- A change is told by its place only if it is the only one since the last. -/
  nextOnly : Bool := true
  /-- .NET reads the list after more changes than it gave, not after more than two. -/
  ownOnly : Bool := true
  /-- .NET asks whether a handler of those that go changed the list, before the others come. -/
  between : Bool := true

def read (s : Sides) : Sides := { s with net := s.ferro }

/-- FerroUI tells a change. The code also compares the counts, and reads the list where they differ: more often than here. -/
def tell (rules : Rules) (c : Change) (place : Nat) (heard reading : Sides → Sides) (first : Sides) : Sides :=
  let t := { first with seen := first.changes, told := first.told + 1 }
  if first.giving = true then t
  else if first.changes = first.seen + 1 ∨ rules.nextOnly = false then
    let h := heard { t with net := t.net.take place ++ t.net.drop (place + c.gone) }
    if h.told = first.told + 1 ∨ rules.between = false then
      { h with net := h.net.take place ++ (h.ferro.drop place).take c.came.length ++ h.net.drop place }
    else read (reading h)
  else read (reading t)

/-- What .NET does after FerroUI has made its changes. -/
def gave (rules : Rules) (own : Nat) (reading : Sides → Sides) (s made : Sides) : Sides :=
  let back := { made with giving := s.giving }
  if s.giving = false ∧ (if rules.ownOnly then own else 2) < made.told - s.told then read (reading back) else back

/-- How .NET starts to give. -/
def start (steps : Raises) (s : Sides) : Sides := { s with net := steps.own.foldl Change.apply s.net, giving := true }

def raised (c : Change) (s : Sides) : Sides := { s with ferro := c.apply s.ferro, changes := s.changes + 1 }

def run (rules : Rules) : Raises → Sides → Sides
  | .none, s => s
  | .ferro c before heard reading after rest, s =>
    run rules rest (run rules after (tell rules c (min c.place s.ferro.length) (run rules heard) (run rules reading) (run rules before (raised c s))))
  | .net steps reading rest, s => run rules rest (gave rules steps.own.length (run rules reading) s (run rules steps (start steps s)))

/-- What holds of everything that runs: it gives `giving` back, tells at least `n`, and FerroUI has looked at each change it raised. -/
def Keeps (n : Nat) (f : Sides → Sides) : Prop :=
  ∀ s, (f s).giving = s.giving ∧ s.told + n ≤ (f s).told ∧ (s.seen = s.changes → (f s).seen = (f s).changes)

theorem tell_keeps (rules : Rules) (c : Change) (place n m : Nat) (heard reading : Sides → Sides) (hh : Keeps n heard) (hr : Keeps m reading) (first : Sides) :
    (tell rules c place heard reading first).giving = first.giving ∧ first.told < (tell rules c place heard reading first).told ∧
      (tell rules c place heard reading first).seen = (tell rules c place heard reading first).changes := by
  simp only [tell]
  split
  · exact ⟨rfl, Nat.lt_succ_self _, rfl⟩
  · split
    · have h := hh { first with seen := first.changes, told := first.told + 1, net := first.net.take place ++ first.net.drop (place + c.gone) }
      split
      · exact ⟨h.1, Nat.le_trans (Nat.le_add_right _ _) h.2.1, h.2.2 rfl⟩
      · have r := hr (heard { first with seen := first.changes, told := first.told + 1, net := first.net.take place ++ first.net.drop (place + c.gone) })
        exact ⟨r.1.trans h.1, Nat.le_trans (Nat.le_trans (Nat.le_add_right _ _) h.2.1) (Nat.le_trans (Nat.le_add_right _ _) r.2.1), r.2.2 (h.2.2 rfl)⟩
    · have r := hr { first with seen := first.changes, told := first.told + 1 }
      exact ⟨r.1, Nat.le_trans (Nat.le_add_right _ _) r.2.1, r.2.2 rfl⟩

theorem gave_keeps (rules : Rules) (own m : Nat) (reading : Sides → Sides) (hr : Keeps m reading) (s made : Sides) :
    (gave rules own reading s made).giving = s.giving ∧ made.told ≤ (gave rules own reading s made).told ∧
      (made.seen = made.changes → (gave rules own reading s made).seen = (gave rules own reading s made).changes) := by
  simp only [gave]
  generalize (if rules.ownOnly = true then own else 2) = limit
  split
  · have r := hr { made with giving := s.giving }
    exact ⟨r.1, Nat.le_trans (Nat.le_add_right _ _) r.2.1, r.2.2⟩
  · exact ⟨rfl, Nat.le_refl _, id⟩

theorem run_keeps (rules : Rules) (r : Raises) : Keeps r.own.length (run rules r) := by
  induction r with
  | none => exact fun s => ⟨rfl, Nat.le_refl _, id⟩
  | ferro c before heard reading after rest ihb ihh ihr iha iht =>
    intro s
    have b := ihb (raised c s)
    have t := tell_keeps rules c (min c.place s.ferro.length) _ _ _ _ ihh ihr (run rules before (raised c s))
    have a := iha (tell rules c (min c.place s.ferro.length) (run rules heard) (run rules reading) (run rules before (raised c s)))
    have e := iht (run rules after (tell rules c (min c.place s.ferro.length) (run rules heard) (run rules reading) (run rules before (raised c s))))
    refine ⟨e.1.trans (a.1.trans (t.1.trans b.1)), ?_, fun _ => e.2.2 (a.2.2 t.2.2)⟩
    have same : (raised c s).told = s.told := rfl
    simp only [run, Raises.own, List.length_cons]
    omega
  | net steps reading rest ihs ihr iht =>
    intro s
    have g := ihs (start steps s)
    have b := gave_keeps rules steps.own.length _ _ ihr s (run rules steps (start steps s))
    have e := iht (gave rules steps.own.length (run rules reading) s (run rules steps (start steps s)))
    refine ⟨e.1.trans b.1, ?_, fun h => e.2.2 (b.2.2 (g.2.2 h))⟩
    have same : (start steps s).told = s.told := rfl
    simp only [run, Raises.own]
    omega

/-- .NET gave nothing, and nobody was told anything. -/
theorem nothing_was_given (rules : Rules) (steps : Raises) (reading : Sides → Sides) (s : Sides)
    (quiet : (run rules steps (start steps s)).told = (start steps s).told → run rules steps (start steps s) = start steps s)
    (h : (run rules steps (start steps s)).told ≤ s.told) :
    gave rules steps.own.length reading s (run rules steps (start steps s)) = s := by
  have g := (run_keeps rules steps (start steps s)).2.1
  have same : (start steps s).told = s.told := rfl
  have none : steps.own = [] := List.eq_nil_of_length_eq_zero (by omega)
  rw [quiet (by omega)]
  simp only [gave, same, Nat.sub_self, Nat.not_lt_zero, and_false, ite_false]
  simp [start, none]

/-- What told nobody did nothing. -/
theorem quiet_is_nothing (rules : Rules) (r : Raises) : ∀ s, (run rules r s).told = s.told → run rules r s = s := by
  induction r with
  | none => exact fun _ _ => rfl
  | ferro c before heard reading after rest ihb ihh ihr iha iht =>
    intro s h
    have b := run_keeps rules before (raised c s)
    have t := tell_keeps rules c (min c.place s.ferro.length) _ _ _ _ (run_keeps rules heard) (run_keeps rules reading) (run rules before (raised c s))
    have a := run_keeps rules after (tell rules c (min c.place s.ferro.length) (run rules heard) (run rules reading) (run rules before (raised c s)))
    have e := run_keeps rules rest (run rules after (tell rules c (min c.place s.ferro.length) (run rules heard) (run rules reading) (run rules before (raised c s))))
    have same : (raised c s).told = s.told := rfl
    simp only [run] at h
    omega
  | net steps reading rest ihs ihr iht =>
    intro s h
    have b := gave_keeps rules steps.own.length _ _ (run_keeps rules reading) s (run rules steps (start steps s))
    have e := run_keeps rules rest (gave rules steps.own.length (run rules reading) s (run rules steps (start steps s)))
    simp only [run] at h ⊢
    have few : (run rules steps (start steps s)).told ≤ s.told := by omega
    rw [nothing_was_given rules steps _ s (ihs _) few] at h ⊢
    exact iht s h

/-- FerroUI has looked at every change after anything was told, whatever it had not looked at before. -/
theorem what_was_told_is_seen (rules : Rules) (r : Raises) : ∀ s, s.told < (run rules r s).told → (run rules r s).seen = (run rules r s).changes := by
  induction r with
  | none => exact fun _ h => absurd h (Nat.lt_irrefl _)
  | ferro c before heard reading after rest ihb ihh ihr iha iht =>
    intro s _
    have t := tell_keeps rules c (min c.place s.ferro.length) _ _ _ _ (run_keeps rules heard) (run_keeps rules reading) (run rules before (raised c s))
    exact (run_keeps rules rest _).2.2 ((run_keeps rules after _).2.2 t.2.2)
  | net steps reading rest ihs ihr iht =>
    intro s h
    simp only [run] at h ⊢
    by_cases some : s.told < (run rules steps (start steps s)).told
    · exact (run_keeps rules rest _).2.2 ((gave_keeps rules _ _ _ (run_keeps rules reading) s _).2.2 (ihs (start steps s) some))
    · rw [nothing_was_given rules steps _ s (quiet_is_nothing rules steps _) (Nat.le_of_not_lt some)] at h ⊢
      exact iht s h

/-- While .NET gives: if no more was told than it gave, FerroUI made these changes and nobody changed the list of .NET. -/
theorem as_many_are_the_same (rules : Rules) (r : Raises) : ∀ s, s.giving = true → (run rules r s).told ≤ s.told + r.own.length →
    (run rules r s).ferro = r.own.foldl Change.apply s.ferro ∧ (run rules r s).net = s.net := by
  induction r with
  | none => exact fun _ _ _ => ⟨rfl, rfl⟩
  | ferro c before heard reading after rest ihb ihh ihr iha iht =>
    intro s giving h
    have b := run_keeps rules before (raised c s)
    have same : (raised c s).told = s.told := rfl
    have plain : tell rules c (min c.place s.ferro.length) (run rules heard) (run rules reading) (run rules before (raised c s)) =
        { run rules before (raised c s) with seen := (run rules before (raised c s)).changes, told := (run rules before (raised c s)).told + 1 } := by
      simp only [tell]; rw [ite_eq_left (b.1.trans giving)]
    simp only [run, plain, Raises.own, List.length_cons, List.foldl_cons] at h ⊢
    generalize known : ({ run rules before (raised c s) with seen := (run rules before (raised c s)).changes, told := (run rules before (raised c s)).told + 1 } : Sides) = k at h ⊢
    have k1 : k.told = (run rules before (raised c s)).told + 1 := by rw [← known]
    have a := run_keeps rules after k
    have e := run_keeps rules rest (run rules after k)
    have first := quiet_is_nothing rules before (raised c s) (by omega)
    have later : (run rules after k).told = k.told := by omega
    rw [quiet_is_nothing rules after k later] at h ⊢
    rw [first] at known k1
    have made := iht k (by rw [← known]; exact giving) (by omega)
    rw [made.1, made.2, ← known]
    exact ⟨rfl, rfl⟩
  | net steps reading rest ihs ihr iht =>
    intro s giving h
    have b := gave_keeps rules steps.own.length _ _ (run_keeps rules reading) s (run rules steps (start steps s))
    have e := run_keeps rules rest (gave rules steps.own.length (run rules reading) s (run rules steps (start steps s)))
    simp only [run, Raises.own] at h ⊢
    have few : (run rules steps (start steps s)).told ≤ s.told := by omega
    rw [nothing_was_given rules steps _ s (quiet_is_nothing rules steps _) few] at h ⊢
    exact iht s giving h

end FerroLean.Bindings.Avalonia.OneTree
