/-!
  # FerroLean.Src.FerroUIPlatformCore.AwaitedState

  A state that another thread may wait for (`src/FerroUI.Platform.Core/threading/awaited.rs`, `Awaited::wait` and `Held::tell`).

  The state has a lock of its own, and all threads that wait sleep at one place of the process, whose lock is `WAITING`. Who waits has `WAITING` from
  before the look at the state until it sleeps. Who changes the state takes the note that somebody waits, gives the state back, and takes `WAITING` for a
  moment before it wakes the sleepers: one that has seen the state as it was sleeps by then.

  The model has one thread that waits and one that changes the state, as often as it likes and to whatever it likes. Each step is what one of them does
  at once for the other one. A sleeper may also wake without a reason, as the system allows, and as it does when it is woken for the state of another one;
  no law relies on that. A wait with a limit ends sooner, and is not in the model.
-/

namespace FerroLean.Src.FerroUIPlatformCore.AwaitedState

/-- Where the thread is that waits. -/
inductive Waiter where
  /-- `wait` begins. -/
  | away
  /-- It has `WAITING`, and takes the state. -/
  | atState
  /-- It has the state too, and looks at it. -/
  | looks
  /-- The state was not done. It is noted that somebody waits, and the state is given back; `WAITING` is not yet. -/
  | leaves
  /-- It gave up `WAITING` in the moment in which it fell asleep. -/
  | asleep
  /-- It was woken, and takes `WAITING` again. -/
  | woken
  /-- `wait` has returned. -/
  | ended
  deriving DecidableEq

/-- Where the thread is that changes the state. -/
inductive Teller where
  | away
  /-- It has the state. -/
  | has
  /-- It has changed it, and `tell` begins. -/
  | changed
  /-- It took the note whether somebody waits. -/
  | took (isAwaited : Bool)
  /-- It gave the state back. -/
  | gaveBack (isAwaited : Bool)
  /-- It has `WAITING`. -/
  | atWaiting
  /-- It gave `WAITING` back, and wakes the sleepers. -/
  | notifies
  deriving DecidableEq

structure World where
  waiter : Waiter
  teller : Teller
  /-- What is waited for is there. -/
  isDone : Bool
  /-- The note that somebody waits. -/
  isAwaited : Bool
  deriving DecidableEq

/-- It has `WAITING`. -/
def Waiter.hasWaiting : Waiter → Bool
  | .atState | .looks | .leaves => true
  | _ => false

/-- It has the state. -/
def Teller.hasState : Teller → Bool
  | .has | .changed | .took _ => true
  | _ => false

/-- The next step of who waits: none where it needs a lock that the other one has. -/
def waits (w : World) : List World :=
  match w.waiter with
  | .away | .woken => if w.teller = .atWaiting then [] else [{ w with waiter := .atState }]
  | .atState => if w.teller.hasState then [] else [{ w with waiter := .looks }]
  | .looks => if w.isDone then [{ w with waiter := .ended }] else [{ w with waiter := .leaves, isAwaited := true }]
  | .leaves => [{ w with waiter := .asleep }]
  | .asleep | .ended => []

/-- The next step of who changes the state. `takesWaiting` is false for a `tell` that does not take `WAITING`. -/
def tells (takesWaiting : Bool) (w : World) : List World :=
  match w.teller with
  | .away => if w.waiter = .looks then [] else [{ w with teller := .has }]
  | .has => [{ w with teller := .changed, isDone := false }, { w with teller := .changed, isDone := true }]
  | .changed => [{ w with teller := .took w.isAwaited, isAwaited := false }]
  | .took isAwaited => [{ w with teller := .gaveBack isAwaited }]
  | .gaveBack false => [{ w with teller := .away }]
  | .gaveBack true =>
    if takesWaiting then (if w.waiter.hasWaiting then [] else [{ w with teller := .atWaiting }]) else [{ w with teller := .notifies }]
  | .atWaiting => [{ w with teller := .notifies }]
  | .notifies => [{ w with teller := .away, waiter := if w.waiter = .asleep then .woken else w.waiter }]

/-- A sleeper wakes, and nobody has told it. -/
def wakes (w : World) : List World :=
  if w.waiter = .asleep then [{ w with waiter := .woken }] else []

def next (takesWaiting : Bool) (w : World) : List World :=
  waits w ++ tells takesWaiting w ++ wakes w

/-- What the steps lead to, in whatever order they come. -/
inductive Run (takesWaiting : Bool) : World → Prop where
  | start (isDone : Bool) : Run takesWaiting ⟨.away, .away, isDone, false⟩
  | step {w after : World} (before : Run takesWaiting w) (one : after ∈ next takesWaiting w) : Run takesWaiting after

