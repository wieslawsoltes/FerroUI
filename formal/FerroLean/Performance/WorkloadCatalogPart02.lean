import FerroLean.Performance.WorkloadCatalogPart01

/-!
  # FerroLean.Performance.WorkloadCatalogPart02

  The grids, lists and single operations: the suites of `scripts/perf/gate.py`, the benchmarks of the C ABI, of
  FerroUI.Avalonia and of pictures that are scrolled.
-/

namespace FerroLean.Performance.WorkloadCatalogPart02
open FerroLean.Performance.WorkloadModel FerroLean.Performance.WorkloadCatalogPart01

def borderNet : Workload := {
  key := "border-net", name := "A border with five values is made", net := true, size := 1, sizeName := "border"
  terms := [{ phase := .application, what := "the object of FerroUI", each := 1, weight := 810 },
    { phase := .collector, what := "the object of .NET, its handle, its finalizer and its record", each := 1, weight := 1668 },
    { phase := .boundary, what := "values nobody hears", each := 5, weight := 129 }]
  reading := some ⟨"made", 3597⟩, others := [⟨"before the records, released later", 9060⟩, ⟨"the official packages", 9200⟩, ⟨"without values", 2478⟩]
  limit := .collector, evidence := .measured, remedies := [.islands, .birthBlocks]
  best := some ⟨"a birth block and five slots", 1190⟩
  missing := "where the 47 ns are that are neither the element nor its values"
  benches := ["bindings/avalonia/benchmarks: FerroUI.Avalonia.Budgets micro", "bindings/avalonia/benchmarks: all ten cases (call, signal, ring, text, event, frame)"] }

/-- The first class with styles: an element comes to the tree and leaves it. -/
def styledNet : Workload := {
  key := "styled-net", name := "An element with a style is attached and taken away", net := true, size := 1, sizeName := "element"
  terms := [{ phase := .boundary, what := "the child and the parent it inherits from, in and out", each := 4, weight := 21 },
    { phase := .styles, what := "values a style gives and takes", each := 4, weight := 2490 }]
  now := some ⟨"attached and taken away", 93589⟩, reading := some ⟨"attached and taken away", 93589⟩
  limit := .styles, evidence := .supposed, remedies := [.oneStyleEngine]
  best := some ⟨"the model, with the styles as they are", 10044⟩
  missing := "the names of the 23 calls, which the budgets print, and a profile of the nine tenths the model does not know. The 1,824 bytes it allocates are those of the attachment, twice"
  benches := ["bindings/avalonia/benchmarks: FerroUI.Avalonia.Budgets micro"] }

def gridCreate : Workload := {
  key := "grid-create", name := "A grid of rows and cells is made", size := 1, sizeName := "grid"
  others := [⟨"made and laid out, 12 columns", us 634⟩], limit := .layout, evidence := .supposed, remedies := [.treeOrder]
  missing := "the elements and cells of the grid that is made"
  benches := ["gate: TreeDataGrid create_and_layout_grid, detach_reattach, create_and_first_layout, column templates"] }

def gridCreateNet : Workload := {
  key := "grid-create-net", name := "A grid of rows and cells is made", net := true, size := 1, sizeName := "grid"
  now := some ⟨"made and laid out", us 2820⟩, others := [⟨"the official packages", us 2242⟩, ⟨"in Rust", us 634⟩]
  limit := .boundary, evidence := .supposed, remedies := [.writeSlots, .islands, .oneStyleEngine, .birthBlocks]
  best := some ⟨"the official packages", us 2242⟩
  missing := "for one grid: the elements made, the calls by name, the values of styles, and the bytes .NET allocates. With the weights of the map they say which of the four remedies comes first"
  benches := ["bindings/avalonia: TreeDataGrid create_and_layout_grid with both kinds of source"] }

def gridColumnsNet : Workload := {
  key := "grid-columns-net", name := "The widths of columns are found", net := true, size := 1, sizeName := "pass"
  now := some ⟨"columns of fixed width", us 1290⟩, others := [⟨"the official packages", us 1103⟩, ⟨"in Rust", us 390⟩]
  limit := .layout, evidence := .supposed, remedies := [.measureHolds]
  best := some ⟨"the official packages", us 1103⟩
  missing := "calls of ElementMeasure and of MeasureOverride for a pass, and how many of them have the size of the one before"
  benches := ["bindings/avalonia: TreeDataGrid legacy_natural_width_probe, resolved_width_constraint, width commits"] }

def gridScrollNet : Workload := {
  key := "grid-scroll-net", name := "A grid is scrolled", net := true, size := 1, sizeName := "step"
  now := some ⟨"by a whole column", us 182⟩, others := [⟨"the official packages", us 168⟩, ⟨"a small step", us 2 + 8000⟩, ⟨"a small step, the official packages", us 19⟩]
  limit := .layout, evidence := .supposed, remedies := [.writeSlots, .measureHolds]
  best := some ⟨"by a whole column, the official packages", us 168⟩
  missing := "cells that come into view for a step by a column, with their crossings"
  benches := ["bindings/avalonia: TreeDataGrid scroll benchmarks"] }

