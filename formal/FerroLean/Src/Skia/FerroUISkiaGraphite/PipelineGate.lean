/-!
  # FerroLean.Src.Skia.FerroUISkiaGraphite.PipelineGate

  Skia keeps the code of the effects of a context in an array that moves when it grows, and a thread that compiles a pipeline reads entries of it.

  * The gate (`src/Skia/FerroUI.Skia.Graphite/graphite/pipeline_gate.rs`) lets many compile, or one be alone; only who is alone adds an entry. A job of the pool that
    comes meanwhile is put off, and is handed back when nobody is alone and nobody waits to be.
  * The list of the effects a context has the code of (`src/Skia/FerroUI.Skia.Graphite/graphite/effect_entries.rs`) says which effect is new to it, and is drawn once,
    alone, before the frame draws it. A context that is lost draws nothing, and its list stays as it is.
-/

namespace FerroLean.Src.Skia.FerroUISkiaGraphite.PipelineGate

structure Gate where
  compiling : Nat := 0
  isAlone : Bool := false
  waiting : Nat := 0
  putOff : Nat := 0
  /-- Entries that were added while a thread compiled. -/
  torn : Nat := 0
  deriving DecidableEq

inductive Step where
  /-- A thread asks to compile, and waits outside while it may not. -/
  | compile
  /-- A job of the pool comes: it compiles, or is put off. -/
  | job
  | compiled
  /-- A thread that finds somebody inside waits to be alone. -/
  | wait
  /-- One that waited is alone. -/
  | enter
  /-- A thread is alone at once, or gives up. -/
  | tryAlone
  /-- Who is alone adds an entry. -/
  | add
  | leave

/-- Jobs that were put off go back to the pool where nobody is alone and nobody waits. -/
def release (g : Gate) : Gate := if g.isAlone || decide (0 < g.waiting) then g else { g with putOff := 0 }

def step (g : Gate) : Step → Gate
  | .compile => if g.isAlone || decide (0 < g.waiting) then g else { g with compiling := g.compiling + 1 }
  | .job => if g.isAlone || decide (0 < g.waiting) then { g with putOff := g.putOff + 1 } else { g with compiling := g.compiling + 1 }
  | .compiled => if 0 < g.compiling then release { g with compiling := g.compiling - 1 } else g
  | .wait => if g.isAlone || decide (0 < g.compiling) then { g with waiting := g.waiting + 1 } else g
  | .enter => if g.isAlone || decide (0 < g.compiling) || decide (g.waiting = 0) then g else { g with waiting := g.waiting - 1, isAlone := true }
  | .tryAlone => if g.isAlone || decide (0 < g.compiling) || decide (0 < g.waiting) then g else { g with isAlone := true }
  | .add => if g.isAlone then { g with torn := g.torn + g.compiling } else g
  | .leave => if g.isAlone then release { g with isAlone := false } else g

/-- Who is alone is alone, no entry came while somebody read, and a job is put off only while somebody will hand it back. -/
def IsSound (g : Gate) : Prop :=
  (g.isAlone = true → g.compiling = 0) ∧ g.torn = 0 ∧ (0 < g.putOff → g.isAlone = true ∨ 0 < g.waiting)

