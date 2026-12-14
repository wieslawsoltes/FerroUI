import FerroLean.Core.Models.MarkupAndStyling

/-!
  # FerroLean.Src.FerroUIBase.Styling
-/

namespace FerroLean.Src.FerroUIBase.Styling
open FerroLean.Core.Models.MarkupAndStyling
open FerroLean.Core.Models.MarkupAndStyling.SelectorMatchResult

def meet (a b : SelectorMatchResult) : SelectorMatchResult :=
  if a.rank ≤ b.rank then a else b

def join (a b : SelectorMatchResult) : SelectorMatchResult :=
  if a.rank ≥ b.rank then a else b

/-- Combinator demotion (`Child`, `Descendant`, `Template` in `selector.rs`):
    demotes type-level certainty to instance-level certainty. -/
def demoteCombinator : SelectorMatchResult → SelectorMatchResult
  | .alwaysThisType => .alwaysThisInstance
  | .neverThisType  => .neverThisInstance
  | other           => other

/-- `SelectorMatch::not` polarity flip (`:not(...)`). -/
def negate : SelectorMatchResult → SelectorMatchResult
  | .neverThisType      => .alwaysThisType
  | .neverThisInstance  => .alwaysThisInstance
  | .sometimes          => .sometimes
  | .alwaysThisInstance => .neverThisInstance
  | .alwaysThisType     => .neverThisType

theorem meet_comm (a b : SelectorMatchResult) : meet a b = meet b a := by
  cases a <;> cases b <;> decide

theorem meet_assoc (a b c : SelectorMatchResult) : meet (meet a b) c = meet a (meet b c) := by
  cases a <;> cases b <;> cases c <;> decide

theorem meet_idem (a : SelectorMatchResult) : meet a a = a := by
  cases a <;> decide

theorem join_comm (a b : SelectorMatchResult) : join a b = join b a := by
  cases a <;> cases b <;> decide

theorem join_assoc (a b c : SelectorMatchResult) : join (join a b) c = join a (join b c) := by
  cases a <;> cases b <;> cases c <;> decide

theorem join_idem (a : SelectorMatchResult) : join a a = a := by
  cases a <;> decide

theorem absorption_meet_join (a b : SelectorMatchResult) : meet a (join a b) = a := by
  cases a <;> cases b <;> decide

theorem absorption_join_meet (a b : SelectorMatchResult) : join a (meet a b) = a := by
  cases a <;> cases b <;> decide

theorem distributive_meet_join (a b c : SelectorMatchResult) :
    meet a (join b c) = join (meet a b) (meet a c) := by
  cases a <;> cases b <;> cases c <;> decide

theorem meet_top_identity (a : SelectorMatchResult) : meet a .alwaysThisType = a := by
  cases a <;> decide

theorem meet_bot_annihilator (a : SelectorMatchResult) : meet a .neverThisType = .neverThisType := by
  cases a <;> decide

theorem negate_involutive (a : SelectorMatchResult) : negate (negate a) = a := by
  cases a <;> decide

theorem demorgan_meet (a b : SelectorMatchResult) :
    negate (meet a b) = join (negate a) (negate b) := by
  cases a <;> cases b <;> decide

theorem demote_combinator_monotone (a b : SelectorMatchResult) (h : a.rank ≤ b.rank) :
    (demoteCombinator a).rank ≤ (demoteCombinator b).rank := by
  cases a <;> cases b <;> simp [rank, demoteCombinator] at h ⊢

theorem demote_combinator_idempotent (a : SelectorMatchResult) :
    demoteCombinator (demoteCombinator a) = demoteCombinator a := by
  cases a <;> decide



/-- Exact integer `signum` matching Rust's `i32::signum`. -/
def intSignum (x : Int) : Int :=
  if x > 0 then 1 else if x < 0 then -1 else 0

/-- Exact mirror of `NthChildSelector::evaluate_index(index, step, offset)`:
    1-based index `idx = index + 1` (or `total - index` for `nth-last-child`).
    `diff = idx - offset; diff == 0 || (signum diff == signum step && diff % step == 0)`. -/
def nthChildEval (idx1 step offset : Int) : Bool :=
  let diff := idx1 - offset
  if diff == 0 then true
  else intSignum diff == intSignum step && diff % step == 0

/-- When `step = 0`, `nthChildEval` NEVER divides by zero and matches iff `idx1 = offset`. -/
theorem nth_child_eval_step_zero (idx1 offset : Int) :
    nthChildEval idx1 0 offset = decide (idx1 = offset) := by
  unfold nthChildEval intSignum
  by_cases h : idx1 - offset = 0
  · have heq : idx1 = offset := by omega
    simp [h, heq]
  · have hne : idx1 ≠ offset := by omega
    by_cases hpos : idx1 - offset > 0
    · simp [h, hne, hpos]
    · have hneg : idx1 - offset < 0 := by omega
      simp [h, hne, hpos, hneg]

/-- When `step > 0`, `nthChildEval idx1 step offset = true` iff `idx1 ≥ offset` and `step ∣ (idx1 - offset)`. -/
theorem nth_child_eval_step_pos (idx1 step offset : Int) (hs : step > 0) :
    nthChildEval idx1 step offset = true ↔ (offset ≤ idx1 ∧ (idx1 - offset) % step = 0) := by
  unfold nthChildEval intSignum
  have hs_ne : ¬(step < 0) := by omega
  by_cases h0 : idx1 - offset = 0
  · simp [h0]
    omega
  · simp only [beq_iff_eq, h0, ↓reduceIte, hs, Bool.and_eq_true]
    by_cases hpos : idx1 - offset > 0
    · simp [hpos]
      omega
    · have hneg : idx1 - offset < 0 := by omega
      simp [hpos, hneg]
      omega

/-- `nth-last-child` index transformation `total - i` is a bijection on `0 ≤ i < total`
    mapping `0 ↦ total` and `total - 1 ↦ 1`, symmetric with `i + 1`. -/
theorem nth_last_child_duality (i total : Nat) (h : i < total) :
    (total - (total - 1 - i)) = i + 1 := by
  omega

end FerroLean.Src.FerroUIBase.Styling
