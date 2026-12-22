/-!
  # FerroLean.Bindings.Avalonia.TimersAsked

  FerroUI has the timers of .NET on the thread of their dispatcher, and any thread starts, changes and stops one (`ferro_avalonia_jobs_timer`).

  The thread of the dispatcher does it at once. Another one leaves what it asks beside the timer and sends a job, unless one is on its way: that does what
  was asked last. What the thread of the dispatcher asks takes back what waits, which was asked before. For every history the timer does what was asked last
  when no job is on its way, and it never ticks as something from before.
-/

namespace FerroLean.Bindings.Avalonia.TimersAsked

/-- What is asked of a timer: how long it waits for each tick, or no more ticks. -/
abbrev Wish := Option Nat

/-- What the timer of FerroUI does, what waits for the thread of the dispatcher, how many jobs are on their way, and what was asked last. -/
structure State where
  runs : Wish
  waits : Option Wish
  sent : Nat
  last : Wish

inductive Act where
  | here (wish : Wish)
  | there (wish : Wish)
  | arrives

def State.step (s : State) : Act → State
  | .here wish => { s with runs := wish, waits := none, last := wish }
  | .there wish => { s with waits := some wish, sent := if s.waits = none then s.sent + 1 else s.sent, last := wish }
  | .arrives =>
    match s.waits with
    | some wish => { s with runs := wish, waits := none, sent := s.sent - 1 }
    | none => { s with sent := s.sent - 1 }

/-- What waits was asked last and has a job on its way; where nothing waits, the timer does what was asked last. -/
def State.fits (s : State) : Prop :=
  match s.waits with
  | some wish => wish = s.last ∧ 0 < s.sent
  | none => s.runs = s.last

theorem step_fits (s : State) (act : Act) (fits : s.fits) : (s.step act).fits := by
  cases act with
  | here wish => simp [State.step, State.fits]
  | there wish =>
    simp only [State.step, State.fits]
    cases waits : s.waits with
    | none => simp
    | some before => simp only [State.fits, waits] at fits; simp [fits.2]
  | arrives =>
    cases waits : s.waits with
    | none => simp only [State.step, State.fits, waits] at fits ⊢; exact fits
    | some before => simp only [State.step, State.fits, waits] at fits ⊢; exact fits.1

def new : State := ⟨none, none, 0, none⟩

theorem all_fit (acts : List Act) (s : State) (fits : s.fits) : (acts.foldl State.step s).fits := by
  induction acts generalizing s with
  | nil => exact fits
  | cons act rest ih => exact ih (s.step act) (step_fits s act fits)

/-- Whatever threads asked for: when no job is on its way, the timer does what was asked last. -/
theorem what_was_asked_last_is_done (acts : List Act) (noneSent : (acts.foldl State.step new).sent = 0) :
    (acts.foldl State.step new).runs = (acts.foldl State.step new).last := by
  have fits := all_fit acts new rfl
  simp only [State.fits] at fits
  split at fits
  · omega
  · exact fits

/-- A tick that is given only where nothing waits is one of the timer as it was asked for last: none comes after a stop. -/
theorem no_tick_from_before (acts : List Act) (nothingWaits : (acts.foldl State.step new).waits = none) :
    (acts.foldl State.step new).runs = (acts.foldl State.step new).last := by
  have fits := all_fit acts new rfl
  simp only [State.fits, nothingWaits] at fits
  exact fits

/-- Many changes on another thread before the dispatcher has its turn are one job. -/
theorem many_are_one_job (s : State) (wishes : List Wish) (first : Wish) (nothingWaits : s.waits = none) :
    ((wishes.map Act.there).foldl State.step (s.step (.there first))).sent = s.sent + 1 := by
  have go : ∀ (rest : List Wish) (t : State), t.waits ≠ none → ((rest.map Act.there).foldl State.step t).sent = t.sent := by
    intro rest
    induction rest with
    | nil => intro t _; rfl
    | cons wish rest ih =>
      intro t waits
      simp only [List.map_cons, List.foldl_cons]
      rw [ih (t.step (.there wish)) (by simp [State.step])]
      simp [State.step, waits]
  rw [go wishes (s.step (.there first)) (by simp [State.step])]
  simp [State.step, nothingWaits]

/-- Counterexample: a thread starts the timer and that of the dispatcher stops it. Where the stop leaves what waits, the timer runs after both. -/
theorem left_there_a_stopped_timer_runs :
    let stopped : State := { new.step (.there (some 5)) with runs := none, last := none }
    (stopped.step .arrives).runs = some 5 ∧ (stopped.step .arrives).last = none := by
  exact ⟨rfl, rfl⟩

end FerroLean.Bindings.Avalonia.TimersAsked
