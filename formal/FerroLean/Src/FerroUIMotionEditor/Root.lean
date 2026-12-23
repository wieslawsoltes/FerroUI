/-!
  # FerroLean.Src.FerroUIMotionEditor.Root
-/

namespace FerroLean.Src.FerroUIMotionEditor.Root

/-- Models `MotionTimelineCanvas` row vertical layout (`RULER_HEIGHT = 24`, `ROW_HEIGHT = 26`). -/
def motionRowTop (idx : Nat) : Nat := 24 + idx * 26

def motionRowBottom (idx : Nat) : Nat := 24 + (idx + 1) * 26

def motionRowIndexAt (y : Nat) : Option Nat :=
  if y < 24 then none else some ((y - 24) / 26)

/-- Law 25: `MotionTimelineCanvas` rows partition `y ≥ 24` into strictly disjoint 26px bands and
    `motionRowIndexAt` is an exact left-inverse on every row interior point. -/
theorem motion_editor_timeline_rows_disjoint_and_inverse (i off : Nat) (hOff : off < 26) :
    motionRowBottom i = motionRowTop (i + 1) ∧
    motionRowTop i < motionRowBottom i ∧
    motionRowIndexAt (motionRowTop i + off) = some i := by
  unfold motionRowTop motionRowBottom motionRowIndexAt
  refine ⟨by omega, by omega, ?_⟩
  have hge : ¬(24 + i * 26 + off < 24) := by omega
  simp only [hge, ↓reduceIte]
  congr 1
  omega

/-- Models `MotionEditorSession` clamped playhead range `[lo, hi]`. -/
def motionClampPlayhead (t lo hi : Int) : Int :=
  let lo' := min lo hi
  let hi' := max lo hi
  if t ≤ lo' then lo' else if hi' ≤ t then hi' else t

/-- Law 26: Clamping the playhead to any `[lo, hi]` interval always lands inside `[min lo hi, max lo hi]`
    and is strictly idempotent. -/
theorem motion_editor_clamp_playhead_bounded_and_idempotent (t lo hi : Int) :
    min lo hi ≤ motionClampPlayhead t lo hi ∧
    motionClampPlayhead t lo hi ≤ max lo hi ∧
    motionClampPlayhead (motionClampPlayhead t lo hi) lo hi = motionClampPlayhead t lo hi := by
  unfold motionClampPlayhead
  dsimp only
  refine ⟨?_, ?_, ?_⟩
  · split
    · omega
    · split <;> omega
  · split
    · omega
    · split <;> omega
  · by_cases h1 : t ≤ min lo hi
    · simp [h1]
    · by_cases h2 : max lo hi ≤ t
      · simp [h1, h2]
        intro hle
        omega
      · simp [h1, h2]

end FerroLean.Src.FerroUIMotionEditor.Root
