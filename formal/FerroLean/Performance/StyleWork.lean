/-!
  # FerroLean.Performance.StyleWork

  What styling costs when elements share sets of rules and their states (`src/FerroUI.Base/styling/engine`). One step is
  a rule that is compared, a set that is asked for, or a property that is told.

  - Cold: the first element of a kind compares the rules of its lists.
  - Warm: the next ones ask for a set for each list and tell the properties their state gives.
  - A change of classes asks for a state and tells the properties of the edge.
-/

namespace FerroLean.Performance.StyleWork

/-- Elements that come into a tree. -/
structure Coming where
  elements : Nat
  /-- The kinds of elements: equal facts and equal lists. -/
  kinds : Nat
  /-- The rules of the theme and the styles of the application. -/
  rules : Nat
  /-- The lists in effect for one element, and the properties its state gives. -/
  lists : Nat
  told : Nat

/-- Without sharing every element compares every rule. -/
def apart (c : Coming) : Nat := c.elements * (c.rules + c.told)
/-- With sharing each kind compares them once. -/
def shared (c : Coming) : Nat := c.elements * (c.lists + c.told) + c.kinds * c.rules

/-- More rules cost the kinds and not the elements. -/
theorem the_theme_is_paid_once_for_a_kind (c : Coming) (more : Nat) : shared { c with rules := c.rules + more } = shared c + c.kinds * more := by
  simp only [shared, Nat.mul_add]; omega

/-- More elements of known kinds cost nothing of the theme. -/
theorem an_element_of_a_known_kind_does_not_see_the_theme (c : Coming) (more : Nat) :
    shared { c with elements := c.elements + more } = shared c + more * (c.lists + c.told) := by
  simp only [shared, Nat.add_mul]; omega

theorem sharing_wins (c : Coming) (few : c.kinds * c.rules + c.elements * c.lists ≤ c.elements * c.rules) : shared c ≤ apart c := by
  simp only [shared, apart, Nat.mul_add]; omega

/-! ## Lists of their own

Every one of `n` elements has a list of its own with `own` rules, and goes again. -/

/-- One generation for all sets: each list that comes or goes is a new one, and the next element is the first of its kind. -/
def oneGeneration (n rules own told : Nat) : Nat := n * (rules + own + told)
/-- A set for each list: the theme is compared once for a kind, the own list each time. -/
def byList (n kinds rules own lists told : Nat) : Nat := n * (own + lists + told) + kinds * rules

theorem one_generation_pays_the_theme_for_each (n rules own told more : Nat) :
    oneGeneration n (rules + more) own told = oneGeneration n rules own told + n * more := by
  simp only [oneGeneration, Nat.mul_add]; omega

theorem sets_by_list_pay_it_for_each_kind (n kinds rules own lists told more : Nat) :
    byList n kinds (rules + more) own lists told = byList n kinds rules own lists told + kinds * more := by
  simp only [byList, Nat.mul_add]; omega

/-- A thousand rows with one style each under a theme of 800 rules, of five kinds, three lists and ten properties. -/
theorem a_thousand_rows : (oneGeneration 1000 800 1 10, byList 1000 5 800 1 3 10) = (811000, 18000) := by decide

/-! ## Classes -/

/-- A class goes on at an element that has some parts in its template which ask for it. -/
def turnShared (parts edge : Nat) : Nat := (parts + 1) * (1 + edge)

/-- A class nobody asks for costs one look at a mask: no state is asked for and nothing is told. -/
def turn (asked : Bool) (parts edge : Nat) : Nat := if asked then turnShared parts edge else 1

theorem a_class_nobody_asks_for_costs_one_step (parts edge : Nat) : turn false parts edge = 1 := rfl

/-- What elements can have of the classes that the rules of a set ask for. Other classes make no state. -/
def masks : List Nat → List (List Nat)
  | [] => [[]]
  | c :: rest => masks rest ++ (masks rest).map (c :: ·)

theorem the_states_are_bounded_by_the_classes_asked_for (asked : List Nat) : (masks asked).length = 2 ^ asked.length := by
  induction asked with
  | nil => rfl
  | cons c rest ih => simp only [masks, List.length_append, List.length_map, ih, List.length_cons, Nat.pow_succ]; omega

theorem every_element_has_one_of_the_masks (asked : List Nat) (has : Nat → Bool) : asked.filter has ∈ masks asked := by
  induction asked with
  | nil => simp [masks]
  | cons c rest ih =>
    simp only [masks, List.mem_append, List.mem_map, List.filter_cons]
    cases has c
    · exact .inl (by simpa using ih)
    · exact .inr ⟨_, ih, by simp⟩

/-! ## Places among the children

An item comes into a panel whose children have `rules` rules that ask for places. -/

/-- Each child hears of each change, for each rule. -/
def everyChildAsks (children rules : Nat) : Nat := children * rules
/-- The panel counts once for each rule, and goes to the children that turn. -/
def panelCounts (rules turned : Nat) : Nat := rules + turned

/-- For rules of one place (`:first-child`, `:last-child`), where at most two children turn, the panel does not see how many
    children there are. -/
theorem one_place_does_not_see_the_children (rules turned : Nat) (few : turned ≤ 2 * rules) : panelCounts rules turned ≤ 3 * rules := by
  unfold panelCounts; omega

/-- It is never more than one look for each rule more than what has to be told. -/
theorem what_is_not_told_costs_one_look_for_a_rule (rules turned : Nat) : panelCounts rules turned - turned = rules := by
  unfold panelCounts; omega

/-- An item in the middle of 1,000 children: with `:first-child` and `:last-child`, and with rows of two colours. -/
theorem in_the_middle_of_a_thousand :
    (everyChildAsks 1000 2, panelCounts 2 0) = (2000, 2) ∧ (everyChildAsks 1000 1, panelCounts 1 500) = (1000, 501) := by decide

end FerroLean.Performance.StyleWork
