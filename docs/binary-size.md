# Binary size

Issue #306 reported that the release executable of the ControlCatalog on Windows
(`control-catalog-desktop.exe`, built with `cargo build --release`) was 193 MB, bigger than the
gallery of the upstream C# framework, and asked whether Direct3D 12 was the reason for the memory
use. This document records what an executable of FerroUI is made of, what was changed to make it
smaller, the measurements before and after each change, the settings an application should ship
with, and the answer on memory and the graphics backends.

Everything here is measured unless a sentence says otherwise. Sizes are in MB of 1,000,000 bytes.

## 1. Summary

- **Ship with the `dist` profile**: `cargo build --profile dist`. The release profile of the
  workspace is set up for build time (thin LTO in sixteen code generation units,
  `docs/porting/desktop-performance.md`, section 7) and keeps the symbol table; `dist` is fat LTO in
  one unit with the symbols stripped. On macOS that alone makes the catalog of the baseline
  140.1 MB instead of 220.2 MB; with the changes below it is 118.3 MB. On Windows (x86-64, where
  the symbols are in the PDB anyway) the catalog goes from 200.8 MB (release, baseline) to
  149.5 MB (`dist`, this change) (section 3).
- **The catalog compiled and linked three themes.** It starts in the WinUI theme of the port, but
  the Simple and Fluent themes of the original were compiled into it as well (7.9 MB of code in
  the release build on macOS, 26.2 MB of the executable with their unwind tables and symbols).
  They are now behind the Cargo feature `classic-themes`, off by default (section 4.1).
- **The compiled markup of a theme was mostly repeated statement sequences.** The compiler of
  markup now writes the sequences that recur at thousands of sites as calls of shared helpers of
  its runtime library, with the same calls in the same order. The code of the compiled WinUI theme
  went from 12.4 to 6.4 MB (section 4.2).
- **What dominates now** is the framework itself: the object model and the property system
  instantiated per value type (`ferroui_base`, 31 % of the code and data of the catalog and 42 % of
  the gallery), the embedded pictures of the catalog (24 MB, the same pictures the upstream catalog embeds), the unwind tables
  that unwinding needs, and Skia (section 5).
- **A hello world in the WinUI theme** (`samples/HelloWorld`, `dist`) is 71.5 MB on Windows and
  51.1 MB on macOS, against 150.4 and 118.1 MB for the catalog; the style of the API (XAML,
  builders, `rsx!`, hooks) changes it by less than 0.6 MB (section 3.6).
- **Direct3D 12 is not used.** On Windows Skia draws with OpenGL ES through ANGLE, which runs on
  Direct3D 11 (as upstream does), with software rendering as the fallback; ANGLE is linked into the
  executable instead of being shipped as a DLL beside it, and is about 4 % of it (section 7).
- **A C program** linked statically against the C ABI is 36.7 MB with the full library and
  20.4 MB with the library built by use, which links only the classes it registers (macOS,
  release, the C hello world; section 3.7).

No functionality was removed, no executable packer is used, and the panic strategy is unchanged.

## 2. Method

- **macOS**: Apple M3 Pro (11 cores, 18 GB), macOS 26.6, rustc 1.90.0, Xcode 26.4.1. The machine was
  shared with other builds; sizes do not depend on that, start-up times do.
- **Windows**: GitHub's `windows-latest` runner (x86-64, the instruction set of the reporter's
  executable), stable Rust and MSVC of the image, through the workflow `Performance`
  (`.github/workflows/perf.yml`, input `windows`). The owner's Windows virtual machine was not used:
  it is ARM64, and the host was short of memory while other builds ran.
- **What was built**: `control-catalog-desktop` and `winui-theme-gallery` together, in one cargo
  invocation (`-p control-catalog-desktop -p winui-theme-gallery --bin ..`), so that the features of
  their common dependencies are the same in every measurement. Building one of them alone resolves
  other features for the framework crates and gives other numbers.
- **The baseline** is `main` at `58770fcb`. Each change was measured on top of the previous one;
  the first change was also built in a second checkout, whose gallery differs from the baseline by
  16 kB (paths in panic messages), so the two checkouts compare.
- **Attribution**: a script over the symbol table of the unstripped macOS executable (`nm -n -m`:
  the size of a symbol is the distance to the next one in its section; a Rust symbol is attributed
  to the crate named first in its demangled path, `<A as B>::f` to the crate of `A`; C and C++
  symbols are grouped as such; private constants that are not in the symbol table, which hold the
  embedded files, are "anonymous data"). The generic families group the instances of a generic
  function by its path with the type arguments erased. `size -m` gives the sections. Windows
  executables were measured by their file size and section table (the symbols of a Windows
  executable are in its PDB, not in the file).
- **Memory and start-up**: the catalog launched with `FERROUI_SMOKE_EXIT_MS=6000` under
  `/usr/bin/time -l`, three launches per build alternating between builds, home page shown;
  "resident" is the maximum resident set size, "footprint" the peak memory footprint, which on
  macOS includes the memory of the GPU driver.

- **Finding what roots code**: why the linker keeps a function or a static. A fat-LTO build that
  also emits IR (`cargo rustc --release -p hello-world --bin hello-world -- -C lto=fat
  --emit=llvm-ir,link`) gives the whole program as one module,
  `<target>/release/deps/hello_world-<hash>.ll`. `scripts/irpaths.py <module.ll> <regex>...` builds
  the graph from every function and global to the globals it names, searches it breadth-first
  from `main` and the constructor lists, and prints one shortest chain to each symbol that
  matches, for example `'NavigationView\$u20\$as.*StaticType.*TYPE'` for the `TypeInfo` of a
  control. Apple's linker ignores `-why_live`, and the chains often run through anonymous tables
  that a linker reports only by address.
  `scripts/ircut.py <module.ll> <binary> ...` answers the next question on the same graph, before
  anything is changed: what the executable loses when a reference goes. With patterns it gives the
  bytes reachable only through the symbols that match (a family of classes, say); `--classes`
  lists every class by what its `TYPE` alone keeps; `--referrers` lists where a family is entered
  from outside; `--edges <from> <to>` gives the effect of removing the references between two
  sets of symbols and nothing else, which is what one change in the source does. A class that
  several things name keeps little by itself, and the sum over its family is what counts: cut the
  family first, then find its referrers, then try the edges (section 4.20).

Every number below comes from this procedure; the commands are in section 9.

## 3. Measurements, before and after

### 3.1 macOS, release profile (what `cargo build --release` gives)

