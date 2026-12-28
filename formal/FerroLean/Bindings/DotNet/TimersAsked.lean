/-!
  # FerroLean.Bindings.DotNet.TimersAsked

  FerroUI has the timers of .NET. What becomes of one is noted in memory both sides have (`shared::timers::note`), on the thread of the dispatcher: another
  thread sends .NET a job that notes it there.

  Of the notes of a timer only the last one is there, and one job waits for all of them. It has the highest priority, and FerroUI also takes the notes before
  a tick. For every history a timer does what was noted last when no job is on its way, and .NET hears no tick of a timer that has ended or begun again.
-/

namespace FerroLean.Bindings.DotNet.TimersAsked

/-- What is noted of a timer: how long it waits for each tick, or no more ticks. -/
abbrev Wish := Option Nat

/-- What the timer of FerroUI does, the note of it and whether it begins with that, how many jobs are on their way, and what was noted last. -/
structure State where
  runs : Wish
  noted : Option (Wish × Bool)
  sent : Nat
  last : Wish
  deriving DecidableEq

inductive Act where
  | note (wish : Wish) (begins : Bool)
  /-- FerroUI takes the notes, before a tick. -/
  | taken
  /-- The job has its turn. -/
  | arrives

def State.take (s : State) : State :=
  match s.noted with
  | some (wish, _) => { s with runs := wish, noted := none }
  | none => s

def State.step (s : State) : Act → State
  | .note wish begins => { s with noted := some (wish, begins), sent := if s.sent = 0 then 1 else s.sent, last := wish }
  | .taken => s.take
  | .arrives => { s.take with sent := 0 }

/-- The note has what counts last and a job on its way; without one, the timer does what was noted last. One job at most is on its way. -/
def State.fits (s : State) : Prop :=
  s.sent ≤ 1 ∧ match s.noted with
  | some (wish, _) => wish = s.last ∧ s.sent = 1
  | none => s.runs = s.last

theorem step_fits (s : State) (act : Act) (fits : s.fits) : (s.step act).fits := by
  obtain ⟨one, rest⟩ := fits
  cases act with
  | note wish begins =>
    refine ⟨?_, rfl, ?_⟩ <;> simp only [State.step] <;> split <;> omega
  | taken =>
    simp only [State.step, State.take]
    cases noted : s.noted with
    | none => simp only [noted] at rest; exact ⟨one, by simp only [noted]; exact rest⟩
    | some note => simp only [noted] at rest; exact ⟨one, rest.1⟩
  | arrives =>
    simp only [State.step, State.take]
    cases noted : s.noted with
    | none => simp only [noted] at rest; exact ⟨by simp, by simp only [noted]; exact rest⟩
    | some note => simp only [noted] at rest; exact ⟨by simp, rest.1⟩

def new : State := ⟨none, none, 0, none⟩

theorem all_fit (acts : List Act) (s : State) (fits : s.fits) : (acts.foldl State.step s).fits := by
  induction acts generalizing s with
  | nil => exact fits
  | cons act rest ih => exact ih (s.step act) (step_fits s act fits)

theorem new_fits : new.fits := ⟨by decide, rfl⟩

/-- Whatever is noted: when no job is on its way, the timer does what was noted last. -/
theorem what_was_asked_last_is_done (acts : List Act) (noneSent : (acts.foldl State.step new).sent = 0) :
    (acts.foldl State.step new).runs = (acts.foldl State.step new).last := by
  have fits := (all_fit acts new new_fits).2
  split at fits
  · omega
  · exact fits

/-- Whether .NET hears a tick of the timer: unless a note says that it has ended or begun again since that was due. -/
def State.isHeard (s : State) : Bool :=
  s.runs.isSome && match s.noted with
  | some (wish, begins) => wish.isSome && !begins
  | none => true

/-- No tick is heard after the end of the timer, whatever FerroUI knows of that. -/
theorem no_tick_from_before (acts : List Act) (isHeard : (acts.foldl State.step new).isHeard = true) :
    (acts.foldl State.step new).last.isSome = true := by
  have fits := (all_fit acts new new_fits).2
  simp only [State.isHeard, Bool.and_eq_true] at isHeard
  split at fits
  next wish begins noted =>
    have there := isHeard.2
    simp only [noted, Bool.and_eq_true] at there
    rw [← fits.1]; exact there.1
  next noted => rw [← fits]; exact isHeard.1

/-- However many changes are noted before the dispatcher has its turn, one job waits for them. -/
theorem many_are_one_job (acts : List Act) : (acts.foldl State.step new).sent ≤ 1 :=
  (all_fit acts new new_fits).1

/-- Counterexample: the timer runs, and .NET stops it. Where a tick goes by the timer of FerroUI alone, it is heard after that. -/
theorem left_there_a_stopped_timer_runs :
    let stopped := [.note (some 5) true, .arrives, .note none false].foldl State.step new
    stopped.runs.isSome = true ∧ stopped.last = none ∧ stopped.isHeard = false := by
  decide

end FerroLean.Bindings.DotNet.TimersAsked
