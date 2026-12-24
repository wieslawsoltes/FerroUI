import FerroLean.Core.Models.HitTestAndPointer
import FerroLean.Core.Models.LayoutPanels
import FerroLean.Core.Models.UnicodeBidiAndBreaking
import FerroLean.Core.Models.ValueStore
import FerroLean.Src.FerroUIControls.RootPart01

/-!
  # FerroLean.Src.FerroUIControls.RootPart02
-/

namespace FerroLean.Src.FerroUIControls.RootPart02
open FerroLean.Core.Models.HitTestAndPointer
open FerroLean.Core.Models.LayoutPanels
open FerroLean.Core.Models.UnicodeBidiAndBreaking
open FerroLean.Core.Models.ValueStore
open FerroLean.Src.FerroUIControls.RootPart01

def sumHeadroom (xs : List (Nat × Nat)) : Nat :=
  xs.foldl (fun acc p => acc + (p.2 - p.1)) 0

private theorem foldl_add_shift (init : Nat) (xs : List (Nat × Nat)) (f : Nat × Nat → Nat) :
    xs.foldl (fun acc p => acc + f p) init = init + xs.foldl (fun acc p => acc + f p) 0 := by
  induction xs generalizing init with
  | nil => simp
  | cons x xs ih =>
    simp only [List.foldl]
    rw [ih (init + f x), ih (0 + f x)]
    omega

/-- **Span Distribution Exact Conservation Theorem**:
    `sumSizes updated + remainder = sumSizes xs + delta`! No pixels are ever created or lost! -/
theorem distribute_span_conserves_total (xs : List (Nat × Nat)) (delta : Nat) :
    let res := distributeSpan xs delta
    sumSizes res.1 + res.2 = sumSizes xs + delta := by
  induction xs generalizing delta with
  | nil => simp [distributeSpan, sumSizes]
  | cons p rest ih =>
    rcases p with ⟨sz, cap⟩
    simp only [distributeSpan, sumSizes, List.foldl]
    rw [foldl_add_shift (0 + (sz + min delta (cap - sz))) _ _,
        foldl_add_shift (0 + sz) rest _]
    have hrec := ih (delta - min delta (cap - sz))
    simp only [sumSizes] at hrec
    omega

/-- When total headroom covers `delta`, `distributeSpan` leaves ZERO remainder
    (proving `debug_assert!(is_zero(size_to_distribute))` in `grid.rs:1765`!). -/
theorem distribute_span_zero_remainder (xs : List (Nat × Nat)) (delta : Nat)
    (hcap : delta ≤ sumHeadroom xs) :
    (distributeSpan xs delta).2 = 0 := by
  induction xs generalizing delta with
  | nil =>
    simp [sumHeadroom] at hcap
    simp [distributeSpan, hcap]
  | cons p rest ih =>
    rcases p with ⟨sz, cap⟩
    simp only [distributeSpan]
    simp only [sumHeadroom, List.foldl] at hcap
    rw [foldl_add_shift (0 + (cap - sz)) rest _] at hcap
    apply ih
    simp only [sumHeadroom]
    omega

/-- **Exact Integer Proportional Star Allocation** (models Phase 4 of WPF 4.7
    `resolve_star_max_discrepancy` / `set_final_size_max_discrepancy` in `grid.rs:2160-2215`):
    allocates `avail` proportionally across weights `ws` using running remainder
    `alloc_i = (remAvail * w_i) / remWeight`, guaranteeing exact budget conservation! -/
def allocateStarsAux : List Nat → Nat → Nat → List Nat
  | [], _, _ => []
  | w :: ws, remAvail, remWeight =>
    let alloc := if remWeight == 0 then 0 else (remAvail * w) / remWeight
    alloc :: allocateStarsAux ws (remAvail - alloc) (remWeight - w)

def listSum : List Nat → Nat
  | [] => 0
  | x :: xs => x + listSum xs

def allocateStars (ws : List Nat) (avail : Nat) : List Nat :=
  allocateStarsAux ws avail (listSum ws)

private theorem allocate_stars_aux_sum (ws : List Nat) (remAvail : Nat)
    (hpos : 0 < listSum ws) :
    listSum (allocateStarsAux ws remAvail (listSum ws)) = remAvail := by
  induction ws generalizing remAvail with
  | nil => simp [listSum] at hpos
  | cons w ws ih =>
    simp only [allocateStarsAux, listSum]
    have hsum_pos : 0 < w + listSum ws := by simpa [listSum] using hpos
    have hne : (w + listSum ws == 0) = false := by simp; omega
    simp only [hne, Bool.false_eq_true, ↓reduceIte]
    have hle : (remAvail * w) / (w + listSum ws) ≤ remAvail :=
      div_mul_le_self remAvail w (w + listSum ws) (Nat.le_add_right w _) hsum_pos
    have hsub : w + listSum ws - w = listSum ws := by omega
    rw [hsub]
    by_cases hws_zero : listSum ws = 0
    · have hw_pos : 0 < w := by omega
      have hdiv : (remAvail * w) / (w + listSum ws) = remAvail := by
        rw [hws_zero, Nat.add_zero, Nat.mul_div_cancel _ hw_pos]
      have hall_zero : ∀ l : List Nat, listSum l = 0 → ∀ a, listSum (allocateStarsAux l a 0) = 0 := by
        intro l hl a
        induction l generalizing a with
        | nil => rfl
        | cons x xs ihx =>
          simp only [listSum] at hl
          simp only [allocateStarsAux, beq_self_eq_true, ↓reduceIte, listSum, Nat.zero_add,
                     Nat.sub_zero, Nat.zero_sub]
          exact ihx (by omega) a
      rw [hdiv, hws_zero, hall_zero ws hws_zero]
      omega
    · have hpos' : 0 < listSum ws := by omega
      have hrec := ih (remAvail - (remAvail * w) / (w + listSum ws)) hpos'
      rw [hrec]
      omega

