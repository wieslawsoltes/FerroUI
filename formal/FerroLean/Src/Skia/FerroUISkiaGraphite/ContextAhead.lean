import FerroLean.Src.FerroUIPlatformCore.MadeAhead

/-!
  # FerroLean.Src.Skia.FerroUISkiaGraphite.ContextAhead

  The context of the first window, made with the device while the application is still starting
  (`src/Skia/FerroUI.Skia.Graphite/metal/context_ahead.rs`). It lies in a place for one value (`MadeAhead`) with the device and
  the queue it was made for, and a window takes it only for these two.
-/

namespace FerroLean.Src.Skia.FerroUISkiaGraphite.ContextAhead
open FerroLean.Src.FerroUIPlatformCore.MadeAhead

structure Made where
  device : Nat
  queue : Nat
  context : Nat

/-- What a window of a device and a queue asks for (`take_from`). -/
def isFor (device queue : Nat) (made : Made) : Bool := decide (made.device = device ∧ made.queue = queue)

/-- A window never draws with the context of another device or queue. -/
theorem a_context_is_that_of_the_device (device queue : Nat) (place : Place Made) (made : Made)
    (h : answer (isFor device queue) place = .gives made) : made.device = device ∧ made.queue = queue :=
  of_decide_eq_true (given_to_whom_it_is_meant_for _ place made h)

/-- A window of another device leaves it to the window it was made for. -/
theorem it_stays_for_its_own_window (device queue : Nat) (made : Made) (other : ¬(made.device = device ∧ made.queue = queue)) :
    after (isFor device queue) (.made made) = .made made ∧ answer (isFor made.device made.queue) (.made made) = .gives made := by
  refine ⟨(another_one_stays _ made (decide_eq_false other)).1, ?_⟩
  rcases asked (isFor made.device made.queue) made with ⟨_, _, given⟩ | ⟨no, _⟩
  · exact given
  · exact absurd ⟨rfl, rfl⟩ (of_decide_eq_false no)

end FerroLean.Src.Skia.FerroUISkiaGraphite.ContextAhead
