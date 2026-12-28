/-!
  # FerroLean.Bindings.DotNet.UnheardWrites

  Objects nobody in FerroUI has to hear at once (`bindings/dotnet/native/src/unheard.rs`). .NET's property gets one, another one in its place, or loses it again, without a
  change that is told, and FerroUI's property beside it gets its part when FerroUI looks. Each of the three does all of it or nothing.
-/

namespace FerroLean.Bindings.DotNet.UnheardWrites

/-- .NET's property, the one of FerroUI beside it, and what waits for that one. -/
structure Pair where
  net : Option Nat := none
  own : Option Nat := none
  /-- The part of FerroUI's property that it did not get yet, with nothing where the object is taken away. -/
  waits : Option (Option Nat) := none
  deriving DecidableEq

/-- FerroUI looks: its property has what waited. -/
def look (p : Pair) : Pair := match p.waits with
  | some part => { p with own := part, waits := none }
  | none => p

/-- A write that is told gives both properties their part. -/
def told (p : Pair) (value part : Option Nat) : Pair := { look p with net := value, own := part }

/-- The first object of a property (`ferro_avalonia_slot_first`): only where it has none. -/
def first (p : Pair) (value part : Nat) : Pair × Bool :=
  if p.net = none then ({ p with net := some value, waits := some (some part) }, true) else (p, false)

/-- Another object in the place of one that is there (`ferro_avalonia_slot_current`). -/
def another (p : Pair) (value part : Nat) : Pair × Bool :=
  if p.net = none then (p, false) else ({ p with net := some value, waits := some (some part) }, true)

/-- The object is taken away before FerroUI's property had its part (`takes_back`): not where that has a value. -/
def back (p : Pair) : Pair × Bool :=
  if p.own = none then ({ p with net := none, waits := none }, true) else (p, false)

/-- When FerroUI looks, all is as after the write that is told; and .NET's property has the value before that. -/
theorem quiet_and_told_end_alike (p : Pair) (value part : Nat) :
    ((first p value part).2 = true → look (first p value part).1 = told p (some value) (some part) ∧ (first p value part).1.net = some value) ∧
    ((another p value part).2 = true → look (another p value part).1 = told p (some value) (some part) ∧ (another p value part).1.net = some value) := by
  obtain ⟨net, own, waits⟩ := p
  constructor <;> cases net <;> cases waits <;> simp [first, another, look, told]

/-- What came and went before FerroUI looked leaves nothing behind. -/
theorem what_came_and_went_is_gone (p : Pair) (value part : Nat) (isNew : p.net = none) (hasNone : p.own = none) (settled : p.waits = none) :
    look (back (first p value part).1).1 = p := by
  obtain ⟨net, own, waits⟩ := p
  simp only at isNew hasNone settled
  subst isNew hasNone settled
  simp [first, back, look]

/-- One that says no did nothing: the write that is told does it then. -/
theorem a_no_changes_nothing (p : Pair) (value part : Nat) :
    ((first p value part).2 = false → (first p value part).1 = p) ∧ ((another p value part).2 = false → (another p value part).1 = p) ∧ ((back p).2 = false → (back p).1 = p) := by
  refine ⟨?_, ?_, ?_⟩ <;> simp only [first, another, back] <;> split <;> simp

end FerroLean.Bindings.DotNet.UnheardWrites
