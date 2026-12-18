/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.TreeViewItem
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.TreeViewItem

def toggleExp (hasParent cur : Bool) : Bool := if hasParent then !cur else cur

def iterToggle : Nat → Bool → Bool → Bool
  | 0, _, b => b
  | k + 1, hp, b => iterToggle k hp (toggleExp hp b)

theorem toggle_inv (hp b : Bool) : toggleExp hp (toggleExp hp b) = b := by
  cases hp <;> cases b <;> decide

theorem toggle_expanded_double_tap_involution_and_even_period (hp b : Bool) (k : Nat) :
    toggleExp hp (toggleExp hp b) = b ∧
    toggleExp true b ≠ b ∧
    iterToggle (2 * k) hp b = b := by
  refine ⟨toggle_inv hp b, by cases b <;> decide, ?_⟩
  induction k generalizing b with
  | zero => rfl
  | succ j ih =>
    have h2 : 2 * (j + 1) = (2 * j + 1) + 1 := by omega
    rw [h2, iterToggle, iterToggle, toggle_inv]
    exact ih b

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.TreeViewItem
