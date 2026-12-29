/-!
  # FerroLean.Src.Windows.FerroUIUwp.Root

  Formal invariants for the Xbox / Windows UWP `CoreWindow` host (`src/Windows/FerroUI.Uwp`):
  - DXGI `CoreWindow` pixel dimension clamping (`[1, 16384]`),
  - GPU resource cache budget scaling (`limit / 16`),
  - Threadpool relative timer due-time non-positivity (`-10000 * max(0, delay)`),
  - Gamepad virtual key classification (`195..=218`) with View shutdown & A-repeat drop,
  - WinRT `CoreTextRange` ordering (`0 ≤ lo ≤ hi ≤ len`).
-/

namespace FerroLean.Src.Windows.FerroUIUwp.Root

/-- Clamps a computed physical pixel side into the valid DXGI `CoreWindow` range `[1, 16384]`. -/
def uwpClampPixelSide (pixels : Int) : Int :=
  if pixels ≥ 1 then min pixels 16384 else 1

theorem uwp_pixel_size_clamped_bounds (w h : Int) :
    let cw := uwpClampPixelSide w
    let ch := uwpClampPixelSide h
    1 ≤ cw ∧ cw ≤ 16384 ∧ 1 ≤ ch ∧ ch ≤ 16384 := by
  unfold uwpClampPixelSide
  omega

/-- Suggested Skia GPU resource cache budget: `limit / 16` when positive, else `none`. -/
def uwpSuggestedGpuCacheBytes (limit : Nat) : Option Nat :=
  let cache := limit / 16
  if cache > 0 then some cache else none

theorem uwp_suggested_gpu_cache_bounds (limit : Nat) :
    (limit < 16 → uwpSuggestedGpuCacheBytes limit = none) ∧
    (limit ≥ 16 → ∃ c, uwpSuggestedGpuCacheBytes limit = some c ∧ 0 < c ∧ c ≤ limit) := by
  constructor
  · intro hlt
    unfold uwpSuggestedGpuCacheBytes
    have h0 : limit / 16 = 0 := Nat.div_eq_of_lt hlt
    simp [h0]
  · intro hge
    unfold uwpSuggestedGpuCacheBytes
    have hpos : 0 < limit / 16 := Nat.div_pos hge (by decide)
    have hle : limit / 16 ≤ limit := Nat.div_le_self limit 16
    exact ⟨limit / 16, by simp [hpos], hpos, hle⟩

/-- Relative due time in 100 ns units for `SetThreadpoolTimer`: `-10000 * max(0, delayMs)`. -/
def uwpRelativeDueTime (delayMs : Int) : Int :=
  -(max 0 delayMs * 10000)

theorem uwp_relative_due_time_nonpositive (delayMs : Int) :
    uwpRelativeDueTime delayMs ≤ 0 ∧
    (delayMs ≤ 0 → uwpRelativeDueTime delayMs = 0) := by
  unfold uwpRelativeDueTime
  omega

/-- Outcome class of a `CoreWindow` gamepad virtual key (`195..=218`). -/
inductive UwpGamepadAction where
  | shutdown
  | dropRepeat
  | frameworkKey
  | ignore
  deriving DecidableEq, Repr

/-- Classifies a WinRT `VirtualKey` inside the gamepad block (`195..=218`). -/
def uwpClassifyGamepadVk (vk : Int) (isRepeat : Bool) : UwpGamepadAction :=
  if vk == 208 then
    .shutdown
  else if vk == 195 && isRepeat then
    .dropRepeat
  else if (195 ≤ vk && vk ≤ 200) || (203 ≤ vk && vk ≤ 207) || (211 ≤ vk && vk ≤ 214) then
    .frameworkKey
  else
    .ignore

theorem uwp_gamepad_vk_partition (isRepeat : Bool) :
    uwpClassifyGamepadVk 208 isRepeat = .shutdown ∧
    uwpClassifyGamepadVk 195 true = .dropRepeat ∧
    uwpClassifyGamepadVk 195 false = .frameworkKey ∧
    uwpClassifyGamepadVk 203 true = .frameworkKey ∧
    uwpClassifyGamepadVk 201 false = .ignore := by
  cases isRepeat <;> decide

/-- Normalizes a directed FerroUI selection into an ordered, in-bounds WinRT `CoreTextRange`. -/
def uwpNormalizeCoreTextRange (startPos endPos textLen : Int) : Int × Int :=
  let len := max 0 textLen
  let s := min (max 0 startPos) len
  let e := min (max 0 endPos) len
  (min s e, max s e)

theorem uwp_core_text_range_ordered (startPos endPos textLen : Int) :
    let (lo, hi) := uwpNormalizeCoreTextRange startPos endPos textLen
    0 ≤ lo ∧ lo ≤ hi ∧ hi ≤ max 0 textLen := by
  dsimp only [uwpNormalizeCoreTextRange]
  omega

end FerroLean.Src.Windows.FerroUIUwp.Root
