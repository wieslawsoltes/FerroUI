/-!
  # FerroLean.Src.Browser.FerroUIBrowserBrotli.Root
-/

namespace FerroLean.Src.Browser.FerroUIBrowserBrotli.Root

/-- `Browser.Brotli` streaming decoder: once `done = true`, empty input succeeds (`1`),
    any trailing non-empty input is strictly rejected (`0 = RESULT_FAILURE`)! -/
def brotliDoneStep (done : Bool) (inputLen : Nat) : Nat :=
  if done then (if inputLen == 0 then 1 else 0) else 2

theorem browser_brotli_rejects_trailing_bytes (n : Nat) (hPos : n > 0) :
    brotliDoneStep true 0 = 1 ∧ brotliDoneStep true n = 0 := by
  unfold brotliDoneStep
  have hNe : (n == 0) = false := by
    cases n with
    | zero => omega
    | succ _ => rfl
  simp [hNe]

end FerroLean.Src.Browser.FerroUIBrowserBrotli.Root
