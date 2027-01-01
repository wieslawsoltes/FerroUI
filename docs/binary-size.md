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

**The size gate of the C ABI** (#2119; docs/c-abi.md, section 17.2) measures, with the same
script and the same dispatch of `Performance`, the cases a change of the ABI must not grow, by
the bytes of their sections (the file size, which moves in pages of 16 KiB on macOS arm64, is
reported beside them):

- the per-application libraries of the sample manifests (`hello_world`, `gauge`, Osprey `counter`
  and `temperature_signals`): +0 against the baseline, unless the manifest uses the change
  (`capi_growth`);
- the static `hello_world.c` and `gauge.c` against the by-use library: +0 in the same way;
- the full and the by-use library: growth reported, the full one by crate;
- pay for use: the growth each area of the model adds to the hello world classes, within its
  budget (`areas[].budget_bytes`);
- the root check: each per-application library exports its selection exactly (`nm`) and links no
  call of an unselected area (its link map).

### 3.8 The library of FerroUI.DotNet

The .NET packages FerroUI.DotNet carry one native library, `ferroui_dotnet` (`bindings/dotnet/native`). .NET loads it while the
program runs and can ask it for any class, so it has the tables of types and whole themes; what an application can leave out of it is
decided by its flavor (docs/dotnet-build-configuration.md). A program that is compiled ahead can be linked with the static library
instead, where the linker keeps what the program uses.

macOS arm64, stripped, every feature the system has (`all-macos`):

| Profile | State of | Bytes |
| --- | --- | ---: |
| `fast-release`: no link-time optimization, unwinds; for tests | 22 December | 93,041,400 |
| `dist-unwind`, crate by crate (below), unwinds; what the packages shipped | 22 December, the same source | 72,111,208 |
| `dist-unwind` | 20 December | 63,220,536 |
| `release-unwind`, crate by crate, unwinds | 19 December | 82,232,488 |

**None of these libraries was optimized as a whole,** whatever its profile says. The manifest of the crate names an `rlib` beside the
`cdylib`, and an `rlib` cannot have link-time optimization. The build gave `--crate-type cdylib` to rustc, after the `--`, so Cargo did not know
that no `rlib` was made and left the optimization out without a word: the link map has one object for each crate instead of one for all. The
option stands before the `--` now (`scripts/native_build.py`), and the linker script refuses a link of single crates in a profile with link-time
optimization. The size with it is **not measured yet**.

The library of 20 December is not the same library in a smaller form: since then `all-macos` has the remote protocol, the support for
designers, the dialogs, OpenGL and the bodies for a binding, and the binding itself is three times as many files.

The flavor `standard` (`standard-macos`), with everything described below:

| Profile | State of | Bytes | Of the baseline |
| --- | --- | ---: | ---: |
| `dist`, crate by crate, ends the program at a panic | 22 December, evening | 36,221,048 | 0.50 |

That is one library against one other, 1.99 times smaller, not the effect of one change: the renderers and themes that are left out, the
exports, the fonts, unwinding, the colour picker and the work of the day on the binding and on shared bodies are all in it. By section:

| | `dist-unwind`, `all-macos` | `dist`, `standard-macos` |
| --- | ---: | ---: |
| `__text` | 46,827,604 | 29,339,008 |
| Constants (`__const` of both segments, `__cstring`) | 11,462,218 | 5,492,376 |
| `__eh_frame`, `__gcc_except_tab`, `__unwind_info` | 12,100,804 | 564,828 |
| `__LINKEDIT` | 1,409,024 | 540,672 |

For comparison: a Rust hello world with the profile `dist` has 16.04 MB (Vello) or 9.59 MB (Quartz); the three native libraries of the
official packages have 20,237,824 bytes for two processors each, 9,670,144 of them for arm64. The published folder of the comparison
application had 77,639,742 bytes with the library of 20 December, and has 38,331,760 with the official packages.

The baseline (`dist-unwind`, 22 December), by section: code (`__text`) 46,827,604; constants 11,220,700; the tables only unwinding
needs 12,100,804 (`__eh_frame` 6,138,320, `__gcc_except_tab` 4,607,596, `__unwind_info` 1,354,888). By crate, code with its constants and
tables, from the link map (`__unwind_info` is one table for all and counted as native):

| Part | Bytes of the baseline |
| --- | ---: |
| `ferroui_base` | 18,592,011 |
| `ferroui_controls` | 9,325,619 |
| The themes WinUI, Material and macOS | 9,000,662 |
| The standard library of Rust, made for the types of the others (`core`, `alloc`, `std`, `hashbrown`) | 7,060,077 |
| Skia and HarfBuzz | 4,754,006 |
| The C ABI, all its crates | 2,947,378 |
| The binding | 2,106,026 |
| XAML at run time (`ferroui_markup_xaml_loader`, `xamlx`), without `ferroui_markup_xaml` | 2,103,641 |
| Other native code, with `__unwind_info` | 2,024,656 |
| The Inter fonts | 1,880,323 |
| Vello with its text and drawing crates | 1,757,192 |
| The colour picker | 1,336,271 |
| The Fluent theme | 1,203,635 |
| `ferroui_markup_xaml` | 1,056,125 |
| The Simple theme | 895,540 |
| Media, dialogs, remote protocol, designer support, headless, Quartz | 1,316,372 |
| All other crates | 3,311,325 |

In `ferroui_base`, 14,881,604 bytes are code: 2.08 MB are the values of bindings (`data::core`), 1.35 MB `StyledProperty`, 1.29 MB the
composition, 1.28 MB the store of values, 0.92 MB its effective values and 1.13 MB animation. Much of it is one function made again for
each type: 1,091 forms of `nullable_operation` have 464,300 bytes, 2,376 of `__property_first_use` 413,880.

What `standard` with `dist` consists of, code and constants from its link map, in MB:

| Part | Baseline | `standard`, `dist` | Of it code |
| --- | ---: | ---: | ---: |
| `ferroui_base` | 18.58 | 10.97 | 9.55 |
| `ferroui_controls` | 9.32 | 5.63 | 4.13 |
| Skia and HarfBuzz | 5.01 | 5.01 | 4.52 |
| The standard library of Rust, made for the types of the others | 7.73 | 4.87 | 4.85 |
| The binding | 2.09 | 1.56 | 1.40 |
| XAML at run time | 2.03 | 1.44 | 1.27 |
| The C ABI | 3.06 | 0.93 | 0.83 |
| The Fluent and the Simple theme | 2.11 | 1.36 | 0.70 |
| `__unwind_info`, other native code | 1.70 | 0.82 | 0.14 |
| The window system, Skia's bindings, OpenGL | 1.14 | 0.78 | 0.55 |
| `ferroui_markup_xaml` | 1.05 | 0.49 | 0.34 |
| The colour picker | 1.33 | 0.44 | 0.28 |
| All other crates | 15.12 | 1.20 | 0.76 |

No function has more than 75 kB, and none keeps a large part of the library: what is left is many small functions. 23.3 of the 29.3 MB of code
are Rust. 1,517,664 bytes are 12,789 closures without a name of their own (`call_once`); their largest group are the getters and setters in the
markup metadata of the types (826 tables with 0.82 of 2.19 MB in the archive of the baseline). 789,148 bytes are drop glue.

What keeps code in this library, and what decides it:

- **Exports.** The library exports the functions the C# imports, 294 with those of the tests, and none of the C ABI for other languages
  (`scripts/dotnet_linker.py` reads the names from the C#). A function that is not exported and not called is dropped. The two libraries of
  22 December with all features are not narrowed: they have 3,390 exports, `standard` has 301, seven of which no C# imports. `fast-release` was linked without the script, and for
  `dist-unwind` the script did not find the list of exports, which rustc gives as two arguments on macOS, `-Wl,-exported_symbols_list` and
  `-Wl,<file>`. It finds both forms now, and a link of the library without a list is an error. 1,889 of the
  exported functions, 1,093,288 bytes of code, are named neither by the C# nor by the binding; what only they reach comes on top. On Windows
  the module definition is narrowed in the same way, which has not been built there yet.
- **Fonts.** The six files of Inter, 1,880,323 bytes with what registers them, were in every library. They are resources of the .NET assembly
  `FerroUI.Fonts.Inter` now (`ferres://FerroUI.Fonts.Inter/Assets/`), and FerroUI reads them as
  it reads the fonts of an application. An application that references the package ships them once, any other does not. `standard` was built
  without them; the time to the first window with Inter is to be measured, as the bytes come through .NET.
- **Every class.** The feature `all-types` keeps the constructors, properties and markup support of all classes and all units of the
  themes. The libraries .NET loads have it. The sets `linked-<system>` are without it: a class is there when the program calls its entry
  (section 3.7, "by use"; docs/c-abi.md, section 16). A library that .NET loads and that is built without the feature enters the 302 classes
  .NET has, of 491, when it is loaded, and registers their units of the Fluent theme (`added_types.rs`, written by
  `scripts/generate_dotnet_ids.py`). No set is built that way: `FerroUI.DotNet.Crates` makes any class by its name. For the set
  `standard-macos` it would be 4.49 MB less, computed from the archive of the baseline and not built.
- **The loader of XAML.** The documents of an application (`ferro_dotnet_markup_build`) and those of FerroUI without classes of .NET
  (`ferro_markup_load`, for `FerroCrates.LoadNativeMarkup` alone) are read by two forms of the loader. The second is a feature of its own,
  `own-markup`, which every library .NET loads has; the sets a program is linked with do not, as it keeps every class. What each of them and
  the tables of the types keep is listed below ("What markup keeps").
- **Relocations.** A library for macOS 11.0 has a list of all pointers in its constants, 254,680 bytes in the library of 22 December, and all
  of them are changed when it is loaded. For macOS 12.0 and later the linker writes chained fixups instead. The last
  link asks for 13.3 now, which the library needs (`scripts/dotnet_linker.py`); the difference is not measured yet.
- **Renderers and themes.** The set `standard-<system>` has Skia alone and the themes Fluent and Simple: 94 crates on macOS instead of 163.
  Its size is above.
- **Names of Rust types.** A message names the type of a value, and Rust has a text of its own for each type a name is taken of. In the library
  of 22 December, built without link-time optimization, code refers to 3,901 of them with 346,806 bytes: 157 kB for `Option<..>`, 67 kB for the
  handles `Ref<..>` and 38 kB for `Rc<..>`. The functions that return one are 48 kB more, one for each type of value. The library of
  `FerroUI.DotNet` turns on the feature `original-names` of `ferroui-base` now: nothing keeps such a text (`type_names.rs`), and a message
  looks the name up by the number of the type when it is made, the one the original has for it: `System.String` instead of
  `core::option::Option<alloc::string::String>`. A type nothing is known of is named by its number. The names of services and of
  the parts of the renderer stay. Not built yet. No other library has the feature: an application in Rust and the C ABI for other languages
  keep the names they had.
- **Unwinding.** The packages ship `dist`, which ends the program at a panic (docs/dotnet-build-configuration.md, section 2.2). The tables of
  unwinding were 12.1 MB of the baseline, and the landing pads are code beside them.

**What it is made of on 24 December.** `standard-macos` with `dist`, now optimized across crates: 33,676,344 bytes. The library of the day before, the first
that was, had 33,278,312. `scripts/capi/library_parts.py` answers each question of this part from the library and its link map; the numbers are
of this library.

| Kind | Bytes | What it is |
| --- | ---: | --- |
| Code (`__text`) | 27,763,096 | |
| Constants with addresses in them (`__DATA_CONST,__const`) | 2,869,344 | 184,488 pointers: class tables, tables of types and members, what the closures and handles call |
| Constants without | 1,687,512 | Tables of Unicode, the font of a dialog (170,012), shaders, numbers |
| Texts (`__cstring`) | 208,126 | |
| Unwinding | 376,676 | `__unwind_info` 264,968, `__gcc_except_tab` 55,888 (12 kB of it Rust), `__eh_frame` 55,820. No option of rustc changes it (section 4.7) |
| Data that changes | 245,760 | |
| The end of the file (`__LINKEDIT`) | 507,904 | Signature 258,120, starts of functions 148,408, places of pointers 20,888, exports 9,912, names 32,832 (section 4.44) |

| Part | Bytes | Code | Constants |
| --- | ---: | ---: | ---: |
| `ferroui_base` | 7,826,648 | 7,323,292 | 483,892 |
| The standard library, made for the types of the others (`core`, `alloc`, `std`, `hashbrown`) | 5,450,658 | 5,429,532 | 18,397 |
| `ferroui_controls` | 4,176,056 | 3,644,840 | 475,632 |
| Constants without a name of their own, of all crates | 2,972,875 | 1,732 | 2,960,935 |
| Skia | 2,930,336 | 2,836,728 | 86,822 |
| Other native code: codecs of images, ICU of Skia, Objective-C; the table of unwinding is counted here | 2,259,421 | 1,469,800 | 370,708 |
| Exported functions (`ferro_*`), 2,564 | 1,580,440 | 1,580,440 | 0 |
| XAML at run time (`ferroui_markup_xaml_loader`, `xamlx`, `roxmltree`) | 1,307,728 | 1,307,552 | 0 |
| The binding | 865,716 | 830,060 | 29,448 |
| The Fluent and the Simple theme | 712,804 | 683,420 | 29,200 |
| HarfBuzz | 584,907 | 527,920 | 55,103 |
| `ferroui_markup_xaml` | 334,552 | 313,288 | 20,280 |
| The colour picker | 279,428 | 256,188 | 19,528 |
| Texts | 245,930 | 0 | 245,930 |
| All other crates | 1,611,296 | 1,586,896 | 21,072 |

**Functions made again for each type** have 12,369,340 bytes, 45 % of the code. The largest families:

| Function | Bytes | Copies | Each |
| --- | ---: | ---: | ---: |
| Closures without a name (`call_once`) | 2,126,456 | 11,398 | 186 |
| What is done when a value is dropped (`drop_in_place`, `Rc::drop_slow`) | 908,064 | 5,036 | 180 |
| `register_class::init`, the first use of a class | 365,496 | 562 | 650 |
| Closures behind a handle (`vtable.shim`, `Call1::run`, `Call2::run`) | 623,108 | 2,644 | 235 |
| Growth of hash tables (`reserve_rehash`) | 260,316 | 204 | 1,276 |
| The steps of the XAML compiler (`transform`) | 244,384 | 63 | 3,879 |
| `nullable_operation` | 152,008 | 442 | 343 |
| `ValueStore::set_local_stored_value` | 107,276 | 83 | 1,292 |
| Sorting (`quicksort`) | 100,184 | 37 | 2,707 |

8,084 functions with 759,364 bytes have the code of another function, instruction by instruction, and refer to the same things. That is what a
linker can save that folds equal functions. The one of Apple does it only when it is asked to (section 4.44).

**What a part brings with it.** The bytes that go when the names of a row are cut from the graph of the library, and all that only they reach:

| Without | Bytes | What it is |
| --- | ---: | --- |
| The tables of members by name | 2,275,935 | Properties, events and methods of the classes, for documents, for `ferro_get_*` and `ferro_set_*`, for the themes |
| The codecs of images (JPEG, PNG, WebP) | 894,928 | `Bitmap` |
| The Fluent theme; the Simple theme | 805,289; 534,215 | |
| The compiler of shaders (SkSL) | 793,930 | The renderer; an application's own shaders |
| HarfBuzz | 714,389 | Text |
| The colour picker | 527,739 | |
| The functions for the package that lends out Skia's canvas | 429,923 | 340 functions, with the writer of PDF, which nothing else has |
| The remote protocol and the support for designers | 341,923 | |
| The dialogs | 297,497 | 170,012 of it a font |
| Addresses as domain names (`idna`, `icu`, `url`) | 243,389 | `url`, for the addresses of documents and assets |
| `ferro_markup_load` | 199,837 | Documents of FerroUI's own (`own-markup`) |
| The writer of PDF | 192,764 | A part of the row of Skia's canvas |
| The text of a panic with its calls | 156,664 | Built into the standard library |

**The functions the C# calls** are all of the exported ones: 440 by name, and through the tables 1,704 of the binding, 65 of the C ABI and
340 of Skia. Of the 1,792 in the first two, twelve have no caller in the C# (5,720 bytes). So the list `FERROUI_CAPI_FUNCTIONS` holds nothing idle.

**Between the two libraries** lie 782 commits and 398,032 bytes. `ferroui_base` has 184,784 of them and `ferroui_controls` 87,824. By subject:
the store of values 77,160 (`get_given_value` and `inherited_or_default` are new, with 129 copies each), the composition 79,072 and the formatting of
text 35,652.

**What markup keeps, and what of it an application with compiled XAML reaches.** The build compiles the XAML of a .NET application to code
that makes objects of .NET. That code calls `ferro_dotnet_document` (1 kB), `ferro_dotnet_path` (8 kB),
`ferro_dotnet_selector_property` (3 kB) and the functions every property and object has, and no loader. The numbers are from the shipped
library itself (`standard-macos`, `dist`, 36,221,048 bytes): its link map, the calls and addresses in its code and the pointers in its
constants give a graph that reaches 99.4 % of it. Each number is what goes when that row alone is cut, in kB, so shared parts are in no row
and the rows do not add up.

| Function or table | kB | Of it code | Reached by an application with compiled XAML |
| --- | ---: | ---: | --- |
| Typed path of each declared property (`MarkupProperty::typed_path_element`, 448 properties) | 920.7 | 787.3 | No. Only a document of FerroUI read at run time asks for it. **Removed** (section 4.41) |
| Methods by name (`MarkupType::methods`, 173 types) | 313.2 | 279.5 | No: a binding to a method runs in .NET. With `own-markup` only |
| Constructors with arguments (`MarkupType::constructors`, 260 types) | 128.7 | 113.5 | No. With `own-markup` only |
| Static properties by name (`MarkupType::static_properties`) | 86.1 | 62.5 | No. With `own-markup` only |
| `ferro_markup_load`: the classes of FerroUI as types of the compiler, the standard evaluation | 211.9 | 195.0 | No. `own-markup` |
| `ferro_dotnet_markup_build`, `_host`, `_assembly`: the types of .NET from their metadata, their evaluation | 317.3 | 304.5 | Not by its own documents; by `FerroRuntimeXamlLoader` and by `FerroXamlLoader.Load` of a document that has no compiled form |
| What the two loaders share: the transformers 375, `xamlx` 323, types 137, evaluation 71, `roxmltree` 42, others | 1,516.0 | 1,356.0 | As the row above |
| Getters and setters of the properties | 533.7 | 530.0 | Yes: `ferro_get_*` and `ferro_set_*` of a property without a styled one, and the 56 bindings by name of the two themes |
| Events by name | 158.5 | 138.0 | Yes: the numbers of events |
| Members of enumerations, `parse`, fields, attributes | 226.0 | 73.3 | Yes: conversions of values |

So a program whose XAML is all compiled needs none of 2.0 MB of loaders, but the public API of the official packages does: both classes named
above are in it, and whether a program calls them is known only when it is trimmed. A program linked with the static library leaves the loader
out then (`FerroUILoadsMarkup`). In a library that .NET loads it stays, and what follows is a choice of the flavors, not made here:

| `standard` after section 4.41 without | kB less | What is missing then |
| --- | ---: | --- |
| `own-markup`, with the three tables that go with it | 768 | `FerroCrates.LoadNativeMarkup` and `FerroNative.LoadMarkup` answer "not supported"; nothing of the official packages |
| both loaders and the three tables | 2,603 | the above, and `AvaloniaRuntimeXamlLoader`: not possible without a loss of the official API |

What an application that references `FerroUI.DotNet` alone would lose with a library that has the classes of .NET only and no `own-markup`,
from comparing the public types of the 29 assemblies with the entries of the library and following each call that looks a type up:

- **The API of the official packages: nothing.** 311 public classes have a class of FerroUI beside them. The library enters all of them but
  `TableViewRowAutomationPeer`, which has a number and no entry; such a class is made as one that derives from the class above it, in every
  library and not in linked programs alone. An enumeration needs no table: its form comes from .NET or from the property of FerroUI, and
  a property that is used registers its own.
- **The functions of `FerroNative` for FerroUI's own classes** (`FerroUI.DotNet.Interop`): `CreateByName`, `Create` and `BatchCreate` for the
  188 classes .NET does not have, among them `NavigationView`, `TabView`, `RichTextBlock`, `NumberBox`, `ContentDialog`, the storyboards and
  the visual states; `LoadMarkup`; and `RegisteredTypeCount` is smaller. Of the packages only `FerroUI.DotNet.Crates` calls them. The class
  `ListView` is the 189th without an entry; .NET has a structure of that name, which is not a class of a control.

The list is not empty, so `standard` keeps every class and `own-markup`. It would be empty if these functions were part of
`FerroUI.DotNet.Crates`, whose applications need the full library in any case.

**The gate** (`scripts/dotnet_size_gate.py`): `features` checks with `cargo tree` that a loaded library has the tables, that a linked one
has none of what keeps every class, that none has the typed paths of the declarations and that their members by name come with `own-markup`
alone, that the standard flavor has one renderer and two themes, that no profile the packages ship unwinds and that each has link-time optimization; it runs with the gate of the C ABI.
`sizes <stage>` compares the libraries `scripts/native_build.py` made with `bindings/dotnet/native/sizes.json`: more than 0.5 % larger
fails, and more than 2 % smaller fails until the size is recorded. One size is recorded, `standard` for macOS arm64.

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
  (`rustc --print target-spec-json`). On Rust 1.90, `aarch64-apple-darwin`, `x86_64-apple-darwin`,
  `x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu` set neither. On Rust 1.100/1.101,
  `x86_64-unknown-linux-gnu` emits `uwtable` (`!{i32 7, !"uwtable", i32 2}`) even under
  `panic = "abort"`. Passing `-C force-unwind-tables=no` removes `.eh_frame` from workspace
  objects when `lto = "off"`, but under `lto = "fat"` (`dist`), LLVM's `IRMover` merges precompiled
  `libstd`/`libcore` bitcode (which carries `uwtable = 2` with `Max` merge behavior) into the
  single LTO module, preserving all 44,711 FDEs (2.05 MB `.eh_frame`, **0 bytes saved** on
  `hello-world` `dist`, 2026-12-30). Eliminating Rust `.eh_frame` under fat LTO on Linux therefore
  still requires rebuilding `std`/`core` with `-Zbuild-std` (nightly).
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

**Why a library that unwinds has `__eh_frame` beside `__unwind_info` on macOS.** The compact record of a function on arm64 (4 bytes and a
place in an index) says which registers its prologue saved. It cannot say how the stack looks in the middle of an epilogue. With
unwinding the code generator writes asynchronous tables, which describe each instruction, epilogues included, so the linker finds almost
no function whose table fits the compact form: it keeps the full record in `__eh_frame` and gives the index an entry that points to it.
The library of FerroUI.DotNet (`fast-release`, 22 December 2026) has 8,856,380 bytes of `__eh_frame`, 4,834,624 of `__gcc_except_tab`
(which landing pad belongs to which call) and 1,765,224 of `__unwind_info` in 93,041,400. Tables that describe calls only would be enough
for a panic; `-Zuse-sync-unwind` asks for them and is not in stable Rust. With `panic = "abort"` the functions of the workspace have no
such tables at all, which is the larger part of what aborting saves: the rest is the code of the landing pads.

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
  operations of its own. Since #430 the caret part is outside the feature, in every macOS
  application: `accessibilityNumberOfCharacters`, `accessibilitySelectedTextRange`, the selected
  text, `accessibilityStringForRange:` and the selected text notification. Only their dispatch is
  in every application: the four Objective-C methods and the case of the notification (the class is
  linked whole), and in the peer `TextProvider_GetDocumentSpan`, `TextProvider_GetSelectionSpan`
  and `TextProvider_GetString` and the subscription to the selection changes, each a query of
  `text_caret_ops()` of `ferroui-controls` that answers nothing until a text control has created
  its automation peer. The reads behind it (`TextCaretOps`: the document span, the selected span,
  the text of a span and the selection changes, through the text pattern and the offsets of its
  ranges) are installed by the peers of TextBox, RichEditBox and RichTextBlock
  (`install_text_caret_ops`), so an application without a text control links none of them; the
  span array of a multiple selection (`TextProvider_GetSelection`, `IFrnTextSpanArray`) stays with
  the feature. What stays in every application (the Objective-C methods, 708 bytes of code, and
  the dispatch) is paid for in the automation peer of the backend: the three notifications the
  wrapper of a peer subscribes to (children, focus, selection) share one handler (`notify_node`),
  and the 21 yes-or-no queries of the peer one guarded body (`live_bool`, as the texts have
  `live_text`). Measured with the link maps of the `dist` builds on macOS arm64 (`__text`),
  `hello-world` and `hello_window` are each 1,256 bytes smaller than main with the caret part,
  where the first form of #430 (the reads compiled into the peer) added 7,520.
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

### 4.35 Compiler-driven OOP generics and roots trimming

Even after fat-LTO (`MergeFunctions`, `GlobalDCE`) and bounded reflection, profiling `hello-world`
(`--no-default-features --features quartz`, macOS ARM64 `dist`, stripped baseline `9.67 MB`,
`__text = 7.67 MB`) showed two dominant remaining OOP costs:
- **Generics monomorphization**: 53.6 % of Rust code (`3.79 MB` across `26,105` functions in
  `7,702` families) remained in multi-instance generic families — mostly `EffectiveValue<S>` /
  `StyledCodec` / `ValueStore` per handle type, `DirectProperty<TOwner, T>` per-owner accessors,
  and thousands of functions whose LLVM IR differs only in 1–8 constant operands (`TypeId` `i128`s,
  `&'static TypeInfo`, statics) that standard LLVM `MergeFunctions` cannot fold.
- **Unreachable OOP reflection roots**: `TypeInfo::markup` and `MarkupTyped::MARKUP` alone kept
  `754 kB` (`4,279` symbols) live in compiled-only apps, `ValueTypes::register_object` kept
  `94 kB`, and `ferroui-dialogs::register_types()` unconditionally pulled `FilterViewModelList` /
  `ItemViewModelList` markup metadata into every WinUI-themed application.

Two complementary layers were added, prioritising Rust language/compiler features and an LLVM LTO
toolchain plugin over invasive per-control boilerplate:

1. **Stable Rust language and type-system reductions (on by default)**:
   - **Zero-cost trusted handle storage collapse (`StyledValue`)**: `Ref<T>` now shares storage via
     `#[repr(transparent)] StoredRef` and `ElementRef<T>` / `WeakRef<T>` share `StoredWeakRef`
     (`SHARED_STORAGE = true`). Unlike the #986 prototype that paid a checked downcast on every read,
     `StyledValue::from_storage_trusted` / `with_storage_trusted` (`#[doc(hidden)] unsafe`) reuse the
     property store's existing per-property type invariant for zero extra instructions on reads while
     keeping public `from_storage()` memory-safe. Whole-program `EffectiveValue` functions in IR
     dropped from `1,321` to `1,150`.
   - **`DirectProperty<TOwner, T>` vtable elimination**: replaced the `DirectPropertyAccessor<T>`
     trait object and per-`(TOwner, T)` vtable/`OnceCell` with typed `unsafe fn(&FerroObject)` getter
     and setter pointers validated by one shared `check_owner` helper exploiting `#[repr(C)]`
     offset-0 `FerroObject` inheritance (`DirectPropertyBase as PropertyRoutes` IR functions dropped
     from `740` to `322`).
   - **`both_not_a_number<T>` compile-time folding**: replaced `(&dyn Any, &dyn Any)` + 8
     `downcast_ref` checks with `TypeId::of::<T>()` so LLVM folds the check to `false` for all
     non-float types; removed unused `PropertyRoutes::create_effective_value`.
   - **Cold first-use outlining & lazy dialogs metadata**: outlined `ferro_routed_event!`
     registration through `#[cold] #[inline(never)] __property_first_use`, outlined
     `ValueTypes::init_registry_and_apply_globals` out of generic `with_registry<R>`, and made
     `ferroui-dialogs` file-chooser metadata lazy (registered under `ValueTypes::TYPE_TABLES` or on
     `ManagedFileChooser` construction).
2. **Opt-in compiled-only reflection stripping (`--cfg ferroui_no_reflection`)**:
   - Mirrors `--cfg ferroui_bounded_reflection` in `ferroui-base`: omits `TypeInfo::markup`,
     `TypeInfo::handle_registration`, `MarkupType::register_used`, and `ValueTypes::register_used`
     at compile time for pure compiled-markup / `ferroui-view` apps that never use runtime string
     reflection.
3. **LLVM New Pass Manager LTO plugin (`tools/ferroui-llvm-pass/`) + wrapper (`scripts/ferroui-llvm-trim.py`)**:
   - `ferroui-merge-similar`: parameterizes 1–8 differing constant operands (`ConstantInt`,
     `GlobalVariable`, `GlobalAlias`, and optionally identical-ABI direct callees in a second stage)
     across structurally identical functions into shared `internal fastcc` cores (`__ferroui_merged_N`)
     with tail-call thunks. Default mode introduces zero indirect calls.
   - `ferroui-oop-trim`: whole-program dead OOP root trimmer for `TypeInfo::markup`,
     `TypeInfo::handle_registration`, `MarkupType::register_used`, and uncalled
     `PropertyRoutes::route_unregister` / `StyledCodec::unregister` slots.
   - `scripts/ferroui-llvm-trim.py`: stable-Rust linker wrapper (no `-Z llvm-plugins` ABI lock)
     that intercepts fat-LTO `.rcgu.o`, runs `opt --load-pass-plugin` + `llc` (optionally with
     `-enable-machine-outliner=always`), and links via `cc`.

**Measured on `hello-world` (`--no-default-features --features quartz`, macOS ARM64, stripped fat-LTO, all 8 binaries live smoke-tested with `FERROUI_SMOKE_EXIT_MS=800` and `smoke_rc = 0`):**

| Configuration | File size | Delta vs baseline | `__text` | `__const` | Start-up med (150 ms smoke) | Max RSS |
|---|---:|---:|---:|---:|---:|---:|
| Baseline (`main` `f5866a722`, `dist`) | 9.67 MB | — | 7.67 MB | 1.45 MB | — | — |
| Default `dist` (Rust OOP optimizations) | 9.59 MB | -0.08 MB (-0.9 %) | 7.59 MB | 1.44 MB | 611.2 ms | 92.32 MB |
| + LLVM plugin (`auto`, 0 new indirect calls) | 9.16 MB | -0.51 MB (-5.3 %) | 7.15 MB | 1.45 MB | 653.2 ms | 102.30 MB |
| + LLVM plugin (`2-stage auto`) | 9.06 MB | -0.61 MB (-6.3 %) | 7.06 MB | 1.45 MB | 610.7 ms | 97.85 MB |
| + `--cfg ferroui_no_reflection` (stable Rust, no plugin) | 8.90 MB | -0.77 MB (-8.0 %) | 7.10 MB | 1.27 MB | 656.8 ms | 97.55 MB |
| + `-C llvm-args=-enable-machine-outliner=always` (stable Rust, no plugin) | 7.79 MB | -1.88 MB (-19.5 %) | 5.79 MB | 1.44 MB | 626.2 ms | 91.16 MB |
| + `--cfg ferroui_no_reflection` + Machine Outliner (stable Rust, no plugin) | 7.23 MB | -2.44 MB (-25.2 %) | 5.44 MB | 1.27 MB | 611.1 ms | 90.72 MB |
| + LLVM plugin (`2-stage` + `--oop-trim=force` + Machine Outliner, no cfg) | 6.87 MB | -2.80 MB (-29.0 %) | 5.03 MB | 1.30 MB | 617.5 ms | 96.01 MB |
| + `--cfg ferroui_no_reflection` + LLVM plugin (`2-stage` + Machine Outliner) | **6.77 MB** | **-2.90 MB (-30.0 %)** | **4.98 MB** | **1.27 MB** | **612.2 ms** | **90.10 MB** |

### 4.36 Enumerations are tables (#2036)

An enumeration declared with `ferro_markup_enum!` cost code of its own in every crate that used
it: the two closures of its markup metadata (`enum_from_value`, a chain of comparisons and a box
of the member, and `enum_to_value`, a downcast), the instance of `AnyValue` that boxed a member
(`any_value_eq`, `type_id`, `type_name`), the operation of its nullable form
(`nullable_operation::<T>`, about 360 bytes, with the instances of `AnyValue` of `T` and
`Option<T>`), and a copy of the list of its members (`StyledValue::MEMBERS`, an associated
constant) in each crate with a styled property of the type. A crate built for speed compiled
these for speed, a theme crate for size, and a dist build compiled a generic in the crate that
used it, so the same enumeration had several copies (#1330: +224 bytes for one enumeration moved
from a theme to `ferroui-controls`).

**The change.** An enumeration is a table of data, and the code that reads it is shared:

- `EnumMembers` (`ferroui-system`) holds the members as static values of the type, an array in
  the order of the declaration, with the size of the type and the name of the Rust type.
  `styled_enum!` (and so `ferro_markup_enum!`) declares it once, as a static of the crate that
  declares the type; `StyledValue::MEMBERS` refers to that static, so a crate with a property of
  the type names it and has no copy. The representation of a member is its numeric value, which
  `EnumMembers::new` checks at compile time, so the numeric value of a value is read from the
  value, and the member of a number is found by its place or by a scan of the array.
- The markup metadata states the table (`MarkupEnumValues::Members`) in place of the two
  closures; `MarkupType::enum_from_value` and `enum_to_value` are methods that read it. A member
  made from its number is a box of the static member (`EnumMemberValue`), whose `AnyValue` is one
  implementation for every enumeration: `as_any` is the static member, so a downcast, a type
  check and `value_type_id` see the type of the enumeration, and equality is the numeric value
  of the same type, as the property store compares members. A set of flags, whose values combine
  members, and a declaration written by hand keep their two functions
  (`MarkupEnumValues::Functions`).
- The nullable form has a table of its own, `None` and `Some` of each member
  (`StyledValue::NULLABLE_MEMBERS`, for a form no wider than the enumeration), and
  `ValueTypes::register_nullable_enum` registers a stub that reads the two tables in place of
  `nullable_operation::<T>`. The markup types generator emits it for every plain enumeration.

Another crate reaches the tables through two functions of the declaring crate
(`StyledValue::members`, `nullable_members`), not through the constants that name the statics:
in the browser build a static of one crate that only another crate names can lose its definition
at the link (#2036 broke the link of the browser editor that way, for `FillBehavior`). The
functions are out of line on `wasm`, and inlined elsewhere, where they are the reference the
constant was.

The typed paths of properties are unchanged: a styled property of an enumeration keeps its value
as an `EnumValue`, a direct property as its type, and their routes box a value of their type with
`Rc::new`. A typed write that takes a value out of its box (the two boxed binding observers) gets
a box of the value type: their untyped resolution copies a member held elsewhere into one, after
one pointer comparison.

Measured on the M1 (`dist`, macOS ARM64, link maps of `samples/HelloWorld` and of the
`hello_window` example of `ferroui-desktop`), against the `main` the change is made on:

| Executable | `__TEXT,__text` | All sections |
|---|---:|---:|
| hello world | -25,828 B | -28,108 B |
| hello_window | -24,676 B | -27,524 B |

By function, in hello world: the operations of the nullable forms (`nullable_operation`,
-12,760 B) and the two closures of each enumeration's metadata (`FnOnce::call_once`, -11,072 B)
are gone; the instances of `AnyValue` of the enumerations and their nullable forms that only those
made shrink by 5.4 kB (`any_value_eq` -4,096 B); the stubs of the nullable forms (+1,752 B, one
of about 40 bytes for each enumeration) and the type names of the tables (+1,408 B, 16 bytes for
each table) are what is added per type, and the shared code of the tables is about 1.4 kB. The
data shrinks too: each `MarkupType` is 8 bytes smaller and an associated list of members is no
longer copied into each crate that reads it (`__DATA_CONST,__const` -4,480 B), against the
tables and their arrays (`__TEXT,__const` +2,688 B). A property is 8 bytes smaller (its members
are one pointer).

### 4.37 LLVM IRPGO and hybrid thin-LTO + PGO release builds (#2235)

An `llvm-profdata` cold-function census on `ferroui-gui-bench` (`quartz` raster, `rustc 1.90.0` /
LLVM 20.1.8) showed that **86.1 %** (`113,303 / 131,563`) of functions are never executed during
startup (`app:30`), and **69.1 %** (`141,569 / 204,933`) remain cold even across the full
`app:30+300+3000+list:1M` corpus. Because LLVM IRPGO (`-C profile-use`) automatically shifts
zero-count cold functions toward size optimization while keeping hot layout, text-shaping, and
rendering loops aggressively inlined, thin-LTO + IRPGO matches `fat_lto_dist` `__text` density at a
fraction of the build time:

| Build profile (`ferroui-gui-bench`, `quartz` raster, macOS arm64) | Stripped size | `__text` | `__text` vs baseline | Build time |
|---|---:|---:|---:|---:|
| `baseline_thin_lto` (`release`, thin-LTO) | 19.56 MB | 15.18 MB | — | ~154 s |
| `pgo_thin_lto` (`release` + `-C profile-use`) | 18.23 MB | 13.56 MB | **-10.7 %** | ~154 s (stage 3) |
| `hybrid_pgo_order` (thin-LTO + PGO + cold theme crates `opt-level="z"`) | 17.85 MB | **13.15 MB** | **-13.4 %** | **3.0×–7.8× faster** than `dist` |
| `fat_lto_dist` (`dist`, fat-LTO, `codegen-units=1`) | 17.61 MB | 13.15 MB | -13.4 % | 1,204 s |

Run the 3-stage pipeline locally (supporting `fcargo` via `--cargo` and automatic `.profraw` /
Stage 1 cleanup):

```sh
python3 scripts/perf/pgo_build.py \
  --package ferroui-gui-bench --bin ferroui-gui-bench \
  --no-default-features --features quartz \
  --lto thin --hybrid-cold-crates default \
  --startup-cmd '{bin} --backend quartz --surface raster --only app:30' \
  --train-cmd '{bin} --backend quartz --surface raster --only app:300'
```


### 4.38 Bitmap images are linked with the first image that loads one (#1906, #1908)

`BitmapImage` brings a loader (the load task, the fetch channel, the worker pool of the files and
of the decoding, the shared cache of decoded images) and the platform parts it uses (the fetcher of
`http:` and `https:` images of each platform). Before the review of the images stack all of it was
in every application: hello world's `dist` build grew by 125,824 bytes of `__text`, and the window
example by 9,936. These reached it from start-up:

- **The bitmap converter of the XAML runtime library.** Every application with markup links
  `BitmapTypeConverter::convert_from` (its conversion is registered with the types of the library),
  and its branch for web URLs created a `BitmapImage`. The converter is back to the one of main:
  the markup compiler makes the text of a web URL set to an image `new BitmapImage(new Uri(..))`
  (the markup constructor `BitmapImage(Uri)`), so only code made from markup with such a URL names
  a bitmap image. A branch that converted through the registered conversion of text to an `IImage`
  instead still cost 448 bytes in every application, the code of the branch itself.
- **The platform's fetcher, bound at start-up.** Each platform bound its `IImageFetcher` in the
  locator with `to_lazy`, so the fetcher, its native session and its callbacks were linked by the
  start of the platform even though they were created on first use. A platform now hands the
  function that makes it to `set_platform_image_fetcher`, an inlined write of a constant into a
  hook that only the loading of a bitmap image reads. In an application that loads no image the
  hook is written and never read: the fat link-time optimisation of `dist` removes the write, the
  hook and the function, and with them everything only the fetcher reaches (`release`, whose thin
  link-time optimisation works on parts of the program, may keep them). The native side keeps
  to the same rule: what the fetcher calls is a function of its own, not a member of an object the
  platform creates, and it defines no Objective-C class at build time (the classes of the native
  library are always linked). The browser hands over its decoder of images in a web worker
  (`IAsyncBitmapDecoder`, #1908) the same way, with `set_platform_bitmap_decoder`.
- **The decoders of the backends, members of the render interface (#1908).** Skia and Vello gave
  a decoder object of their own from `IPlatformRenderInterface::bitmap_decoder`, a member of an
  object every application creates, so the decoder and what it called were linked everywhere; a
  second member, `load_bitmap_from_decoded`, had a default body in every vtable. The member now
  gives `BitmapDecoder::RenderInterface`, a render interface of the backend that lives as long as
  the process: the decoding on the workers calls its `load_bitmap`, `load_bitmap_to_width`,
  `load_bitmap_to_height` and `resize_bitmap`, the loading every application already links, and
  the dispatch to them is code of `ferroui-base` that only the decoding reaches. The member itself
  is a few instructions that give a static (`&'static BitmapDecoder`). `load_bitmap_from_decoded`
  is gone: `Bitmap::from_decoded` copies through `load_bitmap_from_pixels`. Direct2D and Quartz
  still give a decoder of their own (`BitmapDecoder::Decoder`: WIC with an imaging factory per
  thread, and ImageIO thumbnails at the decode size), linked with those backends, because their
  loading decodes another way (under the lock of the backend, or drawn into the surface); folding
  the decoding into their loading needs a run of their start-up and of their threads on Windows and
  on macOS.

The rule of section 10, item 10, applies to each: what few applications use is not reached from
what every application runs.

Measured on macOS (arm64), Skia, `dist`, `__text` of the link map, the top of the images stack
against main:

| Build | Before the review (against `655933e33`) | After (`dbeac7a1b` against `ef5a56e4e`) |
|---|---:|---:|
| hello world | +125,824 | +12 |
| `hello_window` | +9,936 | +12 |

The 12 bytes are `bitmap_decoder` of the render interface of Skia, the query of section 10, item
10 (three instructions that give the static decoder); nothing of the loader, the cache, the
workers, the fetcher or its native session is linked. A `release` build was not measured: its
thin link-time optimisation works on parts of the program and may keep the hooks.

### 4.39 The colour picker is built for size

`ferroui-controls-color-picker` runs when a picker is shown, and one part of it runs for every pixel: the bitmaps of the spectrum. In a
crate built for size those would have been slower, so the work for a pixel was reduced first (`spectrum_pixels.rs`, `color_picker_helpers.rs`):
what is the same in a row or for a third component is computed once, whole rows are copied, and the conversion of the colors is the one of
`ferroui-base`, which stays at `opt-level = 3`. The pixels are the same, bit for bit.

| Bitmaps of 512 by 512 pixels | Before, `opt-level` 3 | Now, crate at `z` | Speedup |
|---|---:|---:|---:|
| Box, hue and value | 11.6 ms | 3.3 ms | 3.5x |
| Ring, hue as the third component | 24.6 ms | 18.6 ms | 1.3x |

The crate is at `opt-level = "z"` in `dist` and `dist-pgo`. In the library of FerroUI.DotNet it had 1,336,271 bytes with unwinding
and has about 440,000 in `standard` with `dist` (section 3.8). Both changes are in that number; what the level alone gives is not measured.

### 4.40 One body for all value types, again

What a property does was written once and compiled for each type of value. Section 4.4 moved the parts that do not look at a value into shared
code; this section is about the parts that do. The library of FerroUI.DotNet shows the cost best, since all controls are in it:
`scripts/archive_copies.py` counts the copies of each generic function that its functions keep. Before (`dist-unwind`, macOS on arm64):

| Function | Copies | kB |
|---|---:|---:|
| `drop_in_place` | 13,132 | 2,074 |
| `FnOnce::call_once` (closures given as function pointers) | 15,960 | 1,484 |
| `__property_first_use` | 2,376 | 414 |
| `ValueStore::set_local_stored_value_compact` | 148 | 357 |
| `AnyValue::any_value_eq` | 3,786 | 354 |
| sorts of the standard library (`quicksort`, `drift::sort`) | 89 | 355 |
| the 24 functions of `StyledCodec` | 366 | 1,250 |
| `interpolation_handler`, `Animator::apply`, `neutral_value` | 54 | 295 |

What changed, in the order of the bytes:

- **A styled property is compiled once for each storage type.** `StyledCodec` is implemented for the type a value is kept in
  (`StyledValue::Storage`), not for the type of the property. Enumerations share `EnumValue`, references `StoredRef` and `StoredWeakRef`, and
  the types few properties have `StoredShared`; a type with a form of its own keeps it, so a read is what it was.
- **Untyped values are compared by one body.** `any_value_eq` had the type check and the downcast in each copy; a copy is the comparison only.
- **An untyped value is its own `Any`.** `AnyValue` had a function for each type that gave the value as `dyn Any`, and with it a second table of
  methods for the type. The value is upcast instead, which needs neither; only what stands for another value (a member of the table of an
  enumeration, a resource of .NET) says which. `is` and `downcast_ref` are one function for all types. It asks the type of the value first, so a value
  of the type is found with one call through its table instead of two. In the library of FerroUI.DotNet before (standard, 22 December, without
  link-time optimization): 2,976 functions with 35,840 bytes and 2,503 tables with 80,096 bytes, none of them equal to another, and 3,325
  places with 54 bytes on average. Expected: 0.12 to 0.15 MB less; not built and not measured yet.
- **A stored closure has no second copy of its code.** The table of a `dyn Fn` has a slot for `FnOnce::call_once`, which consumes the closure and
  which nothing can call through an `Rc`. The compiler fills it with a copy of the closure's code, and no linker finds that it is dead. In the
  same library 3,329 functions with 382,124 bytes were named by such a slot alone. Where one crate keeps closures of many types, they are trait
  objects of one method now (`stored_call.rs`), and the cast to an interface, which held a function and nothing else, is that function with an
  adapter:

  | Closures | Tables | Copies, bytes | The same after folding equal functions |
  |---|---:|---:|---:|
  | Handlers of routed events | 212 | 38,272 | 38,272 |
  | Casts to interfaces | 117 | 24,188 | 24,188 |
  | Functions of composition expressions | 163 | 21,116 | 772 |
  | Class handlers of properties | 179 | 11,736 | 288 |
  | Casts of boxed values | 42 | 6,012 | 400 |
  | Orders of values | 20 | 4,572 | 4,572 |
  | Conversions with a state | 14 | 1,776 | 1,776 |
  | Together | 747 | 107,672 | 70,268 |

  The slots and the tables of the casts to interfaces are 15,696 bytes more. A closure without a state has the same code in both slots, which a
  linker that folds equal functions would keep once; the one in use does not. Not built and not measured yet. What is left are the closures
  whose type is part of the API (`Rc<dyn Fn(..)>`), in about 900 places.
- **Sorts of few items share one body** (`shared_sort.rs`). The sort of the standard library is about 4 kB for each type of item and each order.
  The shared one sorts the numbers of the items and moves the items once. Sorts over many items keep the other one.
- **A run of an animation is compiled once.** `AnimationRun` has the time, the iterations, the delay and the state; the part for a type is
  the interpolation and the write.
- **One animator runs the steps of .NET** for all types. The value goes through as it was given, so nothing depends on its type.
- **The graph of a custom effect is loaded by one body**, with a table of the parameters of the effect.
- **The properties of server objects are descriptions.** Each of 245 properties had four closures, a cell made on first use and a panic text:
  294 kB. It is a static with plain data: the block that has the field, the place in it, and one function for each type of field
  (`server_property!`). This is in every application, also in hello world. A batch starts the animation of any property through one function.
- **Animating a property of the composition is one function for all classes.** The 33 generated classes had the search for a name, the
  start of an animation, its way into the batch and the implicit animation written out for each property. A class has a table of its
  animated properties with the flag of each (`start_property_animation`), and one of those that can be read by name; a setter calls one
  function where the property has an implicit animation. Writing changes, starting an animation and finding a property by its name had
  121 kB before, the plain values included, which are written as they were.
- **Values .NET gives at the priority of a style or an animation are an entry of the store.** Each of 23 types had a subject, an observer and
  an entry for its values, 229 kB, all for one exported function. An entry of untyped values now has no source and is given each value; the
  box of the value before comes back and is used for the next one, so nothing is allocated for a number that changes.
- **A class is registered by one function.** The initialisation of 365 classes had 180 kB; in the classes of `ferroui-base` the entry in
  the table of handle types was written out each time, about 280 bytes.
- **The steps of the property store that do not look at a value are written once.** The store had 2,280 kB in functions with twenty or more
  copies, 1,207 kB of them for one storage type alone (82 types). The disassembly of one copy of the write of a local value, 2,508 bytes,
  showed the search in the list of effective values twice, the slab of a large value, the entry of the slot and three ways to the value
  before. Two things stay in the copy: the write into a slot that is there, with the same instructions as before, and the first write of a
  property the store has nothing for, which makes fewer calls than before. Telling of a change, a value at the priority of an animation, a
  value a style gives and the fields of a coerced property are one function with the typed step given to it. Estimated 300 to 350 kB.
- **A direct property is a getter, a setter and an unset value.** 74 value types had about 330 kB in what is around these: the search for the
  property a class has, the check of the class and of a read-only property, markers, conversion, the states of a binding value, data
  validation, clearing and binding. All of it is in `direct_property.rs` once, and one typed function (`route_write_direct`) calls the setter
  with one of four inputs. An untyped operation chooses between the store and a direct property itself, so nine entries of the table of
  each value type are gone. The parts of a property all value types have are first in it, so code that reads only these is the same for all of
  them. A property of a class and a value type is a view of the one of the value type: 122 of them had the construction written out. A read
  or a write on an object whose class declared the property asks nothing, where it compared the bases before; on a derived class it is one
  search where it was one search and two walks over the bases. Estimated 230 kB.
- **The first use of a property is a description.** 1,791 accessors had 357 kB in their first call: the initialisation of the class, the
  second look at the cell, ten options with their defaults, the write of the cell and the registration of the type of the values, about 200
  bytes each. `__property_first_use` of an accessor now gives the cell it has in a register anyway, the class, the function that registers
  and what the type of the values has to one function for all. A property with a default value and nothing else, as four in five are, names
  its class, its name and the value; the options are written once for each storage type. The inlined part of an accessor is what it was:
  the read of the cell and a call. Estimated 200 kB.
- **A place that makes something is a size and a call.** The library has 22,300 of them, 19,200 with a size known when it is compiled. Each
  had the call of an empty function, the alignment, a look for null and, for 14,800, a call with both numbers for the case without
  memory: 440 kB. The allocator (`ferroui_system::memory`) never answers a size of its lists with null, so the compiler leaves the look
  and the case out; it takes the size alone. With whole-program optimization the lists themselves would be written out at each place,
  about 100 bytes for a new block and 60 for a freed one, 3 MB together. The functions of the allocator are not inlined for that reason. The
  instructions of a block made and freed are those of the library without that optimization (14.4 against 14.5 billion in the same run).
  A block above 2,048 bytes can be null as before: a picture with a wrong size is refused, not a fault.
- **A fault in code that is copied has no position.** Of 37,300 places that end the process with a text, 50 lines of the source make 45 %:
  small functions that are inlined, and functions made for each type. Each place kept its position (24 bytes) and the instructions that
  load it, and for a missing value the text and its length. `ferroui_system::cell::RefCell` is the cell of the standard library with one
  function for all borrows that fail, and `ferroui_system::expected!` is `Option::expect` with the text in a function of its own. The 43
  files with the most copied borrows use the cell for their private fields (9,186 places), and 29 lines use the option (5,698 places). A cell
  of a public function stays the one of the standard library. The instructions of a borrow that succeeds are the same, compared in a small
  program; a build with debug assertions still tells the position. Estimated 240 kB, also for applications in Rust.

**Exported functions.** 1,754 functions of the C ABI had 1.23 MB of code and their closures 0.24 MB: a function that reads one property had
1,100 bytes, of which most found the object, gave a handle, or made a text for a failure. These are one function each now (`shim.rs`,
`error.rs`, `handles.rs`): the object of a handle with the check of its class in one look into the table, a handle for an object the
caller keeps (no reference is counted for a moment), a text into a buffer, and each failure with a fixed text, which allocates nothing.
A failure is one pointer, so an object or a failure is returned in two registers. Bytes of a function and instructions of a call, measured
with the real files over small stand-ins for the framework (Rust 1.90, arm64, whole-program optimisation):

| Function | Bytes, unwinding | Bytes, abort | Instructions of a call, abort |
|---|---:|---:|---:|
| reads a number | 248 -> 188 | 200 -> 136 | 115 -> 92 |
| writes a number | 216 -> 164 | 168 -> 120 | 119 -> 96 |
| gives an object, first class of its kind | 900 -> 448 | 756 -> 364 | |
| gives an object | 536 -> 448 | 392 -> 364 | 224 -> 178 |
| takes an object | 852 -> 388 | 732 -> 280 | |
| reads a text | 408 -> 296 | 332 -> 216 | 189 -> 176 |
| asks for the length of a text | the same | the same | 450 -> 338 |
| parses a text | 588 -> 460 | 504 -> 416 | |

A copy of these that comes back is counted by the same script, `--limits` with a file of names and the most copies there may be. The bytes after
are not measured yet; the figures above are from the archive and need no build.

### 4.41 What only a document read at run time asks the metadata for

The declaration of a type for markup (`ferro_markup_type!`) is one table for three readers: the markup compiler, the run-time loader and the
bindings by name. A table is data with pointers to functions, so each entry is linked with the table, whoever reads it.

**The typed path of a property.** `MarkupProperty::typed_path_element` adds a property to a binding path in its typed form, so that a binding
whose path is this property alone is evaluated without a box. Every entry kept `TypedClrPropertyInfo` and `TypedBindingExpression` for its
two types. The one reader that needs all of them is the run-time loader. A compiled document names the typed functions itself, and takes the
entry from the table only for a getter that can fail or for none. The feature `typed-path-metadata` of `ferroui-base` records them all, and
the feature `runtime` of the loader enables it; without it the table has the entry in those cases alone. In the library of FerroUI.DotNet
it was 920,689 bytes, 7,104 functions and constants:

| | Functions | Bytes |
| --- | ---: | ---: |
| `TypedClrPropertyInfo` as a property (get, set, name, box) | 759 | 200,420 |
| Constants (tables of functions, the entries' types) | 1,851 | 133,429 |
| Closures: getter, setter and entry of each property | 984 | 128,728 |
| Reading the source into the slot (`read_into_slot`) | 112 | 62,072 |
| Writing the target to the source (`write_target_to_source`) | 112 | 60,692 |
| All others | 3,286 | 335,348 |

It has the loader without its feature `runtime`, as the library of the C ABI with `markup` has now: the documents they read bind to objects of
another language, which have no Rust type. A path to a property of a Rust type in such a document has the element with boxes, which gives the
same values and is the one paths of more than one property always had there.

**Members a document finds by name.** Constructors with arguments, methods and static properties are read by the loader and by a binding of
FerroUI that names a method. The library of a language that compiles its documents itself and runs its bindings itself has neither. With the
feature `compiled-documents` of `ferroui-base` the declarations of the framework record none of the three, 556 kB once the loader is gone; `named-members` records
them again, and `own-markup` of FerroUI.DotNet enables it, as its documents are documents of FerroUI. So the libraries .NET loads
have them today and the sets a program is linked with do not. No program in Rust has the feature: the tables are as they were.

Expected for `standard-macos` with `dist`: 36,221,048 bytes less about 921,000 of code and constants, and less of `__unwind_info` and of the
list of pointers. It is **not built yet**, so the recorded size is the one before. `scripts/dotnet_size_gate.py features` fails when one of
the two comes back.

### 4.42 The library of FerroUI.DotNet with a recording of what runs

The library has all controls, and an application runs a small part of it. rustc makes all of it for speed, as it can not know which part that is.
The machine outliner over all code (4.35) makes it a fifth to a quarter smaller, but takes pieces out of hot loops too, each a jump there and back.
`scripts/dotnet_profile.py` tells rustc what ran (`-C profile-use`, 4.37), and has only functions that never ran made for size:

1. `record` gives the wrapper for a build that counts, and `use` the one for a build with the recording: the usual build with
   `RUSTC_WORKSPACE_WRAPPER=<path>`. Only the members of the workspace see it. A flag of Cargo would run the build script of `skia-bindings`
   again, which builds Skia.
2. `run` starts the programs a recording is made of with the library that counts: all operations of the benchmarks, the first window, and a window on the
   screen that shows each control with each theme, scrolls, types, animates and draws (`benchmarks/FerroUI.DotNet.Tour`). It takes three minutes and
   needs a screen.
3. What the runs wrote is made into the recording by `merge`, `crates` says how much of each crate ran, and `check` whether the functions of a
   library have the names of the recording. With `merge --rare 100` a function no part of which ran a hundred times counts as one that never ran.
4. `scripts/native_build.py build --recording <folder>` builds the library of the packages with it, and has similar functions share a body (below).

Four things decide whether it works, and `scripts/test_dotnet_profile.py` tests each of them:

- **The names.** A function is found in the recording by its name, which has the identity of its crate in it (`-C metadata`). Cargo gives another
  one with another wrapper, so the wrapper gives its own, the same in both builds.
- **The version of LLVM.** `llvm-profdata` 22 writes a file rustc 1.90 (LLVM 20) does not read. rustc only warns and builds the library as
  if there were no recording. `merge` and `use` have rustc read the file and fail when it does not.
- **Never is never.** The pass that marks functions for size (`-hot-cold-split`) looks at how often a function is *called*. One that is called three
  times and goes round 1.6 million times counted as cold and was 8 % slower. With `-profile-summary-cold-count=0` only what never ran is cold.
- **No cache of crates in front.** `sccache` keeps a crate by the arguments it was called with and does not see those the wrapper adds, so it could give
  one that does not count. The wrapper fails when `RUSTC_WRAPPER` names it.

The pass can also move the blocks that never ran out of the functions that did. That gave no bytes (362,788 against 362,332), so
`-hotcoldsplit-threshold=1000000` keeps them where they are, and a function that ran has no call more. The outliner of arm64 works by itself on functions
that are marked for size and on no others, so it needs no option.

Measured with a library of two crates made for this: 60 types with the same generic work, three of which run in the recording. macOS arm64,
`lto = "fat"`, one unit, abort. All in one session with other work on the machine, ten turns, the best of each:

| Build | `__text` | What the recording ran | What it never ran |
| --- | ---: | ---: | ---: |
| As today | 632,988 | 53.8 ms | 101.1 ms |
| Outliner over all code | 409,132 | 60.9 ms (+13 %) | 113.0 ms (+12 %) |
| Recording alone | 506,944 | 52.7 ms (-2 %) | 107.0 ms (+6 %) |
| Recording, outliner over all code | 343,968 | 56.5 ms (+5 %) | 133.5 ms (+32 %) |
| Recording, what never ran for size (this one) | 362,332 | 54.8 ms (+2 %) | 132.1 ms (+31 %) |

2 % is the noise of this session. 33 of the 39 functions that ran and were still there had the same instructions with and without the marks;
the other six had been copied into all their hot callers, and what was left of them had a count of zero.

The last column is the price: **what the recording never ran is a third slower when it does run.** So a recording has to run everything that is to stay
fast: the times of all operations, the first window, every control once, and frames of real windows with the renderer that ships. A crate of which nothing
can run where it is made is named with `--without` and is built as before. `crates` shows what a recording leaves out, before a library is built with it.

**The library itself**, `standard-macos` with `dist` for arm64, each from the same source; bytes of the stripped library, and the 120 operations of the .NET
benchmarks against the library of 24 December, five turns, geometric mean:

| Build | Bytes | Instructions | Time | Operations with over 0.5 % more, less |
| --- | ---: | ---: | ---: | ---: |
| Everything in 4.44, nothing recorded: what the packages have | 32,270,328 | 0.9996 | 0.993 | 1, 6 |
| The same, similar functions with one body | 31,263,096 | 1.0012 | 0.998 | 15, 5 |
| That, and functions marked `#[cold]` made for size | 30,800,760 | 1.0073 | 1.022 | 54, 5 |
| A recording of the tests, the benchmarks and two starts, similar functions with one body | 30,850,440 | 0.9084 | 0.907 | 3, 92 |
| A recording of the benchmarks, two starts and the window, with `--rare 100`, the same otherwise | 28,836,168 | 0.9074 | 0.900 | 2, 92 |

The control, a second copy of the first library, gave 1.0000 and 0.995. The two builds in the middle do not pay: what they save takes time from functions that run
often, as nothing says which those are. With a recording the functions that ran are faster by a tenth, since the compiler copies into them what they call most, and
the rest is small. The two operations that need more with the last library are "inherit a value" (3.4 % of 279 instructions) and "attach: Button" (1.0 %). A start of the
application of the benchmarks, ten turns, has 1,060 million instructions with it and 1,063 with the first library, and the same time (110 ms) and memory (48.9 MB).
Without the tests the recording is smaller and better: they run much once that no application waits for. A smaller limit for what is copied into callers that run often
(`-hot-callsite-threshold=1000` instead of 3,000) gave 66,048 bytes and is not used.

**Similar functions.** Most copies of generic code differ in the addresses they use: another table, another function that is called. For those the compiler can
write one body that is given the addresses, and for each copy an entry that gives its own and jumps (`-enable-global-merge-func` of LLVM, `ONE_BODY` in
`scripts/native_build.py`); the linker keeps one of the equal bodies. Every body is made from its own function, so two that are not equal after all stay two.
Only macOS has a linker that folds what is left equal, and without that the library would be larger. An entry has two instructions for each address and the jump. A
function of fewer than 30 instructions of the compiler, or with more than six such addresses, stays as it is. In a crash report such a body has the name of one of its
functions with `.Tgm` behind it.

**What is open.** The packages are built without a recording: nothing gives `native_build.py` one. A release would build the library that counts, run the programs above
with it, and build again: 11 minutes for a library and three for the programs on a machine with eight processors. A recording is not for the repository: it has 40 MB,
and a function that changed since it was made is built as if there were none. Whether one made on macOS serves the libraries of other systems is not checked.

### 4.43 An application in .NET has the part of the library it uses

.NET finds the functions of a native library by their names while the program runs, so the library has everything any application could
ask for (section 3.8). An application compiled ahead of time is linked like one in Rust, and it can have the library in it. That alone gave
nothing: the C# called the library through a table with the addresses of all functions, and the start of the library named every window
system, renderer, theme and class.

**The calls, in two forms from one source.** The generator (`AbiBinder.cs`) writes each function of the C ABI as a method with two bodies:
a call through the table, and a direct import (`FerroAbi.Linked`). `FerroUI.DotNet.IsLinked` decides between them. It is a property with a
constant body and a `FeatureSwitchDefinition`: a program .NET compiles while it runs sees `false` and has the table, and the compiler
ahead of time puts `true` in its place when `FerroUI.DotNet.Deploy.targets` finds the archive (`libferroui_dotnet.a`, `.lib`). Nothing is set
by the application. What the compiler does not reach has no import, and the linker leaves the function out. Both forms check at the start
that library and assemblies are of the same list of functions: the table by its fingerprint, the linked form by
`ferro_dotnet_linked`.

**What needs what.** Each thing the library started with is reached now from the code of the application that needs it. The table of functions
offers all of them, so a program that loads the library sees no difference.

| What | Is there for | Where it is said |
| --- | --- | --- |
| A window system, renderer, theme, the Inter fonts, the color picker | the call that chooses it (`UsePlatformDetect`, `new FluentTheme()`, `WithInterFont()`) | `offered.rs` |
| A class of FerroUI with its part of the theme (section 3.7) | the use of the .NET class | a type map the generator writes (`FerroClassMap`), one entry for each class |
| What the binding has for a class: its events, its connection with .NET, its members, its collection of parts | the same entry, with those of the classes above | `class_parts.rs`, `object_parts.rs` |
| How a kind of value is written, read and coerced | the first property with such values | `BY_USE` and `COERCERS` in `slots.rs` |
| The parts of collections, the conventions for numbers, the calls of converters | the first property with such values | `brought` in `bind.json` |
| A table of callbacks (bindings, styles, kept values, resources, input) | the first use of the .NET class that answers them | `receivers` in `bridge.json` |

An entry of the type map is an attribute of itself: the compiler keeps the type of an entry but not the table of its methods, so no object of it
can be made by its type, while the attributes of a type it keeps are made with their code. The library enters the classes when it is loaded, before
a theme is made.

**In .NET** a program had code for what no line of it uses for three reasons, and each has one rule now. A chain of `? :` over types keeps every branch, and
an `if` over `typeof` only those whose type is made. A static field with a delegate keeps what it calls, so it is set by the code that needs
it. Each generic collection over another type of values is 2 to 4 kB, so types with one representation share one.

**For every library of the C ABI**, linked or loaded: the names of properties are one text and not a table of addresses, which the loader had to
correct at each start (19 kB), and the table of threads of handles is zero at first and no part of the file (16 kB).

**What is not reached this way.** A document loaded at run time names its classes in a text the compiler does not read, so a program with the library
linked into it has no loader: `AvaloniaRuntimeXamlLoader`, and `AvaloniaXamlLoader` for a document without a compiled form, throw `XamlLoadException`.
With `PublishTrimmed` alone the loader is there when the application needs it, and the `Avalonia.*` assemblies and that of the application are then kept
whole; a class only a document names in another assembly needs a `TrimmerRootAssembly` item for that assembly
([1.6](dotnet-build-configuration.md#16-documents-axaml)).

**Looked at and left out.** These stay in every program although the smallest one does not use them (kB of the archive that hang on each alone, computed):

| What | kB | Why it stays |
| --- | ---: | --- |
| Reading and writing PNG, JPEG, GIF, BMP, ICO and WBMP | 911 | The renderer names them in its table of functions. The functions of .NET for bitmaps could bring them, but bitmaps are also made without those: the window system reads the picture of a clipboard or of a drag, the renderer reads the noise of the acrylic material, a text can be converted to a bitmap; and the icons of windows, menus and the tray, cursors and pictures that are given away are written as PNG. A text box reads the clipboard and a window has an icon, so nearly every application would have the formats all the same, and a way that was forgotten would be a picture that is not there |
| The conversions of values from text and from other types | 754 | They are registered in four lists. By the first use of a type each would come by itself, but one that is missed no longer converts, without a word |
| Addresses (`url`, with the names of hosts) | 199 | Nine places use it |
| Combining two geometries | 159 | `Border` draws every frame with unequal corners or thicknesses with it |
| What finds the values between two of an animation, for each kind of value | 404 | An application without animations has it: a page transition can be written as a text, and the panel of a carousel moves its pages with one. The same window in Rust does not have it |
| The base class of menus, in an application without a menu | 580 | Every control has a property with a context menu as its value. The compiler of .NET keeps the entry of an abstract class when a class that derives from it is only named. `Contacts` has a menu and needs it |

**Linked and started** (macOS arm64, 25 December 2026, stripped; the starts are in
[dotnet-build-configuration.md](dotnet-build-configuration.md#trimming-the-native-side)):

| Application | FerroUI.DotNet, the library in the program | The library beside it | Official packages, one processor | Factor |
| --- | ---: | ---: | ---: | ---: |
| `HelloWorld` | 22,376,432 | 38,479,776 | 24,260,272 | 0.92x |
| `Contacts` | 24,691,104 | 39,947,440 | 24,424,816 | 1.01x |
| `EveryControl` | 27,055,056 | 38,825,856 | 25,679,248 | 1.05x |

Of the smallest one 17.33 MB are the library (12.43 MB from Rust, 4.90 MB of Skia and the other C and C++ parts), 5.70 MB .NET with the program, and 0.38 MB what the linker adds (its
map; these add up to more than the file, as parts of it are zero and take no place in it). The hello world in Rust, without Skia and with another theme, has 8.47 MB in the same count:
1.47 times as much for the .NET one.

`Contacts` had 24,904,512 bytes while the text of an effect was read with all registered effects, 19 of them with their shaders. .NET has a class for `blur` and `drop-shadow` alone, and
any other text was an error there before, too; it now asks for those two (`Effect::parse_described`).

Each application shows its window, and ends with an error when no frame of it was drawn within ten seconds. `scripts/dotnet_published.py` publishes them, trimmed and compiled ahead, with
these packages and with the official ones, and compares the sizes of the files. It fails where one is not published or does not draw, and with `--check` where one grew by more than 1 %.

#### Applications that are not compiled ahead

Without a linker on the machine the library stays as the package has it, and only a whole file can stay behind. This is what the parts of the library
would weigh as files of their own, loaded when the application first names them (macOS arm64, `fast-release` with unwinding; the references of the
archive, `scripts/archive_graph.py`; the whole is 80.57 MB):

| Part | Its file | Names the library exports for it |
| --- | ---: | ---: |
| Theme Material | 7.67 MB | 3,410 (0.43 MB) |
| Theme WinUI | 4.54 MB | 2,575 (0.33 MB) |
| Theme macOS | 4.22 MB | 2,520 (0.32 MB) |
| Theme Fluent | 2.39 MB | 2,097 (0.26 MB) |
| Theme Simple | 1.88 MB | 1,962 (0.25 MB) |
| Skia | 3.39 MB | 1,221 (0.08 MB) |
| Vello | 3.05 MB | 327 (0.03 MB) |
| XAML at run time | 2.94 MB | 611 (0.06 MB) |
| The Inter fonts | 1.88 MB | 35 |
| The color picker | 1.41 MB | 1,141 (0.13 MB) |
| Dialogs | 0.94 MB | 892 (0.10 MB) |

The proposal, in the order of what it gives: the themes Material, WinUI and macOS as files of their packages (17.38 MB less in the library with
what only these three share, 0.48 MB of names more), because an application has one theme; then Vello beside Skia (3.05 MB), because an application on a desktop draws with one of them; then the fonts,
which are data. The rest is smaller than what a second file costs in the packages. A file of this kind is linked against the library of the same build and
refuses any other (the fingerprint above). **Not built.**

### 4.44 What the library of FerroUI.DotNet had for nobody

Section 3.8 says what the library is made of. These parts of it had no reader, or stood in it many times.

**The end of the file** (macOS). The linker writes a table with the start of every function, 148,408 bytes, for debuggers and for tools that
write out the calls of a program that ended; `-no_function_starts` leaves it out (`scripts/dotnet_linker.py`). The names of a crash come from the symbols
that are kept beside the package (docs/dotnet-build-configuration.md, section 2.4), which have the table. The signature has one number of 32 bytes for each page of
the file. The linker takes pages of 4 kB, a processor of Apple has pages of 16 kB, and the packages sign with those now
(`scripts/native_build.py`): 177,656 bytes less of 258,120. The library is loaded and verified as before, and whoever ships an application can still sign it anew.

**Equal functions.** The linker of Apple gives functions with the same code one copy with `-O2`, which rustc does not pass
(`scripts/dotnet_linker.py` does). A function whose address is a value of its own keeps it: only those a compiler marked as having no address that
counts are folded, which are those of generic code.

**One body for all types.** The pieces below were made again for each class or type, and the type decided nothing but a number or an address in them.
Where such a piece runs in a frame, it is as it was.

| Piece | Copies | What it is now |
| --- | ---: | --- |
| The entry of a class for the interfaces it lists (`register_class::init`) | 510 | A class that lists none has no call for it, and the others call one function (`ValueTypes::register_deferred`) |
| The virtual members of the automation peers | 82 classes | A class names the members it overrides (`ferro_overrides!`), and has no body of its own for those it does not |
| The place of an argument of a member called by its name | 2,641 | One function finds it by the type that is asked for, `ArgumentPlace::find`; what is generated for a member has the call of the member and the clone |
| A value a member gives back | 1,778 | `ValueTypes::unwrapped` takes the box, so that no caller has the code that drops it |
| Sorting of lists that are sorted once, or on demand | 11 places | One body for elements of one size (`SharedSort`). So have the few rectangles of a frame, the rules of a style set and the values of an element that leaves its styles since: 18 more places, 77 kB of code in a hello world. A list that is in its order already is only looked through |
| An object as an interface (`ferro_*` functions that take one) | 75 | One conversion, and one list of the views |
| The shader of an effect of an application | 19 | One function that is given the two that depend on the type |
| A property that gets another owner | 285 | `FerroPropertyRegistry::add_owner` |
| The check of a value an application sets on a property | 969 | Once for each type of values, in the write of a local value (`ValueStore::set_local_stored_value`), which is there for each of them anyway. As a function of its own before the write it cost 9 instructions for each change of a property that refuses nothing (434, and 425 without it); the code of the style benchmarks is 564 bytes smaller without it |

**The tables of Unicode** are two-stage tables whose first and second stage were one array of 32 bits. Their places fit into 16 bits, and the values, of which a
table has a few hundred, stand once in a list of their own: 289,840 bytes are 149,520. A lookup has one load more and two checks of a place less, as
`UnicodeTrie::new` checks all entries when the table is compiled: 14 instructions instead of 17 for a character of the first plane, over half as many lines of
the cache. `scripts/convert-unicode-tries.py` writes the tables and compares all 1,114,112 code points with the original.

**Together**, `standard-macos` with `dist` for arm64: 33,676,344 bytes are 32,270,328, and 32,100,848 as the packages sign it. Of the 1,406,016 bytes, 1,082,020 are
code and 140,080 constants. No operation of the .NET benchmarks needs more instructions (0.9996 in the middle of 120). The hello world of Rust without Skia went
from 9,276,672 to 8,996,432 bytes with the same changes: most of them are in FerroUI and not in the binding.

### 4.45 Rust 1.101.0 upgrade and binary-size features (2026-12-30)

Upgrading the workspace MSRV from Rust 1.89 to **Rust 1.101.0** (LLVM 23.1.8, Cargo 1.101.0) enabled four targeted binary-size optimizations measured on Linux x86_64 across HelloWorld samples and `control-catalog-desktop` (baseline Rust `1.100.0` vs unmodified Rust `1.101.0` vs final Rust `1.101.0`):

1. **`trim-paths = "object"` (Cargo 1.101, RFC 3127) in `[profile.release]`:** Inherited by `dist`, `dist-pgo`, `browser`, and `-unwind` profiles and synced to downstream apps via `scripts/apps/sync-workspace.py`. Strips all host workspace, Cargo registry (`137 -> 0` in `hello-world`), and `OUT_DIR` absolute paths from `.rodata` location/panic tables while keeping compiler diagnostics un-remapped for IDE navigation and `warnings_gate.py` (`-7.6 kB` stripped in `release`, `-3.3 kB` in `dist` on `hello-world`, scaling with CI/developer prefix depth).
2. **`#[optimize(size)]`, `#[optimize(speed)]` (RFC 2412), `core::hint::cold_path()` (Rust 1.95), and `#[inline(never)]` on `async fn` `poll` (Rust 1.101):**
   - Added `core::hint::cold_path()` to the first-use initialization branches of `ferro_property!`, `ferro_routed_event!`, and `ferro_class!`.
   - Added `#[optimize(size)]` to out-of-line cold setup/adapter/registration functions (`__property_first_use`, `first_use`, `routed_event::register`, `nullable_operation` `-30.5%`, `TypedConvert::conversion::adapter` `-16.8%`, `BuiltInExpressionFfi::new`, `register_types`, 117 existing `#[cold]` functions, and 4 cold D-Bus portal `async fn`s in `ferroui-freedesktop` with `#[inline(never)] #[optimize(size)]`).
   - Added `#[optimize(speed)]` to `spectrum_pixels` and `place_in_ring` inside `ferroui-controls-color-picker` (`opt-level = "z"` in `dist`), restoring full optimization on the per-pixel HSV spectrum fill.
   - **Empirical rule ("Goldilocks Law"):** Because `#[optimize(size)]` attaches LLVM `minsize`, placing it on thin dispatchers that repeatedly call `LocalKey::with`-backed property accessors (`ferro_properties!::__register_properties`, `ferro_class!::init`) or on tiny 1–3 line inlineable wrappers prevents `LocalKey::with` from inlining (`278x -> 692x`, adding `+52 kB` `.eh_frame` and `+385 kB` unstripped symtab). Restrict `#[optimize(size)]` to out-of-line (`#[inline(never)]`), function-pointer/table targets, cold `async fn` state machines, compiled XAML builders, and medium-to-large cold bodies.
   - Measured impact on `hello-world` alone: `-68.9 kB` stripped (`-98.7 kB` `.text`) in `release`, and `-83.9 kB` (`-105.2 kB` `.text`) in `dist`.
3. **Emitting `#[optimize(size)]` in compiled XAML codegen (`rust_emitter`):** Emits `#[optimize(size)]` on generated compiled XAML builders (`populate_*`, `build_*`, `*_deferred_*`, `*_content_*`, `*_part_*`, `*_unit_*`, `*_value_*`, `*_selector_value_*`, `try_load`, `register_compiled_xaml`) and regenerates the four checked-in theme `compiled_xaml.rs` files (`WinUI`, `MacOS`, `Fluent`, `Simple`; `+5,404` attribute lines). Unlike Cargo profile overrides, `#[optimize(size)]` travels in the generated code itself so application crates (such as `control_catalog`, where 219+ compiled XAML pages dropped `9.057 -> 6.650 MB`, `-26.6%`) and downstream apps automatically get `-Oz` on compiled markup in both `release` and `dist` (`ferroui_themes_winui` dropped `2.319 -> 1.615 MB`, `-30.4%`, in `release`).
4. **Profile-driven cold-crate `opt-level = "z"` in `[profile.dist]` and `[profile.dist-pgo]`:** Added documented `opt-level = "z"` overrides for cold Linux D-Bus/portal/dynamic-loader crates (`zbus`, `zbus_utils`, `zruntime`, `ferroui-freedesktop`, `x11-dl`, `sysinfo`, `wayland-cursor`, `wayland-protocols`, `wayland-protocols-wlr`, `wayland-protocols-misc` — keeping `ferroui-x11`, `ferroui-wayland`, `wayland-client`, `wayland-backend` at `opt-level = 3`) and cold on-demand auxiliary UI crates (`ferroui-controls-{context-help,wizard,keytips,webview,pdf,markdown,inking,map}`, `ferroui-printing`, `ferroboard-core`, `ferroboard-controls`, `ferroui-linuxframebuffer`). Saved `-567.7 kB` (`-658.1 kB` `.text`) on `hello-world` `dist` alone.

**Measured Linux x86_64 results (`dist` fat LTO, stripped, `panic = "abort"`):**

| Target | Rust `1.100.0` | Rust `1.101.0` unmodified | Rust `1.101.0` final | Delta vs `1.101.0` base | Delta vs `1.100.0` | `.text` vs `1.100.0` |
|---|---:|---:|---:|---:|---:|---:|
| `hello_window` (Skia, no theme) | 20,013,800 B | — | **19,376,904 B** | — | **-636,896 B (-3.18%)** | **-754,896 B (-4.99%)** |
| `hello-world` (XAML, WinUI, Skia) | 21,767,720 B | 21,765,992 B | **21,110,728 B** | **-655,264 B (-3.01%)** | **-656,992 B (-3.02%)** | **-780,832 B (-4.84%)** |
| `hello-world-builders` (Skia) | 22,122,120 B | 22,122,024 B | **21,466,184 B** | **-655,840 B (-2.96%)** | **-655,936 B (-2.97%)** | **-780,192 B (-4.76%)** |
| `hello-world-component-host` (Skia) | 22,187,944 B | 22,185,832 B | **21,529,512 B** | **-656,320 B (-2.96%)** | **-658,432 B (-2.97%)** | **-782,768 B (-4.76%)** |
| **`control-catalog-desktop` (Skia)** | **86,507,264 B** | **86,424,832 B** | **82,171,904 B** | **-4,252,928 B (-4.92%)** | **-4,335,360 B (-5.01%)** | **-4,956,192 B (-9.08%)** |

In `release` (thin LTO, 16 CGU, stripped), `hello-world` (`vello-gpu`, pure Rust) dropped `29,774,896 -> 29,185,040 B` (`-589,856 B`, `-1.98%`, `.text` `-2.85%`), Skia HelloWorld variants dropped `-170` to `-251 kB` (`-0.73%` to `-0.96%`), and `control-catalog-desktop` dropped `103,756,536 -> 100,219,000 B` (`-3,537,536 B`, `-3.41%`, `.text` `-4.05 MB` / `-6.33%`).

**Opt-in Rust `1.93–1.101` flags evaluated (not enabled globally):**
- **`-C embed-metadata=no` (Rust 1.101.0):** Shrinks `.rlib` files by **-73.8%** (`ferroui-geometry`: `977,018 -> 255,586 B`; combined `.rlib`+`.rmeta` `-42.5%` target-dir disk savings), with `0 B` impact on final executables (Cargo integration remains nightly `-Zembed-metadata`).
- **LLD `--icf=safe` / `--icf=all` on `hello-world` `dist`:** `-155,200 B` (`-0.74%`) for `--icf=safe` and `-494,496 B` (`-2.34%`, `20.62 MB`, smoke-tested clean under Xvfb) for `--icf=all`; left opt-in pending C++/Skia address-identity review (section 5.6).
- **`-C jump-tables=false` (Rust 1.93.0):** Reduced `.rodata` by `-82.1 kB` on `hello-world` `release`, but grew `.text` by `+99.0 kB` for a net **`+15.1 kB` regression** — not recommended.
- **`-C force-unwind-tables=no` on Linux `x86_64` `dist`:** `0 B` saved under fat LTO because `libstd` bitcode carries `uwtable = 2` (section 4.7).

### 4.46 Round 2: Linux vs macOS gap, dead-code/dedup cuts, inverted `dist` profile, and Linux DT_RELR/LLVM 23 recipes (2026-12-30)

An unstripped `dist` ELF and whole-program LLVM IR dominator audit of `hello-world` (`21.11 MB` after section 4.45 vs `8.996 MB` on macOS ARM64 Quartz) accounted for the entire `+12.11 MB` Linux x86_64 gap:

- **Skia + HarfBuzz C++ (`+5.42 MB`):** macOS `8.996 MB` uses the native OS Quartz backend (no Skia/HarfBuzz); macOS with Skia is `~14.1 MB`. Pure-Rust `hello-world` (`--no-default-features --features vello`, CPU mode) on Linux x86_64 drops Skia C++ completely (`16.02 MB` default `dist`, `14.70 MB` with Linux LLD/LLVM 23 flags below).
- **Linux ELF `.eh_frame` + `.eh_frame_hdr` (`+2.15 MB`):** `2.41 MB` on Linux x86_64 vs `0.26 MB` Mach-O compact unwind on macOS ARM64.
- **Linux ELF `.rela.dyn` (`+1.13 MB` in `hello-world`, `7.57 MB` in `control-catalog-desktop`):** `52,582` 24-byte `R_X86_64_RELATIVE` entries in `hello-world` (`314,657` entries, `9.2%` of binary, in `control-catalog-desktop`) vs Mach-O chained fixups. LLD `-Wl,-z,pack-relative-relocs` (`DT_RELR`, glibc >= 2.36) compresses this by **98.0%–98.8%** (`-1.23 MB` on `hello-world`, `-7.48 MB` on `control-catalog-desktop`).
- **Linux desktop platform stack (`+~2.2 MB`):** D-Bus (`zbus` + `zruntime` + `ferroui-freedesktop` `1.61 MB`), Vulkan (`ferroui-vulkan` + `ash` `0.51 MB`), and X11/OpenGL (`0.50 MB`) vs `~0.4 MB` macOS `ferroui-native`.
- **Uninverted `[profile.dist]` (`opt-level = 3` on non-hot crates):** hundreds of non-hot framework/control/platform/application crates were still compiled at `opt-level = 3`.

Round 2 implemented three cross-platform code/profile improvements plus verified Linux LLD/LLVM 23 shipping recipes:

1. **Dead-code, dependency, and monomorphization cuts (Round 2A, `-262.3 kB` on `hello-world` `dist`):**
   - Disabled `zbus`'s unused default `tracing` feature (`default-features = false, features = ["default-rt", "proxy", "service", "object-manager"]`), eliminating `tracing`, `tracing-core`, `tracing-attributes`, and `zruntime/tracing` completely from Linux desktop builds.
   - Restored lazy registration for `AsyncBitmapImage` and the seven XAML `TypeConverter`s (`BitmapTypeConverter`, `IconTypeConverter`, `FerroPropertyTypeConverter`, `FerroUriTypeConverter`, `FontFamilyTypeConverter`, `PointsListTypeConverter`, `TimeSpanTypeConverter`) via concrete `ValueTypeRegistration` impls (`register_used` on first `new()` + `ValueTypes::register_table` for `full-reflection`), removing `BitmapTypeConverter`, `AsyncBitmapImage`, and `StandardWebResourceLoader` (`-151 kB`) from apps without XAML `<Image Source="..."/>`.
   - Replaced `async move` coroutine wrappers in `ferroui_system::task::executor::{handle_future, result_future}` with Pin-projected `HandleFuture<F>` / `ResultFuture<F>` structs whose `Future::poll` carries `#[optimize(size)]` (previously `105.8 kB` / 30 instances in `hello-world` `dist`, `445.3 kB` in `control-catalog-desktop` `release`).
   - Added `#[inline(never)] #[optimize(size)]` non-generic `load_device_fn_v1_0` / `load_device_with` helpers in `ferroui-vulkan` to collapse `4x -> 1x` `ash::tables::DeviceFnV1_0::load_erased` (`89.9 kB`).
   - Replaced 4 cold startup/window `sort_by`/`sort_by_key` calls in `ferroui-x11` (`x11_egl_helper.rs`, `x11_window.rs`) with two-pass partitioning and `min_by`.
2. **Expanded surgical `#[optimize(size)]` (Round 2B, `-74.8 kB` on `hello-world` `dist`):**
   - Added `__ferro_markup_invoke_fn!` in `src/FerroUI.Base/metadata/markup_macros.rs` so reflective `MarkupInvoke` thunks (`parse`, `events`, `constructors`, `properties`, `static_properties`, `methods`, `indexers`) and `notify_property_changed` compile with `#[optimize(size)]` across every crate.
   - Marked missed nested `fn` items in `src/FerroUI.Base/data/core/value_type.rs` (`display`, `from_text`, `nullable`, `to_rc`), cold X11 startup/AT-SPI async methods (`x11_at_spi_accessibility.rs`, `x11_platform.rs`, `x11_window.rs::with_mode`), and `accessibility_adapter.rs` value/provider helpers with `#[optimize(size)]`.
3. **Inverted `[profile.dist]` and `[profile.dist-pgo]` with Rust 1.101 `#[optimize(speed)]` on hot `FerroUI.Controls` loops (Round 2C, `-1.10 MB` on `hello-world` `dist`, `-8.33 MB` cumulative Round 2 on `control-catalog-desktop` `dist`):**
   - Set `[profile.dist]` and `[profile.dist-pgo]` base to `opt-level = "s"` (matching `[profile.browser]`'s hybrid philosophy), explicitly pinning hot core/property/styling/compositor/rendering/text/SIMD/data-grid/editor-core/XAML-startup crates to `opt-level = 3` (every tier documented per section 10, rule 8), adding `ash` and `ferroboard-core-ferro` to the `opt-level = "z"` cold tier, and annotating 69 hot per-frame layout, render, text-layout, and lifecycle methods across 19 `FerroUI.Controls` files (`Border`, `StackPanel`, `Grid`, `TextBlock`, `Panel`, `Canvas`, `DockPanel`, `WrapPanel`, `VirtualizingStackPanel`, `Image`, `Shape`, `Decorator`, `Control`, `TemplatedControl`, `ContentPresenter`, `ScrollContentPresenter`, `TextPresenter`, `ScrollBar`, `BorderRenderHelper`) with `#[optimize(speed)]`.
   - **Alternating 3x A/B performance verification (`ferroui-frame-benchmarks` `frames`, `GATE_FRAMES=60 GATE_WARMUP=20`, raster 2560x1640, Round 1 `dist` baseline vs Round 2C `dist`):**
     - `startup/controls`: `1102.5 -> 1058.0 ms` (**`-4.04%` faster**, `show_ms` `-7.75%`)
     - `startup/tiles`: `6835.5 -> 6644.0 ms` (**`-2.80%` faster**)
     - `frames/cards`: UI `6.161 -> 5.835 ms` (**`-5.29%`**), wall `86.745 -> 86.325 ms` (**`-0.48%`**)
     - `frames/deep`: UI `0.893 -> 0.812 ms` (**`-9.05%`**), wall `9.310 -> 8.700 ms` (**`-6.55%`**)
     - `frames/list`: UI `0.272 -> 0.247 ms` (**`-9.40%`**), wall `12.156 -> 12.286 ms` (`+1.07%`)
     - `frames/rows`: UI `11.761 -> 11.813 ms` (`+0.44%`), wall `19.295 -> 19.613 ms` (`+1.65%`)
     - `frames/text`: UI `13.560 -> 13.737 ms` (`+1.30%`), wall `39.169 -> 39.318 ms` (`+0.38%`)
     - `frames/wall`: wall `10.318 -> 9.319 ms` (**`-9.69%`**), startup `1194.7 -> 1181.4 ms` (`-1.12%`)

**Measured Linux x86_64 Round 2 results (`dist` fat LTO, stripped, `panic = "abort"`):**

| Target | Rust `1.100.0` | Round 1 `1.101.0` | Round 2 `1.101.0` default | Delta vs Round 1 | Delta vs `1.100.0` | `.text` vs `1.100.0` |
|---|---:|---:|---:|---:|---:|---:|
| `hello_window` (Skia, no theme) | 20,013,792 B | 19,376,896 B | **18,095,008 B** | **-1,281,888 B (-6.62%)** | **-1,918,784 B (-9.59%)** | **-2,054,080 B (-13.57%)** |
| `hello-world` (XAML, WinUI, Skia) | 21,767,712 B | 21,110,720 B | **19,673,600 B** | **-1,437,120 B (-6.81%)** | **-2,094,112 B (-9.62%)** | **-2,203,376 B (-13.65%)** |
| `hello-world-builders` (Skia) | 22,122,112 B | 21,466,176 B | **19,972,928 B** | **-1,493,248 B (-6.96%)** | **-2,149,184 B (-9.72%)** | **-2,259,472 B (-13.78%)** |
| `hello-world-component-host` (Skia) | 22,187,936 B | 21,529,504 B | **20,033,792 B** | **-1,495,712 B (-6.95%)** | **-2,154,144 B (-9.71%)** | **-2,265,776 B (-13.78%)** |
| `hello-world` (`vello` CPU, pure Rust) | — | — | **16,024,208 B** | — | — | `.text` 11,318,130 B |
| `hello-world` (`vello-gpu`, pure Rust) | — | — | **20,397,840 B** | — | — | `.text` 14,300,466 B |
| **`control-catalog-desktop` (Skia)** | **86,507,256 B** | **82,171,896 B** | **73,838,136 B** | **-8,333,760 B (-10.14%)** | **-12,669,120 B (-14.65%)** | **-13,137,408 B (-24.06%)** |

In `release` (thin LTO, 16 CGU, stripped), Round 2A + 2B saved an additional `-146 kB` to `-351 kB` on top of Round 1 (`hello-world`: `25.62 -> 25.05 MB`, `-2.22%`; `hello-world-vello`: `29.77 -> 28.83 MB`, `-3.16%`; `control-catalog-desktop`: `103.76 -> 99.92 MB`, `-3.70%`, breaking below `100 MB`).

**Opt-in Linux x86_64 LLD / LLVM 23 shipping recipes (`dist`, glibc >= 2.36, Xvfb smoke-tested):**

| Target + Linux recipe | Stripped size | Delta vs Round 2 default | Delta vs `1.100.0` | `.text` | `.rela.dyn` + `.relr.dyn` |
|---|---:|---:|---:|---:|---:|
| `hello-world` + `DT_RELR` (`-fuse-ld=lld -Wl,-z,pack-relative-relocs`) | **18,440,112 B** | -1,233,488 B (-6.27%) | -3,327,600 B (-15.29%) | 13,942,578 B | 25,552 B (-98.0%) |
| `hello-world` + `DT_RELR + ONE_BODY + --icf=safe` (zero speed tradeoff) | **18,377,168 B** | -1,296,432 B (-6.59%) | -3,390,544 B (-15.58%) | 13,896,034 B | 25,152 B (-98.0%) |
| `hello-world` + `DT_RELR + ONE_BODY + --icf=safe + Machine Outliner` | **18,057,072 B** | -1,616,528 B (-8.22%) | -3,710,640 B (-17.05%) | 13,105,874 B | 25,152 B (-98.0%) |
| `hello-world` + `DT_RELR + ONE_BODY + --icf=all + Machine Outliner` | **17,535,408 B** | -2,138,192 B (-10.87%) | -4,232,304 B (-19.44%) | 12,762,418 B | 25,144 B (-98.0%) |
| `hello-world` (`vello` CPU) + `DT_RELR + ONE_BODY + --icf=safe + Outliner` | **14,701,752 B** | -1,322,456 B (-8.25%) | — | 10,408,866 B | 16,544 B (-98.5%) |
| **`control-catalog-desktop` + `DT_RELR + ONE_BODY + --icf=safe + Outliner`** | **64,280,008 B** | **-9,558,128 B (-12.94%)** | **-22,227,248 B (-25.69%)** | **37,640,752 B** | **89,480 B (-98.8%)** |

### 4.47 Round 3: Intrusive `Ref<T>`, cold VTables, `#[ferro_override]`, thin D-Bus, and LLVM size pass (2026-12-31)

Round 3 (`#2613`) removes structural OOP, generic, and Linux D-Bus overhead while keeping the zero-regression performance bar intact:

1. **Intrusive `Ref<T>` (`ObjectHeader` + non-null VTable + `ferro_ref_drop_slow`):** Replaces `Rc`-backed `Ref<T>` / `WeakRef<T>` with an 8-byte intrusive pointer over a 24-byte `ObjectHeader` (`strong`, `weak`, `drop_fn`) and non-null `vtable` / `type_info` cells on `FerroObject`. Collapses thousands of monomorphized drop glues onto one shared `ferro_ref_drop_slow`, cuts `startup/tiles` heap by ~50–60 MB, and speeds up tree attach/clear/propagation workloads.
2. **Cold VTable splitting (`InputElement`, `AutomationPeer`) & `#[ferro_override]`:** Splits infrequently overridden virtual slots into shared `&'static *ColdVTable` sub-tables via `ferro_class! { ... cold { ... } }`, updates `scripts/generate_dotnet_bridge.py` to auto-discover cold VTable blocks for `bindings/dotnet/native`, and applies `#[ferro_override]` across framework subclasses with item-start-aware macro scanning (ignoring `fn` in type/const/parameter contexts and bailing safely on item-level macros).
3. **`StoredRc` reverted in favor of zero-copy inline/16-byte storage:** `SharedForm` keeps `const`-evaluated `TypeId::of::<T>()`, while `Rc<T>` / `Option<Rc<T>>` stay in their native 8/16-byte storage without arena spills or re-entrancy regressions.
4. **Opt-in thin Unix-socket D-Bus wire client (`ferroui-freedesktop`, `dbus_wire`, `--features thin-dbus`):** Eliminates `zbus` / `zvariant` from minimal Linux desktop apps when full portal/IME/AT-SPI D-Bus services are not needed, keeping `dbus_wire` crate-internal (`pub(crate)`) with 16 MiB frame bounds, checked arithmetic, forward-progress array guards, `ferro_thread_local!`, and Lean 4 proofs (`FerroLean.Src.FerroUIFreeDesktop.DbusWire`).
5. **Custom LLVM size pass (`tools/ferroui-llvm-pass`):** Preserves non-call VTable loads across monomorphic devirtualization, tracks opaque `ConstantAggregate`/`ConstantExpr` VTable escapes, and gates `FerroRelativeVTablePass` to ELF non-Large `dso_local` defined functions lowered via `@llvm.load.relative.i32`.

### 4.48 Round 4: Cold base VTables, unified cold `StyledValue` storage, scalar `ValueTypes` de-mono, and lazy composition hooks (2026-12-31)

Round 4 (`#2616`) completes the polymorphism and generic-storage trimming stack:

1. **Cold base VTable sub-tables (`StyledElement`, `Visual`, `Layoutable`, `Control`):** Splits cold virtual methods into shared `&'static *ColdVTable` pointers across the four highest-fanout base classes and updates `bindings/dotnet/native` (`managed.rs`, `managed_events.rs`, `managed_interfaces.rs`, `managed_trees.rs`, `managed_selection.rs`) via `scripts/generate_dotnet_bridge.py` auto-discovery.
2. **Unified cold `StyledValue` storage (`StoredSharedPure`) & `ValueTypes` scalar de-monomorphization:** Moves cold framework value types (`BoxShadow`, `BoxShadows`, `Quaternion`, `Transitions`, `NameScopeRef`, `ThemeVariant`) onto shared storage while keeping hot `FontFamily` in `stated_with_comparison` (avoiding `+87.7%` local-write regressions), collapses scalar `ValueTypes` conversion/display/order adapters into a shared runtime dispatcher with a fast same-type path in `ValueTypes::compare`, and keeps `AnyValue` equality helpers at `#[optimize(speed)]`.
3. **Lazy subsystem hooks & Markup/Vello trimming:** Lazily hooks `RevealFocus`, `SystemBackdrop`, composition lights, painted composition brushes (`IServerPaintedBrush`), and custom effect graphs; deduplicates `MarkupType` thunks; gates optional Vello OpenGL/threads; uses direct PNG acrylic noise; and regenerates `src/FerroUI.Compositor/generated/composition_visual.rs`.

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

This section is for applications in Rust. For one in .NET on the packages of FerroUI.DotNet see
[dotnet-build-configuration.md](dotnet-build-configuration.md).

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
  trim-paths = "object"

  [profile.dist]
  inherits = "release"
  opt-level = "s"
  lto = "fat"
  codegen-units = 1
  strip = "symbols"
  panic = "abort"

  # Hot framework core, rendering, text, SIMD, and XAML-startup crates stay at `opt-level = 3`
  # (hot `FerroUI.Controls` layout/render/lifecycle methods use `#[optimize(speed)]`; section 4.46).
  # Copy the complete `[profile.dist.package.*]` block from FerroUI's root `Cargo.toml`
  # (or run `scripts/apps/sync-workspace.py`).
  [profile.dist.package.ferroui-base]
  opt-level = 3

  [profile.dist.package.ferroui-compositor]
  opt-level = 3

  # Compiled theme markup runs once: theme crates, cold Linux D-Bus/loader crates (`zbus`,
  # `ferroui-freedesktop`, `x11-dl`, `ash`, etc.), and cold on-demand crates use `"z"` (sections 4.14, 4.45, 4.46).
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
- `opt-level = "s"` for the *entire* program (including core/rendering crates) makes it smaller
  still, but costs about 19 % of processor time in layout and rendering
  (`docs/porting/desktop-performance.md`, section 4.1) and is not used. Instead, both `dist` /
  `dist-pgo` (section 4.46) and `browser` use a hybrid three-tier layout: `opt-level = "s"` base,
  `opt-level = 3` for the hot core/rendering/text/SIMD/XAML-startup crates, `#[optimize(speed)]` on
  hot `FerroUI.Controls` layout/render/lifecycle loops, and `opt-level = "z"` for cold theme,
  dialog, Linux D-Bus/loader, and auxiliary crates — cutting `-1.44 MB` on `hello-world` and
  `-8.33 MB` on `control-catalog-desktop` while improving `startup/controls` (`-4.0%`) and
  `startup/tiles` (`-2.8%`).
- On Linux x86_64 targeting glibc >= 2.36 (Ubuntu 22.10+, Debian 12+, Fedora 37+) with LLD, pass
  `RUSTFLAGS="-C link-arg=-fuse-ld=lld -C link-arg=-Wl,-z,pack-relative-relocs -C link-arg=-Wl,--icf=safe -C llvm-args=-enable-global-merge-func"`
  to compress `.rela.dyn` via `DT_RELR` (-98% relocation tables) and merge identical safe functions
  with zero hot-path overhead (`hello-world` `19.67 -> 18.38 MB`, `-6.6%`). Adding
  `-C llvm-args=-enable-machine-outliner=always` (LLVM 23+) further reduces `hello-world` to
  `18.06 MB` (Skia) / `14.70 MB` (`vello` CPU) and `control-catalog-desktop` to `64.28 MB`
  (`-25.7%` vs Rust `1.100.0`; section 4.46).
- An application that has its pictures and fonts on disk instead of in the executable can register
  them with the asset loader at start (as the browser host of the catalog does).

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
   54.9 kB at one call site (#1549, item 6). The same holds for the cold branch of an inlined function: a
   property accessor (`ferro_property!`) was inlined with the registration its first call makes,
   and moving that branch to one out-of-line function per property (`__property_first_use`) took
   117,632 bytes of code out of the macOS dist hello world (2026-12-05).
   A generic instance is also compiled once per crate that uses it (`dist` shares no generics), and
   with the optimisation level of that crate: a theme crate is built for size (`opt-level = "z"`)
   and `ferroui-controls` for speed. A value type of one crate whose property is declared in another
   keeps the code of the property (its routes, the boxing of its values, the raising of its
   changes, its nullable form) in the crate of the property, where it was before the type moved,
   and the crate of the type compiles only its markup. Case: the `DensityStyle` of the four themes,
   one enum in `ferroui-controls` whose property each theme declares and whose nullable form each
   theme registers (#1279). Measured on the macOS dist hello world (WinUI theme): this form adds 224
   bytes (the markup of the enum, compiled in `ferroui-controls` for speed, boxes the enum with a
   second copy of its `AnyValue` code); the code of the property compiled in `ferroui-controls`
   instead (a non-generic registration there) added 2,148, and one attached styled property of
   `ferroui-controls` added 3,676.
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

10. **Do not add a member that few applications call to the trait of an object the platform
    creates at start-up; reach it through one accessor, and keep the platform's part to a query.**
    Every member of a trait object's vtable is in every application that creates the object,
    called or not, with all the code it reaches: Rust removes no unused vtable entry. Declare
    the member on the extension trait (`ClipboardExtensions`), reach the framework's object
    through an accessor of the trait that returns it (`IClipboard::as_clipboard`), and give the
    platform a query the framework's on-demand code builds on (`IClipboardImpl::change_count`)
    rather than the behaviour. Keep the common path free of the feature: no hook in its
    operations and no field in the start-up object; the feature's state lives beside it (the
    listeners of `content_changed` in a table of the thread), and a platform that needs extra work
    for it does it in its own implementation (`OwnClipboardChanges` on Android and headless). Where
    the common path must call optional code, it goes through a function stored when the feature is
    first used (`CONTEXT_MENU_OPENER` of `Control`). Case: `Clipboard.ContentChanged` declared on
    `IClipboard`, with the polling timer of macOS behind `IClipboardImpl`, added 8,384 bytes of code
    to the hello world `dist` of macOS, which never listens (#1264); with a hook in its operations
    and two fields in `Clipboard` it still added 272.

    Where the optional part belongs to the platform (an implementation in a backend crate), the
    call that asks for it is a method of a builder extension of a crate that knows the backend
    (`AppBuilderDesktopExtensions` of `ferroui-desktop`, `BrowserAppBuilder` of `ferroui-browser`,
    re-exported by the `ferroui` prelude), not an inherent method of `AppBuilder`: the extension
    registers the platform's service once the platform is set up and then turns on the part of
    the controls, which knows no platform. The platform's implementation is then named only from
    that call, so an application links it when it makes the call and not otherwise, with no Cargo
    feature. Name each such call for what it does, and let a broader call include the narrower
    one rather than make one stand for the other. Case: `IPlatformAccessibilitySettings` (#1829,
    #1832), registered by `with_accessibility_settings()` (the system contrast and scroll bar
    style) and by `with_text_scaling()`, which calls it and then turns on the text scaling of the
    controls: a member of `IPlatformSettings` added 24 bytes and the registration of the service at
    the start of the macOS platform 940 bytes to the hello world `dist` of macOS.

11. **Prefer compiler/language features and toolchain passes over invasive manual boilerplate for
    OOP generics and root trimming.** Share identical-layout handle storage via
    `#[repr(transparent)]` wrappers (`StoredRef`, `StoredWeakRef`) with zero-cost trusted property
    reads (`StyledValue::from_storage_trusted` / `with_storage_trusted`), replace per-`(TOwner, T)`
    trait-object vtables with typed `unsafe fn(&FerroObject)` function pointers + shared owner
    checks (`DirectPropertyBase`), constant-fold type predicates with `TypeId::of::<T>()` instead
    of `&dyn Any` downcast chains (`both_not_a_number<T>`), outline cold first-use registration
    (`#[cold] #[inline(never)]`), keep optional dialog/subsystem metadata lazy, and keep
    `--cfg ferroui_no_reflection` compiling cleanly for compiled-only builds (section 4.35).

12. **Document and propagate every binary-size, startup, and compiler/toolchain optimization across
    all three repositories.** A pull request that adds or changes an optimization technique, build
    flag, Cargo profile, or toolchain pass must update:
    - `wieslawsoltes/FerroUI`: `docs/binary-size.md` (or the relevant guide under `docs/porting/`),
      `docs/apps.md`, and `CONTRIBUTING.md`;
    - `FerroUI/docs`: `docs/content/next/performance/size.md`, `build-profiles.md`, and
      `measure.md` (plus the active release directory when applicable);
    - `FerroUI/templates`: template manifests (`Cargo.toml`), build profiles/flags, `README.md`,
      and `CONTRIBUTING.md`.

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