/-- Who sleeps, or is about to, will be woken by the `tell` that has begun. -/
def isTold (w : World) : Bool :=
  match w.teller with
  | .away | .has => false
  | .changed => w.isAwaited
  | .took isAwaited | .gaveBack isAwaited => isAwaited
  | .atWaiting | .notifies => decide (w.waiter = .asleep)

/-- Who sleeps, or is about to, is told, or it saw the state as it is and the note is there for the next change. -/
def isSafe (w : World) : Bool :=
  match w.waiter with
  | .leaves | .asleep => isTold w || (!w.isDone && w.isAwaited)
  | _ => true

theorem each_step_is_safe (w : World) : isSafe w = true → ∀ after ∈ next true w, isSafe after = true := by
  obtain ⟨waiter, teller, isDone, isAwaited⟩ := w
  rcases teller with _ | _ | _ | ⟨_ | _⟩ | ⟨_ | _⟩ | _ | _ <;> cases waiter <;> cases isDone <;> cases isAwaited <;> decide

theorem safe_in_every_order {w : World} (run : Run true w) : isSafe w = true := by
  induction run with
  | start _ => rfl
  | step _ one ih => exact each_step_is_safe _ ih _ one

/-- Where who waits is after its next step. -/
def goesOn (w : World) : World := (waits w).headD w

/-- In whatever order the steps come: when a change is told and the state is done, who waits does not sleep, and its next three steps, none of which has to
wait for a lock, lead it out of `wait`. -/
theorem nobody_sleeps_through_what_is_told {w : World} (run : Run true w) (over : w.teller = .away) (done : w.isDone = true) :
    w.waiter ≠ .asleep ∧ (goesOn (goesOn (goesOn w))).waiter = .ended := by
  have each : ∀ (waiter : Waiter) (isAwaited : Bool), isSafe ⟨waiter, .away, true, isAwaited⟩ = true →
      waiter ≠ .asleep ∧ (goesOn (goesOn (goesOn ⟨waiter, .away, true, isAwaited⟩))).waiter = .ended := by
    intro waiter isAwaited
    cases waiter <;> cases isAwaited <;> decide
  obtain ⟨waiter, teller, isDone, isAwaited⟩ := w
  dsimp only at over done
  subst over done
  exact each waiter isAwaited (safe_in_every_order run)

/-- The two locks never hold both up: a `tell` that has begun can go on, or who waits has `WAITING` and can; and who waits and does not sleep can go on, or
the other one is in a `tell` and can. -/
theorem one_of_the_two_can_go_on (w : World) :
    (w.teller ≠ .away → tells true w ≠ [] ∨ w.waiter.hasWaiting = true ∧ waits w ≠ []) ∧
      (w.waiter ≠ .asleep → w.waiter ≠ .ended → waits w ≠ [] ∨ w.teller ≠ .away ∧ tells true w ≠ []) := by
  obtain ⟨waiter, teller, isDone, isAwaited⟩ := w
  rcases teller with _ | _ | _ | ⟨_ | _⟩ | ⟨_ | _⟩ | _ | _ <;> cases waiter <;> cases isDone <;> cases isAwaited <;> decide

/-- Counterexample: a `tell` that does not take `WAITING` wakes nobody where the other one has looked and does not sleep yet. It falls asleep then, the state
is done, nobody is about to tell it, and it has no step of its own. -/
theorem without_the_lock_a_change_is_missed :
    ∃ w, Run false w ∧ w.teller = .away ∧ w.isDone = true ∧ w.waiter = .asleep ∧ waits w = [] := by
  have begins : Run false ⟨.away, .away, false, false⟩ := .start false
  have hasWaiting : Run false ⟨.atState, .away, false, false⟩ := .step begins (by decide)
  have looks : Run false ⟨.looks, .away, false, false⟩ := .step hasWaiting (by decide)
  have leaves : Run false ⟨.leaves, .away, false, true⟩ := .step looks (by decide)
  have has : Run false ⟨.leaves, .has, false, true⟩ := .step leaves (by decide)
  have changed : Run false ⟨.leaves, .changed, true, true⟩ := .step has (by decide)
  have took : Run false ⟨.leaves, .took true, true, false⟩ := .step changed (by decide)
  have gaveBack : Run false ⟨.leaves, .gaveBack true, true, false⟩ := .step took (by decide)
  have notifies : Run false ⟨.leaves, .notifies, true, false⟩ := .step gaveBack (by decide)
  have over : Run false ⟨.leaves, .away, true, false⟩ := .step notifies (by decide)
  have asleep : Run false ⟨.asleep, .away, true, false⟩ := .step over (by decide)
  exact ⟨_, asleep, rfl, rfl, rfl, rfl⟩

end FerroLean.Src.FerroUIPlatformCore.AwaitedState
