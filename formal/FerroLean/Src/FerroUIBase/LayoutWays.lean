/-!
  # FerroLean.Src.FerroUIBase.LayoutWays

  The way from an element to the root, gone once for the elements beside each other
  (`src/FerroUI.Base/layout/layout_manager.rs`, `WayUp`; desktop-performance.md, section 9.118).

  Before the layout manager lays out an element of its queue it goes to the root, and lays out what is invalid there.
  Where nothing is, it keeps the element it began at with a count, and does not go for the next element with the same
  parent while the count is the same. The count grows with whatever may make an element invalid, hidden or another one.

  `a_shared_way_does_the_same`: for every tree and every queue the tree is the same afterwards as when each element goes
  to the root itself.
-/

namespace FerroLean.Src.FerroUIBase.LayoutWays

/-- A change of the tree that is counted, or leaves every way as it is on which there is nothing to do. -/
structure Step {Tree Element : Type} (settled : Tree → Element → Bool) (count : Tree → Nat) (before after : Tree) : Prop where
  grows : count before ≤ count after
  leaves : count after = count before → ∀ way, settled before way = true → settled after way = true

/-- What a layout does with the elements of a queue. -/
structure Layout (Tree Element : Type) where
  /-- The element above another one. -/
  above : Tree → Element → Element
  /-- All from an element to the root is visible and valid. -/
  settled : Tree → Element → Bool
  /-- What is counted, `LayoutManager::changes`. -/
  count : Tree → Nat
  /-- Goes to the root from an element and lays out what is invalid on the way; whether the element below has its turn. -/
  walk : Tree → Element → Tree × Bool
  /-- Lays out the element of the queue. -/
  own : Tree → Element → Tree
  /-- There is nothing to do on a way that is settled. -/
  walk_settled : ∀ tree way, settled tree way = true → walk tree way = (tree, true)
  walk_step : ∀ tree way, Step settled count tree (walk tree way).1
  own_step : ∀ tree element, Step settled count tree (own tree element)

variable {Tree Element : Type}

/-- Each element of the queue goes to the root. -/
def Layout.each (l : Layout Tree Element) : Tree → List Element → Tree
  | tree, [] => tree
  | tree, element :: rest =>
    l.each
      (if (l.walk tree (l.above tree element)).2 = true then l.own (l.walk tree (l.above tree element)).1 element
        else (l.walk tree (l.above tree element)).1)
      rest

/-- What is kept after the way of an element, `LayoutManager::keep_way`. -/
def Layout.keep (l : Layout Tree Element) (tree : Tree) (way : Element) (kept : Option (Element × Nat)) :
    Option (Element × Nat) :=
  if l.settled tree way = true then some (way, l.count (l.walk tree way).1) else kept

/-- An element whose parent is the one that is kept, with the count of now, does not go to the root. -/
def Layout.shared [DecidableEq Element] (l : Layout Tree Element) : Tree → Option (Element × Nat) → List Element → Tree
  | tree, _, [] => tree
  | tree, kept, element :: rest =>
    if kept = some (l.above tree element, l.count tree) then l.shared (l.own tree element) kept rest
    else
      l.shared
        (if (l.walk tree (l.above tree element)).2 = true then l.own (l.walk tree (l.above tree element)).1 element
          else (l.walk tree (l.above tree element)).1)
        (l.keep tree (l.above tree element) kept) rest

/-- What is kept is settled, as long as the count is the same. -/
def Layout.Holds (l : Layout Tree Element) (tree : Tree) (kept : Option (Element × Nat)) : Prop :=
  ∀ way count, kept = some (way, count) → count ≤ l.count tree ∧ (count = l.count tree → l.settled tree way = true)

private theorem holds_after (l : Layout Tree Element) {before after : Tree} (step : Step l.settled l.count before after)
    {kept : Option (Element × Nat)} (h : l.Holds before kept) : l.Holds after kept := by
  intro way count same
  have known := h way count same
  have grows := step.grows
  constructor
  · exact Nat.le_trans known.1 grows
  · intro now
    have old : count = l.count before := by
      have := known.1
      omega
    have still : l.count after = l.count before := by omega
    exact step.leaves still way (known.2 old)

private theorem holds_kept (l : Layout Tree Element) (tree : Tree) (way : Element) {kept : Option (Element × Nat)}
    (h : l.Holds tree kept) : l.Holds (l.walk tree way).1 (l.keep tree way kept) := by
  unfold Layout.keep
  by_cases nothing : l.settled tree way = true
  · rw [ite_eq_left nothing, l.walk_settled tree way nothing]
    intro other count same
    injection same with same
    injection same with first second
    subst first
    subst second
    exact ⟨Nat.le_refl _, fun _ => nothing⟩
  · rw [ite_eq_right nothing]
    exact holds_after l (l.walk_step tree way) h

/-- A layout that goes to the root once for the elements beside each other does the same with the tree as one that goes
there for each of them. -/
theorem a_shared_way_does_the_same [DecidableEq Element] (l : Layout Tree Element) (queue : List Element) (tree : Tree)
    (kept : Option (Element × Nat)) (h : l.Holds tree kept) : l.shared tree kept queue = l.each tree queue := by
  induction queue generalizing tree kept with
  | nil => simp only [Layout.shared, Layout.each]
  | cons element rest ih =>
    simp only [Layout.shared, Layout.each]
    by_cases gone : kept = some (l.above tree element, l.count tree)
    · have nothing : l.settled tree (l.above tree element) = true := (h _ _ gone).2 rfl
      rw [ite_eq_left gone, l.walk_settled tree _ nothing]
      exact ih (l.own tree element) kept (holds_after l (l.own_step tree element) h)
    · rw [ite_eq_right gone]
      apply ih
      have after := holds_kept l tree (l.above tree element) h
      by_cases turn : (l.walk tree (l.above tree element)).2 = true
      · rw [ite_eq_left turn]
        exact holds_after l (l.own_step _ element) after
      · rw [ite_eq_right turn]
        exact after

/-- A layout begins with nothing kept. -/
theorem a_layout_does_the_same [DecidableEq Element] (l : Layout Tree Element) (queue : List Element) (tree : Tree) :
    l.shared tree none queue = l.each tree queue :=
  a_shared_way_does_the_same l queue tree none (fun _ _ same => by cases same)

end FerroLean.Src.FerroUIBase.LayoutWays
