/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.TreeView
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.TreeView

def tvVisible (emptyQ isMatch visKids : Bool) : Bool := emptyQ || isMatch || visKids
def tvExpanded (emptyQ visKids : Bool) : Bool := visKids && !emptyQ

theorem tree_view_filter_expanded_implies_visible_and_empty_norm (e m k : Bool) :
    (tvExpanded e k = true → tvVisible e m k = true) ∧
    tvVisible true m k = true ∧
    tvExpanded true k = false := by
  cases e <;> cases m <;> cases k <;> decide

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.TreeView
