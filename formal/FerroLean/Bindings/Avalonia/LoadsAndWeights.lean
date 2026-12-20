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

/-- The middle of the rounds of `FerroUI.Avalonia.Budgets`, which `micro.json` has. -/
def budgetRun : String := "2026-12-20 15:10, 8c9016dead"

def callWeight : Weight := { what := "a call with a transition of the collector, for a function that does nothing else", tenths := 21 }
def leafWeight : Weight := { what := "a call without one", tenths := 14 }
def unsetWeight : Weight := { what := "a value read that is not set", tenths := 40, when_ := budgetRun }
def slotWeight : Weight := { what := "a value read that is set", tenths := 59, when_ := budgetRun }
def elsewhereWeight : Weight := { what := "a value read that is inherited", tenths := 464, when_ := budgetRun }
def boundsWeight : Weight := { what := "the bounds read", tenths := 118, when_ := budgetRun }
def quietWeight : Weight := { what := "a value set that nobody hears", tenths := 129, when_ := budgetRun }
def enumWeight : Weight := { what := "an enumeration set", tenths := 445, when_ := budgetRun }
def toldWeight : Weight := { what := "a value set that a listener hears", tenths := 777, when_ := budgetRun }
def brushWeight : Weight := { what := "a brush set", tenths := 958, when_ := budgetRun }
def makeWeight : Weight := { what := "a border made", tenths := 2478, when_ := budgetRun }
def filledWeight : Weight := { what := "a border made with five values", tenths := 3597, when_ := budgetRun }
def bindingWeight : Weight := { what := "a binding to a number, updated", tenths := 2502, when_ := budgetRun }
def textBindingWeight : Weight := { what := "a binding to a text, updated", tenths := 5791, when_ := budgetRun }
def classWeight : Weight := { what := "a class that turns three values on or off", tenths := 7479, when_ := budgetRun }
def attachWeight : Weight := { what := "an element a style gives two values, attached and taken away", tenths := 93589, when_ := budgetRun }
def layoutWeight : Weight := { what := "an element laid out again", tenths := 3280, when_ := budgetRun }
def nativeWeight : Weight := { what := "the object of FerroUI in a border", tenths := 810, when_ := "2026-12-20 12:31, 90cf82b7a8" }
def birthWeight : Weight := { what := "a border from a birth block, without the object of FerroUI", tenths := 230, real := false }
def islandWeight : Weight := { what := "an object of .NET in an island, without FerroUI's element", tenths := 670, real := false }
def mapWeight : Weight := { what := "the .NET object found by address, 350,000 elements", tenths := 205, real := false }
def numberWeight : Weight := { what := "the same by a number in the element", tenths := 88, real := false }

def weights : List Weight := [callWeight, leafWeight, unsetWeight, slotWeight, elsewhereWeight, boundsWeight, quietWeight, enumWeight, toldWeight,
  brushWeight, makeWeight, filledWeight, bindingWeight, textBindingWeight, classWeight, attachWeight, layoutWeight, nativeWeight, birthWeight,
  islandWeight, mapWeight, numberWeight]

/-- What a window is made of, and what comes into it when it scrolls. -/
structure Load where
  name : String
  elements : Nat
  values : Nat
  /-- Values that are objects, and go to a second property of FerroUI. -/
  objects : Nat
  styles : Nat
  setters : Nat

/-- Elements and values are those of the wall of tiles; the styles are supposed, the wall has none at its elements. -/
def wall : Load := ⟨"a window as large as the wall of tiles is built", 352000, 5, 1, 1, 2⟩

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
def styleLoss (l : Load) : Nat := l.elements * l.setters * (classWeight.tenths / 3)
/-- What .NET adds to the object of FerroUI, against an object in an island. -/
def objectLoss (l : Load) : Nat := l.elements * (makeWeight.tenths - nativeWeight.tenths - islandWeight.tenths)
def secondWriteLoss (l : Load) : Nat := l.elements * l.objects * (brushWeight.tenths - quietWeight.tenths)
def birthLoss (l : Load) : Nat := l.elements * (2 * callWeight.tenths + islandWeight.tenths - birthWeight.tenths)
def scrollWriteLoss (s : Scroll) : Nat := s.rows * (brushWeight.tenths - quietWeight.tenths)

/-- The order of the losses in time: the values of styles, the objects of elements, second stores of objects, and what
    birth blocks save after that. -/
theorem losses_of_the_wall_in_time :
    birthLoss wall < secondWriteLoss wall ∧ secondWriteLoss wall < objectLoss wall ∧ objectLoss wall < styleLoss wall := by decide

/-- A border with five values is its own time and five values nobody hears, to a seventh: 48 ns of it have no place yet.
    Nothing large hides in the making of an element any more. -/
theorem filled_border_is_explained :
    makeWeight.tenths + 5 * quietWeight.tenths < filledWeight.tenths ∧
    filledWeight.tenths * 6 ≤ (makeWeight.tenths + 5 * quietWeight.tenths) * 7 := by decide

/-- Attaching one element with a style of two values and taking it away takes as long as 37 borders. The calls the model
    knows are four of the 23 that were counted. -/
theorem attaching_is_not_explained :
    attachWeight.tenths / makeWeight.tenths = 37 ∧ (today.attachTree 1 1 2).crossings = 4 := by decide

/-- What .NET keeps: what styles leave at each element is now more than the object of the element, and together they are
    840 bytes for an element with its place in two lists. -/
theorem kept_by_the_wall :
    (today.makeElements wall.elements).netKept = 118272000 ∧ (styleCost today wall).2 = 171776000 ∧
    ((today.makeElements wall.elements + today.attachTree wall.elements wall.styles wall.setters).netKept
      = 840 * wall.elements) := by decide

end FerroLean.Bindings.Avalonia.LoadsAndWeights
