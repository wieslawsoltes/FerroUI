/-!
  # FerroUI.Word.Model: steps of the history, and letters as numbers

  The model of `Splice::swap` in `edit/history.rs`, and of `repeated` in `numbers.rs`.
-/

namespace FerroLean.Src.Word.FerroUIWordModel.History

variable {Block : Type}

/-- Blocks that take the place of `length` others from `start` on. -/
structure Splice (Block : Type) where
  start : Nat
  old : List Block
  length : Nat

/-- `Splice::swap`: the step with what it took out, and the blocks with what it put in. -/
def Splice.swap (step : Splice Block) (blocks : List Block) : Splice Block × List Block :=
  (⟨step.start, (blocks.drop step.start).take step.length, step.old.length⟩,
    blocks.take step.start ++ step.old ++ blocks.drop (step.start + step.length))

/-- `edit/history.rs`: a step that is taken back and done again leaves the blocks as they were, and
    is the same step. -/
theorem word_step_twice_changes_nothing (step : Splice Block) (blocks : List Block)
    (h : step.start + step.length ≤ blocks.length) :
    (step.swap blocks).1.swap (step.swap blocks).2 = (step, blocks) := by
  obtain ⟨start, old, length⟩ := step
  simp only at h
  have h_start : (blocks.take start).length = start := by rw [List.length_take]; omega
  have h_taken : ((blocks.drop start).take length).length = length := by
    rw [List.length_take, List.length_drop]; omega
  have h_drop : (blocks.take start ++ old ++ blocks.drop (start + length)).drop start =
      old ++ blocks.drop (start + length) := by
    rw [List.append_assoc, List.drop_append_of_le_length (by omega), List.drop_of_length_le (by omega)]
    rfl
  have h_take : (blocks.take start ++ old ++ blocks.drop (start + length)).take start = blocks.take start := by
    rw [List.append_assoc, List.take_append_of_le_length (by omega), List.take_of_length_le (by omega)]
  simp only [Splice.swap, Prod.mk.injEq, Splice.mk.injEq, true_and]
  refine ⟨⟨?_, h_taken⟩, ?_⟩
  · rw [h_drop, List.take_append_of_le_length (by omega), List.take_of_length_le (by omega)]
  · have h_rest : (blocks.take start ++ old ++ blocks.drop (start + length)).drop (start + old.length) =
        blocks.drop (start + length) := by
      rw [← List.drop_drop, h_drop, List.drop_append_of_le_length (Nat.le_refl _),
        List.drop_of_length_le (Nat.le_refl _), List.nil_append]
    rw [h_take, h_rest, List.append_assoc, ← List.drop_drop, List.take_append_drop, List.take_append_drop]

/-- `repeated`: which letter a number has, and how often. -/
def repeated (value : Nat) : Nat × Nat := ((value - 1) % 26, (value - 1) / 26 + 1)

/-- `numbers.rs`: after `Z` comes `AA`, and no two numbers have the same letters. -/
theorem word_letters_of_numbers_differ (a b : Nat) (h_a : 0 < a) (h_b : 0 < b) :
    (repeated a).1 < 26 ∧ 0 < (repeated a).2 ∧ (repeated a = repeated b → a = b) := by
  refine ⟨Nat.mod_lt _ (by decide), Nat.succ_pos _, ?_⟩
  intro h
  have h_letter : (a - 1) % 26 = (b - 1) % 26 := congrArg Prod.fst h
  have h_count : (a - 1) / 26 + 1 = (b - 1) / 26 + 1 := congrArg Prod.snd h
  omega

end FerroLean.Src.Word.FerroUIWordModel.History
