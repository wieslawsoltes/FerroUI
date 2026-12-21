/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractivity.Templates
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractivity.Templates

def buildTmpl (content : Option Nat) (load : Nat → Option Nat) : Option Nat :=
  content.bind load

theorem behavior_collection_template_none_builds_none (load : Nat → Option Nat) :
    buildTmpl none load = none := by
  rfl

end FerroLean.Src.Behaviors.FerroUIXamlInteractivity.Templates
