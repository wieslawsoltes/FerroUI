/-!
  # src/Headless/FerroUI.Headless :: `headless_clock.rs` (#2042)

  The manual clock of the headless platform: a `u64` count of nanoseconds that only
  `advance` moves (saturating at `u64::MAX`), read through `manual_time` only once the manual
  clock is in use.
-/

namespace FerroLean.Src.Headless.FerroUI.Headless.HeadlessClockP16

/-- `u64::MAX`, the ceiling of `NANOS`. -/
def u64Max : Nat := 18446744073709551615

/-- `advance`: `nanos.saturating_add(by)` on the `u64` count (`step` is `by`, already clamped to `u64::MAX`). -/
def advance (nanos step : Nat) : Nat := min (nanos + step) u64Max

/-- `manual_time`: the count when the manual clock is in use, `None` otherwise. -/
def manualTime (manual : Bool) (nanos : Nat) : Option Nat := if manual then some nanos else none

/-- `src/Headless/FerroUI.Headless/headless_clock.rs` (L31-L35): the manual clock never goes back
    and never passes `u64::MAX`; advancing by zero keeps it; two advances are one advance by their
    sum (saturation is associative), so the same steps give the same time on every run. -/
theorem headless_clock_advance_monotone_saturating (nanos a b : Nat) (h : nanos ≤ u64Max) :
    nanos ≤ advance nanos a ∧
    advance nanos a ≤ u64Max ∧
    advance nanos 0 = nanos ∧
    advance (advance nanos a) b = advance nanos (a + b) := by
  unfold advance
  refine ⟨by omega, by omega, by omega, by omega⟩

/-- `src/Headless/FerroUI.Headless/headless_clock.rs` (L21-L29): the time is read only from a
    manual clock; with the clock of the machine there is none (the C ABI then reports
    `FERRO_INVALID_STATE`), and turning the manual clock on exposes the count unchanged. -/
theorem headless_clock_manual_time_gated (nanos : Nat) :
    manualTime false nanos = none ∧ manualTime true nanos = some nanos := by
  simp [manualTime]

end FerroLean.Src.Headless.FerroUI.Headless.HeadlessClockP16
