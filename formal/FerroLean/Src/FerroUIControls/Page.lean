/-!
  # FerroLean.Src.FerroUIControls.Page
-/

namespace FerroLean.Src.FerroUIControls.Page

def coerceCarouselIdx (idx count : Int) : Int :=
  if count ≤ 0 then idx else min (count - 1) (max 0 idx)

theorem carousel_coerce_index_in_bounds_and_idempotent (idx count : Int) :
    coerceCarouselIdx (coerceCarouselIdx idx count) count = coerceCarouselIdx idx count ∧
    (0 < count → 0 ≤ coerceCarouselIdx idx count ∧ coerceCarouselIdx idx count < count) := by
  unfold coerceCarouselIdx
  constructor
  · split <;> omega
  · intro hc; split <;> omega

end FerroLean.Src.FerroUIControls.Page
