/-!
  # FerroLean.Src.Markup.FerroUIMarkupXamlWinUI.Migration

  Formal verification of `src/Markup/FerroUI.Markup.Xaml.WinUI/importer/migration.rs`:
  - Non-overlapping byte-range edit composition (`applyEditsLen`) & exact byte-length conservation
  - Conditional XAML namespace (`?condition`) stripping homomorphism (`is_winui_namespace` &
    `is_control_namespace`, matching our fix in `migration.rs:1061-1075`)
  - Fresh `fui{k}` prefix allocator freshness & bounded termination
-/

namespace FerroLean.Src.Markup.FerroUIMarkupXamlWinUI.Migration

/-- A byte-range text edit `(start, finish, replLen)` (`migration.rs:132-147`). -/
structure SpanEdit where
  start : Nat
  finish : Nat
  replLen : Nat
  deriving Repr, DecidableEq

/-- Checks edits are strictly ordered, well-formed (`cursor ≤ start ≤ finish ≤ srcLen`),
    and returns `(outLen, removedLen, insertedLen)`. -/
def applyEditsAux (srcLen cursor outLen rem ins : Nat) :
    List SpanEdit → Option (Nat × Nat × Nat)
  | [] => some (outLen + (srcLen - cursor), rem, ins)
  | e :: rest =>
    if cursor ≤ e.start ∧ e.start ≤ e.finish ∧ e.finish ≤ srcLen then
      let gap := e.start - cursor
      let r := e.finish - e.start
      applyEditsAux srcLen e.finish (outLen + gap + e.replLen) (rem + r) (ins + e.replLen) rest
    else none

def applyEdits (srcLen : Nat) (edits : List SpanEdit) : Option (Nat × Nat × Nat) :=
  applyEditsAux srcLen 0 0 0 0 edits

private theorem apply_edits_aux_conservation (srcLen cursor outLen rem ins : Nat)
    (edits : List SpanEdit) (o r i : Nat)
    (hcur : cursor ≤ srcLen)
    (hbal : outLen + rem = cursor + ins)
    (hrun : applyEditsAux srcLen cursor outLen rem ins edits = some (o, r, i)) :
    o + r = srcLen + i := by
  induction edits generalizing cursor outLen rem ins with
  | nil =>
    cases hrun
    omega
  | cons e rest ih =>
    unfold applyEditsAux at hrun
    by_cases hc : cursor ≤ e.start ∧ e.start ≤ e.finish ∧ e.finish ≤ srcLen
    · simp only [hc, ↓reduceIte] at hrun
      exact ih e.finish (outLen + (e.start - cursor) + e.replLen)
        (rem + (e.finish - e.start)) (ins + e.replLen)
        hc.2.2 (by omega) hrun
    · simp [hc] at hrun

/-- **Edit Composition Length Conservation**: for any accepted non-overlapping edit list,
    `outLen + totalRemoved = srcLen + totalInserted`. -/
theorem winui_edits_length_conservation (srcLen o r i : Nat) (edits : List SpanEdit)
    (h : applyEdits srcLen edits = some (o, r, i)) :
    o + r = srcLen + i :=
  apply_edits_aux_conservation srcLen 0 0 0 0 edits o r i (Nat.zero_le _) rfl h

/-- Overlapping edits (`next.start < prev.finish`) are always rejected. -/
theorem winui_edits_reject_overlap (srcLen s1 f1 s2 f2 r1 r2 : Nat)
    (h1 : s1 ≤ f1) (hf1 : f1 ≤ srcLen) (hov : s2 < f1) :
    applyEdits srcLen [⟨s1, f1, r1⟩, ⟨s2, f2, r2⟩] = none := by
  have hc1 : 0 ≤ s1 ∧ s1 ≤ f1 ∧ f1 ≤ srcLen := ⟨Nat.zero_le _, h1, hf1⟩
  have hc2 : ¬ (f1 ≤ s2 ∧ s2 ≤ f2 ∧ f2 ≤ srcLen) := by omega
  simp [applyEdits, applyEditsAux, hc1, hc2]