theorem each_step_is_sound (g : Gate) (s : Step) (sound : IsSound g) : IsSound (step g s) := by
  obtain ⟨compiling, isAlone, waiting, putOff, torn⟩ := g
  obtain ⟨alone, whole, back⟩ := sound
  simp only at alone whole back
  cases isAlone <;> cases s <;> simp only [step, release, IsSound] <;>
    (repeat' split) <;> simp_all <;> omega

theorem no_entry_moves_under_a_reader (steps : List Step) : IsSound (steps.foldl step {}) := by
  suffices h : ∀ g, IsSound g → IsSound (steps.foldl step g) from h {} ⟨fun _ => rfl, rfl, fun some => absurd some (by decide)⟩
  induction steps with
  | nil => exact fun _ sound => sound
  | cons s rest later => exact fun g sound => later _ (each_step_is_sound g s sound)

/-- When nobody is alone and nobody waits, no job is left behind. -/
theorem no_job_is_forgotten (steps : List Step) (notAlone : (steps.foldl step {}).isAlone = false) (none : (steps.foldl step {}).waiting = 0) :
    (steps.foldl step {}).putOff = 0 := by
  have back := (no_entry_moves_under_a_reader steps).2.2
  rw [notAlone, none] at back
  simp only [Bool.false_eq_true, Nat.lt_irrefl, or_self, imp_false] at back
  omega

/-- An effect: which program it is, and its text. Two programs may have the same text. -/
structure Effect where
  program : Nat
  text : Nat
  deriving DecidableEq

structure Entries where
  /-- The texts the context has the code of. -/
  code : List Nat := []
  known : List Effect := []
  /-- How many effects were drawn for their code. -/
  draws : Nat := 0

/-- An effect comes next. `most` is the longest the list becomes. -/
def comes (most : Nat) (e : Entries) (effect : Effect) : Entries :=
  if e.known.any (fun known => known.program == effect.program) then e
  else
    let has := e.known.any (fun known => known.text == effect.text)
    { code := if has then e.code else effect.text :: e.code
      known := effect :: (if e.known.length = most then [] else e.known)
      draws := if has then e.draws else e.draws + 1 }

/-- The context has the code of each effect of the list, by the text it had when its program came. -/
def HasAll (e : Entries) : Prop := ∀ effect ∈ e.known, effect.text ∈ e.code

theorem the_context_has_the_code (most : Nat) (e : Entries) (effect : Effect) (sound : HasAll e)
    (one : ∀ known ∈ e.known, known.program = effect.program → known.text = effect.text) :
    effect.text ∈ (comes most e effect).code ∧ HasAll (comes most e effect) := by
  unfold comes
  split
  · rename_i found
    obtain ⟨known, isKnown, same⟩ := List.any_eq_true.mp found
    exact ⟨one known isKnown (eq_of_beq same) ▸ sound known isKnown, sound⟩
  · by_cases has : e.known.any (fun known => known.text == effect.text) = true
    · obtain ⟨known, isKnown, same⟩ := List.any_eq_true.mp has
      have there : effect.text ∈ e.code := eq_of_beq same ▸ sound known isKnown
      simp only [has, ite_true]
      refine ⟨there, fun other isOther => ?_⟩
      rcases List.mem_cons.mp isOther with rfl | rest
      · exact there
      · split at rest
        · exact absurd rest (List.not_mem_nil)
        · exact sound other rest
    · simp only [has]
      refine ⟨List.mem_cons_self, fun other isOther => ?_⟩
      rcases List.mem_cons.mp isOther with rfl | rest
      · exact List.mem_cons_self
      · split at rest
        · exact absurd rest (List.not_mem_nil)
        · exact List.mem_cons_of_mem _ (sound other rest)

/-- An effect that comes again is not drawn for its code again. -/
theorem known_effects_are_not_drawn_again (most : Nat) (e : Entries) (effect : Effect) :
    comes most (comes most e effect) effect = comes most e effect := by
  have found : (comes most e effect).known.any (fun known => known.program == effect.program) = true := by
    unfold comes
    split
    · assumption
    · simp
  generalize comes most e effect = after at found
  unfold comes
  rw [ite_eq_left found]

/-- The list has at most `most` effects, however many come. -/
theorem the_list_stays_short (most : Nat) (some : 0 < most) (e : Entries) (effect : Effect) (short : e.known.length ≤ most) :
    (comes most e effect).known.length ≤ most := by
  unfold comes
  split
  · exact short
  · simp only [List.length_cons]
    split
    · simp only [List.length_nil]; omega
    · omega

end FerroLean.Src.Skia.FerroUISkiaGraphite.PipelineGate
