import FerroLean.Bindings.Avalonia.BoundaryTexts
import FerroLean.Bindings.Avalonia.LifetimeRules
import FerroLean.Bindings.Avalonia.Operations

/-!
  # FerroLean.Bindings.Avalonia.BoundaryDiagrams

  The diagrams of the page as data, written as Mermaid. A sequence has as many crossings as the cost of its operation
  says; the machines of the lifetimes are drawn from `Lifetimes`, and who owns what from the map.
-/

namespace FerroLean.Bindings.Avalonia.BoundaryDiagrams
open BoundaryMap BoundaryTexts Lifetimes OperationCosts

inductive Where where
  | net | rust | shared | outside
  deriving DecidableEq

structure Box where
  id : String
  text : String
  side : Where

structure Arrow where
  source : String
  target : String
  text : String := ""
  /-- Drawn dotted: today only, or planned only, as the text says. -/
  dotted : Bool := false

/-- Mermaid ends a statement at a semicolon. -/
def plain (text : String) : String := text.replace ";" ","

def Where.name : Where → String | .net => "net" | .rust => "rust" | .shared => "shared" | .outside => "outside"

/-- Colours that can be read on a light and on a dark page. The legend of the page names them. -/
def classes : List String := [
  "  classDef net fill:#6f42c1,stroke:#6f42c1,color:#ffffff", "  classDef rust fill:#b35900,stroke:#b35900,color:#ffffff",
  "  classDef shared fill:#1a7f37,stroke:#1a7f37,color:#ffffff", "  classDef outside fill:#57606a,stroke:#57606a,color:#ffffff"]

def boxLine (b : Box) : String := s!"  {b.id}[\"{plain b.text}\"]:::{Where.name b.side}"
def arrowLine (a : Arrow) : String :=
  let line := if a.dotted then "-.->" else "-->"
  s!"  {a.source} {line}" ++ (if a.text = "" then " " else s!"|\"{plain a.text}\"| ") ++ a.target

def block (lines : List String) : List String := ["```mermaid"] ++ lines ++ ["```", ""]

def flow (direction : String) (boxes : List Box) (arrows : List Arrow) : List String :=
  block ([s!"flowchart {direction}"] ++ boxes.map boxLine ++ arrows.map arrowLine ++ classes)

def wholeBoxes : List Box := [
  ⟨"app", "Application and libraries", .outside⟩, ⟨"api", "Public API<br/>that of the official packages", .net⟩,
  ⟨"calls", "Generated calls", .net⟩, ⟨"objects", "Objects of the application<br/>handlers, data, overrides", .net⟩,
  ⟨"slots", "Values, pixels, signals<br/>read where they are", .shared⟩, ⟨"abi", "C ABI", .rust⟩,
  ⟨"store", "Property store, bindings, markup", .rust⟩, ⟨"engine", "Tree, styles, layout, input, text", .rust⟩,
  ⟨"recording", "Recording of a frame", .rust⟩, ⟨"render", "Renderer, its own thread", .rust⟩, ⟨"gpu", "GPU", .outside⟩]
def wholeArrows : List Arrow := [
  ⟨"app", "api", "members, unchanged", false⟩, ⟨"api", "slots", "read in place", false⟩, ⟨"api", "calls", "everything else", false⟩,
  ⟨"calls", "abi", "call", false⟩, ⟨"abi", "store", "", false⟩, ⟨"abi", "engine", "", false⟩, ⟨"store", "slots", "written in place", false⟩,
  ⟨"engine", "objects", "call of .NET, where a class overrides or listens", false⟩, ⟨"store", "objects", "call of .NET, for each change", false⟩,
  ⟨"engine", "recording", "draws", false⟩, ⟨"recording", "render", "handed over", false⟩, ⟨"render", "gpu", "commands", false⟩]

def frameBoxes : List Box := [
  ⟨"write", "A property is set", .net⟩, ⟨"slot", "Its slot", .shared⟩, ⟨"sets", "Sets of changed records<br/>planned", .shared⟩,
  ⟨"notify", "Notification for each write<br/>today", .rust⟩, ⟨"take", "The frame begins:<br/>sets are taken once", .rust⟩,
  ⟨"styles", "Styles", .rust⟩, ⟨"layout", "Measure and arrange<br/>what is marked", .rust⟩, ⟨"overrides", "Overrides of the application", .net⟩,
  ⟨"record", "Recording of what changed", .rust⟩, ⟨"render", "Renderer, its own thread", .rust⟩, ⟨"pixels", "Pixels", .outside⟩]
