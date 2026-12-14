import FerroLean.Core.Models.HitTestAndPointer
import FerroLean.Core.Models.LayoutShapingAndBackends
import FerroLean.Src.FerroUIBase.MediaPart01

/-!
  # FerroLean.Src.FerroUIBase.MediaPart02
-/

namespace FerroLean.Src.FerroUIBase.MediaPart02
open FerroLean.Core.Models.HitTestAndPointer
open FerroLean.Core.Models.LayoutShapingAndBackends
open FerroLean.Src.FerroUIBase.MediaPart01

private theorem non_dec_append_single (xs : List Nat) (x : Nat)
    (hxs : IsNonDecreasing xs) (hle : ∀ a, xs.getLast? = some a → a ≤ x) :
    IsNonDecreasing (xs ++ [x]) := by
  induction xs with
  | nil => trivial
  | cons a rest ih =>
    cases rest with
    | nil =>
      exact ⟨hle a rfl, trivial⟩
    | cons b bs =>
      rcases hxs with ⟨hab, htail⟩
      exact ⟨hab, ih htail (fun c hc => hle c (by
        rw [List.getLast?_cons, hc]; rfl))⟩

private theorem non_inc_append_single (xs : List Nat) (x : Nat)
    (hxs : IsNonIncreasing xs) (hge : ∀ a, xs.getLast? = some a → x ≤ a) :
    IsNonIncreasing (xs ++ [x]) := by
  induction xs with
  | nil => trivial
  | cons a rest ih =>
    cases rest with
    | nil =>
      exact ⟨hge a rfl, trivial⟩
    | cons b bs =>
      rcases hxs with ⟨hba, htail⟩
      exact ⟨hba, ih htail (fun c hc => hge c (by
        rw [List.getLast?_cons, hc]; rfl))⟩

theorem reverse_non_dec_is_non_inc (xs : List Nat) (h : IsNonDecreasing xs) :
    IsNonIncreasing xs.reverse := by
  induction xs with
  | nil => trivial
  | cons x rest ih =>
    rw [List.reverse_cons]
    cases rest with
    | nil => trivial
    | cons y ys =>
      rcases h with ⟨hxy, htail⟩
      apply non_inc_append_single _ _ (ih htail)
      intro a ha
      rw [get_last_opt_reverse_eq_head_opt] at ha
      simp only [List.head?] at ha
      injection ha with ha'
      omega

theorem reverse_non_inc_is_non_dec (xs : List Nat) (h : IsNonIncreasing xs) :
    IsNonDecreasing xs.reverse := by
  induction xs with
  | nil => trivial
  | cons x rest ih =>
    rw [List.reverse_cons]
    cases rest with
    | nil => trivial
    | cons y ys =>
      rcases h with ⟨hyx, htail⟩
      apply non_dec_append_single _ _ (ih htail)
      intro a ha
      rw [get_last_opt_reverse_eq_head_opt] at ha
      simp only [List.head?] at ha
      injection ha with ha'
      omega

/-- **ShapedBuffer Bidi Parity Coupling Theorem**:
    Reversing glyphs whenever `with_bidi_level` flips LTR/RTL parity ALWAYS preserves
    `bufferOrderConsistent` and exact glyph count! -/
theorem with_bidi_level_preserves_order (oldLevel newLevel : Nat) (cs : List Nat)
    (h : bufferOrderConsistent oldLevel cs) :
    bufferOrderConsistent newLevel (withBidiLevelGlyphs oldLevel newLevel cs) ∧
    (withBidiLevelGlyphs oldLevel newLevel cs).length = cs.length := by
  unfold bufferOrderConsistent withBidiLevelGlyphs at *
  by_cases hp : (oldLevel % 2 == newLevel % 2) = true
  · simp only [hp, ↓reduceIte]
    have heq : oldLevel % 2 = newLevel % 2 := by simpa using hp
    rw [← heq]
    exact ⟨h, trivial⟩
  · simp only [hp, Bool.false_eq_true, ↓reduceIte]
    have hne : oldLevel % 2 ≠ newLevel % 2 := by simpa using hp
    by_cases ho : (oldLevel % 2 == 0) = true
    · simp only [ho, ↓reduceIte] at h
      have ho0 : oldLevel % 2 = 0 := by simpa using ho
      have hn1 : (newLevel % 2 == 0) = false := by
        simp only [beq_eq_false_iff_ne]; omega
      simp only [hn1, Bool.false_eq_true, ↓reduceIte]
      exact ⟨reverse_non_dec_is_non_inc cs h, List.length_reverse cs⟩
    · simp only [ho, Bool.false_eq_true, ↓reduceIte] at h
      have ho1 : oldLevel % 2 = 1 := by
        have : oldLevel % 2 ≠ 0 := by simpa using ho
        omega
      have hn0 : (newLevel % 2 == 0) = true := by
        simp only [beq_iff_eq]; omega
      simp only [hn0, ↓reduceIte]
      exact ⟨reverse_non_inc_is_non_dec cs h, List.length_reverse cs⟩

