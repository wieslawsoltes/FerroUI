import FerroLean.Bindings.Avalonia.BoundaryDiagrams
import FerroLean.Bindings.Avalonia.BoundaryRanking

/-!
  # FerroLean.Bindings.Avalonia.BoundaryPage

  Writes `docs/dotnet-boundary-map.md` from the map, the rules, the lives and the costs, and the list of places that
  `check_boundary_map.py` looks up in the code. `verify.py` compares the page with the one in the repository.
-/

namespace FerroLean.Bindings.Avalonia.BoundaryPage
open BoundaryMap BoundaryPlan BoundaryPlaces BoundaryTexts BoundaryRules BoundaryRanking BoundaryDiagrams
open CostModel OperationCosts LoadsAndWeights Operations
open BoundaryPlaceForms (CodePlace)

def sideText : Side → String | .rust => "FerroUI" | .net => ".NET"
def wayText : Way → String
  | .readInPlace => "read in place" | .writeInPlace => "written in place" | .changeSet => "set of changes"
  | .call => "call" | .leafCall => "call without transition" | .callBack => "call of .NET"
def threadText : Thread → String | .ui => "UI thread" | .any => "any thread" | .render => "render thread"
def aliveText : Alive → String
  | .owner => "its owner in FerroUI" | .countedHandle => "a counted handle of .NET" | .weakHandle => ".NET; FerroUI has a weak handle"
  | .strongHandle => "a strong reference" | .process => "the process" | .call => "the call"
def reasonText : Reason → String
  | .noCall => "no call" | .applicationCode => "code of the application" | .engineWork => "work of the engine"
  | .batch => "many changes at once" | .startUp => "start-up" | .missingState => "the state is elsewhere"
def ruleText : BoundaryRules.Rule → String
  | .oneStore => "one store" | .throughAbi => "through the ABI" | .noStrongHandle => "no strong handle" | .light => "light"
  | .reasonToCross => "a reason to cross" | .oneThread => "one thread" | .proven => "proven"

def listed (texts : List String) : String := String.intercalate ", " texts
def row (cells : List String) : String := "| " ++ String.intercalate " | " cells ++ " |"
def head (cells : List String) : List String := [row cells, row (cells.map (fun _ => "---"))]

def link (text path : String) : String := s!"[{text}](../{path})"
def codeLink (c : CodePlace) : String := link ("`" ++ c.name ++ "`") c.file
/-- The tests of the first files of the project; the others are in `ServiceTests.cs`. -/
def testsFile (test : String) : String := "bindings/avalonia/tests/FerroUI.Avalonia.Tests/" ++
  if ["TestRefusedValues", "TestConverters", "TestManyChildren", "TestNotifications", "TestEventsOfControls", "TestSpans", "TestThreading",
    "TestOneQueue", "TestElementsThatLeft", "TestBuiltPartsLive", "TestLayers"].contains test then "ServiceTests.cs"
  else if test.startsWith "TestStyles" then "StyleTests.cs"
  else if test ∈ ["TestQuietWrites", "TestInheritedValues", "TestWhoGivesAValue", "TestAChildIsOneValue", "TestShownStaysWithoutHolders", "TestWalksWhileTheTreeChanges"] then "StateTests.cs"
  else if test = "TestPeersAndWalks" then "AutomationTests.cs" else "Program.cs"
def lawLink (n : Lean.Name) : String :=
  let parts := n.toString.splitOn "."
  link ("`" ++ parts.getLast! ++ "`") ("formal/" ++ String.intercalate "/" parts.dropLast ++ ".lean")

/-- A number with commas. -/
def grouped (n : Nat) : String :=
  let digits := (toString n).toList
  let first := digits.length % 3
  let rec go : List Char → Nat → List Char
    | [], _ => []
    | c :: rest, 0 => ',' :: c :: go rest 2
    | c :: rest, left + 1 => c :: go rest left
  String.ofList (go digits (if first = 0 then 3 else first))

