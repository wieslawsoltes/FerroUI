/-!
  # FerroLean.Src.FerroUIBase.LayoutWays

  The way from an element to the root, gone once for the elements beside each other and above each other
  (`src/FerroUI.Base/layout/layout_manager.rs`, `LayoutManager::lay_out`; desktop-performance.md, section 9.119).

  Before the layout manager lays out an element of its queue it goes to the root, and lays out what is invalid there,
  the root first. Then it leaves the elements of the way marked that are valid, as far as the way of another element can
  come to them. The way of the next element ends at the first one with a mark, and what is above that one is not looked
  at. An element that is to be laid out again loses its mark, and those below it theirs; one that is hidden or leaves
  the tree has all of them taken away.

  `a_shared_way_does_the_same`: for every tree, every queue and every choice of the marks that are kept, as long as
  nothing is to be done above a marked element, the tree is the same afterwards as when each element goes to the root.
-/

namespace FerroLean.Src.FerroUIBase.LayoutWays

/-- What a layout does with the elements of a queue. -/
structure Layout (Tree Element : Type) where
  /-- The elements above one, the root first. -/
  above : Tree → Element → List Element
  /-- It is visible and in the tree. -/
  shown : Tree → Element → Bool
  /-- It and all above it are shown and valid. -/
  clear : Tree → Element → Prop
  /-- Lays one element out, where it is invalid. -/
  step : Tree → Element → Tree
  step_clear : ∀ tree element, clear tree element → step tree element = tree
  clear_shown : ∀ tree element, clear tree element → shown tree element = true
  clear_above : ∀ tree element, clear tree element → ∀ other ∈ above tree element, clear tree other
  /-- What is above an element on a way comes before it there. -/
  above_before : ∀ tree element front other back,
    above tree element = front ++ other :: back → above tree other = front

variable {Tree Element : Type}

/-- Lays out the elements of a way, the first one first; nothing, where one of them is not shown. -/
def Layout.go (l : Layout Tree Element) (tree : Tree) (way : List Element) : Tree :=
  if way.all (l.shown tree) = true then way.foldl l.step tree else tree

/-- Each element of the queue goes to the root. -/
def Layout.each (l : Layout Tree Element) : Tree → List Element → Tree
  | tree, [] => tree
  | tree, element :: rest => l.each (l.go tree (l.above tree element ++ [element])) rest

/-- What of a way comes after the last element with a mark: one goes up from its end as long as there is none. -/
def below (marked : Element → Bool) (way : List Element) : List Element :=
  (way.reverse.takeWhile (fun element => !marked element)).reverse

/-- The way of an element ends at the first one with a mark. `keep` is what has a mark afterwards, of what had one and of
the way: the elements that are still clear, or fewer. -/
def Layout.shared [DecidableEq Element] (l : Layout Tree Element) (keep : Tree → List Element → List Element) :
    Tree → List Element → List Element → Tree
  | tree, _, [] => tree
  | tree, marked, element :: rest =>
    l.shared keep (l.go tree (below (fun other => decide (other ∈ marked)) (l.above tree element) ++ [element]))
      (keep (l.go tree (below (fun other => decide (other ∈ marked)) (l.above tree element) ++ [element]))
        (marked ++ below (fun other => decide (other ∈ marked)) (l.above tree element)))
      rest

private theorem what_is_dropped (goes_on : Element → Bool) (list : List Element) :
    list.dropWhile goes_on = [] ∨ ∃ first rest, list.dropWhile goes_on = first :: rest ∧ goes_on first = false := by
  induction list with
  | nil => exact Or.inl rfl
  | cons head tail ih =>
    by_cases further : goes_on head = true
    · rw [List.dropWhile_cons, ite_eq_left further]
      exact ih
    · exact Or.inr ⟨head, tail, by rw [List.dropWhile_cons, ite_eq_right further], by simpa using further⟩

