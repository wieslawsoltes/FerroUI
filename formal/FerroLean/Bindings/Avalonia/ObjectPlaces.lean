/-!
  # FerroLean.Bindings.Avalonia.ObjectPlaces

  Values that are objects of .NET (`bindings/avalonia/native/src/managed_object.rs`,
  `FerroUI.Avalonia.Interop/FerroHeld.cs`): .NET keeps the object at a place of its holder under a serial that is
  never given twice. FerroUI has counted copies of the form: weak handle, place and serial. With the last copy the
  form comes to the end of a list; .NET takes the list from its start and empties each place whose serial is that
  of the form.

  A weak handle that is freed is given out again, so `life` tells a holder from a later one with the same handle;
  the code can not see it. The model supposes what .NET does not promise: `Target` of a handle that was freed gives
  null or the object that has the handle now.
-/

namespace FerroLean.Bindings.Avalonia.ObjectPlaces

/-- A form (`handle`, `place`, `serial`), with what it was made for. -/
structure Token where
  handle : Nat
  place : Nat
  serial : Nat
  life : Nat
  object : Nat
  deriving DecidableEq, Repr

structure State where
  /-- Whether a weak handle is given out. -/
  used : Nat → Bool
  /-- `Target`: the holder a handle stands for; none when the collector took it, or the handle is free. -/
  target : Nat → Option Nat
  /-- The places of a holder: serial and object. -/
  kept : Nat → Nat → Option (Nat × Nat)
  /-- `s_serial`. -/
  serial : Nat
  lives : Nat
  /-- Every copy of a form in FerroUI, wherever it is. `count` of a place is how often its form is here. -/
  copies : List Token
  freed : List Token

def start : State := ⟨fun _ => false, fun _ => none, fun _ _ => none, 0, 0, [], []⟩

/-- The forms that are not used up: FerroUI has them, or they wait in the list. -/
def State.tokens (s : State) : List Token := s.copies ++ s.freed

/-- `FerroHeld.Read` of a form of another holder. -/
def read (s : State) (handle place serial : Nat) : Option Nat :=
  match s.target handle with
  | none => none
  | some life => match s.kept life place with
    | some (known, object) => if known = serial then some object else none
    | none => none

/-- `FerroHeld.Empty`. -/
def empty (s : State) (t : Token) : State :=
  match s.target t.handle with
  | none => s
  | some life => match s.kept life t.place with
    | some (known, _) =>
      if known = t.serial then { s with kept := fun l p => if l = life ∧ p = t.place then none else s.kept l p } else s
    | none => s

/-- When a weak handle may be freed, beside that its holder wants it. -/
abbrev Rule := State → Nat → Bool

/-- The code: the list is taken, then the handle is freed. -/
def afterList : Rule := fun s _ => s.freed.isEmpty
/-- The code of a binding expression: nothing is asked. -/
def atOnce : Rule := fun _ _ => true
/-- No form with this handle is left, in FerroUI or in the list. -/
def afterLastForm : Rule := fun s handle => s.tokens.all (fun t => t.handle != handle)

inductive Op where
  /-- An object of .NET takes a free weak handle. -/
  | make (handle : Nat)
  /-- `Keep`, and FerroUI takes the form over: the only way one comes to FerroUI. -/
  | keep (handle place object : Nat)
  | copy (t : Token)
  | drop (t : Token)
  /-- .NET takes the first form of the list. -/
  | takeOne
  /-- The collector takes a holder. -/
  | collect (handle : Nat)
  | freeHandle (handle : Nat)

def step (rule : Rule) (s : State) : Op → State
  | .make handle =>
    if s.used handle then s else
    { s with used := fun h => if h = handle then true else s.used h
             target := fun h => if h = handle then some s.lives else s.target h
             lives := s.lives + 1 }
  | .keep handle place object =>
    match s.target handle with
    | none => s
    | some life =>
      if (s.kept life place).isSome then s else
      { s with serial := s.serial + 1
               kept := fun l p => if l = life ∧ p = place then some (s.serial + 1, object) else s.kept l p
               copies := ⟨handle, place, s.serial + 1, life, object⟩ :: s.copies }
  | .copy t => if t ∈ s.copies then { s with copies := t :: s.copies } else s
  | .drop t =>
    if t ∈ s.copies then
      { s with copies := s.copies.erase t, freed := if t ∈ s.copies.erase t then s.freed else s.freed ++ [t] }
    else s
  | .takeOne => match s.freed with
    | [] => s
    | t :: rest => { empty s t with freed := rest }
  | .collect handle => { s with target := fun h => if h = handle then none else s.target h }
  | .freeHandle handle =>
    if rule s handle then
      { s with used := fun h => if h = handle then false else s.used h
               target := fun h => if h = handle then none else s.target h }
    else s

def run (rule : Rule) (ops : List Op) : State := ops.foldl (step rule) start

/-- .NET asks the `Target` of a handle that is not given out: for a copy that is left, or for the list. -/
def asksFreedHandle (s : State) : Bool := s.tokens.any (fun t => !s.used t.handle)

private def first : Token := ⟨8, 1, 1, 0, 100⟩

/-- A binding expression that is disposed frees its handle while its forms wait in the list. -/
theorem expression_frees_a_handle_the_list_names :
    asksFreedHandle (run atOnce [.make 8, .keep 8 1 100, .drop first, .freeHandle 8]) = true := by decide

/-- An element is released and the list is taken, but a copy of its value is left elsewhere: in a binding, a style or
    the cache of inherited values. Reading it, and dropping it later, asks a freed handle. -/
theorem element_frees_a_handle_a_copy_names :
    asksFreedHandle (run afterList [.make 8, .keep 8 1 100, .copy first, .collect 8, .drop first, .freeHandle 8]) = true := by
  decide

end FerroLean.Bindings.Avalonia.ObjectPlaces
