import FerroLean.Core.Models.UnicodeBidiAndBreaking

/-!
  # FerroLean.Src.FerroUIControls.Utils
-/

namespace FerroLean.Src.FerroUIControls.Utils
open FerroLean.Core.Models.UnicodeBidiAndBreaking

/-- `while states.len() > limit { states.pop_front(); }` modeled as `xs.drop (xs.length - limit)`. -/
def evictToLimit {α : Type} (xs : List α) (limit : Nat) : List α :=
  xs.drop (xs.length - limit)

theorem evict_to_limit_bounded {α : Type} (xs : List α) (limit : Nat) :
    (evictToLimit xs limit).length ≤ limit := by
  unfold evictToLimit
  rw [List.length_drop]
  omega



/-- Models realized contiguous index window `[first, first + len)` (`len > 0`).
    For `items_replaced(index, count)` replacing `[index, index + count)`:
    - Relative start `relStart = index - first`, relative end `relEnd = min (index + count - first) len`.
    - BUGGY (`realized_stack_elements.rs:335`): skips replacement whenever `relStart < 0`!
    - FIXED: clamps `start = max relStart 0`, replacing `[start, relEnd)` iff `start < relEnd`! -/
def itemsReplacedBuggyRange (first len index count : Int) : Int × Int :=
  let s := index - first
  let e := min (index + count - first) len
  if s ≥ 0 ∧ e > s then (s, e) else (0, 0)

def itemsReplacedFixedRange (first len index count : Int) : Int × Int :=
  let s := max (index - first) 0
  let e := min (index + count - first) len
  if e > s then (s, e) else (0, 0)

/-- **CRITICAL BUG B6 WITNESS (`realized_stack_elements.rs:335`)**:
    Realized `[5..10)` (`first = 5, len = 5`), replace `[3..7)` (`index = 3, count = 4`):
    items `5, 6` (local slots `[0..2)`) MUST be replaced, yet buggy code returns empty `(0, 0)`! -/
theorem realized_stack_items_replaced_bug_witness :
    itemsReplacedBuggyRange 5 5 3 4 = (0, 0) ∧
    itemsReplacedFixedRange 5 5 3 4 = (0, 2) := by decide

/-- **Universal Completeness of Fixed `items_replaced`**:
    An item `i ∈ [first, first + len)` falls inside the replaced local range iff
    `i ∈ [index, index + count)`! -/
theorem realized_stack_items_replaced_fixed_exact
    (first len index count i : Int)
    (hlen : len ≥ 0) (hi1 : first ≤ i) (hi2 : i < first + len) :
    let (s, e) := itemsReplacedFixedRange first len index count
    (s ≤ i - first ∧ i - first < e) ↔ (index ≤ i ∧ i < index + count) := by
  simp only [itemsReplacedFixedRange]
  split <;> omega

end FerroLean.Src.FerroUIControls.Utils
