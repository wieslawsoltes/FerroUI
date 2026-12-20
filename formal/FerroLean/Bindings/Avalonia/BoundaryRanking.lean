import FerroLean.Bindings.Avalonia.BoundaryRules
import FerroLean.Bindings.Avalonia.LoadsAndWeights

/-!
  # FerroLean.Bindings.Avalonia.BoundaryRanking

  The steps that pay the debts, in the order of what they save when the wall is built. The order of the list is
  checked, so a new weight that changes it fails the build until the list is put right.
-/

namespace FerroLean.Bindings.Avalonia.BoundaryRanking
open BoundaryRules LoadsAndWeights OperationCosts

structure Saving where
  step : Step
  what : String
  /-- Tenths of a nanosecond when the wall is built, and in a frame of the list that scrolls. -/
  wall : Nat
  scroll : Nat
  /-- Bytes .NET keeps less for the wall. -/
  bytes : Nat := 0
  /-- Days of an agent, as the research estimates them; 0 for no estimate. -/
  days : Nat := 0
  note : String := ""

def savings : List Saving := [
  { step := .writeSlots, what := "Step 1 and 2: .NET writes the slot, effects go as sets of changes", wall := unheardLoss wall,
    scroll := scrollWriteLoss list, days := 6, note := "The sets need levels, or a frame grows with the tree." },
  { step := .islands, what := "Step 3: one .NET object holds a connected tree", wall := objectLoss wall, scroll := scrollFindLoss list
    bytes := (today.makeElements wall.elements).netKept - (planned.makeElements wall.elements).netKept, days := 5
    note := "Measured with a model. The collections that wait for these objects come on top." },
  { step := .oneStyleEngine, what := "FerroUI matches the styles of .NET, with numbers for class names", wall := styleLoss wall, scroll := 0
    bytes := (styleCost today wall).2, note := "At least; matching in .NET is not measured. One style with two values for each element is supposed." },
  { step := .birthBlocks, what := "Step 4: blocks of new elements, links as numbers", wall := childLoss wall + wall.elements * (makeWeight.tenths - birthWeight.tenths)
    scroll := 0, bytes := wall.elements * childPlaceBytes, days := 6 },
  { step := .columns, what := "Step 5: layout of closed kinds in columns", wall := wall.elements * (490 - 110), scroll := 0, days := 10
    note := "49 against 11 ns for an element in the order of the tree, in Rust alone." },
  { step := .oneStore, what := "Types of objects both sides know, so that a value has one property", wall := secondWriteLoss wall, scroll := 0
    note := "One value that is an object is supposed for each element." },
  { step := .handlersAtSender, what := "Handlers lie in the .NET object of the sender", wall := 0, scroll := 0, note := "Costs no time; a static table keeps what they refer to alive." },
  { step := .law, what := "Laws for shared forms that have none", wall := 0, scroll := 0, note := "Costs no time; the code may then leave checks out." }]

/-- The list is in the order of what is saved. -/
theorem savings_are_in_order : (savings.map (·.wall)).Pairwise (· ≥ ·) := by decide

/-- Every debt has a step in the list. -/
theorem every_debt_is_paid_by_a_step : debts.all (fun d => savings.any (fun s => s.step == d.2)) = true := by decide

end FerroLean.Bindings.Avalonia.BoundaryRanking
