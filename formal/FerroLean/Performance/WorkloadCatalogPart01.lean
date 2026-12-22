import FerroLean.Performance.WorkloadModel

/-!
  # FerroLean.Performance.WorkloadCatalogPart01

  The scenes of the comparison and of gui-bench, with the window that shows them: applications of Rust on FerroUI, and
  the same of .NET on FerroUI.Avalonia. Counts are those of `docs/porting/desktop-performance.md` (sections 8.2, 8.5
  and 9.40); weights are the micro-benchmarks of the gate, which ran on an M1; readings are of 19 and 20 December 2026.
-/

namespace FerroLean.Performance.WorkloadCatalogPart01
open FerroLean.Performance.WorkloadModel

def ms (n : Nat) : Nat := n * 10000000
def us (n : Nat) : Nat := n * 10000

/-- `ElementConstructionBenchmark` with 10,000 tiles of seven elements: what one element takes. -/
def makeElement : Nat := 6080
def attachElement : Nat := 4440
def firstLayout : Nat := 12590
/-- `window/text`: a window with little in it, to its second frame. -/
def windowStart : Nat := 1902500000

def treeTerms : List Term := [
  { phase := .application, what := "the window and the theme", fixed := 1, weight := windowStart },
  { phase := .application, what := "elements made, with their properties", each := 1, weight := makeElement },
  { phase := .styles, what := "elements attached and styled", each := 1, weight := attachElement },
  { phase := .layout, what := "elements measured and arranged the first time", each := 1, weight := firstLayout }]

