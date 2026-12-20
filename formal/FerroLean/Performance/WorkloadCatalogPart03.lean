import FerroLean.Performance.WorkloadCatalogPart01

/-!
  # FerroLean.Performance.WorkloadCatalogPart03

  The grid of rows and cells (TreeDataGrid) of .NET on FerroUI.Avalonia and on the official packages: one source, its
  own benchmarks, compiled once. What is done is known from its C# code: the rows and cells that come into view are
  made, attached, measured and arranged; nothing is done for the others. Times are of 20 December 2026, 08:11 to 08:43
  (7f39be180 and its changes), so before records, writes without a call, and elements made in blocks.
-/

namespace FerroLean.Performance.WorkloadCatalogPart03
open FerroLean.Performance.WorkloadModel FerroLean.Performance.WorkloadCatalogPart01

/-- A grid in a window, all lengths in pixels. -/
structure Grid where
  rows : Nat
  columns : Nat
  rowHeight : Nat
  firstColumn : Nat
  column : Nat
  height : Nat
  width : Nat
  /-- What is kept beside the view, in hundredths of it, on both sides together. -/
  cache : Nat := 0

/-- The last one begins before the end of the view. -/
def ceil (a b : Nat) : Nat := (a + b - 1) / b

def realizedRows (g : Grid) : Nat := min g.rows (ceil (g.height * (100 + g.cache)) (100 * g.rowHeight))
def realizedColumns (g : Grid) : Nat := min g.columns (1 + ceil (g.width - g.firstColumn) g.column)
/-- A row has its presenter and its cells. The grid itself, its scroll viewer and two presenters are five more. -/
def elements (g : Grid) : Nat := realizedRows g * (2 + realizedColumns g) + 5

/-- `CreateAndLayoutGrid`, and the two that find the widths of columns, without and with rows beside the view. -/
def created : Grid := ⟨1000, 12, 24, 80, 100, 500, 800, 0⟩
def probed : Grid := ⟨1000, 6, 24, 100, 100, 500, 800, 0⟩
def probedWithCache : Grid := { probed with cache := 100 }

theorem grids_have_so_many_elements :
    (realizedRows created, realizedColumns created, elements created) = (21, 9, 236) ∧
    (realizedRows probed, elements probed) = (21, 173) ∧ (realizedRows probedWithCache, elements probedWithCache) = (42, 341) := by decide

/-- A grid costs what is in view: more rows or more columns than that make no element more. Only the source grows with
    them. -/
theorem elements_do_not_grow_with_the_source (g : Grid) (rows columns : Nat) (enoughRows : realizedRows g < g.rows)
    (enoughColumns : realizedColumns g < g.columns) (moreRows : g.rows ≤ rows) (moreColumns : g.columns ≤ columns) :
    elements { g with rows, columns } = elements g := by
  simp only [elements, realizedRows, realizedColumns] at *
  rw [Nat.min_eq_right (Nat.le_of_lt (Nat.lt_of_lt_of_le (by omega) moreRows)), Nat.min_eq_right (Nat.le_of_lt (Nat.lt_of_lt_of_le (by omega) moreColumns))]
  rw [Nat.min_eq_right (by omega), Nat.min_eq_right (by omega)]

/-- A step of the grid: how many elements it brings into view, and its time on both sets of packages. -/
structure GridStep where
  what : String
  /-- 0 for none, or not known. -/
  elements : Nat
  ours : Nat
  official : Nat
  deriving Repr

/-- The widths of columns are found: the mean of the eight variants, with 21 and with 42 rows. -/
def probe : GridStep := ⟨"first layout of 21 rows with 6 cells", elements probed, us 1288, us 1083⟩
def probeMore : GridStep := ⟨"the same with 42 rows", elements probedWithCache, us 2260, us 1755⟩
def create : GridStep := ⟨"made, shown and closed, 21 rows with 9 cells", elements created, us 2822, us 2243⟩