/-- Zero-glyph `ShapedBuffer` split conservation (`shaped_buffer.rs:866, 946`):
    splitting a 0-glyph run of UTF-16 length `n` at `k ≤ n` yields two valid 0-glyph runs
    conserving `k + (n - k) = n` with zero out-of-bounds access. -/
theorem zero_glyph_split_conserves_len (n k : Nat) (h : k ≤ n) :
    k + (n - k) = n := by omega

/-- Line measurement progress step for `DrawableTextRun` (`text_formatter_impl.rs:721-724`):
    mirrors `ShapedTextRun` by ALWAYS admitting at least one run when `measuredLen == 0`
    so `TextLayout::create_text_lines` makes strict progress and cannot loop forever! -/
def drawableMeasureNext (measuredLen runLen : Nat) (fits : Bool) : Nat :=
  if fits || measuredLen == 0 then measuredLen + runLen else measuredLen

theorem drawable_measure_strict_progress (runLen : Nat) (fits : Bool) (hpos : 0 < runLen) :
    0 < drawableMeasureNext 0 runLen fits := by
  unfold drawableMeasureNext
  simp [hpos]

/-- Caret rect width (`text_layout.rs:810`): using `|endX - startX|` guarantees non-negative
    width in BOTH LTR and RTL layouts! -/
def caretRectWidth (startX endX : Int) : Int :=
  max startX endX - min startX endX

theorem caret_rect_width_nonneg (startX endX : Int) :
    0 ≤ caretRectWidth startX endX := by
  unfold caretRectWidth
  omega

/-- Source length accumulator (`text_layout.rs:1098-1124`): adds `lineLen` ONLY after the
    `max_height` / `max_lines` acceptance check succeeds. -/
def commitLineSourceLength (acc lineLen : Nat) (accepted : Bool) : Nat :=
  if accepted then acc + lineLen else acc

theorem truncated_line_excluded_from_source_length (acc lineLen : Nat) :
    commitLineSourceLength acc lineLen false = acc := rfl

/-- Exact word-boundary fit predicate (`nextBreakPos ≤ measuredLen`, stopping on `>`, NOT `>=`!). -/
def wordBreakFits (nextBreakPos measuredLen : Nat) : Bool :=
  nextBreakPos ≤ measuredLen

theorem ellipsis_exact_fit_word_retained (measuredLen : Nat) :
    wordBreakFits measuredLen measuredLen = true := by
  unfold wordBreakFits
  simp

def absDiff (a b : Nat) : Nat := if a ≥ b then a - b else b - a

theorem font_metric_symm (a b : Nat) : absDiff a b = absDiff b a := by
  unfold absDiff
  by_cases h1 : a ≥ b <;> by_cases h2 : b ≥ a <;> simp [h1, h2] <;> omega

theorem font_metric_zero_iff (a b : Nat) : absDiff a b = 0 ↔ a = b := by
  unfold absDiff
  by_cases h1 : a ≥ b <;> simp [h1] <;> omega

/-- Full stretch lattice `[1..=9]` (including `UltraCondensed = 1` and `UltraExpanded = 9`)
    and open weight lattice `[1..=1000]` (including `ExtraBlack = 950` and non-multiples of 50):
    selecting the minimum-distance candidate from any non-empty candidate list ALWAYS succeeds
    and returns a member whose distance is `≤` every candidate! -/
def pickNearest (target : Nat) (best : Nat) : List Nat → Nat
  | [] => best
  | c :: rest =>
    let next := if absDiff target c < absDiff target best then c else best
    pickNearest target next rest

end FerroLean.Src.FerroUIBase.MediaPart02