def frameArrows : List Arrow := [
  ⟨"write", "slot", "planned: in place, today: call", false⟩, ⟨"write", "sets", "planned: one bit", true⟩, ⟨"slot", "notify", "today", true⟩,
  ⟨"notify", "take", "today: marks the element", true⟩, ⟨"sets", "take", "planned", true⟩, ⟨"take", "styles", "", false⟩,
  ⟨"styles", "layout", "", false⟩, ⟨"layout", "overrides", "call of .NET", false⟩, ⟨"layout", "record", "", false⟩,
  ⟨"record", "render", "handed over", false⟩, ⟨"render", "pixels", "GPU", false⟩]

/-- The boundaries in three groups: shared memory, what FerroUI has alone, what .NET has alone, and what both have. -/
def owned (map : List Boundary) : List String :=
  let shared (b : Boundary) := b.ways.any (fun w => w == .readInPlace || w == .writeInPlace || w == .changeSet)
  let names (which : Boundary → Bool) := String.intercalate "<br/>" ((map.filter which).map (fun b => title b.area))
  let both (b : Boundary) := b.owners.length != 1
  let group (id text : String) (side : Where) (which : Boundary → Bool) : List Box :=
    if (map.filter which).isEmpty then [] else [⟨id, s!"{text}<br/><br/>{names which}", side⟩]
  flow "LR" (group "net" "Only .NET has it" .net (fun b => !(both b) && b.owners == [.net]) ++
    group "shared" "Both use one memory" .shared (fun b => !(both b) && b.owners == [.rust] && shared b) ++
    group "rust" "Only FerroUI has it" .rust (fun b => !(both b) && b.owners == [.rust] && !(shared b)) ++
    group "both" "Each has its own copy" .outside both)
    ([⟨"net", "shared", "reads, writes", false⟩, ⟨"rust", "shared", "reads, writes", false⟩] ++
      if (map.filter both).isEmpty then [] else [⟨"net", "both", "keeps in step", true⟩, ⟨"rust", "both", "keeps in step", true⟩])

structure Message where
  source : String
  target : String
  text : String
  /-- How often, when it crosses the boundary; 0 for one that does not. -/
  crosses : Nat := 0

def participants : List String :=
  ["  participant App as Application", "  participant Net as .NET", "  participant Memory as Shared memory", "  participant Ferro as FerroUI"]

def sequence (messages : List Message) : List String :=
  block (["sequenceDiagram"] ++ participants ++ messages.map (fun m =>
    s!"  {m.source}->>{m.target}: {plain m.text}" ++ (if m.crosses > 1 then s!" ({m.crosses} times)" else "")))

def crossings (messages : List Message) : Nat := (messages.map (·.crosses)).foldl (· + ·) 0

structure Story where
  title : String
  today : List Message
  planned : List Message

def unheard : Story := ⟨"A Value Nobody Listens To",
  [⟨"App", "Net", "sets a property", 0⟩, ⟨"Net", "Ferro", "writes the value", 1⟩, ⟨"Ferro", "Memory", "stores it, marks the layout", 0⟩,
   ⟨"Ferro", "Net", "the value changed", 1⟩, ⟨"Net", "Net", "makes the arguments, nobody takes them", 0⟩],
  [⟨"App", "Net", "sets a property", 0⟩, ⟨"Net", "Memory", "no watch bit, so the value goes into its slot", 0⟩, ⟨"Net", "Memory", "marks the record in the set of changes", 0⟩,
   ⟨"Ferro", "Memory", "takes the set when the frame begins", 0⟩]⟩
def heard : Story := ⟨"A Value Somebody Listens To",
  [⟨"App", "Net", "sets a property", 0⟩, ⟨"Net", "Ferro", "writes the value", 1⟩, ⟨"Ferro", "Memory", "stores it, marks the layout", 0⟩,
   ⟨"Ferro", "Net", "the value changed, with the old one", 1⟩, ⟨"Net", "App", "calls the handlers", 0⟩],
  [⟨"App", "Net", "sets a property", 0⟩, ⟨"Net", "Memory", "finds the watch bit set", 0⟩, ⟨"Net", "Ferro", "writes the value", 1⟩,
   ⟨"Ferro", "Net", "the value changed, with the old one", 1⟩, ⟨"Net", "App", "calls the handlers", 0⟩]⟩
