/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.System
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.System

inductive NetSt | any | online | offline deriving DecidableEq

def matchNet (s : NetSt) (avail : Bool) : Bool :=
  match s with | .any => true | .online => avail | .offline => !avail

def fireNet (listening : Bool) (s : NetSt) (avail : Bool) : Bool :=
  listening && matchNet s avail

theorem network_status_trigger_online_offline_complement_and_gate (s : NetSt) (b : Bool) :
    matchNet .online b = !(matchNet .offline b) ∧
    matchNet .any b = true ∧
    fireNet false s b = false := by
  cases s <;> cases b <;> decide

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.System
