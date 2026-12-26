# Hand-over: FerroUI.DotNet and the engine work behind it

The state on 24 December 2026, what is left, and how to go on. All measurements are in
[performance-review.md](../performance-review.md), all optimizations with their reasons in
[desktop-performance.md](desktop-performance.md) (sections 9.101 to 9.168), the design in
[dotnet-architecture.md](../dotnet-architecture.md) and [style-engine.md](../style-engine.md).

## 1. What is there

- The C# of the packages is generated over the C ABI. 7,965 lines are written by hand (43,983 at the start), 19,493 lines in 311 files are linked from
  the official sources (109,854), each file with its reason, and 2,094 lines were written after the official assemblies.
- The trees, the properties, the styles, layout, input and drawing are FerroUI's. .NET has the API, the objects of the application and the memory both share.
- One style engine for Rust and .NET, with laws in Lean 4 and a differential test against the engine of the original.
- `main` is merged (`681fbd457e`). The proofs, the generators and the coverage gate of the C ABI (0 problems) pass on the merged state, and so do the Rust tests on
  macOS and Linux and the 133 own tests of .NET on both. On Linux 11 tests of the engine need the oracle that Lean builds, which was not there; they pass on macOS.

| Compared with | Measured | Result |
|---|---|---|
| `main`, framework benchmarks (Apple M3 Pro) | 313 numbers | 202 more than 10% faster, 1.52x on average, none slower beyond its tolerance; 2 need more instructions |
| `main`, data grid (Apple M3 Pro) | 71 numbers | 44 more than 10% faster, 1.25x on average, none slower; the gate passes |
| `main`, whole frames (Apple M1, Metal and memory) | 1,123 numbers | 767 better, 326 the same, 15 worse, 15 too scattered to count; every scene draws a frame faster |
| The engine of the original, styles (Apple M3 Pro) | 186 cases | 149 faster, 26 the same, 11 slower, by instructions |
| `main`, hello world in Rust, stripped | 9,745,760 bytes | 9,276,672 bytes, 4.8% less |
| Official packages, operations of .NET | 118 operations | 87 faster, 2 the same, 29 slower |
| Official packages, first window | 323.4 ms | 55.2 ms, 5.86x faster |

## 2. What is left

The order is the recommended one. "Main too" marks a fault that `main` has as well.

### 2.1 Before this can be merged

