/-!
  # FerroLean.Bindings.Avalonia.TurnsWait

  A job of .NET waits in the queue of .NET, and FerroUI has a turn for it (`FerroJobQueue`, `managed_jobs.rs`, `Dispatcher::post_turn`).

  The two sides change on their own: a job is taken back or gets another priority and its turn stays; another thread queues a job of a higher
  priority after FerroUI chose a turn; a job fails, and the turns that come wait until who runs the jobs is back. For every history of these
  there is a turn for each job at its own priority, so that no job is forgotten. A turn too many finds no job, and does nothing.
-/

namespace FerroLean.Bindings.Avalonia.TurnsWait

/-- How many there are at each priority. -/
abbrev Count := Nat → Nat

def Count.more (f : Count) (p : Nat) : Count := fun q => if q = p then f q + 1 else f q
def Count.less (f : Count) (p : Nat) : Count := fun q => if q = p then f q - 1 else f q

/-- The jobs that wait in .NET, the turns in the queue of FerroUI, and those that wait until who runs the jobs is back. -/
structure State where
  jobs : Count
  turns : Count
  aside : Count

/-- What happens. `run p top` is the turn of priority `p` when the first job has the priority `top`. -/
inductive Act where
  | post (p : Nat)
  | change (p now : Nat)
  | takeBack (p : Nat)
  | run (p : Nat) (top : Option Nat)
  | wait (p : Nat)
  | back

/-- What .NET does with a turn (`FerroJobQueue.RunFirst`): the first job runs unless its priority is lower than that of the turn, and a turn that ran one of
a higher priority is given again. -/
def State.ran (s : State) (p : Nat) : Option Nat → State
  | none => { s with turns := s.turns.less p }
  | some q =>
    if q < p then { s with turns := s.turns.less p }
    else if q = p then { s with jobs := s.jobs.less p, turns := s.turns.less p }
    else { s with jobs := s.jobs.less q, turns := (s.turns.less p).more p }

def State.step (s : State) : Act → State
  | .post p => { s with jobs := s.jobs.more p, turns := s.turns.more p }
  | .change p now => { s with jobs := (s.jobs.less p).more now, turns := s.turns.more now }
  | .takeBack p => { s with jobs := s.jobs.less p }
  | .run p top => s.ran p top
  | .wait p => { s with turns := s.turns.less p, aside := s.aside.more p }
  | .back => { s with turns := fun q => s.turns q + s.aside q, aside := fun _ => 0 }

/-- What can happen: a turn that is there comes, and the first job is one of the highest priority. -/
def State.may (s : State) : Act → Prop
  | .change p _ => 0 < s.jobs p
  | .run p none => 0 < s.turns p ∧ ∀ r, s.jobs r = 0
  | .run p (some q) => 0 < s.turns p ∧ 0 < s.jobs q ∧ ∀ r, q < r → s.jobs r = 0
  | .wait p => 0 < s.turns p
  | _ => True

/-- Each job has a turn. -/
def State.fits (s : State) : Prop := ∀ p, s.jobs p ≤ s.turns p + s.aside p

theorem step_fits (s : State) (act : Act) (can : s.may act) (fits : s.fits) : (s.step act).fits := by
  intro r
  have here := fits r
  cases act with
  | post p => simp only [State.step, Count.more]; split <;> omega
  | change p now => simp only [State.step, Count.more, Count.less]; (repeat' split) <;> omega
  | takeBack p => simp only [State.step, Count.less]; split <;> omega
  | wait p =>
    simp only [State.step, Count.more, Count.less]
    split
    · next same => subst same; simp only [State.may] at can; omega
    · omega
  | back => simp only [State.step]; omega
  | run p top =>
    cases top with
    | none =>
      have nothing := can.2 r
      simp only [State.step, State.ran, Count.less]; omega
    | some q =>
      obtain ⟨hasTurn, _, above⟩ := can
      simp only [State.step, State.ran]
      split
      · next lower =>
        simp only [Count.less]
        split
        · next same => subst same; have nothing := above r lower; omega
        · omega
      · split
        · simp only [Count.less]; split <;> omega
        · simp only [Count.less, Count.more]
          by_cases same : r = p
          · subst same; simp only [ite_true]; split <;> omega
          · simp only [same, ite_false]; split <;> omega

/-- A history that can happen. -/
def State.lives (s : State) : List Act → Prop
  | [] => True
  | act :: rest => s.may act ∧ (s.step act).lives rest

theorem all_fit (acts : List Act) (s : State) (lives : s.lives acts) (fits : s.fits) : (acts.foldl State.step s).fits := by
  induction acts generalizing s with
  | nil => exact fits
  | cons act rest ih => exact ih (s.step act) lives.2 (step_fits s act lives.1 fits)

def empty : State := ⟨fun _ => 0, fun _ => 0, fun _ => 0⟩

/-- Whatever happened: when FerroUI has no turn left, and none waits for who runs the jobs, .NET has no job left. -/
theorem no_job_is_forgotten (acts : List Act) (lives : empty.lives acts) (p : Nat)
    (noTurn : (acts.foldl State.step empty).turns p = 0) (noneAside : (acts.foldl State.step empty).aside p = 0) :
    (acts.foldl State.step empty).jobs p = 0 := by
  have fits := all_fit acts empty lives (fun _ => Nat.le_refl 0) p
  omega

/-- Counterexample: without the turn that is given again, a job of priority 1 waits for nobody after one of priority 2 ran at its turn, when that turn was
taken before the job of priority 2 was queued. The turn of priority 2 finds the job of priority 1 below it. -/
theorem without_another_turn_one_is_forgotten :
    let after := ((empty.step (.post 1)).step (.post 2))
    let ran : State := { after with jobs := after.jobs.less 2, turns := after.turns.less 1 }
    (ran.step (.run 2 (some 1))).jobs 1 = 1 ∧ (ran.step (.run 2 (some 1))).turns 1 = 0 := by
  decide

end FerroLean.Bindings.Avalonia.TurnsWait
