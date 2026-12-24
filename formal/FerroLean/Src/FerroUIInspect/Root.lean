import FerroLean.Core.Models.LayoutCore
import FerroLean.Core.Models.UnicodeBidiAndBreaking

/-!
  # FerroLean.Src.FerroUIInspect.Root
-/

namespace FerroLean.Src.FerroUIInspect.Root
open FerroLean.Core.Models.LayoutCore
open FerroLean.Core.Models.UnicodeBidiAndBreaking

/-- Integer-scaled WCAG 2.1 relative luminance (`10000`-scaled coefficients summing to `10000`). -/
def wcagLuminanceScaled (rLin gLin bLin : Nat) : Nat :=
  2126 * rLin + 7152 * gLin + 722 * bLin

/-- Scaled WCAG contrast numerator `(max L1 L2) + 500` and denominator `(min L1 L2) + 500`
    (for `L1, L2 ∈ [0, 10000]`, representing `[0.0, 1.0]` with `+0.05 = +500`). -/
def wcagContrastPair (l1 l2 : Nat) : Nat × Nat :=
  (max l1 l2 + 500, min l1 l2 + 500)

/-- Law 20: WCAG 2.1 relative luminance stays inside `[0, 10000 * M]` (`0` at black, `10000 * M` at white),
    and contrast ratio `num / den` is symmetric, equals `1` on equal luminances, and satisfies exact
    bounds `1 ≤ num / den ≤ 21` (`den ≤ num ≤ 21 * den`) for all `L1, L2 ∈ [0, 10000]`. -/
theorem inspect_wcag_luminance_and_contrast_bounds (r g b l1 l2 : Nat)
    (hr : r ≤ 1) (hg : g ≤ 1) (hb : b ≤ 1) (h1 : l1 ≤ 10000) (h2 : l2 ≤ 10000) :
    wcagLuminanceScaled 0 0 0 = 0 ∧
    wcagLuminanceScaled 1 1 1 = 10000 ∧
    wcagLuminanceScaled r g b ≤ 10000 ∧
    wcagContrastPair l1 l2 = wcagContrastPair l2 l1 ∧
    (wcagContrastPair l1 l1).1 = (wcagContrastPair l1 l1).2 ∧
    (wcagContrastPair l1 l2).2 ≤ (wcagContrastPair l1 l2).1 ∧
    (wcagContrastPair l1 l2).1 ≤ 21 * (wcagContrastPair l1 l2).2 := by
  unfold wcagLuminanceScaled wcagContrastPair
  refine ⟨by decide, by decide, by omega, ?_, by simp, by omega, by omega⟩
  have hmax : max l1 l2 = max l2 l1 := Nat.max_comm l1 l2
  have hmin : min l1 l2 = min l2 l1 := Nat.min_comm l1 l2
  rw [hmax, hmin]

/-- Fixed `FerroUI.Inspect` schema union `"type": [...]` validator (fixes BUG 4 in `schema.rs`!):
    accepts value iff at least one allowed type in the union matches AND string length `≤ 65536`! -/
def inspectMaxStringBytes : Nat := 65536

def inspectUnionTypeAllows (allowedTypes : List Nat) (valType strLen : Nat) : Bool :=
  allowedTypes.contains valType && (valType != 3 || strLen ≤ inspectMaxStringBytes)

theorem inspect_union_schema_blocks_object_and_oversize_string :
    -- Allowed: [0=bool, 1=num, 3=str, 4=null]; object=5 rejected; str len 500000 rejected
    inspectUnionTypeAllows [0, 1, 3, 4] 5 0 = false ∧
    inspectUnionTypeAllows [0, 1, 3, 4] 3 500000 = false ∧
    inspectUnionTypeAllows [0, 1, 3, 4] 3 1024 = true := by
  decide

end FerroLean.Src.FerroUIInspect.Root
