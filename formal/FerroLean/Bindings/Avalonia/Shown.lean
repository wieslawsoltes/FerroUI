/-!
  # FerroLean.Bindings.Avalonia.Shown

  What .NET is told of a property that shows a value of FerroUI where .NET has none (`bindings/avalonia/native/src/shown.rs`).

  Two properties lie behind one that .NET shows: its own, and that of FerroUI beside it. Each change of one of them may change what is
  shown. .NET hears it at once, or it waits as a note of what was shown before it, where the other property is about to change too. The
  next change that is told begins with the note, and what is left is told when nothing comes any more (`settle`). So .NET hears one chain:
  each change begins with the end of the last one, and the last one ends with what is shown.

  A value of FerroUI crosses as a number, for which .NET makes its object when somebody reads it. A number is never used again: it names the
  value it was given for, or none once that was let go.
-/

namespace FerroLean.Bindings.Avalonia.Shown

variable {V : Type} [DecidableEq V]

/-- What a property of an object shows, the note of what it showed when a change waits, and the changes .NET was told, the last one first. -/
structure State (V : Type) where
  now : V
  note : Option V := none
  told : List (V × V) := []

inductive Step (V : Type) where
  /-- One of the two properties changes, and this is shown after it. The other one is about to change too, if it `waits`. -/
  | change (after : V) (waits : Bool)
  /-- Nothing comes any more. -/
  | settle

/-- What .NET takes for shown: the note of a change that waits, or what is shown. -/
def State.before (s : State V) : V := s.note.getD s.now

/-- Tells what is shown now, where it is another value than before. -/
def State.tell (s : State V) (after : V) : State V :=
  { now := after, note := none, told := if s.before = after then s.told else (s.before, after) :: s.told }

def step (s : State V) : Step V → State V
  | .change after true => { s with now := after, note := some s.before }
  | .change after false => s.tell after
  | .settle => s.tell s.now

/-- Each change is one, and begins with the end of the one before it, the first one with what was shown at the beginning. -/
def Chain (first : V) : List (V × V) → Prop
  | [] => True
  | (old, new) :: rest => old ≠ new ∧ old = (rest.head?.map Prod.snd).getD first ∧ Chain first rest

/-- What the last change .NET was told ends with. -/
def last (first : V) (told : List (V × V)) : V := (told.head?.map Prod.snd).getD first

/-- Between two steps .NET knows what was shown before the changes that wait. -/
def Fits (first : V) (s : State V) : Prop := Chain first s.told ∧ s.before = last first s.told

omit [DecidableEq V] in
theorem fits_at_first (first : V) : Fits first { now := first } := ⟨trivial, rfl⟩

theorem tell_fits (first : V) (s : State V) (after : V) (fits : Fits first s) : Fits first (s.tell after) := by
  obtain ⟨chain, known⟩ := fits
  unfold State.tell
  by_cases same : s.before = after
  · simp only [same, if_true]
    exact ⟨chain, by simp [State.before, ← known, same]⟩
  · simp only [same, if_false]
    exact ⟨⟨same, known, chain⟩, by simp [State.before, last]⟩

theorem step_fits (first : V) (s : State V) (next : Step V) (fits : Fits first s) : Fits first (step s next) := by
  cases next with
  | change after waits =>
    cases waits with
    | true => exact ⟨fits.1, by simpa [step, State.before] using fits.2⟩
    | false => exact tell_fits first s after fits
  | settle => exact tell_fits first s s.now fits

/-- For every history of the two properties, each change .NET is told begins with what the one before it ended with, and is a change. -/
theorem each_change_begins_where_the_last_one_ended (first : V) (steps : List (Step V)) :
    Fits first (steps.foldl step { now := first }) := by
  suffices ∀ s, Fits first s → Fits first (steps.foldl step s) from this _ (fits_at_first first)
  induction steps with
  | nil => exact fun _ fits => fits
  | cons next rest ih => exact fun s fits => ih _ (step_fits first s next fits)

/-- Once nothing waits, the last change ends with what is shown: none is lost. -/
theorem the_last_change_is_what_is_shown (first : V) (steps : List (Step V)) :
    let s := step (steps.foldl step { now := first }) .settle
    last first s.told = s.now := by
  intro s
  have fits : Fits first s := by
    have := each_change_begins_where_the_last_one_ended first (steps ++ [.settle])
    simpa [List.foldl_append] using this
  simpa [s, step, State.tell, State.before] using fits.2.symm