/-- The parts of the first frame in .NET, from marks in the program and samples of its making of 352,176 elements (1.8
    seconds; tier 20, with the packages of #2380, so before .NET wrote values without a call). -/
def netStartTerms : List Term := [
  { phase := .application, what := "the platform, the theme and the fonts", fixed := 1, weight := ms 137 },
  { phase := .application, what := "C# of an element", each := 1, weight := 6640 },
  { phase := .boundary, what := "six calls for an element, with FerroUI's work", each := 1, weight := 8180 },
  { phase := .collector, what := "memory given out", each := 1, weight := 10220 },
  { phase := .collector, what := "collections", each := 1, weight := 9200 },
  { phase := .collector, what := "the thread put to sleep while a collection runs beside it", each := 1, weight := 17380 },
  { phase := .styles, what := "elements attached and styled", each := 1, weight := 8060 },
  { phase := .layout, what := "styles and layout until the first callback of a frame", each := 1, weight := 12980 },
  { phase := .recording, what := "the first recording", each := 1, weight := 8400 }]

def wallStart : Workload := {
  key := "wall-start", name := "The wall of tiles appears", size := 293480, sizeName := "elements", terms := treeTerms
  reading := some ⟨"first frame, second start", ms 1300⟩, others := [⟨"first frame, first start", ms 1700⟩]
  limit := .layout, evidence := .measured, remedies := [.treeOrder, .columns]
  best := some ⟨"the fastest program of the comparison", ms 600⟩
  missing := "the time of the first recording and of the first frame that is drawn, which the terms leave out"
  benches := ["benchmarks/comparison: wall, tier 20, first frame", "gate: frames/wall build_ms, startup/tiles, window/wall",
    "gate: layout::ElementConstructionBenchmark, trees::Lifetime, declarative mount_wall"] }

def wallStartNet : Workload := {
  key := "wall-start-net", name := "The wall of tiles appears", net := true, size := 352176, sizeName := "elements"
  terms := netStartTerms
  reading := some ⟨"first frame, second start", ms 3300⟩
  others := [⟨"first frame, first start", ms 4400⟩, ⟨"the official packages, second start", ms 8700⟩,
    ⟨"from the start of Main to the second callback of a frame", ms 2703⟩, ⟨"the same without a collector beside the program (System.GC.Concurrent=false)", ms 2032⟩,
    ⟨"the same with GCSettings.LatencyMode = Batch until the first frame", ms 2529⟩]
  limit := .collector, evidence := .measured, remedies := [.collectorSize, .islands, .writeSlots, .oneStyleEngine, .birthBlocks]
  best := some ⟨"the same program in Rust", ms 1300⟩
  missing := "the same run with the packages of today: an element takes 144 bytes of .NET (22 December 2026) instead of 1,320 and its values no call, so both halves of the collector should shrink. What the setting does to pauses while a program runs, where a whole collection of 490 MB stops the thread, is not measured"
  benches := ["benchmarks/comparison: wall, tier 20, with FerroUI.Avalonia"] }

def wallStill : Workload := {
  key := "wall-still", name := "The wall of tiles stands still", size := 293480, sizeName := "elements"
  reading := some ⟨"a frame of the render thread", 3000000⟩
  limit := .rendering, evidence := .measured, remedies := []
  best := some ⟨"the display sets the rate", ms 16⟩, missing := "nothing: the display sets the rate"
  benches := ["benchmarks/comparison: wall, tier 20, once it runs", "gate: wall/20, wall/20+pointer, frames/wall, frames/wall+clock, frames/wall+pointer, frames/pile, frames/grow"] }

def gauntlet : Workload := {
  key := "gauntlet", name := "The gauntlet: everything moves, declarative", size := 1, sizeName := "frame at tier 16"
  terms := [
    { phase := .bindings, what := "effects of the declarative layer", each := 2000, weight := 345 },
    { phase := .bindings, what := "changes of properties", each := 8351, weight := 287 },
    { phase := .application, what := "objects made", each := 602, weight := 7175 },
    { phase := .layout, what := "measures", each := 2410, weight := 1090 },
    { phase := .layout, what := "arranges", each := 6496, weight := 1360 },
    { phase := .layout, what := "text layouts made", each := 435, weight := 4950 }]
  reading := some ⟨"the UI thread, busy 71 % of a frame", 118300000⟩
  others := [⟨"the render thread, busy 48 %", ms 8⟩, ⟨"each of two bands, busy 43 to 49 %", ms 8⟩, ⟨"CPU of all threads for a frame", ms 44⟩]
  limit := .recording, evidence := .measured, remedies := [.shorterRecording, .measureHolds]
  best := some ⟨"a frame of the display", ms 16⟩
  missing := "the time of one recorded visual (3,387 a frame) and of one object of the batch to the render thread (7,391 a frame): the commit is 20 % of the thread and has no weight"
  benches := ["benchmarks/comparison: gauntlet, tier 16", "gate: gauntlet/16, frames/cards, frames/moves, frames/rows, declarative::ViewBenchmark"] }

def gauntletNet : Workload := {
  key := "gauntlet-net", name := "The gauntlet", net := true, size := 1, sizeName := "frame at tier 16"
  others := [⟨"CPU of all threads for a frame", ms 36⟩, ⟨"first frame, second start", ms 500⟩, ⟨"CPU for a frame, the official packages", ms 187⟩]
  limit := .gpu, evidence := .measured, remedies := []
  best := some ⟨"the display sets the rate: 58.3 frames a second with the start", ms 16⟩
  missing := "nothing for the rate; crossings for a frame, to know what each frame spends"
  benches := ["benchmarks/comparison: gauntlet, tier 16, with FerroUI.Avalonia"] }

def patchwork : Workload := {
  key := "patchwork", name := "The patchwork: pictures, text and a chat", size := 1, sizeName := "frame at tier 20"
  terms := [
    { phase := .layout, what := "measures", each := 582, weight := 1090 }]
  reading := some ⟨"the UI thread, busy 26 % of a frame of 23 ms", 60000000⟩
  now := some ⟨"a frame, 43.0 a second", ms 23⟩
  others := [⟨"each of three bands, busy 81 to 83 %", ms 19⟩, ⟨"CPU of all threads for a frame", ms 72⟩]
  limit := .rendering, evidence := .measured, remedies := [.glyphReplay, .quads, .bands]
  best := some ⟨"a frame of the display", ms 16⟩
  missing := "runs of glyphs, rounded rectangles and ovals drawn for a frame, to give the 47, 15 and 7 % of a band a weight each"
  benches := ["benchmarks/comparison: patchwork, tiers 12, 17 and 20", "gate: patchwork/17"] }

def patchworkNet : Workload := {
  key := "patchwork-net", name := "The patchwork", net := true, size := 1, sizeName := "frame at tier 20"
  now := some ⟨"a frame, 32.5 a second", ms 31⟩
  others := [⟨"the render thread, busy 96 %", ms 30⟩, ⟨"each of three bands, busy 68 to 79 %", ms 23⟩, ⟨"the UI thread, busy 33 %", ms 10⟩,
    ⟨"of it, C# and collections", us 2400⟩, ⟨"CPU of all threads for a frame", ms 102⟩, ⟨"the same in Rust", ms 72⟩]
  limit := .rendering, evidence := .measured, remedies := [.glyphReplay, .quads, .bands]
  best := some ⟨"the same program in Rust, 43.0 a second", ms 23⟩
  missing := "what the render thread does in a frame that it does not do for the program in Rust: it sets the time, and nothing on the side of .NET shortens a frame"
  benches := ["benchmarks/comparison: patchwork, tiers 17 and 20, with FerroUI.Avalonia"] }

def windowStartLoad : Workload := {
  key := "window-start", name := "A window of controls appears", size := 24017, sizeName := "elements"
  terms := treeTerms.tail
  reading := some ⟨"build, show and first frame of 1,600 controls", ms 199⟩
  others := [⟨"of it, the window is shown", ms 156⟩, ⟨"a dashboard of 558 elements on the screen", ms 213⟩]
  limit := .application, evidence := .measured, remedies := [.start]
  best := some ⟨"an empty window of the platform", ms 165⟩
  missing := "what the start of the platform and of the renderer take of the time the window is shown"
  benches := ["gate: startup/controls, window/text, window/list, window/transforms, window/lines first_frame_ms, themes", "scripts/perf/first_start.py",
    "benchmarks/gui-bench: app with 30 rows", "benchmarks/comparison: first frame of every first start"] }

def dashboard : Workload := {
  key := "dashboard", name := "A page of many rows opens", size := 33228, sizeName := "elements"
  terms := treeTerms
  reading := some ⟨"the window shows 3,000 rows", ms 296⟩, others := [⟨"1,000 rows", ms 240⟩, ⟨"30 rows", ms 213⟩]
  limit := .application, evidence := .measured, remedies := [.start, .treeOrder]
  best := some ⟨"the same window with 30 rows", ms 213⟩, missing := "nothing of size: the model explains the reading"
  benches := ["benchmarks/gui-bench: app with 30, 300, 1,000 and 3,000 rows, open and the steps", "gate: layout_subsystem::SizeChange, Visibility"] }

def scenes : List Workload := [wallStartNet, patchworkNet, patchwork, gauntlet, wallStart, gauntletNet, wallStill, windowStartLoad, dashboard]

set_option maxRecDepth 20000 in
/-- Each names its benchmarks and what would decide what is not explained. -/
theorem scenes_name_what_decides : scenes.all (fun w => !w.benches.isEmpty && w.missing != "") = true := by decide

end FerroLean.Performance.WorkloadCatalogPart01
