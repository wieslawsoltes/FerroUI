/-!
  # FerroLean.Src.FerroUICApiBase.ValuesOfNoThread

  A value that belongs to no thread is in a slot (`src/FerroUI.CApi.Base/opaque_values.rs`), which has one value after the other. One word of the slot has the
  generation, how many handles the value has and how many use it now, and every step changes it as a whole. So the steps of all threads have one order, and it
  is enough to look at every order of them.

  Each value of a slot has the next generation, and after the last one a handle has room for the slot gets no more values: none comes twice.

  * A value goes once, with its last handle or with the last that uses it.
  * Who uses a value has it, whatever the others do meanwhile, and the slot gets no other one.
  * A handle of a value that went changes nothing, however many values the slot had since.
  * Where the users are not counted, the last handle takes the value from who uses it.
-/

namespace FerroLean.Src.FerroUICApiBase.ValuesOfNoThread

structure Slot where
  generation : Nat := 1
  handles : Nat := 0
  users : Nat := 0
  /-- The value is in the slot. -/
  isThere : Bool := false
  /-- The generations whose value went. -/
  ended : List Nat := []
  deriving DecidableEq, Repr

inductive Step where
  /-- A thread puts a value into the slot, if it is free. -/
  | put
  /-- A thread begins to use the value of a handle, and ends that. -/
  | use (generation : Nat)
  | done
  | retain (generation : Nat)
  | release (generation : Nat)

/-- The value goes when nobody has a handle and, where they are counted, nobody uses it. -/
def settle (counts : Bool) (s : Slot) : Slot :=
  if s.handles = 0 ∧ (counts = true → s.users = 0) ∧ s.isThere = true then ⟨s.generation + 1, 0, s.users, false, s.generation :: s.ended⟩ else s

def isGood (s : Slot) (generation : Nat) : Prop := generation = s.generation ∧ 0 < s.handles

instance (s : Slot) (generation : Nat) : Decidable (isGood s generation) := inferInstanceAs (Decidable (_ ∧ _))

/-- `last`: the last generation a handle has room for. -/
def step (last : Nat) (counts : Bool) (s : Slot) : Step → Slot
  | .put => if s.isThere = false ∧ s.generation ≤ last then { s with handles := 1, isThere := true } else s
  | .use g => if isGood s g then { s with users := s.users + 1 } else s
  | .done => settle counts { s with users := s.users - 1 }
  | .retain g => if isGood s g then { s with handles := s.handles + 1 } else s
  | .release g => if isGood s g then settle counts { s with handles := s.handles - 1 } else s

def run (last : Nat) (counts : Bool) (steps : List Step) : Slot := steps.foldl (step last counts) {}

/-- One thread uses the value while another one releases its only handle: without the count of the users it is gone then. -/
theorem without_the_users_the_value_goes_under_them :
    (run 2 false [.put, .use 1, .release 1]).isThere = false ∧ (run 2 true [.put, .use 1, .release 1]).isThere = true ∧
    (run 2 true [.put, .use 1, .release 1, .done]).ended = [1] := by decide

/-- Of a slot with two generations: the third value goes into another slot. -/
theorem after_the_last_generation_the_slot_has_no_value :
    (run 2 true [.put, .release 1, .put, .release 2, .put]).isThere = false ∧ (run 2 true [.put, .release 1, .put]).isThere = true := by decide

structure Right (last : Nat) (s : Slot) : Prop where
  once : s.ended.Nodup
  before : ∀ g ∈ s.ended, g < s.generation
  has : 0 < s.handles + s.users → s.isThere = true
  fits : s.isThere = true → s.generation ≤ last

theorem right_when_settled (last : Nat) (s : Slot) (h : Right last s) : Right last (settle true s) := by
  unfold settle
  split
  · rename_i nobody
    refine ⟨List.nodup_cons.mpr ⟨fun there => Nat.lt_irrefl _ (h.before _ there), h.once⟩, fun g there => ?_, fun anyone => ?_, fun there => ?_⟩
    · rcases List.mem_cons.mp there with same | there
      · exact same ▸ Nat.lt_succ_self _
      · exact Nat.lt_succ_of_lt (h.before g there)
    · have users : s.users = 0 := nobody.2.1 rfl
      simp [users] at anyone
    · simp at there
  · exact h

theorem right_after_a_step (last : Nat) (s : Slot) (t : Step) (h : Right last s) : Right last (step last true s t) := by
  cases t with
  | put =>
    simp only [step]
    split
    · rename_i free
      exact ⟨h.once, h.before, fun _ => rfl, fun _ => free.2⟩
    · exact h
  | use g =>
    simp only [step]
    split
    · rename_i good
      exact ⟨h.once, h.before, fun _ => h.has (Nat.lt_of_lt_of_le good.2 (Nat.le_add_right _ _)), h.fits⟩
    · exact h
  | done =>
    simp only [step]
    exact right_when_settled last _ ⟨h.once, h.before, fun anyone => h.has (Nat.lt_of_lt_of_le anyone (Nat.add_le_add_left (Nat.sub_le _ _) _)), h.fits⟩
  | retain g =>
    simp only [step]
    split
    · rename_i good
      exact ⟨h.once, h.before, fun _ => h.has (Nat.lt_of_lt_of_le good.2 (Nat.le_add_right _ _)), h.fits⟩
    · exact h
  | release g =>
    simp only [step]
    split
    · exact right_when_settled last _ ⟨h.once, h.before, fun anyone => h.has (Nat.lt_of_lt_of_le anyone (Nat.add_le_add_right (Nat.sub_le _ _) _)), h.fits⟩
    · exact h

theorem right_in_every_order (last : Nat) (steps : List Step) : Right last (run last true steps) := by
  suffices ∀ s : Slot, Right last s → Right last (steps.foldl (step last true) s) from this {} ⟨by simp, by simp, by simp, by simp⟩
  induction steps with
  | nil => exact fun _ h => h
  | cons t rest ih => exact fun s h => ih _ (right_after_a_step last s t h)

theorem a_value_goes_once (last : Nat) (steps : List Step) : (run last true steps).ended.Nodup := (right_in_every_order last steps).once

/-- Every value has a generation that a handle has room for. -/
theorem a_handle_has_room (last : Nat) (steps : List Step) (there : (run last true steps).isThere = true) : (run last true steps).generation ≤ last :=
  (right_in_every_order last steps).fits there

/-- Who uses a value has it, and a thread that looks for a free slot leaves this one. -/
theorem who_uses_a_value_has_it (last : Nat) (steps : List Step) (used : 0 < (run last true steps).users) :
    (run last true steps).isThere = true ∧ step last true (run last true steps) .put = run last true steps := by
  have there := (right_in_every_order last steps).has (Nat.lt_of_lt_of_le used (Nat.le_add_left _ _))
  exact ⟨there, by simp [step, there]⟩

/-- A handle whose value went is good for nothing, whatever is in the slot now. -/
theorem a_handle_of_a_value_that_went_changes_nothing (last : Nat) (steps : List Step) (g : Nat) (went : g ∈ (run last true steps).ended) :
    step last true (run last true steps) (.use g) = run last true steps ∧ step last true (run last true steps) (.retain g) = run last true steps ∧
    step last true (run last true steps) (.release g) = run last true steps := by
  have other : ¬ isGood (run last true steps) g := fun good => Nat.ne_of_lt ((right_in_every_order last steps).before g went) good.1
  simp [step, other]

end FerroLean.Src.FerroUICApiBase.ValuesOfNoThread