/-- **WPF 4.7 Star Allocation Exact Budget Conservation Theorem**:
    Whenever the total star weight is positive (`0 < listSum ws`), the sum of all
    star allocations equals `avail` EXACTLY (zero pixel loss, zero overflow)! -/
theorem allocate_stars_conserves_budget (ws : List Nat) (avail : Nat) (hpos : 0 < listSum ws) :
    listSum (allocateStars ws avail) = avail :=
  allocate_stars_aux_sum ws avail hpos

/-- `allocateStars` preserves exact column/row count. -/
theorem allocate_stars_length (ws : List Nat) (avail : Nat) :
    (allocateStars ws avail).length = ws.length := by
  unfold allocateStars
  suffices ∀ (l : List Nat) (a r : Nat), (allocateStarsAux l a r).length = l.length from this ws avail _
  intro l
  induction l with
  | nil => intro a r; rfl
  | cons w ws ih => intro a r; simp [allocateStarsAux, ih]



/-- `TextBox::select_word` specification (`text_box.rs:2575-2597`):
    when `isPassword = true`, ALWAYS returns `(0, textLen)` immediately without inspecting
    or exposing unmasked word boundaries! -/
def selectWordRange (isPassword : Bool) (textLen wordStart wordEnd : Nat) : Nat × Nat :=
  if isPassword then (0, textLen) else (wordStart, wordEnd)

theorem password_select_word_isolates_secret (textLen ws1 we1 ws2 we2 : Nat) :
    selectWordRange true textLen ws1 we1 = (0, textLen) ∧
    selectWordRange true textLen ws1 we1 = selectWordRange true textLen ws2 we2 :=
  ⟨rfl, rfl⟩

/-- Surrogate-safe `max_length` UTF-16 truncation (`text_box.rs:2351-2355`):
    if truncating at `len` leaves a lone high surrogate at index `len - 1`, step back to `len - 1`. -/
def truncateUtf16Safe (len : Nat) (endsWithHighSurrogate : Bool) : Nat :=
  if len > 0 && endsWithHighSurrogate then len - 1 else len

theorem max_length_truncate_bounded (len : Nat) (isHigh : Bool) :
    truncateUtf16Safe len isHigh ≤ len := by
  unfold truncateUtf16Safe
  split <;> omega



/-- Exact integer model of `ScrollViewer::coerce_offset(extent, viewport, value)` (`scroll_viewer.rs:1113-1138`). -/
def scrollMaxOffset (extent viewport : Int) : Int :=
  max (extent - viewport) 0

def coerceOffset (extent viewport value : Int) : Int :=
  min (max value 0) (scrollMaxOffset extent viewport)

theorem coerce_offset_bounds (extent viewport value : Int) :
    0 ≤ coerceOffset extent viewport value ∧
    coerceOffset extent viewport value ≤ scrollMaxOffset extent viewport := by
  unfold coerceOffset scrollMaxOffset; omega

theorem coerce_offset_idempotent (extent viewport value : Int) :
    coerceOffset extent viewport (coerceOffset extent viewport value) =
    coerceOffset extent viewport value := by
  unfold coerceOffset scrollMaxOffset; omega

theorem coerce_offset_degenerate_extent (extent viewport value : Int) (h : extent ≤ viewport) :
    coerceOffset extent viewport value = 0 := by
  unfold coerceOffset scrollMaxOffset; omega

theorem coerce_offset_monotone (extent viewport v1 v2 : Int) (h : v1 ≤ v2) :
    coerceOffset extent viewport v1 ≤ coerceOffset extent viewport v2 := by
  unfold coerceOffset scrollMaxOffset; omega

/-- Models `calculate_extended_viewport` (`virtualizing_stack_panel.rs:1802-1849`):
    Expands `[vpStart, vpEnd] ⊆ [0, bounds]` by `buffer` on each side, redistributing
    any unused overhang from one end to the opposite end, clamped to `[0, bounds]`! -/
def extendedViewport (vpStart vpEnd bounds buffer : Int) : Int × Int :=
  let rawStart := vpStart - buffer
  let rawEnd := vpEnd + buffer
  let extraRight := max (-rawStart) 0
  let extraLeft := max (rawEnd - bounds) 0
  let extStart := max (rawStart - extraLeft) 0
  let extEnd := min (rawEnd + extraRight) bounds
  (extStart, extEnd)

end FerroLean.Src.FerroUIControls.RootPart02
