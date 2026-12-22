import FerroLean.Performance.WorkloadRanking

/-!
  # FerroLean.Performance.WorkloadPage

  Writes `docs/performance-map.md` from the workloads.
-/

namespace FerroLean.Performance.WorkloadPage
open FerroLean.Performance.WorkloadModel FerroLean.Performance.WorkloadCatalogPart01 FerroLean.Performance.WorkloadCatalogPart02
open FerroLean.Performance.WorkloadRanking

def phaseText : Phase → String
  | .application => "application" | .boundary => "boundary" | .styles => "styles" | .bindings => "bindings" | .layout => "measure and arrange"
  | .recording => "recording" | .rendering => "render thread" | .gpu => "display and GPU" | .collector => "collector"

def remedyText : Remedy → String
  | .writeSlots => ".NET writes slots, nobody is told what nobody hears (done, but not in the packages that were measured)" | .changeSets => "sets of changes alone (step 2)"
  | .islands => "islands: one .NET object for a tree (step 3)" | .birthBlocks => "blocks of new elements (step 4)"
  | .columns => "layout of closed kinds in columns (step 5)" | .quads => "plain boxes as records for the renderer (step 6)"
  | .oneStyleEngine => "one engine for styles (done, but not in the packages that were measured)" | .oneStore => "one property for a value that is an object"
  | .collectorSize => "a collector that does not run beside the program while a window is built" | .measureHolds => "measures that are held over more sizes (#802)"
  | .shorterRecording => "a shorter commit: fewer visuals and objects sent for a frame" | .glyphReplay => "runs of glyphs that are kept for the renderer, not replayed"
  | .bands => "the number of bands follows what a frame costs" | .treeOrder => "memory of elements in the order of the tree"
  | .start => "a shorter start of the platform, the renderer and the theme"

def listed (texts : List String) : String := String.intercalate ", " texts
def row (cells : List String) : String := "| " ++ String.intercalate " | " cells ++ " |"
def head (cells : List String) : List String := [row cells, row (cells.map (fun _ => "---"))]

/-- A time with three places at most. -/
def timeText (n : Nat) : String :=
  let places (whole part : Nat) (unit : String) := if whole ≥ 100 then s!"{whole} {unit}" else s!"{whole}.{part} {unit}"
  if n ≥ 100000000 then places (n / 10000000) (n / 1000000 % 10) "ms" else if n ≥ 10000 then places (n / 10000) (n / 1000 % 10) "us"
  else s!"{n / 10}.{n % 10} ns"

def bar (part whole : Nat) : String := if whole = 0 then "" else String.ofList (List.replicate (min 30 ((part * 30 + whole / 2) / whole)) '█')

def phases : List Phase := [.application, .boundary, .styles, .bindings, .layout, .recording, .rendering, .gpu, .collector]
def title (w : Workload) : String := w.name ++ (if w.net then " (.NET)" else "")
def anchor (w : Workload) : String :=
  String.ofList ((title w).toLower.toList.filterMap (fun c => if c = ' ' then some '-' else if c.isAlphanum || c = '-' then some c else none))

def nowOf (w : Workload) : Option Reading := w.now.orElse (fun _ => w.reading)
def readingText (r : Option Reading) : String := match r with | some r => timeText r.time | none => ""

def summary : List String :=
  head ["Workload", "Now", "Best", "Lost", "Explained", "Limited by", "What would change it"] ++ (attack ++ partsOfOthers).map (fun w =>
    row [s!"[{title w}](#{anchor w})", readingText (nowOf w), readingText w.best, s!"{lost w} %",
      match explained w with | some n => s!"{n} %" | none => "no counts yet", phaseText w.limit ++ (if w.evidence == .supposed then " (supposed)" else ""),
      listed (w.remedies.map remedyText)])

def bars (w : Workload) : List String :=
  if w.terms.isEmpty then [] else
  let whole := match w.reading with | some r => r.time | none => total w.terms w.size
  let known := total w.terms w.size
  head ["Phase", "Predicted", ""] ++ (phases.filter (fun p => inPhase w p != 0)).map (fun p => row [phaseText p, timeText (inPhase w p), bar (inPhase w p) whole]) ++
  [row ["**not explained**", timeText (whole - known), bar (whole - known) whole], ""]

def section_ (w : Workload) : List String :=
  let doesNothing := allRemedies.filter (fun r => !(helps r w))
  [s!"### {title w}", "", s!"{w.size} {w.sizeName}. " ++ (match w.reading with | some r => s!"Compared with: {r.what}, {timeText r.time}." | none => "No counts yet, so nothing is predicted."), ""] ++
  bars w ++
  (if w.terms.isEmpty then [] else ["- **Counts and weights:** " ++ String.intercalate "; " (w.terms.map (fun t =>
    s!"{t.what}: {t.fixed + t.each * w.size} at {timeText t.weight}")) ++ "."]) ++
  (if w.others.isEmpty && w.now.isNone then [] else ["- **Measured:** " ++ String.intercalate "; " ((w.now.toList ++ w.others).map (fun r => s!"{r.what}: {timeText r.time}")) ++ "."]) ++
  [s!"- **Limited by:** {phaseText w.limit}, {if w.evidence == .measured then "as measured" else "supposed until it is measured"}."] ++
  (match w.best with | some b => [s!"- **Best:** {b.what}, {timeText b.time}."] | none => []) ++
  (if w.remedies.isEmpty then ["- **Remedies:** none is worth doing for this now."] else ["- **Remedies:** " ++ String.intercalate "; " (w.remedies.map remedyText) ++ "."]) ++
  (if lost w == 0 || doesNothing.isEmpty then [] else ["- **Would not be seen here:** " ++ String.intercalate "; " (doesNothing.map remedyText) ++ "."]) ++
  [s!"- **What decides:** {w.missing}.", s!"- **Benchmarks:** {String.intercalate "; " w.benches}.", ""]