def gridWork : Workload := {
  key := "grid-work", name := "Rows are scrolled, sorted, inserted and moved", size := 1, sizeName := "step"
  others := [⟨"a small step", us 12⟩, ⟨"by a whole column", us 112⟩, ⟨"1,000 rows sorted", us 40⟩, ⟨"rows inserted and removed", us 33⟩]
  limit := .layout, evidence := .supposed, remedies := []
  missing := "nothing now: faster than the official packages in all 71 benchmarks"
  benches := ["gate: TreeDataGrid, the other benchmarks; locate_viewport and commit_unchanged_widths do not depend on the columns"] }

def listScroll : Workload := {
  key := "list", name := "A long list is scrolled", size := 1000000, sizeName := "rows"
  now := some ⟨"a step with 10,000 rows, without a display", us 1560⟩
  others := [⟨"a step with 1,000,000 rows", us 1552⟩, ⟨"the render thread for a frame", us 2290⟩]
  limit := .rendering, evidence := .measured, remedies := [.glyphReplay]
  best := some ⟨"the display sets the rate", ms 16⟩, missing := "nothing: the frame fits, and does not depend on the rows"
  benches := ["benchmarks/gui-bench: list with 10,000 and 1,000,000 rows", "gate: frames/list, frames/reorder, window/list, layout_subsystem::ScrollContent"] }

def trees : Workload := {
  key := "trees", name := "A tree is attached, detached and cleared", size := 28000, sizeName := "elements"
  terms := [{ phase := .styles, what := "elements attached", each := 1, weight := 1120 }]
  reading := some ⟨"4,000 tiles attached", us 5021⟩
  others := [⟨"1,000 tiles detached", us 1021⟩, ⟨"4,000 tiles detached", us 11662⟩]
  limit := .styles, evidence := .measured, remedies := [.treeOrder]
  missing := "misses of the second cache for detach with 1,000 and 4,000 tiles: the instructions grow 4.3 times, the time 11.4 times"
  benches := ["gate: trees:: (48 lines), styling_subsystem::, property InheritanceParent"] }

def panels : Workload := {
  key := "panels", name := "A panel lays out its children", size := 1000, sizeName := "children"
  now := some ⟨"a stack panel", us 89⟩, others := [⟨"a grid", us 109⟩, ⟨"a wrap panel", us 95⟩]
  limit := .layout, evidence := .measured, remedies := [.columns]
  best := some ⟨"a layout in columns, in the order of the tree", us 11⟩, missing := "nothing"
  benches := ["gate: layout_subsystem:: (48 lines), frames/width, frames/deep, frames/items"] }

def properties : Workload := {
  key := "properties", name := "Properties are read and written", size := 1, sizeName := "operation"
  others := [⟨"read in its slot", 31⟩, ⟨"written, with another value", 287⟩, ⟨"written by a style and taken back", 1787⟩]
  limit := .application, evidence := .measured, remedies := []
  missing := "nothing", benches := ["gate: property_subsystem:: (83 lines), declarative::Leaving"] }

def text : Workload := {
  key := "text", name := "Text is laid out", size := 2000, sizeName := "labels"
  now := some ⟨"2,000 labels changed and laid out", us 990⟩, others := [⟨"the direction of 16,384 letters", us 139⟩]
  limit := .layout, evidence := .measured, remedies := []
  missing := "nothing", benches := ["gate: text:: (18 lines), trees::Text, frames/text, frames/paragraph, window/text"] }

def drawing : Workload := {
  key := "drawing", name := "Shapes and turned elements are drawn", size := 1, sizeName := "frame"
  others := [⟨"lines, without a GPU", us 13540⟩, ⟨"turned elements, without a GPU", us 11190⟩, ⟨"a colour changes", us 1276⟩]
  limit := .rendering, evidence := .measured, remedies := [.quads]
  missing := "the same frames on a GPU surface (GATE_SURFACE=metal), where a window draws them"
  benches := ["gate: frames/lines, frames/transforms, frames/recolor, frames/theme_switch, window/transforms, window/lines, ShapeGeometry"] }

def pictures : Workload := {
  key := "pictures", name := "Pictures are scrolled", size := 48, sizeName := "pictures"
  others := [⟨"a frame, half of them", us 490⟩, ⟨"the slowest of a hundred", us 34270⟩]
  limit := .rendering, evidence := .supposed, remedies := []
  missing := "the results are of Linux; the decoding and the upload of one picture on this machine"
  benches := ["benchmarks/image-virtualization-bench: all four scenes"] }

def abi : Workload := {
  key := "abi", name := "The C ABI is called", size := 1, sizeName := "call"
  others := [⟨"a number read by a handle", 140⟩, ⟨"a number written", 235⟩, ⟨"a call of .NET that does nothing", 21⟩]
  limit := .boundary, evidence := .measured, remedies := [.writeSlots]
  missing := "the suite was not run for the report of 20 December; its frames/ and signals/ groups give the weights of the other ways across"
  benches := ["gate: capi", "src/FerroUI.CApi/benches, src/FerroUI.CApi.Controls/benches, src/FerroUI.CApi.Base/benches"] }

def rest : List Workload := [borderNet, styledNet, gridCreateNet, gridColumnsNet, gridScrollNet, gridCreate, gridWork, listScroll, trees, panels, properties,
  text, drawing, pictures, abi]

set_option maxRecDepth 20000 in
/-- Each names its benchmarks and what would decide what is not explained. -/
theorem operations_name_what_decides : rest.all (fun w => !w.benches.isEmpty && w.missing != "") = true := by decide

end FerroLean.Performance.WorkloadCatalogPart02
