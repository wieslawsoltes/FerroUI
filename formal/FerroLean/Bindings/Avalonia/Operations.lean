import FerroLean.Bindings.Avalonia.LoadsAndWeights

/-!
  # FerroLean.Bindings.Avalonia.Operations

  The operations of the map by name, with sizes: the page shows their costs, and `formal/avalonia_budgets.json` has them
  for tests that count the same things while the operation runs.
-/

namespace FerroLean.Bindings.Avalonia.Operations
open FerroLean.Bindings.Avalonia.CostModel FerroLean.Bindings.Avalonia.OperationCosts
open FerroLean.Bindings.Avalonia.LoadsAndWeights

/-- The time of an operation in tenths of a nanosecond; `atLeast` when a part of it is not measured. -/
structure Time where
  tenths : Nat
  atLeast : Bool := false

structure Operation where
  key : String
  text : String
  sizes : List (String × Nat)
  cost : Design → Cost
  timeToday : Option Time := none
  timePlanned : Option Time := none

def operations : List Operation := [
  { key := "make_elements", text := "Make 1,000 elements", sizes := [("elements", 1000)], cost := (·.makeElements 1000)
    timeToday := some ⟨1000 * makeWeight.tenths, false⟩, timePlanned := some ⟨1000 * birthWeight.tenths, false⟩ },
  { key := "set_value_unheard", text := "Set a value nobody listens to", sizes := [("writes", 1)], cost := (·.setValue false)
    timeToday := some ⟨toldWeight.tenths, false⟩, timePlanned := some ⟨placeWeight.tenths, false⟩ },
  { key := "set_value_heard", text := "Set a value somebody listens to", sizes := [("writes", 1)], cost := (·.setValue true)
    timeToday := some ⟨toldWeight.tenths, true⟩, timePlanned := some ⟨toldWeight.tenths, true⟩ },
  { key := "read_value", text := "Read a value of the object", sizes := [("reads", 1)], cost := (·.readValue)
    timeToday := some ⟨slotWeight.tenths, false⟩, timePlanned := some ⟨slotWeight.tenths, false⟩ },
  { key := "read_value_elsewhere", text := "Read a value that is inherited or of a style", sizes := [("reads", 1)], cost := (·.readFromElsewhere)
    timeToday := some ⟨getWeight.tenths, true⟩, timePlanned := some ⟨getWeight.tenths, true⟩ },
  { key := "update_binding", text := "The source of a binding changes", sizes := [("bindings", 1)], cost := (·.updateBinding)
    timeToday := some ⟨callWeight.tenths + toldWeight.tenths, true⟩, timePlanned := some ⟨callWeight.tenths, true⟩ },
  { key := "change_class", text := "Change a class that turns 3 values of a style on", sizes := [("styles", 1), ("setters", 3), ("heard", 0)]
    cost := (·.changeClass 1 3 0), timeToday := some ⟨callWeight.tenths + 3 * toldWeight.tenths, true⟩, timePlanned := some ⟨callWeight.tenths, true⟩ },
  { key := "attach_tree", text := "Attach 1,000 elements, a style with 2 values for each", sizes := [("elements", 1000), ("styles", 1), ("setters", 2)]
    cost := (·.attachTree 1000 1 2), timeToday := some ⟨1000 * (2 * callWeight.tenths + 2 * toldWeight.tenths), true⟩ },
  { key := "layout", text := "Lay out 1,000 elements, 10 with overrides and 5 children each", sizes := [("elements", 1000), ("overrides", 10), ("children", 50)]
    cost := (·.layout 1000 10 50) },
  { key := "read_bounds", text := "Read the bounds of an element", sizes := [("reads", 1)], cost := (·.readBounds)
    timeToday := some ⟨leafWeight.tenths, true⟩, timePlanned := some ⟨slotWeight.tenths, false⟩ },
  { key := "scroll_rows", text := "Scroll 10 rows with 4 bindings into view", sizes := [("rows", 10), ("bindings", 4)], cost := (·.scroll 10 4)
    timeToday := some ⟨50 * toldWeight.tenths, true⟩, timePlanned := some ⟨50 * placeWeight.tenths, true⟩ },
  { key := "drop_tree", text := "Drop 1,000 elements", sizes := [("elements", 1000)], cost := (·.dropTree 1000) },
  { key := "frame_of_writes", text := "A frame with 100 writes nobody hears in a window of 100,000 elements", sizes := [("elements", 100000), ("writes", 100)]
    cost := (·.frame 100000 100), timeToday := some ⟨100 * toldWeight.tenths, false⟩, timePlanned := some ⟨100 * placeWeight.tenths, true⟩ }]

private def fields (c : Cost) : List (String × Nat) := [("calls", c.calls), ("leafCalls", c.leafCalls), ("callbacks", c.callbacks),
  ("inPlace", c.inPlace), ("copied", c.copied), ("netShort", c.netShort), ("netKept", c.netKept), ("rustKept", c.rustKept),
  ("gcHandles", c.gcHandles), ("finalizers", c.finalizers)]

private def object (entries : List (String × Nat)) : String :=
  "{" ++ String.intercalate ", " (entries.map (fun e => s!"\"{e.1}\": {e.2}")) ++ "}"

private def entry (o : Operation) : String :=
  "    {\"operation\": \"" ++ o.key ++ "\", \"sizes\": " ++ object o.sizes ++ ",\n     \"today\": " ++ object (fields (o.cost today)) ++
  ",\n     \"planned\": " ++ object (fields (o.cost planned)) ++ "}"

/-- The file of the budgets. -/
def budgets : String :=
  "{\n  \"suite\": \"FerroUI.Avalonia\",\n  \"operations\": [\n" ++ String.intercalate ",\n" (operations.map entry) ++ "\n  ]\n}\n"

/-- The operations have names of their own. -/
theorem operations_are_named_once : (operations.map (·.key)).Nodup := by decide

/-- The plan crosses no more often than today in any of them. -/
theorem plan_never_crosses_more_often :
    operations.all (fun o => decide ((o.cost planned).crossings ≤ (o.cost today).crossings)) = true := by decide

end FerroLean.Bindings.Avalonia.Operations