def tenths (n : Nat) : String := s!"{grouped (n / 10)}.{n % 10} ns"
def spent (n : Nat) : String :=
  if n ≥ 10000000 then grouped (n / 10000000) ++ " ms" else if n ≥ 10000 then grouped (n / 10000) ++ " us" else if n = 0 then "" else tenths n
def timeText : Option Time → String
  | none => "not measured"
  | some t => (if t.atLeast then "at least " else "") ++ spent t.tenths

def breaksOf (b : Boundary) : List String := (rules.filter (fun r => !(keeps b r))).map ruleText

def indexTable : List String :=
  head ["Boundary", "State", "Who has it", "How it crosses", "Why", "Breaks"] ++ today.map (fun b =>
    row [s!"[{title b.area}](#{anchor b.area})", b.state, listed (b.owners.map sideText), listed (b.ways.map wayText), reasonText b.reason, listed (breaksOf b)])

/-- The operations whose cost a boundary decides. -/
def operationsOf : Area → List String
  | .values => ["set_value_unheard", "read_value", "read_value_elsewhere", "frame_of_writes"] | .bindings => ["update_binding"]
  | .styles => ["attach_tree", "change_class"] | .classes => ["change_class"] | .tree => ["attach_tree"] | .items => ["scroll_rows"]
  | .layoutOverrides => ["layout"] | .layoutResults => ["read_bounds"] | .release => ["drop_tree"] | .peers => ["make_elements"]
  | .changes => ["frame_of_writes"] | _ => []

def costLine (key : String) : List String := (operations.filter (fun o => o.key == key)).map (fun o =>
  let say (c : Cost) := s!"{grouped c.crossings} crossings, {grouped c.netBytes} bytes of .NET"
  s!"  - {o.text}: {say (o.cost OperationCosts.today)}; planned {say (o.cost OperationCosts.planned)}")

def section_ (b : Boundary) : List String :=
  let places := placesOf b.area
  let costs := (operationsOf b.area).flatMap costLine
  let plan := changed.filter (fun c => c.area == b.area)
  let owes := debts.filter (fun d => d.1.1 == b.area)
  [s!"### {title b.area}", "", about b.area, "",
   s!"- **Who has it:** {listed (b.owners.map sideText)}. **Who writes it:** {listed (b.writers.map sideText)}. **Thread:** {threadText b.thread}. **Kept alive by:** {aliveText b.alive}.",
   s!"- **Form:** {b.form}."] ++
  plan.map (fun c => s!"- **Planned:** {c.form}; {listed (c.ways.map wayText)}; {listed (c.owners.map sideText)} has it.") ++
  (if costs.isEmpty then [] else ["- **Cost:**"] ++ costs) ++
  [s!"- **Laws:** {if places.laws.isEmpty && places.costs.isEmpty then "none yet" else listed ((places.laws ++ places.costs).map lawLink)}.",
   s!"- **Code:** {listed (places.code.map codeLink)}.",
   s!"- **Tests:** {listed (places.tests.map (fun t => link ("`" ++ t ++ "`") (testsFile t)))}.",
   s!"- **Source contracts:** {listed (places.contracts.map (fun c => "`avalonia." ++ areaKey b.area ++ "." ++ c ++ "`"))} in {link "contracts.json" "formal/contracts.json"}."] ++
  (if owes.isEmpty && stillOpen b.area = "" then [] else
    [s!"- **Open:** {listed (owes.map (fun d => ruleText d.1.2))}{if !owes.isEmpty && stillOpen b.area != "" then ". " else ""}{stillOpen b.area}" ++
      (if stillOpen b.area = "" then "." else "")]) ++ [""]

