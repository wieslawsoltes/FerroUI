import FerroLean.Bindings.Avalonia.OperationCosts

/-!
  # FerroLean.Bindings.Avalonia.LoadsAndWeights

  Times measured with the real library, and what a whole window costs by the model. The times are data: no law is
  about them but the arithmetic. With them a design is compared before it is built.
-/

namespace FerroLean.Bindings.Avalonia.LoadsAndWeights
open FerroLean.Bindings.Avalonia.CostModel FerroLean.Bindings.Avalonia.OperationCosts

/-- A time in tenths of a nanosecond. -/
structure Weight where
  what : String
  tenths : Nat
  /-- Measured with the library, or with a model of it. -/
  real : Bool := true
  /-- The time of the library, and the last commit before it. -/
  when_ : String := "2026-12-20 13:30, cc45e217e0"
  deriving Repr

def machine : String := "Apple M3 Pro, .NET 11, other builds running"

def callWeight : Weight := { what := "a call with a transition of the collector, for a function that does nothing else", tenths := 21 }
def leafWeight : Weight := { what := "a call without one", tenths := 14 }
def getWeight : Weight := { what := "a value read by a call with a handle", tenths := 140 }
def slotWeight : Weight := { what := "a value read in its slot", tenths := 9 }
def placeWeight : Weight := { what := "a value compared and written in its slot by .NET", tenths := 30 }
def writeWeight : Weight := { what := "a value written by a call, in FerroUI", tenths := 330, when_ := "2026-12-20 12:31, 90cf82b7a8" }
def toldWeight : Weight := { what := "the same with what .NET does around it, the change told back and its arguments", tenths := 640, when_ := "2026-12-20 12:31, 90cf82b7a8" }
def makeWeight : Weight := { what := "a border: the object of FerroUI 81 ns, its address 33, memory of .NET 35, handle and finalizer 18", tenths := 1670, when_ := "2026-12-20 12:31, 90cf82b7a8" }
def birthWeight : Weight := { what := "a border from a birth block: the object of FerroUI 81 ns, the rest of the block 23", tenths := 1040, real := false }
def nowWeight : Weight := { what := "an object, its weak handle and finalizer object, without FerroUI's element", tenths := 3220, real := false }
def islandWeight : Weight := { what := "the same object in an island", tenths := 670, real := false }
def mapWeight : Weight := { what := "the .NET object found by address, 350,000 elements", tenths := 205, real := false }
def numberWeight : Weight := { what := "the same by a number in the element", tenths := 88, real := false }

def weights : List Weight := [callWeight, leafWeight, getWeight, slotWeight, placeWeight, writeWeight, toldWeight, makeWeight,
  birthWeight, nowWeight, islandWeight, mapWeight, numberWeight]

/-- What a window is made of, and what comes into it when it scrolls. -/
structure Load where
  name : String
  elements : Nat
  values : Nat
  /-- Values that are objects, and go to a second property of FerroUI. -/
  objects : Nat
  styles : Nat
  setters : Nat

/-- The wall of tiles is built. Elements and values are counted; objects, styles and setters are supposed. -/
def wall : Load := ⟨"the wall of tiles is built", 352000, 5, 1, 1, 2⟩

/-- A frame of a list that scrolls: containers that get another item, each with bindings. -/
structure Scroll where
  name : String
  rows : Nat
  bindings : Nat

def list : Scroll := ⟨"a frame of a list that scrolls by 10 rows with 4 bindings", 10, 4⟩

/-- What attaching costs more with styles than without: crossings, and bytes .NET keeps. -/
def styleCost (d : Design) (l : Load) : Nat × Nat :=
  let whole := d.attachTree l.elements l.styles l.setters
  let bare := d.attachTree l.elements 0 0
  (whole.crossings - bare.crossings, whole.netKept - bare.netKept)

/-- Times that are lost, in tenths of a nanosecond. -/
def unheardLoss (l : Load) : Nat := l.elements * l.values * (toldWeight.tenths - placeWeight.tenths)
def styleLoss (l : Load) : Nat := l.elements * l.setters * toldWeight.tenths
def objectLoss (l : Load) : Nat := l.elements * (nowWeight.tenths - islandWeight.tenths)
def secondWriteLoss (l : Load) : Nat := l.elements * l.objects * writeWeight.tenths
def childLoss (l : Load) : Nat := l.elements * 2 * callWeight.tenths
def scrollWriteLoss (s : Scroll) : Nat := s.rows * (1 + s.bindings) * (toldWeight.tenths - placeWeight.tenths)
def scrollFindLoss (s : Scroll) : Nat := s.rows * 4 * (mapWeight.tenths - numberWeight.tenths)

/-- The order of the losses of the wall in time: writes nobody hears, the objects of elements, values of styles, second
    stores of objects, calls for children. -/
theorem losses_of_the_wall_in_time :
    childLoss wall < secondWriteLoss wall ∧ secondWriteLoss wall < styleLoss wall ∧ styleLoss wall < objectLoss wall ∧
    objectLoss wall < unheardLoss wall := by decide

/-- What .NET keeps for the wall: the objects of elements and what styles leave at each of them are the two large
    parts, nearly of one size, and together 1,064 bytes for an element with its place in two lists. -/
theorem kept_by_the_wall :
    (today.makeElements wall.elements).netKept = 197120000 ∧ (styleCost today wall).2 = 171776000 ∧
    ((today.makeElements wall.elements + today.attachTree wall.elements wall.styles wall.setters).netKept
      = 1064 * wall.elements) := by decide

end FerroLean.Bindings.Avalonia.LoadsAndWeights
