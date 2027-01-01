/-!
  # FerroLean.Src.FerroUIFreeDesktop.DbusWire

  Formal safety and framing invariants for the thin Unix-socket D-Bus wire
  protocol decoder (`src/FerroUI.FreeDesktop/dbus_wire.rs`):
  1. Power-of-two alignment padding (`1, 2, 4, 8`) stays within `[pos, pos + n)`,
     is divisible by `n`, and is idempotent.
  2. Wire frame length validation enforces `MAX_DBUS_MESSAGE_BYTES = 16 MiB`
     without overflow and rejects any oversized header-field or body payload.
  3. Array decoding with the forward-progress guard (`nextPos > pos`) strictly
     decreases remaining unread bytes, guaranteeing termination even on empty
     element encodings.
-/

namespace FerroLean.Src.FerroUIFreeDesktop.DbusWire

/-- Maximum D-Bus wire payload size (`16 MiB`, `MAX_DBUS_MESSAGE_BYTES`). -/
def maxDbusMessageBytes : Nat := 16 * 1024 * 1024

/-- Aligns `pos` upward to a multiple of `n` (for positive `n`). -/
def alignUp (pos n : Nat) : Nat :=
  if n ≤ 1 then pos else ((pos + n - 1) / n) * n

/-- Whether a wire frame's `(bodyLen, fieldsLen)` fits within the 16 MiB cap. -/
def acceptsFrame (bodyLen fieldsLen : Nat) : Bool :=
  decide (bodyLen ≤ maxDbusMessageBytes ∧
    fieldsLen ≤ maxDbusMessageBytes ∧
    bodyLen + fieldsLen ≤ maxDbusMessageBytes)

/-- Forward-progress check enforced after each element in `read_array`. -/
def arrayStepValid (pos nextPos bound : Nat) : Bool :=
  decide (pos < nextPos ∧ nextPos ≤ bound)

theorem dbus_wire_align_bounds_and_idempotent (pos n : Nat)
    (hn : n = 1 ∨ n = 2 ∨ n = 4 ∨ n = 8) :
    pos ≤ alignUp pos n ∧
    alignUp pos n < pos + n ∧
    alignUp pos n % n = 0 ∧
    alignUp (alignUp pos n) n = alignUp pos n := by
  rcases hn with rfl | rfl | rfl | rfl <;>
    simp [alignUp] <;>
    omega

theorem dbus_wire_frame_budget_bounded (bodyLen fieldsLen : Nat) :
    (acceptsFrame bodyLen fieldsLen = true → bodyLen + fieldsLen ≤ maxDbusMessageBytes) ∧
    (bodyLen > maxDbusMessageBytes → acceptsFrame bodyLen fieldsLen = false) ∧
    (fieldsLen > maxDbusMessageBytes → acceptsFrame bodyLen fieldsLen = false) := by
  unfold acceptsFrame maxDbusMessageBytes
  refine ⟨?_, ?_, ?_⟩ <;> intro h <;> simp_all <;> omega

theorem dbus_wire_array_progress_strictly_decreases_remaining
    (pos nextPos bound : Nat)
    (h : arrayStepValid pos nextPos bound = true) :
    bound - nextPos < bound - pos := by
  unfold arrayStepValid at h
  simp only [decide_eq_true_eq] at h
  omega

end FerroLean.Src.FerroUIFreeDesktop.DbusWire
