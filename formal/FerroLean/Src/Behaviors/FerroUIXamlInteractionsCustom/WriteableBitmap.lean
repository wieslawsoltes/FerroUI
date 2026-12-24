/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.WriteableBitmap
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.WriteableBitmap

def startTimer (running : Bool) : Bool := if running then true else true
def stopTimer (_running : Bool) : Bool := false
def clampMs (ms : Int) : Int := max ms 0

theorem writeable_bitmap_timer_nonneg_clamp_and_idempotent (r : Bool) (ms : Int) :
    startTimer (startTimer r) = startTimer r ∧
    stopTimer (stopTimer r) = false ∧
    0 ≤ clampMs ms := by
  unfold startTimer stopTimer clampMs
  cases r <;> simp <;> omega

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.WriteableBitmap
