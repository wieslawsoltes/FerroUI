/-!
  # FerroLean.Bindings.Avalonia.ObjectPlaces

  Values that are objects of .NET (`bindings/avalonia/native/src/managed_object.rs`,
  `FerroUI.Avalonia.Interop/FerroHeld.cs`): .NET keeps the object at a place of its holder under a serial that is
  never given twice. FerroUI has counted copies of the form: weak handle, place and serial. With the last copy the
  form comes to the end of a list; .NET takes the list from its start and empties each place whose serial is that
  of the form.

  A weak handle whose object is gone waits for the next object (`managed_released.rs`) and is never given back to the runtime,
  which promises nothing for one that was: `Target` gives null or the object that has the handle now. `life` tells a
  holder from a later one with the same handle; the code can not see it.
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
  /-- Whether a weak handle stands for an object, or is kept for one that is being released. -/
  used : Nat → Bool
  /-- Whether the runtime gave it to us, and did not get it back. -/
  ours : Nat → Bool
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

def start : State := ⟨fun _ => false, fun _ => false, fun _ => none, fun _ _ => none, 0, 0, [], []⟩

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

/-- Whether a weak handle whose object is gone is given back to the runtime (`GCHandle.Free`). The code does not. -/
abbrev Rule := Bool

inductive Op where
  /-- `ferro_avalonia_make` and `FerroWeak.For`: an object of .NET takes a weak handle that is not used, one of ours or a new one. -/
  | make (handle : Nat)
  /-- `Keep`, and FerroUI takes the form over: the only way one comes to FerroUI. -/
  | keep (handle place object : Nat)
  | copy (t : Token)
  | drop (t : Token)
  /-- .NET takes the first form of the list. -/
  | takeOne
  /-- The collector takes a holder. -/
  | collect (handle : Nat)
  /-- `take_back`, at any time. -/
  | release (handle : Nat)

def step (rule : Rule) (s : State) : Op → State
  | .make handle =>
    if s.used handle then s else
    { s with used := fun h => if h = handle then true else s.used h
             ours := fun h => if h = handle then true else s.ours h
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
  | .release handle =>
    { s with used := fun h => if h = handle then false else s.used h
             ours := fun h => if rule = true ∧ h = handle then false else s.ours h
             target := fun h => if h = handle then none else s.target h }

def run (rule : Rule) (ops : List Op) : State := ops.foldl (step rule) start

/-- .NET asks the `Target` of a handle the runtime has back: for a copy that is left, or for the list. -/
def asksFreedHandle (s : State) : Bool := s.tokens.any (fun t => !s.ours t.handle)

/-- Why no handle is given back: a copy of a value is left elsewhere (in a binding, a style or the cache of inherited
    values) when its holder is released. Reading it, and dropping it later, asks a handle of the runtime. -/
theorem handle_given_back_is_asked_for :
    asksFreedHandle (run true [.make 8, .keep 8 1 100, .copy ⟨8, 1, 1, 0, 100⟩, .collect 8, .drop ⟨8, 1, 1, 0, 100⟩,
      .release 8]) = true := by decide

end FerroLean.Bindings.Avalonia.ObjectPlaces
