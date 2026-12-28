/-!
  # FerroLean.Src.FerroUIDialogs.UnreadableDirectory

  The file chooser goes to a directory (`src/FerroUI.Dialogs/internal/managed_file_chooser_view_model.rs`), which may be one that cannot be read: a denied
  access shows it empty, and another reason is refused.

  * What is shown is in the directory whose path is shown, also after a refusal: nothing of the one before stays.
-/

namespace FerroLean.Src.FerroUIDialogs.UnreadableDirectory

inductive Reading where
  | has (items : List Nat)
  | denied
  | failed

structure Chooser where
  location : Nat
  items : List Nat
  selected : List Nat

/-- `try_navigate` to a directory that is there, and whether it is refused. -/
def navigate (read : Nat → Reading) (_ : Chooser) (path : Nat) : Chooser × Bool :=
  match read path with
  | .has items => ({ location := path, items := items, selected := [] }, false)
  | .denied => ({ location := path, items := [], selected := [] }, false)
  | .failed => ({ location := path, items := [], selected := [] }, true)

/-- What of a directory can be shown. -/
def inside (read : Nat → Reading) (path : Nat) : List Nat :=
  match read path with
  | .has items => items
  | _ => []

theorem what_is_shown_is_inside (read : Nat → Reading) (before : Chooser) (path : Nat) :
    (navigate read before path).1.location = path ∧ (navigate read before path).1.items = inside read path ∧
    (navigate read before path).1.selected = [] := by
  unfold navigate inside
  split <;> simp_all

/-- Only a directory that cannot be read for another reason than a denied access is refused. -/
theorem refused_for_a_failure_alone (read : Nat → Reading) (before : Chooser) (path : Nat) :
    (navigate read before path).2 = true ↔ read path = .failed := by
  unfold navigate
  split <;> simp_all

end FerroLean.Src.FerroUIDialogs.UnreadableDirectory
