/-!
  # FerroLean.Src.Skia.FerroUISkiaGanesh.ForeignSemaphores

  A snapshot of a shared texture waits for one semaphore and signals another
  (`src/Skia/FerroUI.Skia.Ganesh/metal/ganesh_metal_external_objects_feature.rs`). Both are looked at before anything is submitted: a caller may give one
  that another backend imported, which is refused.

  * With such a semaphore nothing is submitted. A wait whose signal is refused after it would keep the other side waiting for ever.
  * A signal is submitted behind its wait.
-/

namespace FerroLean.Src.Skia.FerroUISkiaGanesh.ForeignSemaphores

inductive Command where
  | wait (value : Nat)
  | signal (value : Nat)
deriving DecidableEq

/-- `snapshot_with_timeline_semaphores`: the value of a semaphore, none for one of another backend, and whether the texture can be drawn from. -/
def snapshot (wait signal : Option Nat) (drawable : Bool) : List Command :=
  match wait, signal with
  | some before, some after => .wait before :: if drawable then [.signal after] else []
  | _, _ => []

/-- The order it had: the second semaphore was looked at after the wait was submitted. -/
def snapshot_as_it_was (wait signal : Option Nat) (drawable : Bool) : List Command :=
  match wait with
  | none => []
  | some before => .wait before :: match drawable, signal with
    | true, some after => [.signal after]
    | _, _ => []

theorem a_foreign_semaphore_submits_nothing (wait signal : Option Nat) (drawable : Bool) (foreign : wait = none ∨ signal = none) :
    snapshot wait signal drawable = [] := by
  rcases foreign with is | is <;> subst is
  · rfl
  · cases wait <;> rfl

theorem a_signal_follows_its_wait (wait signal : Option Nat) (drawable : Bool) (value : Nat)
    (told : Command.signal value ∈ snapshot wait signal drawable) :
    ∃ before, wait = some before ∧ snapshot wait signal drawable = [.wait before, .signal value] := by
  cases wait <;> cases signal <;> cases drawable <;> simp_all [snapshot]

/-- With both of its own backend and a texture that can be drawn from, nothing changed. -/
theorem the_same_with_its_own (before after : Nat) (drawable : Bool) :
    snapshot (some before) (some after) drawable = snapshot_as_it_was (some before) (some after) drawable := by
  cases drawable <;> rfl

/-- Counterexample: before, a foreign second semaphore left a wait without its signal. -/
theorem a_wait_was_left_alone : snapshot_as_it_was (some 1) none true = [.wait 1] := rfl

end FerroLean.Src.Skia.FerroUISkiaGanesh.ForeignSemaphores
