/-!
  # FerroLean.Src.FerroUISystem.BorrowCells

  The cell of the framework (`src/FerroUI.System/cell.rs`) is that of the standard library with another end for a borrow that
  fails: a function without arguments, in place of the position of the borrow. So it is asked with `try_borrow`, and what it
  answers is what the one of the standard library does. A borrow that fails ends the process, which is the end of the list here.
-/

namespace FerroLean.Src.FerroUISystem.BorrowCells

/-- Who has the value now. -/
inductive Borrowed where
  | free
  /-- One who reads it, and so many more. -/
  | read (more : Nat)
  | changed

inductive Act where
  | borrow
  | borrowMut
  /-- What one of the borrows gave is dropped. -/
  | done

/-- `try_borrow` and `try_borrow_mut` of the standard library: the state after, or an error that leaves it as it is. -/
def tried : Borrowed → Act → Option Borrowed
  | .free, .borrow => some (.read 0)
  | .read more, .borrow => some (.read (more + 1))
  | .changed, .borrow => none
  | .free, .borrowMut => some .changed
  | .read _, .borrowMut => none
  | .changed, .borrowMut => none
  | .free, .done => some .free
  | .read more, .done => some (match more with | 0 => .free | others + 1 => .read others)
  | .changed, .done => some .free

inductive End where
  | runs (state : Borrowed)
  /-- The process ends, and a report has the position of the borrow, or the stack. -/
  | faults (hasPosition : Bool)

/-- `borrow` and `borrow_mut` of the standard library: the error becomes a panic at the position of the caller. -/
def standard : Borrowed → List Act → End
  | s, [] => .runs s
  | s, act :: rest => match tried s act with
    | some next => standard next rest
    | none => .faults true

/-- Those of the framework. -/
def ours : Borrowed → List Act → End
  | s, [] => .runs s
  | s, act :: rest => match tried s act with
    | some next => ours next rest
    | none => .faults false

/-- What becomes of the program, without the text of the report. -/
def became : End → Option Borrowed
  | .runs s => some s
  | .faults _ => none

/-- A program runs on with one cell where it does with the other, and with the value borrowed by the same ones. -/
theorem the_same_borrows_succeed (acts : List Act) (s : Borrowed) : became (ours s acts) = became (standard s acts) := by
  induction acts generalizing s with
  | nil => rfl
  | cons act rest ih =>
    simp only [ours, standard]
    cases tried s act with
    | none => rfl
    | some next => exact ih next

/-- Nobody changes the value while it is read, and nobody reads it while it is changed. -/
theorem one_who_changes_is_alone (s next : Borrowed) (h : tried s .borrowMut = some next) : s = .free ∧ next = .changed := by
  cases s with
  | free => cases h; exact ⟨rfl, rfl⟩
  | read _ => cases h
  | changed => cases h

/-- What the places that borrow have in the program for a fault: a position of 24 bytes and three instructions of 4 each, or the call
    of one function they share. -/
def standardBytes (places : Nat) : Nat := places * (24 + 3 * 4 + 4)
def ourBytes (places shared : Nat) : Nat := places * 4 + shared

theorem every_place_is_36_bytes_less (places shared : Nat) : standardBytes places + shared = ourBytes places shared + places * 36 := by
  unfold standardBytes ourBytes
  omega

end FerroLean.Src.FerroUISystem.BorrowCells