def costTable : List String :=
  head ["Operation", "", "Calls", "Calls of .NET", "In place", "Bytes copied", "Bytes of .NET, short", "Bytes of .NET, kept", "Finalizers", "Time"] ++
  operations.flatMap (fun o =>
    let cells (c : Cost) := [grouped (c.calls + c.leafCalls), grouped c.callbacks, grouped c.inPlace, grouped c.copied, grouped c.netShort, grouped c.netKept, grouped c.finalizers]
    [row ([o.text, "today"] ++ cells (o.cost OperationCosts.today) ++ [timeText o.timeToday]),
     row (["", "plan"] ++ cells (o.cost OperationCosts.planned) ++ [timeText o.timePlanned])])

def rankingTable : List String :=
  head ["", "What to do", "Saves in the wall", "Saves in a frame of the list", "Less memory of .NET", "Days", "Pays", "Note"] ++ savings.zipIdx.map (fun (s, i) =>
    row [toString (i + 1), s.what, spent s.wall, spent s.scroll, if s.bytes = 0 then "" else grouped (s.bytes / 1000000) ++ " MB",
      if s.days = 0 then "" else toString s.days,
      listed ((debts.filter (fun d => d.2 == s.step)).map (fun d => s!"{title d.1.1}: {ruleText d.1.2}")), s.note])

def lifeRuleText : LifetimeRules.Rule → String
  | .freedOnlyUnheld => "freed while something may name it" | .endsByItself => "does not end by itself in two turns" | .endIsTheEnd => "used after its end"

def lifeTable : List String :=
  head ["Memory", "Held by", "Bytes", "How it ends, and where", "Breaks"] ++ Lifetimes.today.map (fun l =>
    row [l.title, l.holders, l.bytes, String.intercalate "; " ((l.turns.filter (fun t => t.before < t.after)).map (fun t =>
      t.what ++ " (" ++ threadText t.thread ++ (match t.code with | some c => ", " ++ codeLink c | none => "") ++ ")")),
      listed ((LifetimeRules.debts.filter (fun d => d.1 == l.kind)).map (fun d => lifeRuleText d.2))])

private def group (lives : List Lifetimes.Life) (kinds : List Lifetimes.Kind) : List String :=
  BoundaryDiagrams.lives (lives.filter (fun l => kinds.contains l.kind))

def intro : List String := [
  "# FerroUI.DotNet: the Map of the Boundary", "",
  "Every place where the C ABI and .NET meet: who has the state, its form, how it crosses, what it costs, how long it lives, and where the code and the proofs are.", "",
  "**How this page is kept current.** It is written from the model in [`formal/FerroLean/Bindings/Avalonia`](../formal/FerroLean/Bindings/Avalonia), and the gate compares the two. A change of a boundary changes the model, the code and this page in one commit:", "",
  "1. Change the model: the boundary in `BoundaryMap.lean`, its code in `BoundaryPlaces.lean`, its cost in `OperationCosts.lean`, its lifetime in `Lifetimes.lean`.",
  "2. In `formal/`, write what is made from it: `lake exe export_conformance --avalonia ..`",
  "3. Run `python3 formal/tools/verify.py`. It fails when a rule of [the architecture](dotnet-architecture.md#21-mandatory-rules-for-every-change) is broken without being named, when a file, function or test that is linked here is gone, when a line the model relies on has changed, and when this page is not the one the model writes.", "",
  "Contents: [the whole](#the-whole), [who owns what](#who-owns-what), [a frame](#a-frame), [four stories](#four-stories), [index](#index), [boundaries](#boundaries), [lifetimes](#lifetimes), [costs](#costs), [what to do next](#what-to-do-next).", "",
  "In the diagrams **purple** is .NET, **orange** is FerroUI, **green** is memory both use, and **grey** is what neither owns. Dotted arrows are said to be of today or of the plan, or name without keeping alive.", ""]

