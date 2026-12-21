/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ViewModel
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ViewModel

def incProp (ok : Bool) (d v : Int) : Int := if ok then v + d else v

theorem increment_vm_property_additive_group_and_gate (d1 d2 v : Int) :
    incProp false d1 v = v ∧
    incProp true 0 v = v ∧
    incProp true d2 (incProp true d1 v) = incProp true (d1 + d2) v ∧
    incProp true (-d1) (incProp true d1 v) = v := by
  refine ⟨rfl, ?_, ?_, ?_⟩ <;> simp [incProp] <;> omega

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.ViewModel
