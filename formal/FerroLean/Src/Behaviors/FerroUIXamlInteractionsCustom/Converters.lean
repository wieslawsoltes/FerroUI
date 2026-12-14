/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Converters
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Converters

inductive PtrEvt | delta | wheel | pressed | other deriving DecidableEq
inductive ConvOut | pair | unset deriving DecidableEq

def convPtr (e : PtrEvt) (hasVis : Bool) : ConvOut :=
  match e with
  | .delta | .wheel => .pair
  | .pressed => if hasVis then .pair else .unset
  | .other => .unset

def convBack (_x : ConvOut) : ConvOut := .unset

theorem pointer_args_converter_total_and_one_way_unset (hasVis : Bool) (x : ConvOut) :
    convPtr .delta hasVis = .pair ∧
    convPtr .wheel hasVis = .pair ∧
    convPtr .pressed false = .unset ∧
    convBack x = .unset := by
  cases hasVis <;> cases x <;> decide

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Converters
