import FerroLean.Core.Models.UnicodeBidiAndBreaking

/-!
  # FerroLean.Src.FerroUIEditCore.Document
-/

namespace FerroLean.Src.FerroUIEditCore.Document
open FerroLean.Core.Models.UnicodeBidiAndBreaking

structure LineRec where
  contentLen : Nat
  delimLen   : Nat
  deriving Repr, DecidableEq

def LineRec.totalLen (l : LineRec) : Nat := l.contentLen + l.delimLen

def totalLinesLen (ls : List LineRec) : Nat :=
  ls.foldl (fun acc l => acc + l.totalLen) 0

private theorem total_lines_len_foldl_shift (ls : List LineRec) (acc : Nat) :
    ls.foldl (fun a l => a + l.totalLen) acc = acc + totalLinesLen ls := by
  unfold totalLinesLen
  induction ls generalizing acc with
  | nil => simp
  | cons x rest ih =>
    simp only [List.foldl]
    rw [ih (acc + x.totalLen), ih (0 + x.totalLen)]
    omega

/-- **LineManager Contiguous Partition Conservation Theorem**:
    Splitting the line list at any index `k` strictly conserves total document length. -/
theorem line_manager_split_conserves_length (ls : List LineRec) (k : Nat) :
    totalLinesLen (ls.take k) + totalLinesLen (ls.drop k) = totalLinesLen ls := by
  have h := congrArg totalLinesLen (List.take_append_drop k ls)
  rw [← h]
  unfold totalLinesLen
  rw [List.foldl_append]
  have hs := total_lines_len_foldl_shift (ls.drop k) (List.foldl (fun acc l => acc + l.totalLen) 0 (ls.take k))
  rw [hs]
  rfl

/-- Atomic CRLF delimiter length (`\r\n` -> `2`, standalone `\r` or `\n` -> `1`, none -> `0`). -/
def atomicCrlfDelim (isCr isLf : Bool) : Nat :=
  if isCr && isLf then 2
  else if isCr || isLf then 1
  else 0

theorem atomic_crlf_delim_exact (isCr isLf : Bool) :
    atomicCrlfDelim isCr isLf ≤ 2 ∧
    (atomicCrlfDelim isCr isLf = 2 ↔ isCr = true ∧ isLf = true) := by
  unfold atomicCrlfDelim
  cases isCr <;> cases isLf <;> simp

inductive AnchorMove | beforeIns | afterIns
  deriving Repr, DecidableEq

/-- Exact single-entry `OffsetChangeMapEntry::get_new_offset` transformation. -/
def applyChangeOffset (off entryOff remLen insLen : Nat) (m : AnchorMove) : Nat :=
  if off < entryOff then off
  else if off > entryOff + remLen then off - remLen + insLen
  else if remLen = 0 then
    match m with
    | .beforeIns => entryOff
    | .afterIns  => entryOff + insLen
  else if off = entryOff then entryOff
  else if off = entryOff + remLen then entryOff + insLen
  else
    match m with
    | .beforeIns => entryOff
    | .afterIns  => entryOff + insLen

theorem offset_change_entry_monotone (o1 o2 entryOff remLen insLen : Nat) (m : AnchorMove)
    (hle : o1 ≤ o2) :
    applyChangeOffset o1 entryOff remLen insLen m ≤
    applyChangeOffset o2 entryOff remLen insLen m := by
  unfold applyChangeOffset
  cases m <;> dsimp only <;>
    (repeat (first | split | omega))

theorem offset_change_before_le_after (off entryOff remLen insLen : Nat) :
    applyChangeOffset off entryOff remLen insLen .beforeIns ≤
    applyChangeOffset off entryOff remLen insLen .afterIns := by
  unfold applyChangeOffset
  dsimp only
  repeat (first | split | omega)

/-- Inversion exactness outside the edited span (`off < entryOff ∨ off > entryOff + remLen`). -/
theorem offset_change_outside_invertible (off entryOff remLen insLen : Nat) (m : AnchorMove)
    (hout : off < entryOff ∨ off > entryOff + remLen) :
    applyChangeOffset (applyChangeOffset off entryOff remLen insLen m) entryOff insLen remLen m = off := by
  unfold applyChangeOffset
  rcases hout with hlt | hgt
  · simp [hlt]
  · have hnot1 : ¬ (off < entryOff) := by omega
    have hgt' : off - remLen + insLen > entryOff + insLen := by omega
    have hnot2 : ¬ (off - remLen + insLen < entryOff) := by omega
    simp only [hnot1, hgt, hnot2, hgt', ↓reduceIte]
    omega

/-- Uniform lazy subtree shift preserves BST offset order (`text_anchor_tree.rs`). -/
theorem anchor_tree_lazy_shift_preserves_order (a b shift : Int) (h : a ≤ b) :
    a + shift ≤ b + shift := by omega

/-- Closed touching interval query predicate (`text_segment_collection.rs`). -/
def segmentTouches (sStart sEnd qLo qHi : Int) : Bool :=
  qLo ≤ sEnd && sStart ≤ qHi

theorem segment_touches_symm (a b c d : Int) :
    segmentTouches a b c d = segmentTouches c d a b := by
  unfold segmentTouches
  by_cases h1 : c ≤ b <;> by_cases h2 : a ≤ d <;> simp [h1, h2]

/-- Canonical `(offset, length)` ordering for `TextDocument::apply_edits_with_mapping`
    (`text_document.rs:963`): ensures zero-length inserts at offset `p` ALWAYS sort before
    non-empty replacements at offset `p`, making batch validation order-independent! -/
def canonicalEditLt (o1 l1 o2 l2 : Nat) : Bool :=
  o1 < o2 || (o1 == o2 && l1 < l2)

theorem canonical_edit_insert_before_replace (p len : Nat) (hpos : 0 < len) :
    canonicalEditLt p 0 p len = true := by
  unfold canonicalEditLt
  simp [hpos]

end FerroLean.Src.FerroUIEditCore.Document
