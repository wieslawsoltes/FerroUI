/-!
  # FerroLean.Bindings.Avalonia.KnownObjects

  Objects that are in no tree and have no properties of the property system, as the visuals and the brushes of the composition, are shared by FerroUI
  and .NET in two ways.

  An object of FerroUI knows the one .NET has for it weakly (`ferro_avalonia_known_peer`, `ferro_avalonia_known_as`, `FerroKnown.cs`). Whoever asks for
  it gets that one while it lives, and a new one after that.

  An object of an application FerroUI has to call, as a handler or a message, goes over with a handle that keeps it alive (`Own` in
  `members_handlers.rs`). It is FerroUI's from the call on, also where that fails.
-/

namespace FerroLean.Bindings.Avalonia.KnownObjects

def put {α : Type} (f : Nat → α) (k : Nat) (v : α) : Nat → α := fun x => if x = k then v else f x

/-! ## The object of a handle -/

structure State where
  /-- The object of .NET an object of FerroUI knows. It may live no more. -/
  peer : Nat → Option Nat := fun _ => none
  /-- What an object of .NET is of, as long as it lives. -/
  living : Nat → Option Nat := fun _ => none
  /-- The number of the next object of .NET. -/
  next : Nat := 0

inductive Step where
  /-- .NET asks for the object of one of FerroUI. -/
  | ask (one : Nat)
  /-- The garbage collector ends an object. -/
  | ends (object : Nat)

/-- The object that is there, if it lives. -/
def there (s : State) (one : Nat) : Option Nat := (s.peer one).filter (fun object => s.living object == some one)

/-- `tells`: a new object is told to FerroUI. -/
def step (tells : Bool) (s : State) : Step → State
  | .ask one => match there s one with
    | some _ => s
    | none =>
      { peer := if tells then put s.peer one (some s.next) else s.peer
        living := put s.living s.next (some one)
        next := s.next + 1 }
  | .ends object => { s with living := put s.living object none }

def run (tells : Bool) (steps : List Step) (s : State := {}) : State := steps.foldl (step tells) s

/-- What lives is known to what it is of. -/
def Known (s : State) : Prop := ∀ object one, s.living object = some one → s.peer one = some object ∧ object < s.next

theorem step_keeps_known (s : State) (a : Step) (known : Known s) : Known (step true s a) := by
  cases a with
  | ask one =>
    simp only [step]
    split
    · exact known
    · rename_i nobody
      intro object other lives
      simp only [put, ite_true] at lives ⊢
      split at lives
      · rename_i new
        injection lives with same
        subst same
        subst new
        exact ⟨by simp, Nat.lt_succ_self _⟩
      · have before := known object other lives
        refine ⟨?_, Nat.lt_succ_of_lt before.2⟩
        split
        · rename_i same
          subst same
          simp [there, before.1, lives] at nobody
        · exact before.1
  | ends gone =>
    intro object one lives
    simp only [step, put] at lives ⊢
    split at lives
    · cases lives
    · exact known object one lives

theorem always_known (steps : List Step) : Known (run true steps) := by
  suffices ∀ s, Known s → Known (steps.foldl (step true) s) from this {} (fun _ _ lives => by cases lives)
  induction steps with
  | nil => exact fun _ known => known
  | cons a rest ih => exact fun s known => ih _ (step_keeps_known s a known)

/-- There is one object of .NET for an object of FerroUI at a time, whoever asked and whatever the garbage collector took meanwhile. -/
theorem one_object_for_one (steps : List Step) (a b one : Nat) (is : (run true steps).living a = some one) (too : (run true steps).living b = some one) :
    a = b := by
  have first := (always_known steps a one is).1
  have second := (always_known steps b one too).1
  exact Option.some.inj (first.symm.trans second)

/-- Counterexample: a new object nobody tells FerroUI of has another one beside it at the next question. -/
theorem one_that_is_not_told_has_a_second : ∃ steps a b, a ≠ b ∧ (run false steps).living a = some 0 ∧ (run false steps).living b = some 0 :=
  ⟨[.ask 0, .ask 0], 0, 1, by decide, by decide, by decide⟩

/-! ## A handle that keeps an object alive -/

structure Kept where
  /-- The handles FerroUI has. -/
  has : List Nat := []
  /-- Those it freed. -/
  freed : List Nat := []

inductive Turn where
  /-- .NET gives a handle to a function, which `keeps` it, or fails. -/
  | give (handle : Nat) (keeps : Bool)
  /-- What had a handle goes: a brush, a visual, a message that was read. -/
  | drop (handle : Nat)

/-- `owns`: a handle is FerroUI's from the call on, so that a function that fails frees it. -/
def turn (owns : Bool) (s : Kept) : Turn → Kept
  | .give h keeps => if keeps then { s with has := h :: s.has } else if owns then { s with freed := h :: s.freed } else s
  | .drop h => if h ∈ s.has then { has := s.has.erase h, freed := h :: s.freed } else s

def turns (owns : Bool) (all : List Turn) (s : Kept := {}) : Kept := all.foldl (turn owns) s

def gives (h : Nat) : Turn → Nat
  | .give x _ => if x = h then 1 else 0
  | .drop _ => 0

/-- A handle is freed as often as it was given, less those that are still in use: never twice, and none is forgotten. -/
theorem freed_as_often_as_given (all : List Turn) (h : Nat) :
    (turns true all).has.count h + (turns true all).freed.count h = (all.map (gives h)).sum := by
  suffices ∀ s : Kept, (all.foldl (turn true) s).has.count h + (all.foldl (turn true) s).freed.count h
      = s.has.count h + s.freed.count h + (all.map (gives h)).sum by simpa [turns] using this {}
  induction all with
  | nil => simp
  | cons a rest ih =>
    intro s
    rw [List.foldl_cons, ih, List.map_cons, List.sum_cons]
    have : (turn true s a).has.count h + (turn true s a).freed.count h = s.has.count h + s.freed.count h + gives h a := by
      cases a with
      | give x keeps =>
        cases keeps <;> simp [turn, gives, List.count_cons] <;> split <;> omega
      | drop x =>
        simp only [turn, gives]
        split
        · rename_i there
          by_cases same : x = h
          · subst same
            have : 0 < s.has.count x := List.count_pos_iff.2 there
            simp only [List.count_erase_self, List.count_cons_self]
            omega
          · rw [List.count_erase_of_ne (fun is => same is.symm), List.count_cons_of_ne same]
            omega
        · omega
    omega

/-- Counterexample: a function that fails and leaves the handle to nobody keeps the object for ever. -/
theorem one_that_fails_may_forget : ∃ all, (turns false all).has = [] ∧ (turns false all).freed = [] ∧ (all.map (gives 0)).sum = 1 :=
  ⟨[.give 0 false], by decide, by decide, by decide⟩

end FerroLean.Bindings.Avalonia.KnownObjects