def steps : List GridStep := [create, probe, probeMore,
  ⟨"scrolled by a column: 21 cells go, 21 come", 21, us 183, us 168⟩, ⟨"scrolled by 100 pixels: 4 rows take other items", 44, us 106, us 100⟩,
  ⟨"scrolled by a row", 11, us 17, us 34⟩, ⟨"scrolled by a pixel", 0, us 3, us 19⟩, ⟨"laid out without a change", 0, us 1 + 5900, us 4 + 6600⟩,
  ⟨"a row inserted and removed", 22, us 56, us 49⟩, ⟨"a row moved there and back", 0, us 16, us 21⟩, ⟨"detached and attached", 0, us 488, us 909⟩]

/-- What one element more takes, from the two sizes, and what is left for none. -/
def each (time : GridStep → Nat) : Nat := (time probeMore - time probe) / (probeMore.elements - probe.elements)
def rest (time : GridStep → Nat) : Nat := time probe - probe.elements * each time

/-- An element that comes into view takes 5.8 us here and 4.0 there. What does not depend on them is less here: the loss
    is in the elements alone, and grows with what is in view, up to 45 %. -/
theorem the_loss_is_in_each_element :
    each (·.ours) = 57857 ∧ each (·.official) = 40000 ∧ rest (·.ours) < rest (·.official) ∧
    each (·.ours) * 100 / each (·.official) = 144 := by decide

/-- So of the time to make a grid 0.42 ms of 0.58 that are lost are in the elements; the rest is in what the probe leaves
    out: the source, and the window that closes. -/
theorem most_of_the_loss_of_a_grid_is_in_its_elements :
    create.ours - create.official = us 579 ∧ create.elements * (each (·.ours) - each (·.official)) = 4214252 := by decide

/-- Where the time of making a grid goes, in thousandths of a run: samples of the thread on both sets (1,589 and 2,086 us
    for a run in that loop). -/
structure Share where
  what : String
  ours : Nat
  official : Nat

def loopOurs : Nat := us 2086
def loopOfficial : Nat := us 1589
def shares : List Share := [
  ⟨"collections and handles", 293, 462⟩, ⟨"memory given out by .NET", 52, 57⟩, ⟨"FerroUI", 225, 0⟩, ⟨"memory of FerroUI, copies", 56, 14⟩,
  ⟨"C# of the packages", 76, 148⟩, ⟨"C# of the grid", 36, 53⟩, ⟨"C# of the runtime's library", 113, 168⟩, ⟨"calls, casts, not named", 149, 98⟩]

def Share.lost (s : Share) : Int := (s.ours * loopOurs / 1000 : Int) - (s.official * loopOfficial / 1000 : Int)

/-- FerroUI costs 0.47 ms of a run, and the C# it replaces took 0.12 more. The collector is no reason: it takes less here. -/
theorem the_work_of_ferroui_is_the_loss :
    (shares.map (fun s => s.lost / 10000)) = [-123, 17, 469, 94, -77, -10, -32, 155] := by decide

/-- What the design takes away from one element, in thousandths of a run: parts of the samples that a step removes. -/
structure Saving where
  remedy : Remedy
  what : String
  share : Nat
  evidence : String

def savings : List Saving := [
  ⟨.birthBlocks, "elements made 64 with a call, with their record: 96 for the handle, the call and the defaults, of which about a third stays", 64, "done, not measured here"⟩,
  ⟨.oneStyleEngine, "the styles of 21 rows matched in FerroUI, their frame shared", 33, "done, not measured here"⟩,
  ⟨.islands, "no finalizer and no release for each element: 40 for finalizers, half of 56 for the releases", 68, "supposed"⟩,
  ⟨.writeSlots, "values written without a call: a cell sets none, a row two", 5, "done, not measured here"⟩]

def saved : Nat := (savings.map (·.share)).foldr (· + ·) 0

/-- All of the design brings the grid to within 6 % of the official packages and not past them. The other 155 thousandths of
    what FerroUI does for an element that comes and goes have to become less too. -/
