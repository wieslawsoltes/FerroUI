/-!
  # FerroLean.Src.FerroUI.Controls.Presenters
-/

namespace FerroLean.Text

/-- Exact end-of-line content predicate (`caret == firstIdx + lineLen - newLineLen`, written
    without subtraction underflow as `caret + newLineLen == firstIdx + lineLen`). -/
def isAtLineContentEnd (caret firstIdx lineLen newLineLen : Nat) : Bool :=
  caret + newLineLen == firstIdx + lineLen

theorem line_content_end_reachable (firstIdx lineLen newLineLen : Nat) (h : newLineLen ≤ lineLen) :
    isAtLineContentEnd (firstIdx + (lineLen - newLineLen)) firstIdx lineLen newLineLen = true := by
  unfold isAtLineContentEnd
  simp only [beq_iff_eq]
  omega

end FerroLean.Text

namespace FerroLean.Virtualization

/-- **BUG B8 (`scroll_content_presenter.rs:1557`, Regular Snap Points)**:
    For snap grid `{ k * step + offset | k ∈ ℤ }` (`step > 0`), given `est`:
    - BUGGY: `prev = (est / step) * step + offset` (ignores `offset` when computing `k`!).
    - FIXED: `prev = ((est - offset) / step) * step + offset` (using Euclidean floor div `Int.ediv`)!
    Counterexample: `step = 100, offset = 100, est = 101`:
    true nearest snap is `100` (`|101 - 100| = 1`), yet buggy computes `prev = 200` (`|101 - 200| = 99`)! -/
def regularSnapPrevBuggy (est step offset : Int) : Int :=
  (est / step) * step + offset

def regularSnapPrevFixed (est step offset : Int) : Int :=
  ((est - offset) / step) * step + offset

theorem regularSnap_bug_witness :
    regularSnapPrevBuggy 101 100 100 = 200 ∧
    regularSnapPrevFixed 101 100 100 = 100 := by decide

/-- **Fixed Regular Snap Bracket Theorem**:
    For ALL `est, offset : Int` and `step > 0`, `prev ≤ est < prev + step` (exact bracketing grid points)! -/
theorem regularSnap_fixed_brackets (est step offset : Int) (hstep : step > 0) :
    let prev := regularSnapPrevFixed est step offset
    prev ≤ est ∧ est < prev + step := by
  simp only [regularSnapPrevFixed]
  have hdiv : step * ((est - offset) / step) + (est - offset) % step = est - offset :=
    Int.ediv_add_emod (est - offset) step
  have h0 : 0 ≤ (est - offset) % step := Int.emod_nonneg (est - offset) (Int.ne_of_gt hstep)
  have h1 : (est - offset) % step < step := Int.emod_lt_of_pos (est - offset) hstep
  have hcomm : ((est - offset) / step) * step = step * ((est - offset) / step) := Int.mul_comm _ _
  omega

end FerroLean.Virtualization
