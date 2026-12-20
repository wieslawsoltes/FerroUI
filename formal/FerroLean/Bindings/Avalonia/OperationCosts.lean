import FerroLean.Bindings.Avalonia.CostModel

/-!
  # FerroLean.Bindings.Avalonia.OperationCosts

  The cost of the ten most used operations as functions of their sizes: what the code of `bindings/avalonia` does
  today, and what the design with records, sets of changes and islands does. Sizes of objects of .NET are counted
  from their fields (64 bits, 16 bytes for the header and the type), or measured where `LoadsAndWeights` says so.
-/

namespace FerroLean.Bindings.Avalonia.OperationCosts
open FerroLean.Bindings.Avalonia.CostModel

/-- The object of a border and the one that owns its handle. -/
def elementBytes : Nat := 520 + 40
/-- An object of FerroUI. -/
def nativeElementBytes : Nat := 1024
/-- The arguments of `PropertyChanged`. -/
def argsBytes : Nat := 96
/-- `ValueSource` with its weak reference. -/
def sourceBytes : Nat := 104
/-- `StyleSetterEntry` with its place in the list. -/
def setterBytes : Nat := 48
/-- `StyleAttachment`, `StyleValueFrame`, the list of entries and its array. -/
def attachmentBytes : Nat := 80 + 48 + 56
/-- The two lists of children of a parent with their arrays, for each child. -/
def childPlaceBytes : Nat := 16
/-- `FerroLayoutInfo`. -/
def layoutInfoBytes : Nat := 104
/-- The object of an element in an island, with its place there. -/
def thinElementBytes : Nat := 58
/-- An object of FerroUI whose layout is in the columns of a record: 240 bytes less in the object, 200 in the record.
    Only elements that rest without an object would come down to the record alone. -/
def recordedElementBytes : Nat := nativeElementBytes - 240 + 200
/-- The records of a block, and the words of a bitmap over them. -/
def blockRecords : Nat := 1024

structure Design where
  makeElements (n : Nat) : Cost
  /-- `heard`: somebody listens, coerces, overrides or inherits. -/
  setValue (heard : Bool) : Cost
  readValue : Cost
  /-- A value that is inherited, or comes from a style. -/
  readFromElsewhere : Cost
  /-- The source of a binding changes; the target is a property nobody listens to. -/
  updateBinding : Cost
  /-- A class that turns `setters` values of `styles` styles on, of which `heard` are listened to. -/
  changeClass (styles setters heard : Nat) : Cost
  /-- `n` elements, for each `styles` styles that match with `setters` values in all. -/
  attachTree (n styles setters : Nat) : Cost
  /-- `n` elements, of which `overrides` have a class that measures and arranges `kids` children in all. -/
  layout (n overrides kids : Nat) : Cost
  readBounds : Cost
  /-- `rows` containers get another item, with `bindings` values each. -/
  scroll (rows bindings : Nat) : Cost
  dropTree (n : Nat) : Cost
  /-- A frame in which `writes` values of a tree of `n` were set and nobody listens. -/
  frame (n writes : Nat) : Cost

/-- A value that a source of .NET gives: a call, and the change that is told back. -/
def toldWrite : Cost := { calls := 1, callbacks := 1, copied := 8 + 64, netShort := argsBytes }

def blocksOf (n size : Nat) : Nat := (n + size - 1) / size

/-- The blocks have room for all, and one block less would not. -/
theorem blocks_have_room_for_all (n size : Nat) (some_room : 0 < size) (some_elements : 0 < n) :
    n ≤ blocksOf n size * size ∧ (blocksOf n size - 1) * size < n := by
  have split := Nat.div_add_mod (n + size - 1) size
  have rest := Nat.mod_lt (n + size - 1) some_room
  have turn : blocksOf n size * size = size * ((n + size - 1) / size) := Nat.mul_comm _ _
  have less : (blocksOf n size - 1) * size = blocksOf n size * size - size := by
    rw [Nat.sub_mul, Nat.one_mul]
  omega

def today : Design where
  makeElements n := n * ({ calls := 1, netKept := elementBytes, rustKept := nativeElementBytes, gcHandles := 1,
                           finalizers := 1 } : Cost)
  setValue _ := toldWrite
  readValue := { inPlace := 1 }
  readFromElsewhere := { calls := 1, copied := 8 }
  -- The step changed, the value is published, written by a source, and told back.
  updateBinding := ({ calls := 1, callbacks := 1, copied := 48 } : Cost) + toldWrite
  changeClass _ setters _ := ({ calls := 1, copied := 16 } : Cost) + setters * (toldWrite + { netKept := sourceBytes })
  attachTree n styles setters :=
    -- The child, and the parent it inherits from.
    n * (({ calls := 2, netKept := childPlaceBytes } : Cost) + styles * ({ netKept := attachmentBytes } : Cost)
      + setters * (toldWrite + { netKept := setterBytes + sourceBytes }))
  layout _ overrides kids := overrides * ({ callbacks := 2, copied := 64 } : Cost) + kids * ({ calls := 2, copied := 48 } : Cost)
  readBounds := { leafCalls := 1, copied := layoutInfoBytes }
  scroll rows bindings :=
    -- Needs, prepares, is prepared, is cleared; the data of the row and its bindings.
    rows * (({ callbacks := 4 } : Cost) + (1 + bindings) * toldWrite)
  dropTree n := { calls := 1 + blocksOf n 64, copied := 8 * n, gcHandles := n, finalizers := n }
  frame _ writes := writes * toldWrite

def planned : Design where
  makeElements n :=
    n * ({ inPlace := 3, netKept := thinElementBytes, rustKept := recordedElementBytes } : Cost)
      + { calls := blocksOf n blockRecords, gcHandles := 1, finalizers := 1 }
  setValue heard := if heard then toldWrite else { inPlace := 3 }
  readValue := { inPlace := 1 }
  readFromElsewhere := { calls := 1, copied := 8 }
  -- FerroUI has the expression and the property: it writes the value itself.
  updateBinding := { calls := 1, copied := 24 }
  changeClass _ _ heard := ({ calls := 1, copied := 4 } : Cost) + heard * ({ callbacks := 1, copied := 64, netShort := argsBytes } : Cost)
  attachTree n _ _ := n * ({ inPlace := 2 } : Cost) + { calls := 1 }
  layout _ overrides kids := overrides * ({ callbacks := 2, copied := 64 } : Cost) + kids * ({ calls := 2, copied := 48 } : Cost)
  readBounds := { inPlace := 1 }
  scroll rows bindings := rows * (({ callbacks := 4 } : Cost) + (1 + bindings) * ({ inPlace := 3 } : Cost))
  dropTree _ := { calls := 2, gcHandles := 1, finalizers := 1 }
  -- The sets are taken with one call, which looks at a word for 64 records of the window.
  frame n writes := writes * ({ inPlace := 3 } : Cost) + { calls := 1, inPlace := blocksOf n 64 }

end FerroLean.Bindings.Avalonia.OperationCosts
