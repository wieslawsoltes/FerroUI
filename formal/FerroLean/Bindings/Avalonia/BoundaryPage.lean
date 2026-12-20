import FerroLean.Bindings.Avalonia.BoundaryRules
import FerroLean.Bindings.Avalonia.LoadsAndWeights

/-!
  # FerroLean.Bindings.Avalonia.BoundaryPage

  Writes `docs/avalonia-boundary-map.md` from the map, the rules and the costs. `verify.py` compares the page with
  the one in the repository.
-/

namespace FerroLean.Bindings.Avalonia.BoundaryPage
open BoundaryMap BoundaryPlan BoundaryRules CostModel OperationCosts LoadsAndWeights

def Area.text : Area → String
  | .values => "Values" | .objectValues => "Object values" | .directProperties => "Direct properties"
  | .sources => "Sources" | .styles => "Styles" | .classes => "Classes" | .markup => "Markup" | .tree => "Tree"
  | .items => "Items" | .selection => "Selection" | .input => "Input" | .nativeEvents => "Events of FerroUI"
  | .layoutOverrides => "Layout overrides" | .layoutResults => "Layout results" | .drawing => "Drawing"
  | .media => "Media" | .pixels => "Pixels" | .text => "Text" | .dispatcher => "Dispatcher" | .release => "Release"
  | .peers => "Object of an element" | .startUp => "Start-up" | .signals => "Signals" | .commandRing => "Command ring"
  | .frames => "Frames" | .culture => "Culture" | .popups => "Popups" | .changes => "Sets of changes"

def Side.text : Side → String | .rust => "FerroUI" | .net => ".NET"
def Way.text : Way → String
  | .readInPlace => "read in place" | .writeInPlace => "written in place" | .changeSet => "set of changes"
  | .call => "call" | .leafCall => "call without transition" | .callBack => "call of .NET"
def Thread.text : Thread → String | .ui => "UI" | .any => "any" | .render => "render"
def Alive.text : Alive → String
  | .owner => "its owner in FerroUI" | .countedHandle => "a counted handle of .NET" | .weakHandle => ".NET; FerroUI has a weak handle"
  | .strongHandle => "a strong reference" | .process => "the process" | .call => "the call"
def Reason.text : Reason → String
  | .noCall => "no call" | .applicationCode => "code of the application" | .engineWork => "work of the engine"
  | .batch => "many changes at once" | .startUp => "start-up" | .missingState => "the state is elsewhere"
def Rule.text : Rule → String
  | .oneStore => "one store" | .throughAbi => "through the ABI" | .noStrongHandle => "no strong handle"
  | .reasonToCross => "a reason to cross" | .oneThread => "one thread" | .proven => "proven"

def listed (texts : List String) : String := String.intercalate ", " texts
def row (cells : List String) : String := "| " ++ String.intercalate " | " cells ++ " |"

def boundaryRow (b : Boundary) : String :=
  row [Area.text b.area, b.state, listed (b.owners.map Side.text), listed (b.writers.map Side.text), b.form,
    listed (b.ways.map Way.text), Reason.text b.reason, Thread.text b.thread, Alive.text b.alive,
    listed ((rules.filter (fun r => !(keeps b r))).map Rule.text)]

def boundaryTable (map : List Boundary) : List String :=
  [row ["Boundary", "State", "Who has it", "Who writes it", "Form", "How it crosses", "Why", "Thread", "Kept alive by", "Breaks"],
   row (List.replicate 10 "---")] ++ map.map boundaryRow

/-- A number with commas. -/
def grouped (n : Nat) : String :=
  let digits := (toString n).toList
  let first := digits.length % 3
  let rec go : List Char → Nat → List Char
    | [], _ => []
    | c :: rest, 0 => ',' :: c :: go rest 2
    | c :: rest, left + 1 => c :: go rest left
  String.ofList (go digits (if first = 0 then 3 else first))

def costCells (c : Cost) : List String :=
  [grouped (c.calls + c.leafCalls), grouped c.callbacks, grouped c.inPlace, grouped c.copied, grouped c.netShort, grouped c.netKept,
   grouped c.finalizers]