1. **The frame gate.** 15 of its 1,123 numbers are worse than on `main`: command buffers of the scrolled copy, spikes measured against a much shorter middle frame,
   memory added once with a lower total, and small threads. The lines and their causes are in [performance-review.md](../performance-review.md#where-this-branch-is-worse-than-main).
   Either they are fixed, or it is decided that they stay.
2. **Runs that are missing on the merged state**: the Rust tests on Windows (they passed on the state before the merge of `main` on 24 December, CI has them for this one), the scroll copy on Vulkan and
   OpenGL (Linux and Windows), the tests of the drawing layer in Skia for surfaces of the window (`direct_fb_composition_tests.rs`, `graphite_vulkan_layer_tests.rs`), and the parts `window`, `operations`
   and `capi` of the gate (`capi` restores packages of .NET from the network). The part `counters` passes. The gates compare with `main` at `23c0c29a3d`; `main` has moved since.
3. **Upstream tests of .NET that fail**: 19 on macOS and 22 on Linux, of 4,871. [dotnet-report.md](../dotnet-report.md#144-failing-upstream-tests-and-their-reasons) has the reasons of an earlier state with
   147 failures; that table has to be written again. Four of the Linux ones come from timers that stay between tests.
4. **CI of Linux** took more than its two hours. The library of FerroUI.DotNet has a job of its own now (`linux-binding`); whether both stay below their limits shows in the first run.

### 2.2 Performance

1. **.NET operations that are slower than with the official packages** (29 of 118): small questions about the tree (1 against 4 ns, or one call where an array in shared memory would do),
   bitmaps and brushes that are made (3 to 4 calls), timers (0.35x to 0.67x), a transition that starts (0.42x), making an element (0.63x).
2. **Styles**: 11 of 186 cases are slower than with the engine of the original, most of them 0.72x to 0.95x ([style-engine.md](../style-engine.md) lists all). An element gets its styles in 74 to 116 ns (goal 100) and loses them in 91
   (goal 50).
3. **Transitions as rows of a table for each clock**: only the reading of the values is done.
4. **Listeners of one property.** `property_changed_for` replaces a listener that hears every property of an object. Not converted yet: `virtualizing_stack_panel.rs`, `hotkey_manager.rs`,
   `ancestor_finder.rs`, `text_box.rs`, `table_view_column_headers_presenter.rs`, `table_view_cells_presenter.rs`, `popup.rs`, `native_control_host.rs`, `adorner_helper.rs`, `title_bar.rs`,
   `state_triggers.rs`.
5. **Data grid of .NET**: the first display (0.84x) and scrolling by whole columns (8 to 11% slower) were measured on 20 December and not since.
6. **Custom drawings** of an application are not left out by surfaces that are kept automatically, so such a surface can show old pixels (main too).
7. **The file of compiled pipelines on Metal** grows with each start that adds one (main too): add only what was missed, write only after an addition.

### 2.3 Size

| What | Now | Goal |
|---|---:|---:|
| The whole library, macOS arm64, stripped | 33.3 MB | 25 MB |
| A complete trimmed application with .NET | not measured on this state (official packages: 24.5 MB) | 22.5 MB |
| FerroUI in it, against a hello world in Rust | not measured | 1.25x |

What was estimated and not done: a library with the classes of .NET only (4.0 MB less), without the markup compiler of Rust in the standard flavor (768 kB), without the PDF writer (346 kB), and
about 1,900 plain implementations of virtual members turned into `ferro_overrides!` (100 to 300 kB, to be measured first).

### 2.4 Code

1. Handwritten C# from 7,965 to about 4,000 lines. What is left is small: calls through the table of parts, and one helper for tasks that answer FerroUI.
2. Events of the C ABI as records in shared memory: designed, not decided. Lists, values in memory and half the memory for an element were measured at 1.06x to 1.7x and left out: the rule is 3x.
3. The order of notifications of the style engine differs from the original in 4 of 3,000 random histories, 16 of 3,000 where looked-up values are shared. The values never differ.
4. `ferro_avalonia_assets_forget` compares names exactly, which may be wrong for names in another case. Not checked.
5. **The ways up a tree answer the thread of the interface only**, and the official packages answer any thread ([DEVIATIONS.md](DEVIATIONS.md)). Designed, not built: a reader on another thread adds
   itself to a number, with a full fence after that, goes up by the addresses in place, answers with .NET objects that are there already, and takes itself off the number. The thread of the interface looks
   at the number only where the memory of an element ends: after the element has left its tree, and with a full fence before the look. It keeps that memory until no reader is left. Setting a parent is such
   a place too where it lets go of the last weak reference to a parent that has ended, since that frees the memory. The price is a fence for each element that ends, to be measured against making an
   element and giving it back. Ways down are more work, because a list that grows moves to other memory. A part without a .NET object stays refused: only the thread of the interface can make one.
   All 20 of the questions that are refused (`run.sh <library> threads`) need more than that, by one of two ways. *Parents and children kept by .NET*: a read costs what it does now, but every element
   that comes, goes or gets another parent is told to .NET, which is a call for each of the two trees, and every part of a template gets a .NET object when it is made, 128 bytes at least. *A lock around
   each change of a tree and each question from another thread*: a read on the thread of the interface costs nothing more, as only that thread writes; a question from another thread costs one lock, and
   so does each change of a parent, also where no other thread ever asks. Parts without a .NET object stay refused with the lock. None of this is measured but the 128 bytes.

### 2.5 Faults found on the way that `main` has too

- The layer of a window is copied in every frame on Metal (repaired here). Visuals of children swap places, and a kept child stands in the way of its siblings.
- Animations of N elements cost N²/2 when they end together. Animations of hidden elements go on.
- Selecting trailing spaces in right-to-left text ends in a panic. The letter behind an inline object is lost.
- A click does not always take a long selection away. The focus is wrong after a flyout closes, and with Tab in one case.
- A panel hears all properties of its list. Graphite does not free the elements of its clip stack.
- The loader of the Vulkan tests has a race. Windows CI never runs the tests of `ferroui-skia-core`: 3 of 670 fail there (`glyph_run_geometry_outlines_the_glyphs`,
  `the_numbers_of_a_list_of_tiles_are_drawn_together`, `should_get_regular_font_after_matching_italic_font`).

### 2.6 Decisions that are open

- Whether this is merged with a frame gate that is not green in every line.
- Which flavor of the library is the default, whether it has only the classes of .NET, the markup compiler and the PDF writer.
- Whether the profile for guided optimization and machine code for the start (300 to 400 kB) are part of the packages.
- Whether the shared states of styles are used by programs in pure Rust as well.
- Events of the C ABI (2.4), meshes and filters of images on textures, and the C# side of the property store.

## 3. How to go on

1. **Rules.** No number of a scene, a thread or a count may be worse than on `main`, and each change of the engine is measured against `main` before it is merged. How to measure, and eight ways to be wrong:
   [desktop-performance.md](desktop-performance.md), section 8.7.
2. **After a change of a public function in Rust**: `scripts/generate_api_model.py`, `scripts/capi/generate_api_table.py`, the generators of the bindings, `scripts/generate_dotnet_ids.py`,
   `scripts/generate_dotnet_bridge.py`, `scripts/capi/generate_reference_docs.py`, then `scripts/capi/coverage_gate.py`, which must say 0 problems.
3. **After a change of C#**: `scripts/dotnet_handwritten.py --check`, `scripts/dotnet_pulled.py`, `scripts/check_dotnet_boundary.py --check`. The library and the assemblies must come from the same commit.
4. **Proofs**: a new file in `src` needs a law, its entry in the registry and a contract in `formal/contracts.json`; then the full run, which also makes the manifest two of the checks read.
5. **Tests**: `ferroui-base` with and without the feature `language-binding`, `ferroui-controls` with it. Values that belong to no thread (`values-on-any-thread`) are on wherever the C ABI is.
6. **The sample of the Linux desktop** brings crates for Linux only (`smithay` and what it needs). Without a network, `cargo metadata` needs `--filter-platform`, and on Windows no command of Cargo works offline until
   the index has them.
7. **Gates**: `scripts/perf/gate.py` with `--only framework`, `tdg` and `gauntlet,frames`, on a machine that does nothing else. Fat link-time optimization decides what is inlined: a count without it can have the
   opposite sign.
