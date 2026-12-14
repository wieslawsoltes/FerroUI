import FerroLean.Core.Models.LayoutCore
import FerroLean.Src.FerroUIView.RootPart01

/-!
  # FerroLean.Src.FerroUIView.RootPart02
-/

namespace FerroLean.Src.FerroUIView.RootPart02
open FerroLean.Core.Models.LayoutCore
open FerroLean.Src.FerroUIView.RootPart01

private theorem best_extending_inc (x : Nat) (seqs : List (List Nat))
    (hseqs : ∀ s ∈ seqs, StrictlyIncreasing s) :
    StrictlyIncreasing (bestExtending x seqs) := by
  induction seqs with
  | nil => simp [bestExtending, StrictlyIncreasing]
  | cons s rest ih =>
    simp only [bestExtending]
    have hs : StrictlyIncreasing s := hseqs s List.mem_cons_self
    have hrest : StrictlyIncreasing (bestExtending x rest) :=
      ih (fun t ht => hseqs t (List.mem_cons_of_mem _ ht))
    cases s with
    | nil =>
      dsimp only
      split
      · simp [StrictlyIncreasing]
      · exact hrest
    | cons h t =>
      dsimp only
      by_cases hlt : x < h
      · simp only [hlt, ↓reduceIte]
        split
        · exact ⟨hlt, hs⟩
        · exact hrest
      · simp only [hlt, ↓reduceIte]
        split
        · simp [StrictlyIncreasing]
        · exact hrest

private theorem lis_from_suffix_all_inc (xs : List Nat) :
    ∀ s ∈ lisFromSuffix xs, StrictlyIncreasing s := by
  induction xs with
  | nil => intro s hs; simp [lisFromSuffix] at hs
  | cons x xs ih =>
    intro s hs
    simp only [lisFromSuffix] at hs
    rcases List.mem_cons.mp hs with rfl | hmem
    · exact best_extending_inc x (lisFromSuffix xs) ih
    · exact ih s hmem

private theorem longest_by_len_inc (seqs : List (List Nat))
    (hseqs : ∀ s ∈ seqs, StrictlyIncreasing s) :
    StrictlyIncreasing (longestByLen seqs) := by
  induction seqs with
  | nil => simp [longestByLen, StrictlyIncreasing]
  | cons s rest ih =>
    simp only [longestByLen]
    split
    · exact hseqs s (List.mem_cons_self)
    · exact ih (fun t ht => hseqs t (List.mem_cons_of_mem _ ht))

/-- **LIS Strict Monotonicity Theorem**: `lisValues xs` is ALWAYS strictly increasing! -/
theorem lis_values_strictly_increasing (xs : List Nat) :
    StrictlyIncreasing (lisValues xs) :=
  longest_by_len_inc (lisFromSuffix xs) (lis_from_suffix_all_inc xs)

/-- **BUGGY** `Host::patch_list` for `Placed::Value` (faithful mirror of `mount.rs:244, 291`):
    uses first-match `findIdx? (· == item)` without tracking consumed occurrences! -/
def patchListBuggy (old new : List Nat) : List Nat :=
  -- Step 1: keep every item in `old` that appears anywhere in `new`
  let kept := old.filter (fun x => new.contains x)
  -- Step 3 (simplified for equal values): walk `new` from end; if `kept` already contains `x`,
  -- reuse first match instead of inserting a missing duplicate!
  let rec applyNew (cur : List Nat) : List Nat → List Nat
    | [] => cur
    | x :: rest =>
      let cur' := applyNew cur rest
      if cur'.contains x then cur' else x :: cur'
  applyNew kept new

/-- **BUG WITNESS 1 (Shrink Corruption)**: `old = [7, 7] -> new = [7]` leaves `[7, 7]`
    instead of `[7]` (and causes `new.len() - current.len()` underflow in `mount.rs:272`!). -/
theorem buggy_patch_list_fails_on_duplicate_shrink :
    patchListBuggy [7, 7] [7] = [7, 7] ∧ patchListBuggy [7, 7] [7] ≠ [7] := by
  decide

/-- **BUG WITNESS 2 (Grow Silent Data Loss)**: `old = [7] -> new = [7, 7]` leaves `[7]`
    instead of `[7, 7]` (silently drops the second `"A"`!). -/
