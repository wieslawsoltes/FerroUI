import FerroLean.Bindings.Avalonia.OperationCosts

/-!
  # FerroLean.Bindings.Avalonia.LoadsAndWeights

  Times measured with the real library, and what a whole window costs by the model. The times are data: no law is
  about them but the arithmetic. With them a design is compared before it is built.
-/

namespace FerroLean.Bindings.Avalonia.LoadsAndWeights
open FerroLean.Bindings.Avalonia.CostModel FerroLean.Bindings.Avalonia.OperationCosts

/-- A time in tenths of a nanosecond, on an Apple M3 Pro. -/
structure Weight where
  what : String
  tenths : Nat
  /-- Measured with the real library, or with a model of it. -/
  real : Bool := true
  deriving Repr

def callWeight : Weight := ⟨"a call with a transition of the collector, for a function that does nothing else", 21, true⟩
def leafWeight : Weight := ⟨"a call without one", 14, true⟩
def slotWeight : Weight := ⟨"a value read in its slot", 9, true⟩
def placeWeight : Weight := ⟨"a value compared and written in its slot by .NET", 30, true⟩
def toldWeight : Weight := ⟨"a value written by a call, 33 ns, and the change told back with its arguments, 31 ns", 640, true⟩
def makeWeight : Weight := ⟨"a border: FerroUI's object 81 ns, address 33, memory of .NET 35, handle and finalizer 18", 1670, true⟩
def birthWeight : Weight := ⟨"a border from a birth block, FerroUI's object still made", 1040, false⟩

def weights : List Weight := [callWeight, leafWeight, slotWeight, placeWeight, toldWeight, makeWeight, birthWeight]

/-- What a window is made of. -/
structure Load where
  name : String
  elements : Nat
  values : Nat
  styles : Nat
  setters : Nat

/-- The wall of tiles. The number of styles and setters is a supposition, the others are counted. -/
def wall : Load := ⟨"wall of tiles", 352000, 5, 1, 2⟩

structure Part where
  name : String
  cost : Cost

/-- The cost of building a window, by what causes it. -/
def build (d : Design) (l : Load) : List Part := [
  ⟨"Elements", d.makeElements l.elements⟩,
  ⟨"Values that nobody listens to", (l.elements * l.values) * d.setValue false⟩,
  ⟨"Tree without styles", d.attachTree l.elements 0 0⟩ ]

/-- The part of the styles: what attaching costs more with them. -/
def styleCost (d : Design) (l : Load) : Nat × Nat :=
  let whole := d.attachTree l.elements l.styles l.setters
  let bare := d.attachTree l.elements 0 0
  (whole.crossings - bare.crossings, whole.netKept - bare.netKept)

/-- The time that writes nobody hears take more than they have to, in tenths of a nanosecond. -/
def unheardLoss (l : Load) : Nat := l.elements * l.values * (toldWeight.tenths - placeWeight.tenths)

/-- The time the values of styles take at least, if each costs what a write costs. -/
def styleLoss (l : Load) : Nat := l.elements * l.setters * toldWeight.tenths

def elementLoss (l : Load) : Nat := l.elements * (makeWeight.tenths - birthWeight.tenths)

/-- The order of the three losses of the wall in time: writes, styles, elements. -/
theorem losses_of_the_wall_in_time :
    elementLoss wall < styleLoss wall ∧ styleLoss wall < unheardLoss wall ∧
    unheardLoss wall = 1073600000 ∧ styleLoss wall = 450560000 ∧ elementLoss wall = 221760000 := by decide

/-- What .NET keeps for the wall: the objects of elements and what styles leave at each of them are the two large
    parts, nearly of one size, and together 1,064 bytes for an element with its place in two lists. -/
theorem kept_by_the_wall :
    (today.makeElements wall.elements).netKept = 197120000 ∧ (styleCost today wall).2 = 171776000 ∧
    ((today.makeElements wall.elements + today.attachTree wall.elements wall.styles wall.setters).netKept
      = 1064 * wall.elements) := by decide

end FerroLean.Bindings.Avalonia.LoadsAndWeights