def operations : List (String × (Design → Cost)) := [
  ("Make 1,000 elements", (·.makeElements 1000)),
  ("Set a value nobody listens to", (·.setValue false)),
  ("Set a value somebody listens to", (·.setValue true)),
  ("Read a value of the object", (·.readValue)),
  ("Read a value that is inherited or of a style", (·.readFromElsewhere)),
  ("Change a class that turns 3 values of a style on", (·.changeClass 1 3 0)),
  ("Attach 1,000 elements, a style with 2 values for each", (·.attachTree 1000 1 2)),
  ("Lay out 1,000 elements, 10 with overrides and 5 children each", (·.layout 1000 10 50)),
  ("Read the bounds of an element", (·.readBounds)),
  ("Scroll 10 rows with 4 bindings into view", (·.scroll 10 4)),
  ("Drop 1,000 elements", (·.dropTree 1000)),
  ("A frame with 100 writes in a window of 100,000 elements", (·.frame 100000 100))]

def costTable : List String :=
  [row ["Operation", "", "Calls", "Calls of .NET", "In place", "Bytes copied", "Bytes of .NET, short", "Bytes of .NET, kept", "Finalizers"],
   row (List.replicate 9 "---")] ++
  operations.flatMap (fun o => [row ([o.1, "today"] ++ costCells (o.2 today)), row (["", "plan"] ++ costCells (o.2 planned))])

def milliseconds (tenths : Nat) : String := grouped (tenths / 10000000) ++ " ms"
def tenths (n : Nat) : String := s!"{n / 10}.{n % 10} ns"

def lossTable : List String :=
  [row ["What", "Crossings today", "in the plan", "Kept by .NET today", "in the plan", "Time lost, about"],
   row (List.replicate 6 "---"),
   row ["Writes nobody listens to", grouped ((wall.elements * wall.values) * (today.setValue false).crossings), "0", "0", "0",
     milliseconds (unheardLoss wall)],
   row ["Values of styles", grouped (styleCost today wall).1, grouped (styleCost planned wall).1, grouped (styleCost today wall).2,
     grouped (styleCost planned wall).2, milliseconds (styleLoss wall) ++ " or more"],
   row ["Objects of elements", grouped (today.makeElements wall.elements).crossings, grouped (planned.makeElements wall.elements).crossings,
     grouped (today.makeElements wall.elements).netKept, grouped (planned.makeElements wall.elements).netKept,
     milliseconds (elementLoss wall) ++ ", and the work of the collector"]]

def page : String := String.intercalate "\n" (
  ["# FerroUI.Avalonia: the Map of the Boundary", "",
   "Every place where the C ABI and .NET meet: who has the state, its form, how it crosses, and what it costs. This page is written",
   "from the model in `formal/FerroLean/Bindings/Avalonia`, which checks the rules of",
   "[the architecture](avalonia-shim-architecture.md) (section 2.1). Change the model, then write the page with",
   "`lake exe export_conformance --boundary-map ../docs/avalonia-boundary-map.md` in `formal/`.", "",
   "## Today", ""] ++ boundaryTable BoundaryMap.today ++
  ["", "\"Breaks\" names the rules a boundary does not keep yet. A new breach fails the build until it is repaired.", "",
   "## The Plan", "",
   "Records both sides write, sets of changes, blocks of new elements, islands, and one engine for styles. Boundaries that do not change",
   "are left out. \"Proven\" stands where a law is still to be written before the code.", ""] ++ boundaryTable changed ++
  ["", "## Costs", "", "Counted by the model, not timed.", ""] ++ costTable ++
  ["", "## Times", "", "Measured on an Apple M3 Pro with .NET 11.", "", row ["What", "Time", "Measured with"], row (List.replicate 3 "---")] ++
  weights.map (fun w => row [w.what, tenths w.tenths, if w.real then "the library" else "a model"]) ++
  ["", "## Where Time and Memory Are Lost", "",
   s!"The {wall.name}: {grouped wall.elements} elements with {wall.values} values each, and {wall.styles} style with {wall.setters} values for each (supposed).", ""] ++ lossTable ++ [""])

theorem page_has_a_row_for_each_boundary :
    (boundaryTable BoundaryMap.today).length = BoundaryMap.today.length + 2 ∧
    (boundaryTable changed).length = changed.length + 2 := by
  simp [boundaryTable, List.length_map]

end FerroLean.Bindings.Avalonia.BoundaryPage