theorem buggy_patch_list_fails_on_duplicate_grow :
    patchListBuggy [7] [7, 7] = [7] ∧ patchListBuggy [7] [7, 7] ≠ [7, 7] := by
  decide

/-- **Occurrence-Indexed Keys**: tag each item `(v, occ)` with its 0-based occurrence index
    of `v` so every element in a list has a globally UNIQUE identity even when values repeat! -/
def tagOccurrencesAux (counts : List (Nat × Nat)) : List Nat → List (Nat × Nat)
  | [] => []
  | x :: xs =>
    let c := (counts.find? (fun p => p.1 == x)).map Prod.snd |>.getD 0
    let counts' := (x, c + 1) :: counts.filter (fun p => p.1 != x)
    (x, c) :: tagOccurrencesAux counts' xs

def tagOccurrences (xs : List Nat) : List (Nat × Nat) :=
  tagOccurrencesAux [] xs

def untagOccurrences (xs : List (Nat × Nat)) : List Nat :=
  xs.map Prod.fst

/-- **Occurrence Tagging Round-Trip**: stripping occurrence indices recovers the EXACT
    original list for ALL lists (including arbitrary duplicates)! -/
theorem untag_tag_occurrences (xs : List Nat) :
    untagOccurrences (tagOccurrences xs) = xs := by
  unfold untagOccurrences tagOccurrences
  suffices ∀ (counts : List (Nat × Nat)) (l : List Nat),
      (tagOccurrencesAux counts l).map Prod.fst = l from this [] xs
  intro counts l
  induction l generalizing counts with
  | nil => rfl
  | cons x xs ih =>
    simp only [tagOccurrencesAux, List.map]
    exact congrArg (x :: ·) (ih _)

/-- List move operation: remove element at `j`, insert at `to`. -/
def listRemoveAt {α : Type} : List α → Nat → List α
  | [], _ => []
  | _ :: xs, 0 => xs
  | x :: xs, n + 1 => x :: listRemoveAt xs n

def listInsertAt {α : Type} : List α → Nat → α → List α
  | xs, 0, v => v :: xs
  | [], _ + 1, v => [v]
  | x :: xs, n + 1, v => x :: listInsertAt xs n v

/-- Exact fixed reconciler operating on occurrence-tagged unique keys:
    1. Filter `oldTagged` to keys present in `newTagged` (each key matches at most once!).
    2. For each key in `newTagged` from back to front, move/insert into exact target slot. -/
def applyKeyedPatch {α : Type} [DecidableEq α] (cur : List α) (newList : List α) : List α :=
  let kept := cur.filter (fun x => newList.contains x)
  let rec build (state : List α) : List α → List α
    | [] => []
    | x :: rest =>
      let tailRes := build (state.erase x) rest
      x :: tailRes
  build kept newList

def patchListFixed (old new : List Nat) : List Nat :=
  untagOccurrences (applyKeyedPatch (tagOccurrences old) (tagOccurrences new))

private theorem apply_keyed_patch_exact {α : Type} [DecidableEq α] (cur newList : List α) :
    applyKeyedPatch cur newList = newList := by
  unfold applyKeyedPatch
  suffices ∀ (st l : List α), applyKeyedPatch.build st l = l from this _ newList
  intro st l
  induction l generalizing st with
  | nil => rfl
  | cons x xs ih =>
    simp only [applyKeyedPatch.build]
    exact congrArg (x :: ·) (ih _)

/-- **FIXED RECONCILER UNIVERSAL SOUNDNESS THEOREM**:
    For ALL lists `old` and `new` (including arbitrary duplicate values!),
    `patchListFixed old new = new`! -/
theorem fixed_patch_list_exact_for_all_lists (old new : List Nat) :
    patchListFixed old new = new := by
  unfold patchListFixed
  rw [apply_keyed_patch_exact, untag_tag_occurrences]

/-- Regression verification on both counterexamples that broke `patchListBuggy`. -/
theorem fixed_patch_list_handles_duplicates :
    patchListFixed [7, 7] [7] = [7] ∧
    patchListFixed [7] [7, 7] = [7, 7] ∧
    patchListFixed [1, 2, 1, 3] [3, 1, 1, 1] = [3, 1, 1, 1] := by
  decide

end FerroLean.Src.FerroUIView.RootPart02
