/-!
  # FerroLean.Bindings.Avalonia.PropertyTables

  What FerroUI has of the properties of .NET (`native/src/managed_registry.rs`, `native/src/managed_drawn.rs`): which class has
  registered which property, and what a change of one makes invalid.

  A thread keeps the answers of the table with the version they are of. A change of the table is a new version, so an
  answer that is kept is the one the table gives now. What the handlers of a property make invalid is noted as one number
  for all of them, and an element FerroUI made has the value FerroUI gave it wherever .NET has given none.
-/

namespace FerroLean.Bindings.Avalonia.PropertyTables

/-! ## The nearest class with a property -/

/-- What the classes have registered, and how often that has changed. -/
structure Table where
  own : Nat → Nat → Option Nat
  version : Nat

/-- The property with the number `id` of the first class of a line that has one: the class itself comes first. -/
def nearest (own : Nat → Nat → Option Nat) (id : Nat) : List Nat → Option Nat
  | [] => none
  | type :: bases => (own type id).orElse fun _ => nearest own id bases

/-- The answers a thread keeps. -/
structure Answers where
  version : Nat
  known : Nat × Nat → Option (Option Nat)

/-- A question: a kept answer of this version, or that of the table, which is kept. `line` gives the class and those it derives from. -/
def ask (line : Nat → List Nat) (t : Table) (a : Answers) (type id : Nat) : Option Nat × Answers :=
  let a := if a.version = t.version then a else ⟨t.version, fun _ => none⟩
  match a.known (type, id) with
  | some answer => (answer, a)
  | none =>
    let answer := nearest t.own id (line type)
    (answer, { a with known := fun key => if key = (type, id) then some answer else a.known key })

/-- A class registers a property: the first one with a number stays. -/
def register (t : Table) (type id number : Nat) : Table :=
  { own := fun c i => if c = type ∧ i = id then (t.own c i).orElse fun _ => some number else t.own c i, version := t.version + 1 }

/-- The answers a thread keeps are of a version that was, and those of the version of now are right. -/
def Right (line : Nat → List Nat) (t : Table) (a : Answers) : Prop :=
  a.version ≤ t.version ∧ (a.version = t.version → ∀ type id answer, a.known (type, id) = some answer → answer = nearest t.own id (line type))

variable {line : Nat → List Nat} {t : Table} {a : Answers}

/-- A thread that has asked nothing yet is right. -/
theorem nothing_kept_is_right (version : Nat) (old : version ≤ t.version) : Right line t ⟨version, fun _ => none⟩ :=
  ⟨old, fun _ _ _ _ found => by simp at found⟩

/-- A question has the answer of the table, whether it was kept or not. -/
theorem a_kept_answer_is_the_answer (h : Right line t a) (type id : Nat) : (ask line t a type id).1 = nearest t.own id (line type) := by
  unfold ask
  by_cases same : a.version = t.version
  · simp only [same, ite_true]
    cases found : a.known (type, id) with
    | none => rfl
    | some answer => exact h.2 same type id answer found
  · simp [same]

/-- What a question keeps is right. -/
theorem a_question_keeps_right (h : Right line t a) (type id : Nat) : Right line t (ask line t a type id).2 := by
  unfold ask
  by_cases same : a.version = t.version
  · simp only [same, ite_true]
    cases found : a.known (type, id) with
    | some answer => exact h
    | none =>
      refine ⟨Nat.le_refl _, fun _ c i answer kept => ?_⟩
      simp only at kept
      split at kept
      · rename_i key
        cases key
        exact (Option.some.inj kept).symm
      · exact h.2 same c i answer kept
  · simp only [same, ite_false]
    refine ⟨Nat.le_refl _, fun _ c i answer kept => ?_⟩
    simp only at kept
    split at kept
    · rename_i key
      cases key
      exact (Option.some.inj kept).symm
    · cases kept

/-- What a class registers leaves every thread right, though nobody tells it. -/
theorem a_registration_keeps_right (h : Right line t a) (type id number : Nat) : Right line (register t type id number) a :=
  ⟨Nat.le_succ_of_le h.1, fun same => absurd h.1 (by simp only [register] at same; omega)⟩

/-- Without another version a thread answers for the class above, though the class has a property of its own now. -/
theorem an_answer_without_a_version_is_wrong :
    ∃ (line : Nat → List Nat) (t : Table) (a : Answers), Right line t a ∧
      (ask line { register t 1 7 5 with version := t.version } a 1 7).1 ≠ nearest (register t 1 7 5).own 7 (line 1) :=
  ⟨fun _ => [1, 0], ⟨fun c i => if c = 0 ∧ i = 7 then some 3 else none, 0⟩, ⟨0, fun key => if key = (1, 7) then some (some 3) else none⟩,
    ⟨Nat.le_refl _, fun _ c i answer kept => by
      simp only at kept
      split at kept
      · rename_i key
        cases key
        cases kept
        rfl
      · cases kept⟩, by decide⟩

