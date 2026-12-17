import FerroLean.Core.Models.HitTestAndPointer
import FerroLean.Src.FerroUIBase.LayoutPart01

/-!
  # FerroLean.Src.FerroUIBase.LayoutPart02
-/

namespace FerroLean.Src.FerroUIBase.LayoutPart02
open FerroLean.Core.Models.HitTestAndPointer
open FerroLean.Src.FerroUIBase.LayoutPart01

theorem align_offset_within_bounds (align : Alignment) (avail size : Int)
    (_hs : 0 ≤ size) (hfit : size ≤ avail) :
    0 ≤ alignOffset align avail size ∧ alignOffset align avail size + size ≤ avail := by
  cases align <;> simp [alignOffset] <;> omega

theorem align_offset_exact_fit_zero (align : Alignment) (avail : Int) :
    alignOffset align avail avail = 0 := by
  cases align <;> simp [alignOffset]

/-- Exact integer pixel-grid ceiling rounding (`LayoutHelper::round_layout_size_up` at DPI scale `s > 0`):
    rounds `x` up to the smallest multiple of `s` (no subpixel clipping!). -/
def roundUpToPixelGrid (x step : Nat) : Nat :=
  if step == 0 then x else ((x + step - 1) / step) * step

theorem round_up_to_pixel_grid_ge (x step : Nat) (hs : step > 0) :
    x ≤ roundUpToPixelGrid x step := by
  have hne : (step == 0) = false := by simp; omega
  simp only [roundUpToPixelGrid, hne, Bool.false_eq_true, ↓reduceIte]
  have hmod := Nat.div_add_mod (x + step - 1) step
  have hlt : (x + step - 1) % step < step := Nat.mod_lt _ hs
  have hmul : ((x + step - 1) / step) * step = step * ((x + step - 1) / step) := Nat.mul_comm _ _
  omega

theorem round_up_to_pixel_grid_monotone (x y step : Nat) (hxy : x ≤ y) :
    roundUpToPixelGrid x step ≤ roundUpToPixelGrid y step := by
  unfold roundUpToPixelGrid
  by_cases hs : (step == 0) = true
  · simp [hs, hxy]
  · simp only [hs, Bool.false_eq_true, ↓reduceIte]
    have hstep : step > 0 := by simp at hs; omega
    have h1 : x + step - 1 ≤ y + step - 1 := by omega
    have hdiv : (x + step - 1) / step ≤ (y + step - 1) / step := by
      apply Nat.le_of_not_lt
      intro hgt
      have hge : (y + step - 1) / step + 1 ≤ (x + step - 1) / step := hgt
      have hmul := Nat.mul_le_mul_left step hge
      rw [Nat.mul_succ] at hmul
      have hda := Nat.div_add_mod (x + step - 1) step
      have hdb := Nat.div_add_mod (y + step - 1) step
      have hlt := Nat.mod_lt (y + step - 1) hstep
      omega
    exact Nat.mul_le_mul_right step hdiv

structure QueueItem where
  active       : Bool
  enqueueCount : Nat
  deriving Repr, DecidableEq

def enqueueItem (item : QueueItem) (maxPasses : Nat) : QueueItem × Bool :=
  if item.active then
    (item, false)
  else if item.enqueueCount ≥ maxPasses then
    (item, false)
  else
    ({ active := true, enqueueCount := item.enqueueCount + 1 }, true)

def dequeueItem (item : QueueItem) : QueueItem :=
  { item with active := false }

theorem enqueue_item_bounded (item : QueueItem) (maxPasses : Nat)
    (h : item.enqueueCount ≤ maxPasses) :
    (enqueueItem item maxPasses).1.enqueueCount ≤ maxPasses := by
  unfold enqueueItem
  split
  · exact h
  · split
    · exact h
    · simp; omega

theorem enqueue_item_deduplicates_active (item : QueueItem) (maxPasses : Nat)
    (h : item.active = true) :
    enqueueItem item maxPasses = (item, false) := by
  simp [enqueueItem, h]

theorem enqueue_item_accepted_strictly_increases (item : QueueItem) (maxPasses : Nat)
    (h : (enqueueItem item maxPasses).2 = true) :
    item.enqueueCount < (enqueueItem item maxPasses).1.enqueueCount ∧
    (enqueueItem item maxPasses).1.enqueueCount ≤ maxPasses := by
  unfold enqueueItem at h ⊢
  by_cases ha : item.active = true
  · simp [ha] at h
  · by_cases hm : item.enqueueCount ≥ maxPasses
    · simp [ha, hm] at h
    · simp only [ha, hm, Bool.false_eq_true, ↓reduceIte]
      omega

end FerroLean.Src.FerroUIBase.LayoutPart02
