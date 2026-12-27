# Hand-over: FerroUI.DotNet and the engine work behind it

The state on 27 December 2026, what is left, and how to go on. All measurements are in
[performance-review.md](../performance-review.md), all optimizations with their reasons in
[desktop-performance.md](desktop-performance.md) (sections 9.101 and later), the design in
[dotnet-architecture.md](../dotnet-architecture.md) and [style-engine.md](../style-engine.md).

How to read it: section 1 is what there is and what was measured, section 2 what is left, in order, with the cause of each open number and the next step, section 3 how to go on, section 4 what was
tried and left out.

This is not merged before every number that is worse than on `main`, with the engine of the original or with the official packages is better or has its place in section 2.2.

## 1. What is there

- The C# of the packages is generated over the C ABI. 7,923 lines are written by hand (43,983 at the start), 19,548 lines in 311 files are linked from
  the official sources (109,854), each file with its reason, and 2,095 lines were written after the official assemblies.
- The trees, the properties, the styles, layout, input and drawing are FerroUI's. .NET has the API, the objects of the application and the memory both share.
- One style engine for Rust and .NET, with laws in Lean 4 and a differential test against the engine of the original.
- `main` is merged (`cff35c3e79`). The proofs, the generators and the coverage gate of the C ABI (0 problems) pass, and so do the Rust tests on macOS and Linux and the 176 own tests of .NET on
  both. 371 cases of those tests, run with the official packages as well, tell the same but for 4, which are in [DEVIATIONS.md](DEVIATIONS.md). On Linux 11 tests of the engine need the oracle that Lean builds, which was not there; they pass on macOS.

| Compared with | Measured | Result |
|---|---|---|
| `main`, framework benchmarks (Apple M3 Pro) | 313 numbers | 202 more than 10% faster, 1.52x on average, none slower beyond its tolerance; 2 need more instructions |
| `main`, the same benchmarks, every line counted (Apple M3 Pro, 27 December, this state) | 744 numbers | 619 need fewer instructions, 471 by more than 10%, 108 the same, 17 more; 1.35x on average. Over 24 starts none of the framework's own code is above |
| `main`, data grid (Apple M3 Pro) | 71 numbers | 44 more than 10% faster, 1.25x on average, none slower; the gate passes |
| `main`, the same, by instructions (Apple M1, 27 December) | 71 numbers | 63 below, 8 level, none above |
| `main`, whole frames (Apple M1, Metal and memory) | 1,123 numbers | 767 better, 326 the same, 15 worse, 15 too scattered to count; every scene draws a frame faster |
| The engine of the original, styles (Apple M3 Pro) | 186 cases | 149 faster, 26 the same, 11 slower, by instructions |
| `main`, hello world in Rust, stripped | 9,795,448 bytes | 9,112,904 bytes, 7.0% less |
| `main`, a frame of 23 scenes (Apple M3 Pro, Metal, 27 December, counted on this state) | instructions of all threads | 1.15x to 23.1x fewer in all, patchwork 7.8x, gauntlet 1.4x; no thread needs more |
| Official packages, operations of .NET (27 December, the library as the packages ship it) | 143 operations | 124 faster, 4 the same, 15 slower; the middle one 1.9x faster, with the work of the collector 130 faster, 12 slower, 2.6x |
| Official packages, data grid of .NET (27 December) | 32 benchmarks | 17 faster, 4 the same, 11 slower |
| Official packages, first window | 323.4 ms | 55.2 ms, 5.86x faster |

## 2. What is left

The order is the recommended one. "Main too" marks a fault that `main` has as well.

### 2.1 Before this can be merged