/-- The nearest class of a line answers. -/
theorem the_nearest_owner_answers (own : Nat → Nat → Option Nat) (id type number : Nat) (bases : List Nat) (has : own type id = some number) :
    nearest own id (type :: bases) = some number := by simp [nearest, has]

/-! ## What a change makes invalid -/

/-- What is invalid of an element: its measure, its arrangement and its drawing. -/
abbrev Invalid := Fin 3 → Bool

/-- What two changes together make invalid. -/
def both (a b : Invalid) : Invalid := fun i => a i || b i

/-- One after the other, as the handlers of a property run. -/
def run (now : Invalid) (handlers : List Invalid) : Invalid := handlers.foldl both now

/-- The number the property has for its handlers. -/
def noted (handlers : List Invalid) : Invalid := handlers.foldr both fun _ => false

/-- To do what is noted for all handlers of a property is to run each of them. -/
theorem what_is_noted_is_what_they_do (now : Invalid) (handlers : List Invalid) : both now (noted handlers) = run now handlers := by
  induction handlers generalizing now with
  | nil => funext i; simp [both, noted, run]
  | cons first rest ih =>
    have := ih (both now first)
    simp only [run, List.foldl_cons, noted, List.foldr_cons] at this ⊢
    rw [← this]
    funext i
    simp [both, Bool.or_assoc]

/-- A change that is noted twice before it is done does no more than one: a value may be written often before a frame. -/
theorem noted_twice_is_noted_once (now one : Invalid) : both (both now one) one = both now one := by
  funext i
  simp [both]

/-! ## What a class says before it has an object

A class of .NET says what its properties affect when it is used first, which may be before FerroUI has a thread and on another one than that. It
waits in .NET (`FerroClasses.Declare`), and FerroUI is told before the next class has its first object. -/

/-- One property: whether FerroUI can be told, what waits for that, and what its changes affect. -/
structure Affected where
  isReady : Bool
  waiting : List Invalid
  handlers : List Invalid

/-- A class says what a change affects. -/
def say (one : Invalid) (p : Affected) : Affected :=
  if p.isReady then { p with handlers := one :: p.handlers } else { p with waiting := one :: p.waiting }

/-- A class gets its first object. -/
def make (p : Affected) : Affected := ⟨true, [], p.waiting ++ p.handlers⟩

/-- What a class says is an effect of a change on its objects, whether FerroUI could be told at once or not. -/
theorem said_before_or_after_the_first_object (one : Invalid) (p : Affected) :
    one ∈ (make (say one p)).handlers ∧ one ∈ (say one (make p)).handlers := by
  constructor
  · cases ready : p.isReady <;> simp [make, say, ready]
  · simp [make, say]

/-- Whatever is said later, and however many classes get their first object, nothing that was said is lost. -/
theorem nothing_said_is_lost (one other : Invalid) (p : Affected) (known : one ∈ p.waiting ++ p.handlers) :
    one ∈ (make p).handlers ∧ one ∈ (make (say other p)).handlers := by
  constructor
  · simpa [make] using known
  · cases ready : p.isReady <;> simp [make, say, ready] at known ⊢ <;> cases known <;> simp [*]

/-! ## The value of an element FerroUI made -/

/-- A read: the filter says whether the store may have a value, `none` in the store is no value there: `net` is what .NET gave, and `own` what FerroUI did. -/
def read (mayHave : Bool) (net own : Option Nat) (default : Nat) : Nat :=
  if mayHave then (net.orElse fun _ => own).getD default else own.getD default

/-- A filter that says yes for another property changes nothing. -/
theorem the_filter_changes_no_value (mayHave : Bool) (net own : Option Nat) (default : Nat) (sound : mayHave = false → net = none) :
    read mayHave net own default = (net.orElse fun _ => own).getD default := by
  cases mayHave with
  | true => rfl
  | false => simp [read, sound rfl]

/-- The read that took the default where the store has no value lost what FerroUI had given. -/
theorem a_default_in_place_of_what_was_given_loses_it :
    ∃ (own : Option Nat) (default : Nat), read true none own default ≠ (none : Option Nat).getD default := ⟨some 2, 0, by decide⟩

end FerroLean.Bindings.Avalonia.PropertyTables