def bound_ : Story := ⟨"The Source of a Binding Changes",
  [⟨"App", "Net", "a member changed", 0⟩, ⟨"Net", "Ferro", "the step has this value", 1⟩, ⟨"Ferro", "Ferro", "runs the steps after it", 0⟩,
   ⟨"Ferro", "Net", "publishes the result", 1⟩, ⟨"Net", "Ferro", "gives it to the source of the property", 1⟩, ⟨"Ferro", "Net", "the value changed", 1⟩],
  [⟨"App", "Net", "a member changed", 0⟩, ⟨"Net", "Ferro", "the step has this value", 1⟩, ⟨"Ferro", "Ferro", "runs the steps after it", 0⟩,
   ⟨"Ferro", "Memory", "writes the property itself", 0⟩]⟩
def classed : Story := ⟨"A Class Turns Three Values of a Style On",
  [⟨"App", "Net", "adds a class", 0⟩, ⟨"Net", "Ferro", "the class as a text", 1⟩, ⟨"Net", "Net", "matches its styles", 0⟩,
   ⟨"Net", "Ferro", "a source with the value of a setter", 3⟩, ⟨"Ferro", "Net", "the value changed", 3⟩],
  [⟨"App", "Net", "adds a class", 0⟩, ⟨"Net", "Ferro", "the number of the class", 1⟩, ⟨"Ferro", "Ferro", "matches the styles, shares the frame", 0⟩,
   ⟨"Ferro", "Memory", "the values of the frame count", 0⟩]⟩
def stories : List Story := [unheard, heard, bound_, classed]

/-- What is drawn crosses as often as the model of the costs says. -/
theorem stories_cross_as_often_as_they_cost :
    crossings unheard.today = (OperationCosts.today.setValue false).crossings ∧ crossings unheard.planned = (OperationCosts.planned.setValue false).crossings ∧
    crossings heard.today = (OperationCosts.today.setValue true).crossings ∧ crossings heard.planned = (OperationCosts.planned.setValue true).crossings ∧
    crossings bound_.today = OperationCosts.today.updateBinding.crossings ∧ crossings bound_.planned = OperationCosts.planned.updateBinding.crossings ∧
    crossings classed.today = (OperationCosts.today.changeClass 1 3 0).crossings ∧
    crossings classed.planned = (OperationCosts.planned.changeClass 1 3 0).crossings := by decide

/-- The machines of some lives in one diagram. -/
def lives (some_ : List Life) : List String :=
  block (["stateDiagram-v2"] ++ some_.zipIdx.flatMap (fun (l, at_) =>
    let id (i : Nat) := s!"s{at_}_{i}"
    [s!"  state \"{plain l.title}\" as group{at_} \{"] ++
    l.stages.zipIdx.map (fun (stage, i) => s!"    state \"{plain stage.name}\" as {id i}") ++ [s!"    [*] --> {id 0}"] ++
    l.turns.map (fun t => s!"    {id t.before} --> {id t.after}: {plain t.what}") ++ ["  }"]))

/-- Who holds what: the arrows of the diagram of all memory. -/
def holdBoxes : List Box := [
  ⟨"app", "Application", .outside⟩, ⟨"object", ".NET object of an element", .net⟩, ⟨"kept", "Objects that are values", .net⟩,
  ⟨"finalizer", "Finalizer and queue", .net⟩, ⟨"weak", "Weak handle", .shared⟩, ⟨"element", "Element of FerroUI", .rust⟩,
  ⟨"store", "Its values, sources, frames", .rust⟩, ⟨"form", "Form of an object", .shared⟩, ⟨"parent", "Its parent", .rust⟩]
def holdArrows : List Arrow := [
  ⟨"app", "object", "refers to", false⟩, ⟨"object", "kept", "keeps at a place", false⟩, ⟨"object", "finalizer", "owns", false⟩,
  ⟨"finalizer", "element", "counted handle, given back by the UI thread", false⟩, ⟨"parent", "element", "holds", false⟩,
  ⟨"element", "store", "owns", false⟩, ⟨"store", "form", "counts its copies", false⟩, ⟨"form", "kept", "names the place, keeps nothing", true⟩,
  ⟨"element", "weak", "finds its object, keeps nothing", true⟩, ⟨"form", "weak", "names the holder", true⟩, ⟨"weak", "object", "null when it is collected", true⟩]

end FerroLean.Bindings.Avalonia.BoundaryDiagrams