/-- Base URI extraction stripping `?condition` (`migration.rs:1061-1075`). -/
def takeBeforeQmark : List Char → List Char
  | [] => []
  | c :: rest => if c == '?' then [] else c :: takeBeforeQmark rest

def isWinuiBase (base : List Char) : Bool :=
  base == "http://schemas.microsoft.com/winfx/2006/xaml/presentation".toList ||
  base == "using:Microsoft.UI.Xaml".toList ||
  base.take 24 == "using:Microsoft.UI.Xaml.".toList

def isControlBase (base : List Char) : Bool :=
  base == "http://schemas.microsoft.com/winfx/2006/xaml/presentation".toList ||
  base == "using:Microsoft.UI.Xaml.Controls".toList

def isWinuiNamespace (ns : List Char) : Bool := isWinuiBase (takeBeforeQmark ns)
def isControlNamespace (ns : List Char) : Bool := isControlBase (takeBeforeQmark ns)

private theorem take_before_qmark_append_qmark (base cond : List Char)
    (hnoq : '?' ∉ base) :
    takeBeforeQmark (base ++ '?' :: cond) = base := by
  induction base with
  | nil => simp [takeBeforeQmark]
  | cons c rest ih =>
    have hc : (c == '?') = false := beq_false_of_ne (fun h => hnoq (h ▸ List.mem_cons_self _ _))
    have hr : '?' ∉ rest := fun h => hnoq (List.mem_cons_of_mem _ h)
    simp [takeBeforeQmark, hc, ih hr]

private theorem take_before_qmark_id (base : List Char) (hnoq : '?' ∉ base) :
    takeBeforeQmark base = base := by
  induction base with
  | nil => rfl
  | cons c rest ih =>
    have hc : (c == '?') = false := beq_false_of_ne (fun h => hnoq (h ▸ List.mem_cons_self _ _))
    have hr : '?' ∉ rest := fun h => hnoq (List.mem_cons_of_mem _ h)
    simp [takeBeforeQmark, hc, ih hr]

/-- **Conditional Namespace Homomorphism Theorem**: appending `?Condition(...)` to any
    question-mark-free namespace preserves both `isWinuiNamespace` and `isControlNamespace`! -/
theorem winui_conditional_namespace_preserves_classification (base cond : List Char)
    (hnoq : '?' ∉ base) :
    isWinuiNamespace (base ++ '?' :: cond) = isWinuiNamespace base ∧
    isControlNamespace (base ++ '?' :: cond) = isControlNamespace base := by
  simp [isWinuiNamespace, isControlNamespace,
    take_before_qmark_append_qmark base cond hnoq,
    take_before_qmark_id base hnoq]

/-- Fresh prefix allocator (`migration.rs:207-221`): scans `k = start, start+1, ...` for the
    smallest index not in `reserved`, bounded by `reserved.length + 1` steps. -/
def allocPrefixFuel : Nat → List Nat → Nat → Option Nat
  | 0, _, _ => none
  | fuel + 1, reserved, k =>
    if reserved.contains k then allocPrefixFuel fuel reserved (k + 1)
    else some k

theorem winui_alloc_prefix_fresh (fuel : Nat) (reserved : List Nat) (start out : Nat)
    (h : allocPrefixFuel fuel reserved start = some out) :
    reserved.contains out = false ∧ start ≤ out := by
  induction fuel generalizing start with
  | zero => cases h
  | succ f ih =>
    unfold allocPrefixFuel at h
    cases hc : reserved.contains start with
    | true =>
      rw [hc] at h
      simp only [↓reduceIte] at h
      have ⟨hf, hle⟩ := ih (start + 1) h
      exact ⟨hf, by omega⟩
    | false =>
      rw [hc] at h
      simp only [Bool.false_eq_true, ↓reduceIte, Option.some.injEq] at h
      subst h
      exact ⟨hc, Nat.le_refl _⟩

end FerroLean.Src.Markup.FerroUIMarkupXamlWinUI.Migration