/-- What is not looked at of a way is its first part: none of it, or one that ends with a marked element. -/
private theorem below_is_the_end (marked : Element → Bool) (way : List Element) :
    ∃ front, way = front ++ below marked way ∧
      (front = [] ∨ ∃ start last, front = start ++ [last] ∧ marked last = true) := by
  have same : way = (way.reverse.dropWhile (fun element => !marked element)).reverse ++ below marked way := by
    have turned := congrArg List.reverse
      (List.takeWhile_append_dropWhile (p := fun element => !marked element) (l := way.reverse))
    rw [List.reverse_append, List.reverse_reverse] at turned
    exact turned.symm
  refine ⟨_, same, ?_⟩
  rcases what_is_dropped (fun element => !marked element) way.reverse with none | ⟨first, rest, ends, has⟩
  · left
    rw [none]
    rfl
  · right
    exact ⟨rest.reverse, first, by rw [ends, List.reverse_cons], by simpa using has⟩

/-- There is nothing to do on a way of clear elements. -/
private theorem nothing_to_do (l : Layout Tree Element) (tree : Tree) (way : List Element)
    (clear : ∀ element ∈ way, l.clear tree element) : way.foldl l.step tree = tree := by
  induction way with
  | nil => rfl
  | cons element rest ih =>
    rw [List.foldl_cons, l.step_clear tree element (clear element (List.mem_cons_self ..))]
    exact ih (fun other among => clear other (List.mem_cons_of_mem _ among))

private theorem go_after_clear (l : Layout Tree Element) (tree : Tree) (front way : List Element)
    (clear : ∀ element ∈ front, l.clear tree element) : l.go tree (front ++ way) = l.go tree way := by
  have shown : front.all (l.shown tree) = true :=
    List.all_eq_true.mpr (fun element among => l.clear_shown tree element (clear element among))
  unfold Layout.go
  rw [List.all_append, shown, Bool.true_and, List.foldl_append, nothing_to_do l tree front clear]

/-- The way up to the first marked element does what the whole way does. -/
private theorem go_from_the_mark (l : Layout Tree Element) (tree : Tree) (element : Element) (marked : Element → Bool)
    (clear : ∀ other, marked other = true → l.clear tree other) :
    l.go tree (below marked (l.above tree element) ++ [element]) = l.go tree (l.above tree element ++ [element]) := by
  obtain ⟨front, same, part⟩ := below_is_the_end marked (l.above tree element)
  have front_clear : ∀ other ∈ front, l.clear tree other := by
    rcases part with none | ⟨start, last, ends, has⟩
    · subst none
      intro other among
      cases among
    · intro other among
      have last_clear := clear last has
      have way : l.above tree element = start ++ last :: below marked (l.above tree element) := by
        rw [ends, List.append_assoc, List.singleton_append] at same
        exact same
      rw [ends, List.mem_append, List.mem_singleton] at among
      rcases among with before | itself
      · exact l.clear_above tree last last_clear other (by rw [l.above_before tree element start last _ way]; exact before)
      · rw [itself]
        exact last_clear
  have whole := go_after_clear l tree front (below marked (l.above tree element) ++ [element]) front_clear
  rw [← List.append_assoc, ← same] at whole
  exact whole.symm

/-- A layout in which the way of an element ends at one that is marked does the same with the tree as one in which each
element goes to the root, as long as only clear elements have a mark. -/
theorem a_shared_way_does_the_same [DecidableEq Element] (l : Layout Tree Element)
    (keep : Tree → List Element → List Element) (keeps_clear : ∀ tree way, ∀ element ∈ keep tree way, l.clear tree element)
    (queue : List Element) (tree : Tree) (marked : List Element) (h : ∀ element ∈ marked, l.clear tree element) :
    l.shared keep tree marked queue = l.each tree queue := by
  induction queue generalizing tree marked with
  | nil => simp only [Layout.shared, Layout.each]
  | cons element rest ih =>
    simp only [Layout.shared, Layout.each]
    rw [go_from_the_mark l tree element (fun other => decide (other ∈ marked))
      (fun other has => h other (of_decide_eq_true has))]
    exact ih _ _ (keeps_clear _ _)

/-- A layout begins without a mark. -/
theorem a_layout_does_the_same [DecidableEq Element] (l : Layout Tree Element)
    (keep : Tree → List Element → List Element) (keeps_clear : ∀ tree way, ∀ element ∈ keep tree way, l.clear tree element)
    (queue : List Element) (tree : Tree) : l.shared keep tree [] queue = l.each tree queue :=
  a_shared_way_does_the_same l keep keeps_clear queue tree [] (fun _ among => by cases among)

end FerroLean.Src.FerroUIBase.LayoutWays