theorem the_design_alone_does_not_pass_the_official_packages :
    saved = 170 ∧ create.ours * (1000 - saved) / 1000 > create.official ∧
    create.ours * (1000 - saved) / 1000 < create.official * 106 / 100 := by decide

def gridCreateNet : Workload := {
  key := "grid-create-net", name := "A grid of rows and cells is made", net := true, size := elements created, sizeName := "elements in view"
  terms := [{ phase := .application, what := "the window, its first layout, the grid without rows", fixed := 1, weight := rest (·.ours) },
    { phase := .layout, what := "elements that come into view: made, attached, measured, arranged", each := 1, weight := each (·.ours) },
    { phase := .application, what := "the expressions of 12 columns", fixed := 1, weight := us 152 },
    { phase := .boundary, what := "the window closes, its elements detach", fixed := 1, weight := us 302 },
    { phase := .collector, what := "releases", fixed := 1, weight := us 158 }]
  reading := some ⟨"made, shown and closed", create.ours⟩, others := [⟨"the official packages", create.official⟩, ⟨"in Rust", us 634⟩]
  limit := .boundary, evidence := .measured, remedies := [.oneStyleEngine, .islands, .birthBlocks]
  best := some ⟨"the official packages", create.official⟩
  missing := "FerroUI's own instructions for one element that comes into view and goes (22 % of the samples, in many small functions: set_logical_parent, attached and detached, notifications, resources looked up), and its calls by name. A run of the benchmark with the counting library of FerroUI.Avalonia.Budgets gives the second"
  benches := ["bindings/avalonia: TreeDataGrid CreateAndLayoutGrid with both kinds of source"] }

def gridColumnsNet : Workload := {
  key := "grid-columns-net", name := "The widths of columns are found", net := true, size := elements probed, sizeName := "elements in view"
  terms := [{ phase := .application, what := "the window, its first layout, the grid without rows", fixed := 1, weight := rest (·.ours) },
    { phase := .layout, what := "elements that come into view", each := 1, weight := each (·.ours) }]
  reading := some ⟨probe.what, probe.ours⟩, others := [⟨"the official packages", probe.official⟩, ⟨probeMore.what, probeMore.ours⟩, ⟨"the official packages", probeMore.official⟩]
  limit := .layout, evidence := .measured, remedies := [.columns]
  best := some ⟨"the official packages", probe.official⟩
  missing := "the same counter as for the grid that is made: it is the same work, and the kind of column (fixed, automatic, star) makes no difference of more than 4 %"
  benches := ["bindings/avalonia: TreeDataGrid LegacyNaturalWidthProbe, ResolvedWidthConstraint; IncrementalWidthCommits and BatchedWidthCommit with no element at all"] }

def gridScrollNet : Workload := {
  key := "grid-scroll-net", name := "A grid is scrolled by a column", net := true, size := 21, sizeName := "cells that go and come"
  now := some ⟨"21 cells go, 21 come", us 183⟩
  others := [⟨"the official packages", us 168⟩, ⟨"4 rows take other items, 36 cells", us 106⟩, ⟨"the official packages", us 100⟩, ⟨"a row", us 17⟩, ⟨"the official packages", us 34⟩]
  limit := .layout, evidence := .measured, remedies := []
  best := some ⟨"the official packages", us 168⟩
  missing := "what hiding, keeping and showing a cell costs in FerroUI: 8.7 us for a cell that goes into the pool and comes back, against 2.9 for one that stays in its row. The grid itself allocates 7.4 of the 7.6 KB for each"
  benches := ["bindings/avalonia: TreeDataGrid HorizontalColumnScrolls, HorizontalFarColumnScrolls, VerticalJitterScrolls, VerticalRowScrolls, VerticalSmallScrolls"] }

def grids : List Workload := [gridCreateNet, gridColumnsNet, gridScrollNet]

end FerroLean.Performance.WorkloadCatalogPart03
