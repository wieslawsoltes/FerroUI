import FerroLean.Src.FerroUIPlatformCore.MadeAhead

/-!
  # FerroLean.Src.Skia.FerroUISkia.StartAhead

  What the renderer makes on a thread of its own while the application is still starting (`src/Skia/FerroUI.Skia/start_ahead.rs`):
  the promise is asked for before the thread is started. The first window may ask for its context at any moment.
-/

namespace FerroLean.Src.Skia.FerroUISkia.StartAhead
open FerroLean.Src.FerroUIPlatformCore.MadeAhead

/-- When the first window asks: before the promise, or after it, while the context is made or when it is there. -/
inductive Asks where
  | first
  | later

/-- How many contexts are made: by the thread, which has something to do only with a promise and may fail (`works`), and by the window
    where it is given none. One that waits asks again when the promise has ended. -/
def contexts (asks : Asks) (works : Bool) : Nat :=
  let all := fun _ : Unit => true
  let made : Place Unit := match works with | true => .made () | false => .over
  let fromThread := match works with | true => 1 | false => 0
  match asks with
  | .first => match promise (after all .free) with
    | .promised => 1 + fromThread
    | _ => 1
  | .later => match answer all (settle made (promise .free)) with
    | .gives _ => fromThread
    | _ => fromThread + 1

/-- One context is made for the first window, in whatever order the two come, and also where the thread could not make it. -/
theorem one_context_in_every_order (asks : Asks) (works : Bool) : contexts asks works = 1 := by
  cases asks <;> cases works <;> rfl

/-- Counterexample: a window that asks while nothing is promised yet, and a thread that promises only then and makes it all the same. -/
theorem made_without_a_promise_there_are_two : (match answer (fun _ : Unit => true) .free with | .nothing => 1 | _ => 0) + 1 = 2 := rfl

end FerroLean.Src.Skia.FerroUISkia.StartAhead
