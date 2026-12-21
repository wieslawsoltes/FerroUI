/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractivity.StyledElement
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractivity.StyledElement

def detachLogical (_p _tp : Option Nat) : Option Nat × Option Nat := (none, none)

theorem styled_element_logical_detach_clears_parent_and_template (p tp : Option Nat) :
    detachLogical p tp = (none, none) := by
  rfl

end FerroLean.Src.Behaviors.FerroUIXamlInteractivity.StyledElement
