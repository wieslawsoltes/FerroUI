/-!
  # FerroLean.Src.FerroUIGraphicsContracts.RefusedImports

  A backend that refuses an import or a picture of an image has to give something back, where nothing unwinds: an object that has nothing and
  does nothing (`src/FerroUI.Base/platform/refused.rs`). The compositor looks whether something was refused before it keeps what it got.

  * Nobody but the compositor sees such an object, and a surface keeps the picture it had.
  * The caller of the job hears the refusal.
-/

namespace FerroLean.Src.FerroUIGraphicsContracts.RefusedImports

/-- What a function of a backend gave, and whether it refused. -/
structure Given where
  object : Nat
  refused : Bool

structure Surface where
  shown : Option Nat := none
  failures : Nat := 0

/-- A job that takes a picture of an image and has a surface show it (`unless_refused!`). -/
def update (s : Surface) (got : Given) : Surface :=
  if got.refused then { s with failures := s.failures + 1 } else { s with shown := some got.object }

theorem a_refused_picture_changes_nothing (s : Surface) (object : Nat) : (update s ⟨object, true⟩).shown = s.shown := rfl

/-- What a surface shows after any jobs was given by one that was not refused, or was there before. -/
theorem only_what_was_given_is_shown (jobs : List Given) : ∀ s : Surface,
    (jobs.foldl update s).shown = s.shown ∨ ∃ got ∈ jobs, got.refused = false ∧ (jobs.foldl update s).shown = some got.object := by
  induction jobs with
  | nil => intro s; exact Or.inl rfl
  | cons job rest ih =>
    intro s
    rcases ih (update s job) with same | ⟨got, there, fine, shown⟩
    · cases is : job.refused with
      | true => exact Or.inl (by simpa [update, is] using same)
      | false => exact Or.inr ⟨job, List.mem_cons_self, is, by simpa [update, is] using same⟩
    · exact Or.inr ⟨got, List.mem_cons_of_mem _ there, fine, shown⟩

/-- Each refusal is heard, once. -/
theorem each_refusal_is_heard (jobs : List Given) : ∀ s : Surface,
    (jobs.foldl update s).failures = s.failures + (jobs.filter (·.refused)).length := by
  induction jobs with
  | nil => intro s; rfl
  | cons job rest ih =>
    intro s
    have heard : (update s job).failures = s.failures + if job.refused then 1 else 0 := by cases is : job.refused <;> simp [update, is]
    have more : ((job :: rest).filter (·.refused)).length = (rest.filter (·.refused)).length + if job.refused then 1 else 0 := by
      cases is : job.refused <;> simp [is]
    rw [List.foldl_cons, ih, heard, more]
    omega

end FerroLean.Src.FerroUIGraphicsContracts.RefusedImports
