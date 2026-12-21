/-!
  # FerroLean.Components.FerroBoard.FerroBoardCore.Clipboard
-/

namespace FerroLean.Components.FerroBoard.FerroBoardCore.Clipboard

-- ============================================================================
-- 1. `FerroBoard.Core`: ClipboardHistory pinned-first partition & limit guard
-- ============================================================================
structure ClipEntry where
  id     : Nat
  pinned : Bool
  deriving Repr, DecidableEq

/-- Exact model of `ClipboardHistory::items()` (`clipboard_history.rs:154-159`). -/
def clipboardPartitionPinned (items : List ClipEntry) : List ClipEntry :=
  items.filter (·.pinned) ++ items.filter (fun i => !i.pinned)

private theorem length_filter_add_neg {α : Type} (p : α → Bool) (xs : List α) :
    (xs.filter p).length + (xs.filter (fun x => !p x)).length = xs.length := by
  induction xs with
  | nil => simp
  | cons x xs ih =>
    cases h : p x <;> simp [List.filter, h] <;> omega

theorem clipboard_partition_preserves_length (items : List ClipEntry) :
    (clipboardPartitionPinned items).length = items.length := by
  unfold clipboardPartitionPinned
  rw [List.length_append]
  exact length_filter_add_neg (·.pinned) items

theorem clipboard_partition_pinned_precede_unpinned (items : List ClipEntry) :
    (items.filter (·.pinned)).all (·.pinned) = true ∧
    (items.filter (fun i => !i.pinned)).all (fun i => !i.pinned) = true := by
  constructor
  · induction items with
    | nil => rfl
    | cons x xs ih =>
      cases h : x.pinned <;> simp [List.filter, h, ih]
  · induction items with
    | nil => rfl
    | cons x xs ih =>
      cases h : x.pinned <;> simp [List.filter, h, ih]

/-- Non-negative clipboard history `max_items` validation (`ClipboardError::LimitIndex`). -/
def clipboardValidateLimit (maxItems : Int) : Bool :=
  decide (0 ≤ maxItems)

theorem clipboard_limit_nonneg_guard (maxItems : Int) :
    clipboardValidateLimit maxItems = true ↔ 0 ≤ maxItems := by
  unfold clipboardValidateLimit
  simp

end FerroLean.Components.FerroBoard.FerroBoardCore.Clipboard
