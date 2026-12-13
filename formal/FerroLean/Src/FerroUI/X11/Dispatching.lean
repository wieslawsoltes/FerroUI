/-!
  # FerroLean.Src.FerroUI.X11.Dispatching
-/

namespace FerroLean.X11.Dispatching

def dispatchX11 (filtered isGeneric gotData hooked : Bool) : Bool × Bool × Bool :=
  if filtered then (false, false, false)
  else
    let acquired := isGeneric && gotData
    let freed := acquired
    let routed := !hooked
    (acquired, freed, routed)

theorem x11_event_dispatcher_cookie_raii_and_hook_gate (f g d h : Bool) :
    let (acq, freed, routed) := dispatchX11 f g d h
    acq = freed ∧
    (f = true → acq = false ∧ routed = false) ∧
    (h = true → routed = false) := by
  cases f <;> cases g <;> cases d <;> cases h <;> decide

end FerroLean.X11.Dispatching
