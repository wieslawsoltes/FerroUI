/-!
  # FerroLean.Src.Windows.FerroUIWinUI.Interop
-/

namespace FerroLean.Src.Windows.FerroUIWinUI.Interop

def normalizeErrHr (code : Int) : Int :=
  if code < 0 then code else -2147467259

def completeOnce (slot : Option Nat) : Option Nat × Option Nat := (slot, none)

theorem winui_async_operation_oneshot_and_failure_hresult_neg (code : Int) (slot : Option Nat) :
    normalizeErrHr code < 0 ∧
    (completeOnce (completeOnce slot).2).1 = none := by
  unfold normalizeErrHr completeOnce
  refine ⟨?_, rfl⟩
  split <;> omega

end FerroLean.Src.Windows.FerroUIWinUI.Interop