| Build | Catalog | stripped | Gallery | stripped |
|---|---:|---:|---:|---:|
| Baseline (`58770fcb`) | 220.20 | 172.45 | 101.60 | 75.64 |
| The Simple theme out of the catalog (the Fluent theme still linked through the TreeDataGrid demo) | 209.12 | 163.80 | | |
| The Fluent theme out as well (the demo's application behind its feature `app`) | 194.03 | 151.47 | 101.58 | 75.62 |
| Shared helpers in compiled markup, first round | 186.83 | 144.35 | 94.84 | 68.93 |
| `rt::bind_template_binding` | 186.32 | 143.79 | 94.42 | 68.50 |
| **Change** | **-33.88 (-15.4 %)** | **-28.66 (-16.6 %)** | **-7.18 (-7.1 %)** | **-7.14 (-9.4 %)** |

"Stripped" is the file after `strip`, which is what `strip = "symbols"` of a profile gives.

### 3.2 macOS, `dist` profile (what to ship)

| Build | Catalog | Gallery |
|---|---:|---:|
| Baseline, `dist` as it was (fat LTO, one unit, symbols kept) | 168.11 | 76.46 |
| Baseline, the same stripped | 140.07 | 60.36 |
| This change, `dist` (fat LTO, one unit, `strip = "symbols"`) | 118.25 | 54.04 |
| **Change from the baseline release build** (what the report measured) | **-101.95 (-46.3 %)** | **-47.56 (-46.8 %)** |
| **Change from the baseline `dist`, stripped** (the effect of the code changes alone) | **-21.82 (-15.6 %)** | **-6.32 (-10.5 %)** |

### 3.3 Windows (x86-64), release and `dist`

Measured on GitHub's `windows-latest` runner (x86-64, the instruction set of the report) by the
workflow `Performance` with its input `windows` (run 39945714924): each tree and profile built
in a job of its own. The file is what is shipped: a Windows executable holds no symbols (they are
in the PDB beside it), so `strip` changes nothing here.

| Build | Catalog | Gallery |
|---|---:|---:|
| Baseline, release | 200.81 | 92.05 |
| Baseline, `dist` | 184.40 | 85.29 |
| This change, release | 162.14 | 80.14 |
| This change, `dist` | 149.52 | 74.04 |
| **Change, release** | **-38.67 (-19.3 %)** | **-11.91 (-12.9 %)** |
| **Change, from the baseline release build to this change with `dist`** | **-51.29 (-25.5 %)** | **-18.01 (-19.6 %)** |

The reporter's 193 MB was a release build of an earlier commit. The sections of the catalog with
`dist` after the change: code (`.text`) 94.32 MB, read-only data (`.rdata`: the embedded pictures
and fonts, the unwind data `.xdata`, the constant data of Skia and ANGLE) 49.04 MB, function table
(`.pdata`) 4.96 MB, relocations 0.52 MB, data 0.68 MB. The executables are larger than the stripped
macOS ones: ANGLE (6.6 MB, below) is linked into them, x86-64 code is larger than ARM64 code, and
the function table and unwind data of the x86-64 ABI (`.pdata`, `.xdata`) are larger than the
compact unwind tables of macOS.

**By library** (the release executable of the catalog after the change, linked once more with a
map of the linker, `/MAP`; run 39952613814; 155.8 MB attributed to symbols, the largest objects):

| Library or object | MB | Share |
|---|---:|---:|
| The objects of `control_catalog` (its compiled pages and code; the largest object, 27.4 MB, holds its 24 MB of embedded pictures) | 60.8 | 39 % |
| The first object of `ferroui_themes_winui` (the compiled theme) | 10.7 | 7 % |
| Six objects of `ferroui_controls` and `ferroui_base` among the largest (the rest of the framework is in objects below 1.7 MB each) | 12.7 | 8 % |
| ANGLE: `libGLESv2` (OpenGL ES on Direct3D 11) and `libmozangle` (EGL and the shader translator) | 6.6 | 4 % |
| Skia | 5.1 | 3 % |

With thin LTO the Rust code stays in the objects of its crate, sixteen per crate, so the framework
is spread over many objects smaller than the ones listed; the workflow now groups them by crate.
What the table shows for the question of the report: the graphics stack of Windows (ANGLE with
its Direct3D 11 renderer) is about 4 % of the executable and Skia 3 %; the rest is the framework,
the compiled markup and the pictures of the catalog.

### 3.4 Code of the themes (release, macOS, from the symbol table)

| Crate | Baseline | After |
|---|---:|---:|
| `ferroui_themes_winui` (compiled markup and the code of the theme) | 12.44 | 6.36 |
| `ferroui_themes_fluent` (in the catalog) | 5.42 | not linked |
| `ferroui_themes_simple` (in the catalog) | 2.48 | not linked |
| `control_catalog` (its compiled pages and its code) | 11.13 | 10.85 |

The generated Rust of the WinUI theme went from 17.2 to 12.2 MB, of the Fluent theme from 7.3 to
5.5 MB and of the Simple theme from 3.7 to 3.2 MB.

### 3.5 Start-up and the macOS runner of CI

The workflow `Performance` (`.github/workflows/perf.yml`, run 39936080676) built the baseline and
this change on a GitHub `macos-15` runner (Apple M1, 3 processors) with the release profile, each
application by itself, and launched the two builds alternately, seven warm launches each, load
average 6 to 10:

| Application | Size before (stripped) | after | Start-up before, median (range) | after |
|---|---:|---:|---:|---:|
| control-catalog-desktop | 171.45 | 142.85 | 1012 ms (830 to 1152) | 1061 ms (829 to 1198) |
| themed_window (Simple) | 73.89 | 70.59 | 162 ms (122 to 289) | 170 ms (129 to 339) |
| hello_window | 52.17 | 52.17 | 139 ms (127 to 173) | 162 ms (143 to 197) |

The start-up times are the same within the spread of the launches (hello_window, which no change
touches, moved as much as the others). The helpers of compiled markup are calls where the
statements were calls too; the theme is populated as fast as before.

### 3.6 Hello, World!: the floor of an application, against the catalog

The samples `samples/HelloWorld` (one window with "Hello, World!" in the WinUI 3 theme, in XAML)
and its versions in each style of the declarative API (`samples/HelloWorld.Builders`, `.Macros`,
`.Hooks`, `.ComponentHost`; docs/declarative-ui.md) depend only on what they use, so they show
what an application in the WinUI theme costs before it adds anything of its own. `hello_window`
(`ferroui-desktop`'s example: a window without a theme and without markup) is the floor of the
framework itself. Each is built by itself, as an application is.

Windows x86-64 (run 40002097460 of the workflow `Performance`):

| Application | Release | `dist` |
|---|---:|---:|
| `hello_window` (no theme, no markup) | 34.58 | 32.62 |
| `hello-world` (XAML, WinUI theme) | 77.14 | 71.50 |
| `hello-world-builders` | 77.54 | 71.79 |
| `hello-world-macros` | 77.54 | 71.79 |
| `hello-world-hooks` | 77.54 | 71.79 |
| `hello-world-component-host` (XAML with a component) | 77.69 | 71.94 |
| `winui-theme-gallery` | 80.14 | 74.04 |
| `control-catalog-desktop` | 163.08 | 150.40 |

macOS (GitHub's `macos-15` runner, Apple M1; runs 40034843569 and 40040788406; as written and
stripped; `dist` strips the symbols itself):

| Application | Release | stripped | `dist` |
|---|---:|---:|---:|
| `hello_window` (no theme, no markup) | 88.03 | 52.15 | 41.26 |
| `hello-world` (XAML, WinUI theme) | 105.71 | 64.87 | 51.09 |
| `hello-world-builders` | 106.11 | 65.22 | 51.29 |
| `hello-world-macros` | 106.11 | 65.22 | 51.29 |
| `hello-world-hooks` | 106.11 | 65.22 | 51.29 |
| `hello-world-component-host` (XAML with a component) | 106.40 | 65.37 | 51.42 |
| `winui-theme-gallery` | 110.29 | 67.87 | 53.28 |
| `control-catalog-desktop` | 215.50 | 143.67 | 118.06 |

By crate (macOS, release, `scripts/symsize.py`; code and named data, MB):

| Crate | `hello_window` | `hello-world` | `hello-world-builders` | Catalog |
|---|---:|---:|---:|---:|
| `ferroui_base` | 23.39 | 26.94 | 27.02 | 45.56 |
| C, C++ and Objective-C (Skia, HarfBuzz, the native backend) | 7.26 | 8.13 | 8.15 | 11.66 |
| `ferroui_themes_winui` | | 5.93 | 5.93 | 5.93 |
| `ferroui_controls` | 4.02 | 4.15 | 4.16 | 4.91 |
| `core`, `alloc`, `std`, `hashbrown` | 7.71 | 8.52 | 8.62 | 14.81 |
| Embedded files and other private constants | 2.81 | 3.16 | 3.15 | 29.83 |
| `ferroui_markup_xaml` | 0.32 | 0.43 | 0.42 | 1.45 |
| `ferroui_view` | | | 0.08 | |
| `control_catalog`, the TreeDataGrid with its demo, the colour picker | | | | 15.78 |

What the numbers say:

- **The style of the API costs almost nothing.** The four declarative versions are within 0.6 MB
  of the XAML one on both systems; `ferroui-view` itself is 0.08 MB of code on macOS.
- **The theme is most of an application on Windows, less on macOS.** On Windows the WinUI theme
  takes a window from 32.6 to 71.5 MB (`dist`): the theme has a control theme for every control,
  so every control is linked with it, and its compiled markup (15.6 MB of the Windows catalog).
  On macOS the theme-less window is larger already: it links the controls through the native
  backend (4.0 MB of `ferroui_controls` in `hello_window`, as much as in `hello-world`), so the
  theme adds 9.8 MB (`dist`, 41.3 to 51.1 MB), most of it its compiled markup (5.9 MB of code). The upstream framework
  is built the same way: a theme is a resource dictionary of every control.
- **What the catalog adds over a hello world** (`dist`, Windows: 150.4 against 71.5 MB, 78.9 MB):
  its 219 compiled pages and their code, its 24 MB of embedded pictures, the TreeDataGrid with its
  demo, the colour picker, the dialogs, and the VNC and headless hosts of its desktop entry point.
  The per-crate attribution of the catalog (Windows, release, the linker map of run 40002097460):
  `control_catalog` 62.9 MB (with the pictures), `ferroui_controls` 22.1, `ferroui_base` 18.4,
  `ferroui_themes_winui` 15.6, `treedatagrid_demo` 7.4, the colour picker 5.2, Skia 5.1, the
  TreeDataGrid 5.0, ANGLE 6.6 (`libGLESv2` 4.6, `libmozangle` 2.0), the runtime library of
  markup 2.0, the dialogs 1.9, the Windows backend 1.4, HarfBuzz 0.8.

### 3.7 The C ABI: the C samples

A program in another language links `ferroui-capi` (docs/c-abi.md). Its size depends on the mode
of the library and on the link: the full library (the default features) has the tables of types,
so every class and the whole Fluent theme are reachable from it; the library built by use
(`--no-default-features --features desktop`, docs/c-abi.md, section 16) links the classes the
program registers with their entries and the theme units they need. Linked statically with dead
stripping, a program keeps what it reaches; a dynamic library keeps every export.

The workflow `Performance` measures `samples/CApi/hello_world.c` and `gauge.c` when it is
dispatched with `capi` (and a `baseline` to compare with):
`scripts/capi/size_report.py` builds the library of the tree with `cargo rustc --lib` (all its
crate types, as `cargo build` writes them) in each mode, links each sample statically
(`libferroui_capi.a`, the native libraries of `--print native-static-libs`, `-Wl,-dead_strip`, a
link map) and dynamically, and records the sizes as written and stripped, `size -m` of the static
program, the stripped dynamic library, and the static program by crate from the link map
(`scripts/capi/size_by_crate.py`). A tree without the by-use mode is measured in the full mode.

macOS arm64, release, stripped, MB (`size_report.py` on the branch of #978; a library built as a
static library alone, as in docs/c-abi.md section 16.3, gives programs within 1.5 % of these):

| Program | Static, full | Static, by use | `__TEXT`, full / by use | Dynamic program + library, full / by use |
| --- | ---: | ---: | ---: | ---: |
| `hello_world.c` | 36.69 | 20.35 | 31.39 / 17.65 | 36.04 / 31.75 |
| `gauge.c` | 36.71 | 20.37 | 31.41 / 17.66 | 36.04 / 31.75 |
| a Rust hello world on main (the range #976 targets) | 16.7 to 20.4 | | | |

`hello_world.c` linked statically, by crate (MB of symbols), full against by use: `ferroui_base`
14.70 / 8.11, `ferroui_controls` 5.87 / 1.58, native (Skia, HarfBuzz, codecs) 4.65 / 4.65, `core`
3.74 / 1.79, `ferroui_themes_fluent` 2.01 / 0.38, `ferroui_markup_xaml` 0.54 / 0.27; total 34.44 /
19.05.

- **By use halves a static program**: the tables of types keep every class (with its metadata and
  its markup support), and the whole theme keeps every control theme; without them the program
  keeps the four classes of the hello world, the window, and the units of the theme they root.
- **A dynamic library does not shrink with the program**: it exports every entry and every call,
  so it keeps every class; the by-use library is smaller only by the tables (36.00 to 31.72 MB
  stripped). An application that ships a dynamic library ships one built for it, with the exports
  of its selection (#977).
- **The static flags of each toolchain** (`-dead_strip`, `--gc-sections`, `/OPT:REF /OPT:ICF`,
  SwiftPM, cgo) are in docs/c-abi-languages.md, section 7.

## 4. The changes

### 4.1 The themes of the catalog

The catalog of the port starts in its WinUI theme, which styles every control
(`docs/porting/winui-theme.md`), and also declared the two themes of the original in `App.xaml`.
Every declared theme was compiled into the catalog. As the owner asked, the catalog is now built
with the WinUI theme alone:

- `ClassicThemes.xaml`, a resource dictionary class of the catalog, holds what `App.xaml` of the
  original declares for its two themes (the themes, the Simple styles of the colour picker, the
  generic styles of the TreeDataGrid). The build compiles it, and the application merges it into
  its resources, only with the feature `classic-themes` of `control-catalog`, which
  `control-catalog-desktop` forwards: `cargo run -p control-catalog-desktop --features
  classic-themes`.
- The settings page lists `App.AvailableThemes`, the themes the catalog is built with.
  `FERROUI_CATALOG_THEME=fluent` (or `simple`) needs the feature and says so without it.
- The TreeDataGrid demo, whose views the catalog shows on its TreeDataGrid page, had its own
  application in its library: `App.xaml` with the Fluent theme, which linked the theme into the
  catalog after the catalog's own declaration was gone (the second row of 3.1). The application,
  the main window and the entry point of the demo are now behind its default feature `app`; the
  catalog depends on the demo without default features.
- The two documents are still the output of `scripts/convert_catalog_xaml.py` (its `ADDITIONS`
  and the new `REMOVALS`), so `scripts/sync-control-catalog.sh --check` holds them to upstream.
  `samples/ControlCatalog/GAPS.md` and `docs/porting/DEVIATIONS.md` record the change.

Note that `cargo build --workspace` builds the TreeDataGrid demo with its default features, and
cargo then links the Fluent theme into the catalog through it; build the catalog by its package.

### 4.2 Compiled markup: shared helpers

The compiler of markup (`docs/porting/xaml.md`, section 9) writes Rust in the shape of upstream's
compiled IL: a statement per member call, with the error of each fallible call carried to the
caller. A theme is mostly resources and control themes, so the same few sequences recur thousands
of times, and each site carries the code of its calls, of the strings it creates and of the clean-up
of its locals on an error. The WinUI theme had 5,850 functions of deferred content, 3,435 of which
were one `{StaticResource}`, and 5,639 additions of deferred resources.

The emitter already wrote setters of styles as calls of shared helpers
(`docs/porting/xaml.md`, 9.3.7). It now does so for six more sequences; each helper is
non-generic and `#[inline(never)]` and makes the calls the statements made, through the same typed
functions, in the same order:

| Helper | Replaces | Sites in the WinUI theme |
|---|---|---:|
| `rt::string_object(text)` | `rt::to_object(String::from(text))` | 2,969 left after the fusions below (15,653 before) |
| `rt::static_resource_content` | the body of deferred content that is `{StaticResource key}` alone | 3,435 |
| `rt::add_deferred_resource` | `rt::defer(..)` and `ResourceDictionary::__markup_AddDeferred_1(..)` with a text key | 5,554 |
| `rt::bind_dynamic_resource` | `{DynamicResource key}` created, provided and bound to a property | 869 |
| `rt::add_dynamic_resource_setter_with_parent` | a setter whose value is `{DynamicResource key}` | 1,675 |
| `rt::bind_template_binding` | `{TemplateBinding source}` created, provided and bound to a property | 1,400 |

Where the emitter does not recognise the exact shape, it writes the statements as before. The
checked-in `compiled_xaml.rs` of the three themes and the emitter output of the markup tests were
regenerated; the tests that compare every compiled document with the same document loaded by the
run-time loader (the trees and the calls of handlers) pass unchanged, in the themes, the catalog,
the TreeDataGrid demo, the colour picker, the TreeDataGrid, the dialogs and the gallery.

### 4.3 The `dist` profile strips the symbols

`[profile.dist]` gains `strip = "symbols"`. The symbol table is 17 % (fat LTO) to 27 % (thin LTO)
of a macOS executable (sections 3 and 5.1) and nothing of the program reads it except the symbolisation of a panic backtrace,
which then shows addresses. On Windows the setting changes nothing: the executable never holds the
symbols, the linker writes them into the PDB beside it. Build with the release profile for a
backtrace with names. The release profile is unchanged.

### 4.4 Property core

The property system was compiled once per value type of a registered property: in the hello
world, `ferroui_base` is 28.85 MB of 71 MB, and about twenty functions of the store exist 438 times
each (#565). The typed facade (`StyledProperty<T>`, `DirectProperty<T>`, the typed reads and
writes) and the typed storage are unchanged; what does not depend on the value type moved into
shared code, and what only some properties need is linked only for them. The mechanisms are
those of the unmerged #496 that need no binary markup, re-applied to the current sources:

- **Shared state over typed frames.** The priorities, value entries and flags of an effective
  value (`EffectiveValueState`), the subscription phase and validation state of a binding entry
  (`BindingEntryState`) and of the local binding observers (`LocalBindingState`) are non-generic,
  with their transitions; the typed parts keep the values, the caches and the typed observers.
  Inherited-change traversal, unset notification and untyped value conversion are compiled once.
- **Demand-rooted algorithms.** The two-value recoercion, the coercion of the default value and
  at the end of a reevaluation, and the uncoerced-value fields are reached through one dispatch
  pointer stored with a registered coercer (`Coercion<T>`, borrowed request variants); the
  inherited-change notification through a callback stored on the property by an inheriting
  registration. A value type whose properties never coerce or inherit does not retain them.
- **Installation by overload.** Typed, binding-value and boxed sources choose their observer
  where they are bound; boxed sources are installed by one non-generic `add_boxed_binding`. In
  #565 a boxed source still delivered through the typed `BindingEntry<T>` cache and a typed
  observer (a fully shared observer measured 7 to 21 % slower boxed style delivery in #496 and was
  not taken then); #576 erased that path (section 4.10).
- **Cold construction.** Property identity, registration per owner type, direct property
  construction, class vtable initialisation, metadata host lookup and the nullable operations of
  the value type registry (one typed operation per nullable type) are shared non-generic paths.
- **Metadata invokers.** Generated invokers share argument counting, receiver preparation (shared
  handles are borrowed) and the slow tail of argument conversion.

Behaviour is unchanged: precedence, notification and cleanup order, coercion and validation, and
panic safety, which the regressions ported with the mechanisms check against the original
algorithms under injected panics and reentrant reads and writes. One corner case changes: when
the metadata of a type is unregistered, a derived type that had cached it now resolves its
metadata again instead of keeping the stale entry.

### 4.5 Handle conversions derived, not registered (#566, part 1)

Every class registered two conversions of the root handle with the value type registry, to
`Ref<T>` and to `Option<Ref<T>>`: two closures and their vtables and drop glue per class, in
every application whether it converts handles or not. The registry already has the object entry
of each class (its `from_object` function), so it derives both conversions when they are looked
up (`Conversion::find` in `data/core/value_type.rs`). Behaviour is unchanged: the conversion is
found and refused exactly as before.

| `samples/HelloWorld`, `dist`, macOS ARM64 | main | after | Change |
|---|---:|---:|---:|
| Executable | 51.26 MB | 50.71 MB | -0.55 MB (-1.1 %) |

The rest of #566 makes the tables of types that every crate registers at start-up (6.5 MB of hello
world, measured by building it without them) registered only by what looks types up by name
(section 4.6).

### 4.6 Trimming the tables of types (#566)

Every crate's `register_types()` registers its table of classes, its markup assembly and its markup
types at start-up. The tables reference every class with its constructor, properties and markup
accessors, so the linker kept all of them. By default the tables are now trimmed: an application
that loads only compiled markup does not look types up by name, and does not register them.

A crate of the framework registers its tables with the trimmable forms `TypeInfo::register_table`,
`MarkupType::register_table` and `MarkupAssembly::register_table`. Without the `ferroui-base`
feature `type-tables` these are inlined no-ops, and link-time optimisation drops what only the
tables reach. A type is still registered when it is used:
- a class when it is initialised, with its markup metadata (`TypeInfo::markup`);
- the metadata of the value type of a property (`T` or `Option<T>` with metadata) when the property
  is registered (`MarkupType::register_used`), so enumeration members convert to text and text
  parses to value types;
- the metadata of the value types of the properties of a registered type
  (`MarkupProperty::value_markup`), which a binding through a view-model property finds by handle;
- the classes named by the reflection-binding paths of a compiled document (`$parent[TextBox]`,
  `(DataValidationErrors.HasErrors)`), which the compiler resolves into typed references in the
  namespace table of the document.

The plain functions `TypeInfo::register_all`, `MarkupType::register`, `MarkupType::register_all`
and `MarkupAssembly::register` always register, whatever the features say. An application
registers its own types (its view models, its assembly) with them from its `register_types()`, so
its reflection bindings find its own properties with no change.

What looks types up by name enables the feature `type-tables`, which keeps the tables. These are:
- the run-time XAML loader, the designer and `ferroui-designer-support`;
- diagnostics, DevTools, hot reload and Inspect;
- the declarative View API, which parses selector strings;
- the behaviors' member lookup.

Feature unification gives the tables to every application that links one of them. An application
that looks types up by name itself enables the feature:

```toml
ferroui-base = { workspace = true, features = ["type-tables"] }
```

Since #1489 (section 4.34) `type-tables` is bounded reflection and registers no table of the
framework; the tables are kept by `full-reflection`, which `full-themes` implies, so the run-time
loader and the tools above keep them. An application that looks up by name types of the framework
it neither registers nor uses enables `full-reflection` instead.

| `samples/HelloWorld`, `dist`, macOS ARM64 | Size | Start-up (median of 9) |
|---|---:|---:|
| with the tables (before #566) | 50.78 MB | 214 ms |
| trimmed, opt-in (#582) | 44.36 MB | 215 ms |
| trimmed, with what trimmed builds need (#583, the default) | 45.28 MB (**-5.50 MB, -10.8 %**) | |

The default was flipped after a run of 24 compiled desktop samples without the tables: with the
fixes of #583, each logs exactly what it logs with the tables (`FERROUI_SMOKE_EXIT_MS`, binding
diagnostics compared sample for sample).

### 4.7 Unwinding (#567)

Every function that owns a value with a destructor has a landing pad and unwind records, so a panic
can run the destructors on its way up. In hello world's `dist` build these are 6.63 MB of unwind
sections (`__eh_frame` 3.67 MB, `__gcc_except_tab` 2.23 MB, `__unwind_info` 0.73 MB) and about
3.1 MB of landing-pad code in `__text`.

Panics used as exceptions are not what keeps them. `ferroui-base` has 30 sites of
`catch_unwind`, `resume_unwind` and `panic_any` outside tests, and every one is a boundary:
the dispatcher loop and its jobs, the render loop, the isolation of user handlers, or the rethrow
of a caught panic after cleanup (the try/finally of the original). The classification is in
[porting/panics-as-exceptions.md](porting/panics-as-exceptions.md). Turning panics into `Result`
removes few of these records. The cost comes from unwinding itself.

The shipped profile `dist` builds without unwinding (`panic = "abort"`, since #567; before, this
was the opt-in profile `dist-abort`):

| `samples/HelloWorld`, macOS ARM64, tables of types trimmed | with unwinding | `dist` (abort) |
|---|---:|---:|
| executable | 45.28 MB | 35.71 MB (**-9.57 MB, -21 %**) |
| `__text` | 34.48 MB | 31.35 MB |
| unwind sections | 6.63 MB | 0.26 MB |

The desktop control catalog (`samples/ControlCatalog.Desktop`, macOS ARM64, with its images and
fonts) is 98.9 MB built this way.

What changes without unwinding: a panic ends the process at once, after the panic hook has run,
without running destructors.
- No production path carries an expected error as a panic: the markup error scope, the page
  transitions, OpenGL loading, making a GL context current, UI Automation refusals and the Vello
  inputs the third-party sweep refuses return errors (the classification of every site is in
  [porting/panics-as-exceptions.md](porting/panics-as-exceptions.md)).
- What a catch of a panic still isolates is a bug: the dispatcher no longer isolates a panicking
  job or event handler, and the render loop no longer survives a panicking frame. With unwinding
  the panic is caught, the frame is cleaned up and the panic is raised again on the dispatcher, the
  way the original rethrows an exception of a handler.
- The development tools that isolate the code of the application they inspect (the Designer, the
  previewer of `DesignerSupport`, hot reload, DevTools) need unwinding for that. They are built
  with `dev`, `fast-release`, `release-unwind` or `dist-unwind`. The errors of the edited
  document no longer travel as panics there: a reload step, the previewer's load and show and
  the Designer's stage layouts run in the error scope of the XAML runtime, and the animation
  preview rejects a program with `Animation::try_apply_for_preview` (#567). The (E) sites left,
  each with its reason, are listed in section 2 of the classification.

`release` aborts on panic as well (owner decision of 2026-11-07, #567): it is what
`cargo build --release` gives an application, and the unwind tables are as large there as in
`dist`. `release-unwind` and `dist-unwind` are the same profiles with unwinding, for a program that
catches panics to carry on. `fast-release`, the profile for running an application or a tool
locally, keeps unwinding so the Designer and the previewer isolate the code they preview. The
browser profile inherits `release` and aborts too; the threaded module rebuilds the standard library
with `panic_abort` (`scripts/build-browser.sh`). Cargo ignores `panic` for tests, benches, build
scripts and procedural macros, so the tests and benchmarks are unchanged.

| `samples/HelloWorld`, macOS ARM64, `release` | with unwinding | `release` (abort) |
|---|---:|---:|
| executable | 48.92 MB | 38.66 MB (**-10.26 MB, -21 %**) |
| `__text` | 23.67 MB | 20.48 MB |
| unwind sections (`__eh_frame`, `__gcc_except_tab`, `__unwind_info`) | 5.57 MB | 0.19 MB |

The abort build ran its smoke run (`FERROUI_SMOKE_EXIT_MS=5000`) to a clean exit.

Workspace profiles do not reach an application in a workspace of its own: its root `Cargo.toml`
states its own. The application templates (the `FerroUI/templates` repository) and the shared
workspace settings that `scripts/apps/sync-workspace.py` writes carry `panic = "abort"` in their
`release` and `dist` profiles. An application that wants a report of a panic before the process ends installs a
panic hook (`std::panic::set_hook`), which runs before the abort, as the Android and browser
platforms do for their crash reports.

What is left of the unwind sections after `panic = "abort"` (0.26 MB of hello world's `dist`
build above) was checked against `-C force-unwind-tables=no` (#567, 2026-11-19), and the flag
is left out:

- rustc already leaves the `uwtable` attribute off every function of the workspace with
  `panic = "abort"`, unless the target sets `default-uwtable` or `requires-uwtable`
  (`rustc --print target-spec-json`). Without either: `aarch64-apple-darwin`,
  `x86_64-apple-darwin`, `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`. The flag gives
  these targets nothing they do not have already.
- On macOS the code generator still writes the call frame information of every function. The
  linker builds `__unwind_info` from it, and the system unwinder and the crash reporter read it.
  A test program built for `aarch64-apple-darwin` with `panic = "abort"` had the same number of
  `.cfi_startproc` in its assembly, the same section sizes (`__unwind_info` 4,992 bytes,
  `__eh_frame` 27,044 bytes) and the same file size, with and without the flag.
- `x86_64-pc-windows-msvc` and `aarch64-pc-windows-msvc` require unwind tables
  (`requires-uwtable`): the `.pdata` and `.xdata` records are what structured exception handling
  and every stack walk on Windows use. rustc refuses `-C force-unwind-tables=no` there.
- `aarch64-linux-android` sets `default-uwtable`: there the flag would remove the tables of the
  workspace's code. The platform's crash dumps (`debuggerd`) use them to unwind, so they stay.
- The unwind records that remain come from the precompiled standard library, which is built
  with unwinding, and from the C and C++ libraries (Skia, HarfBuzz). Only `-Zbuild-std` (nightly)
  rebuilds the standard library without them, and FerroUI builds on stable. The C++ libraries
  are compiled by their own build scripts.
- A profile cannot set rustflags on stable (`profile-rustflags` is unstable).
  `[target.<triple>] rustflags` in `.cargo/config.toml` reach every profile, the tests and the
  build scripts too, and an application in a workspace of its own does not read the
  framework's configuration.

### 4.8 Class tables are constants (#569)

A class's table of virtual members was built at run time by `Subclassable::build_vtable`, a
function per pair of a class and each of its ancestors: every class built the part of each
ancestor with its own overrides. That was 1,146 functions in hello world (1.1 MB of code for
`InputElement`, `StyledElement` and `Visual` alone).

Every slot is known when the program is compiled: the function of the class, or, for a member
the class states it does not override, the slot of its parent's table. So the table is now a
constant, `Subclassable::VTABLE`. The table of a class (`ObjectType::CLASS_VTABLE`) is a static
of the executable, and `ObjectType::vtable` returns it with no `OnceLock`. A slot that forwards
reads its parent's table through a `const fn`, so the root class (its own parent) never names
its own table.

| `samples/HelloWorld`, macOS ARM64 | before | after |
|---|---:|---:|
| `release` (with symbols) | 73.56 MB | 72.21 MB (-1.35 MB) |
| `dist` | 45.28 MB | 43.03 MB (**-2.25 MB, -5.0 %**) |

### 4.9 Fewer closures in the metadata of types (#569)

The declaration macros generated closures per type and per member, each a function in the
executable (1.72 MB of closure bodies in hello world, most of them in markup metadata):
- an enumeration member was a closure that made its value; it is now its numeric value, made by
  the `enum_from_value` of its type (`MarkupEnumMember::get`), and found by
  `MarkupType::find_enum_member_of`;
- a cast and a reference type registered a closure per form of the value; they register one typed
  function, which a shared adapter calls;
- a property whose typed path hook could only give nothing has none;
- the untyped routes of properties copy a value through one function per value type instead of
  three closures.

| `samples/HelloWorld`, `dist`, macOS ARM64 | Size |
|---|---:|
| class tables as constants (4.8) | 43.03 MB |
| and fewer closures | 41.95 MB (**-1.07 MB**) |

### 4.10 Type-erased binding observers (#576, part 1)

A binding of untyped values (`IObservable<BoxedValue>`: style setters, markup, `bind_untyped`) was
delivered by observers compiled once per value type of a property: the entry of a value frame
(`BindingEntry<T>` with its `UntypedObserver<T>`), the local value observer (`Value<T>` with its
`Observer<T>`) and the direct property observer (`DirectBindingObserver<T>` with `DirectUntyped<T>`).
The routes of every property reach them, so every value type had all three (1.43 MB in 2,477
functions with the animation observers, section 5.4).

They are now one type each, not generic: `BoxedBindingEntry`, `BoxedLocalValueBindingObserver` and
`DirectBoxedBindingObserver`. A value stays boxed (`BindingValue<BoxedValue>`), and the box always
holds exactly the property's value type. The interpretation of an untyped value (the value type,
`BindingValue<T>`, the unset and do-nothing markers, notifications, implicit conversion) is one
function, `resolve_boxed_binding_value`. What names the value type is a route of the property, the
table of `fn` pointers every property already has (`PropertyRoutes`), with four new entries:

- `route_unpack_binding_value`: the parts of a `BindingValue<T>`, its value in a box;
- `route_enable_data_validation`: the data validation flag of the metadata, read without a copy;
- `route_set_local_value` (styled) and `route_set_direct_binding_value` (direct): the typed write
  of the store, which moves the value out of a box the observer made and clones it otherwise;

and the existing `route_box_value`, `route_copy_value`, `route_is_valid_value` and
`route_get_default_value`. Two routes that constructed typed observers
(`route_create_boxed_local_binding`, `route_create_binding_entry`) are gone.

The typed paths are unchanged: `bind` and `bind_value` with their typed entries and observers,
typed `set_value`, and the reads of `EffectiveValue<T>`. Behaviour is unchanged as well: priority,
notification order, data validation, `UnsetValue` and `DoNothing`, disposal and reentrancy, and the
number of copies of a value. A value in a frame is a snapshot in a box of the entry's own, as it was
a clone in the typed entry, so each value delivered to a frame costs one allocation. The one
difference is equality: an entry compares a new value with the comparer of the store
(`value_equals`, which takes two NaN to be equal) instead of `PartialEq` alone, so a NaN delivered
again is not published again, which the store would not have raised either.

The animation observers (`StepObserver<A>`, `PreviewValue<T>`) are not part of this change: they
are generic over the animator, not the property, and their code is the timing of the animation
instance, inlined into them.

| `samples/HelloWorld`, `dist`, macOS ARM64 | Size |
|---|---:|
| fewer closures (4.9) | 41.95 MB |
| one observer for untyped bindings | 40.39 MB (**-1.56 MB**) |

The property, binding and styling benchmarks (`base::`, `data::`, `styling::` of
`ferroui-benchmarks`, release, alternate runs) are within the noise of the machine: the median
benchmark is 2 % faster, and the two resource lookups that are slower in both runs (`find_pre_resource`,
`find_not_existing_resource`, 8 to 14 %) differ by as much between two runs of the same code.

### 4.11 Theme trimming in applications (#568, on by default)

A compiled theme is partitioned into units, one per control or resource document plus the ambient
unit (docs/porting/theme-trimming.md, section 9). An application can construct the themes its
documents construct from only the units it needs. The linker then removes the other units, and
the control code that only their templates reach. This is the default; an application turns it
off in its manifest:

```toml
[package.metadata.ferroui]
theme-trimming = false
```

The build of the application (`ferroui-build`) computes the units from what its documents name:
the types they construct or select and their base classes, and every token that may be a key of
the theme. It adds what the compiled documents of its dependencies name (a control library's
templates), what its Rust sources name (type names that are controls, string literals that
are keys) and the controls the code of each live control creates (the creates edges of the type
models). It follows the keys, `BasedOn` chains and template types of the unit graph, and writes
the table that `<WinUITheme />` is constructed with (`WinUITheme::with_parts`). Two optional forms
of `theme-roots`:

```toml
# A control or style whose name is built at run time, or a unit by its document.
theme-roots = ["CalendarView", "AccentButtonStyle", "Controls/Popup.xaml"]
# Every unit, as without trimming (for comparing).
theme-roots = "all"
```

A control or key the sources name, or that the code of a live control creates, is kept without a
`theme-roots` entry (step 4, docs/porting/theme-trimming.md section 11); a name built at run time
needs one. In debug builds the first lookup of a trimmed control's theme logs
`the WinUI control theme of <Type> was trimmed: add it to theme-roots`.
Builds with `ferroui-base/full-themes` (the run-time loader, hot reload, the designer, DevTools,
Inspect, Diagnostics) keep every unit; the tables of types alone (`type-tables`, which
`ferroui-view` and the behaviors enable) do not. So do themes constructed in Rust with `WinUITheme::new()`;
an application without markup trims its theme with `Build::theme` and `WinUITheme::with_parts`
(section 4.24).
The kept units are listed in `$OUT_DIR/xaml/theme_parts.txt`.

| `samples/HelloWorld`, `dist`, macOS ARM64 | Size |
|---|---:|
| full theme (step 2) | 37.98 MB |
| trimmed (30 of 164 units) | 28.63 MB (-9.35 MB, -24.6 %) |

### 4.12 Type checks name the identity of a class, not its type (#612, B1)

`is::<T>()`, `cast::<T>()` and `downcast_ref::<T>()` compared the runtime type of the object with
`T::TYPE`, the `TypeInfo` of `T`. A `TypeInfo` holds the class's initialisation, its constructor,
its markup metadata and the registration of its handle, so every type check anywhere kept all of
these for `T` in the executable, even in an application that never creates a `T`: a check whether
a text element sits in a `RichTextBlock` linked the rich text block, its properties and their
generic code into a window without one.

Each class now has an identity of its own (`TypeIdentity`, `ObjectType::IDENTITY`, one static per
class made by `ferro_class!`), which its `TypeInfo` points to. A type check walks the base chain of
the object's runtime type and compares identities (`TypeInfo::derives_from`); it gives the answers
the comparison of `TypeInfo`s gave, and it names only the identity. The rest of a class is linked
when something uses it.

| `ferroui-desktop --example hello_window`, release, macOS ARM64 | main | after | Change |
|---|---:|---:|---:|
| Executable | 41.76 MB | 38.64 MB | -3.12 MB (-7.5 %) |
| Classes initialised | 188 | 153 | -35 |
| `ferroui_base` (code and named data) | 8.70 MB | 8.29 MB | -0.41 MB |
| `ferroui_controls` | 2.59 MB | 1.76 MB | -0.83 MB |

The next steps of #612 keep the initialisation, the constructor and the markup metadata of a class
reachable from its `TypeInfo` only with the tables of types (reflection), and remove the other
defaults that construct what an application does not use.

### 4.13 Trimmed theme units take the classes of their binding paths with them (#612, root D)

With theme trimming on, `samples/HelloWorld` (WinUI theme, XAML) kept 30 of the theme's 164 units,
none of them for NavigationView, InfoBar or RichEditBox, yet it still initialised those classes. The
chains of the IR trace (section 2, "Finding what roots code") all ran:

`WinUITheme::with_parts` → `build_controls_winuicontrols_xaml` → the namespace table of the
document → the cast-target functions of its reflection-binding paths →
`NavigationView::TYPE`, `RichEditBox::TYPE`, `InfoBar::TYPE`, `ProgressBar::TYPE`,
`SplitView::TYPE`, `NavigationPage::TYPE` (and from NavigationPage's virtual table, DrawerPage and
its automation peer).

A path such as `(controls:TextBox.Text)` names a class, which the generated code yields through a
function in the document's namespace table. The table carried every class any path of the merged
theme names, and every unit's code reaches it, so dropping a unit left its controls linked. The
emitter now collects the path types per unit: the document's table keeps the paths outside every
unit, and an entry of a unit with paths pushes a table of the unit around its code, which its
templates and deferred resources build with ([xaml-themes.md](xaml-themes.md), section 3). A test
of the WinUI theme checks that no table naming classes is reachable from code outside the units.

One more chain led from `register_value_types` to `XBinding::create_instance`, whose default
update trigger for `TextBox.Text` called `TextBox::text_property()`, the accessor that registers
the property for `TextBox`. `TextBox.Text` is `TextBlock.Text` with TextBox as another owner, so
x:Bind compares with `TextBlock::text_property()` and checks the target by identity (4.12).

| `samples/HelloWorld`, macOS ARM64 | main | after | Change |
|---|---:|---:|---:|
| `dist` executable | 22.13 MB | 19.45 MB | -2.67 MB (-12.1 %) |
| fat LTO `release` (the build of the trace) | 38.55 MB | 33.66 MB | -4.89 MB (-12.7 %) |
| Unused controls reachable from `main` | NavigationView, RichEditBox, InfoBar, ProgressBar, SplitView, NavigationPage, DrawerPage, TextBox | none of these | |

### 4.14 Theme crates optimised for size in `dist` (#581, step 1)

Compiled theme markup runs once, when a theme is constructed. In the shipped build the five theme
crates (`ferroui-themes-winui`, `-fluent`, `-simple`, `-macos`, `-material`) are at
`opt-level = "z"` (`[profile.dist.package.*]` in `Cargo.toml`); the rest stays at `3`. Per-crate
levels survive fat LTO: `z` marks the crate's functions `minsize`, which link-time optimisation
respects after inlining across crates. Start-up is the median wall time of launches that open the
window and close it at once (`FERROUI_SMOKE_EXIT_MS=1`), alternating between the builds.

| macOS ARM64, `dist` | main | theme crates at `z` | Change | Start-up (median) |
|---|---:|---:|---:|---|
| `samples/HelloWorld` (theme trimmed to the units it uses) | 22.13 MB | 21.62 MB | -0.51 MB (-2.3 %) | 193 ms and 191 ms, 11 launches each |
| `samples/ControlCatalog.Desktop` (every unit) | 67.59 MB | 65.71 MB | -1.87 MB (-2.8 %) | 373 ms and 364 ms, 9 launches each |

Before theme trimming, the same change gave hello world 5.16 MB (#581, first measurement): trimming
already removes the units an application does not use, so what remains to shrink is the units it
keeps. Start-up is within noise in both. The browser profile already builds every crate at `z`
by default (section 4.1 and the comments of the profile).

### 4.15 The default constructor needs the tables of types (#612, B3)

The `TypeInfo` of a class carried its default constructor (`new` of `ferro_class_info!`). Every
`TypeInfo` an application reaches is reachable from start-up (a type check of an older form, a
`TargetType`, a property owner, a base class), so the constructor of every class it names was
linked, and with it what the constructor alone reaches: the construction of the class, its
default values and its templates. An application creates only a few of those classes.

The constructor is now in the `TypeInfo` only with the tables of types (the `ferroui-base` feature
`type-tables`, section 4.6), which the run-time XAML loader, the designer, DevTools, hot reload and
Inspect enable: those builds still create any class by reflection. `ferro_class!` passes the
constructor to `TypeInfo::with_constructor`, a `const fn` of `ferroui-base` whose body keeps it or
drops it by the features of `ferroui-base`, wherever the class is declared; the evaluated `TypeInfo`
static then holds no pointer to it, and the linker leaves it out. Without the tables,
`TypeInfo::default_constructor` and `TypeInfo::create_instance` return `None` for a class whose
constructor nothing registered.

Code that names a class creates it statically:
- `DefaultConstructible::new_instance()`, implemented by `ferro_class_info!` for every class with
  `new`; `PageType::of::<T>()` of a frame (B3, part 1), `PageNavigationExtensions::push_async_of`,
  `replace_async_of` and `push_modal_async_of`, and
  `ManagedFileDialogExtensions::use_managed_system_dialogs_with` take the constructor this way,
  with a `DefaultConstructible` bound the compiler checks;
- `TypeInfo::register_constructor::<T>()`, for code that names a class and hands its runtime type to
  something that creates it by reflection. Compiled markup does this for `{x:Type local:Page}`
  given to `Frame.SourcePageType` or `Frame.Navigate`, and an application whose view locator
  creates its views from their runtime types registers their constructors from its
  `register_types()` (`samples/SafeAreaDemo`).

The constructor is not registered when a class is initialised: the initialisation is reachable from
the `TypeInfo` too, and would link every constructor again. Reflection over a class that nothing
registered fails with an error that names the fix: `NavigationError::MissingConstructor` names
`PageType::of` and `type-tables` (`full-reflection` since #1489, section 4.34).

| `samples/HelloWorld`, macOS ARM64 | before | after | Change |
|---|---:|---:|---:|
| `release` executable | 33.73 MB | 32.87 MB | -0.87 MB (-2.6 %) |
| `dist` executable | 18.94 MB | 18.53 MB | -0.42 MB (-2.2 %) |

The estimate of 2.4 MB (#612) was the share of the constructors before root D and the other
trims of this section had already removed most of the classes they reach; what remains is the
constructors of the classes an application links for other reasons. The `dist` build ran its smoke
run to a clean exit.

### 4.16 Value types registered on first use (#566)

`ferroui-base` registered the nullable forms, texts, casts and conversions of every value type,
enumeration, contract and collection it declares from one function, `register_value_types`, which
`register_types()` handed to `ValueTypes::register_global` at start-up whatever the features. That
list named about 480 types, so each of them was linked into every application with the code of its
registrations: `nullable_operation` (0.31 MB, 731 instances in hello world), the closures of
`register_conversion` (0.12 MB, 484 instances) and of `register_cast`, and the `AnyValue` vtable of
every type the registrations box (`any_value_eq`, 0.33 MB, 1,874 instances). `ferroui-controls` did
the same for its own types.

**On first use.** A type now states its registrations in an implementation of
`ValueTypeRegistration` (`register_value_conversions`), next to its metadata in `markup_types/`.
They are made on every thread, once (`ValueTypes::register_used::<T>()`, which `register_global`
deduplicates by the address of the function), when the type is first used:
- a styled, attached or direct property of `T`, `Option<T>`, `Rc<T>` or `Option<Rc<T>>` is
  registered: the declaration macro selects this at compile time, by the probe that #583 uses for
  the markup metadata of a property's value type;
- its markup metadata becomes known: `MarkupType::value_types`, which the declaration macros fill
  for every type they declare, runs when the metadata is first registered (the value type of a
  property of a registered type, a type an application registers, the tables of types).

A type that no linked code uses this way is not named by anything reachable from start-up, and the
linker drops its registrations, its `nullable_operation` and the vtables only they create.

**With the tables of types.** Each crate keeps a table, `register_value_type_table`, that makes all
of its types used. `ValueTypes::register_table` registers it only with the `ferroui-base` feature
`type-tables` (and in the unit tests of `ferroui-base`), decided by the features of `ferroui-base`
wherever it is called, as `MarkupType::register_table` is (section 4.6); `ValueTypes::TYPE_TABLES`
says which. The run-time XAML loader, the designer, DevTools, hot reload and Inspect see every type
from the start, as before.

**What stays at start-up.** Some registrations are needed before any first use the registry can
see, and stay in the list each crate registers at start-up (`register_value_types`):
- the casts and nullable forms of the types that members of markup types hold, such as the
  converter of a binding (`Rc<dyn IValueConverter>` and the casts of the converters to it), the
  setters of a style, the routed event of an event trigger, the easing of a transition. Compiled
  markup converts a value for such a member (`rt::cast::<Option<Rc<dyn IValueConverter>>, _>`)
  before it calls the typed setter of the member, and setting a member registers nothing. The
  registrations of a type stay at start-up when `Option<T>` (for its nullable form) or the target
  of a cast is the type of a property, a constructor parameter or a method parameter of a
  `ferro_markup_type!` declaration anywhere in the workspace;
- in `ferroui-controls`, the registrations of instantiations of the generic types of
  `ferroui-base` with a type of the crate (`RoutedEvent<SpinEventArgs>`, `FerroList<Ref<Page>>`)
  and the casts to types of `ferroui-base` (a converter to `IValueConverter`): the orphan rule
  leaves a `ValueTypeRegistration` of a type of another crate to that crate;
- the defaults of the registry (the primitives, `Duration`, `Uri`, `UriRef`, `Url`, `Locale`, the
  numeric conversions), which every application converts.

| Registration calls of the lists | on first use | at start-up |
|---|---:|---:|
| `ferroui-base` | 352, of 273 types | 112 |
| `ferroui-controls` | 163, of 150 types | 81 |
| `ferroui-controls-colorpicker` (the enumerations) | 10, of 10 types | 0 |

The Dock crates register their types on the calling thread from their `register_types()`, mostly
nullable forms of contracts of the model crates and casts of converters to the contracts of
`ferroui-base`: a `ValueTypeRegistration` of those would belong to the model crates and to
`ferroui-base`. They are left as they are; the change of the casts below applies to them.

**Functions, not closures.** `ValueTypes::register_cast`, `register_conversion`,
`register_try_cast` and `register_parse` take function pointers (a closure that captures nothing
coerces to one). A registration is data: the typed function and the adapter of its pair of types,
which downcasts the value, calls the function and boxes the result. The wrap of a nullable form
and the casts of a reference type are entries of the same kind. No registration makes a closure, a
vtable with its call shims or drop glue any more. A cast or conversion that captures state
registers with `register_cast_with` or `register_conversion_with`.

**`nullable_operation` and `any_value_eq`.** `nullable_operation::<T>` boxes and unboxes
`Option<T>`: it clones the `T`, which only typed code can do, so it stays generic, and is now
instantiated only for the types that are used. `any_value_eq` is the comparison of the `AnyValue`
vtable of a type, which every boxed value needs; a comparison shared between plain-old-data types
would compare bytes, which differs from `PartialEq` for floating point fields (`NaN`, `-0.0`) and
padding, so it is not shared. Its instances drop with the types that are no longer boxed.

`ferroui-build-scan` reads the registrations of a `ValueTypeRegistration` implementation as it
reads the body of a function, so the type models of the crates, and the compiled markup made from
them, are unchanged.

| `samples/HelloWorld`, macOS ARM64 | before | after | Change |
|---|---:|---:|---:|
| `release` executable | 32.87 MB | 31.98 MB | -0.89 MB (-2.7 %) |
| `dist` executable | 18.53 MB | 17.98 MB | -0.55 MB (-3.0 %) |
| `nullable_operation` (instances) | 731 | 458 | -273 |
| `register_conversion` closures (instances) | 484 | 0 | -484 (data, `fn` pointers) |
| `any_value_eq` (instances) | 1,874 | 1,351 | -523 |

The ControlCatalog page tour (127 pages) and the trimmed samples (HelloWorld, RenderDemo,
VirtualizationDemo, BehaviorsGallery) ran with no conversion or registration error and the same
binding messages as main; the `dist` build of hello world smoke-runs cleanly.

### 4.17 The write of a value carries its coercion only where a callback is registered (#570)

`EffectiveValue<T>::set_and_raise_core` is the write of a value: every local value, style value
and binding result goes through it, and it is compiled once for each value type (section 5.5:
0.44 MB in 232 copies in hello world). Every copy handled a coerced value (the callback, the two
uncoerced values), though 12 of the 159 value types of hello world have a property with a coercion
callback, and every copy began with a copy of the value it was about to replace.

- The write of a property with a callback is `set_and_raise_coerced`: the body the write had. It is
  reached through the uncommon fields of the value, which only the registration of a coercion
  callback makes (section 4.4), so a value type without one does not carry it.
- Its typed leaves (the comparison and the two notifications) are named once, where the value is
  made, and kept with the uncommon fields. Named in the write itself, each copy of the write kept
  copies of the notifications: 233 where there were 159. A function named by its address in a
  generic function is kept for every copy of that function.
- The write of every other property takes the previous value out of its cell and keeps it to the
  end, where the copy was dropped: it is the old value of the change, and what dropping it does
  still happens after the notification. Under an animation, where the replaced value becomes the
  base value, it is copied only if the value changed.

| `samples/HelloWorld`, release, macOS | Before | After |
|---|---:|---:|
| `set_and_raise_core`, 232 copies | 0.438 MB | 0.381 MB |
| `set_and_raise_coerced`, 12 copies | | 0.016 MB |
| Machine code | 17,630,412 bytes | 17,612,808 bytes |

The writes lose a copy and a drop of the value. The property, setter, styling and tree benchmarks
of the gate (65 metrics, none over tolerance):

| Benchmark | Before | After | Time | Instructions |
|---|---:|---:|---:|---:|
| `ControlWrite.local_unchanged[Control=Border]` | 9.69 ns | 8.59 ns | -11.4 % | -6.19 % |
| `ControlWrite.non_copy_changed[Control=Border]` | 45.71 ns | 44.47 ns | -2.7 % | -4.83 % |
| `ControlWrite.local_changed[Control=Border]` | 25.50 ns | 25.40 ns | -0.4 % | -2.44 % |
| `ControlWrite.local_changed[Control=Button]` | 35.92 ns | 35.16 ns | -2.1 % | -1.84 % |
| `ControlWrite.inherited_changed[Control=Border]` | 23.61 ns | 24.25 ns | +2.7 % | -2.56 % |
| `ControlWrite.attached_changed[Control=Border]` | 28.48 ns | 30.03 ns | +5.4 % | -2.50 % |
| `SetterApply.plain[Controls=1000, Setters=32]` | 2.084 ms | 2.033 ms | -2.4 % | -0.81 % |

### 4.18 The About dialog, its document and its font are linked with the first dialog (#612)

Hello world shows one text block and linked 171 classes, `ferroui_dialogs::AboutFerroDialog` among
them. Root A of #612 took the dialog out of the macOS application menu; it was still reached another
way. Every theme registers the types of `ferroui-dialogs`, for the managed file chooser it styles,
and that registration also made the compiled markup of the crate known: the loader table that
answers a load of `AboutFerroDialog.xaml` by its URI with an instance of the dialog, and the font of
the document (`Roboto-Light.ttf`, 170 kB). A table of loaders is a list of functions, so the dialog,
its compiled document and what the document uses were in every application with a theme.

The registration of the types now makes the compiled markup known only with the tables of types
(`ValueTypes::TYPE_TABLES`: the run-time loader, the designer, hot reload, where a document is
loaded by a URI that nothing in the code names). Without them the constructor of the dialog
registers the font and the loader table, so an application that shows the dialog has both, and one
that never does links neither.

| `samples/HelloWorld`, release, macOS (`scripts/symsize.py`) | Before | After | Change |
|---|---:|---:|---:|
| Attributed to symbols | 21.83 MB | 21.36 MB | -0.47 MB (-2.2 %) |
| Machine code | 17,612,808 bytes | 17,365,212 bytes | -247,596 bytes |
| `ferroui_base` | 8.12 MB | 7.96 MB | -0.16 MB |
| Anonymous data (the font) | 1.86 MB | 1.66 MB | -0.20 MB |

A load of `AboutFerroDialog.xaml` by its URI before any dialog was made finds the document only
with the tables of types; the dialog itself is unchanged.

### 4.19 A type a theme style only selects is not a type its unit constructs (#568, #612)

Hello world kept 30 of the 166 units of the WinUI theme: besides the text block and the button of
the window's caption, the menu item, the menu scroll viewer, the scroll viewer, the scroll bar, the
repeat button, the thumb and the items control, with their resources. None of them is in a window
with one text block.

A kept unit makes the types it names live, so that the controls its templates construct root their
own themes (`docs/porting/theme-trimming.md`, section 10). The types of a unit were those of its
elements, of its `TargetType`s, of its `{x:Type}`s and of the type selectors of its selectors. The
ambient unit, which every application keeps, has one global style, `MenuItem > PathIcon`, for the
icon of a menu item. Its selector made the menu item a type of every application, and the unit of
the menu item brought the rest: its template constructs a popup and a scroll viewer, whose
templates construct scroll bars, repeat buttons and thumbs.

A selector is a condition: a style that selects a type styles it where something else made it. The
unit graph (`theme_unit_graph.rs`) now keeps the types of selectors apart from the types a unit
constructs, and only those make a unit's types live. The documents of an application root what
their selectors name as before: an application that styles a type is taken to use it.

One type was kept by a selector alone and is constructed by no element: a tool tip, which the
framework makes for an element with `ToolTip.Tip`. The Fluent theme named it in a selector of its
validation errors; under the WinUI theme an application with `ToolTip.Tip` on a button kept no
theme for it at all. A document that sets `ToolTip.Tip`, as an attribute or as a property element,
now constructs a `ToolTip` (`ATTACHED_CONSTRUCTIONS`).

| `samples/HelloWorld`, release, macOS (`scripts/symsize.py`) | Before | After | Change |
|---|---:|---:|---:|
| Units of the theme | 30 of 166 | 16 of 166 | |
| Attributed to symbols | 21.36 MB | 19.48 MB | -1.88 MB (-8.8 %) |
| Machine code | 17,365,212 bytes | 15,831,876 bytes | -1,533,336 bytes |
| `ferroui_base` | 7.96 MB | 7.24 MB | -0.72 MB |
| `ferroui_controls` | 1.33 MB | 1.10 MB | -0.23 MB |
| `ferroui_themes_winui` | 0.98 MB | 0.46 MB | -0.52 MB |

The units other applications keep, before and after:

| Sample | Theme | Before | After | |
|---|---|---:|---:|---|
| `binding-demo` | Fluent | 29 of 75 | 29 of 75 | the same units |
| `virtualization-demo` | Fluent | 32 of 75 | 32 of 75 | the same units |
| `render-demo` | Fluent | 33 of 75 | 33 of 75 | the same units |
| `reactive-demo` | WinUI | 45 of 166 | 47 of 166 | the tool tip and its resources, which its documents set and it had no theme for |

### 4.20 A style, a native menu and an automation peer do not keep the menu classes (#570, #612)

Hello world still linked 136 classes, among them the context menu, the menu item, the menu base,
the selecting, headered and plain items controls, the radio and toggle buttons, the virtualizing
and wrap panels and the presenter of a menu flyout: 14 classes of menus and lists in a window with
one text block. `scripts/ircut.py` (section 2) put a number on them before anything was changed:
no class of the family kept more than 16 kB by itself, the family together kept 372 kB, and three
references from outside were all that entered it.

- **A style.** `MenuItem > PathIcon`, the one global style of the WinUI theme, is built by the
  function that builds the theme for every application. The unit graph no longer counts the menu
  item as a type of the application (section 4.19), but the generated code still wrote the selector
  with `<MenuItem as StaticType>::TYPE`, and the `TypeInfo` of a class names its initialisation: the
  base classes, every property and every class handler. A selector needs none of that. Compiled
  markup now writes `Selectors::of_type_identity` and `Selectors::is_type_identity` with the
  identity of the class (`ObjectType::IDENTITY`, the static that `is::<T>()` compares since #612),
  in the generated functions and in the static selector chains of the themes alike. The selector
  matches by the identity, the candidate index of a style collection files it by the identity, and
  its text comes from the name the identity carries. `Selector::target_type` finds the `TypeInfo`
  through the identity once the class is initialised (`TypeIdentity::registered_type`, a look-up
  among the known types of the name, which the selector remembers); before that nothing is of the
  class. Selectors built in code and by the run-time loader are as they were.
- **The native menu.** Every application on macOS has a native menu. `NativeMenuItem` took
  `IsChecked`, `Command` and `CommandParameter` from `MenuItem` by adding itself as an owner, which
  initialises `MenuItem` and, through `GroupName`, the radio button. `Command` and
  `CommandParameter` of the menu item are the properties of the button: the native menu item now
  adds itself to those, and they stay one property in the three classes. `IsChecked` is a
  property of the native menu item alone; that of the menu item is as it was (the snapshot of the
  property defaults only grows).
- **The automation peer of every control.** `ControlAutomationPeer::show_context_menu_core` called
  `ContextMenu::open_at`. It now calls `Control::open_context_menu`, which goes through a function
  the context menu class states when it is initialised; a control cannot have a context menu
  before that.

`ircut.py --edges` on the whole-program module predicted 342 kB and the 14 classes from these
three changes; the thin-LTO build of the default profile gives more, because value types that only
those classes used go with them. The local gate on styling, the trees, element construction, the
counters, the gauntlet and the frame benchmarks shows no change (218 metrics; one line slower in
time alone with the instructions of the base did not repeat in a second run):

| `samples/HelloWorld`, release, macOS (`scripts/symsize.py`) | Before | After | Change |
|---|---:|---:|---:|
| Classes linked | 136 | 122 | -14 |
| Attributed to symbols | 19.48 MB | 19.01 MB | -0.47 MB (-2.4 %) |
| Machine code | 15,831,928 bytes | 15,461,764 bytes | -370,164 bytes |
| `ferroui_base` | 7.24 MB | 7.07 MB | -0.17 MB |
| `ferroui_controls` | 1.09 MB | 0.94 MB | -0.15 MB |

What the same analysis says of the rest, for later: the automation peers together keep 469 kB,
which only an application that gives up accessibility could leave out; the typography and inline
classes of the text block keep 165 kB; the view box, the layout transform control and the
validation errors keep 125 kB, the first two through templates of the kept theme units.

### 4.21 The typography properties are linked with their first use (#570)

A text block asks for the effective font features of its text each time it lays the text out
(`Typography::effective_font_features`). The function resolved the 43 inherited typography
properties only after one of them had changed on the thread, behind a flag, so an application
without typography paid one read of a flag. The executable paid all the same: the function named
the resolution (`TypographyFormat::effective`), which reads the 43 properties, whose registration
brings the property code of their value types. A flag that is tested at run time unlinks nothing.

`scripts/ircut.py` found a second reference. The property-changed handlers of the text block and
of the text element ask whether a changed property is a typography property, and compared its
owner with `Typography::TYPE`. Naming the type keeps its initialisation, which registers the 43
properties. Eleven references from outside the typography modules kept 144 kB.

- The flag is the function now: a typography property that changes sets how typography is
  resolved (`TYPOGRAPHY_IN_USE`, an `Option` of a function), and `effective_font_features` calls
  what was set or reads `FontFeatures` when nothing was.
- `Typography::is_property` compares the owner of the property with the type the typography
  properties stated when they were registered on the thread (`TYPOGRAPHY_TYPE`). Before one is
  registered no property is a typography property.

An application that uses typography behaves as before: reading or setting its first typography
property registers the properties, and the first change turns the resolution on.

| `samples/HelloWorld`, release, macOS (`scripts/symsize.py`) | Before | After | Change |
|---|---:|---:|---:|
| Attributed to symbols | 19.01 MB | 18.84 MB | -0.17 MB (-0.9 %) |
| Machine code | 15,461,764 bytes | 15,315,420 bytes | -146,344 bytes |
| `ferroui_base` | 7.07 MB | 6.98 MB | -0.09 MB |
| `ferroui_controls` | 0.94 MB | 0.89 MB | -0.05 MB |
| Symbols of the typography modules | 170 | 5 | |

The local gate on the text benchmarks, element construction, the property system and the frame
benchmarks shows no change (348 metrics). `frames/reorder` was 17 % over on the UI thread in the
first run and equal in a second run of five rounds, in which both sides ran at the slower of the
two levels this scene has (`docs/porting/desktop-performance.md`, section 9.67).

The pattern, for the next case: where code is needed only after something was used, let the use
state the function and let the common path call what was stated. A boolean keeps the code.

### 4.22 Adding and removing a registration of a metadata table are shared (#570)

`MetadataTable<M>` holds the metadata a property has for its owners: the registrations, the
look-up along the base classes of the type that is asked for, and the cache of that look-up. Its
values were `Rc<M>`, so its functions were compiled once for every value type of a property: in
hello world 161 copies of `unregister` (103 kB), 215 of `get` (73 kB) and 8 of
`override_metadata`. `unregister` is named by nothing but the table of virtual functions of a
property (`route_unregister`, for `FerroPropertyRegistry::unregister_by_module`): every property
type carried a copy that no application calls.

Adding and removing a registration work on the types of the owners and not on the metadata. The
entries (`MetadataEntries`, not generic) now hold each value as the pointer `Rc::into_raw` gives
for the handle the table owns, and one copy of `insert` and `remove` serves every table. The
table knows `M` and turns a pointer back; a value that leaves the entries is given up through
one small function per metadata type, which the shared code is handed. A table is as large as it
was.

The look-up stays with the metadata type. It runs for every read of a default value and of the
metadata of a property, and sharing it was measured twice before it was left alone:

| Version | Machine code | Speed |
|---|---:|---|
| `get` inlined, the look-up shared | +5 kB | not measured |
| `get` out of line, the look-up shared behind it | -141 kB | `styling_subsystem::SelectorMatch.none` +11 % in time alone, +9.5 % with the code moved (section 8.1 of `desktop-performance.md`): real |
| the whole look-up in one shared call | -139 kB | the indexed styling benchmarks +7 to +9 %, the propagation of a property +7 % |
| the look-up as it was, adding and removing shared | -125 kB (-119 kB on the main branch of the table below) | nine benchmarks of styling, propagation and the property system between -3.9 % and +0.1 % |

Two things worth keeping from the first two rows. The sum of the symbols
(`scripts/symsize.py`) fell by 0.10 MB in the first version while the machine code of the
executable (`size -m`, `__TEXT,__text`) grew: with `get` inlined, each typed caller carried the
choice between a registered value and the default, and the `Drop` of a table was compiled per
type. The section sizes of the linker are the measure; the sum of the symbols follows what is
inlined where. And a call is not free where the code runs ten thousand times a pass: the second
version retired fewer instructions than the base and took a tenth longer.

| `samples/HelloWorld`, release, macOS (`size -m`) | Before | After | Change |
|---|---:|---:|---:|
| Machine code (`__TEXT,__text`) | 15,315,420 bytes | 15,196,012 bytes | -119,408 bytes (-0.8 %) |
| Constants (`__TEXT,__const` and `__DATA_CONST,__const`) | 2,315,118 bytes | 2,316,750 bytes | +1,632 bytes |
| File | 28,133,136 bytes | 27,900,928 bytes | -232,208 bytes |

The local gate on the property system, styling, the trees, element construction, the counters,
the gauntlet and the frame benchmarks: 244 metrics, one over its tolerance,
`trees::Propagation.data_context` at +15.4 % in time alone with the instructions of the base. A
second run of nine rounds had it at +1.1 %, and the candidate built with 36 bytes in front of
its code (the placement check of section 8.1 of `desktop-performance.md`) ran the eight
propagation benchmarks between -5.0 % and +3.0 % of the base. The eight move together with the
build: the two gates of section 4.20, a change that touches no propagation, had them between
-31 % and +16 %.

### 4.23 A style written as text does not keep every control (the declarative layer)

An application on the declarative layer (`ferroui-view`) was 10 MB larger than hello world
whatever it showed: the published comparison's FerroUI application, three screens of borders,
text, panels and a list, was 30.5 MB.

**The root.** `ferroui-view` turned the tables of types on (`ferroui-base/type-tables`, section
4.6) for one function, `parse_selector`, behind `style("ListBoxItem")`: a selector in text names
its classes, the parser looked a name up in the table of every type, and the function registered
the tables of the framework first. With the tables registered every control is reachable, and
the linker keeps all of them. One style in text anywhere in an application was enough.

**The change.** A selector may know a class by its name alone
(`Selectors::of_type_name`, `Selectors::is_type_name`): it matches an element whose class, or
with `:is(..)` one of its base classes, has that name, and takes the type itself once the class
is known. The parser of selectors falls back to it for a name its resolver does not know
(`SelectorParser::unknown_types_by_name`). `parse_selector` looks a name up among the classes
that are known when it runs (a class is known once an object of it exists) and uses the name for
the rest; it registers no table. `ferroui-view` turns the tables on only with its feature
`xaml`, which loads markup at run time and needs them.

A name no class has matches nothing, where it was an error before; the selector of a property
(`Button[IsDefault=True]`) still needs its class known.

| The comparison's FerroUI application (release, macOS, stripped) | Before | After |
|---|---:|---:|
| File | 30.53 MB | 23.05 MB |
| `__TEXT,__text` | 25.58 MB | 19.46 MB |

Its three screens draw the same pixels before and after (the gauntlet and the patchwork frozen
on one frame, compared pixel by pixel). A first start of a program the system never ran checks
the whole file, so the size is start time too: the first frame of a first start went from 1.41 s
to 1.27 s at the median of the comparison's harness (docs/porting/desktop-performance.md,
section 9.83).

Tests: `selectors_by_name_match_what_the_selectors_by_type_match` (`styling/selector_tests.rs`),
`a_type_the_resolver_does_not_know_is_an_error_unless_it_may_be_matched_by_name` (the parser's
tests); the 75 tests of `ferroui-view` pass without the tables.

### 4.24 An application without markup trims its theme (the declarative layer, #570)

Theme trimming (section 4.11 and docs/xaml-themes.md, section 3) started from a document: the
build wrote the table of the units an application needs where its compiled markup constructs
the theme (`<WinUITheme />`). An application whose interface is Rust code, the builders and
`rsx!` of `ferroui-view`, constructs its theme in code, and `WinUITheme::new()` is every unit:
it linked every control of the theme, and was 12 MB larger than the same application in XAML.

**The change.** Two additions to the build, none to the run time:

- the functions and methods the sources call are roots, read as the names of classes
  (`text_block()` is `TextBlock`, `.tool_tip("..")` is `ToolTip`): a builder is named after
  the class it makes, and the rule that roots `Button::new()` roots `button()`;
- `Build::theme("WinUITheme")` states a theme the code constructs, and the build writes its
  table (`compiled_markup::THEME_PARTS_..`) for a crate without documents. The code constructs
  the theme with `WinUITheme::with_parts(None, THEME_PARTS)`.

The three declarative versions of hello world are built this way (a `build.rs` of one statement,
two lines in `main.rs`): they keep 16 of the 166 units of the WinUI theme, the list the XAML
version keeps.

| Release, macOS ARM64 | Stripped before | Stripped after | `__TEXT,__text` before | after |
|---|---:|---:|---:|---:|
| `hello-world` (XAML) | | 19.29 MB | | 15.23 MB |
| `hello-world-builders` | 31.77 MB | 19.35 MB | 25.13 MB | 15.29 MB |
| `hello-world-macros` | 31.77 MB | 19.35 MB | 25.13 MB | 15.29 MB |
| `hello-world-hooks` | 31.77 MB | 19.35 MB | 25.13 MB | 15.29 MB |

The style of the API costs 0.06 MB again (section 3.6): the declarative versions are 39 %
smaller than they were.

The calls are as conservative as the names of step 4 are: a function of an application named
after a control keeps the unit of that control. They add no unit to the applications that were
trimmed already (the kept units of eight samples, docs/porting/theme-trimming.md, section
11.9). An application that keeps `WinUITheme::new()` is as large as before.

Tests: `source_references_are_the_names_and_strings_of_the_code` (the scanner),
`a_theme_the_code_constructs_is_trimmed_by_what_the_sources_call` (`ferroui-build`).

### 4.25 The initialisation of a class is reached through the class's own use (#612)

A `TypeInfo` names the static initialisation of its class (`class_init`, which registers the
properties of the class and runs its static constructor). #612 estimated in 2026-11 that this
pointer kept about 1.5 MB in the bare window: every `TypeInfo` an application reaches would link
the initialisation of its class. The estimate was measured again on main (`bf8e5e2f5`,
`samples/HelloWorld`, release, macOS) before anything was changed.

**What the pointer keeps today.** Hello world links the initialisation of 173 classes and types
(`register_class::init` and `TYPE::class_init` in the symbol table); a smoke run
(`FERROUI_SMOKE_EXIT_MS=1` under `lldb`, a breakpoint on each) runs 42 of them. On the
whole-program module of section 2, `scripts/ircut.py --edges` with the references from every
`TYPE` static to its initialiser removed loses 11.6 kB and no class: the initialisers themselves
in their outer form. Every class whose initialisation never runs is reached by its own code
(a property accessor, a constructor, a method) from a path that is linked but not taken. The
gain the estimate described was taken by the earlier steps (sections 4.12, 4.13, 4.15 and 4.18
to 4.21), which removed the references that reached a `TypeInfo` without its class.

Taking the pointer out without the tables of types would not be free either: a compiled binding
path to an attached property (`(local:Owner.Property)`) resolves the owner by its `TypeInfo` and
looks the property up by name, which initialises an owner that nothing else initialised. That
needs the generated code to initialise the owner itself, a change of the markup compiler, for
about 12 kB. The pointer is left as it is.

**What keeps the classes that never run.** Cutting the initialisers of the 130 classes that
hello world links and its smoke run does not initialise loses at most 674 kB of the module (an
initialiser inlined into its caller is not seen by the breakpoints, so the root class and the
focus manager, which always run, are left out of the 130). One root kept most of it:

- **The visual state mappers.** `TemplatedControl::apply_template` asks for the state mapper of
  the control (the ports of WinUI's `ChangeVisualState`), which was found by downcasts to the six
  families: button, toggle button, check box, radio button, list box item and text box. The
  mappers name their classes' properties (`ListBoxItem::is_selected_property`,
  `TextBox::text_property`), and an accessor initialises its class: every application with a
  templated control linked the list box item and its selecting items control, the items
  control, the text box and its presenter, the toggle button, and the panels their
  initialisations name. Each class of a family now states its mapper from its static
  constructor (`state_mappers::register`), and a control takes the mapper of its class or of its
  nearest base class: the answers of the downcasts, as a control of a class exists only after
  the class is initialised on its thread. `ircut.py` predicted 443 kB and 9 classes from the 5
  references; the build gives:

| `samples/HelloWorld`, release, macOS | main | after | Change |
|---|---:|---:|---:|
| Stripped file | 20,529,288 bytes | 19,949,824 bytes | -579,464 bytes (-2.8 %) |
| `__TEXT,__text` | 16,257,332 bytes | 15,784,532 bytes | -472,800 bytes (-2.9 %) |
| Class initialisers linked | 173 | 164 | -9 |
| Fat LTO `__text` (the build of the trace) | 14,888,284 bytes | 14,477,240 bytes | -411,044 bytes |
| `dist` file (stripped) | 17,446,112 bytes | 16,980,368 bytes | -465,744 bytes (-2.7 %) |
| `dist` `__TEXT,__text` | 14,391,440 bytes | 13,975,444 bytes | -415,996 bytes (-2.9 %) |

The catalog and the WinUI gallery use every family, so they link the same classes (built
together in one invocation, section 2):

| Stripped file / `__TEXT,__text`, macOS | main | after |
|---|---:|---:|
| `control-catalog-desktop`, release | 80,675,136 / 60,846,200 | 80,659,088 / 60,829,068 |
| `control-catalog-desktop`, `dist` | 66,542,192 / 51,418,280 | 66,542,192 / 51,421,796 |
| `winui-gallery`, release | 57,368,984 / 40,124,248 | 57,368,968 / 40,118,076 |
| `winui-gallery`, `dist` | 47,339,720 / 33,483,900 | 47,339,712 / 33,484,580 |

What is left after the change, by what each initialiser keeps alone (`ircut.py`, the
candidate's module): 363 kB over 121 classes, none above 93 kB. The largest are real uses on
paths hello world does not take: the key-frame animation (93 kB), the adorner layer of the focus
adorner (34 kB), the visual state manager (33 kB; the button's mapper, which the class of the
caption buttons states, names it), the data validation errors (24 kB) and the page (24 kB). Two roots of another kind, for later: the cast of
`BorderGapMaskConverter` that `ferroui-controls` registers at start-up (section 4.16) keeps the
grid it builds in its conversion (125 kB), and the tool tip service, created at start-up as
upstream does, initialises the tool tip class to follow `ToolTip.Tip` (57 kB).

Tests: `a_class_with_no_mapper_of_its_own_takes_the_one_of_its_family`,
`a_family_has_its_mapper_once_its_class_is_initialised_on_the_thread`
(`visual_state/state_mapper_tests.rs`), with the mapper tests of every family.

### 4.26 An interface cast is registered by the construction of its implementation (#612, #566)

Section 4.16 left some registrations at start-up: the casts of the types that members of markup
types hold, because compiled markup casts such a value before it sets it
(`rt::cast::<Option<Rc<dyn IValueConverter>>, _>`) and setting a member registers nothing. A
cast of a concrete type to an interface names the interface table of the type, and through it
everything its methods call. The dominator tree of the whole-program module of hello world
(each symbol under the one every path from `main` to it passes through) put two of these
families at the top of what hello world links and never runs:

- **The page transitions of `ferroui-base`** (`CrossFade`, `PageSlide`, `Rotate3DTransition`,
  `CompositePageTransition`, cast to `IPageTransition`): their `start` runs key-frame
  animations, which bring the animation classes, an animator and an animation instance per
  value type, and the 3D rotation transform. `ircut.py --edges` predicted 893 kB for the four
  casts.
- **The converters of `ferroui-controls`** (nine, cast to `IValueConverter` or
  `IMultiValueConverter`): `BorderGapMaskConverter`, the gap in the border of a group box in the
  Simple and Fluent themes, builds a grid in its conversion, which kept the grid's layout in an
  application in the WinUI theme. Predicted 259 kB, 232 kB of it this one cast.

Each of these types now registers its value conversions from its constructor, once per process
(a `std::sync::Once` around `ValueTypes::register_used::<Self>()`), and its casts moved from the
start-up list into its `ValueTypeRegistration`. Every value of the type is made there: the
transitions have private fields, and the converters that were unit structs are
`#[non_exhaustive]`, made with `new()`, `default()` or `instance()` outside their crate (a
breaking change of 0.6). Compiled markup makes them through their markup constructors, which
call these; with the tables of types every type registers at start-up as before. A converter
or a transition that exists has its casts on every thread. The easings' casts to `Easing`
stay at start-up: 1.2 kB together.

| `samples/HelloWorld`, release, macOS | 4.25 | after | Change |
|---|---:|---:|---:|
| Stripped file | 19,949,824 bytes | 18,563,848 bytes | -1,385,976 bytes (-6.9 %) |
| `__TEXT,__text` | 15,784,532 bytes | 14,551,128 bytes | -1,233,404 bytes (-7.8 %) |
| Class initialisers linked | 164 | 150 | -14 |
| `dist` file (stripped) | 16,980,368 bytes | 15,917,456 bytes | -1,062,912 bytes (-6.3 %) |
| `dist` `__TEXT,__text` | 13,975,444 bytes | 13,007,668 bytes | -967,776 bytes (-6.9 %) |

With section 4.25, hello world is 9.6 % smaller than on main in release (20,529,288 bytes)
and 8.8 % in `dist` (17,446,112 bytes). The smoke run prints the same output.

The catalog and the WinUI gallery make transitions and converters, so they keep the code;
what changes is where the registrations are (one `Once` per constructor instead of one list):

| Stripped file / `__TEXT,__text`, macOS | 4.25 | after |
|---|---:|---:|
| `control-catalog-desktop`, release | 80,659,088 / 60,829,068 | 80,591,664 / 60,758,972 |
| `control-catalog-desktop`, `dist` | 66,542,192 / 51,421,796 | 66,542,272 / 51,431,696 |
| `winui-gallery`, release | 57,368,968 / 40,118,076 | 57,351,336 / 40,089,864 |
| `winui-gallery`, `dist` | 47,339,712 / 33,484,580 | 47,356,320 / 33,490,164 |

Start-up of hello world (`FERROUI_SMOKE_EXIT_MS=1`, 11 launches of each build, alternating,
release): main 159 ms, section 4.25 165 ms, this section 161 ms at the median, 147 ms at the
minimum for all three; within the noise of a machine that was building at the same time.

Tests: `a_page_transition_made_in_code_is_assignable_to_its_contract` (`ferroui-base`) and
`a_converter_made_in_code_is_assignable_to_its_contract` (`ferroui-controls`), with the tests that
create both through their markup constructors.

### 4.27 A setter's markup extension describes `Setter.Value` alone (#612)

A markup extension in the value of a setter (`<Setter Property=".." Value="{StaticResource
..}" />`) asks for its target property; compiled markup gives it the description of
`Setter.Value` (`rt::setter_value_property()`), which the runtime library built from the markup
declaration of the setter. Naming the declaration keeps all of it: every member of the setter
and what the members reach, the target property path of the setters of visual states and its
typed bindings among them. `ircut.py` on the whole-program module after section 4.26: 93.6 kB
reachable only through `setter_value_property`.

`Setter.Value` is now also a `MarkupProperty` of its own in `ferroui-base`, built with the
accessor forms of the declaration macros from the same functions and attributes as the member
of the declaration (`Setter::__value_markup_property`), and the runtime library describes the
target property from it, with the owner name the declaration gives for the messages of its
accessors. The description is one per thread, as it was.

| `samples/HelloWorld`, macOS | 4.26 | after | Change |
|---|---:|---:|---:|
| release, stripped | 18,563,848 bytes | 18,461,208 bytes | -102,640 bytes (-0.6 %) |
| release, `__TEXT,__text` | 14,551,128 bytes | 14,473,576 bytes | -77,552 bytes (-0.5 %) |
| `dist`, file | 15,917,456 bytes | 15,834,272 bytes | -83,184 bytes (-0.5 %) |
| `dist`, `__TEXT,__text` | 13,007,668 bytes | 12,933,984 bytes | -73,684 bytes (-0.6 %) |

Test: `the_setter_value_target_property_is_the_declared_member`
(`ferroui-markup-xaml`, `xaml_il/runtime/compiled.rs`).

### 4.28 The state mappers reach the visual state manager through what it states (#612)

The state mappers of section 4.25 named `VisualStateManager::implementation_root` and
`go_to_state`, so an application with a button linked the visual state manager and everything a
change of state can run: the storyboards, the key-frame animations of its transitions, the
easing functions, the adaptive and state triggers, and the content page and page classes that
the root of the visual states is looked up through. An element has groups of visual states only
once the manager is initialised on its thread (the groups are its attached property, whose
accessor initialises the class), and hello world's templates have none.

The manager's static constructor now states the two functions the mappers call
(`state_mappers::states_in_use`); before that no mapper is installed, which is what happened
anyway, as no element can have groups. The mappers name nothing of the manager. `ircut.py
--edges` predicted 74 kB; the classes behind the manager made it more:

| `samples/HelloWorld`, macOS | 4.27 | after | Change |
|---|---:|---:|---:|
| release, stripped | 18,461,208 bytes | 17,897,688 bytes | -563,520 bytes (-3.1 %) |
| release, `__TEXT,__text` | 14,473,576 bytes | 14,017,584 bytes | -455,992 bytes (-3.2 %) |
| Class initialisers linked | 150 | 123 | -27 |
| `dist`, file | 15,834,272 bytes | 15,368,416 bytes | -465,856 bytes (-2.9 %) |
| `dist`, `__TEXT,__text` | 12,933,984 bytes | 12,535,144 bytes | -398,840 bytes (-3.1 %) |

The classes that left: the visual state manager, the storyboard and timeline, the double,
color, point and object animations and their key frames (plain, easing and spline), the
easing functions, the adaptive and state triggers, the content page and the page.

Test: `the_manager_is_named_by_the_mappers_once_an_element_has_groups`
(`visual_state/state_mapper_tests.rs`, on a thread of its own).

### 4.29 The tool tips are followed from the initialisation of their class (#612)

The tool tip service, which the application creates at start-up as upstream does, subscribed to
`ToolTip.ServiceEnabled` and `ToolTip.Tip`; the static constructor of the top-level subscribed to
`ToolTip.ServiceEnabled`; and the help text of an automation peer read `ToolTip.Tip`. An accessor
of an attached property initialises its owner, so every application initialised the tool tip
class at start-up and linked it, the popup it opens and the automation peers of both. A control
has a tip only once the class is initialised on its thread: the tip is the class's attached
property.

The class's static constructor now subscribes the services made before it and the top-level (in
the order of before: the services, then the top-level), and states what the service does with
tool tips on raw input and on an update for the control under the pointer, and how others read
a tip (`tool_tip::tip_if_any`). Before that the service has no tip control and nothing to do; a
service made later subscribes at once.

| `samples/HelloWorld`, macOS | 4.28 | after | Change |
|---|---:|---:|---:|
| release, stripped | 17,897,688 bytes | 17,758,584 bytes | -139,104 bytes (-0.8 %) |
| release, `__TEXT,__text` | 14,017,584 bytes | 13,895,200 bytes | -122,384 bytes (-0.9 %) |
| Class initialisers linked | 123 | 120 | -3 (the tool tip and the automation peers of the tool tip and the popup) |
| `dist`, file | 15,368,416 bytes | 15,268,688 bytes | -99,728 bytes (-0.6 %) |
| `dist`, `__TEXT,__text` | 12,535,144 bytes | 12,438,468 bytes | -96,676 bytes (-0.8 %) |

Without the automation peer's read, the first step alone gave 17 kB: one reader of the property
is enough to keep the class. With sections 4.25 to 4.28, hello world is 13.5 % smaller than main
in release (20,529,288 bytes) and 12.5 % in `dist` (17,446,112 bytes).

Tests: the 395 tool tip, top-level and automation tests of `ferroui-controls`, each on a thread of
its own, so each goes through the service made before the class's initialisation.

The catalog and the WinUI gallery show tool tips and keep the class; they grow by the stated
functions (release: the catalog +15.8 kB, the gallery -0.9 kB).

### 4.30 The declarative applications (#612, #570)

The same trace on the applications of the declarative layer, at section 4.29 (release, macOS):

- **`hello-world-builders` against the XAML hello world.** 17,856,464 against 17,758,584 bytes
  stripped (+97,880 bytes), 118 against 120 class initialisers (the XAML application has its
  `App` and `MainWindow` classes). The difference is the declarative layer itself: `ferroui_view`
  80 kB (the reactive runtime, mounting and the builders) and the generic code it instantiates
  in `alloc`, `std` and `hashbrown`, about 40 kB. The builders link no class, no unit of the
  theme and no part of the framework that the XAML version does not: there is nothing of the
  framework to cut there.
- **`samples/TodoMvc`.** 22,221,960 bytes stripped, 18,598,960 in `dist`, 189
  class initialisers. Most of what it links beyond hello world are its controls and their units
  of the theme (the text box with the menu flyout of its context menu, the check box, the grid,
  the scroll bars) and units of the WinUI theme (reveal and acrylic brushes, theme shadows, the
  lights); those belong to theme trimming. One root is outside the theme:

**The automation peer of an items control read `ListBox.Scroll`.** `ItemsControlAutomationPeer`
looked for the element that scrolls the items with `get_direct_value(ListBox::scroll_property())`;
the accessor initialises the list box class, so every application with an items control linked
the list box and its virtualizing panel. In TodoMvc the items control is the presenter of the
menu flyout of the text box's context menu. The peer now reads the element from the list box
itself (`downcast_ref::<ListBox>().and_then(ListBox::scroll)`, the getter the property is
registered with); for an items control of another class the property is not registered, and the
read panicked (`Property 'ListBox.Scroll' not registered on 'ItemsControl'`, the new test run on
the code before the change): the peer now finds no element to scroll.

| `samples/TodoMvc`, macOS | 4.29 | after | Change |
|---|---:|---:|---:|
| release, stripped | 22,221,960 bytes | 22,133,560 bytes | -88,400 bytes (-0.4 %) |
| release, `__TEXT,__text` | 17,549,496 bytes | 17,458,504 bytes | -90,992 bytes (-0.5 %) |
| Class initialisers linked | 189 | 187 | -2 (the list box, the virtualizing stack panel) |
| `dist`, file | 18,598,960 bytes | 18,499,472 bytes | -99,488 bytes (-0.5 %) |
| `dist`, `__TEXT,__text` | 15,232,428 bytes | 15,154,576 bytes | -77,852 bytes (-0.5 %) |

Hello world, the catalog and the WinUI gallery are unchanged (they have no items control, or
use the list box).

Test: `the_peer_of_an_items_control_scrolls_with_the_element_of_a_list_box_only`
(`automation/peers/items_automation_peer_tests.rs`).

### 4.31 One property store per storage type (#986)

The property store was compiled once for every value type of a styled property:
`EffectiveValue<T>` (its write, `set_and_raise_core`, 1.2 to 2.8 kB a copy), the typed paths of
`ValueStore`, the immediate value entries, about 6 kB for each of the 157 value types of the
builders hello world (section 5.6).

**The change.** `StyledValue` (declared in `ferroui-system`, re-exported by `ferroui-base`) names
the type the store keeps a value type as, its storage type, and the two conversions:

- every enumeration declared with `ferro_markup_enum!` (or `styled_enum!`) is kept as one
  `EnumValue`, its numeric value; the macro lists the members, and the conversions are a `match`
  each way, which does not compile when a variant is missing;
- an `Option<T>` is kept as an `Option` of the storage type of `T`;
- every other type (handles `Ref<T>`, sets of flags, `ElementRef<T>`, `Rc<dyn ..>`, the other
  structures) is its own storage type (`styled_value!(Type)` where the type is declared).

Two forms were measured and left out after their gates: handles kept as `Ref<FerroObject>` (the
checked downcast of every read of a handle, +45 % instructions for the read of a handle, and the
conversion of a change notification; it saved 0.11 MB, 19 handle types in one store) and points,
sizes, vectors, thicknesses, rectangles and corner radii kept as `[f64; 2]` and `[f64; 4]` (13.5
kB for +2.7 to 3.7 % instructions in the reads of inherited values, the moves of a line and the
start of the tiles).

The store is compiled per storage type: a read is `T::from_storage` of the stored value, a write
`T::into_storage` and the store's write. What a property hands out still holds its value type: a
boxed value, a binding value, a setter value and a change notification (a storage type that
other types share converts the two values back through the routes of the property, one call
where a value changed; a member of an enumeration is handed out as the static member the macro
lists, `StyledValue::MEMBERS`, with no call). The metadata the store reads is the typed metadata
itself for a type that is its own storage type; for the others a copy made once, with the
default converted and a coercion callback wrapped. The typed API of `StyledProperty<T>` and its
routes stay per value type.

The first part alone, on the `main` of that time:

| Release, macOS ARM64 | Before | After |
|---|---:|---:|
| `hello-world-builders` stripped | 20,610,240 B | 20,463,376 B (-0.71 %) |
| `hello-world-builders` `__TEXT,__text` | 16,336,672 B | 16,213,900 B |
| `hello-world-builders` Rust code in families of two or more instances | 7.00 of 11.60 MB (60.3 %) | 6.84 of 11.49 MB (59.6 %) |
| `hello-world` (XAML) stripped | 20,529,096 B | 20,381,928 B (-0.72 %) |
| `hello-world` (XAML) `__TEXT,__text` | 16,256,708 B | 16,134,144 B |

The first form (handles shared too, `try_set_value_typed` through the untyped route) was
20,310,896 B: the handles, 0.11 MB, and the typed route of `try_set_value_typed`
(`route_take_value`, 40.7 kB, which moves the value instead of copying it) are the difference.

`scripts/generic_instances.py`, the families of the store in the builders hello world (instances,
kB, measured with handles shared; with handles their own storage type the engine families have
116 instances instead of 97):

| Family | Before | After |
|---|---:|---:|
| `EffectiveValue<T>::set_and_raise_core` | 202, 318.3 | 125, 206.1 |
| `ValueStore::set_value` | 201, 114.9 | 115, 59.2 |
| `ValueStore::get_base_value` | 169, 99.8 | 99, 56.7 |
| `EffectiveValue<T>::new` | 157, 78.6 | 97, 45.5 |
| `raise_unset`, `apply_entry`, `notify_value_changed`, `notify_base_value_changed` | 157 each, 252.0 | 97 each, 163.3 |
| `ValueStore::create_effective_value` | 157, 38.8 | 89, 27.5 |
| `ImmediateValueEntry<T>::try_get_value` | 201, 34.6 | 126, 23.1 |
| New: `route_with_values`, the storage metadata (`storage_copy`) | | 76, 30.8; 137, 24.9 |

157 value types reach the store through 116 storage types. What stays per value type is what
handles a `T` itself: the routes of `StyledProperty<T>` (about 3.6 kB a type), the typed
`ValueStore::get_value` and `inherited_or_default` (their default value comes from the typed
metadata), the class registrations of handles. A storage-typed default (the cache of the single
default and the metadata of the store kept beside the typed metadata) would move the reads of a
default to the storage type as well: the next step, about 1.2 kB for each value type that shares
a storage type.

Breaking: the value type of a styled or attached property implements `StyledValue`
(`styled_value!(Type)` for a type of an application, `styled_enum!` for an enumeration without
markup metadata); `StyledProperty<T>` and `AttachedProperty<T>` read and write values only where
`T: StyledValue`, and so does `FerroObject::try_set_value_typed`, which is inlined into its caller.

Tests: the conversions (`styled_value` tests of `ferroui-system` and `ferroui-base`), and every
test of the property store, which now runs on the shared storage type for its enumerations.

**The parts that follow** (one stack, each a pull request of its own):

- *The routes shared, a codec per value type* (#997): one implementation of the routes of a
  styled and an attached property for every value type (`StyledRoutes`), with what depends on the
  value type in `StyledCodec`, implemented by `StyledProperty<T>` (the effective value, the coerced
  default, the default boxed, the metadata, validation, the copy into the storage type, boxing, the
  values of a notification, data validation, binding values). The untyped paths (markup, bindings,
  setters, resources, the C ABI) read and write the store through its untyped interface; the typed
  paths are unchanged. The routes of `StyledProperty<T>` (157 copies of about 3.6 kB in the
  builders hello world) are one, but for the untyped write and read of a value (below).
- *Why the untyped write and read stay typed*: the first form of #997 also shared the untyped
  write, read and binding write. Its gate (base b5e58185d) found the untyped set of a number
  +36 %, of an enumeration +41 %, of a structure +36 %, the read of an enumeration +19 % and the
  binding write +14 to 21 % (instructions). Three forms were measured against the base
  (`property_subsystem::UntypedRoutes`, own binaries, instructions of an operation), the first
  two kept on the branch `size/property-routes-shared`:

  | Form | Set: enumeration, structure, others | Read: enumeration, others | Binding write: enumeration, structure | Builders hello world |
  |---|---|---|---|---:|
  | Shared, with fixes (the type asked once, no marker check for a typed property, the value given to the effective value directly, the read boxed in place) | +14.2, +7.8, +0.1 to 0.9 % | +16.5, +1.7 to 2.9 % | +9.3, +1.9 % | about +50 kB |
  | Shared, the write and read of an enumeration typed | +7.8, +8.4, +0.5 to 1.4 % | +7.4, +2.1 to 3.3 % | +8.1, +2.3 % | +115 kB |
  | Typed in the codec (`StyledCodec::set_value`, `set_current_value`, `get_value_boxed`, `set_local_boxed`), reached in one call | +2.7, +0.5, -0.04 to +0.6 % | +1.6, -1.3 to +0.6 % | -1.2, +0.6 % | the routes of main, in the codec |

  The rest of an untyped write of a shared route (a call into the codec, the downcast it
  repeats, the static members of the notification) is 40 to 50 instructions on an operation of
  about 600, over the tolerance of the gate (2 %). The write and read of a value of the value
  type are therefore what the typed routes were, in the codec, and `FerroObject::get_value_untyped`,
  `set_value_untyped` and the write of an untyped binding call the codec directly; the markers,
  the conversion of a value of another type and the other routes stay shared. Part of the +2.7 %
  of the set of an enumeration is the shared storage of the enumeration (its typed write,
  `ControlWrite.enum_changed`, is +1.5 %).
- *The conversion of an untyped value shared*: a value of another type is converted, copied into
  a box of its own through the codec and the temporary released before the write, as the typed
  routes did (`StyledCodec::set_converted`, 157 instances, 54 kB, is gone).
- *The failures compiled once*: the panics of the direct accessors, of the registry look-up of a
  direct property and of the registration of a styled property are cold functions compiled once,
  and the setter of a direct property is called from one place.

Two lines of the gate of the first part were fixed in it: the read of an inherited value converts
the stored value where it reads it (as main did), `TextBlock::set_font_size` is pinned as a call
of its own (inlined into a caller, the caller copied the text block it had just made,
`trees::Text.create_and_measure`), and the storage metadata of an enumeration is held as what it
is, so that the store reads it without a call through a vtable. The rest of
`ControlWrite.enum_style_priority_set_and_dispose` (+1.7 % instructions) is the static member
looked up for the two values of a change and of an unset, and the storage metadata of a new
effective value.

The whole stack as merged (#989, #1010, #1013, #1015), from one run of `perf.yml` (44991194138):
`2f22d5a22` against the commit before it, `938fccd18`, on macOS ARM64. The sizes are in MB
(10^6 bytes) with two decimals, as the run prints them, so a difference can be off by 0.01. A
`dist` executable is already stripped.

| Release, MB | Stripped, before | After | Change | `__text`, before | After | Change |
|---|---:|---:|---:|---:|---:|---:|
| `hello_window` | 14.99 | 14.71 | -0.28 (-1.9 %) | 11.83 | 11.60 | -0.23 (-1.9 %) |
| `hello-world` | 16.71 | 16.43 | -0.28 (-1.7 %) | 13.10 | 12.84 | -0.26 (-2.0 %) |
| `hello-world-component-host` | 17.45 | 17.12 | -0.33 (-1.9 %) | 13.68 | 13.41 | -0.27 (-2.0 %) |
| `hello-world-builders` | 17.36 | 17.04 | -0.32 (-1.8 %) | 13.62 | 13.34 | -0.28 (-2.1 %) |
| `hello-world-macros` | 17.36 | 17.04 | -0.32 (-1.8 %) | 13.62 | 13.34 | -0.28 (-2.1 %) |
| `hello-world-hooks` | 17.34 | 17.04 | -0.30 (-1.7 %) | 13.61 | 13.34 | -0.27 (-2.0 %) |
| `winui-theme-gallery` | 33.08 | 32.24 | -0.84 (-2.5 %) | 26.00 | 25.26 | -0.74 (-2.8 %) |
| `control-catalog-desktop` | 73.99 | 72.63 | -1.36 (-1.8 %) | 54.93 | 53.77 | -1.16 (-2.1 %) |

| Dist, MB | Stripped, before | After | Change | `__text`, before | After | Change |
|---|---:|---:|---:|---:|---:|---:|
| `hello_window` | 13.10 | 12.89 | -0.21 (-1.6 %) | 10.80 | 10.59 | -0.21 (-1.9 %) |
| `hello-world` | 14.35 | 14.12 | -0.23 (-1.6 %) | 11.77 | 11.55 | -0.22 (-1.9 %) |
| `hello-world-component-host` | 14.88 | 14.64 | -0.24 (-1.6 %) | 12.23 | 12.00 | -0.23 (-1.9 %) |
| `hello-world-builders` | 14.82 | 14.57 | -0.25 (-1.7 %) | 12.17 | 11.94 | -0.23 (-1.9 %) |
| `hello-world-macros` | 14.82 | 14.57 | -0.25 (-1.7 %) | 12.17 | 11.94 | -0.23 (-1.9 %) |
| `hello-world-hooks` | 14.80 | 14.57 | -0.23 (-1.6 %) | 12.17 | 11.94 | -0.23 (-1.9 %) |
| `winui-theme-gallery` | 26.12 | 25.56 | -0.56 (-2.1 %) | 21.30 | 20.74 | -0.56 (-2.6 %) |
| `control-catalog-desktop` | 60.04 | 59.14 | -0.90 (-1.5 %) | 46.14 | 45.29 | -0.85 (-1.8 %) |

### 4.32 The rows of the theme tables, by kind (#855)

Counted on `fcac7548c` from the checked-in generated themes. The rows an application keeps are
those reachable in the generated code from the runs of the units in its `theme_parts.txt`, so they
are a count of the source and not of the linked file. The gallery keeps the whole WinUI theme.

**The WinUI theme, by kind.**

| Kind | Rows | Packed | Bytes a row | Bytes |
|---|---:|---|---:|---:|
| Resource alias | 3,865 | all | 18 | 69,570 |
| Literal brush | 766 | all | 14 | 10,724 |
| Dynamic brush | 761 | all | 18 | 13,698 |
| Static brush | 338 | all | 18 | 6,084 |
| Value, `f64` | 496 | none | 32 | 15,872 |
| Value, `[f64; 4]` | 508 | none | 56 | 28,448 |
| Value, `u32` | 435 | none | 32 | 13,920 |
| Value, text | 69 | none | 40 | 2,760 |
| Style member, setter | 3,581 | none | 56 | 200,536 |
| Style member, nested style | 1,579 | none | 56 | 88,424 |
| Style member, target type | 301 | none | 56 | 16,856 |
| Style member, based on | 138 | none | 56 | 7,728 |
| Selector step | 3,268 | none | 24 | 78,432 |
| Resource choice | 615 | none | 72 | 44,280 |
| Template binding | 1,351 | none | 24 | 32,424 |
| Dynamic resource binding | 438 | none | 32 | 14,016 |

The four packed kinds are 5,730 rows: 100,076 bytes of records, 23,280 of table headers and
102,833 of string pools. The twelve kinds that are not packed are 12,779 rows and 543,696 bytes.
The other themes have 1,417 packed and 5,216 other rows (Fluent, 211,576 bytes), 5,681 and 11,953
(macOS, 499,136 bytes), and 70 and 3,878 (Simple, 146,880 bytes). The sizes of the rows that are
not packed are those measured when this work was proposed, except `ValueRow<u32>`, `ValueRow<&str>`,
`DynamicResourceRow` and `ResourceChoice`, which follow from their fields.

**The most a packed form could save.** A ceiling, not an estimate of a result: every field fits 16
bits, every string is already in a pool at no cost, one pool of values, functions and types for the
whole set (a trimmed application needs one per unit, which costs more), no code to read the
records, and 1.45 bytes of rebase information saved for each pointer (the ratio measured on the
entry tables of #852). Bytes, and the share of the `dist` file:

| Kind | Hello world | TodoMvc | Gallery | Catalog |
|---|---:|---:|---:|---:|
| Value rows | 13,069 (0.091 %) | 20,423 (0.113 %) | 41,844 (0.091 %) | 41,844 (0.069 %) |
| Style members | 1,246 (0.009 %) | 44,808 (0.249 %) | 266,005 (0.581 %) | 266,005 (0.441 %) |
| Selector steps | 41 (0.000 %) | 12,805 (0.071 %) | 67,868 (0.148 %) | 67,868 (0.112 %) |
| Resource choices | 707 (0.005 %) | 17,662 (0.098 %) | 36,850 (0.080 %) | 36,850 (0.061 %) |
| Template bindings | 57 (0.000 %) | 3,118 (0.017 %) | 23,394 (0.051 %) | 23,394 (0.039 %) |
| Dynamic bindings | 81 (0.001 %) | 1,903 (0.011 %) | 10,517 (0.023 %) | 10,517 (0.017 %) |
| All | 15,201 (0.106 %) | 100,718 (0.559 %) | 446,478 (0.975 %) | 446,478 (0.740 %) |

A packed table of value rows also has a header of 48 bytes where a slice has none, which takes the
ceiling of the value rows to 11,629 bytes in hello world, 16,391 in TodoMvc and 29,844 in the
gallery and the catalog.

**Each kind.**

- Resource aliases and the three brushes: packed.
- Value rows: worth an experiment first. They are most of what a small application could save,
  need no pool of functions, and can follow the form of the packed tables.
- Style members: worth an experiment only after the value rows. They have the largest ceiling in
  large applications, but need a tagged record, pools of functions and types for each unit so that
  trimming still works, and a reader on the path of theme construction.
- Selector steps: left as they are, unless the style members are packed, since they are read with
  them.
- Resource choices, template bindings and dynamic bindings: left as they are. Their ceilings are
  at most 0.1 % of any of the four files before the cost of a reader.

**What a decision needs.** The stripped file and its sections for each pair, on one toolchain, in
hello world and one larger application, since a form that shrinks one section can grow the file;
the code of the reader; and the time of theme construction and first templates. Timed start-up
lines can move with the amount of static data alone (#1069), so a change of this kind needs its
timing read against a base measured in the same batch.

### 4.33 The platform support of the code editor is linked with the editor (PR 1057)

The first part of the code editor stack extends the macOS backend for the editor: VoiceOver reads
and selects the characters, lines and styles of the editor's text, and the clipboard exchanges the
editor's application formats with browsers through Chromium's web custom format map. Both were
compiled into every application. The vtable of `IFrnAutomationPeer` keeps the 18
`TextProvider_*` methods whatever the application uses, and the Objective-C classes of
`ferro_native_osx` are linked whole (`+whole-archive`), so a provider hook alone could not drop
them.

- **The `text-editor` feature of `ferroui-native`.** With it, `build.rs` defines `FRN_TEXT_EDITOR`
  for the Objective-C sources, which compiles the text range methods of `FrnAccessibilityElement`
  (`accessibilityStringForRange:` and the others, the text area role of a multi-line editor, the
  value of a text with ranges and the selected text notification), and `frn_automation_peer.rs`
  compiles the `TextProvider_*` methods behind them, with their span arrays and styled runs.
  Without it the element answers as it did before PR 1057 (no text ranges), and the
  `TextProvider_*` methods of the peer answer with nothing; native code never calls them. The IDL,
  the vtable order and the C ABI header are the same in both modes. `ferroui-edit` depends on
  `ferroui-native` (macOS) with the feature, so cargo turns it on for every application that links
  the editor; `ferroui-desktop` forwards it as `text-editor` for an application with span
  operations of its own.
- **The Chromium map on macOS.** The feature `chromium-clipboard-map` of `ferroui-native` (which
  forwards to the feature of `ferroui-base`; `ferroui-edit` turns it on) compiles the code that
  publishes and reads the map, the item cache it needs, and in `clipboard.mm`
  (`FRN_WEB_CUSTOM_FORMATS`) the web custom pasteboard types and the checks of a pasteboard that
  changes while it is read. Without it the clipboard is main's code.
- **The origin of committed text on macOS.** The tag of an input method's commit (`FrnView.mm`,
  `FrnTextInputDispatch.h`, `IFrnTextInputMethodEvents`) is part of the `text-editor` feature;
  without it every commit is a text input event, as on main (964 bytes of `dist` `__text`).
- **No new virtual on `Control`.** The automation target of the editor's text area is a resolver the
  editor registers (`ControlAutomationPeer::register_automation_target`), not a method of the
  vtable of every control class (0 bytes; the virtual was part of the +3,580 bytes below).
- **Text sinks.** Only the drawing context implements `draw_rounded_rectangle` of
  `ITextDrawingSink`; the geometry sink and the selection sink of rich text take its square default.
- **`IStorageFile::write_with_async`** is a method of `dyn IStorageFile`, not a default method of
  the trait: the default body was in the vtable of every storage file. A provider that commits a
  write itself (the browser) implements `write_committed_async`.
- **Routed events.** The out-of-line construction of a routed event (`create_inner_core`, an
  `#[inline(never)]` registration) made the `dist` hello world 9.8 kB larger and is not kept; the
  registration is the one of main.

Measured on macOS (arm64), hello world, `__text` in bytes, against the base of PR 1057:

| Build | Base (`336498e69`) | PR 1057 before (`abe39736e`) | PR 1057 with these changes |
|---|---:|---:|---:|
| `release` | 12,929,012 | 12,966,476 (+37,464) | 12,942,008 (+12,996) |
| `dist` | 11,754,192 | +34,624 in the size run of CI | 11,757,772 (+3,580) |

Against main `8af335b50` (macOS arm64, 2026-11-27), after the review of the stack:

| Build | main | PR 1057 | Change |
|---|---:|---:|---:|
| `release` `__text` | 11,777,428 | 11,765,844 | -11,584 |
| `dist` `__text` | 10,896,084 | 10,896,888 | +804 |
| `dist` file | 13,267,936 | 13,267,952 | +16 |

Of the +804 bytes, 288 are the minimum line height of the text formatter
(`TextParagraphProperties::minimum_line_height`, its key in the layout cache and the padding of a
line) and 292 the rounded rectangle of `ITextDrawingSink`. The clipboard (1,744 bytes before it
became a feature), the input method tag (964 bytes before), the automation resolver and the popup
opt-in add nothing.

In `dist` the rest is code PR 1057 adds to paths every application runs: the value of a value
provider as bytes and a length, the bounds checks of the pasteboard, the tag of input method
commits and the rounded labels of the text drawing sink. In `release` (thin link-time
optimisation over 16 code generation units) most of the remaining difference is in functions
whose source PR 1057 does not change (`simplify_dirty_rects`, the pixel loops of the effect
brush, the generic sort and hash helpers): the partition of the code moved, which `dist` (one
unit, fat link-time optimisation) does not show.

### 4.34 Bounded reflection is the default of the tables of types (#1489, #851)

The tables of types (section 4.6) register every class, markup type, markup assembly and value
type of every crate of the framework at start-up, and with them every default constructor
(section 4.15). A live descriptor points at constructors, accessors, converters and other
descriptors, so the tables keep every control: 12.56 MB of hello world in the review of #858.
Only what loads arbitrary markup needs all of them. #851 counted who turns them on and why, and
#890 measured a switch that leaves them out (`--cfg ferroui_bounded_reflection`): the themed
windows of the start-up gate, which link the tables through a dev-dependency without using them,
went from 40.49 to 37.89 MB in `release` (-2.60 MB, -6.4 %) with start-up within the noise.
#1489 makes that the default of `type-tables`.

**Three modes.**

| Mode | Built with | Found by name | Created by reflection |
|---|---|---|---|
| Compiled only | neither feature (hello world, todo-mvc, the WinUI gallery, the catalog) | what the application registered or used | what code registered (`TypeInfo::register_constructor`) |
| Bounded reflection, the default | `ferroui-base/type-tables` | the same | the same |
| Full reflection, the opt-out | `ferroui-base/full-reflection` (implied by `full-themes`) | every type of every crate the application registers | every class with a parameterless `new` |

In the bounded mode `TypeInfo::register_table`, `MarkupType::register_table`,
`MarkupAssembly::register_table` and `ValueTypes::register_table` do nothing, a `TypeInfo` keeps
no default constructor, and value types register on first use (#566), exactly as without the
feature. `type-tables` states that a crate looks types up by name; it no longer decides what the
binary keeps. A type is in the bounded set when:
- the application registered it: `TypeInfo::register_all`, `MarkupType::register_all`,
  `MarkupAssembly::register`, and `TypeInfo::register_constructor` for a class it creates by
  reflection; the `register_types()` of an application registers its own types this way, in
  every mode;
- the application used it: a class registers itself by name when it is initialised (its first
  instance, its first property, a type check that initialises it), with its markup metadata.

**What an application may still look up by name.**
- **Markup.** Compiled markup resolves every type at build time against the type models of its
  dependencies, the default XML namespace included, so a built-in type needs no xmlns prefix and
  no table. The classes a reflection-binding path names (`$parent[TextBox]`,
  `(DataValidationErrors.HasErrors)`) are carried by the namespace table of the document (section
  4.6). The run-time XAML loader parses documents nobody compiled and finds any type by name: it
  enables `full-themes`, and with it full reflection. So does everything that links it (hot
  reload, the designer, `ferroui-view` with `xaml`, the catalog with `runtime-markup`).
- **Bindings.** A path finds its members on the markup metadata of the value's own type
  (`TypeInfo::markup` of the class and its bases), which comes with the class: no table. An
  attached segment `(Owner.Property)` of a compiled document is resolved by the compiler; written
  as text at run time, its owner must be in the bounded set.
- **x:Bind.** Compiled to typed accessors; nothing is looked up by name.
- **Behaviors.** Plain properties, methods and events by name on a value come from the metadata
  of the value's type, routed events from the registry of the owner class: no table. The owner of
  an attached property named by text (`ChangePropertyAction.PropertyName="(Grid.Row)"`) must be in
  the bounded set; it nearly always is, as the target sits in a panel of that class.
- **Storyboards.** The owner of `Storyboard.TargetProperty="(Grid.Row)"`, the same.
- **Reflection of the catalog and the designer.** The catalog registers its own pages, view models
  and converters with `register_all` in every mode; its run-time markup, hot reload and F12 tools
  are features that bring full reflection. The designer, designer support, DevTools, Inspect,
  Diagnostics and hot reload enable `full-themes`.
- **The C ABI.** Its full mode (the feature `type-tables` of `ferroui-capi`) enables
  `full-reflection`; its by-use mode (docs/c-abi.md, section 16) is unchanged.

**How a type outside the bounded set is reported.** Never as a silent miss:
- `ferroui_base::TypeNotFound` is the error of a lookup by name that found nothing. Its message
  names the type and, in the bounded mode, says that the build uses bounded reflection, how to
  register the type (`TypeInfo::register_all`) and that `full-reflection` opts out, with this
  section; with full reflection it says that no registered crate declares the type.
  `TypeInfo::FULL_REFLECTION` tells code which mode it is in.
- The behaviors (`PropertyHelper`): reading, writing or animating `(Owner.Name)` whose owner is
  not a known type fails with `TypeNotFound` in the bounded mode, where the reference returns
  false for a property it cannot find. With full reflection the result is the reference's.
- Storyboards: a property path whose owner is not a known type fails with `TypeNotFound` (and the
  path), not with "no property".
- A class created by reflection without a constructor: `TypeInfo::create_instance` returns
  `None`, and the frame's `NavigationError::MissingConstructor` names `PageType::of` and
  `full-reflection`.
- `TypeInfo::find` and `TypeInfo::find_by_name` keep their `Option`, as the API of the 0.x
  releases; the callers above turn a miss into the error.

**The opt-out.** An application that finds by name types of the framework it neither registers
nor uses (a plug-in host, a scripting bridge, its own loader of documents) enables full
reflection:

```toml
ferroui-base = { version = "0.7", features = ["full-reflection"] }
```

`--cfg ferroui_bounded_reflection` (in `RUSTFLAGS`) still forces the bounded mode where a crate
enables `full-reflection`: for measuring what the tables cost an application that links a tool
without using it, and for running a test suite in the bounded mode.

**The gates that decide the default.**
1. Size: hello world, todo-mvc, the WinUI theme gallery and the catalog, `dist` and `release`,
   `__text` and the stripped file, with Vello (no Skia), before and after; no growth. Then the
   applications the change reaches: the behaviors gallery (bounded through the behaviors) and
   the themed window under the cfg.
2. Start-up: paired, `dist`, judged on the first frame drawn (the median and its 95 % interval
   within +2 %), with "Window opened" reported: hello_window, Simple, Fluent and the catalog, 20
   rounds and 60 more where needed. Start-up must not get slower.
3. Tests: `ferroui-base`, `ferroui-markup-xaml`, `ferroui-controls`, the run-time XAML loader and
   the behaviors' interactivity, each in the default mode and in the bounded mode (the cfg).
   Under the cfg a suite may fail only where it looks types of the framework up by name by design
   (the run-time loader); every such failure is listed.
4. Behaviour: every built-in feature works in XAML without an xmlns prefix: compiled markup does
   not depend on the mode, and the run-time loader keeps full reflection.

**Results** (macOS arm64, main `0562a0be4` against this change, same toolchain and flags on each
side). The applications of the first gate enable neither feature; the few bytes are the error
path of property paths and the message of `MissingConstructor`:

| Vello, no Skia | `dist` `__text` | `dist` file | `release` `__text` | `release` file, stripped |
|---|---:|---:|---:|---:|
| hello world | 12,850,964 -> 12,850,976 (+12) | 16,039,680 (0) | 15,130,324 (0) | 18,945,064 (0) |
| todo-mvc | 15,683,752 -> 15,683,780 (+28) | 19,504,304 (0) | 18,904,732 -> 18,904,716 (-16) | 23,456,600 (0) |
| WinUI theme gallery | 22,091,868 -> 22,091,896 (+28) | 27,613,328 (0) | 27,755,024 (0) | 34,304,648 (0) |
| control catalog | 51,939,496 -> 51,939,804 (+308) | 69,277,520 -> 69,277,536 (+16) | 62,338,156 -> 62,335,084 (-3,072) | 82,479,416 (0) |

Where the change acts, through the behaviors (`ferroui-xaml-interactivity` enables `type-tables`),
the tables of the framework go:

| Behaviors gallery, `dist`, Skia | main | bounded reflection | Change |
|---|---:|---:|---:|
| `__text` | 34,590,728 | 26,698,348 | -7,892,380 (-22.8 %) |
| file | 44,399,888 | 34,632,608 | -9,767,280 (-22.0 %) |

The gallery starts, draws and exits with the same log on both sides.

Tests, in the default mode and with `--cfg ferroui_bounded_reflection` (which forces the bounded
mode where `full-themes` turns full reflection on):

| Suite | Default | Bounded (forced) |
|---|---:|---:|
| `ferroui-base` (`type-tables` / `full-reflection`) | 5,598 / 5,598 passed | 5,598 passed |
| `ferroui-xaml-interactivity` | 123 passed | 121 passed, 2 failed |
| `ferroui-controls` | 6,086 passed | 6,068 passed, 18 failed |
| `ferroui-markup-xaml` | 319 passed | 310 passed, 9 failed |
| run-time XAML loader | 527 passed | 480 passed, 47 failed |

Every failure under the forced cfg is a test that looks types of the framework up by name or creates
a class by reflection by design, which is what full reflection is for:
- the tables themselves: a crate's types and assembly found by namespace and name after its
  `register_types()`, or a name the compiler did not resolve that falls back to them (interactivity 2,
  controls 13, markup 7);
- creation by reflection: four frame tests navigate to a page from its runtime type and get
  `MissingConstructor`, whose message names `full-reflection`;
- value-type forms the tables register at start-up and a compiled application registers on first
  use (#566): the property-defaults snapshot prints value types by their registered names, and two
  markup tests box a nullable brush no property of the test uses (the same as in an application
  without the tables today);
- the run-time XAML loader and the emitter (47): they find every type by name, and keep full
  reflection through `full-themes`.

The new tests of the bounded mode (an unknown owner reported as `TypeNotFound` in the behaviors and
in a storyboard path, a used owner found) pass in both modes.

Start-up (gate 2) is still to be measured.

## 5. What an executable is made of

### 5.1 Sections (macOS, release, unstripped)

| Section | Catalog, baseline | Catalog, after | Gallery, baseline | Gallery, after |
|---|---:|---:|---:|---:|
| Machine code (`__text`) | 110.56 | 87.49 | 55.47 | 49.38 |
| Read-only data (`__TEXT,__const`: embedded files, tables) | 26.90 | 26.72 | 1.78 | 1.78 |
| Unwind tables (`__eh_frame`, `__unwind_info`) and landing pads (`__gcc_except_tab`) | 25.65 | 20.97 | 13.00 | 12.02 |
| Other data (`__DATA_CONST`, `__DATA`) | 5.29 | 4.86 | 2.93 | 2.93 |
| Symbol table and strings (`__LINKEDIT`; removed by stripping) | 51.46 | 45.94 | 28.16 | 28.05 |

### 5.2 By origin (macOS, release, after the change; code and named data)

| Origin | Catalog | Gallery |
|---|---:|---:|
| `ferroui_base` (object model, property system, bindings, styling, layout, compositor, text) | 41.39 | 25.63 |
| Embedded files and other private constants (the 24 MB of pictures and fonts of the catalog) | 30.00 | 3.49 |
| `core`, `alloc`, `std`, `hashbrown` (instances for the types of the framework: closures, drop glue, collections) | 19.64 | 11.86 |
| C, C++ and Objective-C (Skia, HarfBuzz, the native macOS backend) | 11.64 | 8.37 |
| `control_catalog` (its compiled pages and its code) | 10.85 | |
| `ferroui_themes_winui` | 6.36 | 6.36 |
| `ferroui_controls` | 4.07 | 3.45 |
| The TreeDataGrid, its demo and the colour picker | 4.16 | |
| `ferroui_markup_xaml` (the runtime library of compiled markup) | 1.22 | 0.33 |

### 5.3 What dominates, and why

- **The property system, instantiated per value type.** The largest generic families are the
  typed entries of the property store: `BindingEntry<T>::set_value` (771 instances in the catalog of
  the baseline, 1.7 MB), `EffectiveValue<T>` (coerce, set, dispose; 771 instances each, 0.8 to 1.0 MB each),
  `StyledProperty<T>` routes, `ValueStore` methods, and the closures of the value type registry and
  the class vtables (`FnOnce::call_once`, 27,607 instances, 3.2 MB). Each distinct type of a
  registered property instantiates the whole typed path. Fat LTO merges identical instances across
  crates (the `dist` profile), but the instances for distinct types remain. Making them smaller
  needs a type-erased property store, which `docs/porting/desktop-performance.md` (section 4.2,
  items 10 and 11) proposes; it is a redesign of the hot path, not a setting.
  Section 4.4 moves the parts that do not depend on the value type out of these families.
- **Embedded files.** The catalog embeds its pictures (23 MB, mostly JPEG photographs), as the
  upstream catalog embeds them as resources of its assembly, and the Inter fonts (1.9 MB). They
  are already compressed; the browser host of the catalog fetches them as files instead
  (`separate-assets`, `docs/porting/browser-platform.md`, section 18).
- **Unwind tables.** The framework relies on unwinding (`catch_unwind` in the render loop and the
  dispatcher, panics of dispatcher operations re-raised in their awaiters), so `panic = "abort"` is
  not an option; the tables are about a sixth of the sections that load.
- **Skia.** The C++ of Skia, HarfBuzz and the native backend is 8 to 12 MB; the linker drops what
  is not used (no PDF back end is linked; the JPEG and PNG encoders are, because bitmaps can be
  saved).

### 5.4 Hello world by mechanism (macOS, release, after #565)

Machine code of `samples/HelloWorld` (the WinUI theme, compiled markup), 43.2 MB, from the
symbol table. Sizes are the distance to the next symbol; instances are the functions of each
family. These are the .NET mechanisms whose instances add up. The porting guide turns each into
a rule ([PORTING-GUIDE.md](porting/PORTING-GUIDE.md), "Binary size: what a port costs").

| Mechanism | Size | Instances | Where | Ticket |
|---|---:|---:|---|---|
| Compiled markup of the WinUI theme | 7.28 MB | 4,851 | `ferroui_themes_winui` | #568 |
| Closures: `FnOnce::call_once` bodies and their shims | 2.69 MB | 20,368 | registrations, callbacks, `Disposable::create` | #569 |
| Drop glue (`drop_in_place`) | 2.86 MB | 14,754 | cells, binding expressions, entries, `Rc` | #569 |
| `IObserver<T>` per value type (`UntypedObserver`, `Observer`, `DirectUntyped`, animation observers) | 1.43 MB | 2,477 | property store, bindings, animations | #576 |
| Class vtables per class and subclass (`Subclassable::build_vtable`) | 1.39 MB | 1,146 | `Control`, `StyledElement`, `Visual`, `Layoutable` | #569 |
| Property routes per value type (`PropertyRoutes` of `StyledProperty<T>`, `DirectProperty<T>`) | 1.08 MB | 5,511 | property core | #576 |
| Value entries per value type (`EffectiveValueDyn`, `IValueEntry`) | 0.76 MB | 4,025 | property store | #576 |
| `AnyValue` per value type | 0.58 MB | 12,063 | every property value type | #576 |
| Nullable operations, conversions, casts and object handles registered per type | 1.70 MB | 4,700 | value type registry | #566 |
| Change notification by name (`INotifyPropertyChanged`) | 0.47 MB | 752 | view models, controls | |
| Markup metadata closures | 0.40 MB | 1,489 | `MarkupType` members | #566 |
| Class registration and static constructors | 0.38 MB | 1,326 | `register_class` | #566 |
| `IDisposable` adapters and subscriptions | 0.34 MB | 1,451 | `AnonymousDisposable`, guards | #569 |
| CLR-style property info (`TypedClrPropertyInfo`) | 0.27 MB | 822 | binding paths | #576 |
| Routed events | 0.25 MB | 930 | `Interactive` | |
| Rx operators | 0.19 MB | 426 | `ObservableExt` | #576 |

Unwind tables and landing pads (`__eh_frame`, `__gcc_except_tab`, `__unwind_info`) are 10.3 MB on
top of the machine code (#567).

### 5.5 Hello world by mechanism on main after 0.5.0 (macOS, release, 2026-11-15)

The same executable after the changes of sections 4.5 to 4.16 (`scripts/symsize.py`, unstripped
release): the file is 31.18 MB, and 21.85 MB of it are attributed to symbols (18.65 MB of machine
code, 2.85 MB of constants).

| Origin | Size | Share |
|---|---:|---:|
| `ferroui_base` | 8.14 MB | 37.3 % |
| Skia and the other C, C++ and Objective-C code | 4.70 MB | 21.5 % |
| `core` | 1.91 MB | 8.7 % |
| Anonymous data | 1.86 MB | 8.5 % |
| `ferroui_controls` | 1.35 MB | 6.2 % |
| `ferroui_themes_winui` (the compiled markup that is left after trimming) | 0.98 MB | 4.5 % |
| `alloc` | 0.80 MB | 3.7 % |
| `std` | 0.31 MB | 1.4 % |
| `ferroui_native`, `ferroui_markup_xaml`, `ferroui_skia`, `hashbrown`, `smallvec` | 1.08 MB | 4.9 % |

The mechanisms of section 5.4 in the 400 largest families of functions (10.96 MB):

| Mechanism | Size | Instances | After #565 (section 5.4) |
|---|---:|---:|---:|
| Property code per value type: `EffectiveValue<T>`, the generic paths of `ValueStore`, the routes of `StyledProperty<T>` and `DirectProperty<T>`, `MetadataTable<T>` | 2.81 MB | 7,769 | 1.84 MB of routes and entries, counted more narrowly |
| Drop glue (`drop_in_place`, `Rc::drop_slow`) | 0.93 MB | 4,903 | 2.86 MB |
| Closures: `FnOnce::call_once` bodies and their shims | 0.76 MB | 8,606 | 2.69 MB |
| Nullable operations, conversions and casts per type | 0.55 MB | 2,542 | 1.70 MB |
| `AnyValue` per value type (`any_value_eq`, `type_id`) | 0.32 MB | 5,215 | 0.58 MB |
| Observers per value type | 0.30 MB | 435 | 1.43 MB |
| Class registration and vtables | 0.15 MB | 500 | 1.77 MB |
| `IDisposable` adapters and subscriptions | 0.14 MB | 728 | 0.34 MB |

The property code per value type is now the largest mechanism: 159 value types reach hello world,
about 18 kB of code each. Its largest families:

| Family | Size | Instances |
|---|---:|---:|
| `EffectiveValue<T>::set_and_raise_core` (1.2 to 4.0 kB a copy) | 0.44 MB | 232 |
| `ValueStore::set_value`, `get_value`, `get_base_value`, `inherited_or_default`, `create_effective_value` | 0.44 MB | 149 to 233 each |
| The routes of `StyledProperty<T>` (`route_get_value`, `route_set_value`, `route_set_current_value`, `route_set_local_value`, `route_copy_value` and nine smaller ones) | 0.60 MB | 159 each |
| `EffectiveValueDyn` of `EffectiveValue<T>` (`raise_unset`, `apply_entry`, `remove_animation_and_raise`, `boxed_value`), `new`, the two notifications | 0.42 MB | 159 each |
| `MetadataTable<T>::get` and `unregister` | 0.21 MB | 197 to 256 |

What the smallest copy of `set_and_raise_core` is made of (290 instructions): nine checks of a
borrow with their panic calls, seven places where a copy of the value is dropped, and the handling
of a coerced value, which every copy carries though few properties have a coercion callback.
`MetadataTable<T>::unregister` is reached only through the route of
`FerroPropertyRegistry::unregister_by_module`, which no application calls, and is kept alive by the
property's table of routes.

Section 4.17 took the handling of a coerced value out of the set of every value type and the copy
of the previous value out of every set. What is left of this mechanism is thin typed code in many
small functions (the routes, the entries, the generic paths of `ValueStore`), 159 times: less of it
needs either fewer value types reaching an application, which is what the trimming of sections 4.11
to 4.16 does, or one untyped core under the typed surface, which is a redesign of the property
store and not a step.

### 5.6 Generic instances by family (#986, 2026-11-20)

`scripts/generic_instances.py` reads a link map or an unstripped binary and groups the symbols of
one generic function (one path, different instance hashes in the legacy mangling) into a family;
a family of two or more instances is generic code. Counted on the builders hello world (release,
unstripped, a build of 2026-11-18) and on the statically linked C hello world over the whole
framework (`samples/CApi/gauge.c`, release, `-Wl,-dead_strip`, the tables of every type, #976):

| | Rust code | In families of 2+ instances | Share |
|---|---:|---:|---:|
| `hello-world-builders` | 10.61 MB | 6.31 MB | 59.5 % |
| `gauge.c`, static, every type | 24.95 MB | 14.57 MB | 58.4 % |

By crate (hello world): `ferroui_base` 3.97 of 6.14 MB generic, `core` 1.28 of 1.55, `alloc` 0.38
of 0.39, `hashbrown` 0.17 of 0.17, `ferroui_controls` 0.05 of 0.76 (its classes are not generic).

The largest families of the hello world:

| Family | Instances | Size |
|---|---:|---:|
| Closures: `FnOnce::call_once` and its vtable shims | 4,449 + 1,334 | 0.61 MB |
| Property code per value type (`set_and_raise_core`, `ValueStore::set_value`/`get_value`/`get_base_value`/`inherited_or_default`, the `StyledProperty<T>` routes, `EffectiveValue<T>` entries), 129 to 175 value types | about 2,000 | about 1.5 MB |
| `AnyValue::any_value_eq` and `Any::type_id` per type | 1,113 + 3,223 | 0.26 MB |
| `nullable_operation` per value type | 380 | 0.16 MB |
| `Rc::drop_slow` | 554 | 0.13 MB |
| Value conversions (`TypedConvert` conversion and cast adapters) | 455 + 218 | 0.13 MB |
| Animation per animator type (`AnimationInstance<A>`, its observer and interpolation) | 28 each | about 0.17 MB |
| `hashbrown::RawTable::reserve_rehash` | 85 | 0.12 MB |
| Stable sorts (`quicksort`, `drift::sort`) | 37 each | 0.11 MB |
| `LocalKey::with` | 109 | 0.05 MB |

With every type registered (the C program) the same families grow with the number of types:
closures 25,107 instances (1.80 MB), the property code about 297 value types (more than 3 MB),
`any_value_eq` 2,855 instances (0.51 MB), `nullable_operation` 1,110 (0.47 MB), typed binding
expressions 120 instances of about ten functions (0.6 MB).

The candidates of #986, in the order of the count: the property code per value type (the untyped
core of section 5.5), closures (generic over a closure only on hot paths), the per-type
`AnyValue`/`nullable_operation`/conversion functions (made only for the types that need them),
animation per animator type, and the `core`/`alloc` generics (one sort and one table per element
size). Each step is measured by size and by the local gate (section 8.4); the shared setter and
handler functions of the builders (#956) are the example of a step left out: 40 to 50 kB for
+3.9 % instructions on a re-run.

**Generic code in `release` and `dist` (#1001).** From `perf.yml` run 45004519904, the property
store stack as merged (`2f22d5a22`) against the commit before it (`938fccd18`), macOS ARM64. Sizes
are of the symbols, in MiB (2^20 bytes); the `dist` executables were linked again with symbols.

| | Profile | Rust before | After | In families of 2+, before | After |
|---|---|---:|---:|---:|---:|
| `hello-world-builders` | `release` | 9.06 | 8.80 | 5.16 (56.9 %) | 4.90 (55.7 %) |
| `hello-world-builders` | `dist` | 7.66 | 7.44 | 4.09 (53.3 %) | 3.85 (51.8 %) |
| `control-catalog-desktop` | `release` | 48.43 | 47.32 | 28.16 (58.2 %) | 27.00 (57.1 %) |
| `control-catalog-desktop` | `dist` | 39.95 | 39.14 | 21.71 (54.4 %) | 20.84 (53.3 %) |

The runners' toolchain mangles with v0, so these counts use the reader of v0 names added in #1033.
They agree with the binary: Rust and other code add up to the symbols, and the symbols of the
`dist` executables cover their `__text`. Between 1.4 and 3.6 % of the Rust functions have a v0 name
the reader does not parse. Those count as families of one, so the shares are lower bounds.

Of the size the stack saves in `release`, 66 to 82 % ships in `dist` (section 4.31, the same two
commits). Why the rest does not has not been measured.

**LLVM IR lines per family (#1001).** Unoptimised IR (`-C no-prepopulate-passes`), `release`, one
codegen unit per crate, of `ferroui-base`, `ferroui-controls`, `ferroui-markup-xaml` and
`ferroui-themes-winui` on `ae7462b47`, before the stack: 16.52 million lines in 372,978 functions.

| Family | Instances | Lines | Share |
|---|---:|---:|---:|
| `ferro_property::both_not_a_number` | 2,825 | 1,192,150 | 7.2 % |
| `drop` (the largest group) | 5,440 | 502,940 | 3.0 % |
| `call_once` | 27,012 | 282,898 | 1.7 % |
| `new` | 11,140 | 242,635 | 1.5 % |
| `set_and_raise_core` | 395 | 219,693 | 1.3 % |
| `nullable_operation` | 1,099 | 196,483 | 1.2 % |

How much of `both_not_a_number` survives optimisation, and what it costs in compile time, has not
been measured.

**Identical code folding by platform (#1001).** No default was changed.

| Platform | Folding today | Measured | Run, commit |
|---|---|---|---|
| Windows x86-64 | On: rustc passes `/OPT:REF,ICF` | What it saves in `dist`: hello world 1.57 MB (5.7 %), catalog 3.29 MB (4.5 %) | 44889928913, `707791323` |
| Linux x86-64, lld | None | `dist`: `--icf=safe` -0.6 % (hello world), -0.2 % (catalog); `--icf=all` -2.7 %, -2.1 % | 44889928913, `707791323` |
| Android arm64, lld | None | `dist`, catalog library: `--icf=safe` 0 bytes; `--icf=all` -1,711,872 bytes (-2.26 %), `.text` -2.67 % | 45004519904, `2f22d5a22` |
| macOS ARM64, ld64 | Its default deduplication | `dist` with `-no_deduplicate` has the same size | 44859088556, 44889928913 |
| iOS simulator | As macOS: the two `dist` link lines have the same options for folding | Not measured, since those options match. The device target was not read | 45004519904, `2f22d5a22` |
| Browser | Already on: `duplicate-function-elimination` runs in both `wasm-opt` commands of the link | Catalog as linked: 38.60 MB, 13.86 MB gzip, 9.29 MB brotli | 45004519904, `2f22d5a22` |

`hb_font_t::has_func_set` of HarfBuzz compares callback addresses, so a folded default callback
could change a code path. Run 44907900542 on `ae7462b47` checked eight links (hello world and the
catalog; Windows `release` and `dist`, Linux `--icf=safe` and `--icf=all`): no default callback is
folded with anything. This holds for those builds, not for another compiler version.

A read of the Rust code for what compares function addresses found one explicit comparison:
`install_current_culture_provider` in FerroBoard (`fn_addr_eq`), where two identical providers
folded together would be accepted as one, with the same behaviour. No function is a map key and no
callback is removed by its address, and the compiler's lint on function pointer comparisons has no
hit in the log of the Linux workspace build.

`--icf=all` is not on, on Linux or on Android. On Linux, Skia and the other C++ code have not been
reviewed for comparisons of addresses, and start-up with it has not been measured.

Not measured or not established:

- start-up with `--icf=all` on Linux and Android;
- the C++ code other than the HarfBuzz check above, Skia included, for comparisons of addresses;
- ld64's deduplication output, which is still not shown: `-verbose_deduplicate` reaches the link
  line of `ld-1167.5`, but the log has no line about it; `ld64.lld --icf` was not tried;
- the link line of the iOS device target;
- why `--icf=safe` folds nothing on Android.

## 6. The settings applications should use

- `cargo run --profile fast-release -p <application>` to try an application with optimised code:
  the release optimisation level without link-time optimisation, so the final link takes seconds
  instead of minutes. Its executables are somewhat larger and slower than release; benchmarks use
  release, and shipping uses `dist`.
- `cargo build --profile dist` for what you ship. **Profiles do not reach an application.** Cargo
  reads the `[profile.*]` sections of the root manifest of the workspace that is built, and of no
  other: an application that depends on the framework from crates.io, from a git dependency or
  from a path into a checkout of this repository builds with its own profiles, and gets neither
  `dist`, nor the abort on panic of `release` and `dist`, nor the per-crate levels below, unless its
  own root `Cargo.toml` states them. An application in a repository of its own that has this one as
  a submodule copies every `[profile.*]` section with `scripts/apps/sync-workspace.py`
  (docs/apps.md, section 2); any other application copies them by hand:

  ```toml
  [profile.release]
  lto = "thin"
  panic = "abort"

  [profile.dist]
  inherits = "release"
  lto = "fat"
  codegen-units = 1
  strip = "symbols"
  panic = "abort"

  # Compiled theme markup runs once: the theme crates it uses at "z" (section 4.14, #581).
  [profile.dist.package.ferroui-themes-winui]
  opt-level = "z"

  [profile.dist.package.ferroui-themes-fluent]
  opt-level = "z"
  ```

  A per-crate section names a package of the dependency graph; cargo warns about one the
  application does not use, and the warning is harmless. `release-unwind` and `dist-unwind`
  (`inherits` and `panic = "unwind"`) are for a program that catches panics to carry on, such as
  a plug-in host. The `dist` build takes about four times as long as the release profile and its
  link step needs about 6 GB of memory. Keep the unstripped executable of a release if you need
  symbolised backtraces from the field (on Windows keep the PDB). The mobile packages take the
  profile as an option: `scripts/android/apk.sh --profile dist` and `scripts/ios/bundle.sh
  --profile dist`.
- To leave Skia out, use the Vello backend: depend on `ferroui-desktop` with
  `default-features = false, features = ["vello"]` (its CPU mode; `vello-hybrid` and `vello-gpu`
  add the GPU modes), and take the rest from `ferroui` with `default-features = false`, since its
  `desktop` feature means Skia. `use_platform_detect()` then selects Vello and HarfBuzz (#306).
  An application on `ferroui-view` takes its features `vello`, `vello-hybrid` or `vello-gpu`
  instead of `desktop`. The ten applications of the size measurements have the same features
  (`--no-default-features --features vello-gpu`; `winui-gallery` takes `--features vello-gpu`),
  and the `backend` input of `perf.yml` (`vello-gpu`) measures them in that build.
- Depend only on the themes the application uses. A theme declared in a document, or registered in
  `register_types()`, is linked; a theme that is not named is not.
- Keep theme trimming on (the default, section 4.11), leave the developer tools and the run-time
  loader out of the shipped build (they keep every unit), and
  name in `theme-roots` the controls and keys whose names the application builds at run time.
- Keep `panic = "abort"` in `release` and `dist` (section 4.7): no path of the framework relies on
  catching a panic; a panic runs the panic hook (install one for crash reports) and ends the
  process.
- `opt-level = "s"` for the whole program makes it about 15 % smaller still and costs about 19 % of
  processor time in layout and rendering (`docs/porting/desktop-performance.md`, section 4.1); it is
  not set by default. The browser profile uses it, with level 3 for the hot crates, because a
  WebAssembly module is downloaded.
- An application that has its pictures and fonts on disk instead of in the executable can register
  them with the asset loader at start (as the browser host of the catalog does).

### 6.1 Compact native builds

`dist-compact` is the size-first shipping profile. It inherits fat LTO, stripping and the
panic policy of `dist` and uses LLVM's `z` optimisation level throughout the Rust code. Use
`dist` when layout and rendering throughput take priority.

On glibc Linux, a deployment with glibc 2.36 or later and a linker that supports
`-z pack-relative-relocs` can also pack the position-independent executable's relative
relocations. The packed table encodes where the loader must adjust addresses, including many
addresses used by vtables and static descriptors. GNU-compatible linkers add the
`GLIBC_ABI_DT_RELR` dependency to declare this runtime requirement. Use the same linker
flag with `--profile dist` for the relocation-only saving.

```sh
for sample in hello-world control-catalog-desktop; do
    cargo rustc --locked --profile dist-compact -p "$sample" --bin "$sample" -- \
        -C link-arg=-Wl,-z,pack-relative-relocs
done
```

The resulting executables are in `target/dist-compact`. Build the samples individually for
size comparisons. Building both in one Cargo invocation can unify features across the two
dependency graphs. Compare against a separate `cargo build --locked --profile dist -p <sample>`
for each executable. Report the stripped file bytes and the sizes of `.text`, `.rela.dyn`, and
`.relr.dyn` with `size -A` so packed relocations and machine-code savings are visible.

With both builds in `target`, use the same display and alternate launches of the two profiles:

```sh
xvfb-run -a python3 scripts/perf-report.py --no-build \
    --application hello-world --application control-catalog-desktop \
    --profile dist-compact --baseline-profile dist --baseline-target target
```

#### Linux x86-64 measurements

These are separate default-feature Skia builds on Debian 13 (glibc 2.41), at
`d5114f772` plus the build tooling. They use stable Rust 1.100.1 (LLVM 23.1.5).
For the relocation comparison, lld relinks the same object files and the
resulting executables are stripped with GNU `strip`. The compact rows use the
documented `dist-compact` build. The compact timing trials used the same
optimisation settings by setting `CARGO_PROFILE_DIST_OPT_LEVEL=z` on `dist`.
Their `.text` sizes matched the named profile. Both Catalog configurations
used the same system libraries, including
ICU 76.1 for FerroBoard and the fallback native media and camera bridges.

| HelloWorld build | File bytes | `.text` bytes | `.rela.dyn` + `.relr.dyn` bytes |
|---|---:|---:|---:|
| `dist` | 21,860,136 | 15,940,258 | 1,325,520 |
| `dist` with packed relocations | 20,560,792 | 15,940,258 | 26,000 |
| `dist` with packed relocations and safe ICF | 20,409,656 | 15,854,722 | 25,608 |
| `dist-compact` with packed relocations | 16,332,504 | 11,324,034 | 26,208 |

Relocation packing saves 5.9% of the file. With compact code generation the total
saving is 25.3% of the file and 29.0% of its machine code. All four builds captured
pixel-identical 400 × 240 frames and closed under Xvfb.

| ControlCatalog build | File bytes | `.text` bytes | `.rela.dyn` + `.relr.dyn` bytes |
|---|---:|---:|---:|
| `dist` | 85,904,448 | 55,042,546 | 7,769,184 |
| `dist` with packed relocations | 78,224,304 | 55,042,546 | 88,872 |
| `dist` with packed relocations and safe ICF | 78,073,264 | 54,957,042 | 88,472 |
| `dist-compact` with packed relocations | 57,325,520 | 32,974,610 | 88,064 |

Relocation packing saves 8.9% of the Catalog executable. Compact code generation and
packing together save 33.3% of the file and 40.1% of its machine code. All four builds
visited Buttons, TextBox and Buttons in order and closed under Xvfb. The
composed Buttons and TextBox screenshots matched pixel-for-pixel between
`dist` and the compact timing build. The first two snapshots made with the
immediate renderer each differed by 48 pixels. In an Xvfb session with a D-Bus
session bus and `GSETTINGS_BACKEND=memory`, `dist` and the named `dist-compact`
build visited all 141 pages in the same order and closed.

`readelf` shows 54,672 relative relocations in the HelloWorld baseline and
323,133 in ControlCatalog. Of these, 40,845 and 234,085 respectively point from
`.data.rel.ro` into `.text`. These are addresses stored in relocated static
data such as vtables and descriptors. RELR packs the relocation locations and
retains their address adjustments at load time.

The table gives time to first frame in milliseconds (median and range) from seven warm
launches of each build, alternated with its baseline. Both comparisons use an Xvfb display
and a shared writable font and graphics cache.

| Comparison | Sample | `dist` | Candidate |
|---|---|---:|---:|
| Compact with packed relocations | HelloWorld | 188 (117–240) | 238 (131–390) |
| Compact with packed relocations | ControlCatalog | 355 (332–685) | 314 (215–504) |
| Packed relocations alone | HelloWorld | 164 (91–489) | 159 (112–240) |
| Packed relocations alone | ControlCatalog | 338 (253–647) | 293 (211–622) |

Two comparisons of the compact profile registered a HelloWorld first-frame regression of
about 27%, with overlapping ranges. The relocation-only comparison passed the runner's 15%
first-frame tolerance in both applications. These launches measure startup. Steady-state
layout and rendering throughput require separate benchmarks.

##### Binding throughput

The two-way typed `i32` binding probes link against the Base crate artifacts
from the two Catalog builds. Each arm uses the corresponding optimisation level
and fat LTO. The propagation driver warms up four million updates and measures
one million in each direction. The lifecycle driver measures 10,000 retargets
and 10,000 attach/dispose cycles. The table shows median nanoseconds per operation
and the range over eleven alternating runs. [Propagation driver](../scripts/themes/compact-spike/binding_bench.rs) · [Warm-up](../scripts/perf/typed-binding-size/warm_probe.py) · [Lifecycle driver](../scripts/perf/typed-binding-size/lifecycle.rs)

| Operation | `dist` | Compact |
|---|---:|---:|
| Model to property | 63 (59–80) | 113 (105–127) |
| Property to model | 93 (88–97) | 161 (152–186) |
| Retarget data context | 145 (139–186) | 310 (281–337) |
| Attach and dispose | 358 (336–448) | 622 (570–744) |

Both builds passed the typed binding assertions with identical allocation
counts and a 192-byte binding expression. The propagation loops performed zero
allocations. These measurements cover the binding and property paths exercised
by the probes.

A separate nine-run trial swapped the optimisation level of the driver and
the Base dependency graph independently. Keeping the Base graph at level 3
recovered most of the throughput even when the driver used `z`.

| Base dependency graph | Driver | Model to property (ns) | Property to model (ns) |
|---|---|---:|---:|
| `3` | `3` | 65 (59–71) | 96 (89–102) |
| `3` | `z` | 66 (59–103) | 107 (86–136) |
| `z` | `3` | 105 (93–124) | 139 (126–173) |
| `z` | `z` | 115 (106–126) | 164 (150–183) |

##### Compact builds with the Base crate at opt-level 3

Cargo can optimise `ferroui-base` for speed while using the compact settings
for the rest of the Rust dependency graph. This is the command used for the
measurement, with packed relative relocations enabled.

```sh
for sample in hello-world control-catalog-desktop; do
    CARGO_TARGET_DIR=target/compact-base-speed CARGO_PROFILE_DIST_OPT_LEVEL=z \
        cargo --config 'profile.dist.package.ferroui-base.opt-level=3' rustc \
        --locked --profile dist -p "$sample" --bin "$sample" -- \
        -C link-arg=-Wl,-z,pack-relative-relocs
done
```

In HelloWorld's Base bitcode before full LTO, the compact build marked all
91,366 definitions `minsize`. With the Base override, 261 of 49,344 definitions
carried the attribute.

| Compact with Base at `3` and packed relocations | File bytes | `.text` bytes | File saving from `dist` |
|---|---:|---:|---:|
| HelloWorld | 18,246,552 | 13,323,442 | 16.5% |
| ControlCatalog | 61,311,984 | 36,749,010 | 28.6% |

HelloWorld drew the same screenshot as `dist`. ControlCatalog visited all 141
pages in the same order as `dist` and closed. In nine alternating warm
HelloWorld launches per build, median time to first frame went from 90 ms
(79–266 ms) in `dist` to 115 ms (87–143 ms) with the override. In the same
comparison for ControlCatalog, it went from 261 ms (203–568 ms) to 275 ms
(187–664 ms).

In another eleven-run comparison, the same binding probes linked against the
Catalog build's speed-optimised Base crate and its size-optimised dependencies.
The table gives median nanoseconds per operation and the observed range.

| Operation | `dist` | Compact | Compact with Base at `3` |
|---|---:|---:|---:|
| Model to property | 67 (59–72) | 116 (106–129) | 65 (61–97) |
| Property to model | 99 (90–115) | 164 (150–179) | 94 (87–105) |
| Retarget data context | 146 (137–161) | 309 (295–340) | 163 (146–193) |
| Attach and dispose | 343 (318–545) | 654 (586–817) | 344 (334–428) |

All three variants passed the assertions and kept the same allocation counts.

##### Final fat LTO at opt-level 3

Add `-Copt-level=3` after `--` in the Base override command to use the speed
pipeline for the final crate and fat LTO. Cargo supplies the same input
libraries as in the Base override build. The final compiler invocation changes
the optimisation of the binary crate and the linked module.

| Packed HelloWorld build | File bytes | `.text` bytes | First frame in ms |
|---|---:|---:|---:|
| `dist` | 20,560,792 | 15,940,258 | 94.4 (86.0–143.1) |
| Compact with Base at `3` | 18,246,552 | 13,323,442 | 104.2 (85.4–131.4) |
| Compact with Base and final fat LTO at `3` | 18,428,344 | 13,490,418 | 96.8 (84.6–134.5) |

The final fat-LTO speed build saved 15.7% of the original `dist` file and drew
the same screenshot. The timings are medians and ranges from sixteen shuffled
rounds on one Xvfb display. Each round launched every build once with a shared
writable graphics cache. The median time from the after-setup marker to the
first frame was 16.5–16.7 ms for these three builds. For the final fat-LTO speed
build, the median paired first-frame change from packed `dist` was +2.3%, with
a 95% bootstrap interval of −6.0% to +12.0%.

| Packed ControlCatalog build | File bytes | `.text` bytes | First frame in ms |
|---|---:|---:|---:|
| `dist` | 78,224,304 | 55,042,546 | 179.2 (151.1–316.5) |
| Compact with Base at `3` | 61,311,984 | 36,749,010 | 200.9 (167.4–267.3) |
| Compact with Base and final fat LTO at `3` | 61,618,160 | 37,027,842 | 197.3 (166.0–285.4) |

ControlCatalog with final fat LTO at level 3 was 28.3% smaller than the original
`dist` executable and completed the same 141-page tour. In twelve shuffled
rounds, the median paired first-frame change from packed `dist` was +7.4%, with
a 95% bootstrap interval of −6.6% to +26.6%.

##### Generic families in the baseline

The unstripped baseline has 4.86 MiB in Rust families with at least two instances,
48.4% of the Rust text attributed by `scripts/generic_instances.py`. The largest
families include `FnOnce::call_once` (539 KiB), drop glue (320 KiB), nullable operations
(111 KiB), and `AnyValue::any_value_eq` (87 KiB). The binary has 125 named class
initialisation symbols. That is a symbol-table count, with initialisers inlined
away by LLVM outside the count.

ControlCatalog has 21.86 MiB in such families (46.3% of attributed Rust text).
`ferroui_base` accounts for 8.95 MiB and `core` for 6.99 MiB. The latter includes
`FnOnce::call_once` (3.48 MiB across 12,299 instances) and its vtable shims
(692 KiB across 4,662 instances). The report attributes those cross-crate
shim families to the trait's defining crate. Earlier reports assigned the
entire family to the crate of its last receiver. Other large families include
drop glue (1.01 MiB across 5,718), nullable operations (495 KiB across 1,521)
and `AnyValue::any_value_eq` (375 KiB across 3,994). The grouping uses named
symbols and includes padding to the next symbol.

#### x86 machine outlining

On stable Rust 1.100.1, the x86 machine outliner extracts repeated instruction
sequences after register allocation. The final Cargo invocation can enable it
without changing the optimisation level of the input libraries.

```sh
for sample in hello-world control-catalog-desktop; do
    cargo rustc --locked --profile dist -p "$sample" --bin "$sample" -- \
        -Cllvm-args=-enable-machine-outliner=always \
        -Cllvm-args=-outliner-benefit-threshold=32 \
        -C link-arg=-Wl,-z,pack-relative-relocs
done
```

| Packed HelloWorld build | File bytes | `.text` bytes | `.eh_frame` + `.eh_frame_hdr` bytes | Outlined functions |
|---|---:|---:|---:|---:|
| `dist` | 20,560,792 | 15,940,258 | 2,357,468 | 0 |
| Outliner with default threshold | 19,902,552 | 14,760,482 | 2,877,220 | 18,672 |
| Outliner with 32-byte threshold | 19,778,584 | 15,097,506 | 2,417,140 | 2,205 |

At the default threshold, the two unwind sections added about 28 bytes per
outlined function. The 32-byte minimum estimated saving admitted fewer
candidates and saved a further 123,968 file bytes. Both outlined builds drew
the same screenshot. In the sixteen-round fat-LTO comparison, the default
outliner's first frame took a median of 99.4 ms (84.6–142.4 ms) against
94.4 ms (86.0–143.1 ms) for packed `dist`.

| Packed ControlCatalog build | File bytes | `.text` bytes | `.eh_frame` + `.eh_frame_hdr` bytes | Outlined functions |
|---|---:|---:|---:|---:|
| `dist` | 78,224,304 | 55,042,546 | 7,874,452 | 0 |
| Outliner with 32-byte threshold | 73,119,664 | 49,679,666 | 8,131,380 | 9,696 |

The threshold saved a further 5,104,640 file bytes (6.5%) and 5,362,880 bytes
of machine code (9.7%) over packed `dist`. The build completed the same 141-page
tour. In the same twelve-round Catalog startup comparison, the outlined build's
median first frame was 222.6 ms (164.5–321.1 ms) against 179.2 ms (151.1–316.5 ms)
for the packed control. The median paired change was +7.7%, with a 95% bootstrap
interval of −0.6% to +40.6%.

The isolated Catalog binding probes used thirteen shuffled rounds to compare
the outlining settings and the final fat-LTO tuning. The table gives median
nanoseconds per operation and the observed range.

| Operation | `dist` | Compact with Base and final fat LTO at `3` | Outliner with default threshold | Outliner with 32-byte threshold |
|---|---:|---:|---:|---:|
| Model to property | 61 (59–68) | 61 (59–67) | 131 (128–142) | 80 (79–103) |
| Property to model | 90 (88–103) | 93 (88–105) | 178 (175–186) | 113 (112–158) |
| Retarget data context | 148 (138–501) | 148 (137–178) | 318 (301–417) | 201 (190–239) |
| Attach and dispose | 332 (320–825) | 315 (301–369) | 592 (567–648) | 428 (404–613) |

Both unconditional outlining presets increased the cost of the binding updates.
All four variants passed the assertions and kept the same allocation counts.

The pinned nightly also accepts
`-Cllvm-args=-enable-machine-outliner=conservative-pgo`. The mode selects blocks
with cold profile counts and functions marked `cold`. The HelloWorld comparison
reused the same instrumentation profile and `-pgso=true` settings in both builds
and packed their relocations. The outliner build also used the 32-byte threshold.

| Packed nightly HelloWorld build | File bytes | `.text` bytes | Outlined functions | First frame in ms |
|---|---:|---:|---:|---:|
| PGSO | 21,898,592 | 17,062,402 | 0 | 104.1 (88.9–174.1) |
| PGSO with conservative outlining | 21,155,232 | 16,258,498 | 2,257 | 112.7 (82.5–167.9) |

Conservative outlining saved 743,360 file bytes (3.4%) and 803,904 `.text`
bytes (4.7%) against the matched PGSO build. Both executables drew the same
screenshot. In these ten shuffled Xvfb rounds, packed stable `dist` had a
median first frame of 117.4 ms (82.6–209.0 ms). With the unconditional stable
outliner and the 32-byte threshold it was 112.6 ms (81.2–180.8 ms). The median
paired first-frame change was +13.5% for stable outlining and +8.7% for
conservative outlining against PGSO. Their 95% bootstrap intervals were
−22.2% to +36.5% and −20.6% to +33.0% respectively.

#### Parameterised function merging

LLVM's `global-merge-func` can turn functions with the same structure and different
call targets or literal call arguments into small wrappers and parameterised bodies.
In LLVM 23.1.5 the pass can parameterise constants used by loads, stores, calls and
invokes. Differences in arithmetic or branch operands can still prevent the match.

```sh
python3 scripts/perf/global_merge_probe.py
```

In the probe, each of 32 functions calls a distinct external callback, and each
has a different literal call argument. On the same Linux toolchain:

| LLVM passes | Executable `.text` bytes | Parameterised bodies in the Rust object |
|---|---:|---:|
| Default | 9,493 | 0 |
| `global-merge-func` | 9,877 | 32 |
| `global-merge-func,mergefunc` | 2,065 | 1 |

All variants print the same result. Safe ICF alone leaves all 32 bodies in this
probe. Running the exact IR merge immediately after parameterisation shares the
body without enabling address-insensitive ICF in the linker. The probe measures a
deliberately favourable family.

On the real `dist` HelloWorld build, passing `-C passes=global-merge-func,mergefunc`
to the final Cargo target produced a stripped binary with the same SHA-256 as the
packed-relocation baseline and zero `.Tgm` symbols. Rust registers the extra passes
at the optimizer-last extension point. The whole-program experiment needs the
full-LTO extension point.

The same final-target flags in `dist` ControlCatalog produced 20 `.Tgm` symbols,
including drop glue, `FnOnce` shims and `Debug` formatting. Compared with
`dist` with packed relocations, the file went from 78,224,304 to 78,084,752
bytes (−0.18%) and `.text` from 55,042,546 to 54,923,314 bytes (−0.22%). The
build passed the Buttons, TextBox and Buttons smoke tour under Xvfb.

With the 2026-12-03 nightly (LLVM 23.1.6), the parameterisation-only variant
also produces 2,065 bytes of `.text` and one body. Forcing
`-Zmerge-functions=disabled` on that variant brings back the 32 bodies.

The experimental `FerroUIColdMerge` plugin runs parameterisation at the
full-LTO extension point. It uses instrumentation profiles and block frequencies
to protect hot and unprofiled functions. Its exact merge considers only the
new parameterised bodies. [Plugin build and training commands](../toolchain/llvm-cold-merge/README.md)

HelloWorld was trained on three Xvfb launches through drawing and timed exit.
Both builds below used the same profile data, the pinned nightly and
`-Cllvm-args=-pgso=true`. Relative relocations use the ordinary ELF table in
both builds.

| Profiled HelloWorld build | File bytes after GNU `strip` | `.text` bytes | `.Tgm` symbols |
|---|---:|---:|---:|
| Nightly `dist` with PGSO | 23,214,768 | 17,062,402 | — |
| With `FerroUIColdMerge` | 22,675,248 | 16,529,346 | 2,381 |
| With `FerroUIProfileSize` | 22,914,832 | 16,589,938 | 0 |
| With both passes | 22,398,992 | 16,099,570 | 2,082 |

The plugin marked 31,296 functions as cold candidates and protected 2,632.
LLVM's IR verifier passed, and both executables captured the same 400 × 240
frame and closed. The plugin saved 539,520 file bytes (2.32%) and 533,056
machine-code bytes (3.12%) against this profiled baseline. In nine alternating
warm launches per build, the median time to first frame was 111 ms (76–253 ms)
for the control and 110 ms (83–168 ms) with the plugin.

`FerroUIProfileSize` marks cold functions with LLVM's `optsize` and `minsize`
attributes at the start of full LTO, before the inliner. It annotated 139,442
functions in this trial. The result saved 299,936 file bytes (1.29%) and
472,464 machine-code bytes (2.77%), passed LLVM's verifier and produced a
pixel-identical first frame. Together the passes saved 815,776 file bytes
(3.51%) and 962,832 machine-code bytes (5.64%). The combined build passed the
same checks. In two alternating-launch comparisons, with nine and eleven
warm launches per build, the median first frame went from 163 to 186 ms
(+14.0%) and from 123 to 143 ms (+16.4%) respectively. The ranges overlapped
in both trials.

On the pinned nightly, `-Cllvm-args=-enable-machine-outliner=always` schedules
the x86 machine outliner, and a standalone `-Cllvm-args=-ir-outliner` build
ran successfully. The profile-guided IR comparisons above used the default
outliner settings.

An explicit IR outliner at the end of full LTO was also tested on the same
profiled HelloWorld. It marked the profiled hot and unprofiled functions
`NoOutline` before calling LLVM's outliner. LLVM's verifier rejected the
first build because an outlined helper passed a parameter to
`llvm.threadlocal.address`, which requires a global. Repeating the same
compiler invocation with `-Cllvm-args=-no-ir-sim-intrinsics` passed the
verifier and matched the original screenshot. The file decreased from
21,898,592 to 21,826,848 bytes, with `.text` down 120,704 bytes and
`.eh_frame` up 41,208 bytes.

On the same profiled HelloWorld inputs, a tighter final-LTO inlining budget
(`-inline-threshold=50`, `-inlinehint-threshold=90` and
`-inline-cold-callsite-threshold=0`) decreased `.text` by 17,280 bytes.
The complete file was 21,895,520 bytes, a saving of 3,072 bytes.

##### Integer and address operands

The LLVM 23.1.6 parameteriser shares constants in loads, stores and permitted
calls. This [experimental patch](../toolchain/llvm-cold-merge/experiments/integer-operands.patch)
also allows integer constants in arithmetic, comparisons and non-struct GEP
indices. Both analysis and transformation use the same operand predicate.
The existing cold-function guard and exact body comparison still apply.

`scripts/perf/global_merge_probe.py --cold-plugin PATH --operands offsets`
uses 32 instances that read different addresses in a patterned array.
`--operands arithmetic` varies an integer operand while using the same
addresses and call targets. In each fixture the stock pass produced zero
shared bodies, and the extension produced one. LLVM's verifier passed, and
the profiled builds returned the same checksum in each comparison.

HelloWorld was measured on `736982740`, using the same nightly, the same
instrumentation profile and the same packed-relocation link for all three
builds. The experimental LLVM code was built as a private copy of the
parameteriser in the plugin, with the bundled LLVM library kept intact.

| HelloWorld `dist` with PGO, PGSO and RELR | Stripped file bytes | `.text` bytes |
|---|---:|---:|
| Without a plugin | 21,898,592 | 17,062,402 |
| Stock cold merge | 21,359,072 | 16,529,346 |
| Cold merge with integer and address operands | 21,247,968 | 16,410,178 |

Both plugins classified 31,296 functions as cold and protected 2,632.
The extension saved 111,104 file bytes (0.52%) over the stock plugin.
The extended build matched the baseline's 400 × 240 screenshot. This
measurement establishes a size difference and screenshot equality. Startup
and binding throughput remain separate performance gates.

#### Nightly virtual-function elimination

The 2026-12-03 nightly (`1.102.0-nightly`, `064405c5f`) traps on Linux x86-64 with
its prebuilt standard library when fat LTO and `-Zvirtual-function-elimination`
are enabled for this trait-object program. Stable 1.100.1 and the same nightly
with fat LTO alone both print `7`.

```rust
trait Value {
    fn get(&self) -> u64;
}

struct Seven;

impl Value for Seven {
    fn get(&self) -> u64 {
        7
    }
}

fn main() {
    let value = std::hint::black_box(&Seven as &dyn Value);
    println!("{}", value.get());
}
```

Save it as `vfe.rs` and compare the two executions:

```sh
rustc +nightly-2026-12-03 -O -Clto=fat vfe.rs -o ordinary
./ordinary
rustc +nightly-2026-12-03 -O -Clto=fat -Zvirtual-function-elimination vfe.rs -o vfe
./vfe
```

The VFE executable exits with `SIGILL` (132), also with `-Cpanic=abort`. In the
optimised IR, the standard-library startup vtable has null call targets in the
VFE build. The program prints `7` when the standard library is rebuilt with the
same VFE settings. Put the program in a Cargo binary with `lto = "fat"`,
`codegen-units = 1` and `panic = "abort"` in its release profile, install
the pinned nightly's `rust-src` component, and build:

```sh
RUSTFLAGS="-Clto=fat -Cembed-bitcode=yes -Zvirtual-function-elimination" \
    cargo +nightly-2026-12-03 build --release -Zbuild-std=std,panic_abort \
    --target x86_64-unknown-linux-gnu
```

The compiler rejects `-Cllvm-args=-wholeprogramdevirt`. The pass name
`-Cpasses=wholeprogramdevirt` is accepted. Rust's VFE works on Rust trait tables.
FerroUI's class tables need their own liveness proof. In particular,
attached-property lookup can require a class initializer without constructing
the owner (section 4.25).

For a matched application comparison, build `hello-world` with `--profile dist`
on the pinned nightly. Rebuild `std,panic_abort` for both builds and set
`-Clto=fat -Cembed-bitcode=yes -Clink-arg=-Wl,-z,pack-relative-relocs` in
`RUSTFLAGS`. Append `-Zvirtual-function-elimination` for the VFE build.

| HelloWorld with rebuilt std | File bytes | `.text` bytes | `.data.rel.ro` bytes |
|---|---:|---:|---:|
| Fat LTO | 20,474,664 | 15,853,392 | 782,640 |
| Fat LTO and VFE | 22,513,608 | 17,391,536 | 933,728 |

Both builds produced the same 400 × 240 pixels and closed normally. VFE grew
the file by 2,038,944 bytes (9.96%) and `.text` by 1,538,144 bytes (9.70%)
under this configuration.

#### x86-64 ELF unwind records

`python3 scripts/perf/elf_unwind_census.py PATH` matches unwind frame
records (FDEs) to function symbol ranges in the unstripped executable.
`.eh_frame_hdr` indexes the records by code address. The counts below are
from default-feature Skia `dist` builds with `panic = "abort"`.

| Executable and revision | FDEs | `.eh_frame` bytes | `.eh_frame_hdr` bytes | FDE bytes attributed to Rust |
|---|---:|---:|---:|---:|
| HelloWorld, `main` at `3f44f0b02` | 44,017 | 2,005,728 | 352,148 | 1,347,248 |
| ControlCatalog.Desktop, `main` at `3f44f0b02` | 143,146 | 6,729,776 | 1,145,180 | 6,056,396 |
| ControlCatalog.Desktop, earlier `d5114f772` comparison | 143,137 | 6,729,344 | 1,145,108 | 6,055,964 |

FerroUI.Base accounts for 760,520 of the Rust-attributed FDE bytes in
HelloWorld and 2,803,548 in the earlier Catalog. The remaining records
include native libraries and functions without a Rust symbol name.

A Rust 1.100.1 fixture that formats a string kept its 56-byte `.eh_frame`
under `-Cforce-unwind-tables=no`. The flag removed the LLVM `uwtable`
attribute, and the function still had a Rust exception personality.
LLVM's DWARF emitter also checks the personality when deciding which
records to emit. A nightly build with `-Cllvm-args=-gsframe` added a 63-byte
`.sframe` alongside the existing 56-byte `.eh_frame`.

In the linked HelloWorld, 570 adjacent FDE pairs use the same
personality-free CIE and have no instructions other than padding. Their
redundant records and indexes occupy up to 15,964 bytes. The earlier Catalog
has 2,023 such pairs occupying up to 56,648 bytes. Including gaps of at most
15 bytes raises those ceilings to 196,736 and 586,508 bytes respectively.
That larger estimate would require proving each gap is padding or retaining
the original unwind behavior there. These are counts from the existing
files and leave their unwind data intact.

##### Coalescing unwind records

`scripts/perf/compact_elf_unwind.py` is an opt-in post-link step for the
Linux x86-64 ELF layout of these builds. It coalesces up to eight adjacent
frames with the same personality-free CIE. At each function entry it restores
the original initial rules. The linker fills short gaps between functions
with trap instructions. When a group spans such a gap, its return address
is explicitly undefined there. The compactor retains separate records for
exception handlers and keeps their personality and LSDA addresses.

The script preserves code addresses, checks the bytes of the other loaded
sections and verifies the decoded unwind rules over every original code
range. It keeps the original program headers, including GNU RELRO. A trial
using GNU objcopy to move the unwind section lost the GNU RELRO header, which
the program-header comparison caught.

| Default-feature `dist` on `3f44f0b02` | Before, stripped bytes | After, stripped bytes | Frame records before and after |
|---|---:|---:|---:|
| HelloWorld | 21,866,376 | 21,280,648 | 44,017 → 14,234 |
| ControlCatalog.Desktop | 85,912,864 | 84,004,128 | 143,146 → 46,650 |

These are paired copies of the same linked executables. The savings are
585,728 bytes (2.68%) and 1,908,736 bytes (2.22%). HelloWorld's 400 × 240
screenshot matched the original. ControlCatalog completed the same 141-page
tour. The C++ fixture captured the same 1,024 named calls and caught the same
exception after running all 25 destructors in both binaries.

| First frame on Xvfb | Main median | Compacted median | Median paired change (95% interval) |
|---|---:|---:|---:|
| HelloWorld | 90.8 ms | 93.2 ms | +1.3% (−6.9% to +7.8%) |
| ControlCatalog.Desktop | 200.8 ms | 189.5 ms | −5.4% (−18.7% to +11.9%) |

Each comparison used 18 shuffled pairs and paused the build jobs while
sampling. Both Catalog processes used WinUI Light and Skia software rendering.
The intervals are paired bootstrap intervals and admit differences larger
than 1%. [Raw samples](../scripts/perf/elf-unwind-size-results.json)

```sh
cargo rustc --locked --profile dist -p hello-world --bin hello-world -- -Cstrip=none
python3 scripts/perf/compact_elf_unwind.py target/dist/hello-world target/dist/hello-world-unwind
strip target/dist/hello-world-unwind
python3 scripts/perf/test_compact_elf_unwind.py
```

Use the unstripped input so the compactor can check symbols within the unwind
section. The result can be stripped as usual. The compactor uses GNU readelf
for verification. The C++ fixture also uses G++ and the LLD bundled with
Rust.

#### Compact profiles and typed binding performance

On the current source, HelloWorld with `dist-compact` and RELR is
16,335,384 bytes. Coalescing unwind records gives 15,507,992 bytes and the
same screenshot. ControlCatalog with compressed TextMate syntax data is
56,673,936 bytes before unwind coalescing and 53,958,288 bytes after. It
visited all 141 pages in the same order as fresh `main`. The compactor
verified 1,391,252 unwind states and kept GNU RELRO. These builds are 5.0%
and 5.9% smaller than the previous compact minima. The binding gate uses a
separate executable with HelloWorld's Base features and the corresponding
application optimization levels.

| Base library | Final fat-LTO level | Source to target | Target to source |
|---|---:|---:|---:|
| `dist` | `3` | 63 ns | 93 ns |
| `dist` | `z` | 61 ns | 90 ns |
| `dist-compact` | `3` | 94 ns | 151 ns |
| `dist-compact` | `z` | 108 ns | 165 ns |

These are medians from 13 shuffled rounds with the concurrent build jobs
paused. Each probe warmed up with four million updates and measured one
million more per direction. The lifecycle probe observed zero allocations
in both directions on both original profiles. Retargeting took 144 ns in
`dist` and 302 ns in the pure compact profile. The final speed pipeline
alone leaves a throughput gap when Base was compiled for size.
[Binding samples](../scripts/perf/compact-binding-results.json)

#### Profile-guided BOLT layout on Linux

The BOLT 19.1.7 and 21.1.8 instrumentation trials trapped before the first
frame when the input used packed relocations. With ordinary relocations
and `--emit-relocs` on the same HelloWorld link, BOLT 21.1.8 collected a
nonempty startup profile for 4,292 of 44,025 functions. The link stripped to
21,866,376 bytes before BOLT. Profile-based function and block reordering
with cold splitting gave 27,461,408 bytes. Reusing the original text region
with `--use-old-text` gave 24,427,256 bytes. Adding `--lite=false` gave
24,427,272 bytes. The reused-text layout retains the original unwind data
alongside the rewritten tables. All three builds drew the same screenshot.

#### Bundled TextMate syntax data

The desktop grammar bundle uses Deflate for large syntax files and caches
the exact decompressed text at first lookup. The editor demo uses the
catalog's lazy registry so initial Rust highlighting loads the grammars
it needs. Language manifests, configurations and snippets still load
through their existing path. The public eager registry constructor and the
WebAssembly resource path read the original text table.

In the matched Catalog links with the original eager editor, the six large
syntax files occupied 744,134 bytes of exact source text in the baseline.
`.rodata` decreased by 662,976 bytes and the file with ordinary relocations
by 656,992 bytes. Packed relocations and coalesced unwind records gave
75,665,264 bytes in the compressed-data build, compared with 85,912,864 bytes
for fresh `dist` on `3f44f0b02`. The eager comparison isolates the encoding
change. The FerroEdit screenshot had identical pixels and the packed
executable completed the 141-page tour.

In 25 interleaved fresh processes, setting up the registry and tokenizing
the first Rust lines took a median 11.94 ms with the original eager bundle,
24.48 ms in the experiment that eagerly decoded every grammar, and 1.76 ms
with compression and lazy loading. The probe matched token ranges and scope
names for Rust, C#, JavaScript and HTML, including CSS and JavaScript inside
the HTML.
[Registry probe](../scripts/perf/textmate_registry_probe.rs) · [Timing samples](../scripts/perf/textmate-registry-results.json)

#### ControlCatalog with bytecode and a real startup profile

The stable `dist` build can use the existing `FERROUI_XAML_BACKEND=bytecode`
setting. With the grammar change and RELR it is 73,510,448 bytes. Unwind
coalescing takes it to 71,544,368 bytes and verifies 1,214,817 original unwind
states. The final executable completed the 141-page tour. The build before
unwind coalescing had nine byte-identical screenshots in common with the
native main build across Buttons, TextBox, ListBox, Calendar and FerroEdit.
The candidate captured an additional composed FerroEdit frame.

With `dist-compact`, bytecode, RELR and unwind coalescing, HelloWorld is
15,494,712 bytes and ControlCatalog is 51,550,544 bytes. These are 5.1% and
10.1% below the earlier compact minima. HelloWorld drew the same 400 × 240
pixels. ControlCatalog again completed all 141 pages. The compact binding
measurements above apply to the size profile.

For the nightly Catalog, Rust 1.102.0-nightly instrumented `dist` on
`3f44f0b02`. The training run measured startup and the 141-page tour. The
LLVM profile merges those two inputs with weights 8 and 1 and contains
288,877 functions. With `-Cprofile-use` and `-Cllvm-args=-pgso=true`, the
packed executable is 78,856,696 bytes and completes the same tour. That is
625,640 bytes larger than the stable native build with packed relocations.
Toolchain and optimization pipeline both varied in that comparison. With
unwind coalescing, the profiled build is 76,702,200 bytes.

On the same nightly profile and input libraries, `FerroUIProfileSize`
annotated 234,831 functions in the early full-LTO module. At the end of full
LTO, `FerroUIColdMerge` considered 109,807 cold functions and protected 26,560.
LLVM verified the result. The packed file fell from 78,856,696 to 73,997,656
bytes, and `.text` fell from 55,173,922 to 49,526,898 bytes. The executable
completed the 141-page tour. Coalescing unwind records verified 1,448,904
original states and reduced the file to 71,511,384 bytes. The matched profile
comparison saves 5,190,816 bytes after unwind coalescing.

The initial 15-round first-frame comparison used one Xvfb display and paused
the Rust app links. Skia was compiling in the background. Median first frame
was 239.6 ms on `main`, 198.3 ms with bytecode, and 165.3 ms with PGSO. The
paired changes were +6.0% with a 95% bootstrap interval of −46.9% to +24.7%
for bytecode and −12.6% with an interval of −51.4% to +39.7% for PGSO. The
variation leaves startup parity unresolved.
[Timing samples](../scripts/perf/catalog-bytecode-pgso-startup.json)

## 7. Memory, and Direct3D 12 versus the other backends

**No Direct3D 12.** The Windows backend renders through ANGLE (OpenGL ES on Direct3D 11) by
default, with software rendering as the fallback, the order upstream uses
(`Win32RenderingMode::AngleEgl`, `Software`; WGL and Vulkan on request). ANGLE comes from the crate
`mozangle`, which builds it from source and links it statically, so it is inside the executable,
where upstream ships it as a DLL beside its assemblies; it is 6.6 MB of the 162 MB release
executable of the catalog (section 3.3). Skia uses its Ganesh backend on that OpenGL context with the GPU resource cache limited to 128 MiB (`SkiaOptions`; upstream sets 29.5 MB, which
evicted the textures of images that scrolled out of view: docs/porting/gpu-rendering.md).

**Memory, measured on macOS** (the catalog showing its home page, three launches each, median;
not measured on Windows, where the hosted runners have no GPU and the virtual machine was not
used):

| Build, rendering | Resident | Peak footprint |
|---|---:|---:|
| Baseline, Metal (Skia Graphite) | 197 MB | 355 MB |
| After, Metal (Skia Graphite) | 192 MB | 357 MB |
| After, software rendering | 229 MB | 146 MB |

Removing the two themes did not change the memory measurably: the original creates both themes at
start too, and their control themes are deferred until a control asks for them, so they cost
little memory. The GPU path adds about 210 MB of footprint over software rendering: the drawables
of the window, the pipelines and the caches of Skia and of the Metal driver, which the footprint
counts and the resident size does not. The resident size is about 40 MB lower with the GPU than
with software rendering, which keeps a full-size framebuffer per window in process memory.

What makes the process larger than a gallery built on a smaller toolkit is the same as for the
executable: the framework is a port of a retained-mode, styled, data-bound object model (every
control has a property store, a style cascade and a template of controls), with Skia as its
renderer and its caches. Direct3D 12 plays no part in it.

## 8. Not done, and why

- **`panic = "abort"`**: the framework depends on unwinding (section 5.3).
- **`opt-level = "s"` or `"z"` by default**: smaller, but slower in layout and rendering (section 6).
- **Executable packers or compressed embedded files**: excluded by the owner; the pictures are
  already compressed.
- **A Skia without features**: the prebuilt Skia binaries come with a fixed feature set, and any
  other set builds Skia from source; the linker already drops the unused back ends.
- **Further fusions in the compiler of markup**: the next candidates are the property assignments
  whose setter is chosen at run time (about 400 chains in the WinUI theme) and the brushes of
  resources made of one `{DynamicResource}` (704); each saves less than the rounds above.
- **A type-erased property store**: the largest remaining item, a redesign (section 5.3).

## 9. Commands

```sh
# Both executables, in one invocation, on the external volume
CARGO_TARGET_DIR=<dir> cargo build --release -j 4 -p control-catalog-desktop -p winui-theme-gallery \
    --bin control-catalog-desktop --bin winui-theme-gallery
CARGO_TARGET_DIR=<dir> cargo build --profile dist -j 4 -p control-catalog-desktop -p winui-theme-gallery \
    --bin control-catalog-desktop --bin winui-theme-gallery
# Sections and the stripped size
size -m <dir>/release/control-catalog-desktop
strip -o control-catalog-desktop.stripped <dir>/release/control-catalog-desktop
# Attribution by crate and by generic family, from the symbol table (an unstripped build)
python3 scripts/symsize.py <dir>/release/control-catalog-desktop -n 30 --crates 30 --families 40
# The same on GitHub's runners: the workflow Performance, inputs `samples` (macOS) and `windows`
gh workflow run perf.yml -f ref=<branch> -f samples=true -f windows=true
# Memory and start-up
FERROUI_SMOKE_EXIT_MS=6000 /usr/bin/time -l <dir>/release/control-catalog-desktop
FERROUI_SMOKE_EXIT_MS=6000 FERROUI_SMOKE_RENDERING=software /usr/bin/time -l <dir>/release/control-catalog-desktop
# The catalog with the themes of the original
cargo run -p control-catalog-desktop --features classic-themes
```

## 10. Hard rules for binary size and browser modules

These rules come from the audit of a production browser application (#1549: the WinUI theme,
FerroRibbon, FerroDock, the TreeDataGrid, the colour picker, `ferroui-view` and the Inter fonts;
a module of 68.45 MB, 26.86 MB with gzip). Each is written as what to do, why, and the case it was
measured on. They hold for every crate of `src/` and `components/` and for the samples that
applications copy. `scripts/conventions/size-rules.py` checks rules 1 and 5 in CI (the conventions
job); its list of known cases, each with its reason, is `scripts/conventions/size-rules-allowlist.txt`.

1. **Do not embed a file of 256 kB or more in a library unless it is behind a Cargo feature, and
   give it a way to be a file of the browser site.** Embedded data is in every build of every
   application that links the item, and in the module every visitor downloads and compiles. A
   crate's build writes such files to `$OUT_DIR/browser-site/assets/<assembly>/` with an asset list
   that says `"loader": true`; the loader registers them before the application starts
   (docs/apps.md, section 5). Case: the six Inter faces were 1.88 MB of the module, 0.93 MB with
   gzip (#1549, item 1); the ICU data of the ribbon platform 28.57 MB (#1547).
2. **Give each theme of a library a typed constructor that builds that theme's compiled document,
   and do not load a library's theme by URI after its `register_types()`.** The loader table that
   `register_types()` registers names the build function of every public document of the crate,
   so it links every theme the crate has. Case: `ColorPickerFluentTheme` and
   `TreeDataGridFluentTheme`; the Simple styles of the colour picker were 0.14 MB of code in an
   application that used the Fluent ones (#1549, item 3).
3. **A library must not need a global framework feature (`ferroui-base/type-tables`,
   `full-themes`) for its bindings or its behaviour.** A global feature turns on the tables of
   every crate of the framework, megabytes for one library's needs. Register the metadata the
   library's own bindings read with `MarkupType::register_all`, bounded to the library, or bind
   through typed accessors. Case: FerroDock's tab switching and pinned flyouts stopped updating
   without the tables, so every dock application turned them on (#1549, item 2).
4. **Put a heavy optional capability behind a feature, and never enable a system or native
   feature on `wasm32`.** A browser has no system fonts, no fontconfig and no memory-mapped files;
   such a feature only adds code and data there. Case: `usvg` with `system-fonts` in FerroRibbon,
   with HarfRust, read-fonts and fontdb, 0.77 MB of code, and a second roxmltree (#1549, item 4).
5. **Do not add a second version of a crate to the browser or desktop graph without recording
   why.** Two versions are two copies of the code. Align the versions, or record the reason in
   the allow list. Case: roxmltree 0.20 and 0.21 in the ribbon (#1549, item 4).
6. **Give a generic function that is instantiated per call site (mounting, builders, bindings) a
   non-generic core.** The generic part converts its arguments to a trait object or a plain value
   and calls the core; mark the core `#[inline(never)]` where the optimiser would copy it back.
   Case: `control_flow::dynamic` had 63 instances, 0.45 MB of code, and `ComponentHost::set_view`
   54.9 kB at one call site (#1549, item 6).
7. **Do not build per-type descriptors with code that is instantiated per type when the
   entries are shared; keep no single function above about 50 kB in the size report.** Make the
   shared entries once, type-erased, and adapt them to each type (or use a static table). Case:
   the dock JSON serializer instantiated 804 getter/setter pairs for 14 classes; `create_serializer`
   was the largest function of the module at 175 kB, and sharing the lists halved the code of the
   crate (#1549, item 5).
8. **State, next to each per-package `opt-level` of `[profile.browser]` and `[profile.dist]`,
   the code it speeds up, and check it again when that changes.** The profiles reach applications
   through `scripts/apps/sync-workspace.py` and apply to every version of the package in the
   graph. Case: `roxmltree` at `opt-level = 3` is for the run-time XAML loader, and also applied to
   usvg's copy (#1549, item 7).
9. **Record the size before and after in every pull request that changes it.** Browser modules
   with `scripts/browser/module-sizes.mjs` and `scripts/browser/wasm-size-report.py --map` (the
   input `size-report` of the Browser workflow), executables with the input `samples` of the
   Performance workflow; the hello world `dist` does not grow without the owner's approval, and
   start-up, gated on the first frame, does not get slower (docs/porting/desktop-performance.md).

### 10.1 The audit of #1549

Each pattern was searched for in the whole repository. What was fixed is in the pull requests of
#1549; the rest is recorded with the reason.

| Pattern | Where | Size | What was done |
|---|---|---:|---|
| Embedded data | `ferroui-fonts-inter`, six faces | 1.88 MB | `all-weights` (default) and `separate-assets` (item 1) |
| Embedded data | `ferroribbon-platform`, ICU data | 28.57 MB | #1547 |
| Embedded data | FerroRibbon, its icon font | 0.77 MB | kept: every ribbon template draws with it; a file of the site in the browser is a follow-up |
| Embedded data | `ferroui-themes-material`, three Roboto faces | 0.48 MB | kept: linked only with the Material theme; a candidate for a file of the site |
| Embedded data | `ferroui-dialogs`, the About font | 0.17 MB | kept: linked only with the About dialog (section 4.18) |
| Embedded data | `ferroui-livecharts`, the world map | 0.18 MB | kept: linked only with the geographic map |
| Embedded data | `FerroUI.Designer.Language`, its schema | 0.93 MB | kept: tooling of the designer, not linked into applications |
| Embedded data | the WinUI Gallery and LiveCharts samples | 2.2 MB | kept: samples |
| All themes rooted | colour picker (Fluent, Simple), TreeDataGrid (Fluent, Generic) | 0.14 MB and more | typed constructors (item 3) |
| All themes rooted | FlipView, Inking, ItemsView, TeachingTip, FerroRibbon, the dock themes | | nothing to do: one theme per crate, or a class per theme |
| Global feature | FerroDock bindings needing `type-tables` | the tables of every crate | bounded registration of the dock model metadata (item 2) |
| Global feature | `ferroui-xaml-interactivity` turns on `type-tables` | the tables of every crate | kept for now: its behaviors look members up by name; bounded reflection (#1489) |
| Global feature | `ferroui-view/xaml`, `ferroui-capi` (default) | | kept: opt-in run-time markup, and the C ABI's reflection by design |
| System feature on wasm32 | `usvg` `system-fonts` in FerroRibbon | 0.77 MB of code | `svg-icons` feature, no `system-fonts` on wasm32 (item 4, PR 1567) |
| Duplicate versions | roxmltree 0.20 / 0.21 (FerroRibbon) | | gone from the browser graph (item 4, PR 1567) |
| Duplicate versions | miniz_oxide 0.8 / 0.9 (ControlCatalog sample only) | | kept: `png` of the sample's `image` needs 0.8 |
| Duplicate versions | windows-link 0.1 / 0.2 (desktop, Windows) | | kept: link attributes, no code |
| Generic per call site | `dynamic`, `ComponentHost::set_view` | 0.45 MB, 54.9 kB | non-generic cores (item 6) |
| Generic per call site | `<Application as Subclassable<App>>` | 140 kB | kept: the application's own overrides, once per application |
| Monolithic builder | dock JSON serializer `create_serializer` | 175 kB | shared property lists (item 5) |
| Monolithic builder | `ferroui-controls-livecharts`, `Chart::scene` | 111 kB | recorded: the largest framework function of the browser catalog (size report of this stack); a follow-up |
| Monolithic builder | compiled markup `build_themes_*_deferred` (colour picker) | 65 to 67 kB each | the Simple ones go with item 3 in applications that use the typed constructor; the compiler's deferred groups are the theme work of docs/xaml-themes.md |
| Opt-level override | `roxmltree = 3` (browser) | | kept: for the run-time loader; without `usvg` the ribbon has no other roxmltree (item 7) |
| Opt-level override | `xamlx`, the run-time loader, `ferroui-markup` at 3 | | kept: linked only with the run-time loader |
| Opt-level override | `ferroui-markup-xaml` at 3, `ferroui-base` and `ferroui-controls` at `s` | | kept: start-up of compiled markup and 20 % less processor time scrolling (measured, docs/porting/browser-platform.md, section 18) |