def page : String := String.intercalate "\n" (intro ++
  ["## The Whole", ""] ++ flow "TB" wholeBoxes wholeArrows ++
  ["## Who Owns What", "", "Today:", ""] ++ owned BoundaryMap.today ++ ["Planned:", ""] ++ owned planned ++
  ["## A Frame", "", "From a write to the pixels.", ""] ++ flow "TB" frameBoxes frameArrows ++
  ["## Four Stories", "", "Each arrow between .NET and FerroUI is a crossing; the model checks that there are as many as the costs say.", ""] ++
  stories.flatMap (fun s => [s!"### {s.title}", "", "Today:", ""] ++ sequence s.today ++ (if s.planned.isEmpty then [] else ["Planned:", ""] ++ sequence s.planned)) ++
  ["## Index", "", "\"Breaks\" names the rules a boundary does not keep yet. A new breach fails the build.", ""] ++ indexTable ++
  ["", "## Boundaries", ""] ++ BoundaryMap.today.flatMap section_ ++
  ["## Lifetimes", "", s!"Nothing may be freed while it is held, and what nobody holds is freed after at most {LifetimeRules.bound} turns of the collector and the dispatcher ({lawLink ``LifetimeRules.counts_return}). What breaks this today is named.", ""] ++
  lifeTable ++ ["", "Who holds whom:", ""] ++ flow "LR" holdBoxes holdArrows ++
  ["### Elements", ""] ++ group Lifetimes.today [.element, .netObject, .weakHandle, .record] ++
  ["### Values", ""] ++ group Lifetimes.today [.place, .source, .styleFrame] ++
  ["### Templates, Bindings and Handlers", ""] ++ group Lifetimes.today [.template, .binding, .subscription] ++
  ["### Text, Pictures and Drawing", ""] ++ group Lifetimes.today [.text, .bitmap, .drawing] ++
  ["### Planned", ""] ++ group Lifetimes.planned [.island, .weakHandle] ++
  ["## Costs", "", s!"Counted by the model; tests read the same numbers from {link "avalonia_budgets.json" "formal/avalonia_budgets.json"}. {link "FerroUI.Avalonia.Budgets" "bindings/avalonia/benchmarks/FerroUI.Avalonia.Budgets/README.md"} counts the crossings and the bytes of a program that runs, and measures most of the times. An element that is added to a panel, and taken away with the others, is {attachedAndTakenAway.calls} call and {attachedAndTakenAway.netShort} bytes there (22 December 2026).", ""] ++ costTable ++
  ["", s!"Weights, measured on an {machine}:", ""] ++ head ["What", "Time", "Measured with", "When, last commit before"] ++
  weights.map (fun w => row [w.what, tenths w.tenths, if w.real then "the library" else "a model of it", w.when_]) ++
  ["", "## What to Do Next", "", s!"The steps that pay the debts, by what they save when {wall.name}: {grouped wall.elements} elements with {wall.values} values, of which {wall.objects} is an object, and {wall.styles} style with {wall.setters} values for each. Beside it: {list.name}. Savings overlap, and are not to be added.", ""] ++ rankingTable ++ [""])

private def quoted (s : String) : String := "\"" ++ s ++ "\""
/-- What the checker looks up: files with what is named in them, tests, and contracts. -/
def places : String :=
  let areas := BoundaryMap.today.map (·.area)
  let code := areas.flatMap (fun a => (placesOf a).code) ++ Lifetimes.today.flatMap (fun l => l.turns.filterMap (·.code))
  "{\"code\": [" ++ listed (code.map (fun c => s!"[{quoted c.file}, {quoted c.name}]")) ++ "],\n \"tests\": [" ++
  listed (areas.flatMap (fun a => (placesOf a).tests.map (fun t => s!"[{quoted (testsFile t)}, {quoted t}]"))) ++ "],\n \"contracts\": [" ++
  listed (areas.flatMap (fun a => (placesOf a).contracts.map (fun c => quoted ("avalonia." ++ areaKey a ++ "." ++ c)))) ++ "]}\n"

theorem page_has_a_row_for_each_boundary :
    indexTable.length = BoundaryMap.today.length + 2 ∧ lifeTable.length = Lifetimes.today.length + 2 := by
  simp [indexTable, lifeTable, head, List.length_map]

end FerroLean.Bindings.Avalonia.BoundaryPage
