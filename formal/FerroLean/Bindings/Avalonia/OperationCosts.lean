import FerroLean.Bindings.Avalonia.CostModel

/-!
  # FerroLean.Bindings.Avalonia.OperationCosts

  The cost of the ten most used operations as functions of their sizes: what the code of `bindings/avalonia` does
  today, and what the design with birth blocks, columns, islands and one engine for styles does. The calls, the calls of
  .NET and the bytes of `today` are those that were counted (`FerroUI.Avalonia.Budgets/budgets.json`), where that project
  has the same operation; the other sizes are counted from the fields.
-/

namespace FerroLean.Bindings.Avalonia.OperationCosts
open FerroLean.Bindings.Avalonia.CostModel

/-- The object of a border and the one that owns its handle. -/
def elementBytes : Nat := 336
/-- An object of FerroUI, and its record. -/
def nativeElementBytes : Nat := 1024 + 64
/-- The arguments of `PropertyChanged`. -/
def argsBytes : Nat := 80
/-- A value of a style that is an object .NET keeps beside FerroUI, as a brush: what the budgets count more for an element that
    is attached and taken away. -/
def objectOfAStyle : Cost := { calls := 3, callbacks := 2, netShort := 208 }
/-- What they count for any element, with or without a style of plain values. -/
def attachedAndTakenAway : Cost := { calls := 4, netShort := 1104 }
/-- The two lists of children of a parent with their arrays, for each child. -/
def childPlaceBytes : Nat := 16
/-- The bounds: four numbers. -/
def boundsBytes : Nat := 32
/-- The object of an element in an island, with its place there. -/
def thinElementBytes : Nat := 58
/-- An object of FerroUI whose layout is in the columns of a record: 240 bytes less in the object, 136 more in the record.
    Only elements that rest without an object would come down to the record alone. -/
def recordedElementBytes : Nat := nativeElementBytes - 240 + 136
/-- The elements of a birth block, and those that are made ahead with one call today. -/
def blockRecords : Nat := 1024
def madeAhead : Nat := 64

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
  /-- `n` elements, for each `styles` styles that match with `setters` plain values in all. -/
  attachTree (n styles setters : Nat) : Cost
  /-- `n` elements, of which `overrides` have a class that measures and arranges `kids` children in all. -/
  layout (n overrides kids : Nat) : Cost
  readBounds : Cost
  /-- `rows` containers get another item, with `bindings` values each. -/
  scroll (rows bindings : Nat) : Cost
  dropTree (n : Nat) : Cost
  /-- A frame in which `writes` values of a tree of `n` were set and nobody listens. -/
  frame (n writes : Nat) : Cost

/-- A value somebody hears: a call, and the change that is told back. -/
def toldWrite : Cost := { calls := 1, callbacks := 1, copied := 8 + 64, netShort := argsBytes }
/-- A value nobody hears: .NET asks the bits, writes the slot and notes the effect. -/
def quietWrite : Cost := { inPlace := 3 }
/-- The list of changes is announced with the first of them, and taken. -/
def changesTaken : Cost := { calls := 2 }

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
  makeElements n := n * ({ inPlace := 2, netKept := elementBytes, rustKept := nativeElementBytes, gcHandles := 1,
                           finalizers := 1 } : Cost) + { calls := blocksOf n madeAhead }
  setValue heard := if heard then toldWrite else quietWrite
  readValue := { inPlace := 1 }
  readFromElsewhere := { calls := 1, copied := 8 }
  -- FerroUI runs the path and writes the property. The bytes are those of the source that tells the change.
  updateBinding := { calls := 1, copied := 48, netShort := 168 }
  -- The class as a text. FerroUI turns the values of its styles.
  changeClass _ _ heard := ({ calls := 1, copied := 16 } : Cost) + heard * ({ callbacks := 1, copied := 64, netShort := argsBytes } : Cost)
  -- The child, and the parent it inherits from.
  attachTree n _ _ := n * ({ calls := 2, netKept := childPlaceBytes } : Cost)
  layout _ overrides kids := overrides * ({ callbacks := 2, copied := 64 } : Cost) + kids * ({ calls := 2, copied := 48 } : Cost)
  readBounds := { inPlace := 1, copied := boundsBytes }
  scroll rows bindings :=
    -- Needs, prepares, is prepared, is cleared; the data of the row, which is an object, and its bindings.
    rows * (({ callbacks := 4 } : Cost) + toldWrite + bindings * ({ calls := 1, copied := 48 } : Cost))
  dropTree n := { calls := 1 + blocksOf n 64, copied := 8 * n, gcHandles := n, finalizers := n }
  frame _ writes := writes * quietWrite + changesTaken

def planned : Design where
  makeElements n :=
    n * ({ inPlace := 3, netKept := thinElementBytes, rustKept := recordedElementBytes } : Cost)
      + { calls := blocksOf n blockRecords, gcHandles := 1, finalizers := 1 }
  setValue := today.setValue
  readValue := { inPlace := 1 }
  readFromElsewhere := { calls := 1, copied := 8 }
  updateBinding := { calls := 1, copied := 24 }
  changeClass _ _ heard := ({ calls := 1, copied := 4 } : Cost) + heard * ({ callbacks := 1, copied := 64, netShort := argsBytes } : Cost)
  attachTree n _ _ := n * ({ inPlace := 2 } : Cost) + { calls := 1 }
  layout := today.layout
  readBounds := { inPlace := 1 }
  scroll rows bindings := rows * (({ callbacks := 4 } : Cost) + (1 + bindings) * ({ inPlace := 3 } : Cost))
  dropTree _ := { calls := 2, gcHandles := 1, finalizers := 1 }
  frame := today.frame

end FerroLean.Bindings.Avalonia.OperationCosts
