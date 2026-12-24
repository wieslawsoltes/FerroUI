/-!
  # FerroLean.Src.FerroUIControlsRepeater.NodeState

  The state of a node of the selection of a tree (`src/FerroUI.Controls.Repeater/selection/selection_node.rs`).

  1. `the_ranges_say_the_state_of_items_without_children`: `SelectionNode::evaluate`. Where no item has items of its own,
     how many are selected tells what asking each of them tells: none, all, or some of them.
  2. `an_installed_child_is_counted`, `removed_children_are_counted_off`: `realize` and `remove`. The node knows how many
     of its children have items of their own.
-/

namespace FerroLean.Src.FerroUIControlsRepeater.NodeState

/-- Each item is asked, until two of them say different things or one says that it is selected in part. -/
def asked : List (Option Bool) → Bool → Bool → Option Bool
  | [], isAny, _ => some isAny
  | none :: _, _, _ => none
  | some isSelected :: rest, isAny, isAnyLeftOut =>
    if (isAny || isSelected) && (isAnyLeftOut || !isSelected) then none
    else asked rest (isAny || isSelected) (isAnyLeftOut || !isSelected)

/-- What the number of the selected items says. -/
def counted (items : List Bool) : Option Bool :=
  if items.countP id = 0 then some false else if items.countP id = items.length then some true else none

theorem asked_of_items (items : List Bool) (isAny isAnyLeftOut : Bool) (one : (isAny && isAnyLeftOut) = false) :
    asked (items.map some) isAny isAnyLeftOut
      = if (isAny || items.any id) && (isAnyLeftOut || items.any not) then none else some (isAny || items.any id) := by
  induction items generalizing isAny isAnyLeftOut with
  | nil => simp [asked, one]
  | cons item rest more =>
    simp only [List.map_cons, asked]
    split
    · rename_i both
      cases item <;> cases isAny <;> cases isAnyLeftOut <;> simp_all
    · rename_i both
      rw [more _ _ (by simpa using both)]
      cases item <;> cases isAny <;> cases isAnyLeftOut <;> simp_all

theorem none_is_selected (items : List Bool) : items.countP id = 0 ↔ items.any id = false := by
  rw [List.countP_eq_zero, List.any_eq_false]

theorem all_are_selected (items : List Bool) : items.countP id = items.length ↔ items.any not = false := by
  rw [List.countP_eq_length, List.any_eq_false]
  constructor <;> intro all item isOne <;> have := all item isOne <;> cases item <;> simp_all

theorem the_ranges_say_the_state_of_items_without_children (items : List Bool) :
    asked (items.map some) false false = counted items := by
  rw [asked_of_items items false false rfl]
  unfold counted
  simp only [none_is_selected, all_are_selected, Bool.false_or]
  cases items.any id <;> cases items.any not <;> simp

variable {Child : Type}

theorem an_installed_child_is_counted (hasItems : Child → Bool) (children : List Child) (index : Nat) (child : Child)
    (inside : index < children.length) (before : hasItems children[index] = false) :
    (children.set index child).countP hasItems = children.countP hasItems + if hasItems child then 1 else 0 := by
  rw [List.countP_set inside]
  simp [before]

theorem removed_children_are_counted_off (hasItems : Child → Bool) (front removed back : List Child) :
    (front ++ back).countP hasItems = (front ++ removed ++ back).countP hasItems - removed.countP hasItems := by
  simp only [List.countP_append]
  omega

end FerroLean.Src.FerroUIControlsRepeater.NodeState
