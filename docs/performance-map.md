# The Map of Performance

Every benchmark of the repository as a workload: what happens how often in each phase, what the weights predict, what was measured, which thread sets the time, and what would change it. Where the model explains less than was measured there is work that nobody has accounted for, and that is where to look next.

**How this page is kept current.** It is written from the workloads in [`formal/FerroLean/Performance`](../formal/FerroLean/Performance) (`WorkloadCatalogPart01.lean`, `WorkloadCatalogPart02.lean`, and `WorkloadCatalogPart03.lean` for the grid). After a measurement or a change of what an operation does, change the workload, run `lake exe export_conformance --avalonia ..` in `formal/`, and commit both; `python3 formal/tools/verify.py` compares them. The costs of the boundary to .NET come from [the map of the boundary](avalonia-boundary-map.md).

Measured on an Apple M3 Pro with a display of 60 Hz: scenes and grids on 19 and 20 December 2026 (a3f7e9165 with the change of #2380 merged; FerroUI.Avalonia with 7f39be180 merged), the busy shares and counts of a frame on 29 November 2026 (e89ccb555), the parts of the wall and the shares of the threads in .NET on 20 December 2026 at 15:06 with the packages of #2380, single operations of .NET at 15:10 (8c9016dead). "The official packages" are those FerroUI.Avalonia replaces. A factor says how many times as fast FerroUI.Avalonia is; below 1 it is slower.

The weights of elements, layout, properties and text come from the gate's suite of the framework, which ran on an Apple M1. It is slower, so the model explains rather too much than too little.

## In Which Order

What a user waits for, by what is lost against the best that is known. A step is worth doing where it shortens the thread that sets the time; elsewhere it is not seen.

| Workload | Now | Best | Lost | Explained | Limited by | What would change it |
| --- | --- | --- | --- | --- | --- | --- |
| [The wall of tiles appears (.NET)](#the-wall-of-tiles-appears-net) | 3300 ms | 1300 ms | 60 % | 90 % | collector | a collector that does not run beside the program while a window is built, islands: one .NET object for a tree (step 3), .NET writes slots, nobody is told what nobody hears (done, but not in the packages that were measured), one engine for styles (done, but not in the packages that were measured), blocks of new elements (step 4) |
| [The wall of tiles appears](#the-wall-of-tiles-appears) | 1300 ms | 600 ms | 53 % | 66 % | measure and arrange | memory of elements in the order of the tree, layout of closed kinds in columns (step 5) |
| [The patchwork: pictures, text and a chat](#the-patchwork-pictures-text-and-a-chat) | 23.0 ms | 16.0 ms | 30 % | 1 % | render thread | runs of glyphs that are kept for the renderer, not replayed, plain boxes as records for the renderer (step 6), the number of bands follows what a frame costs |
| [A page of many rows opens](#a-page-of-many-rows-opens) | 296 ms | 213 ms | 28 % | 90 % | application | a shorter start of the platform, the renderer and the theme, memory of elements in the order of the tree |
| [The patchwork (.NET)](#the-patchwork-net) | 31.0 ms | 23.0 ms | 25 % | no counts yet | render thread | runs of glyphs that are kept for the renderer, not replayed, plain boxes as records for the renderer (step 6), the number of bands follows what a frame costs |
| [A grid of rows and cells is made (.NET)](#a-grid-of-rows-and-cells-is-made-net) | 2822 us | 2243 us | 20 % | 80 % | boundary | one engine for styles (done, but not in the packages that were measured), islands: one .NET object for a tree (step 3), blocks of new elements (step 4) |
| [A window of controls appears](#a-window-of-controls-appears) | 199 ms | 165 ms | 17 % | 27 % | application | a shorter start of the platform, the renderer and the theme |
| [The widths of columns are found (.NET)](#the-widths-of-columns-are-found-net) | 1288 us | 1083 us | 15 % | 100 % | measure and arrange | layout of closed kinds in columns (step 5) |
| [A grid is scrolled by a column (.NET)](#a-grid-is-scrolled-by-a-column-net) | 183 us | 168 us | 8 % | no counts yet | measure and arrange |  |
| [A panel lays out its children](#a-panel-lays-out-its-children) | 89.0 us | 11.0 us | 87 % | no counts yet | measure and arrange | layout of closed kinds in columns (step 5) |
| [A border with five values is made (.NET)](#a-border-with-five-values-is-made-net) | 359.7 ns | 119.0 ns | 66 % | 86 % | collector | islands: one .NET object for a tree (step 3), blocks of new elements (step 4) |
| [An element with a style is attached and taken away (.NET)](#an-element-with-a-style-is-attached-and-taken-away-net) |  |  | 0 % | no counts yet | boundary (supposed) | islands: one .NET object for a tree (step 3) |

## What Is Worth Doing

| Remedy | Shortens what limits | Worth doing now |
| --- | --- | --- |
| .NET writes slots, nobody is told what nobody hears (done, but not in the packages that were measured) | The wall of tiles appears (.NET) | yes |
| sets of changes alone (step 2) |  | no: nothing here names it |
| islands: one .NET object for a tree (step 3) | The wall of tiles appears (.NET), A grid of rows and cells is made (.NET) | yes |
| blocks of new elements (step 4) | The wall of tiles appears (.NET), A grid of rows and cells is made (.NET) | yes |
| layout of closed kinds in columns (step 5) | The wall of tiles appears, The widths of columns are found (.NET) | yes |
| plain boxes as records for the renderer (step 6) | The patchwork: pictures, text and a chat, The patchwork (.NET) | yes |
| one engine for styles (done, but not in the packages that were measured) | The wall of tiles appears (.NET), A grid of rows and cells is made (.NET) | yes |
| one property for a value that is an object |  | no: nothing here names it |
| a collector that does not run beside the program while a window is built | The wall of tiles appears (.NET) | yes |
| measures that are held over more sizes (#802) |  | no: nothing here names it |
| a shorter commit: fewer visuals and objects sent for a frame |  | no: nothing here names it |
| runs of glyphs that are kept for the renderer, not replayed | The patchwork: pictures, text and a chat, The patchwork (.NET) | yes |
| the number of bands follows what a frame costs | The patchwork: pictures, text and a chat, The patchwork (.NET) | yes |
| memory of elements in the order of the tree | The wall of tiles appears, A page of many rows opens | yes |
| a shorter start of the platform, the renderer and the theme | A page of many rows opens, A window of controls appears | yes |

## How Steps Grow

The gate checks that the instructions of a step grow no faster than the size. The time of steps that walk a tree grows faster. That the memory of the larger tree does not fit the caches is a supposition; misses counted at both sizes would decide it.

| Step, at four times the size | Instructions | Time |  |
| --- | --- | --- | --- |
| a tree is started | 3.9 times | 5.3 times | grows faster than its work |
| attached | 4.0 times | 6.4 times | grows faster than its work |
| detached | 4.2 times | 11.4 times | grows faster than its work |
| cleared | 4.0 times | 6.1 times | grows faster than its work |
| half of it removed | 3.9 times | 4.9 times | grows faster than its work |
| a class toggled | 3.4 times | 5.7 times | grows faster than its work |
| a resource changed | 3.9 times | 9.3 times | grows faster than its work |
| rows of effects leave | 4.0 times | 3.9 times |  |
| a list scrolled | 1.0 times | 0.9 times |  |

## The Grid of Rows and Cells

TreeDataGrid, its own benchmarks, compiled once and run on both sets of packages. It costs what is in view: a window of 500 pixels shows 21 rows with 9 cells, 236 elements, whatever the source has. One element that comes into view takes 5.7 us here and 4.0 us with the official packages, and that is most of what is lost; what does not depend on the elements is faster here. The reason is the work FerroUI does for an element that comes and goes, and not the collector, the calls or the values.

| Step of the grid | Elements that come into view | FerroUI.Avalonia | The official packages | Factor |
| --- | --- | --- | --- | --- |
| made, shown and closed, 21 rows with 9 cells | 236 | 2822 us | 2243 us | 0.79x |
| first layout of 21 rows with 6 cells | 173 | 1288 us | 1083 us | 0.84x |
| the same with 42 rows | 341 | 2260 us | 1755 us | 0.77x |
| scrolled by a column: 21 cells go, 21 come | 21 | 183 us | 168 us | 0.91x |
| scrolled by 100 pixels: 4 rows take other items | 44 | 106 us | 100 us | 0.94x |
| scrolled by a row | 11 | 17.0 us | 34.0 us | 2.0x faster |
| scrolled by a pixel |  | 3.0 us | 19.0 us | 6.3x faster |
| laid out without a change |  | 1.5 us | 4.6 us | 2.9x faster |
| a row inserted and removed | 22 | 56.0 us | 49.0 us | 0.87x |
| a row moved there and back |  | 16.0 us | 21.0 us | 1.3x faster |
| detached and attached |  | 488 us | 909 us | 1.8x faster |

| Where a run goes that makes a grid | FerroUI.Avalonia | The official packages | Factor |
| --- | --- | --- | --- |
| collections and handles | 611 us | 734 us | 1.2x faster |
| memory given out by .NET | 108 us | 90.5 us | 0.83x |
| FerroUI | 469 us | 0.0 ns | - |
| memory of FerroUI, copies | 116 us | 22.2 us | 0.19x |
| C# of the packages | 158 us | 235 us | 1.4x faster |
| C# of the grid | 75.0 us | 84.2 us | 1.1x faster |
| C# of the runtime's library | 235 us | 266 us | 1.1x faster |
| calls, casts, not named | 310 us | 155 us | 0.50x |

| What the design takes away | Of a run | From | State |
| --- | --- | --- | --- |
| blocks of new elements (step 4) | 6.4 % | elements made 64 with a call, with their record: 96 for the handle, the call and the defaults, of which about a third stays | done, not measured here |
| one engine for styles (done, but not in the packages that were measured) | 3.3 % | the styles of 21 rows matched in FerroUI, their frame shared | done, not measured here |
| islands: one .NET object for a tree (step 3) | 6.8 % | no finalizer and no release for each element: 40 for finalizers, half of 56 for the releases | supposed |
| .NET writes slots, nobody is told what nobody hears (done, but not in the packages that were measured) | 0.5 % | values written without a call: a cell sets none, a row two | done, not measured here |

## Workloads

### The wall of tiles appears (.NET)

352176 elements. Compared with: first frame, second start, 3300 ms.

| Phase | Predicted |  |
| --- | --- | --- |
| application | 370 ms | ███ |
| boundary | 288 ms | ███ |
| styles | 283 ms | ███ |
| measure and arrange | 457 ms | ████ |
| recording | 295 ms | ███ |
| collector | 1296 ms | ████████████ |
| **not explained** | 308 ms | ███ |

- **Counts and weights:** the platform, the theme and the fonts: 1 at 137 ms; C# of an element: 352176 at 664.0 ns; six calls for an element, with FerroUI's work: 352176 at 818.0 ns; memory given out: 352176 at 1.0 us; collections: 352176 at 920.0 ns; the thread put to sleep while a collection runs beside it: 352176 at 1.7 us; elements attached and styled: 352176 at 806.0 ns; styles and layout until the first callback of a frame: 352176 at 1.2 us; the first recording: 352176 at 840.0 ns.
- **Measured:** first frame, first start: 4400 ms; the official packages, second start: 8700 ms; from the start of Main to the second callback of a frame: 2703 ms; the same without a collector beside the program (System.GC.Concurrent=false): 2032 ms; the same with GCSettings.LatencyMode = Batch until the first frame: 2529 ms.
- **Limited by:** collector, as measured.
- **Best:** the same program in Rust, 1300 ms.
- **Remedies:** a collector that does not run beside the program while a window is built; islands: one .NET object for a tree (step 3); .NET writes slots, nobody is told what nobody hears (done, but not in the packages that were measured); one engine for styles (done, but not in the packages that were measured); blocks of new elements (step 4).
- **Would not be seen here:** runs of glyphs that are kept for the renderer, not replayed; the number of bands follows what a frame costs.
- **What decides:** the same run with the packages of today: an element takes 144 bytes of .NET (22 December 2026) instead of 1,320 and its values no call, so both halves of the collector should shrink. What the setting does to pauses while a program runs, where a whole collection of 490 MB stops the thread, is not measured.
- **Benchmarks:** benchmarks/comparison: wall, tier 20, with FerroUI.Avalonia.

### The patchwork (.NET)

1 frame at tier 20. No counts yet, so nothing is predicted.

- **Measured:** a frame, 32.5 a second: 31.0 ms; the render thread, busy 96 %: 30.0 ms; each of three bands, busy 68 to 79 %: 23.0 ms; the UI thread, busy 33 %: 10.0 ms; of it, C# and collections: 2400 us; CPU of all threads for a frame: 102 ms; the same in Rust: 72.0 ms.
- **Limited by:** render thread, as measured.
- **Best:** the same program in Rust, 43.0 a second, 23.0 ms.
- **Remedies:** runs of glyphs that are kept for the renderer, not replayed; plain boxes as records for the renderer (step 6); the number of bands follows what a frame costs.
- **Would not be seen here:** .NET writes slots, nobody is told what nobody hears (done, but not in the packages that were measured); sets of changes alone (step 2); islands: one .NET object for a tree (step 3); blocks of new elements (step 4); layout of closed kinds in columns (step 5); one engine for styles (done, but not in the packages that were measured); one property for a value that is an object; a collector that does not run beside the program while a window is built; measures that are held over more sizes (#802); a shorter commit: fewer visuals and objects sent for a frame; memory of elements in the order of the tree; a shorter start of the platform, the renderer and the theme.
- **What decides:** what the render thread does in a frame that it does not do for the program in Rust: it sets the time, and nothing on the side of .NET shortens a frame.
- **Benchmarks:** benchmarks/comparison: patchwork, tiers 17 and 20, with FerroUI.Avalonia.

### The patchwork: pictures, text and a chat

1 frame at tier 20. Compared with: the UI thread, busy 26 % of a frame of 23 ms, 6000 us.

| Phase | Predicted |  |
| --- | --- | --- |
| measure and arrange | 63.4 us |  |
| **not explained** | 5936 us | ██████████████████████████████ |

- **Counts and weights:** measures: 582 at 109.0 ns.
- **Measured:** a frame, 43.0 a second: 23.0 ms; each of three bands, busy 81 to 83 %: 19.0 ms; CPU of all threads for a frame: 72.0 ms.
- **Limited by:** render thread, as measured.
- **Best:** a frame of the display, 16.0 ms.
- **Remedies:** runs of glyphs that are kept for the renderer, not replayed; plain boxes as records for the renderer (step 6); the number of bands follows what a frame costs.
- **Would not be seen here:** .NET writes slots, nobody is told what nobody hears (done, but not in the packages that were measured); sets of changes alone (step 2); islands: one .NET object for a tree (step 3); blocks of new elements (step 4); layout of closed kinds in columns (step 5); one engine for styles (done, but not in the packages that were measured); one property for a value that is an object; a collector that does not run beside the program while a window is built; measures that are held over more sizes (#802); a shorter commit: fewer visuals and objects sent for a frame; memory of elements in the order of the tree; a shorter start of the platform, the renderer and the theme.
- **What decides:** runs of glyphs, rounded rectangles and ovals drawn for a frame, to give the 47, 15 and 7 % of a band a weight each.
- **Benchmarks:** benchmarks/comparison: patchwork, tiers 12, 17 and 20; gate: patchwork/17.

### The gauntlet: everything moves, declarative

1 frame at tier 16. Compared with: the UI thread, busy 71 % of a frame, 11.8 ms.

| Phase | Predicted |  |
| --- | --- | --- |
| application | 431 us | █ |
| bindings | 308 us | █ |
| measure and arrange | 1361 us | ███ |
| **not explained** | 9727 us | █████████████████████████ |

- **Counts and weights:** effects of the declarative layer: 2000 at 34.5 ns; changes of properties: 8351 at 28.7 ns; objects made: 602 at 717.5 ns; measures: 2410 at 109.0 ns; arranges: 6496 at 136.0 ns; text layouts made: 435 at 495.0 ns.
- **Measured:** the render thread, busy 48 %: 8000 us; each of two bands, busy 43 to 49 %: 8000 us; CPU of all threads for a frame: 44.0 ms.
- **Limited by:** recording, as measured.
- **Best:** a frame of the display, 16.0 ms.
- **Remedies:** a shorter commit: fewer visuals and objects sent for a frame; measures that are held over more sizes (#802).
- **What decides:** the time of one recorded visual (3,387 a frame) and of one object of the batch to the render thread (7,391 a frame): the commit is 20 % of the thread and has no weight.
- **Benchmarks:** benchmarks/comparison: gauntlet, tier 16; gate: gauntlet/16, frames/cards, frames/moves, frames/rows, declarative::ViewBenchmark.

### The wall of tiles appears

293480 elements. Compared with: first frame, second start, 1300 ms.

| Phase | Predicted |  |
| --- | --- | --- |
| application | 368 ms | █████████ |
| styles | 130 ms | ███ |
| measure and arrange | 369 ms | █████████ |
| **not explained** | 431 ms | ██████████ |

- **Counts and weights:** the window and the theme: 1 at 190 ms; elements made, with their properties: 293480 at 608.0 ns; elements attached and styled: 293480 at 444.0 ns; elements measured and arranged the first time: 293480 at 1.2 us.
- **Measured:** first frame, first start: 1700 ms.
- **Limited by:** measure and arrange, as measured.
- **Best:** the fastest program of the comparison, 600 ms.
- **Remedies:** memory of elements in the order of the tree; layout of closed kinds in columns (step 5).
- **Would not be seen here:** runs of glyphs that are kept for the renderer, not replayed; the number of bands follows what a frame costs.
- **What decides:** the time of the first recording and of the first frame that is drawn, which the terms leave out.
- **Benchmarks:** benchmarks/comparison: wall, tier 20, first frame; gate: frames/wall build_ms, startup/tiles, window/wall; gate: layout::ElementConstructionBenchmark, trees::Lifetime, declarative mount_wall.

### The gauntlet (.NET)

1 frame at tier 16. No counts yet, so nothing is predicted.

- **Measured:** CPU of all threads for a frame: 36.0 ms; first frame, second start: 500 ms; CPU for a frame, the official packages: 187 ms.
- **Limited by:** display and GPU, as measured.
- **Best:** the display sets the rate: 58.3 frames a second with the start, 16.0 ms.
- **Remedies:** none is worth doing for this now.
- **What decides:** nothing for the rate; crossings for a frame, to know what each frame spends.
- **Benchmarks:** benchmarks/comparison: gauntlet, tier 16, with FerroUI.Avalonia.

### The wall of tiles stands still

293480 elements. Compared with: a frame of the render thread, 300 us.

- **Limited by:** render thread, as measured.
- **Best:** the display sets the rate, 16.0 ms.
- **Remedies:** none is worth doing for this now.
- **What decides:** nothing: the display sets the rate.
- **Benchmarks:** benchmarks/comparison: wall, tier 20, once it runs; gate: wall/20, wall/20+pointer, frames/wall, frames/wall+clock, frames/wall+pointer, frames/pile, frames/grow.

### A window of controls appears

24017 elements. Compared with: build, show and first frame of 1,600 controls, 199 ms.

| Phase | Predicted |  |
| --- | --- | --- |
| application | 14.6 ms | ██ |
| styles | 10.6 ms | ██ |
| measure and arrange | 30.2 ms | █████ |
| **not explained** | 143 ms | ██████████████████████ |

- **Counts and weights:** elements made, with their properties: 24017 at 608.0 ns; elements attached and styled: 24017 at 444.0 ns; elements measured and arranged the first time: 24017 at 1.2 us.
- **Measured:** of it, the window is shown: 156 ms; a dashboard of 558 elements on the screen: 213 ms.
- **Limited by:** application, as measured.
- **Best:** an empty window of the platform, 165 ms.
- **Remedies:** a shorter start of the platform, the renderer and the theme.
- **Would not be seen here:** runs of glyphs that are kept for the renderer, not replayed; the number of bands follows what a frame costs.
- **What decides:** what the start of the platform and of the renderer take of the time the window is shown.
- **Benchmarks:** gate: startup/controls, window/text, window/list, window/transforms, window/lines first_frame_ms, themes; scripts/perf/first_start.py; benchmarks/gui-bench: app with 30 rows; benchmarks/comparison: first frame of every first start.

### A page of many rows opens

33228 elements. Compared with: the window shows 3,000 rows, 296 ms.

| Phase | Predicted |  |
| --- | --- | --- |
| application | 210 ms | █████████████████████ |
| styles | 14.7 ms | █ |
| measure and arrange | 41.8 ms | ████ |
| **not explained** | 28.9 ms | ███ |

- **Counts and weights:** the window and the theme: 1 at 190 ms; elements made, with their properties: 33228 at 608.0 ns; elements attached and styled: 33228 at 444.0 ns; elements measured and arranged the first time: 33228 at 1.2 us.
- **Measured:** 1,000 rows: 240 ms; 30 rows: 213 ms.
- **Limited by:** application, as measured.
- **Best:** the same window with 30 rows, 213 ms.
- **Remedies:** a shorter start of the platform, the renderer and the theme; memory of elements in the order of the tree.
- **Would not be seen here:** runs of glyphs that are kept for the renderer, not replayed; the number of bands follows what a frame costs.
- **What decides:** nothing of size: the model explains the reading.
- **Benchmarks:** benchmarks/gui-bench: app with 30, 300, 1,000 and 3,000 rows, open and the steps; gate: layout_subsystem::SizeChange, Visibility.

### A grid of rows and cells is made (.NET)

236 elements in view. Compared with: made, shown and closed, 2822 us.

| Phase | Predicted |  |
| --- | --- | --- |
| application | 439 us | █████ |
| boundary | 302 us | ███ |
| measure and arrange | 1365 us | ███████████████ |
| collector | 158 us | ██ |
| **not explained** | 557 us | ██████ |

- **Counts and weights:** the window, its first layout, the grid without rows: 1 at 287 us; elements that come into view: made, attached, measured, arranged: 236 at 5.7 us; the expressions of 12 columns: 1 at 152 us; the window closes, its elements detach: 1 at 302 us; releases: 1 at 158 us.
- **Measured:** the official packages: 2243 us; in Rust: 634 us.
- **Limited by:** boundary, as measured.
- **Best:** the official packages, 2243 us.
- **Remedies:** one engine for styles (done, but not in the packages that were measured); islands: one .NET object for a tree (step 3); blocks of new elements (step 4).
- **Would not be seen here:** runs of glyphs that are kept for the renderer, not replayed; the number of bands follows what a frame costs.
- **What decides:** FerroUI's own instructions for one element that comes into view and goes (22 % of the samples, in many small functions: set_logical_parent, attached and detached, notifications, resources looked up), and its calls by name. A run of the benchmark with the counting library of FerroUI.Avalonia.Budgets gives the second.
- **Benchmarks:** bindings/avalonia: TreeDataGrid CreateAndLayoutGrid with both kinds of source.

### The widths of columns are found (.NET)

173 elements in view. Compared with: first layout of 21 rows with 6 cells, 1288 us.

| Phase | Predicted |  |
| --- | --- | --- |
| application | 287 us | ███████ |
| measure and arrange | 1000 us | ███████████████████████ |
| **not explained** | 0.0 ns |  |

- **Counts and weights:** the window, its first layout, the grid without rows: 1 at 287 us; elements that come into view: 173 at 5.7 us.
- **Measured:** the official packages: 1083 us; the same with 42 rows: 2260 us; the official packages: 1755 us.
- **Limited by:** measure and arrange, as measured.
- **Best:** the official packages, 1083 us.
- **Remedies:** layout of closed kinds in columns (step 5).
- **Would not be seen here:** runs of glyphs that are kept for the renderer, not replayed; the number of bands follows what a frame costs.
- **What decides:** the same counter as for the grid that is made: it is the same work, and the kind of column (fixed, automatic, star) makes no difference of more than 4 %.
- **Benchmarks:** bindings/avalonia: TreeDataGrid LegacyNaturalWidthProbe, ResolvedWidthConstraint; IncrementalWidthCommits and BatchedWidthCommit with no element at all.

### A grid is scrolled by a column (.NET)

21 cells that go and come. No counts yet, so nothing is predicted.

- **Measured:** 21 cells go, 21 come: 183 us; the official packages: 168 us; 4 rows take other items, 36 cells: 106 us; the official packages: 100 us; a row: 17.0 us; the official packages: 34.0 us.
- **Limited by:** measure and arrange, as measured.
- **Best:** the official packages, 168 us.
- **Remedies:** none is worth doing for this now.
- **Would not be seen here:** runs of glyphs that are kept for the renderer, not replayed; the number of bands follows what a frame costs.
- **What decides:** what hiding, keeping and showing a cell costs in FerroUI: 8.7 us for a cell that goes into the pool and comes back, against 2.9 for one that stays in its row. The grid itself allocates 7.4 of the 7.6 KB for each.
- **Benchmarks:** bindings/avalonia: TreeDataGrid HorizontalColumnScrolls, HorizontalFarColumnScrolls, VerticalJitterScrolls, VerticalRowScrolls, VerticalSmallScrolls.

### A border with five values is made (.NET)

1 border. Compared with: made, 359.7 ns.

| Phase | Predicted |  |
| --- | --- | --- |
| application | 81.0 ns | ███████ |
| boundary | 64.5 ns | █████ |
| collector | 166.8 ns | ██████████████ |
| **not explained** | 47.4 ns | ████ |

- **Counts and weights:** the object of FerroUI: 1 at 81.0 ns; the object of .NET, its handle, its finalizer and its record: 1 at 166.8 ns; values nobody hears: 5 at 12.9 ns.
- **Measured:** before the records, released later: 906.0 ns; the official packages: 920.0 ns; without values: 247.8 ns.
- **Limited by:** collector, as measured.
- **Best:** a birth block and five slots, 119.0 ns.
- **Remedies:** islands: one .NET object for a tree (step 3); blocks of new elements (step 4).
- **Would not be seen here:** runs of glyphs that are kept for the renderer, not replayed; the number of bands follows what a frame costs.
- **What decides:** where the 47 ns are that are neither the element nor its values.
- **Benchmarks:** bindings/avalonia/benchmarks: FerroUI.Avalonia.Budgets micro; bindings/avalonia/benchmarks: all ten cases (call, signal, ring, text, event, frame).

### An element with a style is attached and taken away (.NET)

1 element. No counts yet, so nothing is predicted.

| Phase | Predicted |  |
| --- | --- | --- |
| boundary | 2.1 ns | ██████████████████████████████ |
| **not explained** | 0.0 ns |  |

- **Counts and weights:** the child is added; all are taken away with one call: 1 at 2.1 ns.
- **Measured:** before FerroUI had the styles: 9.3 us.
- **Limited by:** boundary, supposed until it is measured.
- **Remedies:** islands: one .NET object for a tree (step 3).
- **What decides:** the time since FerroUI has the styles and the trees. Counted on 22 December 2026 are 1 call and 120 bytes, the same without a style, with one of two plain values and with one of a brush, instead of 23 calls and 1,824 bytes on 20 December.
- **Benchmarks:** bindings/avalonia/benchmarks: FerroUI.Avalonia.Budgets micro.

### A grid of rows and cells is made

1 grid. No counts yet, so nothing is predicted.

- **Measured:** made and laid out, 12 columns: 634 us.
- **Limited by:** measure and arrange, supposed until it is measured.
- **Remedies:** memory of elements in the order of the tree.
- **What decides:** the elements and cells of the grid that is made.
- **Benchmarks:** gate: TreeDataGrid create_and_layout_grid, detach_reattach, create_and_first_layout, column templates.

### Rows are scrolled, sorted, inserted and moved

1 step. No counts yet, so nothing is predicted.

- **Measured:** a small step: 12.0 us; by a whole column: 112 us; 1,000 rows sorted: 40.0 us; rows inserted and removed: 33.0 us.
- **Limited by:** measure and arrange, supposed until it is measured.
- **Remedies:** none is worth doing for this now.
- **What decides:** nothing now: faster than the official packages in all 71 benchmarks.
- **Benchmarks:** gate: TreeDataGrid, the other benchmarks; locate_viewport and commit_unchanged_widths do not depend on the columns.

### A long list is scrolled

1000000 rows. No counts yet, so nothing is predicted.

- **Measured:** a step with 10,000 rows, without a display: 1560 us; a step with 1,000,000 rows: 1552 us; the render thread for a frame: 2290 us.
- **Limited by:** render thread, as measured.
- **Best:** the display sets the rate, 16.0 ms.
- **Remedies:** runs of glyphs that are kept for the renderer, not replayed.
- **What decides:** nothing: the frame fits, and does not depend on the rows.
- **Benchmarks:** benchmarks/gui-bench: list with 10,000 and 1,000,000 rows; gate: frames/list, frames/reorder, window/list, layout_subsystem::ScrollContent.

### A tree is attached, detached and cleared

28000 elements. Compared with: 4,000 tiles attached, 5021 us.

| Phase | Predicted |  |
| --- | --- | --- |
| styles | 3136 us | ███████████████████ |
| **not explained** | 1885 us | ███████████ |

- **Counts and weights:** elements attached: 28000 at 112.0 ns.
- **Measured:** 1,000 tiles detached: 1021 us; 4,000 tiles detached: 11.6 ms.
- **Limited by:** styles, as measured.
- **Remedies:** memory of elements in the order of the tree.
- **What decides:** misses of the second cache for detach with 1,000 and 4,000 tiles: the instructions grow 4.3 times, the time 11.4 times.
- **Benchmarks:** gate: trees:: (48 lines), styling_subsystem::, property InheritanceParent.

### A panel lays out its children

1000 children. No counts yet, so nothing is predicted.

- **Measured:** a stack panel: 89.0 us; a grid: 109 us; a wrap panel: 95.0 us.
- **Limited by:** measure and arrange, as measured.
- **Best:** a layout in columns, in the order of the tree, 11.0 us.
- **Remedies:** layout of closed kinds in columns (step 5).
- **Would not be seen here:** runs of glyphs that are kept for the renderer, not replayed; the number of bands follows what a frame costs.
- **What decides:** nothing.
- **Benchmarks:** gate: layout_subsystem:: (48 lines), frames/width, frames/deep, frames/items.

### Properties are read and written

1 operation. No counts yet, so nothing is predicted.

- **Measured:** read in its slot: 3.1 ns; written, with another value: 28.7 ns; written by a style and taken back: 178.7 ns.
- **Limited by:** application, as measured.
- **Remedies:** none is worth doing for this now.
- **What decides:** nothing.
- **Benchmarks:** gate: property_subsystem:: (83 lines), declarative::Leaving.

### Text is laid out

2000 labels. No counts yet, so nothing is predicted.

- **Measured:** 2,000 labels changed and laid out: 990 us; the direction of 16,384 letters: 139 us.
- **Limited by:** measure and arrange, as measured.
- **Remedies:** none is worth doing for this now.
- **What decides:** nothing.
- **Benchmarks:** gate: text:: (18 lines), trees::Text, frames/text, frames/paragraph, window/text.

### Shapes and turned elements are drawn

1 frame. No counts yet, so nothing is predicted.

- **Measured:** lines, without a GPU: 13.5 ms; turned elements, without a GPU: 11.1 ms; a colour changes: 1276 us.
- **Limited by:** render thread, as measured.
- **Remedies:** plain boxes as records for the renderer (step 6).
- **What decides:** the same frames on a GPU surface (GATE_SURFACE=metal), where a window draws them.
- **Benchmarks:** gate: frames/lines, frames/transforms, frames/recolor, frames/theme_switch, window/transforms, window/lines, ShapeGeometry.

### Pictures are scrolled

48 pictures. No counts yet, so nothing is predicted.

- **Measured:** a frame, half of them: 490 us; the slowest of a hundred: 34.2 ms.
- **Limited by:** render thread, supposed until it is measured.
- **Remedies:** none is worth doing for this now.
- **What decides:** the results are of Linux; the decoding and the upload of one picture on this machine.
- **Benchmarks:** benchmarks/image-virtualization-bench: all four scenes.

### The C ABI is called

1 call. No counts yet, so nothing is predicted.

- **Measured:** a number read by a handle: 14.0 ns; a number written: 23.5 ns; a call of .NET that does nothing: 2.1 ns.
- **Limited by:** boundary, as measured.
- **Remedies:** .NET writes slots, nobody is told what nobody hears (done, but not in the packages that were measured).
- **What decides:** the suite was not run for the report of 20 December; its frames/ and signals/ groups give the weights of the other ways across.
- **Benchmarks:** gate: capi; src/FerroUI.CApi/benches, src/FerroUI.CApi.Controls/benches, src/FerroUI.CApi.Base/benches.