/-- Two properties that change in one write are one change: the first one waits. -/
theorem two_properties_are_one_change (first middle after : V) (is_other : first ≠ after) :
    ([.change middle true, .change after false].foldl step { now := first }).told = [(first, after)] := by
  simp [step, State.tell, State.before, is_other]

/-- Without the note .NET would hear the value in between, which nothing shows: a class that reacts to it would see it. -/
theorem without_the_note_there_are_two :
    ([Step.change 1 false, .change 2 false].foldl step { now := 0 }).told = [(1, 2), (0, 1)] := by decide

/-! ## The numbers of the values of FerroUI -/

/-- The last number, and the values .NET may read. -/
structure Table (V : Type) where
  last : Nat := 0
  held : List (Nat × V) := []

inductive Use (V : Type) where
  | hold (value : V)
  | let_go (number : Nat)

def Table.use (t : Table V) : Use V → Table V
  | .hold value => { last := t.last + 1, held := (t.last + 1, value) :: t.held }
  | .let_go number => { t with held := t.held.filter (·.1 ≠ number) }

def Table.read (t : Table V) (number : Nat) : Option V := (t.held.find? (·.1 = number)).map Prod.snd

/-- A number that was given names one value, if it still names any. -/
def Names (t : Table V) (number : Nat) (value : V) : Prop := number ≤ t.last ∧ ∀ entry ∈ t.held, entry.1 = number → entry.2 = value

omit [DecidableEq V] in
theorem use_names (t : Table V) (next : Use V) (number : Nat) (value : V) (names : Names t number value) : Names (t.use next) number value := by
  obtain ⟨known, only⟩ := names
  cases next with
  | hold other =>
    refine ⟨Nat.le_succ_of_le known, fun entry is_there same => ?_⟩
    simp only [Table.use, List.mem_cons] at is_there
    rcases is_there with rfl | is_there
    · simp only at same; omega
    · exact only entry is_there same
  | let_go gone => exact ⟨known, fun entry is_there same => only entry (List.mem_filter.mp is_there).1 same⟩

omit [DecidableEq V] in
theorem all_are_known (uses : List (Use V)) : ∀ entry ∈ (uses.foldl Table.use {}).held, entry.1 ≤ (uses.foldl Table.use {}).last := by
  suffices ∀ t : Table V, (∀ entry ∈ t.held, entry.1 ≤ t.last) → ∀ entry ∈ (uses.foldl Table.use t).held, entry.1 ≤ (uses.foldl Table.use t).last from
    this {} (by simp)
  induction uses with
  | nil => exact fun _ known => known
  | cons next rest ih =>
    refine fun t known => ih _ ?_
    cases next with
    | hold value =>
      intro entry is_there
      simp only [Table.use, List.mem_cons] at is_there ⊢
      rcases is_there with rfl | is_there
      · simp
      · exact Nat.le_succ_of_le (known entry is_there)
    | let_go number => exact fun entry is_there => known entry (List.mem_filter.mp is_there).1

omit [DecidableEq V] in
/-- Whatever is kept and let go before and after it: a number reads the value it was given for, or nothing. -/
theorem a_number_reads_its_value_or_nothing (before after : List (Use V)) (value read : V)
    (is_read : (after.foldl Table.use ((before.foldl Table.use {}).use (.hold value))).read ((before.foldl Table.use {}).last + 1) = some read) :
    read = value := by
  have known := all_are_known before
  generalize before.foldl Table.use {} = t at known is_read
  have names : Names (t.use (.hold value)) (t.last + 1) value := by
    refine ⟨Nat.le_refl _, fun entry is_there same => ?_⟩
    simp only [Table.use, List.mem_cons] at is_there
    rcases is_there with rfl | is_there
    · rfl
    · have := known entry is_there; omega
  have later : ∀ (uses : List (Use V)) (s : Table V), Names s (t.last + 1) value → Names (uses.foldl Table.use s) (t.last + 1) value := by
    intro uses
    induction uses with
    | nil => exact fun _ names => names
    | cons next rest ih => exact fun s names => ih _ (use_names s next _ _ names)
  have names := later after _ names
  simp only [Table.read, Option.map_eq_some_iff] at is_read
  obtain ⟨entry, found, rfl⟩ := is_read
  exact names.2 entry (List.mem_of_find?_eq_some found) (by simpa using List.find?_some found)

end FerroLean.Bindings.Avalonia.Shown
