/-!
  # FerroLean.Bindings.Avalonia.SharedOptions

  The options of the platform without a screen (`native/src/members_headless.rs`, `SharedHeadlessOptions`). There is one copy of them. The
  application has a handle, which names the place where they lie; the platform and its windows hold the place itself, and read it whenever
  they need an option. A handle that was released names nothing, and no handle is given twice.
-/

namespace FerroLean.Bindings.Avalonia.SharedOptions

variable {O : Type}

structure State (O : Type) where
  /-- The place a handle names. -/
  names : Nat → Option Nat
  /-- What lies at a place. -/
  lies : Nat → O
  /-- The next handle, and the next place. -/
  next : Nat

inductive Step (O : Type) where
  /-- `…_options_new`. -/
  | make (options : O)
  /-- `…_options_set_…`, for one of the options or for several. -/
  | change (h : Nat) (f : O → O)
  /-- The object of .NET is gone. -/
  | release (h : Nat)

def step (s : State O) : Step O → State O
  | .make o => ⟨fun h => if h = s.next then some s.next else s.names h, fun p => if p = s.next then o else s.lies p, s.next + 1⟩
  | .change h f => match s.names h with
    | none => s
    | some p => { s with lies := fun q => if q = p then f (s.lies q) else s.lies q }
  | .release h => { s with names := fun k => if k = h then none else s.names k }

def run (s : State O) (steps : List (Step O)) : State O := steps.foldl step s

/-- What the application reads through a handle. The platform reads `lies` of the place it holds. -/
def read (s : State O) (h : Nat) : Option O := (s.names h).map s.lies

/-- The next read after a change sees it. -/
theorem a_change_is_read_next (s : State O) (h : Nat) (f : O → O) : read (step s (.change h f)) h = (read s h).map f := by
  unfold read step
  cases c : s.names h <;> simp [c]

/-- So does the platform, and a window that was opened long before. -/
theorem the_platform_reads_it_too (s : State O) (h p : Nat) (f : O → O) (c : s.names h = some p) :
    (step s (.change h f)).lies p = f (s.lies p) ∧ ∀ q, q ≠ p → (step s (.change h f)).lies q = s.lies q := by
  simp only [step, c, ite_true, true_and]
  exact fun q other => by simp [other]

/-- Nothing is read through the handle of an object that is gone, whatever comes after it: neither its options nor those of another one. -/
theorem nothing_is_read_after_the_object_is_gone (s : State O) (h : Nat) (given : h < s.next) (after : List (Step O)) :
    read (run (step s (.release h)) after) h = none := by
  suffices ∀ s : State O, s.names h = none → h < s.next → (run s after).names h = none by
    simp [read, this (step s (.release h)) (by simp [step]) given]
  induction after with
  | nil => exact fun _ gone _ => gone
  | cons a rest ih =>
    intro s gone given
    refine ih (step s a) ?_ ?_
    · cases a with
      | make o => simpa [step, Nat.ne_of_lt given] using gone
      | change k f => cases c : s.names k <;> simp [step, c, gone]
      | release k => simp [step, gone]
    · cases a with
      | make o => exact Nat.lt_succ_of_lt given
      | change k f => cases c : s.names k <;> simpa [step, c] using given
      | release k => exact given

/-- Nor changed. -/
theorem nothing_changes_after_the_object_is_gone (s : State O) (h : Nat) (f : O → O) :
    step (step s (.release h)) (.change h f) = step s (.release h) := by simp [step]

/-- The platform keeps the options it uses, as they were last. -/
theorem the_platform_keeps_its_options (s : State O) (h : Nat) : (step s (.release h)).lies = s.lies := rfl

/-- A platform that copies its options when it starts misses the next change: why there is one copy. -/
theorem a_copy_misses_a_change :
    let s : State Nat := run ⟨fun _ => none, fun _ => 0, 0⟩ [.make 60]
    let copy := s.lies 0
    read (step s (.change 0 fun _ => 30)) 0 = some 30 ∧ copy = 60 := ⟨rfl, rfl⟩

end FerroLean.Bindings.Avalonia.SharedOptions