def remedyTable : List String :=
  head ["Remedy", "Shortens what limits", "Worth doing now"] ++ allRemedies.map (fun r =>
    let named := attack.filter (fun w => w.remedies.contains r)
    row [remedyText r, listed (named.map title), if notNow.contains r then "no: it touches no thread that limits" else if named.isEmpty then "no: nothing here names it" else "yes"])

def growthTable : List String :=
  head ["Step, at four times the size", "Instructions", "Time", ""] ++ growths.map (fun g =>
    let times (n : Nat) := s!"{n / 100}.{n / 10 % 10} times"
    row [g.what, times g.instructions, times g.time, if g.time > 460 then "grows faster than its work" else ""])

/-- How many times as fast ours is, below 1 where it is slower. -/
def factor (ours official : Nat) : String :=
  let hundredths := official * 100 / ours
  if ours = 0 || official = 0 then "-" else if hundredths ≥ 100 then s!"{hundredths / 100}.{hundredths / 10 % 10}x faster"
  else s!"0.{hundredths / 10}{hundredths % 10}x"

/-- The grid of rows and cells, step by step. -/
def gridTables : List String :=
  head ["Step of the grid", "Elements that come into view", "FerroUI.Avalonia", "The official packages", "Factor"] ++ WorkloadCatalogPart03.steps.map (fun g =>
    row [g.what, if g.elements = 0 then "" else toString g.elements, timeText g.ours, timeText g.official, factor g.ours g.official]) ++
  [""] ++ head ["Where a run goes that makes a grid", "FerroUI.Avalonia", "The official packages", "Factor"] ++ WorkloadCatalogPart03.shares.map (fun s =>
    row [s.what, timeText (s.ours * WorkloadCatalogPart03.loopOurs / 1000), timeText (s.official * WorkloadCatalogPart03.loopOfficial / 1000),
      factor (s.ours * WorkloadCatalogPart03.loopOurs) (s.official * WorkloadCatalogPart03.loopOfficial)]) ++
  [""] ++ head ["What the design takes away", "Of a run", "From", "State"] ++ WorkloadCatalogPart03.savings.map (fun s =>
    row [remedyText s.remedy, s!"{s.share / 10}.{s.share % 10} %", s.what, s.evidence])

def page : String := String.intercalate "\n" ([
  "# The Map of Performance", "",
  "Every benchmark of the repository as a workload: what happens how often in each phase, what the weights predict, what was measured, which thread sets the time, and what would change it. Where the model explains less than was measured there is work that nobody has accounted for, and that is where to look next.", "",
  "**How this page is kept current.** It is written from the workloads in [`formal/FerroLean/Performance`](../formal/FerroLean/Performance) (`WorkloadCatalogPart01.lean`, `WorkloadCatalogPart02.lean`, and `WorkloadCatalogPart03.lean` for the grid). After a measurement or a change of what an operation does, change the workload, run `lake exe export_conformance --avalonia ..` in `formal/`, and commit both; `python3 formal/tools/verify.py` compares them. The costs of the boundary to .NET come from [the map of the boundary](avalonia-boundary-map.md).", "",
  "Measured on an Apple M3 Pro with a display of 60 Hz: scenes and grids on 19 and 20 December 2026 (a3f7e9165 with the change of #2380 merged; FerroUI.Avalonia with 7f39be180 merged), the busy shares and counts of a frame on 29 November 2026 (e89ccb555), the parts of the wall and the shares of the threads in .NET on 20 December 2026 at 15:06 with the packages of #2380, single operations of .NET at 15:10 (8c9016dead). \"The official packages\" are those FerroUI.Avalonia replaces. A factor says how many times as fast FerroUI.Avalonia is; below 1 it is slower.", "",
  "The weights of elements, layout, properties and text come from the gate's suite of the framework, which ran on an Apple M1. It is slower, so the model explains rather too much than too little.", "",
  "## In Which Order", "",
  "What a user waits for, by what is lost against the best that is known. A step is worth doing where it shortens the thread that sets the time; elsewhere it is not seen.", ""] ++ summary ++
  ["", "## What Is Worth Doing", ""] ++ remedyTable ++
  ["", "## How Steps Grow", "", "The gate checks that the instructions of a step grow no faster than the size. The time of steps that walk a tree grows faster. That the memory of the larger tree does not fit the caches is a supposition; misses counted at both sizes would decide it.", ""] ++ growthTable ++
  ["", "## The Grid of Rows and Cells", "",
    s!"TreeDataGrid, its own benchmarks, compiled once and run on both sets of packages. It costs what is in view: a window of {WorkloadCatalogPart03.created.height} pixels shows {WorkloadCatalogPart03.realizedRows WorkloadCatalogPart03.created} rows with {WorkloadCatalogPart03.realizedColumns WorkloadCatalogPart03.created} cells, {WorkloadCatalogPart03.elements WorkloadCatalogPart03.created} elements, whatever the source has. One element that comes into view takes {timeText (WorkloadCatalogPart03.each (·.ours))} here and {timeText (WorkloadCatalogPart03.each (·.official))} with the official packages, and that is most of what is lost; what does not depend on the elements is faster here. The reason is the work FerroUI does for an element that comes and goes, and not the collector, the calls or the values.", ""] ++ gridTables ++
  ["", "## Workloads", ""] ++ all.flatMap section_)

theorem page_names_every_workload : summary.length = attack.length + partsOfOthers.length + 2 ∧ growthTable.length = growths.length + 2 := by
  simp [summary, growthTable, head, List.length_map, List.length_append]

end FerroLean.Performance.WorkloadPage
