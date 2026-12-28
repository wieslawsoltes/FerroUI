/-!
  # FerroLean.Src.FerroUIMetal.KeptPipelines

  The files with the pipelines a program made (`src/FerroUI.Metal/shader_libraries.m`).

  A start opens the files there are, where they are fewer than a limit and not too large, and only reads them. The
  pipelines it does not find are written into one more file. Where it opened none, that one takes the place of all.

  1. `a_start_leaves_all_its_pipelines`: after a start the files have every pipeline the program needs.
  2. `the_same_program_writes_once`: when they are opened at the next start, the same program writes nothing more. A
     file that got every pipeline again with each start grew with each.
  3. `there_are_never_more_files`: there are never more files than the limit.
-/

namespace FerroLean.Src.FerroUIMetal.KeptPipelines

/-- A file has the pipelines that were written into it. -/
abbrev Files (Pipeline : Type) := List (List Pipeline)

variable {Pipeline : Type} [DecidableEq Pipeline]

/-- The files a start opens: all, or none. -/
def opened (most largest : Nat) (size : List Pipeline → Nat) (files : Files Pipeline) : Files Pipeline :=
  if files.length < most ∧ (files.map size).sum ≤ largest then files else []

/-- What a program needs and no opened file has. -/
def missing (found : Files Pipeline) (program : List Pipeline) : List Pipeline :=
  program.filter fun pipeline => !found.flatten.contains pipeline

/-- The files after a start of a program. -/
def start (most largest : Nat) (size : List Pipeline → Nat) (files : Files Pipeline) (program : List Pipeline) : Files Pipeline :=
  if missing (opened most largest size files) program = [] then files
  else opened most largest size files ++ [missing (opened most largest size files) program]

theorem a_start_leaves_all_its_pipelines (most largest : Nat) (size : List Pipeline → Nat) (files : Files Pipeline)
    (program : List Pipeline) (pipeline : Pipeline) (needed : pipeline ∈ program) :
    pipeline ∈ (start most largest size files program).flatten := by
  unfold start
  by_cases found : pipeline ∈ (opened most largest size files).flatten
  · split
    · unfold opened at found
      split at found
      · exact found
      · simp at found
    · rw [List.flatten_append]
      exact List.mem_append_left _ found
  · have isMissing : pipeline ∈ missing (opened most largest size files) program := by
      simp only [missing, List.mem_filter, needed, true_and, Bool.not_eq_true', List.contains_eq_mem, decide_eq_false_iff_not]
      exact found
    split
    · rename_i nothing
      rw [nothing] at isMissing
      exact absurd isMissing List.not_mem_nil
    · rw [List.flatten_append]
      exact List.mem_append_right _ (by simpa using isMissing)

theorem the_same_program_writes_once (most largest : Nat) (size : List Pipeline → Nat) (files : Files Pipeline)
    (program : List Pipeline)
    (isOpened : opened most largest size (start most largest size files program) = start most largest size files program) :
    start most largest size (start most largest size files program) program = start most largest size files program := by
  have nothing : missing (start most largest size files program) program = [] := by
    unfold missing
    rw [List.filter_eq_nil_iff]
    intro pipeline needed
    simpa using a_start_leaves_all_its_pipelines most largest size files program pipeline needed
  generalize start most largest size files program = after at isOpened nothing ⊢
  unfold start
  rw [isOpened]
  simp [nothing]

theorem there_are_never_more_files (most largest : Nat) (size : List Pipeline → Nat) (files : Files Pipeline)
    (program : List Pipeline) (some : 0 < most) (before : files.length ≤ most) :
    (start most largest size files program).length ≤ most := by
  have fewer : (opened most largest size files).length < most := by
    unfold opened
    split
    · rename_i fits
      exact fits.1
    · exact some
  unfold start
  split
  · exact before
  · simp only [List.length_append, List.length_cons, List.length_nil]
    omega

end FerroLean.Src.FerroUIMetal.KeptPipelines