1. **The slower numbers of section 2.2.** Each is repaired, or it is decided that it stays, with its reason.
2. **The full comparison once more on the final state**, on macOS (M3 Pro and M1), Linux and Windows. The last full run of the frame gate was on 24 December: 15 of its 1,123 numbers were worse than on `main`
   ([the lines and their causes](../performance-review.md#where-this-branch-is-worse-than-main)). Since then the scenes were counted alone, on an M3 Pro. The gates compare with `main` at `23c0c29a3d`; `main` has moved since.
3. **Runs that are missing on this state**: Windows; the scroll copy on Vulkan and OpenGL; the tests of the drawing layer in Skia for surfaces of the window (`direct_fb_composition_tests.rs`,
   `graphite_vulkan_layer_tests.rs`); the parts `window`, `operations` and `capi` of the gate (`capi` restores packages of .NET from the network).
4. **Upstream tests of .NET that fail**: 233 of 6,835 on macOS (27 December), each with its reason in `reasons.json` ([dotnet-report.md](../dotnet-report.md#143-upstream-tests)). Most of them need what is not public. One
   reason begins with "Open": a panel with a focused item out of sight keeps one item more than is in view after its items get another height. On Linux the same tests fail but one, a theme
   variant that children inherit from a window. Two tests of `BindingTests_ElementName` (`Should_Bind_To_Element`, `Should_Bind_To_Later_Added_Element`) also report an error when they end, or do not: it
   depends on which tests ran before them, and the official packages throw the same exception in a program that does the same.
5. **What an application asks of its window's transparency is not given to FerroUI**: `TransparencyLevelHint` and `ActualTransparencyLevel` are kept in .NET alone ([DEVIATIONS.md](DEVIATIONS.md)). FerroUI has both, and
   the C ABI has functions for them. It needs an entry for each in `bridge.json`: what .NET gives as a list of names, and the name that is told.
6. **Two tests of `main` expect less work than they did**: `a_child_that_changes_among_many_does_not_have_the_index_read_the_other_children` (no reading instead of 63) and
   `a_template_binding_that_follows_its_parent_makes_no_rare_state`. Both say how the engine works inside, not what it does.

### 2.2 Performance

1. **.NET operations that are slower than with the official packages** (15 of 143 by the least time, 12 with the work of the collector; all with their numbers in
   [performance-review.md](../performance-review.md#result)). The tree, a row that is used again and data contexts that change went from 0.32x, 0.52x and 0.76x to 1.1x, 1.5x and 2.4x in this state.

   | What | Least time | With the collector | Cause | Next step |
   |---|---:|---:|---|---|
   | Making an element, a control, a button | 0.56x to 0.76x | 1.06x to 1.2x, each alone in its process | Two objects, one here and one in Rust, a handle between them, and an entry with the collector. Of a control about 45% is the end of earlier ones, the rest is waits for memory at the first field | Memory for many elements at once, given back at once |
   | A panel of 1,000 elements, made and dropped | 0.76x | 0.71x to 1.2x | The same, and 170 ns for each child below `ferro_avalonia_tree_change`, spread evenly | As above |
   | The first way down a new page | 0.61x to 0.77x | 0.55x to 2.3x | The .NET object of each part is made when it is first asked for: `ferro_avalonia_take` is 39% of it, `Down.MoveNext` 15%. A page made, shown and gone through is 1.8x faster | A way that visits all can ask for 64 parts in one call, as `ferro_avalonia_make` makes 64 |
   | A stronger value over a bound one, and away | 0.68x | 2.1x | 36% is .NET stopping and starting the binding | One call for the value and its answer |
   | A bitmap made and given back | 0.82x | 2.7x | Two blocks of memory and two calls, spread over 25 functions | One block |
   | Six small reads | about 1 ns | about 1 ns | One branch more | None needed that would be seen |

2. **Numbers of the framework that are worse than on `main`**: none of the framework's own code. Of 744 instruction counts 17 are above in three starts by 0.1 to 3.6%; over 24 starts only the hash table of the standard
   library and the older store stay above, which the benchmarks compare with ours (`…_dict`, `…_old`), by one step of 70 instructions and within the runs of `main`. **A small program of 118 single steps of a property, in no gate, finds 17 reads that need more than on `main`** (27 December): a value
   that a template gives, read by its type, 124 to 143 against 51 to 73 instructions; one that a style gives, 57 to 74 against 51 to 73; one among many effective values, up to 121 against 107. 96 of the 118 need
   less, up to 5.3x. No scene and no line of the gate is above for it. Next step: a profile of the typed read of a template's value. Two numbers no gate has yet: a list written over another one, and over an equal one
   (1,137 and 578 instructions on `main`, 1,301 and 1,024 on 26 December; the repair is in, to be counted), and the memory a thread keeps after its first element (72,656 bytes on `main`, 80,720 before the
   repair that is in).

3. **Frames.** The thread that draws needs more than on `main` for a step of the focus (0.89x to 0.90x in the middle), a box that is checked (0.99x) and a child that becomes the last one of 20 or 100 (0.91x to 0.97x).
   The repair is in this state and was counted in its own branch: 1.25x to 1.55x, 1.25x and 1.14x to 3.6x. Those benchmarks have to be counted once more here. Open without a repair: command buffers for a frame in five lines of the gate, the render thread of the gauntlet with three bands and of
   `paragraph` on the M1, where macOS gives the lighter program the slower cores.
4. **Memory.** A page of 60 different class names keeps 1,301 bytes for each instead of 785. An element that leaves a tree asks for more memory than on `main` for a slider (61 blocks instead of 41): repaired here, to be counted.
   A program of .NET that makes 1,000 bitmaps of 1 MB and lets go of them reached 1,041 MB before the collector ran, with the official packages 59: repaired here, to be measured.
5. **Start.** The first frame needs 6 to 7% more instructions than before (1,062 million for a page of contacts), because 33 compiled pipelines are asked for ahead and 3 to 6 are used. An order that asks for 7 of them
   first is written; it goes in if no later frame gets longer. Until the program begins it is level with the official packages, 0.92x where both are compiled ahead (measured before the last change).
6. **Styles**: 11 of 186 cases were slower than with the engine of the original on 24 December ([style-engine.md](../style-engine.md)). Since then all but two are repaired: a local value over a style (465 against 489
   instructions on an M1) and two cases of leaving that are one and two instructions above. An element gets its styles in 74 to 116 ns (goal 100) and loses them in 91 (goal 50).
7. **Transitions as rows of a table for each clock**: only the reading of the values is done.
8. **Listeners of one property.** All of the controls that followed one property of another object hear that one alone now (`property_changed_for`, `HeardProperties`). The behaviors, the dock and the access helper
   of Android still have about ten that hear every property.
9. **Data grid of .NET**, 32 benchmarks on 27 December: 17 are faster, 11 slower. Slower are cells of a template that change their item (0.47x; 52,400 against 23,300 instructions, without the collector, in which
   about half of the time goes there with the official packages), whole columns (0.78x to 0.84x), jumps up and down (0.79x), rows inserted and removed in a burst (0.82x), and the first display with a source of another kind
   (0.79x). The cells put another child into a decorator: 61% is in `Decorator::child_changed`, 41% in `StyledElement::set_parent_core` and 25% in telling what the child inherits. Next step: a child that comes from the pool of
   the same grid needs no new record of what it inherits when nothing of it changed.
10. **Custom drawings** of an application are not left out by surfaces that are kept automatically, so such a surface can show old pixels (main too).
11. **The file of compiled pipelines on Metal** grows with each start that adds one (main too): add only what was missed, write only after an addition.

### 2.3 Size

| What | Now | Goal |
|---|---:|---:|
| The whole library, macOS arm64, stripped | 33.3 MB | 25 MB |
| A complete trimmed application with .NET | not measured on this state (official packages: 24.5 MB) | 22.5 MB |
| FerroUI in it, against a hello world in Rust | not measured | 1.25x |

What was estimated and not done: a library with the classes of .NET only (4.0 MB less), without the markup compiler of Rust in the standard flavor (768 kB), without the PDF writer (346 kB), and
about 1,900 plain implementations of virtual members turned into `ferro_overrides!` (100 to 300 kB, to be measured first).

### 2.4 Code

1. Handwritten C# from 7,923 to about 4,000 lines. What is left is small: calls through the table of parts, and one helper for tasks that answer FerroUI.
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
- A signal that is used by a value which an effect or an owner releases ended in a panic (`RefCell already borrowed`). Repaired here.
- The border of the focus is at the wrong place where the visual that holds the adorners has no visual of the compositor and is not at the corner of its window.
- An adorner, such as that border, stayed where it was when the element below it went to another parent at the same place, when a clip above that element changed, when only whether the adorner is cut changed, and over an
  element below a hidden one that has a transform, or that is drawn anew and moves in one frame. All five are repaired here (`tree_history_tests.rs` compares 7,200 random histories with trees built anew).
- A bitmap that is asked for its size while a program holds its pixels waited for itself for ever with Skia. Repaired here.
- A circle in a relative panel recursed until the stack was full where a refusal is no panic, which is every language binding. Repaired here.
- A texture that is read back while the window closes can crash in Skia on Metal (once in 20 runs), and so can a program with several hundred windows on Graphite. Both need a patch of Skia. For the second one
  FerroUI does without the call.
- A tree compared each selected item with each other one whenever the selection changed: what one item more costs grew with the square of how many are selected. Repaired here: what changed is noted, and only that
  is compared.
- Transitions and animations stood still in a frame that a program plays by hand (`force_render_timer_tick` of the headless platform), because the clock of the animations heard only the running loop. Repaired here
  (`a_transition_goes_on_with_frames_played_by_hand`).
- Resources that name each other never end. A two way binding to a target that may be none gives no value back.
- The loader of the Vulkan tests has a race. Windows CI never runs the tests of `ferroui-skia-core`: 3 of 670 fail there (`glyph_run_geometry_outlines_the_glyphs`,
  `the_numbers_of_a_list_of_tiles_are_drawn_together`, `should_get_regular_font_after_matching_italic_font`).

### 2.6 Faults of the packages found in this round, and repaired

- .NET code that listened or bound to a part FerroUI made itself, such as a part of a template, heard nothing of a size of the font, a weight or a letter spacing the part inherits.
- When the collector ran while the program was still looking for what an earlier run took, the memory of elements nobody has was given back only after a larger run: 2.4 GB instead of 88 MB in a test that runs the
  collector often. A look that finds most of the new objects gone has the next one come soon now, whoever asked for it.
- A document of an application (`x:Class`) that was read before any other asset was not found.
- The tool that counts the calls of .NET (`tools/counting`) ended in a crash with a library as the packages ship it, which exports only what .NET imports by name.

### 2.7 Random programs that still find something

The usual runs of the random tests pass. With twenty times as many programs some of the histories fail, all of them with handlers that write while a change is told, in the state before this round as well:

- `store_tests.rs`, `an_answer_is_what_a_callback_tells`: 13 of 8,000 programs. One call differs with the seeds 502, 3631, 3882, 4331, 4370 and 6714, the answers with 511, 798, 1329, 3472, 3735, 5626 and 7635.
- `shown_tests.rs`: a note of a change is left over with the seeds 2692, 3626, 6602, 16022 and 16498, and one value differs with 14984. Seen once in `store_tests.rs`: an object was let go before its handler saw it.

To repeat them: `cargo test -p ferroui-avalonia-native --no-default-features --features slim-headless twenty_times_as_many_random_programs -- --ignored`. The tests of `ferroui-base` and of the tree take `FERROUI_TEST_SEEDS=20` and pass with it. None was seen in an
application. Next step: the smallest of the seeds, and the order in which a write inside a handler and the call that tells the outer write are answered.

### 2.8 Decisions that are open

- Whether this is merged with a frame gate that is not green in every line.
- Which flavor of the library is the default, whether it has only the classes of .NET, the markup compiler and the PDF writer.
- Whether the profile for guided optimization and machine code for the start (300 to 400 kB) are part of the packages.
- Whether the shared states of styles are used by programs in pure Rust as well.
- Events of the C ABI (2.4), meshes and filters of images on textures, and the C# side of the property store.

## 3. How to go on

1. **Rules.** No number of a scene, a thread or a count may be worse than on `main`, and each change of the engine is measured against `main` before it is merged. How to measure, and ten ways to be wrong:
   [desktop-performance.md](desktop-performance.md), section 8.7.
2. **After a change of a public function in Rust**: `scripts/generate_api_model.py`, `scripts/capi/generate_api_table.py`, the generators of the bindings, `scripts/generate_dotnet_ids.py`,
   `scripts/generate_dotnet_bridge.py`, `scripts/capi/generate_reference_docs.py`, then `scripts/capi/coverage_gate.py`, which must say 0 problems.
3. **After a change of C#**: `scripts/dotnet_handwritten.py --check`, `scripts/dotnet_pulled.py`, `scripts/check_dotnet_boundary.py --check`. The library and the assemblies must come from the same commit.
4. **Proofs**: a new file in `src` needs a law, its entry in the registry and a contract in `formal/contracts.json`; then the full run, which also makes the manifest two of the checks read.
5. **Tests**: `ferroui-base` with and without the feature `language-binding`, `ferroui-controls` with it. Values that belong to no thread (`values-on-any-thread`) are on wherever the C ABI is.
6. **The sample of the Linux desktop** brings crates for Linux only (`smithay` and what it needs). Without a network, `cargo metadata` needs `--filter-platform`, and on Windows no command of Cargo works offline until
   the index has them.
7. **The comparison with the official packages**: `bindings/dotnet/benchmarks/FerroUI.Avalonia.Budgets/run.sh <library> compare`, with a library of the profile `dist`, as the packages have it: one of
   `fast-release` is 5 to 15% slower in the slower rows. The least time says what the operation costs, the average what a program pays with the collector; the average of what is made moves by a factor of three between runs of
   the whole list, so such an operation is run alone as well (`--only "make a control$"`). A factor above 10x, or a time near zero, means that both sides may not do the same work: look at that before it is written down.
8. **Gates**: `scripts/perf/gate.py` with `--only framework`, `tdg` and `gauntlet,frames`, on a machine that does nothing else. Fat link-time optimization decides what is inlined: a count without it can have the
   opposite sign.

## 4. What was tried and left out

So that nobody does it again without a new reason:

- Lists of rows over the boundary in one call (1.06x to 1.7x), reading values of FerroUI in memory without a call, and half the memory for each element: below the 3x a new way over the boundary has to bring.
- Lists of children kept by .NET between two writes: the way down was made shorter for each child instead.
- Elements that a program dropped untouched, given out again whole. Not built.
- Letting go of dropped elements in larger lumps. It would move the cost out of the least time of making one, and not lower what a program pays.
- Packed tables of a theme (0.90x of today's speed), and a visual that asks for a value only once there is something to follow it: never counted alone, so not in.
- An order of compiled pipelines that asks for 7 first instead of 33: written, not in, because it is not measured whether a later frame gets longer.
- The size of the library below 33.3 MB was set aside for speed: a recording of real use for the compiler makes it about 2.4 MB smaller and a build about 25 minutes longer.
