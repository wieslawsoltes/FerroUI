# FerroUI binary size and startup time: measurements (P1), proposals (P2) and results (P3)

Commit measured: `48507636f39523f8fd7dc74f7690ab1f1f9aff9f` (main).
Machine: Apple M3 Pro (11 cores, 18 GB), macOS 26.6 (25G72), rustc 1.90.0, release profile
`lto = "thin"`, `codegen-units = 4`.

The machine was shared with three other workers during the whole session. Every build and every
timing run was made while holding the shared cargo lock, so no other *build* ran concurrently, but
the load average never dropped below 4 (it is printed with each measurement). Timings are medians
of 7 or 9 warm launches; a difference below about 5 % between two configurations is noise.

Everything in this report is **measured** unless a line says *estimated* or *not verified*.
Sections 0 to 5 are the measurement pass on `main` at the commit above; section 6 is the
optimisation pass that followed it, with the before and after numbers.

## 0. Method and tools

All tools are private to the work area (`/private/tmp/claude-501/ferroui-work-perf-bin/tools`) and
nothing was added to the product code for the measurements.

| Tool | Purpose |
|---|---|
| `symsize.py` | Per-symbol size attribution from the symbol table of the unstripped binary (`nm -n`, size = distance to the next symbol in the section; sections from `otool -l`). Rust symbols are attributed to the crate named first in their path; C / C++ / Objective-C symbols to the static library (and, for Skia, the build target of the archive member) that defines them (`nm -A` of `libskia.a`, `libskia-bindings.a`, `libembedded_harfbuzz.a`, `libferro_native_osx.a`). |
| `modsize.py`, `v0size.py` | Per-module breakdown; `v0size.py` works on a second build made with `-C symbol-mangling-version=v0`, whose names keep the generic arguments (demangled with the system `c++filt`), so instantiations can be attributed to the type they are made for and closures to the module that defines them. |
| `ehcat.py` | Attributes the entries of `__eh_frame` (`dwarfdump --eh-frame`) to code families. |
| `perfhook.dylib` | A measurement-only interposer loaded with `DYLD_INSERT_LIBRARIES`. It prints the time since process start (`kinfo_proc.p_starttime`) of: its own constructor (dyld has finished loading; no code of the application has run), `+[NSApplication sharedApplication]`, `MTLCreateSystemDefaultDevice`, `-[NSWindow makeKeyAndOrderFront:]`, `-[NSApplication run]`, `-[NSApplication finishLaunching]`, the first `-[CAMetalLayer nextDrawable]` and the first `-[CAMetalDrawable present]`. |
| `startup.py` | Launches a binary N times with `FERROUI_SMOKE_EXIT_MS`, timestamps the marker line (`Window opened` / `App activated`) on its own clock and collects the hook lines; prints median / min / max and the load average. |
| `susp` + `sample` | `sample -wait` attaches too late to see the start of a process, so `susp` starts the program suspended (`POSIX_SPAWN_START_SUSPENDED`), `sample <pid> 6 1 -mayDie` attaches (1 ms interval), and the process is resumed. `sampleflat.py` reconstructs the per-stack self samples and sums them per phase (root-first) and per kind of work (deepest framework frame). |

Limits of the method:

* `DYLD_PRINT_STATISTICS` prints nothing on this macOS version (dyld 4 dropped it). The time before
  `main` is bounded by the hook constructor instead.
* `xctrace` was not used: `sample` from a suspended launch gave the full call tree at lower cost.
* **Time on glass could not be measured.** The presented handler of the first drawables reported
  `presentedTime == 0` on every run (the session has no visible display), so the last milestone is
  the return of the first `present` call, not the vertical blank at which the frame became visible.
* While `sample` is attached, every `dlopen` blocks in `dyld4::RuntimeState::notifyDebuggerLoad`
  (170 to 190 ms per run in total). Those stacks are excluded from the tables as a sampling
  artifact; absolute times therefore come from the hook runs, the *split* from the sample runs.
* Symbol-table attribution covers code and named data exactly. Private constants of Rust
  (`l_anon...` are not in the symbol table) are merged into the preceding named symbol; the
  "anonymous constant data" row is therefore a pool of string literals, tables and every
  `include_bytes!` asset, and is only split by the known sizes of the embedded files.

## 1. Size

Stripped sizes (`strip`, then ad-hoc re-signed): hello_window **22.77 MB**, themed_window
**48.48 MB**, control-catalog-desktop **85.32 MB**.

### 1.1 By component (MB of the unstripped binary's sections, and share)

| Component | hello_window | themed_window | control-catalog |
|---|---|---|---|
| ferroui-base (object model, property system, bindings, media, compositor) | 8.52 (38.7 %) | 18.11 (38.6 %) | 22.13 (26.5 %) |
| core / alloc / std / hashbrown instantiations (drop glue, closures, collections) | 2.81 (12.8 %) | 7.10 (15.1 %) | 9.36 (11.2 %) |
| ferroui-controls | 1.19 (5.4 %) | 3.43 (7.3 %) | 3.60 (4.3 %) |
| XAML pipeline code: xamlx + loader + markup-xaml + markup + roxmltree | 0 | 1.50 (3.2 %) | 1.51 (1.8 %) |
| themes and application crates (code only) | 0.01 | 0.04 | 1.28 (1.5 %) |
| Unwind tables (`__eh_frame`, `__unwind_info`, `__gcc_except_tab`) | 3.54 (16.1 %) | 8.24 (17.6 %) | 10.46 (12.5 %) |
| Anonymous constant data (embedded assets and markup, string literals, tables) | 0.89 (4.0 %) | 3.41 (7.3 %) | 30.03 (36.0 %) |
| Skia: core + utilities | 2.05 (9.3 %) | 2.09 | 2.11 |
| Skia: Graphite + SkSL + shared GPU code | 0.77 (3.5 %) | 0.77 | 0.77 |
| Skia: image codecs (libjpeg-turbo 0.51, libpng 0.14, wuffs 0.10, zlib 0.05) | 0.82 (3.7 %) | 0.82 | 0.82 |
| Skia: font manager (CoreText) | 0.03 | 0.03 | 0.03 |
| Skia: PDF back end | 0.00 | 0.00 | 0.00 |
| ICU code or data | 0.00 | 0.00 | 0.00 |
| HarfBuzz | 0.74 (3.4 %) | 0.75 | 0.77 |
| Native platform library (Objective-C++) + its Rust interop | 0.48 (2.2 %) | 0.50 | 0.50 |
| ferroui-skia / ferroui-harfbuzz (Rust back ends) | 0.11 | 0.11 | 0.11 |
| std runtime support (backtrace symbolisation, decimal) | 0.06 | 0.07 | 0.07 |
| Sections total | 22.01 | 46.91 | 83.42 |

Observations:

* **Skia is not the problem.** All of Skia is 3.7 MB, constant across the three applications. The
  PDF back end and the JPEG encoder are enabled as crate features but nothing references them, so
  the linker drops them completely (0 bytes of `pdf.*` members survive). ICU is not linked at all
  (`embed-icudtl` only matters with the `textlayout` feature). No Skia font data is embedded; the
  Inter font crate is not linked by any of the three applications.
* **The framework's own generic code is the problem.** ferroui-base plus the standard-library
  instantiations made for its types are 51 to 54 % of hello_window and themed_window.
* **Unwind tables are 16 to 18 % of the code-only binaries.** See 1.4.
* **The catalog is one third assets**: 18.06 MB JPEG, 5.30 MB TrueType (4.3 MB of it one CJK font),
  0.62 MB PNG, 0.37 MB ICO, 1.26 MB XAML of the sample and 1.15 MB XAML of the two themes, stored
  uncompressed. The upstream sample embeds the same files uncompressed.
* The embedded theme markup in themed_window is 1.15 MB (Simple 0.41 MB in 81 documents, Fluent
  0.75 MB in 86 documents; the example links both themes).

### 1.2 Where ferroui-base goes (themed_window, text only, 17.55 MB by first path component)

| Module | MB | Functions |
|---|---|---|
| `property_store` (`EffectiveValue<T>`, `ValueStore` generic methods, `BindingEntry<T>`, `LocalValueBindingObserver<T>`) | 6.14 | 16 491 |
| `data` | 4.53 | 9 479 |
| of which `data::core::value_type::ValueTypes` (conversion registry: registration code and conversion closures) | 2.58 | 5 640 |
| of which `TypedBindingExpression<T>` + `TypedClrPropertyInfo` | 0.97 | 2 549 |
| of which `BindingNotification::to_binding_value<T>` | 0.47 | 306 |
| `styled_property` (`StyledProperty<T>` routes) | 1.20 | 4 329 |
| `media`, `animation`, `ferro_object`, `metadata`, `ferro_property`, `ferro_property_metadata`, `direct_property`, `rendering` | 0.33 to 0.57 each | |

With the generic arguments visible (v0 build, attribution to the type an instantiation is made
for): `property_store` 6.80 MB, `data` 6.06 MB (the value type registry alone 3.67 MB including its
closures and their drop glue), `styled_property` 1.24 MB.

The property system is instantiated for **216 value types** in themed_window (219 in the catalog):
112 structs and enums, 46 `Option<value>`, 24 `Rc<dyn Trait>` / `Option<Rc<dyn Trait>>`,
17 `Option<Ref<class>>`, 11 primitives, 6 `Rc<T>`. Each instantiation of the store machinery costs
roughly 35 kB of code. The managed original shares one instantiation among all reference types;
here about 47 of the 216 are reference-like handles that each get their own copy.

### 1.3 Largest generic families (themed_window; type arguments erased)

| Family | Instances | kB |
|---|---|---|
| `core::ptr::drop_in_place<_>` | 11 926 | 1 936 |
| closures `FnOnce::call_once` (+ vtable shims) | 28 511 | 2 374 |
| `ValueTypes::register_object<T>` | 345 | 1 101 |
| `LocalKey::with` (nearly all of them closures passed to the value type registry) | 3 689 | 689 |
| `BindingEntry<T>::set_value` | 264 | 595 |
| `on_next` of the typed observers | 1 910 | 563 |
| `BindingNotification::to_binding_value<T>` | 306 | 466 |
| `EffectiveValue<T>::coerce_value` / `dispose_and_raise_unset` / `set_and_raise_core` | 264 each | 349 / 336 / 271 |
| `AnyValue::any_value_eq` | 1 991 | 332 |
| `ValueTypes::register_conversion` closures / `register_cast` closures / `register_nullable::unwrap` | 1 053 / 1 009 / 815 | 316 / 254 / 191 |
| `MarkupArguments::next<T>` | 301 | 279 |
| `register_class::init` / `__register_properties` | 343 / 188 | 229 / 210 |
| `into_markup_value<T>` | 307 | 164 |

Closures by defining item: the `MARKUP` metadata tables (property getters, setters, constructors
and methods of the markup type tables) 1.05 MB, the class vtable builders 0.46 MB.

**Markup metadata and untyped value conversion together** (value type registry 3.67 MB, `MARKUP`
closures 1.05 MB, `metadata::markup_type` 0.47 MB, `markup_types` tables 0.37 MB, class
registration 0.44 MB) are about **6 MB of themed_window (12 %)**, four times the code of the whole
XAML compiler and interpreter (1.5 MB). Removing the run-time parse therefore removes little code
by itself; the tables are what a run-time type lookup by name keeps alive (see P2, item 9).

### 1.4 Unwind tables

| Section | hello_window | themed_window | control-catalog |
|---|---|---|---|
| `__eh_frame` | 2.08 | 4.82 | 6.12 |
| `__gcc_except_tab` (landing pad tables) | 1.03 | 2.45 | 3.10 |
| `__unwind_info` (compact unwind) | 0.43 | 0.97 | 1.24 |

`__eh_frame` in hello_window holds 29 399 FDEs: 29 370 for Rust functions (of 49 118), 6 for the
13 000 C, C++ and Objective-C functions. 26 949 of the Rust FDEs describe a standard frame (frame
pointer set up at entry, callee-saved pairs in order) that the compact unwind encoding can express.
They are emitted anyway because rustc requests *asynchronous* unwind tables: the epilogue CFI
(`DW_CFA_remember_state` / `DW_CFA_restore_state`) cannot be encoded compactly, so LLVM falls back
to DWARF for every function that has an epilogue. clang requests synchronous tables on this target,
which is why the C++ code needs none. Verified on a small program: with
`-Z use-sync-unwind=yes` the FDEs of all its own functions disappear. The flag is unstable (see P2,
item 6).

## 2. Startup (warm)

### 2.1 Timeline (ms since process start, median of 9, load average 4.5 to 5.6)

| Milestone | hello_window | themed (Simple) | themed (Fluent) | control-catalog |
|---|---|---|---|---|
| dyld finished, no application code has run | 16 | 18 | 17 | 14 |
| `+[NSApplication sharedApplication]` entered (start of platform init) | 39 | 40 | 40 | 32 |
| `MTLCreateSystemDefaultDevice` entered / returned | 94 / 102 | 95 / 102 | 97 / 104 | 82 / 89 |
| main window ordered front (the application's "window opened") | 178 | 394 | 510 | 733 |
| `-[NSApplication run]` entered | 182 | 396 | 510 | 734 |
| `finishLaunching` returned | 199 | 412 | 526 | 747 |
| first `nextDrawable` returned (first render starts) | 222 | 432 | 539 | 790 |
| **first `present` returned (first frame submitted)** | **235** | **445** | **552** | **806** |
| marker line seen by the harness (`Window opened` / `App activated`) | 182 | 396 | 510 | 844 |

The first frame is submitted about 50 ms after the window-opened event (70 ms in the catalog). The
catalog prints `App activated` 38 ms *after* its first frame, so its 876 ms baseline overstated the
time to first frame by that much.

The Mach-O has one `__mod_init_func` section of six pointers (C++ static constructors of Skia,
HarfBuzz and the native library) and 27 kB of rebase information: static initialisation is not
measurable. The 14 to 18 ms before the first instruction of the application are process creation
and dyld loading 20 system dylibs.

### 2.2 Phases of the main thread (ms of wall time from the sample runs; sampling artifact excluded)

| Phase | hello | themed (Simple) | themed (Fluent) | catalog |
|---|---|---|---|---|
| before `main` (dyld) | 13 | 15 | 9 | 20 |
| platform init: native factory, `NSApplication` (56), Metal device (7 to 19), menu exporters | 92 | 76 | 69 | 75 |
| Skia platform init (13 of it `CTFontManagerCopyAvailableFontFamilyNames` in the font manager constructor) | 13 | 13 | 13 | 14 |
| `Application::initialize`: theme and application markup load | 0 | **189** | **260** | **503** |
| main window construction (`NSWindow` creation 25 to 38, window XAML in the catalog) | 44 | 40 | 35 | 49 |
| `Window::show`: styling, templates, first layout, native show | 24 | 39 | 28 | 44 |
| application builder, other | 11 | 12 | 1 | 18 |
| **sum before the run loop** | **197** | **384** | **415** | **723** |
| AppKit `finishLaunching` | 9 | 9 | 8 | 9 |
| run loop: dispatcher jobs (layout and render passes, timers) until exit | 26 | 25 | 19 | 77 |
| run loop: AppKit event handling and Core Animation commits until exit | 134 | 63 | 67 | 238 |

The sums before the run loop agree with the hook timeline (182 / 396 / 510 / 734). The two run-loop
rows cover the whole 1.2 s life of the process, including the close of the window, so only part of
them is before the first frame. Inside them: `-[NSApplication _reopenWindowsAsNecessary...]` (state
restoration, 17 to 35 ms blocked in `open`), `-[NSTextInputContext activate]` (7 to 54 ms), the
first compositor render on the main thread (16 to 65 ms including 5 to 9 ms of Metal pipeline
creation with a warm shader cache).

Registration is not a cost: `register_types()` of all crates 1 to 10 ms, class registration
(`register_class`, property registration) 7 to 12 ms, the value type registry 2 to 13 ms.

### 2.3 Theme and markup load

| | themed (Simple) | themed (Fluent) | catalog (both themes + App.xaml) |
|---|---|---|---|
| `FerroRuntimeXamlLoader::load_*` inclusive | 182 | 257 | 502 |
| parse (XML and markup extensions) | 6 | 17 | 18 |
| transform (compiler passes over the AST) | 151 | 216 | 385 |
| interpret (`Interpreter::populate`, object construction, property assignment) | 16 | 22 | 85 |
| share of the time to the window-opened event | 46 % | 50 % | 68 % |
| time spent in `malloc` / `free` / `realloc` during the whole run | 49 | 61 | 104 |

The transform passes are 80 % of the load. The catalog instantiates both themes at startup
(`App::initialize` reads the `FluentTheme` and `SimpleTheme` resources, as the upstream sample does:
Fluent 252 ms, Simple 159 ms), plus its own application markup. This whole row is what the
ahead-of-time compiler removes; only the "interpret" part (16 to 85 ms) has a counterpart in
compiled markup.

### 2.4 What the framework itself controls

In hello_window, 252 of the 366 sampled milliseconds have no framework frame below the system
frame doing the work: `NSApplication` initialisation, window server round trips, window creation,
Metal device creation, CoreText, state restoration. The framework's own Rust code (class
registration, property system, layout, compositor, text) is about 60 ms. Without markup, startup is
bounded by AppKit; with markup, it is bounded by the run-time XAML load.

## 3. Cold launch

Experiment (file `p1run.log`): a fresh copy of each stripped binary (new inode, page cache warm
because the copy was just written), launched three times with the hook; then the same file
re-signed in place with a new ad-hoc identity and launched twice.

| | hello (22.8 MB) | themed (48.5 MB) | catalog (85.3 MB) |
|---|---|---|---|
| launch 1 of a fresh copy: hook constructor / marker | 519 / 660 | 762 / 1129 | 1079 / 1930 |
| launch 2: hook constructor / marker | 14 / 167 | 15 / 387 | 16 / 831 |
| launch 1 after re-signing: hook constructor / marker | 445 / 606 | 605 / 972 | 820 / 1672 |
| launch 2 after re-signing: hook constructor / marker | 13 / 169 | 12 / 369 | 16 / 841 |
| cold penalty at the marker: fresh copy / after re-signing | 493 / 437 | 742 / 603 | 1099 / 831 |

* **The whole penalty is paid before the first instruction of the process** (the hook constructor
  moves from 14 ms to 0.5 to 1.1 s; the rest of the timeline is unchanged to within 10 ms).
* It is **not page-in**: the file content was in the page cache in every case, and re-signing the
  same warm file brings the penalty back.
* It is **not the Metal shader cache**: nothing after dyld changes, and pipeline creation is 5 to
  9 ms per launch. (Unbundled executables share one system cache directory; a first launch on a
  machine that never compiled these shaders was not measured.)
* It **scales with the size of the file**: about 0.3 s plus 6 to 10 ms per MB. The system log shows one
  `amfid` validation per cold launch (`... not valid: Error Domain=AppleMobileFileIntegrityError
  Code=-423 "The file is adhoc signed or signed by an unknown certificate"`), followed by
  `syspolicyd` notarization lookups: the kernel has the code signature of a new executable
  validated (every page hash of the file) before it runs, and caches the result per file until the
  file changes.

The 2 to 4 s reported for the first launch after a build is this validation of a just-linked
90 MB to 110 MB unstripped binary, plus disk read when the page cache does not hold the file
(*not measured*: `purge` needs root). Every megabyte removed from the binary removes 6 to 10 ms
from each first launch after an install or update; a real distribution (Developer ID signature,
notarization ticket stapled) pays the same hashing once per install.

## 4. Proposals (P2)

### 4.1 Profile experiments (themed_window unless stated; stripped size; startup = marker Simple / Fluent)

| Configuration | Size MB | Change | Startup ms | Clean build | Peak RSS |
|---|---|---|---|---|---|
| baseline: `lto = "thin"`, `codegen-units = 4`, `opt-level = 3` | 48.48 | | 377 to 396 / 483 to 516 | 515 s (all three) | not recorded |
| `opt-level = "s"` (thin, 4 units) | 44.87 | -7.5 % | 415 / 516 (baseline in the same lock hold: 377 / 483) | | 3.4 GB |
| `codegen-units = 1` (thin) | 44.07 | -9.1 % | 397 / 502 | | 4.2 GB |
| **`lto = "fat"`, `codegen-units = 1`** | **41.71** | **-14.0 %** | **388 / 491** | 874 s (all three) | 5.0 GB |
| fat, 1 unit, `opt-level = "s"` for the XAML pipeline crates only | 40.01 | -17.5 % | 390 / 506 | | 5.3 GB |
| fat, 1 unit, `opt-level = "s"` everywhere | 35.52 | -26.7 % | 382 / 500 | | 5.6 GB |
| thin, 4 units, `-Z use-sync-unwind=yes` (unstable flag, measurement only) | 46.36 | -4.4 % | 392 / 506 | | |

All three applications with fat LTO and one unit: hello_window 22.77 -> 19.85 MB (-12.8 %),
themed_window 48.48 -> 41.71 MB (-14.0 %), control-catalog 85.32 -> 77.07 MB (-9.7 %; -14 % of
its non-asset part). Marker 182 / 388 / 491 / 854 ms against 182 / 396 / 510 / 844 ms: unchanged
within noise. Fat LTO with `opt-level = "s"` gives 69.22 MB for the catalog (-18.9 %).

Run-time throughput proxy (the only one available without adding a benchmark: user CPU seconds of
the catalog selecting its 50 pages at 150 ms each, three runs): baseline 1.92 / 2.31 / 1.97,
fat + 1 unit 1.52 / 1.63 / 1.75, fat + 1 unit + `opt-level = "s"` 1.84 / 2.01 / 1.94. The proxy is
noisy (plus or minus 10 %), but it orders the three: fat LTO is no slower than today and probably
faster; `"s"` gives that gain back.

### 4.2 Ranked proposals

| # | Proposal | Measured effect | Risk / cost | Verdict |
|---|---|---|---|---|
| 1 | Release profile `lto = "fat"`, `codegen-units = 1` | -10 to -14 % size on all three, startup unchanged, CPU proxy not worse | Clean release build 1.7 times longer; link needs 5 to 6 GB. The profile is shared with the browser build (`scripts/build-browser.sh --release`), which was **not verified** with it | Pure win on desktop: implemented (P3 patch 1) |
| 2 | Move the type-independent parts of generic functions into non-generic functions (value type registry insertions, binding notification errors, markup value conversion, property registry) | See P3 | None: same statements in the same order | Pure win: implemented (P3 patches 2 and 3) |
| 3 | `opt-level = "s"` for the whole workspace (on top of 1) | A further -15 % (themed 41.7 -> 35.5 MB, catalog 77.1 -> 69.2 MB); startup unchanged | CPU proxy +19 % against fat LTO at level 3, i.e. back to today's level. No layout / render benchmark exists to quantify hot paths | Not a pure win. Owner decision; needs a render and layout benchmark first |
| 4 | `opt-level = "s"` only for xamlx, roxmltree, the markup crates and the themes (on top of 1) | -4 % themed, -0.4 % catalog; startup unchanged within noise | Touches code that is being replaced by the ahead-of-time compiler | Low value; skip until the compiler lands, then re-measure |
| 5 | Synchronous unwind tables | -4.4 % (2.5 MB of `__eh_frame` in themed_window) | Needs `-Z use-sync-unwind`, unstable; only panics (synchronous) unwind in this code base, so nothing would be lost | Blocked on the toolchain. Track the rustc flag; no action now |
| 6 | `panic = "abort"` | Not measured (estimate: the 2.5 MB of `__gcc_except_tab` plus the cleanup code, 8 to 10 %) | **Ruled out.** The framework's behaviour depends on unwinding: `catch_unwind` in `rendering/render_loop.rs:104`, `threading/dispatcher_main_loop.rs:79` and `:117`, `threading/dispatcher_task.rs:431`, around every native callback (`FerroUI.Native/callback_base.rs:23`) and in `clipboard_impl.rs:28`; the dispatcher re-raises panics of operations in their awaiters; 164 `should_panic` tests | No |
| 7 | Strip symbols in the release profile (`strip = "symbols"`) | The files on disk are 29 to 33 % smaller than cargo's default output (themed 68.3 -> 48.5 MB); every size in this report is already the stripped size | Panic backtraces lose function names. Diagnostics change | Do it at packaging time, keeping the unstripped binary or a dSYM; not in the profile |
| 8 | Drop Skia features (`pdf`, `jpeg`) | 0 bytes: the linker already drops the PDF back end and the JPEG encoder; the JPEG decoder is used | The only prebuilt Skia for aarch64-apple-darwin with Graphite is `graphite-jpegd-jpege-metal-pdf`; every other key returns 404, so any change triggers a Skia source build | No |
| 9 | Registration tables keep unused classes alive | An application that calls `register_types()` (every application that loads markup at run time) links the whole control set, all markup metadata and all conversions: ferroui-controls 1.19 -> 3.43 MB, ferroui-base 8.5 -> 18.1 MB between hello_window and themed_window | Inherent to looking types up by name at run time. Once markup is compiled ahead of time and the run-time loader is not linked, the tables can stay unregistered and the linker can drop what the compiled markup does not reference | For the ahead-of-time compiler work: generated code should reference types directly and must not call the crate-wide `register_types()`. Size effect *not measured* |
| 10 | One shared instantiation of the property store machinery for reference-like value types | *Estimated* 2 MB in themed_window (47 of 216 instantiations at about 35 kB each, plus their share of bindings) | A redesign of `EffectiveValue<T>`, `BindingEntry<T>`, `StyledProperty<T>` internals around an erased handle; touches the hot path with the one audited downcast | Worth a design note by the owner of the property system; not attempted |
| 11 | Further outlining inside the property store (`BindingEntry<T>::set_value` 2.2 kB x 264, `EffectiveValue<T>` methods 1.0 to 1.3 kB x 264, `ValueStore` generic methods) | *Estimated* 1 to 2 MB in themed_window | Hot path, port of generic upstream code; every split must keep borrow and re-entrancy order | Candidate follow-up, one function at a time with the property system tests |
| 12 | Lazy work at startup | Nothing found that upstream defers and FerroUI does eagerly: the Skia font manager is created at platform initialisation in both (13 ms, moves to first text measure if deferred), the catalog instantiates both themes in `App.Initialize` in both | | No change |
| 13 | Compress embedded assets | 25.6 MB of the catalog are assets, of which 18 MB already compressed JPEG | Upstream stores them uncompressed | No |

What dominates each number after these proposals:

* **Warm startup of a themed application** is the run-time markup load (46 to 68 % of the time to
  the first window). Nothing in this list touches it; it is the ahead-of-time compiler's to
  remove. The remainder (about 200 ms) is AppKit, the window server and Metal.
* **Cold launch** is code signature validation, proportional to file size: each MB removed saves
  6 to 10 ms on the first launch of a new binary.
* **Size** is monomorphised framework code. Compiler settings recover 10 to 14 % for free and a
  further 15 % at a CPU cost; structural reductions (items 9 to 11) are where the next 20 to 30 %
  would have to come from.

## 5. Commands

```sh
L="lockf -k /private/tmp/claude-501/ferroui-cargo.lock"
T=/private/tmp/claude-501/ferroui-work-perf-bin/tools
# baseline build of the three applications, stripped copies
$L $T/../build3.sh /private/tmp/claude-501/ferroui-work-perf-orig base
# size attribution
python3 $T/symsize.py base/themed_window --top 60 --members --libs skia=<libskia.a> skia-bindings=<libskia-bindings.a> harfbuzz=<libembedded_harfbuzz.a> native=<libferro_native_osx.a>
python3 $T/sizetable.py base/*.symsize.txt
python3 $T/modsize.py base/themed_window 2 ferroui_base 45
dwarfdump --eh-frame base/hello_window > eh.txt && python3 $T/ehcat.py base/hello_window eh.txt
# generic arguments: second build with v0 mangling
$L $T/xbuild.sh <src> x-v0 tc RUSTFLAGS=-Csymbol-mangling-version=v0 && python3 $T/v0size.py x-v0/themed_window 2 60
# timeline (hook) and split (sample from a suspended launch)
$L $T/m.sh base 9
$L $T/p1sample.sh && python3 $T/sampleflat.py p1/sample-hello.txt --thread Main --buckets $T/buckets-phase.tsv --rootfirst
# cold launch
$L $T/p1run.sh
# profile experiments (environment overrides, guarded against a Skia source build)
$L $T/xone.sh <src> x-fat1 htc CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
$L $T/cpu.sh x-fat1
```

Raw outputs are kept next to the tools: `base/*.symsize.txt`, `base/startup-final.txt`,
`p1/startup-buckets.txt`, `p1/startup-incl.txt`, `p1run.log`, `x-*/sizes.txt`, `x-*/startup.txt`,
`x-v0/*.v0.txt`, `xqueue*.log`.

## 6. Optimisation pass (P3): results

Branch `desktop-perf`, rebased on `main` at `4bd90e8`. Every change below is one commit; the
suites of the standing brief pass on the branch (section 6.5).

### 6.1 Before and after (macOS, workflow `.github/workflows/perf.yml`)

Workflow run 37379497054: `main` at `af7ce03` as the baseline, this branch at `17b8392` (its changes
on top of `af7ce03`; the branch was rebased once more afterwards, without changes of its own) as
the ref, both built in the same job on a GitHub `macos-15` runner
(Apple M1, virtual, 3 CPUs, macOS 15.7.9, rustc 1.99.0). The launches started once the load
average had dropped to 1.43; the two builds of each application were launched alternately, 15
warm launches each. Start-up is the median from process start to the window-opened line
(`Window opened`, in the catalog `App activated`); the range is the fastest and the slowest
launch.

| Application | Stripped size before | after | change | Start-up before (range) | after (range) | change |
|---|---|---|---|---|---|---|
| hello_window | 22.94 MB | 18.30 MB | -20.2 % | 124 ms (90 to 129) | 124 ms (96 to 140) | -0.5 % |
| themed_window, Simple theme | 48.95 MB | 37.74 MB | -22.9 % | 381 ms (359 to 429) | 364 ms (352 to 416) | -4.5 % |
| themed_window, Fluent theme | (same file) | | | 519 ms (481 to 591) | 497 ms (470 to 576) | -4.2 % |
| control-catalog-desktop | 86.54 MB | 72.45 MB | -16.3 % | 1236 ms (1155 to 1379) | 1168 ms (1082 to 1343) | -5.5 % |

Load average before and after the launches: 1.43 / 2.80.

* **Size**: 16 to 23 % smaller. On the report's machine `main` measured 22.77 / 48.48 / 85.32 MB;
  the runner builds with a newer rustc and a newer `main` and gets 22.94 / 48.95 / 86.54 MB.
* **Warm start-up**: unchanged to slightly faster. Every median is equal or lower, by less than
  the spread of the launches. That is what the report predicted: warm start-up is AppKit, Metal
  and the run-time markup load, which this pass does not touch. The small gain is consistent with
  the report's CPU proxy, which found fat LTO no slower and probably faster.
* **First launch** of each new file: one launch per file, taken right after the first launch of
  the other build of the same application, so it does not isolate the cost of validating the code
  signature. The numbers are in the job summary and are not used here.
* Two earlier runs measured the two refs one after the other instead of alternately (runs
  37361719427 against `a321ad9` and 37368390723 against `af7ce03`, 9 launches each). The second gives
  the same sizes as the table; the first, against the older `main`, gives changes of -20.3, -23.1
  and -16.3 %. Their start-up medians moved by -2 to +25 % in no consistent direction: the second build was always launched later, on a busier runner. That is
  why the workflow now alternates the launches.

### 6.2 Effect of each change on size (Linux)

Linux x86_64 build of the same three applications (rustc 1.97.0, 4 CPUs, `strip`), measured with
`python3 scripts/perf-report.py --size-only`. The applications build on Linux but cannot open a
window there (no windowing backend), so these are sizes only. Skia is not linked on Linux (it is
only referenced from the macOS branch of `use_platform_detect`); the rows are the framework's own
code, which is what the changes act on. Each row is measured on top of the previous one.

| Change (commit) | hello_window | themed_window | control-catalog-desktop |
|---|---|---|---|
| `main` (`lto = "thin"`, `codegen-units = 4`) | 17.63 MB | 44.57 MB | 84.22 MB |
| Release profile `lto = "fat"`, `codegen-units = 1` | 15.24 MB (-13.5 %) | 38.66 MB (-13.3 %) | 76.81 MB (-8.8 %) |
| Value type registry: insertions in non-generic functions | 14.11 MB (-7.4 %) | 35.00 MB (-9.5 %) | 72.09 MB (-6.1 %) |
| Type-independent parts of generic helpers out of line | 13.52 MB (-4.2 %) | 33.87 MB (-3.2 %) | 70.82 MB (-1.8 %) |
| Error paths of the typed property routes compiled once | 13.41 MB (-0.8 %) | 33.69 MB (-0.5 %) | 70.62 MB (-0.3 %) |
| **Total** | **-23.9 %** | **-24.4 %** | **-16.1 %** |

The value type registry change is larger than the report expected: besides the insertions it takes
the initialisation check of the per-thread table (`with_registry`: table creation, default
registrations, deferred and process-wide registrations) out of every registration function, which
the compiler had inlined into each of them. `ValueTypes::register_object<T>` alone went from 1.71 MB
to 0.16 MB in themed_window (345 instantiations), and the generated `register_value_types`
functions of the markup metadata from 1.19 MB together to 0.14 MB.

The per-commit effect was not measured on macOS: a workflow run for the error-path commit alone was
cancelled to free the runners for CI. Its effect on macOS is contained in the total of 6.1.

### 6.3 Verification of the four changes taken over from the measurement pass

| Change | Verification | Result |
|---|---|---|
| Release profile `lto = "fat"`, `codegen-units = 1` | Desktop: release builds of the three applications (Linux, macOS workflow), all suites. Browser (the profile is shared): `scripts/build-browser.sh themed_view` with the pinned toolchain (Emscripten 6.0.10, Rust 1.90.0, wasm-bindgen 0.2.129) on Linux, page loaded in headless Chromium (SwiftShader WebGL2): the themed view renders as before (title, button, check box, text box, slider, progress bar, list box) | Kept. Browser WASM at the same commit: 44.35 MB (9.94 MB gzip) with thin LTO and 4 units, 39.65 MB (9.42 MB gzip) with fat LTO; the release build takes 12.0 instead of 6.3 minutes on 4 CPUs. Desktop release build of the three applications: 27.5 instead of about 12 minutes on 4 CPUs; the link of the catalog was seen at 4.2 GB of resident memory |
| Value type registry insertions | Read against the previous code: the same insertions in the same order; the only reordering is that `ValueType::of::<T>()` and `T::TYPE` are evaluated before the table is borrowed, and neither touches the table | Kept |
| Generic helpers out of line (`BindingNotification::to_binding_value`, `FerroPropertyRegistry::register` / `register_attached`, `into_markup_value`, `MarkupArguments::next`) | Read against the previous code: same statements, same order, same messages; `property.as_direct()` is now evaluated before the registry is borrowed, and it does not touch the registry | Kept |
| `scripts/perf-report.py` | Ran on Linux (`--size-only`) and on macOS through the workflow | Repaired: a launch that never exits is now killed after the smoke delay plus 60 s (it hung the script before); everything is built before anything is launched and the launches wait for the load average to drop (the first macOS run measured start-up straight after a 13 minute build at a load average of 10 to 15, and its start-up figures were noise); the warm launches go round the applications; with `--baseline-target` the baseline build is launched in the same invocation, alternating with the measured one in every round (two runs that measured the refs one after the other disagreed by up to 27 points on the same medians); the first launch is measured once per file (themed_window Simple and Fluent share one); the load average before and after is recorded with the numbers. Added `--size-only`, `--source`, `--baseline-target`, `--save-baseline`, `--markdown`, `--title` and `--no-fail` |

### 6.4 The ranked proposals after this pass

| # | Proposal | Status |
|---|---|---|
| 1 | Fat LTO, one code generation unit | Done (6.2) |
| 2 | Type-independent parts of generic functions out of line | Done (6.2), and extended to the error paths of the typed property routes (`StyledProperty<T>::from_untyped`, `route_set_value`, `route_set_current_value`, `DirectPropertyBase<T>`, `EffectiveValue<T>::set_local_value_and_raise_untyped`, `BindingEntry<T>`, `ValueStore::set_value<T>`): the messages and panics move into non-generic `#[cold]` functions of `FerroProperty`; the text of every message is unchanged, panics carry `#[track_caller]` so they still report the route that raised them |
| 5, 6 | Unwind tables, panic strategy | Not changed: the framework depends on unwinding (re-checked: `catch_unwind` in `rendering/render_loop.rs`, `threading/dispatcher_invoke.rs`, `FerroUI.Native/callback_base.rs` around every native callback, `FerroUI.Native/clipboard_impl.rs`; `resume_unwind` in `FerroUI.Native/dispatcher_impl.rs` and `clipboard_impl.rs`; `should_panic` and `catch_unwind` tests across the suites), so `panic = "abort"` stays ruled out. Measured instead: stable rustc accepts `-C force-unwind-tables=no` on `aarch64-apple-darwin`; it is what the report wanted from the unstable `-Z use-sync-unwind`. Functions that can unwind keep their unwind information (LLVM emits it for every function that is not `nounwind` or has a landing pad, whatever the attribute), but without the asynchronous epilogue CFI, so the compact encoding applies; `nounwind` functions without a landing pad get none (checked on the assembly of a small crate for `aarch64-apple-darwin`: the epilogue CFI disappears, a leaf function loses its CFI, a function calling `catch_unwind` keeps it). Panics and `catch_unwind` are therefore unaffected by construction; the suites were not run with the flag. What changes is diagnostics: a backtrace (`RUST_BACKTRACE`, the default panic hook) stops at a `nounwind` frame without unwind information, which can be the caller of a function that catches every panic. Effect on macOS (workflow run 37354274751, the branch before the error-path commit built with and without the flag; sizes only, its start-up figures predate the repaired script): hello_window 18.40 -> 17.66 MB (-4.0 %), themed_window 37.77 -> 36.04 MB (-4.6 %), control-catalog-desktop 72.48 -> 70.34 MB (-3.0 %). Applying it means `[target.aarch64-apple-darwin] rustflags = ["-C", "force-unwind-tables=no"]` in `.cargo/config.toml` (it then also applies to the tests, which exercise every catch site). Left to the owner because of the stated condition and the backtrace change |
| 9 | Registration tables keep code alive | Not changed. In hello_window, which loads no markup, the markup tables of the classes it uses (`__MARKUP` closures, markup argument and value conversion) are 0.33 MB of code (Linux, fat LTO), referenced from the static `TypeInfo` of every class. They are not dead: untyped bindings resolve CLR-style members through them (`data/core/plugins/markup_members.rs`) and the value type registry parses text through a class's markup `parse` (`data/core/value_type.rs`), so registering them lazily from `register_types()` would change what a binding in an application without markup can do. The class and value type registration itself (`register_class::init`, `register_object<T>`) runs when a class is first used and is needed by bindings. What the run-time loader keeps alive in themed applications goes away with the ahead-of-time compiler, which this branch does not touch |
| 10, 11 | Shared instantiation for reference-like value types; outlining inside the hot property store methods | Not attempted. After this pass the largest generic families in themed_window (Linux) are `BindingEntry<T>::set_value` (0.43 MB over 218 instantiations, about 2 kB each), `StyledProperty<T>::route_bind` (0.33 MB), `route_set_value` (0.16 MB) and the `EffectiveValue<T>` methods (0.1 to 0.2 MB each); what remains in them depends on `T` (clone, compare, drop of the value, construction of the typed entries), so a further reduction needs the type-erased design of item 10 rather than more outlining |
| 12 | Lazy start-up work | Not changed; re-checked against upstream. The Skia font manager is created when the platform initialises, as upstream does (`FontManagerImpl` holds `SKFontManager.Default`); the family names are only enumerated when asked for (`get_installed_font_family_names`), as upstream. The catalog instantiates both themes in `App::initialize`, as the upstream sample does. The rest of the time to the first window is AppKit, the window server and Metal, and the run-time markup load, which the ahead-of-time compiler removes |
| 3, 4, 7, 8, 13 | `opt-level = "s"`, symbol stripping in the profile, Skia features, asset compression | Unchanged verdicts of section 4.2 |

### 6.5 Suites

On Linux, on the branch rebased on `main` at `4bd90e8` (the suites were also run on the two
earlier bases, `a321ad9` and `af7ce03`, with the same outcome; the error-path commit was run
through the two property system suites on its own):

```text
cargo check --workspace --all-targets --locked                 ok
cargo test -p ferroui-base --lib                               ok. 3831 passed; 0 failed; 0 ignored
cargo test -p ferroui-controls --lib                           ok. 3919 passed; 0 failed; 0 ignored
cargo test -p ferroui-markup -p ferroui-markup-xaml -p ferroui-markup-xaml-loader -p xamlx
                                                               ok. 255 passed; ok. 185 passed;
                                                               ok. 379 passed, 1 ignored; ok. 99 passed
cargo test -p ferroui-markup-xaml-tests                        ok. 560 passed; 0 failed; 15 ignored
cargo test -p ferroui-themes-fluent -p ferroui-themes-simple   ok. 193 passed, 1 ignored; ok. 196 passed, 2 ignored
cargo test -p control-catalog -p mini-mvvm                     ok. 489 passed, 105 ignored; ok. 8 passed
naming check (grep of the standing brief)                      no output
python3 scripts/generate_markup_types.py --upstream <upstream at 1735018> --check
                                                               generated files are up to date
```

The macOS job of CI runs the whole workspace on every push of the branch.

### 6.6 Commands

```sh
# sizes of the Linux build (no window can open there)
python3 scripts/perf-report.py --size-only
# size and start-up on a desktop session (macOS), compared with a stored baseline
python3 scripts/perf-report.py --save before.json
python3 scripts/perf-report.py --check before.json
# the fair comparison: build a second checkout first, then launch both builds alternately
CARGO_TARGET_DIR=$PWD/../before-target python3 scripts/perf-report.py --source ../before --size-only
python3 scripts/perf-report.py --baseline-target ../before-target
# per-family code size of an unstripped Linux build (the analysis of 6.2 and 6.4)
nm -S --size-sort -C target/release/examples/themed_window
```

On GitHub: Actions, workflow "Performance", "Run workflow" with `ref`, optionally `baseline` (a
second ref built and measured in the same job), `runs` (at least 7) and `rustflags` (applied to
the measured ref only, to measure a flag against the same ref without it). The tables go to the
job summary and the numbers to the `perf-report` artifact.

## 7. Release profile for build time, `dist` profile for size (2026-10-07)

The fat-LTO profile of section 6 makes every executable generate the code of the whole program on
one core, so a release build of several applications costs one such link each. The default release
profile is therefore set up for build time, and the profile of section 6 is kept under the name
`dist`:

| Profile | Settings | Use |
|---|---|---|
| `release` | `lto = "thin"`, sixteen code generation units (the default) | Day-to-day release builds: `cargo build --release` |
| `dist` | `lto = "fat"`, `codegen-units = 1` | The executables that are shipped, and size measurements: `cargo build --profile dist`, `python3 scripts/perf-report.py --profile dist` |

The `browser` profile sets its own `lto` and `codegen-units` and is not affected.

Measured on the Apple M3 Pro (11 cores) at `1ab1127`, rustc 1.90.0, a clean build of the seven
desktop executables (`cargo build --release --locked -p control-catalog-desktop -p ferroui-desktop
-p ferroui-themes-simple -p ferroui-native --examples --bins`); the machine was shared with other
work (load average 4 to 8 during the launches), start-up is the median of nine warm launches:

| | `dist` (fat LTO, one unit) | `release` (thin LTO, sixteen units) | Change |
|---|---:|---:|---:|
| Clean build, wall time | 19 min 17 s | 4 min 52 s | -75 % |
| hello_window, stripped | 38.13 MB | 47.87 MB | +25.5 % |
| themed_window, stripped | 52.95 MB | 67.89 MB | +28.2 % |
| control-catalog-desktop, stripped | 87.86 MB | 105.11 MB | +19.6 % |
| hello_window, start-up | 171 ms | 157 ms | within noise |
| themed_window (Simple / Fluent), start-up | 178 / 179 ms | 174 / 178 ms | within noise |
| control-catalog-desktop, start-up | 331 ms | 330 ms | within noise |

The sizes of the earlier sections are those of the `dist` profile. The workflow
`.github/workflows/perf.yml` builds with the release profile of each ref, so a comparison of a ref
before this change with one after it shows the difference of the profiles, not a regression of the
code.

## 8. The cross-framework gauntlet (2026-11-08)

`samples/GauntletBenchmark` is FerroUI's port of the gauntlet and the still wall of the
comparison's benchmark ([performance-comparison.md](performance-comparison.md)): the same screens,
per-frame work and
`PERF_*` environment as the benchmark's desktop apps, so its harness (`desktop.py`) measures it
beside the other frameworks. `PERF_REPORT=1` prints how often the app's animation-frame
callback runs (`PERF fps`), for A/B runs of FerroUI builds; a build with the feature `counters`
prints beside it the batches the compositor committed (`PERF batches`), which are the frames
(section 9.46: the two differed by a factor of two until that section):

```sh
PERF_SCENARIO=gauntlet PERF_TIER=16 PERF_REPORT=1 PERF_FONTS=<folder of Roboto-*.ttf> \
  cargo run --release -p gauntlet-benchmark
```

Apple M3 Pro, `release`, Skia, own counter, median of the last 8 of 12 seconds, two alternating
rounds:

| Build | Gauntlet (tier 16) | Still wall (tier 20, pointer outside the window) |
|---|---:|---|
| main (d09b86731) | 15.6, 16.6 | 27.0, 29.4 |
| disposal index and hit-test buckets (section 9.1, 9.2) | 19.3, 19.0 | 33.5, 28.4 |

The run of the benchmark's own harness (external frame counter, every framework) needs the display
at 60 Hz, as the benchmark is calibrated; it is added here once made.

### 8.1 The local performance gate

A change to layout, text, the property system, composition, rendering, input or the TreeDataGrid
is measured on the developer's machine against the commit it is based on before it goes up for
review, and the table of the gate goes into the description of the pull request. The gate is not
a CI job: hosted runners are too noisy and too unlike a desktop for a few-percent threshold, so it
is run locally, on a quiet machine (no other build, no VM or emulator, on mains power).

```sh
python3 scripts/perf/gate.py                                   # base: merge-base with origin/main
python3 scripts/perf/gate.py --base main --markdown target/perf-gate.md
python3 scripts/perf/gate.py --only gauntlet                   # the frame gate alone
python3 scripts/perf/gate.py --only frames,framework           # FerroUI's own regression benchmarks
python3 scripts/perf/gate.py --only window --window-scenes text,wall
python3 scripts/perf/gate.py --quick --only frames,framework --frames-filter 'start_of_*' \
    --framework-filter styling_subsystem::ControlThemeApply   # tier 1: only what the change can move
python3 scripts/perf/gate.py --batch --base origin/main        # tier 2: a batch of stacks
python3 scripts/perf/gate.py --only tdg --tdg-filter VirtualizationBenchmarks
python3 scripts/perf/gate.py --only counters                   # the counter checks alone
python3 scripts/perf/gate.py --only capi                       # the C ABI (docs/c-abi.md, section 13.5)
python3 scripts/perf/gate.py --only capi --quick --capi-filter frames/   # tier 1 of a C ABI change
python3 scripts/perf/gate.py --only browser --browser-site target/browser/control-catalog-browser
python3 scripts/perf/gate.py --dry-run                         # the plan and the commands
```

**Which gate a change gets.** A gate run is the build of both sides (up to about 14 minutes) and,
per round of both sides together, the framework classes (about 12 minutes) and the frame scenes
(under 2 minutes). Instructions decide for the micro-benchmarks, and they move little between
rounds, so a part of a stack gets CI and its size run, and the stacks that are ready are gated
together:

| Tier | For | Run | About |
|---|---|---|---|
| 0 | docs, scripts, CI, a change whose runtime code is byte-equal (a build-time decision that only removes unreached code: compare the generated files or the executables) | no gate; the size run | 0 |
| 1 | a narrow change, a part of a stack | `--quick` (2 rounds, up to 7 for what is over its tolerance; 120 frames a scene) with `--frames-filter` (scene names or prefixes ending in `*`; a filter that names no scene stops the gate) and a `--framework-filter` of the classes it can move | 15 to 20 minutes |
| 2 | the stacks that are ready, merged into one temporary branch; a change of a hot path everywhere (the property store, layout, rendering) | `--batch`: every scene in 3 rounds, every class in 1 round | about 25 minutes |
| 3 | a release | `--release`: every suite in 5 timed rounds with the profile `dist`, up to 10 for what is over its tolerance, on every platform (section 8.3) | hours |

Tiers 1 and 2 build with `release`, for short builds and symbols to sample. Tier 3 measures `dist`, the build that ships: fat LTO in one code generation unit can inline differently, so a line can move there that did not move in `release`. Its first run in a target folder builds native Skia there, and a device build keeps `release`.

A regression that a tier 1 gate did not look for is found by the tier 2 gate of its batch before
the stacks are merged. When a batch fails, the failing lines are measured on each stack alone
(tier 1, with their scenes and classes as filters) to find the one that adds them.

**The batch gate.** Every scene runs in 3 rounds and every class in 1. A micro-benchmark line that
takes more instructions is measured again alone, up to 5 rounds, so that a benchmark whose count
differs from one process to the next does not stop the gate; if it still takes more it fails. A
time that moved with the same instructions is a warning, here as in every gate but that of a release. The first round of the
base's micro-benchmarks is kept under `<scratch>/base-cache`, by commit and compiler, and the next
batch on the same base does not measure it again (`--no-base-cache` measures it; a base that runs
the candidate's copy of the benchmarks never reuses it).

The script checks the base out, detached, in a git worktree of its own under the scratch folder
(`--scratch`, default `ferroui-gate-scratch` beside the checkout, reused between runs and safe to
delete), builds the base and the candidate (this checkout as it is, uncommitted changes included)
with a target folder each, then runs them alternately for `--rounds` rounds (default 3), and
compares the medians of the rounds. The side that runs first changes with the round (base then
candidate in the first, candidate then base in the second): what a run leaves behind, the caches
of the system and the heat of the machine, is then not always the start of the same side. What
is over its tolerance is measured again, alternately and only its scenes and classes, until each
side has 5 rounds of it (`CONFIRM_ROUNDS`), and
fails when the rounds of the two sides lie apart: the lower quartile of the candidate above the
upper quartile of the base. One round in which the system took memory back, or drew three frames
more, then neither fails the gate nor hides a loss. `--max-rounds` (9, or as many as the last 5 rounds
need) is the end of it. It is never less than `--rounds` and 5 more: with fewer a time could not be
confirmed, and no gate could fail on one. A line that is over its tolerance and has not had its rounds
is `NOT MEASURED (too few rounds)`, and the gate fails.

**A scene the base does not have** is held against its first count. `--keep-first-counts` writes what
such a scene counts (the instructions of each thread, the pictures, the memory, the work given to the
device) to `tests/FerroUI.FrameBenchmarks/first-counts.json`, with the commit it was counted at and
what counted it: the profile, the backend, the number of frames, the system and the compiler. A `--quick`
gate is therefore never held against the count of a full one. From then on the gate compares
the scene with that count, by the same tolerances as with a base, and prints the commit beside it. A
count that is there is never replaced. When a scene itself changes, its lines are taken out of the
file by hand, so that the change shows in the review. Times are not kept, since they are those of a
machine in an hour: the drift and the spikes of such a scene are held against their limits, in the
same 5 rounds. The last line of the gate names how many numbers have neither a base nor a first count.

Counts decide first: the instructions of each thread and of each part of a start, the frames that
were drawn, and the memory. What no count sees is a loss all the same: work of the GPU, a lock that
another thread holds, a memory cache that misses, a thread that waits. Only the time shows it, so a
time of a scene is judged as a count is, and against its own scatter besides. With the instructions
of the base it fails the gate as `REGRESSED (time)` when four things hold: it is over its tolerance
and more than 10 % over the base (`TIME_TOLERANCE`), each side has its 5 rounds, those rounds lie
apart, and the medians lie further apart than the scatter of the scene, which is the widest two
rounds of one and the same program in that very run. The tail percentiles, the worst window, the
drift ratio and the spike rate are judged the same way. What does not pass all four is printed as
`slower (time alone)` and fails nothing. The scatter is taken from the run and not from a table
because it is that of the machine at that hour: the rounds of one build lie 4 to 9 % apart on a
quiet machine (the median of the scenes) and 12 to 37 % on a busy one. A wait of 15 % of a frame of
`gauntlet/16` is therefore found on a quiet machine and is a remark on a busy one, and one round
that took twice its time hides a smaller loss in the four others: a remark that comes back is
worth a run on a quiet machine. The times alone of stored rounds of main, dealt to two sides in turns a thousand
times, had about ten remarks a gate; 13 % of the gates failed a time where only four different rounds a side
were at hand, and 4 in a thousand among the five scenes with five and more.
Where nothing is counted (the window and the browser suite, the C ABI, a system that does not count
instructions) a time decides by its median, and is measured again as long as its change is smaller
than the spread of its rounds.

Two things end a run sooner than its rounds. A micro-benchmark that takes more instructions, or a
scaling pair over its limit, in the first round and in those that confirm it takes them in every
round: the gate stops there and says so (`--keep-going` measures the other rounds all the same).
The counts of a scene move with the frames that were drawn together, so all rounds judge them. And a
run that measures prints a line for each benchmark or scene it finishes; one that prints nothing
for six minutes is stuck (a process that cannot read its own program back from a drive that
faulted spins there for ever), and is stopped and started once more, where the whole gate used to
wait with it. A run whose files cannot be read (the drive left) waits up to ten minutes for its
source tree to be there again and runs again. With `--resume <folder>` what each measuring run
printed is kept in the folder, and a gate that was stopped half way and is started again with
the same folder measures only what it does not have: the folder belongs to one gate (the same
base, the same candidate, the same options), and a run is found there by its side, its commit,
its arguments and its environment. Cargo runs through `FERROUI_CARGO` when it is
set (a wrapper that serialises the builds of the machine; the runs go through it too, so no other
build starts during a measurement), else `cargo`. The logs of every build and run are kept under
`<scratch>/logs`. Exit status: 0 when nothing regressed beyond its tolerance, 1 when something
did or a benchmark failed on the candidate, 2 when a build or a run failed.

What it measures:

- **The counter checks** (suite `counters`): unit tests that assert exact numbers of units of
  work, read from the performance counters of `ferroui-base`
  (`diagnostics::perf_counters`). The counters compile to nothing without the feature
  `perf-counters`, so the workspace test run of CI builds these tests with their counts switched
  off (`assert_count` asserts only when the counters are compiled in) and checks the behaviour
  alone; the gate builds and runs them with the feature on. The list is `COUNTER_CHECKS` in
  `gate.py` (package, features, test filter); today the style work tests of the property store
  (`src/FerroUI.Base/tests/property_store/style_work_tests.rs`, section 9.25). Alone:

  ```sh
  cargo test -p ferroui-base --features perf-counters --lib style_work
  ```

  The checks are deterministic: they run once, on the candidate only, before the measured
  suites, need no base and no quiet machine, and have no tolerance. A test that fails, a run that
  fails or a filter that selects no test is a row `FAILED` in the table and exit status 1; a
  build that fails is exit status 2. A change that adds a counter-asserting test adds its filter
  to `COUNTER_CHECKS`.
- **The frame gate** (`samples/GauntletBenchmark/tests/frame_gate.rs`): the gauntlet at tier 16,
  the still wall at tier 20, and the patchwork at tier 17 in a headless window of 1280 x 820
  points at a scaling of 2, as the desktop program opens them, rendered through the compositor
  into each of the surfaces below (`--surface`, `GATE_SURFACE`) in the render-thread mode of the
  desktop (`Compositor::with_render_thread`), with no pointer device. The screens drive their own frames through the top level's animation frame
  callback, which advances the frame index once a frame, so nothing depends on wall time; 60
  frames of warm-up, then 240 measured (`--warmup`, `--frames`). Per scenario: the UI thread's
  busy time a frame (animation callback, layout, recording, commit), the render thread's time a
  frame, the wall time a frame, **and over-time stability statistics** (`wall_p50_ms`,
  `wall_p95_ms`, `wall_p99_ms`, `wall_max_ms`, `worst_window_ms` 16-frame rolling burst,
  `early_mean_ms` -> `late_mean_ms` `drift_ratio`, `spike_count` / `spike_pct`, and a 24-bucket
  sequential `timeline_ms` of `[bucket_mean_ms, bucket_max_ms]`). Because averages alone miss
  periodic cache/atlas flushes and progressive over-time drops (such as `patchwork/17`),
  `scripts/perf/gate.py` shows the tail percentiles, the worst rolling window, the drift ratio and
  the spike rate beside the mean (each confirmed as every time of a scene that is counted), prints shared-scale terminal sparklines, embeds Mermaid
  `xychart-beta` over-time graphs in `--markdown`, and writes a standalone multi-panel SVG when
  `--graph <path.svg>` is passed. Set `GATE_SAMPLES_JSON=<path>` to dump raw per-frame
  wall/UI/render timings when pinpointing the exact frame index of a spike. Alone:

  ```sh
  cargo test -p gauntlet-benchmark --release --test frame_gate -- --ignored --nocapture --test-threads=1
  ```

  When the frame gate, the frame benchmarks or the operations of the base are not those of the
  candidate, the candidate's are copied into the base worktree, and added to its workspace members
  when needed, so both sides run the same benchmark code; the output says so. Each scene runs in a
  process of its own.
- **What the window is drawn into** (`--surface`; of the suites `gauntlet` and `frames`). On a Mac
  with Skia the default is `record`, the surfaces of the first five rows with the scenes named
  there; elsewhere it is `raster`. A name measures that surface alone, with every scene. In the
  table of the gate the surface stands before the scene (`[metal] gauntlet/16`), and two surfaces
  are never compared with each other.

  | `--surface` | What it is | Scenes in `record` |
  | --- | --- | --- |
  | `none` | Draws nothing: the walk of the tree, its batches and its bounds, up to the call that would draw. The backend itself is not in it | all |
  | `metal` | A Metal texture not on screen, drawn as the window of the platform is, on the render thread. Each frame waits until the device has drawn it | all |
  | `metal-bands` | The same, every frame drawn in 3 bands on threads of their own | `rows`, `moves`, `cards`, `patchwork/17`, `gauntlet/16` |
  | `metal-paced` | The same at the pace of a display of 60 Hz: only the frames that come late are compared. A light program runs at 1.2 GHz there and `main` at 3.0 (section 8.7), so its frames can come later for less work | those five |
  | `raster` | A framebuffer in memory | `text`, `patchwork/17` |
  | `vulkan`, `dawn` | A surface not on screen of those two | only when named |

  A framebuffer is drawn by the rasterizer of Skia, which no window on a GPU runs, and it is most
  of what the render thread counts there: a loss of the framework is then a quarter of its size
  and stays under the limit. So the framebuffer is not what decides.

  How the frames are drawn is fixed wherever something is counted. A window chooses by the clock
  whether a frame is drawn on the render thread or in bands, and in how many of them; two runs of
  one program would then do different work. Two bands are what the framework starts from and moves
  away from by the clock, any other number is kept: hence three. Only at the pace of a display does
  the clock choose.

  Judged are, in this order, the instructions of a frame on every thread of the process
  (`instructions`, without what the benchmark does itself), and then its parts: the UI thread
  (`ui_instructions`), the render thread (`render_instructions`), the threads of the bands
  (`bands_instructions`) and all the others (`rest_instructions`). Work that moves to another thread
  shows in two parts and not in the whole.

  Of the device the line has how long it drew a frame (`device_ms_per_frame`: the time in which it ran
  at least one command buffer of the process, by the clock of Metal), and the command buffers and
  render passes it was given (`device_commits`, `device_passes`), which are counts. On Vulkan and Dawn
  the wait of the render thread stands for the time (`device_wait_ms_per_frame`). The render thread
  is timed without that wait. Of the two threads the line also has the cycles (`ui_cycles`,
  `render_cycles`): the same instructions take more of them when they wait longer for the memory, and
  the same number at any pace of the processor. On these surfaces they are judged in the place of the
  milliseconds of the two threads.

  A loss of the device, of the wall time or of the frames that come late is in no count of
  instructions, and it fails the gate all the same. Such a number is held against how far main lies
  from itself (`SCATTER` in `gate.py`, whose numbers are provisional: assumed, and not measured yet),
  and is `ok` only within that. What is over it after the first
  rounds, or cannot be told, is measured again on both sides in turns, five times, and those five
  rounds decide by their median: over it is `REGRESSED (device)`, `(time)` or `(late frames)`. When
  the rounds of one side lie further apart than main does from itself, the line is
  `NOT MEASURED (busy machine)`. That is no pass: the gate ends with status 1 and has to run again on
  a quiet machine.
- **The frame benchmarks** (`tests/FerroUI.FrameBenchmarks`, suite `frames`): FerroUI's own
  regression scenes, kept apart from the ports of other frameworks' benchmarks (the gauntlet
  follows the comparison's benchmark and is synced with it). Each scene does one kind of per-frame work
  of a heavy screen, so that a change of that work shows in its own numbers, and each names the
  sections of chapter 9 it guards: `text` (text that changes every frame), `paragraph` (a long
  paragraph one word of which changes every frame), `list` (a scrolling list of shadowed cards),
  `transforms` (panels moved by their render transform and opacity), `width` (a layout under a
  changing width), `wall` and `wall+pointer` (a still wall), `moves` (tiles of a
  canvas that move), `lines` (charts whose lines change every frame), `items` (boxes drawn as items
  of the composition visual above them, some of which are drawn anew, move, and leave the tree and
  come back every frame), and the per-frame work of the patches of a patchwork screen, each on a
  whole window: `recolor` (a row of the tiles of a wall filled anew), `cards` (cards of tiles that
  move by a transform, one of which leaves the tree, shows another card and comes back when a move
  begins), `reorder` (two children of a wrapping panel of 6,000 that change places), `deep`
  (numbers twelve boxes deep, a row of which changes), `rows` (a list of rows of 150 tiles that
  scrolls a row a frame and recycles none), `pile` (translucent tiles lying over one another,
  one of which is opaque in turn) and `grow` (a still wall beside a label whose size changes
  every frame, which invalidates the layout up to the root). The harness is the frame gate's; besides the times a frame,
  every scene reports the time it takes to build (`build_ms`) and the window to show it (`show_ms`: its first
  layout, recording and commit) and their sum (`startup_ms`). Alone:

  ```sh
  cargo test -p ferroui-frame-benchmarks --release --test frames -- --ignored --nocapture --test-threads=1
  ```

  The scenes of the start (`startup/tiles`: 58,696 tiles of six elements on a canvas, 352,187
  elements; `startup/controls`: 1,600 templated controls of the Fluent theme, 24,017 visuals) are
  shown once and measured to their first frame: the build, the show, the time from the show to
  the first frame (`first_frame_ms`) and their sum, and the resident memory each of them added
  (`build_mb`, `show_mb`, `first_frame_mb`, `startup_mb`). They are first starts. On Metal the
  framework keeps the pipelines of a process for its next start, in a folder among the caches of the
  user or in the one `FERROUI_SHADER_CACHE_DIR` names; every process of the benchmarks has an empty
  one of its own, so that no count depends on what ran before it and nothing is left among those
  caches. What a user has from the second start on are `starts_again_of_tiles` and
  `starts_again_of_controls`: the same scene started five times in one folder. The line is that of the
  second start (`startup/controls, second start`), with the bytes in the folder after it
  (`kept_bytes`), and has the instructions and the bytes of the fifth as well (`fifth_...`). The gate
  holds the second against that of the base, and the fifth against the second of the same side: it
  finds what the second found, so more instructions or more bytes are a loss that comes with every
  start (`REGRESSED (more with every start)`), also when the base has it. The system keeps shaders
  of its own, for all programs, which no process can leave out: a first start here is one with an
  empty folder, not one after an installation. `sizes_of_an_element` prints the
  sizes of the objects an element is made of (the element class by class, its composition visual
  and the visual of the render thread); the gate compares each. With the `counters` feature
  (`--features counters`) a start also prints the allocations of each phase and the blocks it
  left alive by size class, and the counters of the framework (section 9.40). With
  `FERROUI_HEAP_SITES=build|show|first|all` beside the feature it keeps, for every block of that
  phase, the frames of the call that allocated it, and prints the blocks still allocated at the
  first frame by those frames; `python3 scripts/perf/heap-sites.py <output>` names them and adds
  them up by the function that owns them. With `FERROUI_GATE_CLOSE=1` a start goes on after its
  first frame: the content is taken out of the window, the two threads run for half a second,
  and the heap and the resident memory that are left of the scene are printed
  (`FERROUI_HEAP_SITES=close` keeps the sites of the blocks the close itself allocates and
  keeps; section 9.98). The gate runs every test of the frame benchmarks in
  a process of its own: a start is the start of a process that
  has built nothing yet, and a scene leaves the heap and the caches of the process in a state
  that moves what is measured after it. The `text` scene builds in 3.65 ms in a process of the
  frames alone and in 4.2 to 5.0 ms after the two starts; the `list` scene, measured after six
  others in one process, was built in 1.6 ms by one side of a comparison and in 2.7 ms by the
  other, whose scenes before it had left other blocks free, and in 1.2 and 1.1 ms by the two in
  processes of their own (section 9.42). Before the first scene of the frames a
  process measures, the harness shows a small scene made of what the scenes use (text, rounded
  borders, polylines, panels) and runs 30 frames of it, once: what a process does once is then in
  no scene's `build_ms` and `show_ms`. Without it the first scene carried the state the process
  started in: `lines`, the first by its name, was built and shown in 0.9 and 1.4 ms in a process
  started right after another and in 1.3 and 1.9 ms after 20 seconds of rest or 3.0 and 5 to
  6.6 ms after a large process; with it, in 0.8 and 1.3 ms in each case. Before that, and before
  each start, the harness reads one byte of every page of the program's own file
  (`page_in_the_program`): the system reads a page of a program from the disk when the process
  first runs through it, and a build or a show, measured once a process, then timed the disk
  whenever the system did not hold the file, which it does not after it was just written or after
  a large process pushed it out. `list` was built and shown in 1.1 and 1.7 ms with the file in
  memory and in 1.6 and 2.3 ms with about 1,150 pages read inside the two, and of two builds of
  the same scene the larger program paid more of it.

  The UI thread, render thread and wall time the gate compares are those of a frame the surface received
  (the time for a frame of the clock times `frames / rendered` of the `GATE` line, when fewer
  frames were received than the clock had). The loop of the benchmark does not wait for a
  display: a frame of the clock that starts while the render thread still has the batch before
  it commits nothing and costs close to nothing, so a side that presents fewer of its frames
  looked faster by the frames it did not draw (section 9.42: 226 to 228 of 240 frames on one
  side, 237 to 239 on the other, which read as 5 to 7 % of wall time). The UI thread time is
  compared the same way: the work of a frame of the clock that committed nothing is work for
  the picture after it, and a side that ran two frames of the clock for each picture showed
  half its UI thread time for a frame (section 9.46). The frame gate itself fails when the
  surface receives fewer than nine in ten of the frames of a scenario.
- **The operations** (`tests/FerroUI.FrameBenchmarks/tests/operations.rs`, suite `operations`): what
  one thing costs that is done to a window, where a scene says what a frame of a screen costs. A text
  that is set, a tile that moves, a menu that opens, a page of a list, a letter that is typed, a
  selection of everything, a progress bar that is hidden: each in contents of several sizes and in a
  process of its own. They are counted and not timed. The next frame begins when the one before it was
  drawn, and every clock moves by a sixtieth of a second a frame, so two runs draw the same frames.

  | In a line | What it is |
  | --- | --- |
  | `ui_instructions`, `render_instructions` | One operation on each thread, with every frame that follows from it: the mean. `ui_middle`, `render_middle` are the medians, `ui_most`, `render_most` the one that took the most, which shows what is done once in a while |
  | `start_ui_instructions`, `start_render_instructions` | Building the content, showing it and its first frames |
  | `woken`, `ticks` | The frames in which something woke the UI thread, and how often the render thread was asked for a frame. Both are zero in a window in which nothing happens, and any rise fails |
  | `held_bytes`, `growth_bytes`, `left_bytes` | What the shown content holds, by how much an operation makes it grow, and what is left when the content is gone, to the byte. `grown_bytes` is the growth of all measured operations; with `GATE_TIMES=1000` and `10000` it says whether that levels off |

  Each operation also says what its cost follows (`follows`). The gate holds its largest size against
  its smallest: a `change` may take no more than a quarter more in the larger content, and what is
  done to the whole of it (`size`) at most 15 % more than the content is larger. A cost that begins to follow the
  size of the content shows there even when every single size is still within its limit of the base.

  The gate draws them into nothing (`none`), where the render thread counts what the framework does
  and nothing else, and into a framebuffer (`raster`), where the memory is also that of the backend
  and the rasterizer is most of what the render thread counts. An operation that no longer does what its name says would look like a gain:
  with `GATE_PROVE=1` nothing is counted, and each one is held against its name instead (how many
  elements the content has, whether the pictures differ, whether what it changes is changed). Alone,
  or some of them in the gate (`--operations-filter a_menu,a_scroll*`):

  ```sh
  cargo test -p ferroui-frame-benchmarks --release --test operations -- --ignored --nocapture --test-threads=1
  ```
- **The tree benchmarks** (`tests/FerroUI.Benchmarks`, category `trees`, suite `framework`): the
  framework's tree mechanics on walls of small tiles, in an application with a desktop's services
  (the Fluent theme, Skia's fonts, HarfBuzz): building, attaching (from the leaves up and from the
  root down), laying out, detaching and clearing; inherited properties, the enabled and visible
  states, the flow direction, the data context, the theme variant and styles passed down an
  attached wall; class styles and resources on it; and the text of many short labels. The suite
  runs `trees::` and `layout::ElementConstructionBenchmark` (`--framework-filter`) with the
  TreeDataGrid suite's iterations, and with them the benchmarks of the subsystems and of the
  declarative layer (`declarative::ViewBenchmark`: a thousand rows mounted and run again with
  `ferroui-view`, beside the same controls made directly; section 9.91). When the base has no `trees` category, the candidate's
  `tests/FerroUI.Benchmarks` is copied into it.
- **The window suite** (`window`): the desktop program of the frame benchmarks (`frame-benchmarks`)
  opened once per scene (`--window-scenes`, default `text,list,transforms,wall`) for
  `--window-seconds` (12): the time from the start of the process to its first animation frame
  (`first_frame_ms`) and to its second (`second_frame_ms`), and its time a frame (`ms_per_frame`,
  from its frame rate after the first three seconds) on the backend of the platform (Skia with
  Graphite on macOS). It measures what the raster frame benchmarks cannot: the GPU backends and the
  start of a real process. The first animation frame comes before the scene has been drawn; the
  first commit of the composition tree, the first drawing and whatever the platform asks to be
  painted when a window is shown keep the thread until the second, which is the time by which the
  scene is on the screen and the application answers. A scene that holds the display's rate shows
  no change of its time a frame; its first frames still do. The scenes of the PDF control's GPU page
  textures (`pdf-scroll`, `pdf-zoom` and their `-vector` twins drawn from the pages' commands;
  docs/pdf.md, section 4) run when `--window-scenes` names them, with the feature `pdf` of the frame
  benchmarks and a linked PDFium (`FERROUI_PDFIUM_DIR`).
- **The browser suite** (`browser`, only when it is named, with `--browser-site`): what a switch
  between pages of the control catalog asks of WebGL in headless Chrome
  (`scripts/browser/navigation-cost.mjs`; section 9.56). The site is a folder
  (`scripts/build-browser.sh control-catalog-browser` makes it) or an address, the published site
  among them; nothing is built for it. The masks a switch uploads and their pixels are held against
  the budget of the page (`browser/<page> <visit> budget of masks`, `OVER BUDGET`), on the
  candidate alone. With `--browser-base-site` the masks, their pixels and the time to the paint of
  each switch are compared with those of another site as well: a count has five times the
  tolerance (a quarter with the default) and a floor (8 masks, 250,000 pixels), since an animation
  runs a frame more or less from run to run, and a time ten times the tolerance and 50 ms, since
  the time of a switch in headless Chrome says little (section 9.56). The counts are those of the
  module without threads, drawn on the thread of the page. A folder is opened that way by the
  script; an address is opened as it is given, so the published site of a module with threads is
  given as `<address>/?Threads=false`.
- **The TreeDataGrid benchmarks** (`tests/FerroUI.TreeDataGrid.Benchmarks`, `run_benchmarks`): the
  median time of one operation of each benchmark, read from the tables of the harness. The gate
  runs the harness with shorter iterations than its defaults (7 iterations of at least 250 ms
  after 2 of warm-up; `--tdg-iterations`, `--tdg-min-iteration-ms`, `--tdg-warmup`) so that a
  full run of both sides takes minutes rather than an hour; `--tdg-filter` selects benchmarks as
  `FERROUI_BENCH_FILTER` does.

The two suites of the benchmark harness (`framework` and `tdg`) run each class of benchmarks in a
process of its own (`FERROUI_BENCH_CLASS`, one run a class of the names `FERROUI_BENCH_LIST`
prints). A benchmark starts from the heap, the caches and the threads the benchmarks before it in
its process left: `trees::Propagation.font_family[Tiles=2000]` of one build took 1.82 ms in one
process that had run the hundred and more benchmarks before it and 1.40 ms in the next, and is
within a few percent after the benchmarks of its class alone. When the harness of the base is
from before it could run one class, both sides run in one process, and the output says so.

Beside the time, the harness counts the instructions the processor retires for an operation,
where the system counts them for a process (macOS; `harness::processor`), and the table of the
gate has their change in the column `Instructions`, on the line of the time. The count is of the
work alone: it does not move with the frequency of the cores, the caches or where a build put
the code and the data. Of 336 pairs of runs of the same build in two processes the median
difference was 0.01 % and the largest 0.74 %, where the cycles of 49 of the pairs differed by
more than 5 %. The verdicts of a benchmark with the count:

- `REGRESSED`: the time is over its tolerance and so are the instructions. The change does more
  work.
- `REGRESSED (instructions)`: the instructions are over their tolerance and the time is not.
  The change does more work that this machine hides. The instructions are over their tolerance
  when the median of the candidate is 2 % and more than one instruction an operation over that
  of the base, and every round of the candidate counted more than every round of the base, 5 of
  each: a
  few benchmarks count differently from one process to the next, because the order of a hash
  table follows a seed the process draws (`trees::Propagation.styles_changed` counted 13.70 to
  14.51 million instructions in four runs of one build), and rounds that overlap say nothing.
- `slower (time alone)`: the time is over its tolerance and the instructions are not. The
  work is the same. What is left is how the processor runs it: the alignment of a loop, the
  cache lines of the data a benchmark walks, a branch the predictor loses, all of which move
  with any change of a build, in code the change does not touch as well
  (`styling_subsystem::SelectorMatch.none`, measured by the gate at +10.7 % for a change that
  touched no styling code, retired 0.95 % fewer instructions).

The first two fail the gate. The third is a warning, and its number stands in the last line of the gate.
Before a release (`--release`) it fails as well, as `REGRESSED (time)`, when the time is more than
10 % over the base (`RELEASE_TIME_TOLERANCE`) in every single round, of 5 or more: a lock or a memory
cache that misses shows in no count, and what comes back in every round of the build that ships is
what its users get. A frame scene has `REGRESSED (time)`,
which fails every gate: the instructions are the same and five rounds confirm the time. A benchmark that took less time with the
instructions of the base is `faster (time alone)`: a quieter round, or memory and code that lie better, and not
less work.

The frame scenes are counted as well (#783). A scene prints the instructions of a frame, those of
every thread of the process (`instructions_per_frame` in its `GATE` line, read as the harness of the
benchmarks reads them), those the UI thread retired and those the render thread retired
(`ui_instructions_per_frame`, `render_instructions_per_frame`), and each is a metric of its own. The
UI thread of a still screen takes a hundred thousand instructions a frame beside the millions of the
render thread, so in their sum nobody sees that it takes twice as many. The pointer has a metric
too: what `wall+pointer` counts over `wall` (`wall+pointer alone`), because a wall that became
cheaper hides a pointer that became dearer. And so do the frames that were drawn: a scene that draws
frames in which nothing changed looks faster in every other number (`pictures`); of a scene in which
every frame is another picture those that were left out are counted (`missed pictures`). The
count is the steadier of the two by far: five runs of one build gave `frames/text` 97.62 to
97.89 million instructions a frame (0.3 %) and 4.13 to 4.66 ms on the UI thread (13 %),
`frames/reorder` 40.08 to 40.15 million (0.2 %) and 1.76 to 1.93 ms, `frames/wall` 21.904 to
21.906 million, `frames/items` 157.4 to 158.0 million (0.4 %). A base whose frame scenes do
not count is judged by its times alone, as before (`--copy-gate` gives it the scenes of the
candidate). What the counts are for: one round of the main branch against itself with other
benchmark code (two builds of the same framework) had nine lines of the frame scenes over
their tolerance in time, by 7 to 43 % (`frames/reorder ui_ms_per_frame` 1.467 and 1.869 ms,
`frames/text` 3.656 and 4.139 ms, `frames/width` 0.358 and 0.414 ms), every one of them
within 0.2 % in instructions. The time of a scene differs from build to build by more than
its tolerance; its instructions do not, and a line now says which of the two moved.

The parts of a start are counted too. The build, the show and the first frame of a scene are
each measured once in a process, so their times were the least steady lines of the gate: the
show and the start of the large scenes moved by 6 to 12 % between two runs of one change
(section 9.98), and a start that did more work could not be told from one that waited for the
disk. A scene of the start prints the instructions of its build, of the taking of its content,
of its show and of its first frame, and their sum (`build_instructions`,
`content_instructions`, `show_instructions`, `first_frame_instructions`,
`startup_instructions`, of every thread of the process); a frame scene prints those of its
build and its show. Each is a metric of its own, beside the times: the
content has no time of its own, and in the sum of a start of nine billion instructions it took
twice as many (213 and 384 million) without a line that said so. Three starts of one build: `startup/tiles` 20.735, 20.740 and 20.754 billion
instructions from the build to the first frame (0.09 %) with 1,655 to 1,790 ms (8 %);
`startup/controls` 2.695 to 2.714 billion (0.7 %, the first start of a new file the largest)
with 243 to 340 ms.

Scaling pairs. A benchmark compared at one size cannot tell a cost that is linear at that size
and quadratic above it. The benchmarks of `trees::Scaling` (the start of a wall of tiles, its
attachment, its detachment, the clearing of a canvas, the removal of every second child, a class
set on every tile, a resource of the root replaced) and `layout_subsystem::ScrollContent.offset`
are measured at a size and at four times that size, each one whole operation, and the gate adds
a line for each pair, `scaling/<benchmark>[<parameter>=<size>..<four times the size>]`: the
instructions at the larger size over those at the smaller, for the base and for the candidate. A
cost linear in the size has 4 or less (the fixed part of an operation does not grow), one that
grows with the size times its logarithm 4.8 at these sizes, a quadratic one 16. The limit is 4.6.
A pair over it is `REGRESSED (scaling)` and fails the gate, unless the base is over it too and
the candidate is not further over than the tolerance of the instructions: that is
`over its limit (as the base)`, a finding that is on the base already, shown in every table until
it is fixed. The pairs need the instructions, so they are there where the system counts them.
Section 9.80 has the pairs of the main branch.

Tolerances. A metric is over its tolerance when the candidate is slower than the base by more than
`--tolerance` (default 5 %) times the factor of the metric, and by more than a floor below which
the measurement resolves nothing (0.05 ms a frame, 2 ns an operation):

| Metric | Factor | Why |
|---|---:|---|
| Instructions of a frame on the UI thread and on the render thread | 1 % whatever `--tolerance` is | a build counted twice differs by up to 0.6 % on the render thread and by up to 2,449 instructions on the UI thread, whose frames take a hundred thousand in the small scenes (floor 3,000) |
| Instructions of a frame, all threads | 2 % whatever `--tolerance` is | the same with the workers |
| The pointer alone | 10 % whatever `--tolerance` is | the difference of two counts has the noise of both (floor 5,000, and 1 % of the scene) |
| Instructions of a part of a start | 3 % whatever `--tolerance` is | counted once a run; two runs differ by up to 1.3 %, a few by more, so it has to rise by more than its scatter as well (floor 50,000) |
| Frames drawn, or left out | 1 % | one frame more or less is no change (floor 1.5 frames) |
| Memory after the frames of a scene (`frames_mb`) | 2 % whatever `--tolerance` is | the rounds of a build differ by 0.2 to 0.4 % (the median of the scenes); a few scenes have two sizes, so it has to rise by more than its scatter as well (floor 2 MB) |
| A time of a scene with the instructions of the base | 10 %, or the factor of the time where that is more | the scatter of the scene in the same run decides beside it |
| Growth of the memory in those frames, and in the second half of them | 6; 12 | what the system takes back and gives again moves it; what is kept of every frame doubles it (floors 2 and 1.5 MB) |
| UI thread and wall time of a frame | 1 | hundreds of frames of a deterministic CPU workload |
| Render thread time of a frame | 1.5 | it runs beside the UI thread and moves with core placement and glyph cache state |
| UI thread, render thread and wall time of a frame benchmark | as above | compared for a frame the surface received, not for a frame of the clock |
| TreeDataGrid and tree benchmark operation | 2 (3 under 100 ns) | short iterations in a new process per run; heap and code layout move a benchmark by several percent, and the shortest operations are near the timer |
| Instructions of such an operation | 2 % whatever `--tolerance` is | a count, the same to a hundredth of a percent between two processes of a build (floor one instruction) |
| Build and show of a scene (`build_ms`, `show_ms`) | 1.5 | measured once a run: one sample a round (floor 0.5 ms) |
| Start of a scene (`startup_ms`) | 1 | the sum of the two (floor 0.5 ms) |
| First frame of a scene of the start (`first_frame_ms`) | 1.5 | measured once a run |
| Memory of a start (`build_mb`, `show_mb`, `first_frame_mb`; `startup_mb`) | 2; 1 | resident memory moves with what the allocator returns to the system; the sum less (floor 1 MB) |
| Size of an object of an element (`sizes/...`) | 0 | exact: any growth is a regression |
| Scaling pair (`scaling/...`) | a ratio of at most 4.6 | instructions at four times the size over those at the size: 4 is linear |
| Window: first frame and time a frame | 2 | a real process: the display, the system compositor, the disk and the shader caches (floors 20 ms and 0.5 ms) |

A regression the gate reports after its extra rounds is a real one; a change that is meant to
cost work says so in the pull request, with the table. A benchmark that is slower in time alone
does not fail the gate, and one that is slower by a lot, or in two gates, is looked at: its counts on
the two sides, the sizes of the objects it uses (`sizes/...`), and a second run of it. When the counts and the sizes are those of
the base and the code the benchmark runs is not what the change touches, the time is that of
where this build put the code and the data. Where the line stays over its tolerance in the second
run, a third check settles it: the candidate built once more with a few bytes in front of the
code of the libraries (`core::arch::global_asm!(".section __TEXT,__text,regular,pure_instructions",
".space 36", ".p2align 2");` at the end of the `lib.rs` of the benchmark crate, not committed),
and the line run with that program and the two of the gate (`FERROUI_BENCH_FILTER`,
`FERROUI_BENCH_ITERATIONS`, the cycles beside the instructions). Code that is slower for what it
does is slower wherever it is put; section 9.57 has a case that was not.

### 8.2 The gate on every platform

The gate of section 8.1 runs on the machine of whoever changes the code, which is a Mac. A
regression that only one platform has is not seen there: section 9.56 is one that only the browser
had. So the gate runs on every platform the framework supports before a release (`docs/release.md`,
section 8.4), and whenever a change is about one platform. It is the same script everywhere; what
differs is where the window suite runs and where the sources come from.

| Platform | The suites | How it is run |
|---|---|---|
| macOS | all | `python3 scripts/perf/gate.py --base <base>` |
| Linux | all | the same, in a display: `xvfb-run -a python3 scripts/perf/gate.py ...` |
| Windows | all | the same, in the session of a signed-in user (a window needs a desktop) |
| Android | `window` | `--only window --window-device android`, an emulator or a device that runs |
| iOS | `window` | `--only window --window-device ios`, a simulator that is booted |
| Browser | `browser` | `--only browser --browser-site <folder or address>`, headless Chrome |

The window suite draws with the GPU backend the platform's applications get, whatever that is on
the machine, the emulator or the simulator; the browser suite counts what WebGL is asked for.

- **The suites without a window** (`counters`, `gauntlet`, `frames`, `framework`, `tdg`) draw into
  a raster framebuffer and need no display: they are the same on macOS, Linux and Windows, and say
  what the compiler and the allocator of each platform make of the same code. On a device and in a
  browser they do not run: a test binary is not an application there.
- **The window suite on a device** (`--window-device android` or `ios`, with `--device-id` when
  more than one is running): the scenes are those of the desktop program, in an application of
  their own, `tests/FerroUI.FrameBenchmarks.Android` (a native library of an activity) and
  `tests/FerroUI.FrameBenchmarks.iOS`. Both are a few lines: the application, the scenes and the
  report are in `tests/FerroUI.FrameBenchmarks` (`App`, `report_to`, `scene_from`), and the fonts
  are part of the program, since an application on a device has no folder of the repository. The
  gate builds the host of each side with cargo (the environment of `scripts/android/env.sh`, the
  SDK of the simulator), packages it with `scripts/android/apk.sh package --no-cargo` or
  `scripts/ios/bundle.sh --no-build`, and installs both sides under ids of their own
  (`org.ferroui.framebenchmarks.base`, `.candidate`). A scene is started with the command of the
  platform: on Android `am start` with the scene as an extra of the intent (`FRAMES_SCENE`), the
  `PERF` lines read from the log of the device (tag `ferroui-frames`); on iOS `simctl launch` with
  the scene in the environment of the process, the lines read from its console. The program says
  which scene it shows (`PERF scene`), and the gate fails when it is not the one asked for.
- **The first frames of a device are timed where they happen.** On iOS the times are from the
  command that starts the scene, as on the desktop: the simulator runs on the machine of the
  gate, and its console is a pipe. On Android they are those of the log of the device
  (`logcat -v threadtime`), from the line with which the activity manager says it started the
  process (`Start proc`) to the `PERF` lines of that process, and of no other. A time taken on
  the machine of the gate has in it what `adb` takes to start the scene and what a line takes
  to arrive, and the second is not the same for every line. The log of a run keeps the time
  each line arrived at in front of it.
- **A side begins its scenes on a device with a launch that is not measured** (`warm_device`,
  three seconds of its first scene). An application started after another one ran starts later,
  before a line of its code runs, and its second launch does not. The sides take turns, so the
  first scene of a side was timed by which side went before it. Nine rounds on the emulator, the
  text scene, from the start of the process to the line with which the program names its scene
  and to its first frame:

  | The text scene of the candidate | To its scene, ms | To its first frame, ms |
  | --- | ---: | ---: |
  | After the scenes of the base (five rounds) | 277 to 298 | 292 to 311 |
  | After its own scenes of the round before (four rounds) | 87 to 109 | 97 to 121 |
  | The base, in either place | 84 to 109 | 103 to 134 |

  The median of the nine was 292 ms against 131 ms, a first frame twice as late that no frame
  was part of: from the scene to the first frame the candidate took 14 ms and the base 22 ms.
  The base did not show it. The likely cause, not proven, is the memory of the emulator: the
  last scene of a side, the lines, is much the heavier one on the base of that run, and what it
  takes is taken from the pages of the other application. With the launch that does not count
  both sides start their first scene as they start every other one.
- **Where the candidate is not a git checkout** (a machine that gets its sources as a copy:
  `scripts/windows/vm-sync.sh <commit> <folder>` makes one, on any system), the base is a second
  copy, passed with `--base-dir`; the gate checks nothing out and names each side by the commit
  its copy was made from. `--copy-gate` copies the candidate's benchmark code into that tree as it
  does into a worktree.
- **The numbers of an emulator, a simulator and a virtual machine** are those of the machine
  below them and of its drivers: they are compared with the other side on the same one, in the
  same run, and never with the numbers of another platform. A virtual machine or an emulator runs
  alone while it is measured.

#### 2026-11-29: the measurement pass of 0.6.0

The main branch at `e89ccb555`, the comparison's program built from this checkout
(`benchmarks/comparison/compare.py build local`, the published Skia binding), measured by the
comparison's harness: three rounds, each a first start and a second start, the median of each.

**This run is diagnostic, not one to publish.** The harness refused the display: another
window was composited 36 to 47 times a second, where it allows 5. The machine also idled at 2 to
3.6 cores of other work, with about 3 cores taken by other processes during each leg. The rates
below are lower than in the tables above for the same scenes (the gauntlet's second start 41.5
here against 52.4 there). They are what this machine gave, not a measured regression. The
publishable run repeats this table on a quiet display.

| Scene | Start | Frames a second | First frame | CPU a frame | 60 less the start |
| --- | --- | ---: | ---: | ---: | ---: |
| Gauntlet, tier 16 | first | 33.9 | 1.32 s | 74.3 ms | 52.1 |
| | second | 41.5 | 0.69 s | 68.2 ms | 55.9 |
| Wall, tier 20 | first | 41.8 | 2.98 s | 16.6 ms | 42.1 |
| | second | 45.0 | 2.49 s | 15.3 ms | 45.1 |
| Patchwork, tier 12 | first | 54.1 | 1.00 s | 20.1 ms | 54.0 |
| | second | 56.9 | 0.54 s | 19.0 ms | 56.8 |
| Patchwork, tier 17 | first | 50.9 | 1.40 s | 45.8 ms | 51.6 |
| | second | 54.1 | 0.85 s | 45.5 ms | 54.9 |
| Patchwork, tier 20 | first | 31.8 | 1.88 s | 89.8 ms | 48.7 |
| | second | 34.3 | 1.41 s | 88.8 ms | 51.5 |

A run is 10 s, and its rate counts the time before the first frame. "60 less the start" is the
rate of a program that loses no frame once it runs: 60 x (1 - first frame / 10 s).

No scene holds 60 on a second start, and no first start is within two frames a second of its
second start. What limits each:

- **The gauntlet, tier 16: the UI thread**, about 14 frames a second once it runs, and the
  start about 4.
  - In a sample of 8 s of the second start (the program built with its symbols), the UI thread
    is busy 71 % of the time: layout 35 % (measure 21 %) and the commit to the compositor 20 %.
    The render thread does 48 % of work and the two bands 49 and 43 %.
  - A frame, counted (`perf-counters`): 2,410 measures, 6,496 arranges, 8,351 property changes
    (4,726 objects visited by walks of inherited values), 3,387 visuals recorded, 435 text
    layouts made, 7,391 objects of a batch to the render thread.
  - Its frames that miss the display are frames of the UI thread: it is the thread with the most
    work, and a frame that misses takes two.
- **The wall, tier 20: its first frame**, 2.49 s on a second start. Once it shows, the wall
  draws nothing new: the UI thread waits in 6,253 of 6,284 samples, and a frame is one measure
  and one recorded visual. A sample of the start, all on the UI thread:
  - the tree built before the loop runs, about a quarter of the samples;
  - the first layout, 18 %;
  - the first frame rendered on the UI thread (`Compositor::render_on_this_thread`), 26 %.

  The render thread reads the first batch and the bounds of its drawing items (18 %).
- **The patchwork, tier 12: its first frame**, 0.54 s. Once it runs it loses no frame: the bands
  are busy 19 and 22 %, the render thread 13 %, the UI thread 11 %.
- **The patchwork, tier 17: its first frame**, 0.85 s, and about one frame a second once it runs.
  It draws in three bands, busy 65 to 72 %; the render thread is busy 40 %, the UI thread 29 %.
- **The patchwork, tier 20: the three threads that record the bands**, about 17 frames a second
  once it runs.
  - Each band is busy 81 to 83 %, replaying the picture of the frame into Skia's Graphite:
    - text 47 % (glyph runs drawn from the atlas);
    - rounded rectangles 15 %;
    - ovals 7 %;
    - the flush of the draw pass 10 %.
  - The UI thread is busy 26 % (582 measures and 652 recorded visuals a frame), the render thread
    51 %.

How it was measured:
- `benchmarks/comparison/compare.py run --diagnostic` with the five scenes and `--rounds 3`.
- For the samples, the same program built with its symbols (the release profile with
  `strip = false` for the program alone, which leaves the units of Skia as they are), started
  directly with the scene's variables. `sample` ran 8 s after a warm-up of 6 s, or from the
  launch for the start of the wall.
- For the counts, the program built with `perf-counters` and run with `FERROUI_FRAME_TIMES=1`,
  the counters of the UI thread over 300 passes.
- A thread's busy share is its samples outside waits: the run loop, the drawable, and the band
  queue that the render thread waits on.

### 8.3 The comparison's own FerroUI application, from this checkout and from the published crates

The comparison publishes numbers for a FerroUI application of its own, written on the
declarative layer, and not for `samples/GauntletBenchmark` (section 9.82 has what differs).
`benchmarks/comparison` builds that application, unchanged, two ways: from the FerroUI of
this checkout (`ferroui-local/Cargo.toml`) and from the published crates its own manifest
names. Its sources are a submodule that a clone does not fetch
(`git submodule update --init --checkout benchmarks/comparison/upstream`).
`benchmarks/comparison/compare.py build` builds the two, and `compare.py run --scenario
gauntlet:16 --rounds 2` runs the comparison's harness on each and prints them beside each
other. The first run, a display with other windows on it (`--diagnostic`), the main branch
against 0.5.0:

| Gauntlet, tier 16 | This checkout | Published 0.5.0 |
| --- | ---: | ---: |
| First start: frames a second over the run | 33.8 | 28.4 |
| First start: first frame | 1.39 s | 2.02 s |
| Second start: frames a second over the run | 37.5 | 35.0 |
| Second start: first frame | 0.56 s | 0.55 s |
| Second start: CPU a frame | 67.1 ms | 70.3 ms |

The same run at the end of that day, three starts each, with what sections 9.81 to 9.83
and section 4.23 of `docs/binary-size.md` changed on the main branch (the pipelines of a
frame compiled side by side, the reactive runtime, the records of pipelines, the selectors
by name):

| Gauntlet, tier 16 | This checkout | Published 0.5.0 |
| --- | ---: | ---: |
| First start: frames a second over the run | 39.9 | 28.7 |
| First start: first frame | 1.12 s | 2.03 s |
| First start: CPU a frame | 58.8 ms | 69.2 ms |
| Second start: frames a second over the run | 43.3 | 34.9 |
| Second start: first frame | 0.53 s | 0.56 s |
| Second start: CPU a frame | 58.1 ms | 67.4 ms |

What was left in the steady rate of that application then (a sample of its UI thread, the
time of each class's own layout, beside the sample of this repository): text measured, 537
ms against 428; the shapes of its sparklines measured every frame, 114 ms against none; its
grids measured, 112 ms against 22.

The same run a day later, three starts each, with sections 9.82 (a run of an effect asks for
no memory) and 9.84 to 9.86 on the main branch (texts of one colour share their layouts,
shader libraries made when the application is built, measure holds of a canvas, of a grid of
one star row and of an axis that is cut):

| Gauntlet, tier 16 | This checkout | Published 0.5.0 |
| --- | ---: | ---: |
| First start: frames a second over the run | 46.8 | 28.7 |
| First start: first frame | 1.04 s | 2.08 s |
| First start: CPU a frame | 51.3 ms | 69.0 ms |
| Second start: frames a second over the run | 49.5 | 35.7 |
| Second start: first frame | 0.52 s | 0.56 s |
| Second start: CPU a frame | 51.2 ms | 65.9 ms |

What is left in its steady rate: its UI thread is busy 88 % of the time and its render
thread 48 %, so the UI thread sets the rate. A frame of it runs 2,410 measures against 1,148
of the sample of this repository and makes 1,122 objects against 493 (each card replaces
the two column definitions of its progress bar and the geometries of two shapes); the rest
is recording, text and the reactive runtime, none of them above a quarter. What is left of
its first start is the system's check of a program it never ran and the application's own
start (section 9.85).

The harness measures a window on a display from outside the application, so this is not a
suite of the gate; it is where a change to the declarative layer or to the start is measured
as the comparison will measure it.

#### 8.3.1 A first start, counted (#806)

What is left of #806 is measured on a first start: the start of a program file the system has
never run. `scripts/perf/first_start.py` copies the program to a new folder under a new name for
each round, so each round is a first start, and starts the same copy again for the second start
beside it:

```sh
python3 scripts/perf/first_start.py target/release/perf-compare-ferroui --env PERF_SCENARIO=patchwork --env PERF_TIER=17
python3 scripts/perf/first_start.py <program> --rounds 5 --seconds 6 --within 2000
```

For each start it gives the time from the start of the process to `PERF first_frame` and the
frames a second of the first seconds, and, through `FERROUI_PIPELINE_RECORD`, the pipelines made
within the first two seconds by what a record can do about them: made on a draw with a key (a
record would have made them ahead), left out (pipelines Skia does not make from a key today:
textures through `CoordNormalize`, its own runtime effects), and those a record made already.
The first frame of a first start less that of a second start is the part before the program's
own code; the program's own phases by instructions are the start lines of the gate (section 8.1).

**Part 2: application start phases by instructions** (`ferroui-frame-benchmarks --release --test frames`
with `GATE_SURFACE=metal`, Apple M1):

| Start scene | Build | Content | Show | First frame | Total instructions | Wall ms | Memory MB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `startup/tiles` (58,696 tiles) | 3.88 B (24.1 %) | 0.23 B (1.4 %) | 3.52 B (21.8 %) | 8.49 B (52.7 %) | 16.11 B | 1,632.5 | 1,707.4 |
| `startup/controls` (1,600 Fluent controls) | 0.04 B (1.8 %) | 0.13 B (5.6 %) | 1.68 B (71.4 %) | 0.50 B (21.2 %) | 2.36 B | 300.9 | 195.3 |

On a heavy static tile wall (`startup/tiles`), half the start instructions are in the first
compositor/render frame (`first_frame`, 52.7 %), split between UI recording (`325.6 ms`) and the
first Graphite Metal frame (`567.6 ms`); on a templated Fluent form (`startup/controls`),
71.4 % of instructions are in `show` (theme/template instantiation and initial layout).

**Part 3: first-start pipelines and BGRA8 record refresh.** Measuring `perf-compare-ferroui`
(40.6 MB release build, Apple M1, three alternating rounds per scene, median) showed that
`ordinary-macos-apple.fpr` (37 keys, 2,251 bytes) still held only `RGBA8` (27) and `R8` (4)
pipelines from before `PipelinedLayerSurface` switched to native `BGRA8888` on Apple platforms.
As a result, every macOS first start precompiled 31 unused `RGBA8`/`R8` pipelines while still
compiling 5 to 17 ordinary `BGRA8` pipelines on first draw (`BitmapTextRenderStep`,
`AnalyticRRectRenderStep`, `CoverBoundsRenderStep`, `TessellateWedgesRenderStep`,
`TessellateStrokesRenderStep`, `CoverageMaskRenderStep`, `AnalyticBlurRenderStep`,
`LinearGradient4`).

Refreshing `src/Skia/FerroUI.Skia.Graphite/graphite/records/ordinary-macos-apple.fpr` with the
deduplicated `BGRA8`/`R8`/`RGBA8` record (32 keys, 2,040 bytes, 211 bytes smaller than before;
all shader texts already hit `ordinary-macos-apple.fmz`, verified by
`the_record_of_ordinary_drawing_is_taken_whole_where_it_is_used` and
`the_libraries_of_ordinary_drawing_are_found_by_the_pipelines_of_the_record`) removes every
recordable on-draw pipeline compilation across all three scenes:

| Scene (Apple M1, 3 alternating rounds, median) | Before: first / second frame (s) | After: first / second frame (s) | Before: first / second fps | After: first / second fps | Record | Draw `key` | Left out | No key |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `gauntlet:16` (within 2,000 ms) | 0.722 / 0.238 | 0.675 / 0.241 | 56.7 / 56.5 | 57.0 / 57.2 | 31 -> 32 | 17 -> 0 | 20 | 8 |
| `patchwork:17` (within 2,000 ms) | 0.812 / 0.381 | 0.842 / 0.381 | 39.2 / 37.8 | 38.5 / 39.8 | 31 -> 32 | 13 -> 0 | 17 | 8 |
| `wall:20` (within 3,000 ms) | 1.377 / 1.032 | 1.381 / 0.975 | 49.0 / 49.2 | 49.0 / 49.0 | 31 -> 32 | 5 -> 0 | 17 | 8 |

What remains of a first start after refreshing the record is the OS code-signature check of a
never-run binary (0.41 to 0.48 s between first and second starts of the 40.6 MB binary), the
application's own start above, and the pipelines the pinned Skia cannot precompile from a key
today (17 to 20 `CoordNormalize` / `$1DBlur` pipelines marked `left out`, and 8 `RuntimeEffect`
pipelines marked `no key`). That completes the three parts of #806.

### 8.4 The rules of an optimization

These hold for every change that is made for speed, memory or size.

1. **Hard rule: not for the benchmark alone.** A benchmark is where a cost is found, not what
   the change is for. The change is made in the mechanism that has the cost, so that every
   user of the mechanism gets it, and not in the one path the benchmark runs. Before the pull
   request goes up, the places connected to it are looked for: the other classes that go
   through the same code, the other callers of the same function, the same pattern in the
   sibling backends and platforms. They get the change in the same pull request or in the
   next part of its stack. (Section 9.88: the cost was found in the polylines of one
   screen; the change is in `Shape`, and rectangles, ellipses and lines that are resized or
   moved got it too.)
2. **The search has an end.** One pass over the same mechanism: its classes, its callers,
   its siblings. What that pass finds and does not change is written down, with the reason,
   in the section of the change; nothing further is hunted. A place that would need a design
   of its own is a ticket, not a detour.
3. **Every optimization has a benchmark in the gate.** If no suite of the gate runs the code
   that was changed, a benchmark that does is part of the change (section 8.1), so that the
   gain is held and the general case is measured, not only the screen that showed the cost.
4. **Drawing stays on the GPU.** Nothing that is drawn by the GPU is moved to the CPU for a
   number, in any backend.
5. **The pictures and the public API are the same.** A change that draws another picture or
   changes a signature is not an optimization; what a deviation from the reference changes is
   in `DEVIATIONS.md`.
6. **Measured, both ways.** The numbers before and after are in the section of the change; a
   change that does not improve what it was made for is left out, with its numbers.
7. **The gate.** A narrow change gets a gate of the suites that run it; the whole gate runs on
   the last part of a stack of changes, before the stack lands (section 8.1).
8. **The measurement is checked first.** A number that breaks a rule of section 8.7 decides
   nothing.

### 8.5 The goal: a smooth 60 frames a second in the scenes of the comparison

The goal (#807) is that the FerroUI program of the framework comparison, which is written on
the declarative layer, holds 60 frames a second in its three scenes (the gauntlet, the still
wall, the patchwork) at the tiers the comparison publishes, on a first and on a second start,
and shows its first frame as soon as the fastest programs do. The sample of this repository,
written on the controls, runs the same gauntlet at 55 to 60; the difference is what the
declarative layer and the paths it takes through the controls still cost.

Where it stands, with the harness of the comparison (gauntlet, tier 16, three starts each,
the median):

| | Published 0.5.0 | Main branch | With sections 9.87 to 9.89 |
| --- | ---: | ---: | ---: |
| Second start: frames a second | 35.7 | 49.7 | 51.9 |
| First start: frames a second | 28.7 | 46.4 | 49.6 |
| First start: first frame | 2.08 s | 1.04 s | 1.03 s |
| Second start: first frame | 0.56 s | 0.52 s | 0.49 s |
| Second start: CPU a frame | 65.9 ms | 51.5 ms | 49.4 ms |

The leader of the comparison runs the scene at 54 to 58 with a first frame at 0.66 to
0.87 s.

**The three scenes** (#801; the main branch with sections 9.87 to 9.89, the harness of the
comparison, three rounds, the median). A run of the harness is 10 s and its rate counts the
time before the first frame:

| Scene | First start | Second start | First frame, first / second start | CPU a frame |
| --- | ---: | ---: | ---: | ---: |
| Gauntlet, tier 16 | 49.5 | 52.4 | 1.01 s / 0.51 s | 49.5 ms |
| Wall, tier 20 | 45.5 | 48.6 | 2.41 s / 1.91 s | 26.2 ms |
| Patchwork, tier 12 | 54.5 | 57.4 | 0.93 s / 0.42 s | 20.4 ms |
| Patchwork, tier 17 | 52.1 | 55.4 | 1.26 s / 0.74 s | 41.3 ms |
| Patchwork, tier 20 | 31.8 | 34.3 | 1.65 s / 1.12 s | 79.4 ms |

The wall at tier 20 and the patchwork at tiers 12 and 17 lose no frame once they run: their
rate is 60 less the share of the run before the first frame (60 x (1 - 1.91 / 10) = 48.5 for
the wall; 57.5 and 55.6 for the patchworks). On these three the whole distance to 60 is the
time to the first frame. The gauntlet loses about 3 frames a second to its start and about
4.5 to frames that are late. The patchwork at tier 20 is the one scene its steady rate
limits.

**What sets the rate.** The UI thread: on the main branch it is busy 88 % of the time and
the render thread 48 %. A frame has 16.7 ms, and a frame that misses the display takes two,
so the rate falls in steps: 52 frames a second is one frame in seven late, not a frame that
is 15 % too slow. What a frame of the declarative program does, counted with
`perf-counters`, beside the sample of this repository:

| A frame, gauntlet tier 16 | The declarative program | Before sections 9.84 to 9.89 | The sample | What is left |
| --- | ---: | ---: | ---: | --- |
| Measures | 2,410 | 4,457 | 1,148 | #802 |
| Objects made | 602 | 1,116 | 493 | #803, #805 |
| Property changes raised | 11,800 | 12,280 | 6,080 | #803 |
| Runs of effects of the declarative layer | about 2,000 | about 2,000 | none | #804 |
| Visuals recorded | 3,387 | 5,695 | 4,968 | |
| Text blocks drawn | 836 | 1,708 | | |
| Text layouts made | 435 | 781 | 431 | |
| Objects of a batch to the render thread | 7,391 | 10,587 | | |

**What is missing**, in the order of what it is expected to give:

1. **Measures** (#802). A cell of a star column holds over the widths of the grid at which
   the column keeps the cell inside the cell's own hold, and under layout rounding the grid
   takes one rounding step off each side of that range. At tier 16 every size is multiplied
   by 0.12: a wrapped title holds one or two pixels of width, the two steps take all of it,
   the header grid of every card holds one width, and so does the card. About a thousand of
   the 2,410 measures are cards that could have held.
2. **Notifications and objects** (#803). Each card replaces the two column definitions of its
   progress bar every frame: 545 definitions made and dropped. A definition that gets an
   inheritance parent is told every inherited value of the tree above it, whether or not
   something hears it: about 4,200 of the 11,800 property changes.
3. **The declarative layer** (#804). A property that follows a closure boxes the value of
   every run and sets it through the untyped setter: about 2,000 runs a frame, and the
   runtime is 17 % of the UI thread, two thirds of it in these runs.
4. **Geometries that are written again** (#805). Section 9.88 keeps the geometry of the
   shapes whose geometry is a rectangle, an ellipse, a line or a list of points; the stream
   geometries (arcs, sectors, a border with unequal corners) are still made new. Done since:
   section 9.105.
5. **The bands of a frame** (#810). The patchwork at tier 20 is limited by drawing: its UI
   thread is busy 29 % of the time, its render thread 50 %, and the two threads that record
   the bands of a frame 87 and 81 %. With the default of the bands changed for the
   measurement (second start, frames a second and CPU a frame):

   | Bands | Patchwork 20 | Gauntlet 16 | Patchwork 17 |
   | --- | ---: | ---: | ---: |
   | 2 (the default) | 34.3, 79 ms | 52.4, 50 ms | 55.4, 41 ms |
   | 3 | 43.2, 81 ms | 52.3, 55 ms | 55.5, 48 ms |
   | 4 | 45.0, 92 ms | 51.4, 58 ms | 45.2, 61 ms |

   A third band gives the frame that does not fit a quarter more frames; the frames that fit
   pay a tenth more CPU for nothing, and a fourth band costs the patchwork of tier 17 ten
   frames a second (six busy threads on five performance cores). The number of bands has to
   follow what the frame costs.
6. **The start of a large tree** (#811). The wall at tier 20 is 293,480 elements (58,696
   tiles of a border, a grid, two text blocks and a dot) and the rows that hold them. At
   its first frame the program holds 2.1 GB of heap in 13.7 million blocks: 47 blocks and
   7.5 kB an element. Of its UI
   thread's start, building the tree is about 40 %, the first layout 22 %, recording and the
   commit 25 %. By the function that asked (a tile of the wall at tier 10, 266 blocks and
   46 kB): the five elements 6.4 kB in 5 blocks; the owners of the declarative layer 4.9 kB
   in 24; the effective values of the properties 4.7 kB in 32; the nodes of the reactive
   runtime 3.1 kB (two owners for every element, with or without handlers); the recorded
   drawings 4.2 kB in 20; the text layouts of the two texts 4.2 kB in 21; the properties of
   the builder 1.1 kB in 27; a font family made for every text block 0.8 kB; the default
   run properties of every text block 0.6 kB. A static element need not keep an owner, a
   node or the boxed properties it was built from.
7. **The first start** (#806, #786). Of the 1.03 s to the first frame, the system's check of
   a program it never ran is about 0.19 s and 8 ms for every megabyte of the program
   (23.0 MB), the application's own start is about 0.3 s, and the states of the pipelines
   are still made on the first frames (the libraries are not, section 9.85).

**The order of the work.** The changes that are open and the experiments that were planned
before (#763) are finished first; the experiments of this goal follow them (#801, the
measurement, is the table above); the work on the size of the binary (#570) goes on beside
both, and each megabyte it takes off is also time off the first start.

**The goal is reached** when the three scenes hold 60 frames a second at the published tiers
on a second start, with a first start within two frames a second of it, or when each scene
that does not has what limits it named and measured. The rules of section 8.4 hold for every
step: the change is in the mechanism, the connected places get it, a benchmark of the gate
holds it.

### 8.6 The count of unchanged drawings (#821)

Experiment #821 builds a kept GPU surface for content that rests only if a count shows that the
drawings that did not change are more than a third of what a frame replays. The count is in the
framework (`unchanged_drawings.rs`, `FERROUI_UNCHANGED_DRAWINGS` with `perf-counters`); the run is
a script:

```sh
python3 scripts/perf/count_unchanged_drawings.py --build                       # the sample with `counters`
python3 scripts/perf/count_unchanged_drawings.py --bands 2,4                   # patchwork 17 and 20, gauntlet 16
python3 scripts/perf/count_unchanged_drawings.py --scenes wall:20 --settled 120
```

It runs the gauntlet sample (`samples/GauntletBenchmark`) at each scene and tier, with the bands
of a pipelined Skia frame set by `PERF_BANDS` when `--bands` is given, reads the report the
render thread prints every 300 frames (the first one, before the screen rests, is left out), and
prints a table: drawings a frame, the settled ones and their share of the drawings, of the bytes
of their operations and of the replay time, and whether the kept surface pays. The share of the
bytes stands for the share of the band time, since the bands play the recording the render thread
makes.

**Measured counts & decision (quiet Apple M1, Skia Graphite Metal, 1280×820 @ 2× DPI):**

- **Subtree stability audit** (`patchwork:17` and `patchwork:20`, frame 200, settled >= 60 frames):
  - `patchwork:17`: the 3 sliding `PatchCard` subtrees (`317×80` logical px each, 1.14 MiB total VRAM @ 2× DPI) account for **7,638 drawings = 36.59%** of the frame while translating via `TranslateTransform` for 192 consecutive frames with zero inner subtree mutation (exceeding the one-third threshold).
  - `patchwork:20`: the same 3 sliding `PatchCard` subtrees (`315×79` logical px each, 1.14 MiB total VRAM @ 2× DPI) account for **14,226 drawings = 30.72%** of the frame (plus `6.82%` on the second settled container).
- **Implementation (`KeptSurfacePool`, `server_composition_visual_cache.rs`, #821)**:
  - Tracks settled GPU-eligible subtrees automatically with zero struct growth on `ServerCompositionVisual` (uses 3 bits of `draw_item_flags: Cell<u8>` that were free).
  - Promotes a subtree when as much as the last frame drew of it was replayed a second time, 256 drawings at least: a small one after 8 frames and a large one after 2 (sections 9.r8-frame-1 and 9.r8-frame-11; section 9.155 says what happens below a subtree that cannot be kept) (`>= 32` replayed draws, `>= 1024` logical px², pure 1:1 DPI translation, no active effects/backdrops/adorners/explicit `CacheMode`), capped at `2048 px` per side, `4 MiB` per surface, and `16 MiB` total VRAM per target with LRU eviction, never of a surface the last frame drew from, and 120-frame idle expiry.
  - Makes the surface with the pixels of the window at the place of the visual, and draws into it what is seen of the visual, in blocks of an eighth of each side, when it is seen (section 9.r8-frame-11). Draws a visual that moves from it between the pixels, and once more when it rests (section 9.r8-frame-7): one of more than 256 drawings in the window, and into a surface of that place only when more frames need it there, immediately invalidates and drops layers on inner subtree mutations (`is_dirty_for_render_in_subgraph`, `content_changed`, `draw_items_dirty`) while keeping surfaces hot across own-transform/offset/opacity moves, and clears on device reset / target disposal / visual detach (`FERROUI_KEPT_SURFACE=off` disables; `FERROUI_KEPT_SURFACE=stats` logs pool statistics).
- **3-round alternating A/B on quiet Apple M1 (Skia Graphite Metal, 40 warmup + 200 measured frames):**

| Scene | Bands | `OFF` FPS / p95 / CPU / RSS | `KeptSurfacePool` FPS / p95 / CPU / RSS | Delta |
|---|---:|---:|---:|---:|
| `patchwork:17` | 2 | `31.28` / `38.1 ms` / `50.6 ms/f` / `643 MB` | **`39.80` / `32.1 ms` / `37.7 ms/f` / `643 MB`** | **`+27.2%` FPS, `-15.7%` p95, `-25.6%` CPU, `+0 MB` RSS** |
| `patchwork:17` | 4 | `33.81` / `38.6 ms` / `61.3 ms/f` / `672 MB` | **`45.11` / `27.6 ms` / `45.1 ms/f` / `673 MB`** | **`+33.4%` FPS, `-28.5%` p95, `-26.5%` CPU, `+1 MB` RSS** |
| `patchwork:20` | 2 | `17.36` / `64.8 ms` / `89.4 ms/f` / `1055 MB` | **`21.77` / `56.4 ms` / `67.9 ms/f` / `1043 MB`** | **`+25.4%` FPS, `-13.0%` p95, `-24.0%` CPU, `-12 MB` RSS** |
| `patchwork:20` | 4 | `20.91` / `54.6 ms` / `101.9 ms/f` / `1071 MB` | **`26.84` / `45.8 ms` / `77.5 ms/f` / `1066 MB`** | **`+28.4%` FPS, `-16.1%` p95, `-23.9%` CPU, `-4 MB` RSS** |
| `gauntlet:16` | 2 | `38.20` / `30.2 ms` / `36.5 ms/f` / `325 MB` | **`38.00` / `30.2 ms` / `36.4 ms/f` / `324 MB`** | `-0.5%` FPS, `0.0%` p95, `-0.1%` CPU, `-1 MB` RSS |
| `wall:20` | 2 | `60.00` / `18.6 ms` / `12.4 ms/f` / `1804 MB` | **`60.00` / `18.6 ms` / `12.2 ms/f` / `1806 MB`** | `+0.0%` FPS, `0.0%` p95, `-1.0%` CPU, `+2 MB` RSS |

- Pool telemetry on `patchwork:17` / `patchwork:20` (200 frames): `5` promotions, `564–568` hits, `3` invalidations, `0` evictions, `1.21–1.24 MiB` peak VRAM.
- **Decision: KEPT** (`#821`). Visual parity: `0` differing pixels on `gauntlet:16`, `max_d = 1` on `patchwork:20` (`0` pixels > 1 across 4.2M pixels), and `0.021%` edge pixels (`max_d = 24`) on continuously fractional-Y-translating `PatchCard`s in `patchwork:17` (matching standard `BitmapCache` bilinear sampling).

### 8.7 Rules for every measurement

They hold for time, instructions, memory, size, start and test results alike, on every machine.

1. **Say what the number counts**, and what it does not. Waiting, preparation and the measuring itself are not the work.
2. **Compare equal work.** Both sides give the same result, and the amount that was done (frames, items, bytes, tests) stands beside the cost. Less work
   that gives less is not faster.
3. **Change one thing.** Sources, base, tools, build, settings and machine are the same on both sides and known. If one of them changes, both sides are
   measured again.
4. **Look at the parts.** A total, an average or a threshold can hide a loss. The number is taken at the level where the change acts.
5. **Know the noise first.** The same thing is measured twice before two things are compared. A difference within that is no result.
6. **Prove that the changed code ran**, on both sides, in the setup that is measured.
7. **Confirm before acting.** A second, independent method shows the same. A result that surprises is checked first, a good one as much as a bad one.
8. **Report what was measured**, with how, and say what was not measured. An expectation is not a result.
9. **Give a time with the clock of the cores.** The system chooses the clock by the load, so a program with less to do gets a slower one, and can take
   longer for less work. Two times are compared only with the clock of each (cycles for a unit of time) beside them; the work itself is compared by
   instructions and cycles. Nothing in the product raises the clock or the class of its threads to be faster in a measurement.
10. **Judge a cost that comes in lumps by its mean and its p95 as well.** Work that is put off and done for many at once, as a release of memory or the
    growth of a list, is not in the least of many runs: that one says what the shortest way costs, not what the work costs.

**Examples.** Each of these numbers was right, was believed, and was not the number of what it was called. A new case is added here.

| What it seemed to say | What was true | Rule |
|---|---|---|
| 3 % more instructions are the looks of a waiting thread at its empty queue | Without them the count is still 3 % higher (58.2 to 56.4 million), at 13 % less time; the explanation was written down before it was measured | 7, 8 |
| A scene is 7.8 times faster for each frame | 240 frames were drawn where 12 were needed (section 9.131) | 2, 7 |
| The base needs less for a frame | It left out 20 to 30 of 240 pictures | 2 |
| A still screen costs the same | The UI thread took 0.019 ms, not 0.014 ms, under the total of all threads and a limit of 0.05 ms (section 9.133) | 4 |
| A start needs no more than before | One part of it had gone from 213 to 384 million instructions | 4 |
| A scene is slower than the tolerance | Six more turns of each side gave the same times | 5 |
| Counts repeat to 0.3 % | Nobody had measured it: 0.6 % to 2.8 %, by the kind of count | 5, 8 |
| A renderer became up to 39 % slower | The benchmark drew with another renderer, on both sides | 6 |
| A branch changed the numbers | They were compared with a newer base; the changes were of others | 3 |
| Tests of a state pass or fail | The sources were a mix of two states, or an older library was loaded | 3 |
| A paragraph takes 3.7 ms for a frame where main takes 2.9, with 0.68 times the instructions | An Apple M1 gave the lighter program its small cores (15 % of the instructions ran on the big ones, 91 % of main's). With both on the small cores it is 4.8 to 5.7 ms against 8.6 | 3, 7 |
| A branch begins its frames later than main at the refreshes of a display (p95 between two of them 23.4 ms against 18.7) | The harness slept until 2 ms before a refresh, and the system ends a plain sleep up to half of its length late when nothing else is awake. The side that is finished sooner sleeps longer, so its next frame began later. With a timer that ends in time on both sides it is 19.3 ms against 18.5 | 1, 3 |
| The UI thread needs longer than main's at 60 Hz (4.31 ms for a frame against 3.62; p95 between frame starts 19.13 ms against 18.62) | It does 16.8 million instructions and main's 26.1, on big cores with 1.17 GHz and main's with 3.00: 5.0 against 10.9 million cycles. With one more thread that keeps the clock up on both sides it is 2.1 ms against 6.0, and p95 18.2 ms against 29.4, at 2.9 and 2.6 GHz | 9 |
| To make an element of .NET costs 1.8 times the instructions of the state before (802 to 1,418) | That was the least of many runs. Dead objects had gone back all at once, and go back a few at a time now: the mean fell from 172 to 134 ns, p95 from 312 to 157 ns | 4, 10 |

**The refreshes of the emulated display** (`GATE_PACED=1`, `tests/FerroUI.FrameBenchmarks/tests/counting/pace.rs`). The thread that draws sleeps
until 2 ms before a refresh with a timer that the system does not put off, and looks at the clock from there on. Until then it was a plain sleep.
A program that only sleeps, on an Apple M1: 6 ms end 3.0 ms late and 14 ms 7.0 ms late, with the other timer 0.03 to 0.04 ms. The thread has the
same class, priority and latency tier on all sides. Patchwork at 60 Hz, three band threads, 240 frames, four runs of each side in turns, the middle
and the lowest and highest one:

| The wait | | main | the state before the clip and the bands | the state after them |
|---|---|---:|---:|---:|
| plain sleep | asked for, middle | 5.2 ms | 7.4 ms | 7.0 ms |
| | ends late, middle | 0.96 ms | 3.54 ms | 3.38 ms |
| | p95 between frame starts | 18.72 (18.46 to 19.07) ms | 22.17 (21.99 to 22.27) ms | 23.41 (22.57 to 25.34) ms |
| | late frames of 240 | 0 (0 to 4) | 8.5 (8 to 9) | 6 (6 to 9) |
| a timer that ends in time | ends late, middle | 0.06 ms | 0.06 ms | 0.07 ms |
| | p95 between frame starts | 18.50 (18.39 to 18.74) ms | 18.64 (18.54 to 19.49) ms | 19.30 (18.75 to 20.01) ms |
| | late frames of 240 | 0 (0 to 0) | 1.5 (1 to 3) | 1 (0 to 2) |

When main has 5 ms more to sleep, 40 (30 to 57) of its 240 frames come late, and p95 is 34.3 ms. Numbers of the pace that were measured with the
plain sleep are not compared with later ones.

**This pace alone gives the lighter program the slower cores.** Nothing else keeps them awake: the present state runs at 1.2 GHz there and main at 3.0
(`patchwork`, an Apple M1), and p95 is 19.5 ms against 18.3. With the cores of both awake it is 18.2 against 29.4 at 2.9 and 2.6 GHz, and in a window
59.9 frames a second against 39.1 (section 9.r8-frame-12). A time, a late frame or a missed refresh of this pace is written down with that and with the clocks.

### 8.8 Google VROOOM software Vulkan 1.4 ICD benchmarks (#2488)

Measured on Linux x86_64 (4-vCPU container, `fast-release` `-O3`, `frame_gate` at 1280×820 @ 2× DPI, 30 frames with `GATE_WARMUP=0` so Frame 1 captures cold Cranelift/LLVMpipe JIT shader compilation separately from steady-state warm frames, commit-pinned `google/vrooom` `release` and `hardened,perfetto,workload-hist` ICDs vs system Mesa Lavapipe `/usr/share/vulkan/icd.d/lvp_icd.json`). `skia` renders through `GATE_SURFACE=vulkan` (`IVulkanKhrSurfacePlatformSurface`); `vello-hybrid`, `progpu`, and `progpu-rust` render through their Vulkan `wgpu` / Dawn device into the `frame_gate` target under the `ci-fast` VROOOM profile (`VROOOM_THREADS=4`, `VROOOM_WAVE_WIDTH=64`, `VROOOM_SUPER_TILE=32`, `VROOOM_SCREEN_TILE_CACHE_MB=16`, `VROOOM_SHARED_CACHE_MB=16`, `VROOOM_SHARED_CACHE_DISCARD_ON_END=1`).

#### Cross-renderer & dual-oracle results (`gauntlet:12`, `wall:9`, `patchwork:17`)

| Scenario | Renderer | Driver / Profile | Cold GPU Frame 1 (ms) | Warm Steady-State (ms / FPS) | Wall p50 / p95 (ms) | Peak RSS (MB) |
|---|---|---|---:|---:|---:|---:|
| `gauntlet:12` | `skia` (Vulkan) | VROOOM `ci-fast` | **583.9** | 346.8 / **2.88 FPS** | 350.8 / **578.1** | 601.3† |
| `gauntlet:12` | `skia` (Vulkan) | Mesa Lavapipe | 1,340.8 | 237.4 / 4.21 FPS | 236.8 / 987.0 | 423.0 |
| `wall:9` | `skia` (Vulkan) | VROOOM `ci-fast` | **463.1** | 49.7 / **20.11 FPS** | 50.1 / 299.1 | 610.3† |
| `wall:9` | `skia` (Vulkan) | Mesa Lavapipe | 534.3 | 44.7 / 22.35 FPS | 44.0 / 179.7 | 376.3 |
| `patchwork:17` | `skia` (Vulkan) | VROOOM `ci-fast` | **1,556.6** | **422.3 / 2.37 FPS** | 443.7 / 720.8 | 1,020.0† |
| `patchwork:17` | `skia` (Vulkan) | Mesa Lavapipe | 1,795.5 | 426.1 / 2.35 FPS | 436.1 / 609.4 | 813.5 |
| `gauntlet:12` | `vello-hybrid` | VROOOM `ci-fast` | **1,469.8** | 639.0 / 1.56 FPS | 634.0 / 689.0 | 723.7 |
| `gauntlet:12` | `vello-hybrid` | Mesa Lavapipe | 1,672.3 | 362.1 / 2.76 FPS | 359.9 / 454.1 | 500.0 |
| `wall:9` | `vello-hybrid` | VROOOM `ci-fast` | 1,542.8 | **28.1 / 35.60 FPS** | 28.0 / 51.6 | 740.4 |
| `patchwork:17` | `vello-hybrid` | VROOOM `ci-fast` | 2,543.9 | 547.7 / 1.83 FPS | 522.8 / 696.1 | 1,170.7 |
| `gauntlet:12` | `progpu` (C++) | VROOOM `ci-fast` | 6,828.1 | 914.6 / 1.09 FPS | 830.0 / 1,219.8 | 750.4 |
| `wall:9` | `progpu` (C++) | VROOOM `ci-fast` | 3,540.4 | **24.6 / 40.63 FPS** | 25.1 / 55.8 | 761.6 |
| `patchwork:17` | `progpu` (C++) | VROOOM `ci-fast` | 5,616.9 | 765.4 / 1.31 FPS | 702.2 / 1,338.2 | 1,161.8 |
| `gauntlet:12` | `progpu-rust` | VROOOM `ci-fast` | 4,587.2 | 1,243.6 / 0.80 FPS | 1,243.0 / 1,298.0 | 780.6 |
| `wall:9` | `progpu-rust` | VROOOM `ci-fast` | 1,054.9 | **35.5 / 28.17 FPS** | 44.9 / 52.6 | 573.5 |
| `patchwork:17` | `progpu-rust` | VROOOM `ci-fast` | — | > 240 s timeout (6 f) | — | — |

†Includes ~16–45 MB PAM readback/encoder staging from `GATE_DUMP_PAM`; without PAM dump (`skia` `gauntlet:12` below), `ci-fast` Peak RSS is `550.1–559.3 MB`.

Key findings:
- **Cold JIT compilation**: VROOOM's Cranelift 0.136 JIT is **2.30× faster** than Mesa Lavapipe's LLVMpipe JIT on `skia` `gauntlet:12` (`583.9 ms` vs `1,340.8 ms`, cutting `p95` wall time by `-41.4%`), and `12.1–13.3%` faster on `wall:9`, `patchwork:17`, and `vello-hybrid` `gauntlet:12`.
- **Warm steady-state & `JitArenaPool` / `.pgpr` amortization**: Once Cranelift pipelines are compiled in Frame 1, static-scene steady-state drops 55×–144× (`wall:9`: `40.63 FPS` on `progpu`, `35.60 FPS` on `vello-hybrid`, `28.17 FPS` on `progpu-rust`, `20.11 FPS` on `skia`). `skia` `patchwork:17` matches/edges Lavapipe (`2.37 FPS` vs `2.35 FPS`).

#### Wave-width (`W ∈ {4, 16, 64}`), super-tile (`S32` vs `S64`) & `ci-fast` RSS cap verification

Measured on `skia` Vulkan `gauntlet:12` without `GATE_DUMP_PAM` readback overhead:

| VROOOM Configuration | Cold GPU Frame 1 (ms) | Warm Steady-State (ms / FPS) | Speedup vs `W=4` | Peak RSS (MB) |
|---|---:|---:|---:|---:|
| `W=4`, `S32`, `ci-fast` (4T, 16+16 MiB caps) | 1,333.7 | 1,133.7 / 0.88 FPS | 1.00× | 550.3 |
| `W=16`, `S32`, `ci-fast` (4T, 16+16 MiB caps) | 933.5 | 692.1 / 1.44 FPS | 1.64× | 550.1 |
| `W=64`, `S32`, `ci-fast` (4T, 16+16 MiB caps) | 583.9 | 346.8 / 2.88 FPS | 3.27× | 550.3–601.3† |
| `W=64`, `S64`, `ci-fast` (4T, 16+16 MiB caps) | **535.8** | **309.6 / 3.23 FPS** | **3.67×** | 559.3 |
| `W=64`, `S32`, uncapped defaults (16-worker pools) | 588.0 | 358.3 / 2.79 FPS | 3.17× | 584.8 |

Capping VROOOM to the 4-worker `ci-fast` profile (`72.25 MiB` driver pools + `VROOOM_SHARED_CACHE_DISCARD_ON_END=1` vs `193.0 MiB` 16-worker defaults) reduces container Peak RSS by **25.5–34.7 MB** relative to uncapped defaults (`550.1–559.3 MB` vs `584.8 MB`) while slightly improving steady-state throughput (`+3.2%` at `S32`, `+15.8%` at `S64`) by eliminating worker-thread oversubscription on 4-vCPU runners.

#### Frame-30 Mean Absolute Error (`MAE / 255`) visual parity

| Comparison Pair | `gauntlet:12` | `wall:9` | `patchwork:17` |
|---|---:|---:|---:|
| `skia` (VROOOM) vs `skia` (Mesa Lavapipe) | **0.017** | **0.008** | **0.021** |
| `vello-hybrid` (VROOOM) vs `vello-hybrid` (Mesa Lavapipe) | **0.009** | — | — |
| `vello-hybrid` (VROOOM) vs `skia` (VROOOM) | 0.749 | 2.150 | 2.932 |
| `progpu` (VROOOM) vs `skia` (VROOOM) | 1.927 | 5.714 | 3.726 |
| `progpu-rust` (VROOOM) vs `progpu` (VROOOM) | 21.270‡ | **0.100** | — |

‡Animated `gauntlet:12` frame-phase divergence under slower software frame pacing (`rendered = 28`); static `wall:9` confirms `0.100 / 255` C++/Rust visual parity. Same-renderer VROOOM vs Mesa Lavapipe visual error is `≤ 0.021 / 255` across all three scenarios.

#### Perfetto & `FERROUI_VELLO_PERF=1` observability

Running `vello-hybrid` `gauntlet:12` on the hardened VROOOM ICD (`--features hardened,perfetto,workload-hist`) with `FERROUI_VELLO_PERF=1 VROOOM_VERIFY_IR=1 VROOOM_TRACE_FILE=gauntlet12_vello_vrooom.pftrace VROOOM_TRACE_LEVEL=default VROOOM_HIST=periodic` produced a valid **9.15 MiB (`9,599,197` bytes)** Perfetto trace alongside `VrooomPerfTelemetry` (`src/Vello/FerroUI.Vello/perf.rs`) and VROOOM workload histograms confirming **`100.0%` fast-path execution** across `ROP_COLOR` (`60.2% TILE_FAST OPAQUE`, `39.8% TILE_FAST PREMUL_OVER`), `CLEAR_COLOR` (`100.0% FAST_CLR_ARM`), and `CLEAR_DS` (`100.0% FAST_CLR_ARM`). Stage isolation via `VROOOM_KILL=draw|vs|setup|bin|hiz|fs|ds|tex` is surfaced directly in `FERROUI_VELLO_PERF=1` reports. See `docs/porting/vulkan.md` (Section 8.3) and `docs/porting/DEVIATIONS.md` for tuning profiles, known VROOOM 0.1.0 limits, and upstream promotion gates.

## 9. Deviations from upstream for frame cost

Each deviation keeps the observable behaviour of upstream (the same events, the same order, the
same results) and changes only how much work a frame does.

### 9.1 The disposal queue of the compositor is indexed by id

Upstream keeps the server objects to dispose with the next batch in a list and searches it for an
earlier entry of the same object before adding one. A frame in which thousands of visuals record
new draw lists disposes thousands of render data objects, which made that search quadratic: 14 %
of the UI thread in the gauntlet. `Compositor` keeps the position of each id's entry in a table
indexed by the id (ids are dense), so queueing is constant time; the batch writes the same entries
in the same order.

### 9.2 The hit-test tree reads only a bucket's children

The composition hit-test tree splits a collection's children into buckets of 32 in z order and
checks a bucket again when the readback revision changed. Checking a bucket took a snapshot of the
whole collection, so a hit test over a collection of thousands of children was quadratic (97 % of
the UI thread on the still wall with the pointer in the window). A bucket now reads its own 32
children by index.

### 9.3 A store keeps the results of its inherited lookups

A read of an inherited property the object does not hold walks its inheritance ancestors to the
nearest one that holds it, as upstream does. A layout pass reads inherited properties about
400,000 times a frame in the gauntlet (`UseLayoutRounding`, `FlowDirection` and the text
properties, nearly all of them held by no ancestor), each walk two to three ancestors long. A store
now keeps what each lookup found, or that it found nothing, tagged with the thread's inheritance
generation; the generation changes whenever the holder of an inherited value can change (an
inheriting property's effective value added to or removed from any store, an inheritance parent or
ancestor changed). A change of the value itself needs no new lookup: the store keeps the holder's
effective value, which holds the current value. Tests: `ferro_object_tests_inheritance.rs`, the
last two. Local gate (section 8.1), three rounds: gauntlet UI thread 44.90 to 43.46 ms a frame
(-3.2 %), still wall UI thread -5.9 %.

### 9.4 The font manager keeps the glyph typefaces it found

Every text line asks for the glyph typeface of its run's typeface, and a run's properties keep the
answer only for themselves; a text block creates its run properties with each layout, so in the
gauntlet every line of every text built a `FontFamily` from its name and looked it up in the
collections again, every frame. `FontManager::try_get_glyph_typeface` now keeps what it found, by
typeface, until the thread's glyph typeface generation changes: a font collection deriving from
`FontCollectionBase` gaining a glyph typeface, or a collection added, replaced or removed. A
collection that implements `IFontCollection` directly and changes what it returns calls
`FontManager::invalidate_glyph_typefaces`. Local gate, three rounds: gauntlet UI thread 45.09 to
43.15 ms a frame (-4.3 %; the render thread, which the change does not touch, -1.8 % in the same
rounds).

### 9.5 Render transform and opacity changes do not record the drawing again

A visual's render transform and opacity are composition properties: the render thread applies them
to the visual's retained drawing. Upstream nevertheless invalidates the visual when either changes,
so its `render` runs again, a new draw list is recorded and serialized, and the old one is
disposed, for every frame of an animation. FerroUI routes these changes through
`Visual::invalidate_composition_properties` and `IRenderer::add_dirty_properties`: the compositing
renderer synchronizes the visual's composition properties without calling `render`. The default
of `add_dirty_properties` is `add_dirty`, so other renderers behave as before. No `render` of the
framework reads the visual's own transform or opacity (checked over every `render` override).
Changes of `Bounds` still record the drawing: `TextPresenter::render` tracks its position for the
caret of input methods. Tests: `visual_render_tests.rs`. Local gate, three rounds: gauntlet UI
thread -0.5 %, still wall UI thread -5.2 % (its cursor moves by a transform).

### 9.6 The hit-test tree compares readback revisions before reading readbacks

With the pointer in a window, pointer-over and tooltips hit-test the pointer after every frame, and
each hit test checks the children of every collection it passes through: the readback revision
changes with every frame, so every bucket of the collection is checked again. Checking a child read
its whole readback (a lock and a copy, and clones of its root and of the compositor's readback
indices) only to find, for nearly every child, the revision the tree already has. A child is now
checked by the revision of the readback slot it would read, from the slots' atomics, and its
readback is read only when that revision differs; the tree is unchanged for every child whose
revision it already has, as before. Local gate, three rounds, with the frame gate's scenario of the
still wall with the pointer in the window (`wall/20+pointer`): UI thread 3.59 to 1.64 ms a frame
(-54.4 %); gauntlet UI thread -4.1 %.

A first attempt skipped the whole check while no child's readback had been written since the last
one (a revision of the children kept by each server visual); the gate refused it (+17.8 % on
`wall/20+pointer`): the still wall's container holds the changing clock and cursor beside its
static tiles, so the revision of its children changes with every frame and the bookkeeping only
added cost.

### 9.7 A text block keeps a left-aligned layout whose lines fit a narrower width

A text block lays its text out again whenever its constraint changes, except in the cases upstream
and section 9 already keep. In the gauntlet each text block builds two layouts a frame: one for its
measure and one for its arrange, at another width. A layout is now also kept for a new width when
it is left-aligned, its lines all fit the new width, and the new width is not larger than the one
it was created for or it was created without a width. Wrapping and trimming are greedy: each line
ends at the furthest point that fits the larger width, and that point still fits the smaller one,
so the lines are the ones a new layout has; the height rule of the kept layouts is unchanged.
Tests: `a_layout_whose_lines_fit_the_new_width_is_kept_and_has_the_lines_of_a_new_one`, and the
widths of `a_layout_that_depends_on_the_width_is_created_again` now make the lines change.
Counters (`--features counters`): text layouts created 5,844 to 5,143 a frame (-12 %); local gate:
gauntlet UI thread -1.6 % (within noise), no metric regressed.

### 9.8 A text block keeps its run properties between layouts

Each layout of a text block made its default run properties anew: about nine property reads (the
font family, style, weight, stretch and size, the decorations, the foreground and the font
features, an inherited lookup), an allocation, and a glyph typeface the new properties resolved
again for the first line. A text block now keeps them until a property they are made of changes:
the change handler already lays the text out again for each of them (`invalidate_text_layout`:
the font properties, flow direction, letter spacing, text, decorations, font features and
foreground), and now also drops the kept properties. Test:
`a_kept_layouts_run_properties_follow_the_font_size`. Local gate, three rounds: gauntlet UI thread
40.93 to 37.24 ms a frame (-9.0 %), no metric regressed. The paragraph properties (flow direction,
wrapping, line height and spacing, letter spacing, text line bounds and the alignment of the
layout) are kept the same way, by alignment, and dropped by both invalidations of the layout
(-1.5 %, within noise, eight reads and an allocation fewer a layout).

### 9.9 Layoutables keep a copy of their size, margin and visibility

A layout pass reads a few properties of every element many times: in the gauntlet, `IsVisible`
about 93,000 times a frame, `Width`, `MaxWidth`, `MaxHeight`, `MinWidth`, `Height`, `MinHeight`
and `Margin` between 17,000 and 38,000 times each, every read a lookup in the element's value
store. `Visual::is_visible` and the getters of these `Layoutable` properties now keep a copy of
the value (`property_store::HotValue`) with the generations it was read at: the value store's,
which every change of one of its effective values advances (a value set, coerced, added or
removed, before the new value is written), and the metadata generation, which every override or
removal of property metadata advances. A read with both generations unchanged returns the copy;
any other read looks the property up and keeps the new value. Only properties that do not
inherit are kept this way: an inherited value changes with an ancestor's store. Tests:
`layout/hot_value_tests.rs` (local, style, current and animation values, a cleared local value,
margin and visibility). Local gate, three rounds: gauntlet UI thread 37.28 to 36.11 ms a frame
(-3.1 %), still wall with the pointer -6.2 %, no metric regressed.

### 9.10 Targets track the dirty area as several rectangles by default

Upstream keeps one dirty rectangle per target unless region clipping is asked for
(`UseRegionDirtyRectClipping`). One rectangle is the union of everything that changed, so two
small changes far apart repaint the whole area between them: on the still wall the clock line at
the top and the cursor outline, which steps 37 tiles a frame and so moves down the window over
time, made a rectangle that grew from 1522 x 138 to 986 x 882 pixels in 900 frames, and the
render time from 28 to 81 ms a frame. Every backend that renders (Skia, Vello, Quartz) supports
regions, so `CompositionOptions::use_region_dirty_rect_clipping` now means on when it is `None`
and only `Some(false)` keeps the single rectangle. The tracker is upstream's
`MultiDirtyRectTracker` with its defaults (at most 8 rectangles, merge eagerness 1000), and a
target still renders into its retained layer, so the pixels outside the rectangles are the last
frame's. Test: `composition_options.rs` (the default). Headless still wall, 900 frames: 81.4 to
10.8 ms a frame, flat over the run (10.6 ms at 120 frames).
### 9.11 Skia draws box shadows with a blur mask filter

Upstream gives the paint of a box shadow a blur image filter. An image filter makes Skia draw the
shadow's shape into a layer of its own and blur the layer's pixels with a full Gaussian pass, for
every shadow in every frame it is drawn: in the gauntlet, whose cards each have a shadow, that
pass (`GaussianPass::blurSegment`) was 39 % of the render thread. The Skia backend now gives the
paint a blur mask filter of the same sigma (`MaskFilter::blur(Normal, sigma, respect_ctm)`): the
same Gaussian of the shape's coverage, in the shadow's color, under the same clip that keeps it
outside (or inside) the box. No layer is made, and Skia draws a blurred rounded rectangle from a
nine-patch it caches on the CPU and with an analytic shader on the GPU, so equal shadows cost a
lookup. The Vello backend already drew most shadows in closed form, and Quartz with its own GPU
path. Test: `media/box_shadow_tests.rs` `box_shadows_of_every_kind` (outer and inset, rounded and
square, offsets, spreads, blurs from 2 to 40, two shadows on one box), whose expected image is the
image filter's: the two differ by at most 3 of 255 in a channel, in 6 of 120,000 pixels. Local gate,
three rounds: gauntlet render 88.9 to 50.9 ms a frame (-42.8 %), wall time -42.3 %.

### 9.12 A text block keeps a layout over its width hold and for a taller height

Upstream makes a new text layout whenever the constraint of a text block changes; section 9.7
keeps a left-aligned layout whose lines fit a narrower width. In the gauntlet that kept nothing:
every text block is measured twice a frame, by its grid, at an infinite height and then at the
height of its auto row, and the rule kept a layout only for a height not larger than the one it
was made for, so the two measures replaced each other's layout: 4,890 layouts a frame.

- `TextLayout::is_truncated_by_height` tells whether a layout left lines out because they did
  not fit its maximum height. A layout that left nothing out has the lines of a layout made for
  any height its lines fit, so a text block keeps it for a taller height too.
- `TextLayout::width_hold` is the range of maximum widths over which a new layout makes the same
  lines (docs/porting/text-layout-performance.md, step 1): wrapping is greedy, so the lines stay
  while every line fits (from the widest line without its trailing white space, with it for a
  line that ends the paragraph or at a required break) and while no line can take the next
  line's first word (up to a line's width with its trailing white space and that word, read from
  the advances of the shaped run). It is known for left-to-right text that wraps without
  trimming, a line limit, letter spacing, tabs or paragraph styles, whose lines are one shaped
  run each and end at break opportunities, kept 0.01 inside its exact bounds for the tolerance of
  the formatter's comparisons. `TextLayout::holds_width` answers for one width and stops at the
  first line that rules it out. A left-aligned text block keeps its layout for any width the
  layout holds.

Tests: `text_layout_width_hold_tests.rs` (every width a layout holds, in quarter-pixel steps,
gives a new layout with the same lines, over texts with hyphens, dashes, slashes, runs of spaces,
required breaks and words wider than the width), the same check with HarfBuzz and Skia over the
gauntlet's card bodies (`TextPipelineBenchmark` tests), and `text_block_tests.rs`
(`a_wrapped_layout_is_kept_at_a_wider_width_it_holds`,
`a_layout_that_left_no_line_out_is_kept_for_a_taller_height`); the reference test that arranges
a text block wider and expects a new layout centers its text, which the hold does not cover.
Gauntlet, per frame: text layouts 4,890 to 1,765, text lines formatted 5,533 to 2,263.
`TextPipelineBenchmark.text_block_measure_sweep` (a width step of 7 a measure): labels 1.97 to
0.14 ms, card bodies 7.85 to about 5.5 ms, articles unchanged within the noise. Local gate, three
rounds: gauntlet UI thread 39.0 to 33.6 ms a frame (-13.9 %), no metric regressed.
### 9.13 A visual that only moves does not record its drawing again

Upstream's `Bounds` affects render: any change of a visual's bounds, its position included,
records its drawing again. A visual draws in its own coordinates, and its position reaches the
compositor as the offset of its composition visual, so a change of position alone now
synchronizes the composition properties (section 9.5's path) and keeps the drawing; a change of
size records it again. A class whose drawing reads its own position names `Bounds` in its own
`affects_render` (`TextPresenter`, which records its offset in the root while it draws). Every
item of a scrolled list moves without changing size, so scrolling no longer records the drawings
of what it moves. Test: `visual_render_tests.rs`
(`moving_a_visual_invalidates_its_composition_properties_and_resizing_it_its_drawing`). In the
gauntlet, whose content is resized every frame, it saves the recording of about 650 visuals a
frame (8,200 to 7,550). The local gate is unchanged within its tolerance (raster Skia): the gain is in
lists that scroll at a fixed width, where every moved item is no longer recorded.

### 9.14 An unchanged drawing is not sent to the render thread again

A visual recorded again often draws exactly what it drew before: a left-aligned text block
without a background, resized while its layout was kept (section 9.12), draws the same lines at
the same places. `RenderDataDrawingContext::get_render_results_for` compares the new
recording with the render data the visual has: the same operations on the same resources, by
identity, none of them a custom draw operation (which a dropped recording disposes) or a
resource not sent. When they are the same, the new recording is dropped, its references
released, and the render data stays: the render thread neither receives nor deserializes a new
stream, computes its bounds or disposes the old one, and the UI thread creates no server object
for it. Because an invalidation can come from something the drawing does not contain (an opacity
mask, an effect), the visual still has the server draw its area again
(`CompositionDrawListVisual::invalidate_draw_list_content`, a third state of the draw list in the
batch).

The identity of a glyph run in a recording was the `Arc` the recording wraps it in, new for every
recording, so no two recordings of the same text were equal (and a glyph run drawn twice in one
recording took two slots); it is now the glyph run itself.

Tests: `compositor_tests.rs` (`an_unchanged_drawing_is_not_sent_again_and_its_area_is_drawn_again`;
`visual_brush_as_opacity_mask_is_a_server_side_scene_brush`, whose mask changes while the drawing
does not, checks the area is drawn again). A counter, `VisualsRecordedUnchanged`. Gauntlet: 3,820
of 8,177 recordings a frame are unchanged. Local gate against section 9.12, three rounds: render
thread 51.8 to 45.7 ms a frame (-11.7 %), UI thread -8.1 %, wall time -11.7 %, no metric
regressed.

### 9.15 Measure holds: an element is not measured again where its measure cannot change

Upstream measures an element again whenever its available size differs from the last one. When
the width of a window or a column changes, every element below is measured again, although most
of them return the same desired size: in the gauntlet, whose content width changes every frame,
10,765 measures a frame.

An element may now report a measure hold (`ferroui_base::layout::MeasureHold`): the range of
available sizes over which its measure returns the same desired size and leaves its descendants as
they are. `LayoutableImpl::measure_hold_override` gives it in the space of the constraint
`measure_override` received; `Layoutable::measure_core` maps it to the space of the available
size through the margin, the minimum, maximum and explicit sizes, and the clamp of the desired size
to the available size (an element whose desired size was clamped holds nothing). `Layoutable::measure`
returns at once when the measure is valid and the new available size is inside the hold. An
element whose type reports no hold holds at the constraint it got: an axis fixed by an explicit size
(or equal limits) gives `measure_override` that constraint at every available size, so a fixed-size
element holds for every available size it fits, and any other element only at its own available
size, as upstream compares them. The types that report a hold:

- `TextBlock`: the widths of its layout's width hold (section 9.12), any width for left-aligned
  text that neither wraps nor trims, and every height its lines fit when none was left out, with
  its padding; nothing for other alignments or inlines;
- `Border` and `Decorator`: their child's hold moved by the padding and the border; any size
  without a child;
- `StackPanel`: the intersection of its visible children's holds across the stack (they get its
  constraint across it and an infinite size along it), any size along it;
- `WrapPanel`, horizontal with items at the start: its lines are the same from the widest line up
  to the narrowest width at which a line would take the next item, intersected with its
  children's holds where they get its constraint;
- `Grid` without definitions: the intersection of its children's holds; with one star column
  (without limits or a shared size), auto or pixel rows (or any rows at an infinite height, where
  star rows size to their content) and no spans, at a finite width: a cell of the star column gets
  the grid's width less the fixed width of the other columns and the spacing, so its hold moves by
  that amount (less a rounding step on each side when the layout is rounded); the other cells get
  constraints the grid's width does not change. Other grids hold only their own size.

An infinite upper bound includes infinity, so a child measured at an infinite size along a stack
is inside its own hold. A hold relies on everything a measure reads either being the available
size or invalidating the measure when it changes; `UseLayoutRounding`, which upstream does not
mark as affecting the measure (the next measure at another size picks it up), now invalidates it. Tests: `layout/measure_hold.rs` (the mapping through margins, limits and
the desired size), `measure_hold_tests.rs` in the controls (a tree of borders, a stack, a
decorator and wrapped, unwrapped and centered text blocks, measured at a width and then at every
quarter-pixel width 40 around it, has the desired sizes and arranged bounds of a tree laid out at
that width from nothing; the tree has a wrap panel of chips, an `Auto,*` header grid with a fixed
avatar, a `*,Auto` row and, in one variant, a grid of two star columns). Gauntlet, per frame: measures 10,765 to 4,605, arranges 7,600 to 5,630,
drawings recorded 8,177 to 6,099. Local gate against section 9.14, three rounds: UI thread 33.6 to
29.4 ms a frame (-12.6 %), no metric regressed.

### 9.16 A shaped run finds its break opportunities once

Upstream finds the UAX #14 break opportunities of a run again for every line it wraps, from the
start of the line, and again for every layout of the same text: a third of the time of a layout
whose shaping is cached went there (docs/porting/text-layout-performance.md, section 2). A shaped
buffer now keeps the break opportunities of the text it was shaped for in a table found once and
shared with the buffers split from it, as its cluster advances are (`ShapedBuffer::line_breaks`).
A buffer that reaches the end of that text and starts at one of its break opportunities reads the
entries after its start; any other finds them again from its start, as upstream does. A line
starts after the white space of the line before it, at a break opportunity, and no rule of UAX #14
looks back across one, so the entries are the ones finding them again would give.

Test: `text_break_table_tests.rs` (texts with quotes, brackets, numbers, hyphens, dashes, URLs,
CJK, Hangul, emoji sequences and flags, no-break and zero-width spaces, soft hyphens, combining
marks, runs of spaces, required breaks and right-to-left words, at widths every 1.75 from 6 to
700, wrapping and wrapping with overflow: the lines are the ones of layouts that find the breaks
again for every line). `TextPipelineBenchmark`, a layout with shaping cached: card bodies 7.15 to
4.30 ms, articles 2.65 to 1.60 ms, labels 1.44 to 1.17 ms. Local gate, three rounds: gauntlet UI
thread 27.4 to 25.0 ms a frame (-9.1 %), no metric regressed.

### 9.17 The window's Graphite context inserts its recordings in order

Graphite evicts its glyph atlases at the end of every recording unless the context requires
recordings to be inserted in the order they were snapped (`fRequireOrderedRecordings`, off by
default): every frame rasterized and uploaded every glyph it drew again. The window's Graphite
context on Metal now sets the option, as Skia's own Metal window does; FerroUI inserts its
recordings in order already. skia-safe has no setter, so the native options are set through
`skia-bindings` (`ordered_recordings_options` in `skia_metal_gpu.rs`). With the option, a
recording that fails to insert makes the context refuse the recorder's later ones, so the
context then reports itself lost (`GraphiteGrContext::is_lost`) and is made again, as after a
lost device. docs/porting/skia-retained-text.md has what Graphite keeps across frames and what it
does not. Window (gauntlet tier 16, 60 Hz, the two builds alternately): 28.1 / 29.5 / 28.6 to
29.9 / 29.8 / 29.8 frames a second.

### 9.18 Removing a control from the queue of Loaded events takes constant time

A control attached to a tree waits in a queue for its `Loaded` event; one detached before the
dispatcher raised it is removed from the queue. Upstream keeps the queue in a set; FerroUI kept it
in a vector (for the order of the events) beside a set, and removing a control searched the
vector, so detaching a tree of n controls that had not been loaded yet took time in n squared:
detaching 10,000 tiles of the still wall (70,000 elements) took more than a second. The queue now
keeps each control's slot: removing empties it, which releases the control at once and keeps the
order of the others, and the vector drops its empty slots when they outnumber the queued controls.
Tests: `control.rs` (`loaded_queue_tests`), the leak tests of the controls (a removed control is
not held by the queue). `ElementConstructionBenchmark` (the still wall's tiles, created, attached
to a styled root and laid out): attaching and detaching 10,000 tiles 1,375 to 195 ms, with layout
1,517 to 338 ms; 1,000 tiles 26.6 to 12.9 ms. The local gate is unchanged.

### 9.19 The native renderer clips rectangles and rounded rectangles analytically

The native Metal renderer (`ferroui-quartz`) made every clip a mask: a texture the size of the
clip, the clip's path flattened into edges on the processor and a compute pass writing its
coverage, for every clip in every frame. A frame's dirty region (section 9.10) was such a mask
too, so every clip inside it was one as well: the still wall (58,696 tiles, each clipped to its
rounded bounds) made tens of thousands of masks a frame.

A rectangle clip and a rectangle clip with equal elliptical corners, under a transform that keeps
the axes, are now coverage functions of the shaders (`qm_clip_rounded`, `clip_rectangle` and
`clip_rounded` in `shaders.metal`): the parameters of every draw carry the rectangle clip in effect
(the intersection of the rectangle clips, the area of each pixel inside it) and one rounded
rectangle, and the work of a draw is cropped to their pixels. A region of one rectangle (the
dirty area of a frame that changed everywhere) is a rectangle clip. A rounded clip inside a rounded
clip, a clip under a rotation or a skew, a region of several rectangles and any other geometry
clip with a mask as before; the mask is drawn through the analytic clips in effect and takes them
in. Tests: the renderer's tests, its parity tests with Skia included. Window, frames a second:
still wall (tier 20) 0.1 to 60 (the display's rate), gauntlet (tier 16) 2.8 to 4.2.

### 9.20 The native renderer: glyph shapes, boxes, turned clips and repeated runs

Glyph shapes. A glyph run of the native renderer asked Core Text for the ink bounds and the
outline of every glyph it held, each through a copy of the font at the run's size
(`CTFontCreateCopyWithAttributes`), and built the outline of the whole run when it was created.
Text that changes every frame creates its runs every frame (the line metrics of a text layout come
from its runs): on the gauntlet that was 80% of the user interface thread. The font now keeps the
bounds and the outline of each glyph at each size and simulation (`GlyphShapes`, at most 16,384 a
font), and a run builds its outline only when it is asked for one (its geometry, its intersections
with an underline, drawing it as outlines); drawing it through native glyphs never asks.

Boxes. A rounded rectangle, a rectangle under a transform that turns it, and either inside a mask
clip were paths: curves flattened to a quarter of a pixel, edges prepared and a coverage image
looked up or rasterized at every position. Every solid box without a shadow is now a box: the
shaders test the same four samples a pixel against the box and its elliptical corners
(`box_coverage` in `shaders.metal`), in the box's own space when the transform turns it (the
samples mapped through the inverse transform). A sample within the flattening tolerance of a
corner may land on the other side of it than with the path; the box is the exact one. Aliased
rounded rectangles stay paths.

Turned clips. A rectangle or rounded rectangle clip under a transform that turns it was a mask (a
texture, a compute pass, and the end of the render pass around it). When no other analytic clip
with corners is in effect it is now the analytic clip of section 9.19 kept in its own space.

Glyph strikes and repeated runs. Every glyph run made two copies of its font (at its size and its
device size) and looked its caches up by hashing them; the copies are now kept by font, size and
scale and the caches key fonts by identity. Every glyph run with native hinting was also prepared
for reuse (a copy of each of its draws); on the gauntlet not one of a million prepared runs was
reused, as its text changes or moves every frame. A run is now prepared when it repeats: one seen
once is remembered by its hash and drawn directly. Still text is prepared one frame later.

Uploads and batches. The uploads of a command buffer are slices of one pooled arena where each
flush took a buffer of its own; paths and general draws, which share a format, share a batch, and a
draw that samples no image takes the batch's image, so text and the shapes around it make one
batch: half the command buffers of a gauntlet frame.

Tests: the renderer's tests, parity tests of rounded boxes against their paths (clipped, turned and
cut by the canvas), of boxes inside analytic clips, and of analytic clips (axis-aligned and turned)
against mask clips of the same shapes. Window, frames a second, gauntlet (tier 16), interleaved
A/B: 3.7 (section 9.19) to 4.0 (rounded boxes), 5.1 (glyph shapes), 5.7 (glyph strikes and boxes in
mask clips), 6.3 (turned boxes), 6.65 (turned clips), 8.5 (repeated runs). The still wall stays at
the display's rate. The uploads and the batches change the frame rate by less than the noise; the
gauntlet's frame is now held about evenly by the render thread and by the GPU.

### 9.21 Walks of the tree stop where nothing changes; per-element work made on use

Building a large tree from its leaves up and attaching it (the still wall: 58,696 tiles of seven
elements) did work that grows with the number of elements times their depth, or that most elements
never need. Each change keeps upstream's observable behaviour: the same values, events and order
for every element; what differs is the work done where nothing could change.

- **Measure invalidation.** Every element whose visual parent changes invalidates its own measure
  and that of its whole subtree (`LayoutHelper::invalidate_self_and_children_measure`); a tree
  built from the leaves up was walked once for every level above each element. An element whose
  subtree that walk invalidated, and which has not been measured since
  (`Layoutable::subtree_measure_invalid`), ends the walk; the flag is cleared when the element or
  one below it is measured. The flagged elements are closed downwards, so clearing stops at the
  first ancestor without it.
- **Effective enabled state.** `InputElement::update_is_effectively_enabled_from` updated the whole
  subtree of every element whose parent or enabled state changed. A child's value is derived from
  its parent's and every change is passed down as it happens: an unchanged value ends the walk.
- **Inline collections.** Every text block made an inline collection, its logical children and its
  subscription when constructed; most show their `Text`. The collection is made, and its change
  raised, on first use of `inlines()`.
- **Styling passes.** Every styling pass ended with a re-evaluation of every value of the element
  (`ValueStore::end_styling`), even when no style applied. The store remembers whether a
  re-evaluation was put off, or a frame inserted, during the pass, and re-evaluates only then
  (section 9.25 describes the flag and has its tests).
- **Classes.** Every input element removed its focus, pointer-over and disabled pseudoclasses when
  constructed, which made its collection of classes. Removing a pseudoclass from an element without
  classes makes nothing (`StyledElement::set_pseudo_class`).
- **Removing many children.** `FerroList::remove_all` searched the removed items for every item of
  the list, and every child unlinked from its inheritance parent was searched for among its
  siblings: clearing a panel was quadratic. Items that are one run of the list are removed as that
  run (the one notification the search raised for it); the inheritance children are a deque
  searched from both ends.
- **Control themes.** Every styled element looks up the control theme of its type when attached;
  most types have none, and each lookup walked the whole of the theme's styles at the application
  to find nothing. The application keeps the result of each type-key lookup by theme variant and
  forgets them whenever a dictionary or style it owns changes (`notify_hosted_resources_changed`)
  or its dictionary is replaced.
  A memory of the lookup at each element, tried as well, is not kept: it made attaching slower
  (5 to 7 % from the leaves up, 4.7 % from the root down, 5.1 % for a changed resource), since
  every element then holds and clears state that the application's table already answers.
- **Inherited properties no element sets.** A property no store holds (the flow direction of most
  trees) was looked up through every ancestor holding inherited values, and the per-store results
  are forgotten whenever an inheritance changes anywhere. Each inheriting property counts the
  stores holding an effective value of it (`FerroProperty::holders`, shared with the properties
  added to other owners); while none does, a lookup returns the default at once.

Tests: the tests of the base and controls crates, and tests of the inline collection made on use
(`selectable_text_block_tests`), of type-key lookups following the application's resources
(`application_tests`) and of inherited values held through another owner and released with their
holder (`text_block_tests`). Measured with the `trees` benchmarks (2,000 tiles, against the commit
before): attach -33 %, first layout -44 % (part of it the benchmark itself, which freed the
previous wall inside the measurement), detach -25 %, clear -38 %, attach with class styles -19 %, a
style added to the root -20 %. Still wall (tier 20), launch to first frame: 2.26 s to about 1.9 s.

### 9.22 Skia: a glyph run's first draw skips the text blob cache

A text blob is a key of Skia's text blob cache: drawing one hashes it, keeps the GPU blob made of it
and posts a purge message when it is dropped. Text that changes every frame makes runs that are
drawn once, and each paid for the cache for nothing. A run's first draw is of its glyphs alone
(`Canvas::draw_glyphs_at`), which Skia draws without the cache; the blob is made, and cached by
Skia, when the run is drawn again (`GlyphRunImpl::draw`). The pixels are the same: both draw the
same glyphs at the same positions with the same font. Tests: the Skia backend's tests. Gauntlet
(tier 16), Skia window, interleaved A/B: 27.4 to 31.2 frames a second.

The cache keeps an entry for each place a blob was drawn at: for each scale and rotation, and for each fraction of a
pixel. A text that turns, or moves by parts of a pixel, is never found in it. It leaves an entry with each frame, and
Skia compares the entries of a text one by one, when it looks for the text and again when it adds the new one. In the
scene `transforms`, where 588 texts turn in each frame, 45 % of the samples of the process were in the cache. So a
thread remembers the texts it has drawn lately and where (`DrawnTexts`, 64 KB), and on a surface of the GPU the glyphs
alone are drawn at a place that is new for the text. The memory belongs to the thread and not to the run, because
text blocks with the same text share a run: a run drawn at twelve places says nothing by itself about whether they are
the twelve of the frame before. It holds more texts than Skia's cache does, so a text that would be found there goes on
being found, at any number of places and in frames that draw a part of the window. A text that stops is in the cache
from its second frame there on, and one that scrolls by whole pixels stays in it. Large text and text with a
perspective, which Skia keeps once for all places, always goes through the cache, and so does the text of a frame that
is recorded. Tests: `a_text_that_moves_leaves_nothing_in_the_cache_of_texts`,
`a_text_at_many_places_stays_in_the_cache_of_texts`, `the_memory_of_drawn_texts_holds_those_of_the_cache`,
`only_a_text_of_masks_has_places`.

### 9.23 macOS: a render target made by a paint is drawn once

The Metal render target of a window is made by its first paint (`TopLevelImpl::CreateMetalRenderTarget`
needs the main thread, and the paint is the first that needs the target). Giving the view its target
(`-[FrnView setRenderTarget:]`) asked for the new layer to be displayed, and so did the target's
`resize:withScale:`; both requests came from inside the paint that was about to draw that layer, so
every window was painted twice when shown, the second time with the same content at the same size
in the same transaction. For a small scene that is a frame; for the still wall it is the whole
first drawing again, about 100 ms on the UI thread.

The view now knows when it is inside the paint of its top level (`updateLayer`). A target set
during a paint is given its size and no display request; the paint that set it draws it. At the end
of that paint the view asks for the display itself if the target has begun no frame on the main
thread since (`mainThreadFrames` of the render target protocol, counted by the Metal target in
`BeginDrawing`): a paint that made a target and drew nothing still gets the display it had before.
The request is the view's (`requestDisplay`: the target's layer and the view), no longer a side
effect of the target's resize. Every other request is unchanged: a change of the frame size or of
the backing properties, also inside a paint (the second display of a cooperative resize), and
`Invalidate` of the top level. The IOSurface target counts no frames, so its windows are asked to
display as before. Upstream's sources are changed by
`native/FerroUI.Native/patches/0005-one-display-for-a-render-target-set-in-a-paint.patch`. Test:
`src/FerroUI.Native/tests/first_paint.rs` counts the paints of a real window (one when shown with
Metal, where it counted two before; another for a changed size; none while nothing changes).

Measured with the window program of the frame benchmarks (the still wall, 60 Hz, six launches each,
alternately): the second animation frame 1.30 to 1.33 s after the start of the process before, 1.11
to 1.18 s after; the frame rate of the first second 28 to 30 against 37 to 39. The first animation
frame is unchanged (0.73 to 0.76 s), which is why the gate's window suite now also measures the
second (`second_frame_ms`).

The comparison found a fault of the build: `ferroui-native` carries its static libraries
(`+whole-archive`), and nothing in the command line of the Rust compiler names their content, so a
compiler cache (sccache) gave the crate compiled before a change of the native sources back after
it, and the program ran the other side's native code. The build script now writes a fingerprint of
what the library is compiled from (the script, the generated header, the headers and the sources)
as a Rust source of the crate (`interop::NATIVE_SOURCES`), which every such cache reads.

### 9.24 A render walk asks once whether a light is registered

The lights of the composition (`CompositionLight` and its targets, the WinUI lighting API) are
applied where a visual is drawn: `LitContent::begin` looked, for every visual of every walk, through
the lights registered with the compositor for those that light the visual (`light_map_of`). An
application that registers no light, which is most, paid for the look at every visual: 2.5 % of the
render thread of the gauntlet. The walk now asks the compositor once, when its context is made
(`ServerCompositor::has_registered_lights`, kept in `RenderContext::lights_registered`), and looks
for the lights of a visual only when one is registered and alive. Lights are registered while
batches are applied, never during a walk, so the answer holds for the whole walk. With a light
registered nothing changes. Tests: the lighting tests of the composition
(`composition_light_tests.rs`, `composition_winui_lighting_tests.rs`). Gauntlet (tier 16), Skia
window, render thread: the light lookups go from about 70 to 0 of about 3,070 samples.

### 9.25 A styling batch that changed nothing does not reevaluate; compiled resource rows share one deferred group

Two changes to what applying styles and loading a compiled dictionary cost.

**Styling batches.** Upstream's `ValueStore.EndStyling` reevaluates every effective value of the
store when the outermost batch ends, whatever the batch did. An element opens a batch when its
styles are applied, when its styles or its control theme are invalidated and when styles are
detached from it, and many of these batches change nothing: no style or theme matches the
element, or it holds no frame of the kind that is removed (an invalidation that recurses over a
tree). The reevaluation of such a batch visits every effective value and every entry of every
frame of the element to arrive at the values it started from.
`ValueStore` now keeps a flag (`reevaluation_pending`, `property_store/value_store.rs`), set
while a batch is open by the three things that can change an effective value during it: a frame
inserted (`insert_frame`), and a reevaluation of one property or of the store put off because the
batch is open (a frame removed, a binding of a frame that produced a value, a style whose
activator changed). `end_styling` of the outermost batch reevaluates when the flag is set, and
clears it. The values and the notifications of a batch that changed something are
upstream's; a batch that changed nothing raises nothing, as before, and now does no work.

Tests: `style_work_tests.rs` (a clean batch completes one pass with no reevaluation and leaves
the generation of the values as it was; a frame added in a nested batch, a frame removed, a
binding update and a style activation during a batch are applied at the end of the outermost
one). The counts are asserted with `perf-counters` on, by the counter checks of the local gate
(section 8.1): `StylingPassesCompleted`, `FullValueReevaluations`, `SingleValueReevaluations`,
`ReevaluatedEffectiveValues`, `ReevaluatedFrameEntries`. `scripts/perf/style-work.py` runs the
probe of the same file (`style_work_probe`) from two builds in alternation.

**Compiled resource rows.** Upstream's generated code gives every deferred resource of a
dictionary a deferred content of its own (`XamlIlRuntimeHelpers.DeferredTransformationFactoryV3`):
an object holding the builder, the resource nodes above the declaration, the root object and the
name scope, added with `ResourceDictionary.AddDeferred`. The rows of a compiled dictionary that
are built on first use (the brushes with a literal, static or dynamic colour and the
`{StaticResource}` aliases of a row table, [xaml-themes.md](../xaml-themes.md), section 2.2) did
the same, one allocation a row at load, for rows of which an application reads a fraction. A
table is now one group (`IDeferredResourceGroup`, `controls/i_deferred_content.rs`) that holds
the static rows and one capture a row in a vector, and each row's dictionary entry is the group
and the index of the row (`ResourceDictionary::add_indexed_deferred`, the item
`IndexedDeferred`), the size of an entry with deferred content. A lookup builds the row through
the group with the capture of that row, keeps the value in the entry as for any deferred
resource, and tells the group to drop the capture (`IDeferredResourceGroup::release`); a build
that fails keeps the entry and the capture, and the next lookup builds again.

What is kept of the per-row form, because the difference would be observable:

- The capture of each row is taken immediately before the row is added, as upstream's is: a
  handler of the dictionary's change notification can change the parents between two rows.
- A row whose capture owns a value (a root object or a parent that is a plain value, which
  `WeakValue` holds by value) is added as ordinary deferred content, so that value is released
  when that resource is built, not when the last row of the group is.
- A development build with hot reload, and a build with source overlays (the designer), keep
  deferred content for every row, with its reload hooks. A reload can also put a saved deferred
  entry back in place of a built value, so the dictionary does not call `release` in a
  development build with hot reload.

Tests: `theme_resources_tests.rs` (the rows are lazy, shared per dictionary and do not keep
their owners alive; each declaration is captured after reentrant notifications; a mixed group
releases an owned root per resource; a realized row releases its capture and the rows around it
keep their indices) and `resource_dictionary.rs` (the group is told of a realized row and not of
a failed build; the destruction of a source can reenter the dictionary). The workspace test run
builds `ferroui-markup-xaml` with hot reload and source overlays on, so CI runs the library
tests of the crate on its own as well. `tests/FerroUI.ResourceBenchmarks` with
`scripts/perf/resource-descriptors.py` measures the load and the allocations of the two forms
from two builds.

### 9.26 A collection of styles offers an element the styles whose selector can match its type

Upstream applies a style to an element by matching the selector of every child style against
it (`StyledElement.ApplyStyle` walks `IStyle.Children`, and `Style.TryAttach` evaluates the
selector). A control theme of a control with a large template has many nested styles, most of
which name a part of another type than the element at hand, so most of these matches fail at
the type test of the selector's last compound, once for each style and each element of the
template.

A collection of styles (`StyleChildren`, `Styles`) can now keep, for a style key, the list of
its entries that can match an element of that key (`styling/selector_candidates.rs`), and
`StyledElement::apply_style` visits the entries of the list in source order.

- **What is left out.** Only a style that is index-enabled (`Style::enable_selector_index`,
  hidden; the compiled control theme tables call it for each nested style they build), has no
  child styles, and whose selector requires a type that rules the key out. The type is read from
  the last compound of the selector, which must start with it (`Selector::type_candidate`):
  exact for a type selector, with the derived types for `:is()`. A selector with an OR, a
  `:not()`, a nesting or a custom node at the start of that compound gives none, and so does a
  style whose parent is a container query. Every other entry is in every list: styles that are
  not index-enabled, styles with children, nested collections, custom `IStyle` implementations
  (which the index does not call). The matcher evaluates the whole selector of every listed
  style, activators included; the index does not replace any part of it.
- **Where the lists live.** A collection and the index-enabled styles added to it share one
  state (`IndexState`: the number of such styles, a generation, the lists); the collection
  allocates it when the first such style is added, and each `Style` holds a weak pointer to the
  state of the collection that counts it. A collection without index-enabled styles has no state:
  `CandidateCache::select` returns the whole snapshot after one check, with no scan and no
  allocation. A collection with fewer than eight entries is traversed whole as well.
- **Invalidation.** The generation of a state advances, and its lists are dropped, when the
  collection changes, when a style it counts gets a selector, is enabled again or gets a parent,
  and when the children of such a style change. No state is shared between collections, so a
  change of one collection or of its styles does not invalidate the lists of another. A list is
  used only for the snapshot of the collection and the generation it was computed for; a
  traversal re-reads the element's style key and the generation before each step and, when
  either changed, goes on from its position through every remaining entry of its snapshot.
- **Memory.** The lists of a collection are kept by style key, up to 1024 keys; a list is a
  shared slice of entry indices (`u32`), and keys with the same candidates share one slice. A
  key beyond the bound is computed at each use and nothing is dropped for it, so a rotation of
  more keys than the bound does not empty the lists of the others.
- **A restriction.** A collection counts a style when the style is added to it while it is
  index-enabled. A style enabled for the first time afterwards is a candidate for every key
  until it is added again; a style in two collections is narrowed by the first one. Generated
  code enables a nested style before it adds it.

The values and the order in which styles apply are upstream's: an entry that is left out is one
the matcher rejects by type. Tests: `styling/selector_candidate_tests.rs` (the lists for exact,
derived and overridden style keys; selectors that give no type; edits of the collection, of a
selector, of the children and of the parent, during a traversal too; a collection without
index-enabled styles is never scanned and allocates nothing; 200 style keys in rotation are
scanned once each; keys beyond the bound; a change of another collection invalidates nothing;
a style the index cannot leave out and one it can apply in source order, with the same values
as without the index), `theme_styles_tests.rs` of `ferroui-markup-xaml` (a generated theme) and
the style reload test of `ferroui-hot-reload` (an indexed collection replaced by one loaded at
run time). `tests/FerroUI.ResourceBenchmarks/selectors.rs` with
`scripts/perf/selector-candidates.py` measures the application of a generated theme from two
builds, for selectors with a type, with a type and a pseudo-class, and without a type.

### 9.27 A text block keeps a layout that trimming and the line limit left whole

At the gauntlet's tier 16 every card is about 60 px wide. A text block is measured at the width
its parent has left, which is not rounded (59.763), and arranged at its layout-rounded width
(60.0), so every text block saw two constraints a pass. The rules that keep a layout over a new
constraint (sections 9.7, 9.12 and 9.15) refused every text of the gauntlet: the paragraphs wrap
with a character ellipsis and a line limit, the subtitles are four inlines on one line with an
ellipsis. Of 1,793 text layouts a pass, 1,048 were of a text that had not changed.

- `TextLayout::width_hold` no longer excludes trimming and a line limit. A line is trimmed in two
  cases only: it does not fit the width (the hold already excludes a layout with a collapsed or
  overflowed line), or lines after it were left out for the maximum height
  (`is_truncated_by_height`, already excluded) or for the line limit. The new
  `TextLayout::is_truncated_by_max_lines` tells the last case, with or without trimming, and
  such a layout has no hold. A layout that left nothing out is the layout of the same text
  without trimming and without a limit, and inside the hold a new layout has the same lines, so
  the same count: nothing is left out there either.
- A text block that does not wrap keeps a left-aligned layout without a collapsed line
  (`TextLayout::has_collapsed_lines`) at any width its lines fit, and reports the measure hold
  from that width upwards: without wrapping the width decides nothing but whether a line is
  trimmed, and a line that fits is not. Lines left out by the line limit do not depend on the
  width without wrapping.
- Inlines without a control among them (`EmbeddedControlRun`) follow the rules of a text: their
  layout depends on the constraint the way a text's does. The text block remembers whether its
  text runs hold a control when it builds them; while the runs are not built, and with a control,
  a layout is not kept, as before.

A measure that holds over more constraints showed a defect of the grid that upstream shares: the
definitions of a grid are made when they are first read, a read invalidates nothing, and the
arrange took a grid with definitions for one measured with them. A cell of a keyboard (a grid
without definitions around an unwrapped text) whose definitions a test helper had read was
arranged at a new size without a measure and failed on definition structures that were never
validated. The grid now arranges, and reports its hold, by the measure that ran
(`Grid::is_measured_with_definitions`; DEVIATIONS.md, "Grid").

The same change set makes three representations cheaper without changing what they do. The sets
of addresses of the compositor (the objects to serialize, the visuals of the renderer, the
resources of a recording) hash with `rustc_hash` instead of SipHash; an address needs no defence
against chosen keys. (So do the jobs and results a dispatcher keeps by their number and the
drawings a frame has changed: each job and each changed drawing paid for two such hashes.)
`RenderDataResources::intern` searches the table of a recording while it has
at most eight resources and builds its map only beyond that: a recording of a control has a brush,
a pen and a glyph run, and paid for a map. `Visual::synchronize_composition_properties` reads the
styled values it follows (opacity, clip to bounds, and whether a clip, an opacity mask, a cache
mode, an effect and a render transform are set) from a snapshot kept while the value store of the
visual is unchanged (`HotValue`, section 9.9); an object that is set is read as before, since it
can change without the store changing.

Tests: `text_layout_width_hold_tests.rs`
(`a_trimmed_limited_layout_makes_the_same_lines_at_every_width_it_holds`: over the texts of
section 9.12 and line limits of 1 to 40, a layout with a hold left nothing out and has no
collapsed line, has the lines of the plain text, and a new layout at every width it holds, in
half-pixel steps, has the same lines, none collapsed, none left out;
`layouts_the_hold_does_not_describe_have_none`), and `text_block_tests.rs`
(`a_trimmed_limited_layout_that_left_nothing_out_is_kept_at_a_width_it_holds`,
`a_layout_that_left_text_out_for_the_line_limit_is_created_again`,
`an_unwrapped_layout_that_was_not_trimmed_is_kept_at_any_width_it_fits`,
`inlines_without_a_control_are_kept_the_way_a_text_is`: the kept layout has the lines and the
desired size of a new text block at the new constraint).

Gauntlet (tier 16), Skia window, per render pass: text layouts created 1,793 to 779 (the rest are
texts that changed), layouts dropped for a new measure constraint 541 to 18 and for a new arrange
constraint 506 to 15, measures executed 4,671 to 3,506. UI thread, from samples: about 23 to about
17 ms a frame. The frame rate does not change (31.5 to 32.3 frames a second before and after):
the render thread is busy for the whole frame and sets it.

### 9.28 The UI thread of a frame: values read in place, events nobody hears, a drawing kept by its render data

After section 9.27 the render thread and the UI thread of the gauntlet cost about the same, and
with the render thread no longer the only limit the UI thread's share of a frame decides the frame
rate as well. Its samples show no single cost; they show the same small work done for every one of
about 13,500 visuals a frame. This section removes that work where it has no effect. None of the
changes alters a value, an event, a drawing or an order.

Values read where they are kept:

- The generation of inherited values and the generation of property metadata are one for the
  process (an atomic) and no longer one a thread. Every read of an inherited value and every
  `HotValue` compares them, and the address of a thread-local value costs more than the load of a
  static. A change on one thread makes the stores of every thread look their values up once more;
  no store misses a change.
- `HotValue` (section 9.9) is public and hidden from the documentation, with `get_for(object,
  read)`, so that the controls crate keeps values the way the base crate does. A layoutable keeps
  its two alignments with its sizes and margin. A border keeps its thickness, corner radius and
  background sizing, a decorator its padding, and a row or column definition its user size,
  minimum and maximum: a grid reads the three of every definition in every pass of its layout.
  Each kept value is read again whenever the value store of its object changes.
- Layout asks for the layout scale of every element it rounds. `IPresentationSource` has
  `layout_root_scaling()` (default: the scaling of its layout root), and
  `Visual::layout_scaling_of_presentation_source` reads it in place, where
  `LayoutHelper::get_layout_scale` handed out the layout root as a counted reference for every
  element.
- An assignment of an animated property returns at once when the object has no animation
  controller, and the transitions of composition facades are asked only of a visual that has
  facades.

Work that has no receiver:

- A routed event counts its instance handlers (`RoutedEvent::has_instance_handlers`): adding a
  handler, removing it and dropping an interactive that holds handlers keep the count. Building a
  route for an event that has neither a class handler nor an instance handler returns the empty
  route without walking the ancestors. A stack panel raises its snap-points events, which bubble,
  in every arrange as upstream does; in the gauntlet that walked the ancestors of every stack
  panel a frame for nobody. Handlers added later are found: the count is read when a route is
  built.
- `Visual::synchronize_composition_child_visuals` answers a visual with no visual child, no child
  composition visual and no facades without building the lists it compares.
- The compositor asks for a commit only when none is pending (`ensure_commit_requested`), where
  every change of every object handed the pending batch out and dropped it.

A drawing kept by its render data:

- A recorder keeps the stream of a recording it discards (nothing drawn, or the drawing the
  visual already has, section 9.14) and records the next visual into the same storage
  (`RenderDataStream::recycle`). Storage beyond 512 bytes is not kept, so that a recording does
  not hold much more than it needs.
- A visual whose drawing changed gives the new recording to the render data it already has
  (`CompositionRenderData::replace_recording`, through
  `RenderDataDrawingContext::get_render_results_for`, which returns a `RecordedDrawing`: the same
  drawing, updated in place, or a new render data). Upstream, and FerroUI until here, creates a
  render data for every changed drawing and disposes the old one: a server object created and
  one disposed, an allocation and a registration for each of the visuals a frame draws. The
  server-side render data already resets itself and reads a new stream whenever it is
  serialized, which is how it received its first recording; the visual tells its server-side
  visual that its content changed (the change code of an unchanged drawing list), so bounds and
  the kept fragment follow as for a new render data. The resources of the old recording are
  released as `dispose` releases them: by the render data when the recording was not sent yet,
  by the server-side render data when it reads the next one. A render data that something else
  than its visual and the renderer holds is not written to: the recording gets its own, as
  before. A visual that stops drawing has no render data, as before.

The Skia backend sets the transform of its canvas when something is drawn with it:

- `DrawingContextImpl` keeps the transform it is given and applies it to the canvas before the
  first operation that depends on it (a draw, a clip, a layer, a save, a lease of the canvas).
  The render walk sets a transform for every visual and sets it back after it, and a visual
  outside the dirty area or without a drawing recorded two matrix operations for nothing. What is
  recorded is what is drawn with, in the same order; Skia's API is used as before, only less
  often. When the canvas can be leased (`ISkiaSharpApiLeaseFeature`) the canvas follows at once.

Tests: `interactive_tests.rs`
(`the_count_of_instance_handlers_follows_added_removed_and_dropped_handlers`,
`a_class_handler_is_reached_when_no_instance_handler_is_attached`), `render_data_tests.rs`
(`a_changed_recording_goes_to_the_render_data_the_visual_has`: the server-side render data keeps
its id, is not disposed, has the bounds and replays the operations of the new recording, also
after two recordings before one batch; `an_equal_recording_leaves_the_render_data_as_it_is`;
`a_shared_render_data_and_an_empty_drawing_are_not_recorded_in_place`;
`the_custom_operations_of_a_replaced_recording_are_released`), `hot_value_tests.rs`
(`the_kept_alignments_follow_their_changes`), `kept_value_tests.rs` of the controls
(`the_kept_values_of_a_border_follow_local_style_and_cleared_values`,
`the_kept_sizes_of_a_definition_follow_its_properties`) and
`drawing_context_transform_tests.rs` of the Skia backend
(`drawing_uses_the_last_transform_set`, `a_transform_that_nothing_is_drawn_with_is_not_recorded`,
`the_canvas_follows_the_transform_at_once_when_the_api_can_be_leased`). Counters: `routed event
routes skipped (nothing listens)`, `visuals recorded into their render data`, and the transforms
applied to the canvas beside the transforms set.

Gauntlet (tier 16, GPU Skia, 60 Hz, this machine, sampled, per frame), before and with the
section:

| Per frame | Before | With |
|---|---|---|
| UI thread | 18.4 ms | 16.7 ms |
| Layout pass | 9.28 ms | 8.59 ms |
| `Compositor::commit` | 7.55 ms | 6.53 ms |
| `ValueStore::get_value` | 1.36 ms | 0.74 ms |
| Routed events | 0.37 ms | 0.14 ms |
| Render thread | 35.3 ms | 33.4 ms |
| Frames per second | 31.8 to 34.2 | 33.6 to 34.3 |

The frame rate hardly moves because the render thread sets it while it draws directly; the UI
thread's share is what a pipelined frame gets back.

### 9.29 A plain text is laid out once for the texts that are the same

After section 9.28 text is a third of the UI thread of a gauntlet frame (about 5.6 of 16.7 ms).
A frame makes 796 layouts, 744 of them because the text of a block changed, and each is made
from nothing: the characters are split into runs, shaped, broken into lines and given their
metrics, and the layout the block had is released. Most of that is work that was done before.
The texts are short (95 % have six bytes or fewer) and they repeat: only 4 % of the layouts a
frame makes are of a text that was never laid out with the same font, size, brush, wrapping and
constraint. The repeats are spread over time, so a layout has to be kept for a while to be
found again:

| Layouts kept while nothing shows them | Layouts found instead of made |
|---|---|
| 1,024 | 31 % |
| 2,048 | 38 % |
| 4,096 | 42 % |
| 8,192 | 47 % |
| 16,384 | 53 % |

Upstream makes a layout for every text block and every change. egui keeps its laid-out texts
(galleys) by their content for the frames that use them, and the comparison keeps its measured texts
the same way. FerroUI keeps the layout itself, the object the formatter makes, so nothing about
shaping, line breaking or drawing is done another way: a layout that is found is the layout
that would have been made.

What is kept and where:

- The font manager of a thread keeps the layouts (`TextLayoutCache`, a field of `FontManager`,
  `media/text_formatting/text_layout_cache.rs`). `TextLayout::shared_plain` asks it for the
  layout of a plain text and makes the layout with `TextLayout::from_text_source` when there is
  none. The default `TextBlock::create_text_layout` calls it for a text without inlines.
- A layout is found by everything it is made of: the text, the run properties (typeface,
  requested family, size, font scale, baseline alignment, culture), the paragraph properties
  (flow direction, alignment, wrapping, line height, line spacing, indents, letter spacing,
  line bounds and metrics mode), the trimming, and the exact maximum width, maximum height and
  line limit. The foreground and background brush are compared as objects, never by their
  colour: a layout draws with the brush object it was made with, and a brush of the same colour
  that is another object can change later. Shared brushes (a theme's, `Brushes::black()`) are
  what makes layouts of different blocks the same.
- A layout that can change after it was made is not kept and belongs to its block as before: a
  text with text decorations or font features (collections that are observed), a paragraph
  with tab stops, a text longer than 256 bytes, and every text with inlines. A text block that
  makes its own layout (`SelectableTextBlock`, `AccessText`, an override of
  `create_text_layout`) does not ask the cache.
- A kept layout is shared (`TextLayout::is_shared`): `TextLayout::dispose` leaves it as it is,
  because another block may show it, and the cache releases its lines when it lets the layout
  go. A layout something holds is never let go. Of the layouts nothing holds the cache keeps
  the 4,096 used last, as far as their text is within 64 KiB (what a layout keeps grows with
  its text, so long texts go sooner); it looks for the ones to release once in 1,024 new
  layouts or 16 KiB of new text, so keeping them costs a constant amount for a layout made. A
  shared layout does not keep the run cache of the block that made it.
- A cache that is full keeps a text from the second time it is asked for. Full means that the
  last look for layouts to release found 4,096 that nothing holds, or 64 KiB of their text:
  from then on a layout that is added takes the place of another. The layout of a text that is
  asked for once (a clock, a counter, a value that never comes back) is then made for its block
  alone, as a layout that cannot be shared is, and the block releases it. Without that every
  such text pushed out a layout that could have been found again, and was itself released by
  the cache long after its memory was last used: the benchmark with texts that are new every
  time cost 14.0 % more than without a cache, and costs 3.8 % less with this rule (alternating
  runs against the commit before section 9.27; the texts that repeat went from 10.8 % to
  13.6 % less). The cache remembers the
  4,096 texts it was asked for last and did not keep, as many as it keeps layouts nothing holds,
  by sixteen bits of the hash of the request, four to a slot of 1,024 (8 KiB, made when the
  cache is first full); a text that looks like one of them is kept at its first request, which
  is what happens to every text while there is room. A text that comes back after more others
  than that (a price that swings around its base) is not kept: its layout would be let go
  before the text came back once more. A table of 65,536 texts
  that forgets none by age kept the prices of the gauntlet from their second swing on: 177
  layouts a frame, each only to be let go, for no more hits. A program with fewer texts than the cache keeps never sees any of this.
- Every change of the fonts of a thread (a font collection added or removed, glyph typefaces
  invalidated: the generation the glyph typeface lookups already follow) lets all kept layouts
  go, so no layout shaped with a font that is gone is found. A layout that is still shown stays
  whole for the block that shows it and is made again when that block asks for a layout.

A new text keeps what is not made of it: `TextBlock` no longer drops its run properties and
paragraph properties when its `Text` changes (they are made of the font, the brushes and the
paragraph values), only its layout and runs.

What a program can see: two text blocks that show the same text the same way return the same
object from `TextBlock::text_layout`, and `TextLayout::dispose` does nothing to a shared layout.
Measured sizes, lines, hit tests and drawing are the ones of a layout made for the block.

Tests: `text_layout_cache_tests.rs` (`the_same_text_with_the_same_properties_is_one_layout`,
`what_a_layout_is_made_of_tells_layouts_apart`: each part of the key on its own,
`a_layout_is_shared_for_the_same_brush_object_only`,
`a_layout_made_of_what_can_change_is_not_shared`,
`disposing_a_shared_layout_leaves_it_to_its_other_holders`,
`the_layouts_nothing_holds_are_let_go_from_the_oldest`,
`a_full_cache_keeps_a_text_from_its_second_request`,
`a_text_that_comes_back_after_more_others_than_the_cache_keeps_is_not_kept`,
`long_texts_nothing_holds_are_let_go_by_their_length`,
`a_change_of_the_fonts_lets_every_layout_go`) and `text_block_tests.rs`
(`text_blocks_that_show_the_same_text_the_same_way_share_a_layout`,
`a_text_that_comes_back_has_the_layout_it_had`,
`a_shared_layout_outlives_a_block_that_lets_it_go`,
`a_layout_made_of_more_than_a_plain_text_is_not_shared`). The gate measures it with
`text::TextBlockChangingTextBenchmark` (`change_and_measure`: a text block whose text changes
and is measured, with texts that repeat and with texts that are new every time; the second is
the cost the cache adds to a layout it cannot find).

Counters (`--features counters`): `text layout cache hits`, `text layout cache misses`,
`text layout cache evictions` and `text layout cache: first requests of a text, not kept`,
beside `text layouts created`.

Gauntlet (tier 16), Skia window, per render pass: text layouts created 796 to 450 (346 found,
446 made and kept, 418 let go: the cache is full and turns over, as the table of this section
says it would at 4,096), text runs shaped 768 to 427, text lines formatted 856 to 507. With
the rule for a full cache the same frames find as many layouts (346), keep 242 of the ones
they make and let 244 go; 186 are first requests, whose layout stays with its block.

| Gauntlet, tier 16, direct drawing | Frames a second | UI thread, ms a frame | Render thread, ms a frame |
|---|---|---|---|
| Section 9.28 | 33.9 | 16.7 | 33.4 |
| With the kept layouts | 36.6 | 14.5 | 27.3 |

The thread times are from samples (about a tenth above the real ones). The render thread gains
more than the UI thread: text blocks that show the same text hold one layout, so they draw the
same glyph runs, and the renderer finds what it keeps for a glyph run more often (a reading of
the numbers, not measured apart).

What the layouts that are not found are (every lookup of 20 seconds of the gauntlet written out,
the second half counted: 139,577 lookups, 54,874 different keys):

| Text | Lookups | Different keys | Found with 4,096 kept | Found with every layout kept |
|---|---|---|---|---|
| A price (`611.26`) | 67,901 | 45,538 | 5.0% | 32.9% |
| A change (`+0.94%`) | 49,008 | 2,712 | 94.5% | 94.5% |
| A share (`96%`) | 13,552 | 100 | 99.3% | 99.3% |
| The rest (titles, wrapped paragraphs) | 8,599 | 6,007 | 29.4% | 30.1% |
| All | 139,577 | 54,874 | 41.3% | 60.7% |

Four in five of the layouts that are not found are prices, numbers that were not shown before:
no number of kept layouts finds them (16,384 kept layouts find 51% of all lookups, every layout
kept 61%), so the number stays at 4,096. The wrapped paragraphs are not found because their
width changes with every frame of an animation; they are shaped once all the same, by the text
run cache of their text block (upstream), and only wrapped again. What is left of the cost of a
changing text is the cost of making a layout of a short text, of which shaping is a seventh and
allocation a quarter.

### 9.30 The pushed states of a drawing context and the readback pass

Two costs of a frame that are not work on the scene but the way two small pieces of state are
kept. Both were found by sampling the gauntlet with the Graphite stage moved off the render
thread, where the render thread itself is what limits the rate.

**The pushed states of a drawing context.** A `DrawingContext` remembers what was pushed (a
transform, a clip, an opacity) to pop it in reverse order. Upstream rents that stack from a
pool, and FerroUI took it from a pool of the thread: a lookup of the thread's storage, a
borrow, and a block on the heap of a few bytes for every context that pushes, which is every
visual that draws. The states are now stored in the context itself
(`StateStack = SmallVec<[PushedStateType; 16]>`, `media/drawing_context.rs`); a context with
more than sixteen nested states moves them to the heap as a vector does. Nothing about the
order of pushes and pops changes, and `states` is `None` before the first push and after the
disposal as before.

**The readback pass.** The UI thread reads four values of a server visual back (its matrix to
the root, its target, whether it is visible, and its subtree bounds). Upstream collects the
visuals whose values changed in a queue and visits each one more time after the targets were
rendered (`ServerCompositionVisual.UpdateReadback`). In the gauntlet that is several thousand
visuals a frame, and each visit touches three places that are not in the cache any more: the
visual, the readback it shares with the UI thread, and the lock of that. FerroUI keeps the
pass and its place in the frame, and changes what it has to touch:

- The update walk takes the copy of the four values at the moment it has finalized the bounds
  of a visual (`readback.rs`, `snapshot_for_readback_update`), when the visual is being worked on anyway.
  The queue of the pass holds the copy beside the readback it is written to
  (`ReadbackQueueEntry`, `server/server_compositor.rs`), so the pass writes without visiting
  the visual.
- A change that is announced after the copy was taken (an adorner, a value set by a later
  pass) turns the entry of the visual back into a visit, so the pass writes what upstream's
  pass would have read.
- A visual is in the queue once for a pass by the number of the pass, where upstream sets a
  flag in the visual and the pass clears it in every visual again.
- The two slots of a readback are atomics. The protocol of the slots is upstream's (one
  writer, one reader, the reader never reads the slot that is written), and the lock of the
  readback indices, held for the whole write and taken by the reader to move to a newer
  revision, still orders the write of a revision before every read of it. What went away is a
  lock for each slot that this protocol never contended.

The copy relies on two things the code states where it takes it: the own transform of a visual
is written only through `set_own_transform` and before the update walk, and the values the
copy holds are final once the walk has finalized the bounds of the visual.

What it measures (M3 Pro, gauntlet at tier 16, cycle-aligned means of alternating runs):

| | Before | After |
|---|---|---|
| Readback pass, render thread, Graphite stage on its own threads | about 1.5 ms a frame (7.4 % of the thread) | about 0.75 ms a frame (3.9 %) |
| Frame rate, Graphite stage on the render thread | 34.9 fps | 35.4 fps (inside the noise of the runs) |

With the Graphite stage on the render thread the frame is bound by Skia's own work and neither
change moves the rate. They are kept for the configuration in which the render thread's own
passes are the limit, and because neither adds a code path: the stack is the same stack in
another place and the pass is the same pass with fewer places to touch.

What a program can see: nothing. The values the UI thread reads back and the revision they
belong to are the same, and so is the order in which states pop.

Tests: `drawing_context_tests.rs`
(`more_states_than_the_context_stores_in_itself_pop_in_reverse_order`) and
`server_composition_visual/readback_tests.rs` (`nothing_is_read_before_the_first_write`,
`every_value_survives_a_slot`, `a_reader_keeps_its_revision_while_newer_ones_are_written`,
`two_writes_of_one_revision_leave_the_last`, `the_pass_writes_what_the_update_walk_left`,
`a_change_announced_after_the_copy_is_read_by_the_pass`,
`a_visual_is_in_the_queue_once_per_pass`, `the_visuals_of_a_pass_share_its_revision`).

### 9.31 A render data that is read again, the observers of a resource, the paint of a solid fill

Three costs on the render thread that are storage handed back and fetched again for every
visual whose drawing changed, every frame. They were found by sampling the gauntlet with the
Graphite stage on its own threads: the largest single entry of the render thread's self time
was the allocator's `free`, and the copy and the reset of `SkPaint` followed it.

**A render data that is read again.** Since section 9.28 a visual whose drawing changed keeps
its render data, and the server-side object reads the new recording when the batch arrives
(`ServerCompositionRenderData::deserialize_changes_core`). Upstream's shape of that read is a
reset followed by a new stream, whose resources are walked afterwards to observe them: the
buffer of the operations, the table of the resources and the list of the resources the data
observes are freed and allocated again. Now the object lets go of what it drew and keeps where it was stored
(`release_content`: the subscriptions are removed, the custom draw operations disposed, the
stream emptied by `RenderDataStream::recycle`, which already bounds what a recycled stream may
keep), reads the new recording into that storage, and subscribes to each server-side resource
at the moment the stream resolves it. `reset`, which a disposal uses, releases the storage as
before.

**The observers of a resource.** A render resource tells its observers when it was
invalidated. Upstream walks its dictionary in place; here the list is behind a `RefCell` and
an observer may change it while it is told, so it is copied first. The copy was a vector on the heap for every invalidated resource in every frame; a resource has
one or two observers, so the copy is now a `SmallVec` of four on the stack
(`ServerRenderResourceCore::queued_invalidate`). Who is told is the same: every observer
that is in the list when the invalidation starts, once.

**The paint of a solid fill.** The Skia drawing context keeps one paint for fills and resets
it after each (`PaintWrapper::dispose`), which is a destruction and a construction of a
`SkPaint`. A solid colour fill sets two things on the paint, the anti-aliasing and the colour,
and every fill sets both before anything else. So the paint of a solid fill goes back
unreset and the next fill starts from it; a fill with a shader, a stroke, a blend mode or
anything else is reset as before (since section 9.116 such a fill has a paint of its own). No Skia behaviour is replaced and no Skia call is made that
was not made before; one call is left out where its result is already there.

What it measures (M3 Pro, gauntlet at tier 16, Graphite stage on its own threads, the same
binary without and with the three changes, 51 s each, cycle-aligned means):

| | Before | After |
|---|---|---|
| Frame rate | 52.6 to 52.9 fps | 54.5 fps |
| Render thread, per frame | | 0.6 to 0.8 ms less |

With the Graphite stage on the render thread the frame is bound by Skia's own work and the
rate does not move.

What a program can see: nothing. A render data draws its last recording and follows the
resources of that recording only, the observers of a resource are told as before, and every
fill has the pixels it had.

Tests: `render_resource_tests.rs`
(`a_replaced_recording_observes_the_resources_of_the_new_drawing`),
`render_data_tests.rs` (`the_custom_operations_of_a_replaced_recording_are_released`, which
now runs through the kept storage), `server/server_render_resource.rs`
(`every_observer_is_told_once_however_many_there_are`,
`an_observer_added_twice_is_told_once_and_stays_until_it_is_removed_twice`,
`an_observer_may_remove_itself_and_others_while_it_is_told`,
`an_observer_added_while_the_others_are_told_is_told_the_next_time`,
`a_dropped_observer_is_pruned_and_a_disposed_resource_tells_nobody`) and the Skia render
tests (`a_fill_draws_the_same_after_any_other_fill`, six kinds of fill in all thirty-six
orders compared pixel by pixel with the fill drawn first in a context, and
`consecutive_solid_fills_each_have_their_colour_opacity_and_edge_mode`).

### 9.32 A visual that leaves its tree for a moment or for a pool keeps its composition visual

A virtualizing panel that recycles a row takes the row out of the visual tree
(`VirtualizingStackPanel::recycle_element`, as upstream: the container is cleared, pooled, hidden
and removed) and puts it back when the next item needs a container, in the same layout pass
or in a later one. Leaving the tree ran `Visual::detach_from_compositor` for the row and for every element
under it, which lets go of the composition visual, and entering it again created a new one. A
gauntlet frame recycles rows all the time, so every frame made and released composition
visuals and their server-side objects by the hundred: allocations on the UI thread, a
serialized object each, and on the render thread the same again plus the removal of the old
ones. The new objects are wherever the allocator had room, so the walks of the UI thread and
of the render thread lost their locality as the run went on: the recording of a frame took
5.4 ms at the start of a run and 7.8 ms forty seconds later.

**What is kept for a pass.** A visual that leaves its tree asks its renderer to keep its composition
visual until the renderer's next update pass (`IRenderer::keep_departed_composition_visual`).
The renderer holds the composition visual beside a weak reference to the visual, so it keeps
no visual alive, and it queues an update pass. A visual that is in a tree again before that
pass, with the same compositor, rejoins with the composition visual it had
(`Visual::attach_to_compositor_core`): the object, its server-side object, its render data
and its place under its parent are the ones from before, and the synchronisation that follows
any attachment writes whatever changed meanwhile. A visual that is not back by then is
released in that pass exactly as it was released at once before
(`CompositingRenderer::release_departed`, which also runs when the renderer stops or is
disposed), and so is the composition visual of a visual that was dropped. The update pass
always comes before the commit that would send the batch, so the render thread never sees a
composition visual that waits.

**What is kept for a pool.** One pass is not enough for a list whose rows are of more than
one kind. A recycled row waits in the pool of its recycle key until an item of its kind needs
a container, and that is often a later frame: with only the rule above, a gauntlet frame
still created 35 composition visuals and kept 2.4. So the element that pools says so.
`Visual::leave_tree_keeping_composition_visuals(leave)` runs `leave`, which takes the visual
out of its tree, and hands back what the visual and everything under it would have given to
the renderer for one pass, as a `KeptCompositionVisuals`
(`IRenderer::keep_composition_visuals_departing_in`; a renderer without composition runs
`leave` and keeps nothing). Whoever holds that value decides how long the composition
visuals wait, and releases them by dropping it: what is back in a tree by then is left
alone, and everything else is released exactly as the update pass releases what it kept.
`VirtualizingStackPanel` holds one beside each element of its recycle pool
(`remove_pooled_child`), lets go of it right after the element is a child again
(`get_recycled_element`), and lets go of all of them when the panel itself leaves the visual
tree. What waits is bounded by the pool, which already keeps the far larger elements
themselves: a composition visual and its server-side object for each visual of a pooled
element, with the render data it last had. The same conditions as for one pass decide what
may be kept, the calls nest (a removal inside another collects for itself), and a removal
that unwinds leaves what it collected to the next update pass.

**When it is not kept.** Only a composition visual that nothing but the synchronisation of
the visual tree wrote to is kept, because only then is the kept one the same as a new one
would be after its first synchronisation. It is released at once, as before, when

- it was handed out: `Visual::composition_visual` and the public `attach_to_compositor`
  mark it (`ElementCompositionPreview`, animations, lights, effects and an application ask
  that way); the synchronisation itself reads it with `own_composition_visual`, which marks
  nothing;
- the visual has a child composition visual or composition extras (facades, transitions,
  lights, a theme shadow, a layer, unloading visuals, show or hide requests);
- the composition visual draws acrylic, or has an extension that does not say that it follows
  its control out of the tree
  (`ICompositionDrawListVisualExtension::follows_control_out_of_tree`, `false` unless
  overridden). The border's does: `Border` writes its corner radius to it whether or not the
  border is in a tree;
- the renderer is stopped, disposed or in its update pass (no pass will follow in which to
  release it), or the renderer has none of this (the default of the two new `IRenderer`
  methods is to refuse).

A visual that returns under another renderer rejoins only when the composition visual is not
in the tree of another target (`IRenderer::rejoins_departed_composition_visual`); under
another compositor it never does. A visual that returns under another parent in the same pass
keeps its composition visual and leaves the children of the old composition parent at once,
since a composition visual has one parent.

**While it waits.** A visual out of the tree has no composition visual: `composition_visual`
answers `None` as before, the renderer's dirty lists ignore the visual, and hit testing does
not find it. The last point needs care, because the composition visual is still a child of
its parent until the update pass: a waiting draw list visual reports no draw list to the hit
test and its children are not visited (`DrawListData::departed`,
`CompositionTarget::hit_test_children`, `hit_test_first_core`). What waits for a pool goes
through update passes: in the first of them its topmost composition visual leaves the
children of its composition parent, as that of any removed visual does, and from then on the
kept visuals are a subtree of their own that is in no tree, which the render thread neither
walks nor draws. Where the visual was shown is redrawn in that pass, as for any visual that
leaves.

**An empty record for every visual that left a tree.** `detach_from_compositor` first releases
the theme shadow visual, and that release went through the accessor that creates the
composition extras of a visual when it has none. So every visual that left a tree once had
extras from then on, empty ones, and missed every short path that asks whether a visual has
extras: the child synchronisation of section 9.28 and the transitions check among them. The
release, the end of a show or hide request, the removal of an unloading visual and the change
of the transitions now leave a visual without extras as it is
(`Visual::change_composition_extras`).

**The bounds of a server-side visual that changes its parent.** A server-side visual
remembers the bounds of its subtree in the space of its parent, and hands them to the parent
as an extra dirty rectangle when the parent changes
(`ServerCompositionVisual.OnParentChanging`), so that the place it leaves is redrawn. It
went on remembering them, and the next update under the new parent added the same bounds to
the dirty region again, now read in the space of the new parent: a rectangle that belongs to
no place the visual is or was. Upstream does the same; there it is a redraw of a few pixels
too many after a rare reparenting, here every row that comes back from a pool is reparented.
The bounds are now forgotten when they are handed to the old parent
(`on_parent_changing_core`), and the next update computes them for the place the visual is
in.

What it measures (M3 Pro, gauntlet at tier 16, Graphite stage on its own threads, the build of
section 9.31 against the same with this section, cycle-aligned means):

| Measure | Section 9.31 | With this section |
|---|---|---|
| Frames per second, two runs each | 53.7, 54.0 | 58.5, 59.4 |
| UI thread pass, ms | 17.3 to 17.5 | 15.9 to 16.6 |
| Render tick, ms | 17.0 to 18.0 | 14.4 to 15.1 |
| Picture recording, ms, at the start and at the end of a run | 5.4 and 7.9, 5.6 and 8.1 | 4.9 to 5.5 throughout |
| Composition visuals created per pass, after the first 300 passes | 35.3 | 0.0 |
| Composition visuals kept per pass | 0 | 37.8 to 47.0 |

The recording time that grew over a run no longer grows: the server visuals
that the rows left behind and made again are the same ones now, and the dirty rectangle of a
row that comes back is the rectangle of the place it is in. The display runs at 60 frames per
second, so 60 is the most this measure can show.

What a program can see: a composition visual that the program asked for is never kept, so
whatever a program holds or changed is released when its visual leaves the tree, as before.
The identity of a composition visual that nobody asked for now survives a removal and an
addition within one update pass, which a program can only observe by walking the composition
tree down from a composition visual it did ask for; what it changes on a visual reached that
way stays changed on the kept one, where a new one would have started over. The diagnostic
tools ask for the composition visuals they show, which only means that what they inspect is
not kept. A row that comes out of a recycle pool has the composition visuals it went in
with, under the same rule; a pooled element whose composition visual a program asked for is
not kept, so nothing changes for it.

Tests: `compositor_tests.rs`
(`visual_back_before_the_update_pass_keeps_its_composition_visuals`,
`visual_back_in_the_tree_is_synchronized_with_what_changed_meanwhile`,
`visual_not_back_by_the_update_pass_releases_its_composition_visuals`,
`composition_visuals_kept_for_a_dropped_visual_are_released`,
`composition_visual_handed_out_is_released_when_its_visual_leaves`,
`composition_visual_is_not_kept_with_a_child_visual_or_while_rendering_is_stopped`,
`visual_out_of_the_tree_is_not_hit_through_what_is_kept_for_it`,
`visual_moved_to_another_parent_in_one_pass_keeps_its_composition_visuals`,
`child_removed_while_its_parent_is_out_of_the_tree_releases_its_composition_visual`,
`composition_visual_kept_for_one_compositor_is_not_used_with_another`,
`visual_that_leaves_its_tree_gains_no_composition_extras`; for a pool
`visual_taken_out_for_a_pool_keeps_its_composition_visuals_across_update_passes`,
`composition_visuals_kept_for_a_pool_are_released_by_what_holds_them`,
`composition_visuals_kept_for_a_pool_outlive_no_visual`,
`child_that_left_a_pooled_visual_releases_its_composition_visual_with_the_pool`,
`visuals_taken_out_inside_one_another_are_kept_by_the_innermost`,
`nothing_is_kept_for_a_pool_outside_of_a_tree_or_while_rendering_is_stopped`,
`composition_visuals_kept_for_a_pool_are_not_used_by_a_disposed_renderer`; for the bounds
`visual_moved_to_another_parent_and_place_redraws_where_it_was_and_where_it_is`) and the
counter checks `composition_work_of_a_row_taken_out_of_the_tree_and_put_back`
(`compositor_tests.rs`) and `composition_work_of_rows_that_wait_in_the_recycle_pool`
(`virtualizing_stack_panel_tests.rs`), which the performance gate runs with the counters
`composition visuals created` and `composition visuals kept` (`scripts/perf/gate.py`,
`COUNTER_CHECKS`).

### 9.33 The UI thread starts on its next frame when its batch is taken, and a late frame layer draws while the frame before it is presented

After sections 9.26 to 9.32 a gauntlet frame at tier 16 cost the UI thread about 15 ms and
the render thread about 38 ms, and the two ran one after the other more than they had to: the
UI thread held its next commit back until the render thread had deserialized the batch
before, and the render thread spent most of its tick inside Graphite, which sorts the draws
of a frame, prepares their text and builds its passes on the thread that draws and snaps.
Neither is work that can be made much smaller without repeating what Skia does. What can
change is when it runs and on which thread. This section has three parts: when a commit may
follow the one before it, what happens to a batch that just misses its tick, and a frame
layer of the Skia backend that draws on threads of its own.

**A batch is accepted when the render thread takes it.** `CompositionBatch` has a third
completion, `accepted`, before `processed` and `rendered`: the render thread raises it when it
takes the batch from the queue (`ServerCompositor::apply_pending_batches`), before it reads
the first change. From then on the batch belongs to the frame that thread is starting, and a
batch committed now is applied by the frame after it. `MediaContext` holds the next commit
back until the batch before it is accepted, where upstream waits until it is processed
(`MediaContext::commit_compositor`). The UI thread therefore prepares its next batch while the
render thread applies and draws this one. One batch at most waits in the queue either way,
so nothing piles up, and nothing of an accepted batch can be observed: whoever needs its
effects still waits for `processed` or `rendered`. A batch that is completed without being
applied raises `accepted` too. The compositor holds the request for the next commit back by
the same signal (section 9.46; until that section it waited for `processed`, and every
picture took two render passes).

**A batch that follows an idle tick is drawn in the display frame it was made for.** With a
render thread, a batch that is committed a moment after the tick of its display frame waits
for the next tick, a whole display frame, although the render thread has nothing to do. The
queue remembers a tick that applied no batch and drew no frame (`BatchQueue::note_idle_tick`),
and the first batch enqueued after such a tick asks the render loop for a tick out of turn
(`Compositor::enqueue_batch`, `IRenderLoop::request_frame_out_of_turn`, which
`ThreadProxyRenderTimer::request_tick_out_of_turn` serves on the timer thread). One idle tick
answers one batch, so no display frame gets a second frame, and a compositor that renders on
the thread that commits asks for nothing.

**A frame layer that holds a frame back.** `IDrawingContextLayerImpl` has two new methods,
both with defaults that change nothing: `has_pending_frame` (the frame drawn into the layer
last is not what `blit` shows yet) and `complete_pending_frame`. A layer that says so is
presented once more by its owner when no further frame follows:

- `ServerCompositionTarget::render_frame` presents in a tick that has nothing to draw when
  its layer holds a frame back, after `complete_pending_frame`;
- `ServerCompositor` asks for another tick while a layer of an active target holds a frame
  back (`has_pending_frames`), never while rendering is stopped;
- the batches a tick applied are reported as `rendered` at the end of that tick, unless a
  layer holds the frame of the tick back: then they are reported at the end of the next
  tick, which presents their frame (`ServerCompositor::notify_batches_rendered`). They wait
  one tick and never longer, and a compositor that is dropped answers them;
- a synchronous render (`Compositor::render` on the thread of the compositor, and the wait
  of `MediaContext::immediate_render_requested` for `rendered`) returns with the committed
  frame presented, as before.

**The pipelined frame layer of Graphite on Metal.** The frame layer of a window (the layer a
render target context creates, no other surface) is a `PipelinedLayerSurface`
(`gpu/graphite/pipelined_layer.rs`) unless `SkiaOptions::frame_pipelining` is `Off`. It draws
its frames in one of two ways:

- *directly*, as an ordinary layer: the drawing context draws on the surface of the layer
  with the recorder of the context. Every layer begins like this;
- *pipelined*: the drawing context records the frame as a picture
  (`ISkiaSurface::begin_recorded_frame`). When it is disposed, the picture goes to the band
  threads of the context: the layer is divided into horizontal bands of equal height, two
  by default, and each band has a thread. Each thread owns a Graphite recorder and a surface
  that wraps the texture of the layer, plays the picture under the clip of its band, snaps
  its recorder and keeps the recording. The render thread does not
  wait: it draws the layer onto the target as the frame before left it, flushes, and then
  tells the threads to insert their recordings. The frame is on the screen one frame later
  than it was drawn, and the render thread is free for the next one in the meantime.

Nothing of Skia is repeated: the picture, the clip and the playback are Skia's, and the
bands differ from one playback only in the clip Skia applies. What changed is the thread that
asks.

`SkiaOptions::frame_pipelining` is a `SkiaFramePipelining`: `Off`, `Adaptive` (the default)
or `On` (every frame, for tests and measurements). An adaptive layer pipelines after four
frames in a row that were late (a frame is late when it cost more than half of the time to
the frame after it, and 4 ms at least), draws directly again after ninety light frames in a
row, starts over after a pause of 100 ms (the time between the beginnings of two frames
that the first of them did not cost, section 9.52), and stays direct for 120 frames after a
frame that only the recorder of the context draws. An application whose frames are light never
pipelines one, has no threads for it, and shows every frame in the tick that drew it, as
upstream does.

`SkiaOptions::frame_pipelining_bands` is the number of bands, and of threads: two by default
(`DEFAULT_FRAME_PIPELINING_BANDS`), and a value outside 1 to 16
(`MAX_FRAME_PIPELINING_BANDS`) is brought into that range
(`SkiaOptions::effective_frame_pipelining_bands`). With one band the whole frame is drawn by
one thread beside the render thread. A band is 64 pixels high at least, so a layer has the
bands it is asked for or as many as fit it (`band_count`): a layer of 200 rows that is asked
for eight has three. A layer that is asked to be divided and has room for one band only, and
a layer lower than 64 pixels, is an ordinary layer. The threads belong to the GPU context
and are made once, by its first layer that pipelines a frame, as many as that layer has
bands; a layer of the same context that asks for more draws in as many bands as there are
threads. What the number of bands buys and costs is measured below.

**Frames only the recorder of the context draws.** A pipelined layer draws such a frame
directly (the recorded picture is played on the recorder of the context), and because the
same draws are counted in direct frames (`ISkiaGrContext::note_direct_only_draw`), a layer
whose frames keep having them never begins to pipeline:

- a draw with an image filter: a filter reads around the pixels it writes, across the clip
  of a band;
- a lease of the Skia API (`ISkiaApiLeaseFeature`): what the client draws belongs to the
  recorder the lease hands out. In a recorded frame the lease records what its client draws
  into a picture of its own (`RecordedLeases`), which the context draws into the frame in
  its place, and the frame is then played on the recorder of the context. What a client of
  a lease can see in such a frame: the lease has no surface, the canvas does not carry the
  clip of the context (the drawing is clipped all the same), and the state it leaves on the
  canvas does not last to its next `with_sk_canvas`;
- a frame of a retained GPU producer, whose storage is held until the next flush of the
  context only.

**The order on the GPU** is the order of insertion: what the recorder of the context has
pending when the frame ends, the draw of the layer onto the target with the flush of the
tick, then the recordings of the bands, from the top band down (`InsertOrder`). The next frame
of the layer, the next read of the layer and the next flush of the context wait for the
bands before they add anything, so a second window that shares the context waits for the
frame in the threads (at most what is left of it) before its own flush. The fixed order of
the bands costs nothing, because the insertions are serialized by the lock of the context
anyway, and it is what makes a frame the same every time it is drawn: Graphite resolves the
pixel where an antialiased edge crosses the boundary between two clips in favour of the band
that is inserted second, so with the bands racing for the lock that one pixel differed from
run to run (by 6 of 255 in the test scene).

**What the pixels are.** A pipelined frame is, byte for byte, the frame the ordinary layer
draws when it draws the same content band by band, under the same clips, with the recorder
of the context and each band a recording of its own
(`a_pipelined_frame_shows_what_the_layer_draws_band_by_band`,
`a_frame_in_any_number_of_bands_shows_what_the_layer_draws_band_by_band` for one, three and
four bands, `the_frames_of_a_pipelined_layer_follow_each_other_in_order`). Against a frame drawn in one
piece it differs as any frame Skia draws under a clip differs: a gradient fill rounds
differently by 1 of 255 at isolated pixels, and the pixel where an antialiased edge crosses
the clip boundary differs by about the coverage of one sample. In the test scene (rounded
rectangles, gradients, antialiased lines and text across the boundary) that is 7 of 81,920
pixels and 6 of 255 at most (`a_pipelined_frame_differs_from_an_unclipped_frame_as_any_clipped_frame_does`,
which bounds it). Direct frames have drawn under such clips all along: every partial redraw
draws under the clip of its dirty rectangle. Text is drawn by the same Skia code from the
same strikes; each band has a glyph atlas of its own, so a glyph that several bands draw is
rasterized and uploaded once for each, with the same result.

**A band is a recording of its own, and Graphite decides about multisampling for each
recording.** Graphite draws the draws of a recording in passes it builds for that recording.
When one draw of a pass needs multisampling (in the test scene a stroked ellipse that is
not a circle), the whole pass is multisampled, and the shapes Graphite otherwise draws with
coverage it computes (lines, rectangles) get the edges multisampling gives them. A frame
that is drawn directly is one recording, so one such draw anywhere in the frame decides
for all of it. Of a pipelined frame, the bands that contain such a draw are multisampled
and the others are not: every band is drawn exactly as a frame that contains the draws of
that band alone. Both renderings are Skia's own for the same draws, and which one a shape
gets already depends on what else is in its frame when frames are drawn directly; with
bands it depends on what else is in its band. In the test scene, in four bands, the two
bands with the ellipse are byte for byte the frame drawn as one recording, and in the two
without it the antialiased edge pixels of lines and rectangles differ, by up to 52 of 255
(`a_band_is_drawn_as_a_frame_with_its_draws_alone_is`, which bounds it at half a percent of
the pixels). This holds for the default two bands as for any other number, and it is the
one place where a pipelined frame can be told from a direct one by more than a clip does.

**When the threads are not used.** A band that fails to record or to insert ends the
threads of the context (a recording that was snapped and never inserted would make every
later recording of its recorder fail), the frame is replayed on the recorder of the context,
and the layers of that context draw directly from then on. A frame that ends while the
context is in use or disposed is played directly. A layer that is disposed with a frame in
the threads waits for it and leaves the context usable
(`a_layer_disposed_with_a_frame_pending_leaves_the_context_usable`).

What a program can see: with the default, a window whose frames cost the render thread more
than half a refresh interval four times in a row shows its frames one refresh later than
before and at the rate of the display instead of half of it; a `rendered` completion of such a
frame is raised one tick later, when the frame is presented. A program that needs every frame
in the tick that drew it sets `SkiaOptions { frame_pipelining: SkiaFramePipelining::Off, .. }`.
A custom drawing operation that leases the Skia API keeps its frame on the recorder of the
context, with the differences listed above when the frame was recorded. The counters `skia:
layers that began to pipeline their frames`, `skia: frames pipelined`, `skia: recorded frames
played on the recorder of the context` and `skia: reads of a pipelined layer while a frame is
drawn` tell what a run did.

What it measures (M3 Pro, gauntlet at tier 16, 60 Hz, quiet machine, runs of 51 s, two runs
each; the frames per second are the mean of a run):

| Configuration | Frames per second |
|---|---|
| Section 9.32, every frame drawn directly | 39.60 / 39.52 |
| This section, the defaults (`Adaptive`, two bands) | 59.99 / 59.95 |

The frames per second of this table, of the table of bands below and of section 9.34 are
callbacks of the animation frame, which is what `PERF fps` counts, and not pictures: with
the defaults of this section the compositor committed a batch for every second callback
(section 9.46), so the surface received about thirty frames a second where these tables say
sixty. The times of the stages are not affected. What the number
of bands changes is where the time goes (the stage timed by a build made for the
measurement; the processor time is that of the whole process for a frame):

| Bands | Frames per second | Slowest band | All bands together | Inserting the recordings | Processor time for a frame |
|---|---|---|---|---|---|
| 1 | 60.08 / 59.85 | 13.4 ms | 13.4 ms | 2.2 ms | 27.5 ms |
| 2 (default) | 59.93 / 59.98 | 8.2 ms | 15.6 ms | 2.4 ms | 29.0 ms |
| 3 | | 9.0 ms | 25.3 ms | 2.4 ms | |
| 4 | 60.05 / 59.94 | 8.0 ms | 27.1 ms | 2.5 ms | 32.3 ms |
| 6 | | 9.3 ms | 43.1 ms | 2.7 ms | |
| 8 | 60.03 / 60.05 | 9.5 ms | 57.4 ms | 2.8 ms | 43.8 ms |

Two bands are the default because nothing is gained after them in this frame: the slowest
band, which is what a frame waits for, is as slow with four or eight bands as with two, and
every further band costs about 4.5 ms of a core whatever its share of the frame is (with
eight bands the threads spill onto the efficiency cores). One band already frees the render
thread, and is the choice for a machine with few cores; its recording takes 13.4 ms, which
fits a 60 Hz frame and does not fit a 120 Hz frame, where two bands do.

**The bands meet where the cost of the frame divides evenly.** The bands begin as equal
strips, and a frame is in the context when its slowest band is. What a frame costs is rarely
spread evenly over the rows of a window: in the patchwork of the benchmark at tier 17 the
lower band of two worked three times as long as the upper one, and the frame took the time
of the slow one. The threads tell how long each band took, and the layer keeps from that
what a strip of rows costs (`BandBalance`); when the slowest band works 15 % longer
than the mean over a run of frames, the bands are moved to the rows that divide the kept
cost evenly, each band of the least height a band may have at least. The frames after a
move correct the strips again, so the rows close in on the cost wherever it lies; a cost
that cannot be divided (all of it in a strip lower than a band may be) stops the moves,
which are then tried at intervals that double. The bands stay disjoint and cover the layer,
so a frame is drawn as before (the differences of a band from a direct frame are those
listed below, wherever the bands meet). Measured with the harness of the benchmark (first /
second launch, before section 9.46): the patchwork at tier 17 went from 28.9 / 33.3 to
36.0 / 42.6 frames a second; the patchwork at tier 12 (48 / 57) and the gauntlet at tier 16
did not change, their bands already work as long as each other. With three balanced bands
the patchwork at tier 17 reached 36.0 / 49.7 at more processor time for a frame (68 to 76 ms
against 64 to 66 ms), and with four it fell back; two bands stay the default. The counter
`skia: bands of pipelined frames moved` tells how often a layer moved its bands. Tests:
`pipelined_layer.rs` (`the_bands_move_to_where_the_cost_is`,
`the_bands_follow_a_cost_that_moves`, `a_cost_that_cannot_be_divided_stops_moving_the_bands`,
`bands_that_work_as_long_as_each_other_stay`, `the_bands_of_light_frames_stay`,
`frames_after_a_move_and_of_other_bands_are_not_counted`) and, on the device,
`the_bands_move_to_the_rows_that_cost_and_every_frame_is_drawn_as_before`.

**The picture of a frame is recorded without a bounding hierarchy.** Skia can keep the
bounds of the draws of a picture in a tree, so that a playback under a clip skips the draws
outside it without looking at them (`begin_recording(bounds, true)`). Measured the same way:
building the tree costs the render thread 3.2 ms a frame, when the picture is finished, and
saves the slowest band 0.7 ms with two bands, 1.2 ms with four and 1.6 ms with eight (all
bands together 1.4 ms, 5.4 ms and 14 ms). The render thread is the thread the stage exists
to free, so the picture is recorded without the tree; the cost of a band is mostly what
Graphite does for a recording of its own, not the walk over the draws outside it.

Tests: `render_thread_tests.rs` (`a_batch_is_accepted_when_the_render_thread_takes_it`,
`a_batch_that_follows_an_idle_tick_asks_for_a_frame_out_of_turn`,
`a_compositor_that_renders_on_its_own_thread_asks_for_no_frame_out_of_turn`),
`thread_proxy_render_timer.rs` (`ticks_out_of_turn_on_its_own_thread_while_started`),
`compositor_tests.rs` (`a_frame_a_layer_holds_back_is_presented_by_the_tick_after`,
`the_batches_of_a_stream_of_held_frames_are_rendered_a_tick_later`,
`a_synchronous_render_presents_the_frame_a_layer_holds_back`,
`no_batch_waits_for_a_held_frame_once_rendering_is_stopped`), `pipelined_layer.rs`
(`a_layer_pipelines_after_four_late_frames_in_a_row`,
`a_late_frame_costs_half_its_period_and_four_milliseconds_at_least`,
`a_pipelined_layer_draws_directly_again_after_ninety_light_frames`,
`a_pause_begins_a_new_stream_that_is_drawn_directly`,
`frames_that_each_take_longer_than_a_pause_are_a_stream`,
`a_frame_that_needs_the_recorder_of_the_context_holds_the_layer_off`,
`the_options_can_ask_for_pipelined_frames_always_or_never`,
`the_threads_insert_in_the_order_the_bands_were_sent_in`,
`a_turn_that_is_dropped_passes_to_the_next`) and, on a Metal device,
`gpu/metal/tests/pipelined_frames.rs` (the pixel tests named above,
`a_layer_has_the_bands_it_is_asked_for_as_far_as_they_fit_it`,
`a_layer_has_no_more_bands_than_its_context_has_threads`,
`the_options_ask_for_two_bands_by_default_and_for_sixteen_at_most`,
`the_bands_of_a_layer_are_disjoint_and_cover_it`,
`a_pending_frame_is_completed_on_request`,
`a_frame_with_an_image_filter_is_drawn_by_the_recorder_of_the_context`,
`a_frame_that_leases_the_skia_api_is_drawn_by_the_recorder_of_the_context`,
`an_adaptive_layer_draws_its_first_frames_directly`,
`a_layer_is_ordinary_when_pipelining_is_off_or_the_layer_is_too_low`,
`a_layer_disposed_with_a_frame_pending_leaves_the_context_usable`).

### 9.34 Layout and text shaping on worker threads: measured, not adopted

Section 9.33 moved render work to threads beside the render thread. The same question was
asked of the UI thread, which after it is the limit of a gauntlet frame (about 14.4 ms at
tier 16, half of it in the layout pass): can the layout pass or the text it lays out be
computed by worker threads while the UI thread goes on? Two prototypes were built and
measured. Neither is in the tree as a mechanism; what they measured is recorded here so the
question is not asked twice, and the benchmark of the second stays as its record.

**Plain texts shaped ahead of the layout pass.** A text block whose text changes announced
the text, its typeface, size, features and culture to the shaper, which handed batches of
sixteen runs to worker threads; the layout pass then took the shaped glyphs of a run that
was ready and shaped the others itself. The glyphs were the same byte for byte (the same
HarfBuzz font data, shared, the same features). In a gauntlet frame 468 texts were
announced, 401 shaped by workers and 295 of those used; none was shaped twice. Three runs
each way, interleaved, on a quiet machine:

| Text preparation | fps | UI thread per frame |
|---|---|---|
| on | 59.49 / 59.93 / 59.88 | 15.0 / 14.4 / 14.3 ms |
| off | 59.91 / 59.99 / 61.45 | 14.2 / 14.3 / 13.8 ms |

Shaping on the UI thread fell from 3.1 % to 2.4 % of its frame (about 0.12 ms), and the
announcement cost about 0.23 ms: the copy of the text, the language of its culture and the
wake of a worker cost a text about as much as HarfBuzz costs for the short texts a busy
frame is made of (about 0.7 µs each). A hand-off pays only for work that is much larger than
the hand-off, and a single short run is not. The larger cost of a plain text layout is
outside the shaper: about 4 µs of formatting for each of the 430 layouts of a frame, which
is work of one thread whatever shapes the glyphs.

**The measure and arrange of a panel tree, computed apart from the elements.** The second
prototype is the benchmark `layout::ComputeApplySpike`: a tree of 10,101 elements (a stack
panel of borders, each with a stack panel of borders) whose layout it computes three ways.
`existing` is the layout pass of the framework. `extract` copies the inputs of every element
(sizes, limits, margin, alignment, visibility, padding, border, orientation, spacing) into
plain data, `compute` runs the measure and arrange algorithms of the same panels over that
data on one, two or four threads, and `apply` writes the results back. The setup asserts
that the computed sizes and bounds are the framework's exactly. In nanoseconds per element:

| Step | ns per element |
|---|---|
| `existing`, every element invalid | 487.1 |
| `existing_incremental`, one width changed | 54.7 |
| `extract` | 158.4 |
| `compute`, one thread | 16.2 |
| `compute`, two threads | 13.0 |
| `compute`, four threads | 10.1 |
| `apply` | 20.4 |
| starting the scoped threads, two / four | 2.7 / 4.9 |

The arithmetic of layout is 3 % of a layout pass, and four threads take 6 ns per element
off it. What a pass costs is reading the properties of each element and keeping its state:
`extract` alone, which reads each property once, is a third of the pass. A design that
computes layout on other threads has to extract first and apply afterwards on the UI
thread, so it can save at most the 16 ns it parallelizes, and `apply` here is a lower
bound (it has no setter for the previous constraints and the measure hold of an element).
The work is therefore in what a pass reads, not in where it computes: a profile of
`existing` shows the values the pass still reads through the value store for every element
(the inherited `UseLayoutRounding`, the container query provider, the layout scale of the
root) at about a quarter of the pass, beside the sizes, margin, alignment and visibility
that are kept copies since section 9.15.

**The benchmarks of the two subsystems.** The classes of `layout_subsystem::` and
`styling_subsystem::` in `tests/FerroUI.Benchmarks` measure one mechanism each (the measure
and arrange of each panel, depth, invalidation, the passes of the layout manager, size
changes, visibility, scrolled content, attached layout properties and layout listeners;
selector matching, the styles in scope, activation, setters, control themes, resources,
attaching and detaching, and changes of the style collections). They are in the framework
group of the local gate (`scripts/perf/gate.py --only framework`), so a change to what a
layout or styling pass reads is measured against the commit before it.

### 9.35 What a read and a write of a property cost a control

The layout pass of section 9.34 spends about a fifth of its time reading properties, so the
property system was measured on its own, on controls and not on objects that have nothing
but properties. The classes `property_subsystem::ControlRead` and
`property_subsystem::ControlWrite` of `tests/FerroUI.Benchmarks` measure one read and one
write, and are in the framework group of the local gate. M3 Pro, quiet machine; a walk over
16 controls stays in the first cache of the processor, a walk over 10,000 does not:

| One read of | 16 controls | 10,000 controls |
|---|---|---|
| `Width`, a kept copy (section 9.9) | 0.7 ns | 4.0 ns |
| `Opacity`, unset, the store empty | 4.1 ns | 4.1 ns |
| `Opacity`, unset, six other values in the store | 4.0 ns | 7.5 ns |
| `Opacity`, a local value | 4.1 ns | 5.4 ns |
| `Background`, a shared brush | 3.5 ns | 10.4 ns |
| `UseLayoutRounding`, inherited, held by no control | 5.4 ns | 9.4 ns |
| the font size, inherited, held by the panel above | 7.2 ns | 16.3 ns |
| `Canvas.Left`, attached, unset | 4.0 ns | 7.9 ns |

| One write of | Border | Button |
|---|---|---|
| `Opacity`, changed | 34.9 ns | 45.0 ns |
| `Opacity`, unchanged | 9.8 ns | |
| `Width`, changed | 35.7 ns | 47.6 ns |
| `Background`, changed | 85.5 ns | |
| `Canvas.Left`, changed | 38.5 ns | |
| the font size, changed, on a control without children | 33.4 ns | |
| `Opacity` with the priority of a style, set and taken back | 206.5 ns | |
| `Opacity`, set and cleared | 109.5 ns | |

What the numbers say:

- **A read is a few nanoseconds; a pass pays for how many it makes and for the memory they
  reach.** A read that finds its value walks from the object to the buffer of its values and
  from there to the allocation of the value: three places. A kept copy is in the object. In
  a walk over many controls the difference is the memory, not the instructions: the copy
  costs what reaching the object costs.
- **A control is large.** A `Border` is 2,224 bytes (a `FerroObject` 344, a `Visual` 1,248,
  a `Layoutable` 1,648, a `Control` 1,888), thirty-five cache lines, of which a pass touches
  the few that hold what it reads. A kept copy of every property of every class would add
  about a kilobyte to each control and move what a pass reads further apart; the copies are
  for the values the passes read, kept together.
- **A value that is set costs about 216 bytes** (an allocation of 192 bytes for a number, with
  its priorities, its base value and its entries, and 24 bytes in the buffer of the store); a
  property at its default costs nothing.
- **A write is mostly its notification.** Of the 45 ns of a changed `Opacity` on a button,
  the store takes about a quarter. The rest is the chain of class handlers
  (`on_property_changed` of each class of the hierarchy, eight for a button), each of which
  compares the changed property with the properties of its class, and each comparison reads
  the property from the storage of the thread (17 % of the write is that lookup alone).
- **A changed brush allocates twice.** The visual subscribes to the invalidation of the new
  value, and builds the handler of the subscription before it knows that an immutable brush
  has nothing to subscribe to.
- **A value set with a priority other than the local one costs about six local writes:** an
  entry and, for the first of an object, a frame are allocated, and the effective value is
  made and destroyed with it.


### 9.36 The kept copies of a layoutable share one stamp, and two more values are kept

Two of the findings of section 9.35 were acted on first, with the pattern of section 9.9 and
nothing new beside it: a value a pass reads is kept in the object as a copy, and the copy is
the value for as long as the generation of the store and of the metadata it was read at.

**The handler of a brush is made for a brush that can change.** A change of a property that
affects rendering subscribed the visual to the invalidation of the new value, and built the
handler of that subscription, a reference-counted closure over a weak handle of the visual,
before it asked whether the value can be subscribed to. An immutable brush, the common
value, cannot. The visual asks first.

| One write of | Before | After |
|---|---|---|
| `Background`, changed, on a `Border` | 85.5 ns | 64.8 ns |

**One stamp for the copies of a layoutable.** Each of the nine kept values of a
`Layoutable` (the six sizes, the margin and the two alignments) had a stamp of its own,
eight bytes each, and a measure that read all nine compared nine stamps that are equal by
construction: they are all the generation of the same store. They share one stamp now
(`property_store::HotStamp`) with a mask that says which of the copies were read at it. A
changed generation empties the mask. The stamp, the mask and the six sizes are the first
sixty-four bytes of the group, one cache line for what a measure reads first.

**`UseLayoutRounding` and `Container.Sizing` are kept.** A measure and an arrange read both
for every element, and neither was a kept copy: the first because it inherits, the second
because it is attached. An inherited value depends on the stores of the ancestors, which
the stamp of the element does not cover, so the copy is used in one case only: while no
store of the thread holds a value of the property (`FerroProperty::holders`, the count the
inherited lookup already keeps). Then the value is the default of the class, which only its
metadata changes, and the metadata is in the stamp. As soon as any element sets the
property every read goes through the store again, as before. `Container.Sizing` does not
inherit and is kept as the sizes are.

Median of three interleaved rounds of the build before and the build after, M3 Pro, quiet
machine:

| One read of | Before | After |
|---|---|---|
| `UseLayoutRounding`, held by no control, 16 controls | 5.42 ns | 0.98 ns |
| `UseLayoutRounding`, held by no control, 10,000 controls | 9.10 ns | 4.79 ns |
| `Width`, a kept copy, 16 controls | 0.66 ns | 0.71 ns |
| `Width`, a kept copy, 10,000 controls | 3.56 ns | 4.26 ns |

| Measure and arrange of a panel with 1,000 children | Before | After | |
|---|---|---|---|
| `StackPanel`, vertical | 108.50 us | 101.17 us | -6.8 % |
| `StackPanel`, horizontal | 109.17 us | 99.62 us | -8.7 % |
| `Grid` | 126.92 us | 118.71 us | -6.5 % |
| `Grid` with spans | 140.80 us | 127.07 us | -9.7 % |
| `DockPanel` | 124.03 us | 113.30 us | -8.7 % |
| `WrapPanel` | 109.77 us | 103.80 us | -5.4 % |
| `Canvas` | 107.92 us | 102.11 us | -5.4 % |
| `UniformGrid` | 98.72 us | 92.77 us | -6.0 % |

The passes over a nested tree (`NestedDepth`) and the layout listeners did not move beyond
the noise of the measurement.

What it costs, and what it does not:

- **A kept read alone is slower by the test of one bit**: 0.05 ns in the cache, 0.7 ns in a
  walk over 10,000 controls that reads nothing else of each. A pass reads several values of
  an element, and there the one comparison in place of nine is the larger effect, which is
  what the panels measure.
- **Memory goes down.** The group was 168 bytes with nine stamps; it is 104 bytes with one
  stamp and two more values: 64 bytes less for every layoutable.
- **Nothing else is kept.** A copy of every property would add about a kilobyte to a
  control (section 9.35); the two values added here are the two a pass reads for every
  element that had no copy.


### 9.37 A control theme keeps, for each style key, the nested styles that can match it

A control theme is applied to the control it themes and to every part of the template of
that control: the theme of a `CheckBox` is asked about the check box, and then about the
border, the grid, the path and the content presenter its template makes. The index of
section 9.26 leaves a nested style out of such an application when its selector begins
with a type that rules the element out and the style has no styles nested in it. The
styles of a theme are mostly not of that kind. They begin with the nesting selector
(`^:checked`), which names no type of its own, and they hold the styles for the parts of
the template (`^ /template/ Border#NormalRectangle`), each in a collection that was looked
up on its own. A part that no style selects still paid for those, one selector match each,
which ends at the type the selector requires.

**A plan for a style key.** The theme keeps, for each style key it is applied to, the list
of its nested styles whose selector does not rule that key out, in the order the traversal
of all of them visits them in (`styling::theme_candidates`). An application reads the plan
of the key of its element and visits those entries and no other. An entry says one of three
things: the style is attached if it matches and what is nested in it follows in the plan;
the style cannot match and only what is nested in it follows; or the entry is applied by
the ordinary traversal with everything below it.

**What is left out, and why that is what the traversal would do.** A style is left out
only when the type its selector requires is known and rules the key out. That type is the
type of the first node of the target compound of the selector, or, for a selector that
begins with the nesting selector, the type the selector of the parent style requires, up to
the target type of the theme. Either is what the matcher evaluates first, and a mismatch
ends the match there, before it subscribes to anything: a style left out is a style the
traversal would have rejected with no other effect. Only a `Style` whose selector was
index-enabled (section 9.26) has such a type. A selector that says nothing of a type, a
container query, another implementation of `IStyle` and a style whose parent is not the
style that holds it are never left out; the last three are applied by the ordinary
traversal, in their place.

**When a plan is not used.** The plans of a theme carry the version of the theme they were
made at. A changed collection of nested styles, a replaced selector, a changed parent and
a changed target type advance the version, and the plans of an older version are dropped.
Attaching a style can run code that makes such a change, or that changes the style key of
the element, so the version and the key are compared after every entry that was attached.
After a change the plan is left, and the traversal goes on from that entry as the ordinary
one does: with the nested styles the entry has now, then with every style that follows it
in its collection and in the collections of the styles that hold it. A theme nested deeper
than sixteen levels, and a key beyond the sixty-four a theme remembers, are applied by the
ordinary traversal.

**The key of a dynamic resource is converted once.** A `DynamicResource` in a template
makes one expression for every control the template is built for, and each converted the
key of the extension, a text, into a key of its own. The extension keeps the converted key,
and the expressions share it.

Median of three interleaved rounds of the build before and the build after, M3 Pro, quiet
machine (`styling_subsystem::ControlThemeApply`, 200 controls of the Fluent theme):

| | Before | After | |
|---|---|---|---|
| `Button`, the theme attached | 1.21 ms | 1.13 ms | -6.8 % |
| `Button`, the template applied | 2.45 ms | 2.39 ms | -2.5 % |
| `CheckBox`, the theme attached | 1.56 ms | 1.27 ms | -18.5 % |
| `CheckBox`, the template applied | 13.10 ms | 11.41 ms | -12.9 % |
| `TextBox`, the theme attached | 2.41 ms | 2.34 ms | -2.8 % |
| `TextBox`, the template applied | 13.28 ms | 12.73 ms | -4.1 % |

Re-attaching the controls (`reattach`), a change of the theme variant and the other classes
of `styling_subsystem` did not move beyond the noise of the measurement (five interleaved
rounds of `reattach`: `Button` +2.3 %, `CheckBox` -8.5 %, `TextBox` -3.5 %).

What it costs, and what it does not:

- **Memory: sixteen bytes for a theme, and the plans of the themes in use.** A plan is
  three numbers for an entry, and keys with the same entries share one plan: two to three
  kilobytes for a theme of the size of the `CheckBox` theme once its control and the parts
  of its template were styled. A theme no control uses has no plan. Nothing is added to an
  element; a `Style` is the size it was (the type its selector requires was already kept,
  and the same field now says "the parent's" as well).
- **A change of the nested styles of a theme costs a walk to the theme**, at most the depth
  of the nesting, and the plans are made again by the next application. Themes are built
  once and not changed afterwards, so the plans of a theme are made once for each key.
- **A re-attached control does not gain.** Re-attaching does not apply styles again; its
  time goes to the dynamic resources and the template bindings that publish their values
  again (a `TextBox`: 38 us), which is the subject of the template work that follows this.
- **The styles of an application or a control (`Styles`) are not touched.** They are
  filtered by the index of section 9.26, one collection at a time. The plan is that idea
  for a theme as a whole: it knows the target type of the theme, which is the type a
  nesting selector stands for, and it follows the nesting, so a style with nested styles
  can be left out with them.

### 9.38 A template build binds its resources and template bindings without the extension objects

The content of a control template is built by generated code for every control the template
is applied to. For a `CheckBox` of the Fluent theme that is five
`{DynamicResource}` values and nine `{TemplateBinding}` values, and each was bound by the
statements the loader runs for a markup extension: create the extension, box the key and the
property, ask the extension to provide a value in the context of the build, convert the
provided value to its untyped form, cast that back to a binding, and bind it. The extension
was reachable from nothing afterwards: the expression of a dynamic resource keeps the key,
the anchor, the theme variant and the priority, and the expression of a template binding
copies what it reads from the binding.

**The two binds make the expression from what the extension would have read.**
`compiled::bind_dynamic_resource` reads the place of the declaration from the service
provider of the build with the lookups `DynamicResourceExtension::provide_value` makes, in
the same order (one function, `Place::of`, is now the body of both): whether a control
template is being built, the anchor when the target is not an element, and the theme
variant of the theme dictionary the declaration is in. It binds a binding that lives on the
stack for the call and creates the expression from those. `compiled::bind_template_binding`
binds a `TemplateBinding` that lives on the stack for the call. Neither can fail where the
statements could not: the value an extension provides is a binding by its type, so the cast
the binding setter made always succeeded.

A development build with hot reload keeps the statements for a dynamic resource: it records
the extension, to move its anchor when the document is loaded again.

**The parents of the build are handed out, not copied.** The theme variant of a dynamic
resource is found by walking the parents of the declaration from the nearest one. The
context of the build copied its parent stack twice for each walk (the stack, then the
entries of it that are not null). It now keeps the second list beside the first, changed
by the same push and pop, and hands it out shared, as the contract of the eager parent
stack provider describes; a push copies it only while a walk still holds it, which no walk
does.

**`ValueTypes::as_object` asks one table when the first answers.** A value is viewed as an
object by the table its type is in, one of three. All three were asked for every value; the
tables after the one that has the type are no longer asked.

Median of three interleaved rounds of the build before and the build after, M3 Pro, quiet
machine (`styling_subsystem::ControlThemeApply`, 200 controls of the Fluent theme):

| | Before | After | |
|---|---|---|---|
| `Button`, the template applied | 2.46 ms | 2.29 ms | -6.9 % |
| `CheckBox`, the template applied | 11.41 ms | 10.83 ms | -5.1 % |
| `TextBox`, the template applied | 13.34 ms | 12.41 ms | -7.0 % |

Attaching the theme (five rounds: -0.2 %, -1.0 %, -1.8 %) and re-attaching a control
(+2.5 %, -1.0 %, +0.5 %) are within the noise of the runs: neither builds a template.

Two smaller costs of the same build were found in the profile of the result and removed
after it.

**The base URI of a document is parsed once.** Each build of a template makes a context
for its content, and the context keeps the base URI of the document as a parsed URI. The
text was parsed for every build. A document is a constant of the generated code, so the
parsed URI is kept for the document (by the address and the length of its text) and
copied into the context of each build; a context whose base URI is changed afterwards
changes its own copy.

**The registry keeps the direct property a class answers with.** A direct property is
registered for its owner and for every class it was added to, and a read or a write on an
object of a derived class walked the classes from the class of the object to the one that
has the property, one table lookup each (a template binding to `IsChecked` on a
`CheckBox`: three). The registry keeps the answer of that walk for each pair of a class
and a property identity it was asked about, "none" included, and drops all of them when
a direct property is registered, as it does with its other lists. A property asked for on
its owner never reached the walk and does not reach the table.

In the profile of the `CheckBox` build (about 3 250 samples) the lookup of a direct
property went from 43 samples to 5 and the creation of the context from 47 to 25. Median
of five interleaved rounds of the build with the binds above and the build with these two
as well:

| | Before | After | |
|---|---|---|---|
| `Button`, the template applied | 2.31 ms | 2.17 ms | -6.1 % |
| `CheckBox`, the template applied | 10.83 ms | 10.86 ms | +0.3 % |
| `TextBox`, the template applied | 12.01 ms | 11.98 ms | -0.3 % |

About 0.6 us is saved for a build. The template of a `Button` is built in 11 us, where
that is one part in twenty and every round was lower; the two large templates are built
in 54 us and 60 us, where it is below the noise of the runs. `DirectPropertyBenchmark`
(a read and a write on the owner) is unchanged: -0.2 % and -0.1 %.

What it costs, and what it does not:

- **Memory: one more list for a context, while it builds.** The list of the parents that
  are not null holds one reference for each parent on the stack, and goes with the context
  when the build returns. An element, a style, a template and an expression are the size
  they were, and a built template holds one object less for each dynamic resource and each
  template binding only while it is built (the extension was dropped after the bind).
  One parsed URI is kept for each document a deferred build was made from, and one entry
  of thirty-two bytes for each pair of a class and a direct property that was asked for
  on a class other than the owner; the entries are dropped by the next registration of a
  direct property.
- **The run-time loader is not changed.** It creates the extension and calls
  `ProvideValue`, as before; so does generated code for an extension with any other
  argument than a text key, and for a setter whose value is a dynamic resource.
- **Each bind is compared with the statements it stands for** (`compiled_tests`,
  `template_binds`): the priority in and outside a control template, the anchor of an
  object that is not an element, the variant of a theme dictionary, the target property
  cleared after the bind, and a template binding before and after its templated parent is
  set. The kept base URI is compared with the one a context of the document parses
  itself, for two documents, a relative text and no URI; the kept direct property is
  compared for a derived class, for a class the property is added to after the answer
  was kept, and for a class outside its owners.

### 9.39 The bidi algorithm is linear in the length of a paragraph

The levels of a paragraph are resolved by `BidiAlgorithm` (`media/text_formatting/unicode/`)
once for every paragraph the text formatter is given. Three of its steps cost more for a
character the longer the paragraph was, and one of them made a paragraph of numbers cost
the square of its length. It was found in the profile of a text block whose text is digits
only (the paragraph patch of the patchwork benchmark of the cross-framework comparison,
section 8), where rule W2 was the first entry.

- **Rule W2** changes a European number to an Arabic number when the last strong class
  before it is an Arabic letter. It was resolved by a search backward from each European
  number to the last strong class or the start of the run sequence. Text with no strong
  class before its numbers (digits, spaces and separators only) searched to the start for
  every digit.
- **A level run was removed from the list when a run sequence took it.** The runs of a
  paragraph are in a list; every sequence removed its runs from it (`RemoveAt`), which
  moves all later runs down, once for each run.
- **The run an isolate continues in was found by reading the list** (`FindRunForIndex`),
  from its start, for every isolate initiator that has a matching end.

**Each is now one pass or one lookup.** Rule W2 walks the sequence forward and remembers
whether the last strong class was an Arabic letter. A level run has a flag that says a
sequence took it: the list is not changed while the sequences are made, and it is cleared
when they all are (`LevelRun` is the size it was, 24 bytes). The runs are in the order of
the text, so the run that starts at an index is found by halving the list.

`text::BidiScalingBenchmark` (`tests/FerroUI.Benchmarks`) resolves seven shapes of text at
1 024 and 16 384 code units, so that the cost for a character can be compared between the
two lengths. One run of each build on the same machine, which was not quiet (the figures
of the shapes that did not change differ by its load):

| Shape | 1 024 before | 1 024 after | 16 384 before | 16 384 after | |
|---|---|---|---|---|---|
| Prose | 6.72 us | 6.55 us | 110.2 us | 108.1 us | |
| Numbers and spaces | 302.4 us | 6.84 us | 76 487 us | 109.0 us | 702 times |
| Arabic with numbers | 10.41 us | 9.52 us | 167.9 us | 153.0 us | |
| Hebrew, Latin, numbers | 8.59 us | 7.93 us | 138.7 us | 126.5 us | |
| Brackets | 11.55 us | 10.57 us | 197.1 us | 179.7 us | |
| Isolates | 66.56 us | 18.93 us | 13 462 us | 331.0 us | 40.7 times |
| Embeddings | 15.82 us | 9.94 us | 1 471 us | 159.1 us | 9.2 times |

Before, sixteen times the text cost 253 times as much for numbers, 202 times for isolates
and 93 times for embeddings; after, between 15.9 and 17.5 times for every shape. The
benchmark is part of the framework filter of the local gate (`scripts/perf/gate.py`).

What it costs, and what it does not:

- **Memory: none.** The flag of a level run is in the padding the structure had; nothing
  else is kept.
- **The levels are the ones the old code gave.** The two versions were run side by side
  (the old file as a module of a test build, not kept in the tree) over every sequence of
  up to five of the twenty-three classes at a left to right, a right to left and an
  automatic paragraph level (20.2 million cases), four million random sequences of six to
  forty-eight classes and one and a half million sequences of isolates, embeddings and
  overrides of up to three hundred classes: the resolved levels, the classes the weak
  rules changed and the paragraph level were equal for every one, and so was the one case
  in which the old code stops with an error (below). The sequences had no bracket pairs;
  the rule of the brackets is not changed.
- **Three tests are kept** (`bidi_algorithm_tests`):
  `a_european_number_becomes_arabic_after_an_arabic_letter` (rule W2 across a run
  sequence), `resolves_a_long_paragraph_of_numbers` and
  `resolves_a_long_paragraph_of_isolates_and_embeddings`, which resolve paragraphs long
  enough that the old cost would not finish in the time of a test.
- **Not changed:** an isolate whose end is after a paragraph separator, in classes given
  to `process_classes` directly, stops with "Internal error" as it did. The text formatter
  gives the algorithm one paragraph at a time, where it cannot happen.


### 9.40 The start of a large tree: what an element costs before its first frame

The frames of a scene were measured from the first; what a window costs until it shows its
first frame was not. Two scenes of the start are measured now, phase by phase and with the
memory each phase adds (section 7): `startup/tiles`, 58,696 tiles of six elements on a
canvas (352,187 elements), and `startup/controls`, 1,600 templated controls of the Fluent
theme (24,017 visuals). The tiles start is the one that shows what an element costs: it
took 2.6 seconds and 3.7 GB, about 10.5 KB for an element, of which the element itself was
under 2.2 KB. The rest was its composition visual on the two threads, the batch that
carried it and the queues the first pass filled.

Seven changes, each measured before the next:

- **The dirty sets of the renderer are stamps on the visuals.** `CompositingRenderer` kept
  the visuals to update, those whose properties changed and those whose children are
  recalculated in three hash sets of handles: every invalidation of every element hashed a
  handle and probed a table. A visual now carries the epoch of the sets of its renderer and
  one bit for each (`Visual::renderer_sets`); the sets are lists in the order of adding
  (`VisualSets`), and emptying them takes a new epoch and visits no visual.
- **A new composition visual does not send its defaults.** The constructor set eight
  defaults through the setters, so the first batch of every visual carried them: about 130
  bytes a visual, 48 MB for the tiles. The generator writes the defaults into the fields of
  both sides (one table, `DIRECT_DEFAULTS`), and the first changes a server visual reads
  report the eight fields as changed, so the same inputs are dirty in the same pass.
- **A list of handlers is one pointer wide.** `HandlerList` (`ferroui-system`) held a cell
  with a borrow flag and the source of its tokens, thirty-two bytes for an event nobody
  listens to, and an element has twelve of them in its base classes. The list is the
  pointer alone, taken out of its cell for the length of an operation; the tokens come
  from one counter of the process, so they are unique and increasing across lists.
- **The coercion fields of an effective value are boxed, and so is the hit test index of a
  visual.** An effective value kept the two uncoerced values of a property with a coercion
  callback inline in every value (a `Thickness` value is 176 bytes instead of 264, a
  reference 144 instead of 200); a visual kept the index of its children for hit testing
  inline, 120 bytes that only a visual with thirty-two children or more uses.
- **The handles of a generated property block are in a cell without a borrow flag.**
  `OptionCell` is what `RefCell<Option<Rc<_>>>` was used for (a read clones, a write
  replaces), eight bytes smaller for each of the eight handles of a visual on each side.
- **An emptied transport buffer keeps at most four megabytes.** The streams of a batch,
  the readback queue, the serialization queue and its set, the own-properties queue and
  the loaded queue grew to the size of the first batch and kept it for the life of the
  window, about 390 MB for the tiles. Each gives back what is beyond
  `RETAINED_BUFFER_BYTES` when it is emptied (`utilities::ReleaseExcess`). The largest
  batch of the steady-state scenes is under three percent of the limit.
- **The rarely set properties of a visual are in a second block.** The transform other
  than the offset, the geometry clip, the opacity mask, the effect, the cache mode, the
  adorner link and the WinUI additions (twenty-one properties, `RARE_FIELDS` of
  `scripts/generate_composition.py`) are about four hundred bytes on each side, and few
  visuals set any of them. The block is made, on both threads, when one of them is first
  given another value than the one it is made with (`has_rare_properties`).

The sizes, in bytes (`sizes_of_an_element`, kept exact by the gate):

| Object | Before | After |
|---|---:|---:|
| `Border` | 2168 | 1880 |
| `TextBlock` | 2136 | 1848 |
| `StackPanel` | 1864 | 1576 |
| `CompositionVisual` (UI thread) | 1032 | 480 |
| `ServerCompositionVisual` | 1080 | 624 |

The tiles start, median of five runs alternating the two builds on a quiet machine:

| Figure | Before | After | Change |
|---|---:|---:|---:|
| Build of the tree (`build_ms`) | 470.1 | 409.6 | -12.9 % |
| Show: attach, styles, layout (`show_ms`) | 899.5 | 732.0 | -18.6 % |
| First frame, UI thread (`first_ui_ms`) | 374.3 | 337.1 | -9.9 % |
| First frame, render thread (`first_render_ms`) | 731.9 | 632.5 | -13.6 % |
| Show to first frame (`first_frame_ms`) | 1035.3 | 898.1 | -13.3 % |
| Start (`startup_ms`) | 2596.1 | 2201.7 | -15.2 % |
| Memory of the build (`build_mb`) | 1422.2 | 1129.8 | -20.6 % |
| Memory of the show (`show_mb`) | 1005.7 | 713.1 | -29.1 % |
| Memory of the first frame (`first_frame_mb`) | 1277.4 | 1009.0 | -21.0 % |
| Memory of the start (`startup_mb`) | 3705.3 | 2851.9 | -23.0 % |

The controls start, where an element is a small part of what a control costs, was measured
for the last change alone: 302.6 to 297.9 ms and 367.2 to 350.5 MB.

What it costs, and what it does not:

- **Resident memory does not show the transport buffers.** The buffers that are given
  back are about 230 MB of heap for the tiles, and the macOS allocator keeps freed large
  blocks resident until the system asks for memory: `first_frame_mb` is the same with and
  without that change. What lowers the footprint is not making them, which is later work.
- **A visual that sets a rare property pays one allocation for the block,** once, and a
  read of such a property of a visual without the block returns the value it would be
  made with. A visual that sets none of them never has it.
- **A removed visual stays in a set of the renderer until the set is compacted** (when
  the stale entries are half of the list, or the set is read), not until the removal.
- **`HandlerList::with_shared_ids` and `with_ordered_ids` are gone:** every list has what
  they asked for.
- **Tests:** `object_size_tests` keeps the two visuals in the allocator blocks they fit in
  now; `compositor_tests` covers the rare block on both threads and the defaults of a new
  visual; `release_excess` and `option_cell` have their own.

### 9.41 Composition visuals on demand: an element that draws nothing and sets nothing has none

Every attached element had a composition visual on the UI thread and a server visual on the
render thread, made when it joined the tree. A third of the elements of the tiles start
(117,399 of 352,187) record no drawing and set nothing the compositor applies: a panel
without a background, a presenter, a decorator. Their two visuals did nothing but move
their children, which an offset does as well.

An attached element now has a composition visual or has none yet. It gets one, and keeps
it until it leaves the tree, when one of these holds (`Visual::needs_own_composition_visual`):

- it is the root of its presentation source;
- its recording is not empty (`RenderDataDrawingContext::recorded_nothing`);
- it sets something the compositor applies: an opacity other than one, a clip (to its bounds, unless
  it is around a few drawings, section 9.115, or a geometry), an opacity mask, an effect, a cache mode, a render transform, a mirror or manipulation transform,
  render or text options other than the defaults, or it is not visible;
- it has composition extras (a layer, unloading visuals, facades, a translation, implicit
  animations) or a child composition visual, or it casts a theme shadow (the shadow asks
  for the visual of its caster);
- it has a custom hit test, or its class says so (`requires_composition_visual`, a new
  virtual beside `create_composition_visual`);
- it is asked for: `composition_visual()` and `attach_to_compositor` make it. The parent
  of an element whose visual was handed out has one as well, so that the `Offset` and the
  `Parent` a caller reads keep their meaning.

What an element without a composition visual changes for the others:

- **Offsets.** The offset of a composition visual is the position of its element plus the
  positions of the elements without one between it and the nearest ancestor that has one.
  An element without a visual that moves moves the offsets of the nearest visuals below
  it (up to eight visuals and thirty-two elements; beyond that it gets a visual).
- **Children.** The children of a composition visual are the nearest composition visuals
  below its element, in the Z order of each level.
- **The update pass.** The renderer records an element first and decides then
  (`CompositingRenderer::update_core`): an element that recorded nothing and needs nothing
  is passed over, and the nearest ancestor with a visual synchronizes its children. A
  visual that is made in a pass, or between two passes, is placed by the renderer
  (`IRenderer::composition_visual_materialized`): its children leave the ancestor that
  showed them and their offsets are taken from it.
- **Hit testing.** The filter of a hit test is asked for the elements without a visual
  between a visual and the element of its parent visual as well. A hit test from a root
  without a visual tests the nearest visuals below it, topmost first. A composition visual
  that was made for an element the compositor already showed without one has no readback
  until the first frame with it: until then a hit test goes through it to its children
  with the input of its parent, so what is under the pointer is found in the frame between.

The process-wide switch `Visual::set_composition_visuals_on_demand(false)` gives every
element a visual again; the start scenes are measured with both.

The two start scenes, the median of seven runs that alternate the two settings of the
switch in one build (Apple M3 Pro, release build, a quiet machine; the live heap and the
counts are from the build with counters):

| The tiles start (352,187 elements) | Every element has one | On demand | Change |
|---|---:|---:|---:|
| Composition visuals made | 352,187 | 234,791 | -33.3 % |
| Objects in the first batch | 4,284,937 | 3,228,373 | -24.7 % |
| Show: attach, styles, layout (ms) | 753.7 | 669.1 | -11.2 % |
| First frame, UI thread (ms) | 394.6 | 459.1 | +16.3 % |
| First frame, render thread (ms) | 733.5 | 586.6 | -20.0 % |
| Show to first frame (ms) | 1080.3 | 966.8 | -10.5 % |
| Start (ms) | 2399.6 | 2234.0 | -6.9 % |
| Memory of the start (MB) | 2578.7 | 2439.3 | -5.4 % |
| Live heap after the first frame (MB) | 2322.4 | 2098.4 | -9.6 % |

| The controls start (24,017 visuals) | Every element has one | On demand | Change |
|---|---:|---:|---:|
| Composition visuals made | 24,017 | 14,811 | -38.3 % |
| Objects in the first batch | 253,580 | 171,926 | -32.2 % |
| Show: attach, styles, layout (ms) | 227.7 | 222.0 | -2.5 % |
| First frame, UI thread (ms) | 28.0 | 30.1 | +7.5 % |
| First frame, render thread (ms) | 24.1 | 19.2 | -20.5 % |
| Show to first frame (ms) | 48.7 | 45.8 | -5.9 % |
| Start (ms) | 295.5 | 288.7 | -2.3 % |
| Memory of the start (MB) | 350.6 | 329.7 | -6.0 % |
| Live heap after the first frame (MB) | 302.4 | 283.3 | -6.3 % |

The UI thread part of the first frame grows because the visuals that are made are made
there, in the first pass of the renderer, and no longer in the show, which shrinks by
more. What remains is what the visuals that draw cost: in the tiles start the first frame
leaves 799 MB allocated for 234,791 of them, 3.4 KB each on the two threads.

What it costs, and what it does not:

- **`composition_visual()` of an element that had none makes it,** and the server has it
  after the next batch: code that reads the server visual right after asking waits for the
  commit, as it does for any new visual.
- **A visual asked for after a pass is synchronized when it is made** (offset, size, the
  children around it), and the next pass does not synchronize its properties again: what
  the caller sets on it in between, the `Offset` an entrance animation starts from, stays,
  as it does on a visual that existed all along (`CompositingRenderer::place_materialized`).
- **A class that overrides `create_composition_visual` to show something itself** (as
  `ExperimentalAcrylicBorder` does) overrides `requires_composition_visual` to return
  `true`; a class whose `custom_hit_test` answers only for some points does the same.
- **The children list of a visual can be longer:** the canvas of the tiles start has the
  visuals of the parts of its tiles as children, not the tiles. A change of the list is
  the clear and refill it was; the hit test index is the one of a visual with thirty-two
  children or more.
- **The cache mode invalidates the composition properties** when it changes (it had no
  change handler), so an element that gets one gets its visual in the next pass.
- **A value assigned before an animation is started, in one batch, is sent ahead of the
  animation.** The transport carried the animation or else the value, so the value was
  lost and the server kept its own for the components a sub-channel animation does not
  write. Nothing showed it while the two were equal. The selection indicator of a top
  navigation view asks for the visual of its indicator, which gives the parent panel a
  visual and moves the position of the panel out of the offset of the indicator, resets
  `Offset` and animates `Offset.X`: the server kept the old `Y` and drew the indicator
  below the clip of the pane. The generated serialization now writes the value and then
  the animation; an implicit animation still starts from the value the server has
  (DEVIATIONS.md).
- **Tests:** `compositor_tests` covers the elements without a visual (offsets through
  them, flattened children, an element that starts to draw, one that is asked for its
  visual in and out of a pass, an offset set on a visual asked for after a pass, hit
  tests from a root without a visual and through a new visual before its first frame);
  the counter check `composition_work` counts the visuals made.

### 9.42 Drawing items: an element that only draws has no composition visual

After section 9.41 the composition visuals that are left are those of the elements that
draw, and most of those need nothing else of one: a text block, a border, a shape records
a drawing and its layout says where it is. Each still had a `CompositionVisual` and a
draw list on the UI thread and a `ServerCompositionVisual` on the render thread, with a
transform, bounds, a dirty state, a readback and a place in two lists of children of its
own: in the tiles start 1.7 KB of live memory on the two threads beside the drawing
itself, for an offset.

An element that draws, and needs a composition visual for nothing else, now has none
(`Visual::needs_own_composition_visual` no longer asks whether the recording is empty).
What it drew is a *drawing item* of the composition visual of the nearest element above
it that has one, the holder: the render data, where the drawing is in the holder (the
position of the element plus the positions of the elements without a visual between), and
the size of the element when it clips to its bounds. `Visual::has_composition_item` says
that an element is shown this way.

- **Which elements.** The rule of section 9.41 without its second line. An element that
  clips to its bounds is an item while nothing is under it, or a few drawings (section
  9.115). A class whose drawing needs its composition visual says so with
  `requires_composition_visual`: the selection indicator (its content draws it) does.
- **Which holders.** A draw-list visual, with or without an extension that says it shows
  items (`ICompositionDrawListVisualExtension::holds_drawing_items`, `false` by default;
  the border's says `true`). A visual that draws acrylic, or one with another extension,
  shows its own drawing only: the elements below it that draw get composition visuals as
  before.
- **The order.** The items and the child visuals of a holder are painted in one order,
  that of the visual tree below the holder (the Z order of each level). The holder keeps
  the items in that order and, for each child visual, the number of items painted before
  it.
- **From an item to a visual, and not back.** An element that comes to need a composition
  visual (an opacity, a transform, something under an element that clips, a caller that
  asks for `composition_visual()`) gets one, as in section 9.41: its item leaves the
  holder and the drawing it has becomes the draw list of the visual, without a new
  recording. It keeps the visual until it leaves the tree. An element without a visual
  that gets one above its items becomes their holder, and they move to it.
- **Moves.** An item moves with its element and with the elements without a visual above
  it; it counts as a visual in the bound of section 9.41 (eight visuals and thirty-two
  elements below an element that moves, beyond which that element gets a visual).
- **Out of the tree.** The item of an element that leaves its tree is kept where the
  composition visual of an element is kept (section 9.32: until the next pass of the
  renderer, or beside a row in a recycle pool) and is listed again with the drawing it
  has when the element is back (`IRenderer::keep_departed_composition_item`; the counter
  `drawing items kept` counts the items that come back this way).

**The transport.** The serialization of a holder carries the changes of its items: the
one range of the list that was replaced (where it starts, how many items it removes, and
the items that take their place: the render data, the offset, the clip), the positions of
the child visuals when they changed, and for each item that stays and changed its index
and what changed (another drawing, the same drawing recorded again, the offset, the
clip). An item is not an object of the compositor: it has no identifier, is not
registered for serialization and has no readback.

**The render thread.** A `ServerCompositionDrawListVisual` has the items of its holder
(`ServerDrawItems`): for each the render data, the fragment the backend kept of it (as
for a draw list), the offset, the clip and the bounds it last reported.

- The bounds of the own content of the holder are those of its drawing and of its items.
- A change of an item makes dirty where the item was and where it is, not the holder: a
  holder of thousands of items whose one item changes redraws that item and what
  overlaps it. The rectangles of removed items are kept until the next frame (sixteen
  apart, the rest united with the last).
- The holder draws its own drawing, the items before its first child visual, the child,
  the items before the next, and the rest after the last child. An item outside the clip
  or the dirty region of the frame is passed over. An item is drawn with the transform of
  the holder moved by its offset, inside its clip when it has one.
- An item observes its render data: a resource of the drawing that changes (a brush that
  is animated) drops the fragment of that item and makes its bounds dirty.
- The bitmap cache of a visual above is rendered again when an item
  below it changes, as for a visual.

**Hit testing.** The signatures of the hit tests are the same, and an item is found as
its element. The items and the child visuals of a holder are tested in one order, from
the last painted: the items after a child, the child, the items before it. An item is
tested with the input in the coordinates of the holder moved by its offset, against its
clip and then its drawing; the filter is asked for the element of the item and for the
elements without a visual between it and the holder. A geometry is tested against a
drawing only when it meets the bounds of that drawing
(`ICompositionHitTester::drawing_bounds_match`), which is what the bounds of the subtree
of a composition visual did for the drawing of that visual. The hit test of the
composition API (`CompositionTarget::try_hit_test`) answers with the holder, once, for
any number of its items that are hit. An item is where the last layout put it; a
composition visual is where the last frame drew it (DEVIATIONS.md).

A holder with 32 child visuals and more looks them up in the index of its children
(`CompositionHitTestAabbTree`) as a visual without items does: the index answers with each child and where it is
among the children, and the items painted after that child, down to the child the index
answered with before, are tested ahead of it. A holder of 32 items and more keeps the
bounds of every 32 items that follow each other (`DrawItemList::chunk_bounds`), calculated
when a hit test first asks for them and again for a chunk after one of its items changed
(a drawing, an offset, a clip) or the list changed from that chunk on; a test passes over
the chunks whose bounds the input misses. A list of fewer items has no such bounds, and
none is kept for a holder that was never hit tested.

**A holder that is drawn again.** Upstream lists the child composition visuals of every
visual that was drawn again in a pass, which is a walk over the children of that visual. The
walk of a holder goes down through every element without a composition visual to the nearest
ones that have one: the root of the `width` scene, drawn again every frame, walked the 1,200
elements below it every frame to make the lists it had (0.127 ms of UI time a frame
where the base has 0.074 ms). A visual with a composition visual now remembers that
its lists are those of the tree below it (a bit of the state a visual has for section 9.41;
a visual is no larger), and a pass does not list it again when it was only drawn again
(0.064 ms). What makes it forget:

- the renderer is told that its children changed (`IRenderer::recalculate_children`: a
  child attached, the Z order of a child, a visual below without a composition visual that
  gained, lost or moved a child);
- an item of it came, left, was released or stopped being drawn, or a visual below it got a
  composition visual;
- its own visual children changed (a child removed or moved, which upstream leaves to the
  listing of a visual that is drawn again);
- it left its tree.

A debug build lists it all the same and fails when a list changed (the child visuals, the
items, the positions of the child visuals among the items), so every test that runs a pass
of the renderer checks the rule; the counter `composition children listed` counts the
listings, and `composition_work_of_a_holder_that_is_drawn_again` asserts them for a holder
drawn again, for each of the changes above and for the passes after each.

The two start scenes, before (section 9.41, the base of the gate) and after, the medians
of the gate (5 rounds that alternate the two builds; Apple M3 Pro, release
build; the counts and the live heap are from the build with counters):

| The tiles start (352,187 elements) | Section 9.41 | Drawing items | Change |
|---|---:|---:|---:|
| Composition visuals made | 234,791 | 58,699 | -75.0 % |
| Drawing items | 0 | 176,092 |  |
| Objects in the first batch | 3,228,373 | 1,760,940 | -45.5 % |
| Build (ms) | 423.2 | 425.0 | +0.4 % |
| Show: attach, styles, layout (ms) | 644.2 | 646.4 | +0.3 % |
| First frame, UI thread (ms) | 421.5 | 370.6 | -12.1 % |
| First frame, render thread (ms) | 581.8 | 470.4 | -19.2 % |
| Show to first frame (ms) | 932.6 | 767.7 | -17.7 % |
| Start (ms) | 2158.1 | 1981.6 | -8.2 % |
| Memory of the first frame (MB) | 1017.5 | 594.4 | -41.6 % |
| Memory of the start (MB) | 2434.9 | 1974.3 | -18.9 % |
| Live heap after the first frame (MB) | 2098.4 | 1803.0 | -14.1 % |

| The controls start (24,017 visuals) | Section 9.41 | Drawing items | Change |
|---|---:|---:|---:|
| Composition visuals made | 14,811 | 9,073 | -38.7 % |
| Drawing items | 0 | 5,738 |  |
| Objects in the first batch | 171,926 | 123,487 | -28.2 % |
| Build (ms) | 3.5 | 3.4 | -1.4 % |
| Show: attach, styles, layout (ms) | 225.1 | 227.0 | +0.9 % |
| First frame, UI thread (ms) | 32.1 | 30.7 | -4.1 % |
| First frame, render thread (ms) | 20.0 | 17.4 | -13.3 % |
| Show to first frame (ms) | 48.0 | 44.3 | -7.8 % |
| Start (ms) | 292.6 | 290.4 | -0.8 % |
| Memory of the first frame (MB) | 90.5 | 77.6 | -14.3 % |
| Memory of the start (MB) | 322.5 | 309.6 | -4.0 % |
| Live heap after the first frame (MB) | 283.3 | 272.5 | -3.8 % |

**What the first gate run measured.** The first run of the gate for this change reported the
build of the `list` scene 67 % slower and the wall time of a frame of `list` and `width` 5 to
6 % slower. Neither is a cost of the change, and the gate measures both differently now
(section 8.1):

- The scenes of the frames ran in one process, and `list` was built after six others. With
  fewer composition objects the scenes before it left other blocks free, and its build moved
  from 1.6 to 2.7 ms; in processes of their own the two sides build it in 1.19 and 1.10 ms.
  Every test of the frame benchmarks now runs in a process of its own.
- The loop of the benchmark does not wait for a display. The clock of the UI thread goes on
  when the render thread has accepted a batch, and a commit waits until the batch before it
  is processed (as upstream), so a frame of the clock that starts in between commits
  nothing (section 9.46 moved the commit to the acceptance too, and no frame of the clock
  commits nothing since). With the batch of a thousand visuals of these two scenes the base presented 226
  to 228 of its 240 frames; with the batch of one holder the candidate presents 237 to 240.
  The base was faster by the frames it did not draw: for a frame the surface received the
  two are within 2 % (`width` 3.72 and 3.73 ms, `list` 3.57 and 3.51 ms; 6,000 frames of
  `width`: 3.906 and 3.859 ms). The gate now compares the render thread and wall time for a
  frame the surface received. The scenes whose render thread is slower than their UI thread
  present every second or third frame of the clock on both sides (`lines`, `moves` and
  `items` 120 of 240, `text` 160), so their render and wall times in the tables of the gate
  are from here on two and one and a half times those of the sections before.

What it costs, and what it does not:

- **A holder lists its items again when the tree below it changes** (an element added,
  removed or moved, an element that starts or stops drawing, an item that becomes a
  visual), and not when it is only drawn again: the walk is over the elements below it
  down to the nearest composition visuals, and the difference to the list the server has
  is sent as one range. A holder of thousands of items of which a few come and leave every
  frame pays the walk every frame (the `items` scene measures it); the positions of the
  child visuals are sent whole when they change.
- **The items of a chunk that the input meets are tested one by one**, from the last: a
  holder of thousands of items that lie over each other tests them all, as a visual does
  the children whose bounds overlap. The bounds of a drawing are calculated from its
  recording for a geometry test and for the bounds of its chunk.
- **`composition_visual()` of an element that is an item makes its visual**, as for an
  element that had none (section 9.41). Code that walks the composition tree finds the
  holder where it found a visual of each element; the element says which with
  `has_composition_visual` and `has_composition_item`.
- **A custom extension of a draw-list visual** whose server content draws the render data
  of the visual itself shows no items unless both sides say so
  (`holds_drawing_items`, and `IServerVisualContent::draw_items` on the render thread).
- **Sizes.** An item is 72 bytes on the UI thread (a block of 96) and 120 on the render
  thread (a block of 144), where the two visuals were in blocks of 512 and 640 bytes
  with their handles and lists around them (`object_size_tests`). The list of a holder
  is made with its first item.
- **Tests:** `compositor_tests` covers an element that draws as an item, the clip of an
  item, the paint and hit order of items and child visuals, a geometry that meets and
  misses the bounds of items, items among indexed child visuals, the bounds of the chunks
  of a long list of items and what makes them stale, items that follow their elements and the elements above
  them, an item that moves to the visual an element above it gets, an item that becomes
  a visual with its drawing, an item kept while its element is out of the tree, the
  dirty rectangles of changed and removed items, the items drawn in a dirty area and a
  bitmap cache above an item that changes; the counter checks `composition_work` count
  the items recorded and drawn and the listings of a holder; the frame scene `items` (section 8.1) measures a holder
  of 6,000 items of which some are drawn anew, some move and some leave the tree and
  come back every frame.
### 9.43 The binding of a setter is instanced when its value is first asked for

A setter whose value is a binding (a `{DynamicResource}`, a `{Binding}`, a
`{TemplateBinding}` in a style) gave the frame of its style instance a binding
expression as the entry of its property, as upstream does: the expression was created
and attached when the style was attached, and started when the store first asked the
entry for a value. Most of them are never asked. A style that is not active (a
`:pointerover` or `:pressed` style of a control nobody points at) is not evaluated,
and neither is a setter below the effective value (a local value, a style later in the
order, a control theme under a style). In the start of the controls scene
45,198 of the 120,487 binding expressions that were created were never
started, every one of them the dynamic resource of a setter, and the expression is the
largest object a style attach creates: a block of 512 bytes, about 23 MB (45,198 blocks of 512 bytes) of live
heap at the first frame for expressions that did nothing.

The entry of such a setter is now a `SetterBindingEntry`: the binding, the property,
the owner and the priority of the frame, 64 bytes (a block of 80). It makes the
expression from the binding and attaches it the first time the store asks it for a
value (`has_value`, `try_get_value`, `get_value_boxed`) or for the expression itself
(`BindingOperations::get_binding_expression_base` of a property whose value comes from
the setter), and from then on answers with the expression.

- **The entry stays the entry.** The store compares entries by identity (the entry of
  an effective value, the order of two entries of one priority), so the record is the
  entry of the frame before and after the expression exists, and it is the sink of its
  expression: a change of the expression reaches the store as a change of the record
  (`ValueStore::on_entry_changed`, which `on_expression_changed` now calls for an
  expression that is its own entry).
- **What is asked of an expression that was never started** is its property and to stop
  (`unsubscribe`, when the style is deactivated or detached). The record answers both
  without an expression.
- **An inactive frame instances nothing.** `get_expression` asks the entries of the
  active frames only, as the evaluation of the effective value does.
- **A direct property** has no value entries; its setter binds as before.

What does not change: when a binding of a setter is started (when its value is first
evaluated), stopped (when the style is deactivated or detached, or the value is no
longer the effective one) and started again, the priority its value has, the expression
`get_binding_expression_base` answers with, and data validation.

The start of the controls scene, before (main, the base of the gate) and after; the
medians of the gate (5 rounds that alternate the two builds; Apple M3 Pro, release
build), and the counts and the live heap from one run of each with counters:

| `startup/controls` | Before | After | Change |
|---|---:|---:|---:|
| Show | 225.7 ms | 223.3 ms | -1.0 % |
| Start (to the first frame) | 292.4 ms | 289.9 ms | -0.8 % |
| Memory of the show | 228.3 MB | 210.7 MB | -7.7 % |
| Memory of the start | 329.6 MB | 312.5 MB | -5.2 % |
| Live heap the show leaves (counters) | 189.1 MB | 174.4 MB | -7.8 % |

| Counted in the start of the controls scene | Before | After |
|---|---:|---:|
| Binding expressions created | 120,487 | 75,289 |
| Binding expressions started | 75,289 | 75,289 |
| Dynamic resource expressions created | 69,239 | 24,041 |
| Dynamic resource expressions started | 24,041 | 24,041 |
| Setter binding entries created | | 60,816 |

The time hardly moves: an expression that is never started costs its allocation and its
attach, and the time of the show is in the expressions that start (the resource lookup
of each, its subscriptions) and in the rest of the styling. The other scenes of the gate
do not change beyond their tolerances (`startup/tiles` has no styles with bindings).

- **Tests:** `binding_setter_tests`: a setter below the effective value is not
  instanced, also after the style is detached; a setter of an inactive style is
  instanced once when the style becomes active and keeps its expression while the
  style goes inactive and active again; a setter below a local value is instanced when
  the local value is cleared; the value follows its source and replaces a current
  value; the expression of the property is the expression of the entry; the size of
  the record. The counter check `setter_binding_work_of_styles_that_are_not_evaluated` asserts the expressions created and
  started in the start of the controls scene.

### 9.44 A dynamic resource does not look up again for a change it has seen

A dynamic resource follows the resources and the theme variant of its host: it subscribes
to both and looks its resource up again for every notification. When an element is
attached to a tree its dynamic resources were updated twice there. Setting the parent sets
the inheritance parent first, and the theme variant the element inherits from it makes
each of its dynamic resources look up (with the new styling parent, since the walk of a
lookup goes up the inheritance parents); then the attachment applies the styles of the
element, whose setters start their dynamic resources, and makes a notification of changed
resources, which makes every dynamic resource of the element look up again. The second
lookup sees the tree the first saw and publishes the value the first published.

- **The notification of an attachment is numbered when the element gets its parent.**
  `set_parent` makes it (`ResourcesChangedEventArgs::create`) before it sets the
  inheritance parent, and every element of the attached subtree receives that one
  notification (`LogicalTreeAttachmentEventArgs` carries it to the elements below and to
  the template children). Each element made its own, after its styles were applied.
- **A dynamic resource remembers when it looked up.** `DynamicResourceExpression` takes
  the last sequence number of the notifications
  (`ResourcesChangedEventArgs::last_sequence_number`) before each lookup and does not
  look up again for a notification that is not newer
  (`ResourcesChangedEventArgs::is_newer_than`).

Why it is correct: every notification of the framework is made after the change it
describes, as upstream's is (a dictionary that is changed, a dictionary or a style that
gets or loses its owner, the accent or the density of a theme, an element that gets or
loses its parent, the application forwarding its own). A lookup made after the
notification was numbered was made after the change, and saw it. The number is taken
before the lookup, so a change notified while the lookup runs is newer. Arguments that
`create` did not number (the default) are newer than any moment.

The start of the controls scene and the `list` scene, before (section 9.43, the base of the
gate) and after; the medians of the gate (5 rounds that alternate the two builds; Apple M3
Pro, release build), and the counts from one run of each build with counters:

| Scene | Before | After | Change |
|---|---:|---:|---:|
| `startup/controls` show | 223.7 ms | 216.8 ms | -3.1 % |
| `startup/controls` start (to the first frame) | 292.1 ms | 281.9 ms | -3.5 % |
| `frames/list` show | 2.79 ms | 2.00 ms | -28.2 % |
| `frames/list` start | 4.02 ms | 3.11 ms | -22.7 % |

| Counted in the start of the controls scene | Before | After |
|---|---:|---:|
| Resource lookups | 79,670 | 56,059 |
| Resource hosts probed | 1,127,451 | 778,141 |
| Lookups of dynamic resources | 56,853 | 33,242 |
| Notifications already seen | | 23,611 |
| Binding values published | 112,904 | 89,293 |
| Property changes raised | 426,905 | 426,905 |

The property changes are the same: the lookups that are left out published the value the
property had. The memory of the starts does not change.

The framework benchmark `styling_subsystem::DynamicResources` guards it: a section of 1,000
texts whose tags are a dynamic resource of the root, in a theme variant scope, detached and
attached again (the gate, base section 9.43, 5 rounds):

| `styling_subsystem::DynamicResources` | Before | After | Change |
|---|---:|---:|---:|
| `reattach` | 1.862 ms | 1.693 ms | -9.1 % |
| `detach` | 1.470 ms | 1.377 ms | -6.3 % |
| `reattach_with_inactive_setters` (four dynamic-resource setters of a style that does not match yet) | 2.331 ms | 2.127 ms | -8.8 % |

- **Tests:** `resource_tests::a_notification_is_newer_than_the_moments_before_it_was_made`;
  `dynamic_resource_expression_tests::attachment` attaches a group of elements with
  dynamic resources to a root, with and without a theme variant to inherit, and checks
  the values after the attachment, a later change and the detachment; with the counters
  it asserts one lookup for each resource in the attachment.

### 9.45 A template binding is told of its templated parent by the store of its target

A template binding reads a property of the templated parent of its target. To see the
templated parent change, upstream's expression subscribes to every property change of its
target, and so did this one: a handler (a closure in a block of its own) on the handler list
of the target for each template binding, called for every property change of the target to
compare the property with `TemplatedParent`. An element of a control template has several
template bindings (a border of a button binds its background, its border brush and
thickness, its corner radius and its padding), and its properties change many times while the
template is applied and laid out. The start of the controls scene has 45,214 template
bindings.

- **The store tells them.** `StyledElement::set_templated_parent` asks the value store of the
  element to tell its binding expressions (`ValueStore::templated_parent_changed`): the local
  value bindings, and the entries of the frames the element does not share. A template
  binding that runs reads the new templated parent, subscribes to it and publishes, as it did
  in its handler. A setter entry of a style (section 9.43) tells the expression it made, and a
  multi-binding the expressions of its bindings, which have its target and are no entries of
  the store.
- **A template binding that writes to the source** (`TwoWay`, `OneWayToSource`) still
  subscribes to the property changes of its target, for its target property.

The store is told before the property change of `TemplatedParent` is raised, where the
handler ran with the other handlers of the target: the values the template bindings publish
are in place when the handlers of `TemplatedParent` run.

The start of the controls scene, before (section 9.44, the base of the gate) and after; the
medians of the gate (5 rounds that alternate the two builds; Apple M3 Pro, release build):

| `startup/controls` | Before | After | Change |
|---|---:|---:|---:|
| Show | 219.8 ms | 221.3 ms | +0.7 % |
| Start (to the first frame) | 286.3 ms | 288.5 ms | +0.8 % |
| Memory of the show | 210.8 MB | 207.1 MB | -1.8 % |
| Memory of the start | 312.3 MB | 308.9 MB | -1.1 % |

The time does not change beyond the noise (an earlier run of the gate measured -0.8 %): the
handlers it removes were short calls, and the work of a template binding is the one value it
publishes when its templated parent is set (section 9.43, the profile). What it removes is the
handler block of each template binding and the entries on the handler lists of its target,
3.4 MB in the start of the controls scene.

- **Tests:** `binding_model_tests::template_binding_follows_the_templated_parent_without_observing_its_target`
  (a template binding follows a templated parent set, replaced and cleared, with no handler
  on its target, and a two-way one with one);
  `a_template_binding_of_a_style_setter_follows_the_templated_parent`.

### 9.46 A commit is asked for when the batch before it is accepted: one render pass for a picture

Section 9.33 let the media context start its next render pass when the render thread accepts
a batch (takes it from the queue), not when it has processed it. The compositor kept
upstream's rule for the other half: a change made while a batch is in flight asks the
scheduler for a commit only once that batch is processed
(`Compositor::request_composition_batch_commit_async`). The two no longer met. The pass that
acceptance starts runs the animation frame callbacks and the layout while the render thread
is still reading the batch; the first change of that pass finds the batch in flight and
defers its request; the pass reaches its commit step with no commit asked for and ends. The
request arrives when the batch is processed, and a second pass, with a second run of the
animation frame callbacks and a second layout, commits what the first one changed.

Every picture of an animated screen therefore cost two render passes. The gauntlet at tier
16 ran its animation frame callback sixty times a second and the compositor committed
thirty batches; at tier 12 it was 120 callbacks for 60 batches. `PERF fps` counts callbacks,
which is why the tables of section 9.33 read sixty. The harness of the benchmark, which
counts presented frames from outside, and the frame gate, whose `GATE` lines said
`"frames":240` and `"rendered":120`, both had it; the gate compared the UI thread time for a
frame of the clock, so two half-empty frames read as one cheap one.

**The change.** The request for a commit is held back until the batch before it is
accepted, the signal the media context starts its pass on, and is made at once when it
already is. The compositor reads the completion itself (`is_completed`) instead of relying
on a continuation having run, so the order in which the continuations of a batch run does
not decide which pass commits. One batch at most is still in flight beside the one being
prepared (the commit itself waits for the acceptance in `MediaContext::commit_compositor`),
and what observes the effects of a batch still waits for `processed` or `rendered`.

What it measures (M3 Pro, 60 Hz, the harness of the benchmark with FerroUI and the comparison in
the same run, first and second launch; the machine was not quiet, so the figures compare
the columns and are not calibrated; the column after also has the balanced bands of the
Skia layer):

| Scene | FerroUI before | FerroUI after | The comparison |
|---|---|---|---|
| gauntlet, tier 16, frames per second | 21.8 to 22.8 / 27.5 to 29.1 | 37.1 / 47.1 | 55.5 / 58.1 |
| gauntlet, tier 16, processor time for a frame | 61 to 69 ms | 51.3 to 51.5 ms | 20.4 to 20.5 ms |
| patchwork, tier 17, frames per second | 33.1 to 36.7 / 42.6 to 46.2 | 38.1 / 48.2 | 28.2 / 30.0 |
| patchwork, tier 12, frames per second | 48.3 / 57.2 | 48.7 / 57.3 | 55.7 / 57.5 |

Run alone, the gauntlet at tier 16 commits 44 to 48 batches a second for as many callbacks
(30 for 60 before), and at tier 12 sixty for sixty (60 for 120): the UI thread does half the
work for the same pictures. The frame gate's gauntlet (raster Skia, no display) receives 240
of 240 frames where it received 120, at 14.3 ms of UI thread time for a frame received
where it was 20.4, and 34.2 ms of wall time where it was 37.0.

The gauntlet at tier 16 is not at the rate of the display yet. A frame costs the UI thread
about 15 ms (the recording of the render data 7.4 ms, layout 6.9 ms), which leaves no room
in a refresh interval beside the wait for the acceptance, and the render thread waits about
9 ms of a frame for a drawable of the layer.

- **Tests:** `render_thread_tests::a_commit_is_asked_for_at_once_when_the_batch_before_is_accepted`
  (the render thread is held between the acceptance and the processing of a batch: a change
  made then reaches the scheduler at once; it failed before the change) and
  `a_commit_asked_for_before_the_batch_before_is_accepted_waits_for_the_acceptance`.
- **Gate:** the frame gate fails a scenario whose surface receives fewer than nine in ten of
  its frames, and `scripts/perf/gate.py` compares the UI thread time, as the render thread and
  wall time, for a frame the surface received.

### 9.47 Where an item is, is found once for the visuals of a pass

A visual without a composition visual has what it draws shown as an item of the nearest
visual above it that has one (section 9.42), at the sum of the positions of the visuals in
between (section 9.41). Both were found by a walk up the visual parents: one for the visual
that shows the item, one for the offset, for every visual a pass recorded; and one more for
every composition visual and item below a visual that moved, each child walking up through
the parent that had just been walked. The visuals of a screen are mostly below the same few
visuals and deep (about 25 visuals between a row of the gauntlet and the composition visual
that shows it), so the walks were a quarter of the commit: at tier 16, of 1,293 samples
under `Compositor::commit`, 308 were in `composition_offset` itself and 185 in
`nearest_composition_ancestor` itself.

**The change.**

- *Recording.* The renderer keeps, for the length of an update pass, where each visual
  without a composition visual is in the visual that shows it (`CompositionItemPlacements`:
  the address of the visual, the showing visual, the origin). A recorded visual asks for its
  parent's entry; a parent without one asks its own parent and adds its position, so the
  walk is made once for each visual on the way and ends at the first one already known. The
  entries are kept only while nothing that decides them changes: a counter of the bounds of
  visuals and a counter of the composition visuals that come, go, attach or detach are
  compared at every use, and the entries are dropped at the end of the pass, so none
  outlives a visual. What the first walk finds stays a list, and goes into the map when a
  second walk begins: where all visuals of a pass have one parent, nothing is put into the
  map or searched for.
- *Moving.* The walk down the visuals below a visual that moved carries the origin with it
  (`synchronize_composition_offsets_below`), so a child adds its position to what it is
  given. A visual whose position alone changed takes its own origin from the entries of the
  pass (`move_composition_offsets_below`, `synchronize_composition_item`).

The offsets written are the same ones: in a debug build every placement taken from the
entries and every origin carried down is compared with the walk up it replaces
(`debug_assert!` in `composition_item_placement`, `synchronize_composition_offset` and
`move_composition_offsets_below`), under every test of the crate.

What it measures (M3 Pro, 60 Hz, the harness of the benchmark, the two binaries run in
turn, first and second launch; the comparison from the run of section 9.46):

| Gauntlet, tier 16 | Before | After | The comparison |
|---|---|---|---|
| frames per second | 39.2 to 40.0 / 48.1 to 48.7 | 42.6 to 42.8 / 53.8 to 54.3 | 55.5 / 58.1 |
| processor time for a frame | 49.2 to 51.5 / 47.7 to 50.6 ms | 46.9 to 48.4 / 47.0 to 47.3 ms | 20.4 to 20.5 ms |

- **Tests:** `compositor_tests::the_place_of_an_item_is_kept_for_the_visuals_above_it_until_one_of_them_changes`
  (the entries give the place a walk gives, follow a visual that moves, are dropped when a
  visual between gets a composition visual or leaves the tree, and none is left after the
  pass), and the assertions above under the tests of sections 9.41 and 9.42.
- **Not upstream:** upstream gives every visual a composition visual, whose offset is its
  position in its parent, and has no walk to shorten.

### 9.48 Children tables: the update pass and the render walk leave out children with nothing to do

A composition visual with many children (the items of a wall, the rows of a long list that
have visuals of their own) was walked child by child twice in every frame, as upstream
walks it. The update pass called `pre_subgraph` for every child and returned at once for
the ones without a flag; the render walk called `handle_pre_graph_transform_clip_opacity`
for every child and left the ones whose bounds do not meet the dirty region. Neither does
any work for such a child, but each reads the visual (the flags, the bounds, the
transform), and a visual is 640 bytes somewhere on the heap: with twenty thousand children
and one that changed, a frame brought twenty thousand visuals into the cache twice. On the
still wall of the frame gate (`wall/20`: 20 000 items, a few change in a frame) this was
most of the render thread's frame.

**The change.** A collection of 32 children or more (`TABLE_FROM`) keeps a table beside
the list of its children (`ChildrenTable` in `server_composition_visual_collection.rs`),
with a row for each child in the order of the children:

- whether the update pass has something to do in the child or below it (one byte);
- the bounds of the child's subtree in the space of the holder, its
  `transformed_sub_tree_bounds` (32 bytes; a child without bounds has bounds that meet
  nothing).

Each visual knows its place among the children (`index_in_parent`, 32 bits; the index of
the visual in the readback queue became 32 bits too, and the visual keeps its block of 640
bytes). The table is read from the children whenever the list is (`read_table`), and a
row is written from three places:

- `propagate_flags`, which every change of a visual ends in, marks the row of the visual
  and the row of each ancestor it gives a flag to;
- `post_subgraph` of the update pass clears the row of the visual it leaves and, when it
  computed bounds, writes them;
- nothing else: a write checks that the child is where it says in the list, and a child
  that is not ends the table until the list is read again, so that a table that is wrong
  is not used.

The walker has one more question for its visitor, asked at each step over the children of
a holder with a table: `next_child(holder, from, count)`, the next child to visit.

- The update pass answers with the next marked row (`next_dirty_child`). The bounds of
  the holder, which upstream unites child by child, are united from the rows when the
  holder computes its bounds (`bounds_of_children`): a pass over 32-byte rows that are
  next to each other, not over the visuals.
- The render walk answers with the next row whose bounds meet the clip of the walk
  (`next_child_in`). The clip of the walk is in the space of the world and the rows are in
  the space of the holder, so the clip is mapped into the holder's space, made larger by
  more than the arithmetic of the two directions can differ: the test leaves out only
  children that the exact test of the visual leaves out as well. A holder whose transform
  turns or skews, a render that stops at a visual and a visual drawn without its transform
  ask every child, as before. The drawing items of the holder that come before a child
  that is left out are drawn as they are before one that is visited, and the child counts
  as visited in the debug events.

One thing the exact test does had to be kept. A child with a clip of its own that lies
outside the clip of the walk gets the empty rectangle at the origin of the world as its
clip (`intersect_or_empty`), and bounds that lie around the origin of the world meet that
rectangle: such a child is entered, and what it draws is clipped away. The row test
therefore keeps the children whose bounds lie at or around the origin of the world, and
the exact test decides for them as before. It is one child in most scenes; taking the
visit away would change what the debug events count and is left for a change of its own.

In a debug build the update pass checks, for every child it leaves out, that the visual
has no flag: a flag set by a path that does not end in `propagate_flags` fails the tests
instead of leaving a visual stale.

**Other backends.** All of it is in `ferroui_base`, in the server side of the composition
that every rendering backend runs (Skia, Vello, ProGPU, the browser): no backend has
anything to implement, and the drawing contexts see the same calls in the same order for
the children that are drawn.

**Measured** with the local gate (nine rounds, the two sides alternately, the medians;
base `cc82b74b96`):

| Metric | Before | After | Change |
|---|---:|---:|---:|
| `wall/20` render thread, ms a frame | 4.682 | 1.670 | -64.3 % |
| `wall/20` wall time, ms a frame | 4.685 | 1.672 | -64.3 % |
| `wall/20` UI thread, ms a frame | 0.067 | 0.026 | -61.4 % |
| `wall/20+pointer` render thread, ms a frame | 4.804 | 1.738 | -63.8 % |
| `wall/20+pointer` wall time, ms a frame | 4.798 | 1.855 | -61.3 % |
| `wall/20+pointer` UI thread, ms a frame | 0.872 | 1.163 | +33.5 % |
| `frames/wall` render thread, ms a frame | 2.453 | 1.827 | -25.5 % |
| `frames/recolor` render thread, ms a frame | 2.880 | 2.370 | -17.7 % |
| `frames/pile` render thread, ms a frame | 1.701 | 1.520 | -10.7 % |
| `gauntlet/16` render thread, ms a frame | 34.293 | 34.411 | +0.3 % |
| `gauntlet/16` UI thread, ms a frame | 14.418 | 14.541 | +0.9 % |

The gauntlet has no holder of many child visuals whose children stand still (its rows are
drawing items of their lists), so it is unchanged, as are the other scenes of the gate.

The one metric that rose, the UI thread's time in `wall/20+pointer`, is the hit test of
the pointer, not the tables. With the pointer in the window every frame that was rendered
is followed by two hit tests on the UI thread (pointer-over and the tooltip), and a hit
test brings its index of the holder's children up to date whenever the render thread has
written a newer revision of the readback: a walk over every child of the holder
(`CompositionHitTestAabbTree::update_bucket`). Before, the render thread took 4.7 ms a
frame and the two hit tests of a frame saw one revision, so the second one found its index
up to date; now a frame takes 1.7 ms, the next revision is there between the two hit tests
of nearly half of the frames, and the second hit test walks the children again (in the
profile of the UI thread: 9 samples of 487 in the tooltip's hit test before, 501 of 1660
after). The frame gate runs frames as fast as they render; on a display the two hit tests
of a frame see one revision as before. The walk itself is the cost that should go (a hit
test index that hears which children were written, as the tables hear which children
changed), and that is the change after this one (section 9.49).

**Tests.** `many_children_are_updated_and_rendered_as_without_their_table`: holders of 36
to 400 children, clipped and not, scaled, mirrored and turned, through 160 frames of
random moves, visibility, backgrounds, opacity, added, removed and nested children and
moves of the holder, once with tables and once without (`set_without_children_tables`):
the invalidated rectangles, the visited and rendered visuals, the bounds of the holder and
every drawing call are the same frame by frame, and the run with tables left children out
of both passes. `one_child_that_changes_leaves_the_other_children_out_of_both_passes`: of
200 children, a frame without a change leaves nothing to visit, a change of one child
leaves 199 out of both passes, and a child moved over its neighbour leaves 199 out of the
update pass and 198 out of the render walk. `a_visual_of_the_server_fits_a_block_of_640_bytes`
keeps the size of the visual.

**Gate.** `wall/20` and `wall/20+pointer` of the frame gate (`scripts/perf/gate.py --only
gauntlet`) hold the render thread's time of a holder of 20 000 children with a few that
change.

### 9.49 The hit-test index hears which children the render thread wrote

A holder of 32 children or more answers a hit test from an index of its children
(`CompositionHitTestAabbTree`, as upstream has it: buckets of 32 children in the order of
the children, a tree of bounds in each). The bounds come from the readback of each child,
which the render thread writes and the UI thread reads at a revision (`ReadbackIndices`).
A bucket remembers the revision it was read at, and a hit test at a newer revision read
every child of every bucket it came to before it asked the tree: for a point over the
holder that is every child of the holder. A child whose readback was not written since
returns after comparing two revisions (section 9.6), but the comparison reads the visual,
and the walk is as long as the list of children whatever changed. On the still wall with
the pointer in the window (`wall/20+pointer`: 20 000 items, two hit tests after each
frame) this walk was the UI thread's frame, and it grew when the render thread became
faster (section 9.48).

**The change.** The readback pass says which readbacks it wrote, and the index reads
those.

- `ReadbackIndices` keeps a list of the readbacks written in the latest revisions
  (`Written`: pairs of the revision and the key of the readback, the oldest first). The
  key of a readback is its address: the UI visual and the server visual share one
  readback, and it stays where it is while either of them lives. The pass
  (`ServerCompositor::visual_readback_update_pass`) asks its write scope for the list
  (`ReadbackWriteScope::written`) and adds the key of each readback it writes, visual or
  snapshot, before the revision is published.
- The list is bounded. A pass that writes more than 1 024 readbacks
  (`WRITTEN_IN_A_REVISION`) lists none of them, and the list keeps at most 4 096 keys
  (`WRITTEN_KEPT`), dropping whole revisions from the old end. Both move the floor of the
  list, the revision from which it is complete, and a question about revisions before the
  floor (`written_between`) is answered with "not known".
- The index keeps its entries by the key of the child's readback, the revision it last
  heard at (`heard`) and the set of the children it has not settled: the ones whose
  entry was made without a readback (a child the render thread has not written yet, and
  one that a hit test passes through until it has a readback, section 9.41).
- At the start of a hit test of the holder the index hears (`hear_written`): it asks for
  the readbacks written after `heard` up to the revision of the hit test and reads those
  of them that are its children, and the children that are not settled. When the answer
  was complete and every child was where its entry says, each bucket that was current at
  `heard` is current at the revision of the hit test, without a walk.
- Anything else falls back to the walk, bucket by bucket as before: a list that does not
  reach back to `heard` (a pass that wrote more than the list takes, or a holder that was
  not hit-tested for many frames), a key whose child is no longer at its place, and a
  bucket that was not current at `heard`. A bucket that is made while the index is in use
  starts at `heard`, because each entry that comes to it is read as it comes or is not
  settled.

What a hit test finds is what the walk finds: the walk changes an entry only for a child
whose readback has a newer revision than the entry, a readback gets a newer revision only
in a pass, and every pass since `heard` is in the list or moved its floor. The statement
kept between hit tests is that a bucket whose revision is `heard` has every entry either
read at `heard` or later, or in the set of the children that are not settled.

**Other backends.** The list is in the readback bookkeeping of `ferroui_base` and the
index is on the UI side of the composition: every rendering backend (Skia, Vello, ProGPU,
the browser) runs the same readback pass, and none has anything to implement.

**Measured.** In the tests, the buckets walked by four hit tests a frame through random
frames (a frame in sixteen moves every child, the others add, remove, hide and move a
few), with the list and without:

| Children | Frames | Bucket walks without the list | With the list |
|---:|---:|---:|---:|
| 40 | 80 | 92 | 0 |
| 200 | 120 | 518 | 0 |
| 1 200 | 40 | 950 | 418 |

With 1 200 children the frames that move every child write more than the list takes, and
those are the walks that remain.

With the local gate (the two sides alternately, the medians; base `2cc3671f21`, the
children tables of section 9.48):

| Metric | Before | After | Change |
|---|---:|---:|---:|
| `wall/20+pointer` UI thread, ms a frame | 1.220 | 0.039 | -96.8 % |
| `wall/20+pointer` wall time, ms a frame | 1.902 | 1.633 | -14.1 % |
| `wall/20+pointer` render thread, ms a frame | 1.752 | 1.632 | -6.9 % |
| `frames/wall+pointer` UI thread, ms a frame | 0.092 | 0.028 | -69.1 % |
| `wall/20` UI thread, ms a frame | 0.027 | 0.024 | -9.4 % |
| `wall/20` render thread, ms a frame | 1.659 | 1.626 | -2.0 % |
| `gauntlet/16` UI thread, ms a frame | 14.614 | 14.469 | -1.0 % |
| `gauntlet/16` render thread, ms a frame | 34.331 | 34.166 | -0.5 % |

The UI thread's frame with the pointer in the window is now what it is without the
pointer, to a hundredth of a millisecond: the two hit tests of a frame read the few
children that were written. Against the commit before the children tables the same
metric went from 0.872 ms to 0.039 ms. None of the 121 metrics of the gate is over its
tolerance.

**Found on the way.** A child added to or removed from a holder has the UI side clear the
holder's composition children and add them all again
(`Visual::synchronize_composition_child_visuals`, as upstream does on any difference).
The index is emptied with the list, and the next readback pass writes every sibling: one
child added among 200 lists about 205 readbacks. The index handles it (the children come
back unsettled and are read once), but the cost is that of the whole list for one child,
on both threads. Making the synchronization insert and remove the children that differ
is a change of its own, to be measured on a list that grows and shrinks.

**Tests.** `the_readbacks_of_the_latest_revisions_are_listed`: what the list answers for
ranges of revisions, a pass over the limit, and the oldest revisions leaving at the bound.
`a_hit_test_index_that_hears_the_written_children_finds_what_one_that_reads_every_child_finds`:
40, 200 and 1 200 children through random frames (moves of every child, children added,
removed, hidden and resized, frames without a render), four hit tests a frame, once with
the list and once without (`HEARS_WRITTEN`): the same visuals in the same order every
time, and fewer walks with the list.
`a_child_that_changes_among_many_does_not_have_the_index_read_the_other_children`: of
2 000 children one moves in each of 20 frames; the hit tests find it at its new place and
the last child at its own, and no bucket is walked after the first hit test.

**Gate.** `wall/20+pointer` of the frame gate holds the UI thread's time of the hit tests
over a holder of 20 000 children.

### 9.50 Tried and left out: the drawings of items kept as pictures of the backend

The first of the changes of architecture that were proposed for the frame: what an item
draws is kept by the render thread in the form the backend draws it in, and drawn again
from that form while the item does not change, instead of its commands being walked in
every frame. The interface was there (`IDrawingContextImplWithFragments`, the fragments of
draw list visuals); the trial gave it to the items of a holder (section 9.42) and to Skia.
It is recorded here with what it measured. It is not merged: in the window it draws no
frame sooner and costs processor time. The code is on the branch `perf/skia-item-pictures`.

**What was tried.** The policy is in `ferroui_base` and the same for every backend:

- `FragmentKeeping` (`None`, `Each`, `Settled`), asked of the context by
  `IDrawingContextImplWithFragments::fragment_keeping`: whether the backend gains from a
  fragment at all, from one of every drawing, or only from one of a drawing that was drawn
  twice as it was. `DrawingContextProxy` forwards it.
- `KeptFragment` (`server_draw_items.rs`): the fragment of one item beside its commands,
  the frames it waited (`SETTLED_AFTER = 1`), and, for a backend that refused to draw the
  fragment again, how long before it is asked once more (doubling up to `LONGEST_WAIT = 64`
  frames), so that an item whose place changes by a fraction of a pixel in every frame is
  not recorded in every frame.
- Skia (`drawing_context_impl/fragments.rs`): a fragment is an `SkPicture` of the commands,
  recorded by a recorder of its own that starts with the matrix of the frame's canvas. It
  is drawn again in the state it was made in and with the matrix it was made with, or with
  that matrix moved by whole pixels when nothing in it was laid out in the pixels of the
  device (text placed on the pixel grid, hairlines). Skia answers `Settled` only for a
  context that records (the pipelined layer of a window, a picture render target) and
  `None` for a surface, where a picture is played back call by call.

**Measured** (M3 Pro, 60 Hz, `release`, the gauntlet benchmark in its window, 14 seconds a
run, two alternating rounds; main is 01e1c3f24, with sections 9.46 and 9.47 and the
balanced bands):

| | main | with kept pictures |
|---|---:|---:|
| gauntlet, tier 16, frames a second | 55.1, 55.2 | 53.1, 52.7 |
| gauntlet, tier 16, processor time of the run | 26.5 s, 30.0 s | 28.9 s, 31.6 s |
| still wall, tier 20, frames a second | 60.0, 60.0 | 60.0, 60.0 |
| still wall, tier 20, processor time of the run | 8.6 s, 9.2 s | 9.1 s, 9.4 s |
| gauntlet, tier 16, render thread drawing items (5 s sampled) | 621 ms | 722 ms |

Of the 722 ms, 42 are spent ending recordings. The window suite of the gate shows every one
of its five scenes at the display's 16.667 ms a frame on both sides. The headless gate
(raster surface, where no fragment is made) is unchanged: 121 metrics, none regressed.

**Why it gains nothing.** A picture of Skia is a list of operations, not pixels and not
commands of the graphics processor. Drawing a kept picture into the picture of the frame
saves recording the item's few operations (a rectangle, a run of glyphs) and costs a
reference to the picture with a save, a matrix and a restore around it, which is about the
same; when the frame's picture is played into the Graphite recorder, every operation of
the kept picture is drawn as if it had been recorded directly. What the render thread
spends on an item is spent after the recording, and a picture keeps none of it. On the
gauntlet most items change or move by fractions of a pixel in every frame, so pictures are
also made that are never drawn again. And at tier 16 the UI thread's pass, not the render
thread, bounds the frame rate (section 9.46), so even a saving there would not show as
frames.

**Other backends.** The policy is where a backend whose fragments hold more than a list of
operations finds it: an engine with a retained scene (ProGPU: the scene nodes and their
buffers of an item, drawn again by reference) or one whose scene is appended by copying an
encoding (Vello) would answer `Each` or `Settled` and implement `begin_fragment`,
`end_fragment` and `draw_fragment`; nothing in `KeptFragment` knows Skia. It is to be taken
from the branch with the first backend that measures a gain from it.

**What would keep work in Skia** is the pixels of a settled subtree in a texture. That is a
different trade: memory for every kept subtree, text that is no longer placed on the pixel
grid of the window when the subtree moves by a fraction of a pixel or is scaled, and a
texture to draw again whenever anything in the subtree changes. The scenes measured here do
not ask for it (the still wall is at the display's rate, the gauntlet changes everywhere),
so it is not proposed.

**Tests on the branch.** Six in `server_draw_items_tests.rs` (a context without fragments
draws the commands; a fragment with every drawing for `Each`; for `Settled` a fragment when
the drawing is drawn again; after a refusal a wait that doubles; a drawing the context
makes no fragment of is not asked for again) and nine in `fragment_tests.rs` (a fragment is
what its commands draw, also where the drawing moved to by whole pixels; it is refused
where the pixels would differ; one laid out in the pixels of the device stays where it is;
pushes left open or popped across the fragment are not kept; only a context that records
makes fragments).

### 9.51 A tick that only presents leaves its display frame open, and a stream that misses frames draws its layer before it waits for the target

At tier 16 of the gauntlet in a window the benchmark showed 55 frames a second on a display
of 60 (section 9.47), with no thread saturated: the UI thread's pass took 13.5 ms in the
median, the render thread's tick 12.4 ms. A trace of the render thread's ticks said where
the five frames went. (The trace, like the 55 frames a second, is of the benchmark built
with its counters, the feature `counters`, which the batch statistics need; the counting
costs the UI thread about a tenth of its time. Without it the same build shows 58 frames a
second; both builds are in the results below.)

| Of a second at tier 16 (before) | |
| --- | ---: |
| Ticks of the render timer | 59.9 |
| Ticks that applied a batch and drew it | 54.3 |
| Ticks that had no batch and presented the frame the layer held back | 5.6 |

| Of a tick that drew (median) | ms |
| --- | ---: |
| The batch is applied | 1.47 |
| The target is asked for its drawing context (`nextDrawable` of the Metal layer) | 6.89 |
| The frame is recorded into the layer | 3.84 |
| The frame before it is blitted and presented | 0.10 |

Two things follow from it.

- **A pass that ends just after the tick waits a display frame.** The UI thread's pass is
  as long as the display frame in one pass of ten (16.6 ms at the ninetieth percentile). Its
  batch then comes a moment after the tick. Section 9.33 gave such a batch a tick out of
  turn, but only after a tick that drew nothing at all; in a stream of a pipelined layer the
  tick the batch missed presented the frame the layer held back, counted as a tick that
  drew, and the batch waited for the next tick of the display: 16.7 ms in which the render
  thread had nothing to do.
- **More than half of a tick is a wait that comes first.** The window's layer hands out
  its next surface when the display has taken the one before it, and the render thread
  asked for it before it drew: the recording of the frame, which needs the surface for
  nothing (it goes into the layer of the target, and from there to the band threads),
  started seven milliseconds into the tick.

**The change.** Three rules, all of them in the compositor (`ferroui_base`); a backend
opts in with two methods.

1. *A tick that only presented leaves its display frame open.* A tick that applied no
   batch and drew no scene (it drew nothing, or it only presented the frame a layer held
   back: `ServerCompositionTarget::only_presented_held_frame`) notes itself in the queue
   (`BatchQueue::note_idle_tick`), and the first batch after it asks for a tick out of turn,
   as in section 9.33. A batch that came while such a tick presented is found by the note
   itself, which then returns `true`: the render thread asks its loop for the tick when
   the one it is in ends (`ServerCompositor::take_late_batch_tick_request`,
   `RenderThreadLoopTask::render`). One tick out of turn at most answers one such tick, as
   before.
2. *The layer is drawn before the target is asked for its context.* Where the render
   target says a frame may be prepared before its context exists
   (`IRenderTarget::prepare_frame_ahead`) and the layer of the target says it is drawn
   apart from the target (`IDrawingContextLayerImpl::draws_ahead_of_target`),
   `ServerCompositionTarget::render_frame` draws the tree into the layer first and asks the
   target for its context afterwards, to blit and present. The wait for the surface comes
   after the work, and the threads that play the frame work during it.
3. *A frame drawn into a layer that held nothing is not presented by its tick.* Such a
   layer holds the new frame back (section 9.33), so a blit would show the frame the
   window already shows. The tick ends without asking the target for anything: no wait for
   a surface, no present. The target remembers that its layer holds a frame the window has
   not seen (`layer_unpresented`), and the next tick presents it, with the next frame
   drawn before it when there is one.

Rule 1 alone gained nothing (54.5 and 54.6 frames a second before, 53.0 and 54.0 with it):
the tick out of turn still began with the wait for a surface, and ended where the tick of
the display would have. With rules 2 and 3 the tick out of turn records the late frame at
once, the tick of the display that follows presents it, and the stream is back in step.

**Only a stream that misses frames is drawn ahead.** Drawn ahead in every tick, tier 12
(which holds 60 frames a second either way) cost 10 to 19 per cent more processor time
(in the build with counters): 13.0 and 11.9 s of thread time in twelve seconds before, 14.0
and 14.2 s after, on every thread, the UI thread most (4.2 s to 5.0 s). The work is the same, and so is the number of
ticks (120 ticks in two seconds, each with a batch, none out of turn); what changed is
when the render thread records. Asking for the surface first, it waits while the UI thread
is in the first half of its pass and records in the second; drawing first, it records
while the UI thread builds the next frame. The likely cause, not proven, is that the two
threads then slow each other down: they allocate and release the same kind of small blocks
and read and write the reference counts of the same shared values, and the profile shows
the added time spread over all of that, with no single place. So the compositor draws
layers ahead only while the stream
of batches misses display frames (`ServerCompositor::draws_layers_ahead`): for 120 ticks
(`DRAW_AHEAD_TICKS`) after a tick that had no batch and presented the frame a layer held
back, which is the mark of a missed frame in such a stream. A stream that keeps the rhythm
of the display is drawn as before, and costs what it did.

**Measured** in the window of the benchmark on a display of 60 Hz, base and candidate in
turn; the base is the main branch with sections 9.48 and 9.49 in it (frames a second,
and the processor time of all threads over the run):

| Scene | Before | After |
| --- | ---: | ---: |
| Gauntlet tier 16, frames a second | 58.4, 57.8, 57.6, 57.8 | 59.5, 59.5, 58.8, 59.4 |
| Gauntlet tier 16, thread time in 14 s | 27.6 s, 30.3 s | 28.4 s, 30.5 s |
| Gauntlet tier 14, frames a second | 60.0, 60.1 | 60.0, 60.0 |
| Gauntlet tier 14, thread time in 12 s | 18.1 s, 20.4 s | 18.2 s, 18.4 s |
| Gauntlet tier 12, frames a second | 60.0, 60.0 | 60.0, 60.0 |
| Gauntlet tier 12, thread time in 12 s | 11.4 s, 11.5 s | 11.5 s, 11.4 s |
| Still wall tier 20, frames a second | 60.0 | 60.1 |
| Still wall tier 20, thread time in 12 s | 4.5 s | 4.7 s |

Of the two display frames in sixty that tier 16 missed, the change gets back more than
one; the processor time for a frame stays what it was (0.034 s and 0.037 s before, 0.034 s
and 0.037 s after).

The same pair built with the counters of the benchmark, where the UI thread's pass is a
tenth longer and misses the tick more often, shows what the rules are worth to a stream
that is later still:

| Scene, built with counters | Before | After |
| --- | ---: | ---: |
| Gauntlet tier 16, frames a second | 55.9, 54.5 | 58.5, 58.4 |
| Gauntlet tier 16, thread time in 14 s | 27.2 s, 29.3 s | 28.7 s, 30.8 s |
| Gauntlet tier 14, frames a second | 59.8, 59.9 | 59.9, 60.0 |

**The local gate** (counters, the gauntlet and the frame scenes without a window, the
scenes in a window): 139 metrics, one over its tolerance, the still wall at tier 20 without
a window (4.46 ms a frame before, 4.72 ms after, +5.9 % against 5 %). That scene draws into
a framebuffer, with no layer that holds frames back, and none of the three rules applies
to it; its rounds spread from 4.26 ms to 5.25 ms. Run again alone, four rounds in turn, it
gave 5.15 to 5.77 ms before and 4.48 to 5.41 ms after: the noise of the machine. The
gauntlet at tier 16 without a window is where it was (33.45 ms and 33.25 ms a frame).

**What stays as it was.** The frames are presented in the order they were drawn, each one
once. A frame of a layer that holds frames back is presented one tick after it was drawn,
as before; a batch is reported as rendered at the end of the tick that presents its frame
(section 9.33). A target that is not ready when a frame was drawn ahead keeps the frame in
its layer and presents it with the first tick that has the target. A layer that does not
answer `draws_ahead_of_target`, a target with overlays (the frame-rate and dirty-rectangle
overlays are drawn over the layer on the target), a compositor without a render thread and
a synchronous render are untouched: the frame is drawn inside the context of the target.

**In the Skia backend** `SkiaGpuRenderTarget::prepare_frame_ahead` sets the text rendering
of the frame, which is all its context did for the layer, and only a pipelined layer
(`PipelinedLayerSurface` while its policy pipelines) answers `draws_ahead_of_target`: its
frame is a picture for the band threads, and nothing of it touches the surface of the
window. A layer drawn directly keeps the order it had; its drawing and the blit share the
recorder of the context and one flush.

**Other backends.** Nothing in the three rules or in the condition knows Skia. Every
backend that presents through a queue of surfaces has the same wait in the same place:
`get_current_texture` of a wgpu surface (Vello, ProGPU), `vkAcquireNextImageKHR` of a
Vulkan swapchain, `eglSwapBuffers` behind a throttled buffer queue. A backend opts in with
the two methods when its layer is a target of its own that can be drawn, or recorded,
without the surface of the window: a retained scene that is encoded before the surface
texture is acquired (Vello encodes its scene on the processor, ProGPU builds its frame
graph), or an offscreen texture. `prepare_frame_ahead` is where it does what its drawing
context would have done for the layer before the first draw; a layer that also holds
frames back (`has_pending_frame`) gets rule 3 with it. The policy, the bookkeeping of
what is presented and the notifications stay in `ferroui_base`.

**Not upstream.** Upstream's target asks for its drawing context and draws inside it, in
every frame; `DEVIATIONS.md` has the rows.

**Tests.** `compositor_tests.rs`: a frame drawn into a layer that holds nothing asks
nothing of the target, and the next tick presents it; a layer drawn ahead is drawn before
the target is asked for a context; a layer is drawn ahead only while the batches miss
display frames, and for `DRAW_AHEAD_TICKS` ticks; a layer that does not ask is drawn inside
the context of the target; a frame drawn ahead is presented once a target that was not
ready is. `render_thread_tests.rs`: a batch that follows a tick that only presented asks
for a frame out of turn, and so does one that comes while such a tick presents.
`pipelined_frames.rs` (Metal): only a layer that hands its frames to threads is drawn
ahead of its target.

### 9.52 A frame that takes longer than a pause is not a pause

The benchmark measures ten seconds from the launch, so the first seconds of a scene count
as much as the rest. Frames a second in each second of the patchwork scene in a window, on
a display of 60 Hz, before this section and the next:

| Scene | 1st | 2nd | 3rd | 4th | 5th | 6th | 7th |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Patchwork tier 17 | 26.0 | 32.8 | 48.6 | 60.0 | 60.0 | 60.0 | 60.0 |
| Patchwork tier 20 | 11.8 | 11.6 | 11.7 | 12.6 | 10.5 | 15.7 | 37.7 |

Tier 20 is a scene the adaptive layer of section 9.33 is made for: its frames cost the
render thread several display frames each. The layer drew them directly for six seconds
all the same. The policy starts over after a pause (`STREAM_GAP`, 100 ms), and it took the
time between the beginnings of two frames for the pause. The frames of those seconds took
around a tenth of a second each; every one that took longer was a pause, the count of late
frames began again, and four late frames in a row came together only by chance.

**The change.** A pause is the time between the beginnings of two frames that the first
of them did not cost (`PipelinePolicy::frame_begins`: the period less the cost of the
frame before it, compared with `STREAM_GAP`). Frames that each take longer than the gap,
one after the other, are a stream, and the layer pipelines after four of them. A frame
whose cost is not known counts with its whole period, as before, and so does every frame
of a stream of light frames: the rule is the old one wherever a frame costs less than the
gap.

**Measured**, with this rule alone (two runs; the rule of the next section is not in):

| Scene | 1st | 2nd | 3rd | 4th | 5th | 6th | 7th |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Patchwork tier 17 | 26.2 | 32.5 | 48.9 | 60.0 | 60.0 | 59.9 | 60.0 |
| Patchwork tier 20 | 14.4 | 19.4 | 20.0 | 22.7 | 37.9 | 35.0 | 37.7 |
| Patchwork tier 20, second run | 14.0 | 19.9 | 19.8 | 21.0 | 38.4 | 36.7 | 38.0 |

Tier 20 pipelines from its fifth frame on and reaches its rate two seconds earlier; what
holds the first seconds at 20 is the subject of the next section. Tier 17, whose frames
are shorter than the gap, is where it was.

**Other backends.** The policy takes times and costs, and nothing of Skia but the option
that turns it off or on (`SkiaFramePipelining`). It lives with the one layer that
pipelines; a second backend whose layer hands its frames to threads takes it as it is,
and it moves to `ferroui_base` with that backend.

**Not upstream.** Upstream has no pipelined layer; the row of section 9.33 in
`DEVIATIONS.md` covers the policy.

**Tests.** `pipelined_layer.rs`: `frames_that_each_take_longer_than_a_pause_are_a_stream`
(frames of 118 ms every 120 ms pipeline with the fourth; the same frames with more than
the gap between the end of one and the beginning of the next never do), and
`a_pause_begins_a_new_stream_that_is_drawn_directly`, which now leaves the cost of the
frame out of its pause and checks a frame of unknown cost as well.

### 9.53 A visual invalidated with its layout alone is drawn again only when it draws something else

With the layer pipelined, the first seconds of the patchwork scene were still at half the
rate of the rest. A trace of the dirty rectangles said why: in the first eighty frames or
so, every frame drew the whole window again, 1280 by 820, where the frames after them draw
the cells that changed. A frame of the whole window costs about 2.4 times as much.

The rectangle was that of the root. While the data of the scene arrives, the desired size
of some element changes in almost every frame. `Layoutable::measure` invalidates the
measure of the parent of such an element, and so on up to the root, and an invalidated
measure invalidates the visual, as upstream does. The root is recorded again and draws what
it drew: its background. Section 9.14 does not send such a drawing again, but it has the
server draw the area of the visual again, because an invalidation can come from something
the drawing does not contain. For the root, that area is the window.

**The change.** An invalidation says why it was made, and the renderer draws the area of
an unchanged drawing again only when the visual itself was invalidated.

- `Layoutable::invalidate_measure` and `invalidate_arrange` call
  `Visual::invalidate_visual_for_layout`, which marks the visual with
  `IRenderer::add_dirty_for_layout`. The default of that method is `add_dirty`: a renderer
  that does not know what a visual drew behaves as before.
- `CompositingRenderer` keeps one bit for a dirty visual, beside the bits of its sets in
  the word the visual already has (`VisualSets::REDRAW`; no list, and no memory for it).
  `add_dirty` sets it, `add_dirty_for_layout` does not, and a visual marked in both ways,
  in either order, has it. The bit goes with the dirty mark when the pass takes the visual.
- The update pass records every dirty visual again, as before. A drawing that is another
  one is sent, and its area drawn again, as before. A drawing that is the same
  (`RecordedDrawing::Same`) has its area drawn again when the bit is set, and nothing at
  all when it is not.

Nothing that changes what is on the screen relies on the layout invalidation. A visual
whose size changes in the arrange that follows is invalidated by the change of its bounds,
and one that only moves has the offset of its composition visual or item changed, with a
dirty mark of its own (section 9.13); a property that affects the rendering, an opacity
mask, an effect or a clip invalidates the visual itself; and a child that draws something
else is recorded and compared for itself. What is left for the layout invalidation is to
have the drawing recorded again, because the layout may have changed what the visual
draws, and that it still does.

**Measured** in the window of the benchmark on a display of 60 Hz, with this section, the
one before it and the one after it, frames a second in each second from the launch (two
runs a side):

| Scene | 1st | 2nd | 3rd | 4th | 5th | 6th | 7th |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Patchwork tier 17, before | 26.0 | 32.8 | 48.6 | 60.0 | 60.0 | 60.0 | 60.0 |
| Patchwork tier 17, before | 26.1 | 32.6 | 48.7 | 60.0 | 60.0 | 60.0 | 60.0 |
| Patchwork tier 17, after | 33.6 | 59.9 | 59.9 | 60.1 | 60.0 | 60.0 | 60.0 |
| Patchwork tier 17, after | 42.3 | 60.0 | 60.0 | 60.0 | 59.8 | 60.1 | 60.0 |
| Patchwork tier 20, before | 11.8 | 11.6 | 11.7 | 12.6 | 10.5 | 15.7 | 37.7 |
| Patchwork tier 20, after | 17.5 | 38.4 | 37.8 | 38.4 | 36.0 | 40.3 | 38.1 |
| Patchwork tier 20, after | 20.6 | 38.2 | 37.6 | 38.9 | 35.5 | 40.0 | 38.3 |

The gauntlet at tier 16 has no such seconds, and is where it was (measured with this
section and the one before it): 52.9, 48.4, 52.9, 52.9, 53.5 and 54.0 frames in the first
second of six runs before, 53.2, 51.4, 54.0, 53.6 and 53.6 in five runs after (and 33.0 in
one), 59 to 60 in every second after it on both sides.

The harness of the benchmark, ten seconds from the launch, first launch and second (frames
a second; the processor time of all threads for a frame; the 99th percentile of the frame
time), with the other framework of the benchmark from its run on the same machine:

| Scene | Before | After | The comparison |
| --- | ---: | ---: | ---: |
| Gauntlet tier 16, frames a second | 44.3, 55.4 | 43.3, 54.8 | 55.3, 58.2 |
| Gauntlet tier 16, processor ms a frame | 47.2, 46.0 | 47.2, 46.7 | |
| Gauntlet tier 16, 99th percentile, ms | 34.4, 33.5 | 34.1, 33.6 | |
| Patchwork tier 12, frames a second | 48.8, 57.4 | 48.2, 57.4 | 56.1, 57.3 |
| Patchwork tier 12, processor ms a frame | 23.6, 21.4 | 20.4, 21.0 | |
| Patchwork tier 12, 99th percentile, ms | 32.5, 20.0 | 33.4, 20.2 | |
| Patchwork tier 17, frames a second | 38.9, 48.3 | 44.6, 54.2 | 27.8, 29.2 |
| Patchwork tier 17, processor ms a frame | 57.9, 54.9 | 52.0, 50.9 | |
| Patchwork tier 17, 99th percentile, ms | 67.8, 51.2 | 34.2, 33.3 | |
| Patchwork tier 20, frames a second | 11.4, 17.5 | 25.8, 32.0 | 9.4, 10.2 |
| Patchwork tier 20, processor ms a frame | 123.3, 104.3 | 91.8, 87.4 | |
| Patchwork tier 20, 99th percentile, ms | 167.0, 166.9 | 66.5, 50.5 | |

The time to the first frame is what it was (2.0 s in a first launch, 0.5 to 0.8 s in a
second; 2.5 s and 1.3 s at tier 20 of the patchwork): what is left between the first
launch and the second is the first frame, not the frames after it.

**The frame scenes without a window** (the render thread, ms for a frame it drew; three
runs a side, in turn):

| Scene | Before | After |
| --- | ---: | ---: |
| `grow`: a still wall of 14,400 tiles beside a label whose size changes every frame | 80.2, 81.0, 80.0 | 1.76, 1.76, 1.76 |
| `width`: 300 cards in a panel whose width changes every frame | 3.77, 3.71, 3.94 | 3.40, 3.36, 3.31 |
| `width`: frames drawn of 240 | 240 | 12 |

`grow` is new with this section, and is what the first seconds of the patchwork were: a
change of a desired size that reaches the root. `width` lays its cards out again in every
frame, and they move only when a line of them wraps another way; the 228 frames in which
none moves are no longer drawn at all. Two other scenes, `text` and `list`, were slower
with this section alone, for what their dirty area had become; section 9.54 is about them.

**What stays as it was.** A visual invalidated itself has its area drawn again whatever
it draws, as section 9.14 says, also when its layout was invalidated in the same pass. A
drawing that is another one is sent and drawn. The layout pass, the order of its
invalidations and what `invalidate_measure` and `invalidate_arrange` do to the layout are
untouched; `invalidate_visual` is public and does what it did. A renderer other than the
compositing renderer gets `add_dirty` through the default.

**Other backends.** All of it is in `ferroui_base`: the invalidation, the bit and the
update pass. The dirty rectangles of a frame are made there for every backend, so Skia,
Vello and ProGPU draw the same smaller area, with no code of their own.

**Not upstream.** Upstream invalidates the visual from `InvalidateMeasure` and
`InvalidateArrange`, and its area is drawn again whatever it draws; `DEVIATIONS.md` has
the row.

**Tests.** `compositor_tests.rs`:
`a_visual_invalidated_with_its_layout_alone_is_drawn_again_only_when_it_draws_something_else`
(an item and a visual with a layer: the layout alone and the same drawing draw nothing; the
layout and the visual, in either order, draw its bounds; the request does not outlive the
pass; another drawing after a layout invalidation is drawn). `visual_tests.rs` of the
controls: `invalidating_the_layout_invalidates_the_visual_for_its_layout`. The frame gate
has the scene `grow`.

### 9.54 The dirty area of a frame is one rectangle where its rectangles fill their union, and the surface where it is all but the surface

Before section 9.53 a scene whose layout changed in every frame had the window for its
dirty area, by the root. With it, the area of such a frame is what the tracker makes of
the visuals that changed, and two frame scenes without a window were slower for it on the
render thread (ms a frame, three runs):

| Scene | Main | With section 9.53 alone |
| --- | ---: | ---: |
| `text` | 6.09 | 7.08, 7.04, 7.08 |
| `list` | 3.52 | 3.76, 3.77, 3.76 |

A trace of the rectangles of their frames said what the area had become.

- **`text`: eight rectangles that are nearly one.** The scene changes the text of 480
  tiles all over the window. The tracker of the default (`MultiDirtyRectTracker`, eight
  rectangles at most) ends with eight that cover 92 to 95 per cent of their union, and
  the union is 98 per cent of the surface. The frame draws almost all it drew before, but
  under a clip of a region where it had a clip of a rectangle, and every drawing of the
  frame is clipped against the region.
- **`list`: one rectangle that is all but the surface.** The list scrolls, and its
  rectangle is 99.3 per cent of the surface. A frame of the whole surface is cleared; a
  frame of less keeps what the frame before drew, and its clear is a drawing under the
  clip. The seven thousandths of the surface it did not draw cost more than they saved.

**The change.** The dirty area is made simple where it is made final for the frame
(`IDirtyRectTracker::finalize_frame`), in `ferroui_base`, with two rules
(`simplify_dirty_rects`, `surface_or_rect`):

1. *Rectangles that fill their union are replaced with it.* When the rectangles of the
   frame cover seven eighths of their union or more (`UNION_SHARE`; the area they cover,
   each point counted once), the frame draws the union. What it draws besides is a
   seventh of what it drew anyway at most, and its clip is a rectangle. The rectangles of
   `text` fill 0.92 to 0.95 of their union. Those of the `width` scene in the frames it
   draws, cards that moved in some lines of a panel, fill 0.81 of it and stay eight
   rectangles: there the region saves more than it costs.
2. *A rectangle that is all but the surface is replaced with the surface.* One rectangle
   that covers 96 per cent of the surface or more (`SURFACE_SHARE`) becomes the surface,
   and the frame is one of the whole surface for the tracker, the target and the backend:
   cleared whole, with no clip to draw under.

`MultiDirtyRectTracker` applies both, in that order, so that rectangles that fill a union
that is all but the surface become the surface; `SingleDirtyRectTracker`, the tracker of a
platform without regions, applies the second. `RegionDirtyRectTracker`, the exact region
an application asks for with `max_dirty_rects` of zero or less, is left as it is. The
area of a frame only grows by the rules, and never past the surface: what is drawn besides
shows what it showed.

**The backdrops.** A dirty rectangle that touches the area a backdrop reads is widened to
the whole of that area (`winui-materials.md`: a blurred backdrop drawn in part would mix
the new pixels with the old ones). The target
did that before the tracker made its area final, and asked the tracker which areas the
rectangles touched; but `MultiDirtyRectTracker` answers `intersects` from its final
rectangles, which do not exist before `finalize_frame`, and `SingleDirtyRectTracker` from
the final rectangle of the frame before. With the default tracker a change under a
backdrop drew the backdrop inside the rectangle of the change only. The target now makes
the area final first and widens it afterwards (`ServerCompositionTarget::begin_scene`),
with a method the trackers got for it: `IDirtyRectTracker::include` adds a rectangle to
the final area, and applies the rules above again.

**Measured**, the frame scenes without a window, base and candidate in turn (the render
thread, ms for a frame it drew; three runs a side):

| Scene | Main | Sections 9.53 and 9.54 |
| --- | ---: | ---: |
| `text` | 6.35, 6.09, 6.10 | 6.13, 6.16, 6.19 |
| `list` | 3.54, 3.53, 3.50 | 3.48, 3.53, 3.53 |
| `recolor` | 2.34, 2.34, 2.35 | 2.34, 2.34, 2.34 |
| `width` | 3.77, 3.71, 3.94 | 3.40, 3.36, 3.31 |
| `grow` | 80.2, 81.0, 80.0 | 1.76, 1.76, 1.76 |

The window of the benchmark is in section 9.53; its numbers are those of the three
sections together.

**The local gate** (counters, the gauntlet and the frame scenes without a window, the
three sections together): 130 metrics, six over their tolerance, none of them work the
change adds.

- *`width`, the UI time and the wall time for a presented frame* (0.056 ms to 0.484 ms and
  3.74 ms to 3.96 ms). The gate divides the time of a run by the frames that were drawn,
  and the scene now draws 12 of its 240 frames where it drew every one. For a frame of the
  clock the UI thread takes 0.024 ms where it took 0.056 ms, and the render thread 0.17 ms
  where it took 3.74 ms. With this section on both sides the two counts are the same again.
- *The start of `cards` and of `grow`* (+5.8 % and +5.9 % against 5 %) *and the UI time of
  `reorder`* (1.78 ms to 1.91 ms, +7.1 %, and with it its wall time). The scenes with many
  elements take 3 to 5 per cent longer to build and to show on this side, every one of them
  (`wall`: 140.5 ms to 145.0 ms to build), though no element has a renderer while it is
  built and the code that builds it is the same. Counted for the whole process, four runs a
  side: `wall` retires 18.61 to 18.64 thousand million instructions before and 18.61 to
  18.62 after, `reorder` 19.58 before and 19.37 after (1 % fewer); the peak of memory is
  the same (792.2 MB, 54 226 pages); the cycles of `wall` are 0.9 % more. The same work in
  a little more time is where the code lies in this binary, and the next change moves it
  again: the gate of section 9.51 built the same scenes within 2.5 % either way.

What the rules of this section and the one before it gain shows in the scenes that were
not made for them: the render thread takes 13.1 % less for a frame of `lines` (17.67 ms to
15.34 ms) and 13.7 % less for one of `moves` (25.37 ms to 21.88 ms), whose rectangles fill
their union, and `grow` goes from 81.2 ms to 1.74 ms. The gauntlet at tier 16 is where it
was (11.91 ms and 11.73 ms on the UI thread, 33.47 ms and 33.53 ms on the render thread),
and so is the still wall at tier 20 (1.63 ms and 1.60 ms).

**Other backends.** The rules and the widening over backdrops are in the trackers and the
target of `ferroui_base`, and the area they make is the one every backend draws: Skia,
Vello and ProGPU get a clip of a rectangle where they had a region, and a frame of the
whole surface where they had nearly one, with no code of their own. A backend that tells
a frame of the whole surface from a part of one (a target it clears where it would load
it) gains from the second rule by itself.

**Not upstream.** Upstream's trackers draw the rectangles they collected as they are;
`DEVIATIONS.md` has the row. The backdrops and the widening over them are FerroUI's own
(`winui-materials.md`), and so is `IDirtyRectTracker::include`.

**Tests.** `i_dirty_rect_tracker.rs`: `the_covered_area_counts_every_point_once`,
`rectangles_that_fill_their_union_are_replaced_with_it`,
`a_rectangle_that_is_all_but_the_surface_is_replaced_with_the_surface`. The trackers:
`rectangles_that_fill_their_union_are_drawn_as_one_rectangle`,
`rectangles_that_are_all_but_the_surface_are_drawn_as_the_surface`,
`a_rectangle_that_is_all_but_the_surface_is_drawn_as_the_surface` and, of each tracker,
that an included rectangle joins the final area. `composition_winui_material_tests.rs`:
`a_dirty_rectangle_under_a_backdrop_redraws_all_of_it` (what lies under the backdrop away
from the change is drawn for itself and for the backdrop; it failed with the widening
before the final area) and
`a_dirty_rectangle_away_from_a_backdrop_leaves_the_backdrop_as_it_is`. The frame gate has
`text`, `list` and `grow`.

### 9.55 A census of the elements of tier 16: what is left to draw as an item

Sections 9.41 and 9.42 gave a visual a composition visual only when it sets something the
compositor applies, and drew every other visual as an item of the composition visual above
it; stage B of the startup work extended that to the visuals that clip and have nothing
under them. The third of the architecture proposals was to move more elements there. Before
any code, the elements of the gauntlet at tier 16 were counted by what they are in the
composition (a count over the visual tree of the window after two seconds of the run; the
count is not part of the benchmark).

| Elements of tier 16 | | Share |
| --- | ---: | ---: |
| All | 13,393 | |
| Drawn as an item of a composition visual above | 9,746 | 72.8 % |
| Draw nothing and have no composition visual (panels) | 2,964 | 22.1 % |
| Have a composition visual | 683 | 5.1 % |

| The items | |
| --- | ---: |
| `TextBlock` | 5,508 |
| `Border` | 2,776 |
| Bars of the charts | 620 |
| Ticker tiles | 400 |
| `Image` | 220 |
| Sparklines | 220 |
| Others | 2 |

| The composition visuals, by what asks for one | |
| --- | ---: |
| A clip with visuals under it (the avatar of a card, the scroll viewer, the window) | 225 |
| An opacity (the badge of a card) | 221 |
| The cards and the rows that hold those (209 cards, 14 rows) | 223 |
| A render transform (the tilted and the stacked layers) | 12 |
| Others | 2 |

**The result: nothing is left to move.** 95 of 100 elements have no composition visual. Of
the 683 that have one, 458 set what only the compositor applies: a clip over children, an
opacity, a transform. An item cannot carry those without becoming a visual again under
another name (a clip or an opacity over children is a layer of the frame, and a transform
that changes every frame is what a composition visual exists to change without a new
recording). The 223 cards and rows are the parents of those: 16 visuals a row, against the
9,746 items they hold. Taking the visual from a card would save one object in the batch of
a frame in forty-eight (10,619 objects a frame at this tier), and would make the card's
content part of the recording of the row, which then is recorded again whenever one card
changes.

So this proposal is closed without a change: stage B was the change. What the count shows
is where the frame's work is now, which is not in the number of composition visuals: 9,746
items, of which 3,648 are recorded again in a frame (4,927 visuals are visited by the
recording, 997 of them unchanged), and 5,508 text blocks, of which about 430 lay their text
out again in a frame. Sections on the layout and on the frame's data take it from there.

**Other backends.** The count is of the compositor's tree in `ferroui_base`, and is the
same whichever backend draws it.

### 9.56 Where a backend clips a region for every draw, a frame is drawn one dirty rectangle at a time

The site of the control catalog, built from the main branch with sections 9.53 and 9.54 in
it, took visibly longer to show a page than the site before them: the Buttons page most,
and nearly every page, on every switch, also back to a page that had been shown. Nothing
of it showed on the desktop, in the gate or in a window.

The site draws with WebGL, so what a switch asks of the driver can be counted in the page
(`scripts/browser/gl-work.mjs`). A switch in headless Chrome, 1400 by 900, the module
without threads, from the click to the last frame of the switch (the median of three
rounds; a mask is a texture of one channel, which is how Skia uploads coverage it
rasterised on the processor):

| Switch | | Before 9.53 | Main |
| --- | --- | ---: | ---: |
| Buttons, first visit | draw calls | 71 | 215 to 227 |
| | masks | 34 | 190 |
| | pixels of masks | 169,284 | 3,333,194 |
| CheckBox, first visit | masks | 2 | 29 to 38 |
| | pixels of masks | 21,328 | 1,304,000 |
| Buttons, shown again | masks | 18 | 120 to 127 |
| | pixels of masks | 111,522 | 2.5 to 3.0 million |
| CheckBox, shown again | masks | 2 | 27 to 36 |
| | pixels of masks | 21,328 | 1,270,000 |
| Home, shown again | masks | 93 to 98 | 422 to 443 |
| | pixels of masks | 22 to 23 million | 76 to 79 million |

Before section 9.53 a switch invalidated the layout up to the root, and the dirty area of
its frames was the window: one rectangle. Since then it is what changed, the content area
and the rows of the drawer that lose and get the selection, and since they do not fill
their union (section 9.54) the frame is drawn under a clip of a region
(`MultiDirtyRectTracker`, `push_clip_region`).

What a clip of a region costs depends on the backend. Graphite, which the desktop draws
with, applies a clip in the shader of the draw, and the scissor where the clip is a
rectangle; a region of a few rectangles costs it next to nothing, and the frame gains what
it does not draw. Ganesh, which a WebGL context is drawn with, has no such clip: a region
that is not a rectangle becomes the path of its outline, and the coverage of that path is
rasterised on the processor into a mask, uploaded as a texture and sampled, for each draw
under the clip. A frame of a page then uploads a mask for nearly every draw it makes, and
the masks of the larger draws are as large as the content area. The saving of the smaller
area is lost many times over.

**The change.** A render target says whether its backend pays for a clip of a region with
every draw, and a frame of such a target is drawn one dirty rectangle at a time, each under
a clip that is that rectangle: the scissor, on Ganesh.

- `IRenderTarget::clips_regions_per_draw` (`false` by default) is the question, asked with
  every frame (`ServerCompositionTarget::render_frame`).
- `IDirtyRectTracker::separate_rects` gives the rectangles of the finalized frame as such a
  target draws them: on whole pixels, without overlap, and covering what the dirty
  rectangles cover (`separate_dirty_rects`). Rectangles close to each other are first
  joined into the rectangle that holds them (below). Of what is left the largest stay
  whole, and a smaller one keeps what is outside them, in at most four pieces for each of
  them; the rectangles of a tracker are inflated by a pixel, so two that touch overlap,
  and those of `MultiDirtyRectTracker` may overlap as they are. More than eight pieces
  (`SEPARATE_RECTS`), or more than thirty-two rectangles to begin with, become the one
  rectangle that holds them all.
- `ServerCompositionTarget::render_root_to_context_with_clip` draws a pass for each
  rectangle: the clip, the clear, and the walk of the tree with the rectangle as its clip,
  which draws the visuals that reach into it. The walk changes nothing in the tree, so a
  frame may walk it more than once. The trackers collect, test and report what they did,
  and clip with their region wherever they are asked to clip.
- A frame with a backdrop in its dirty area is one pass under the rectangle that holds its
  rectangles. A backdrop is drawn whole (section 9.54) and reads what the frame drew under
  it and around it; cut into passes it would read what a pass has yet to draw.
- In the Skia backend `SkiaGpuRenderTarget` answers `true` for a context of Ganesh (WebGL
  in a browser, OpenGL and Vulkan where Graphite is not used) and `false` for Graphite
  and for the raster surface.

The rules of section 9.54 are untouched and run first: where the rectangles fill their
union the area is one rectangle on every backend, and this section is about the frames
where they do not, on the backends that pay for a region.

**One rectangle for the frame was the first form of this section, and the wrong one.** It
drew such a frame under the one rectangle that holds its dirty rectangles. That is right
where the rectangles nearly fill it, as in a page switch, and wrong where they are small
and far apart: the rectangle between them is drawn again in every frame. The gate of the
platforms (section 8.2) found it with its first run, on Android, where the window is drawn
with Ganesh on OpenGL. The still wall of the frame benchmarks changes a clock in one
corner and moves a cursor in every frame (`window/wall`, the emulator of section 8.2, the
median of nine rounds, each side against the commit the frame benchmarks came with):

| Android, the still wall in a window | ms a frame |
| --- | ---: |
| The region clip (before this section) | 16.667 |
| One rectangle for the frame | 29.240 |
| A pass for every rectangle | 16.667 |
| One rectangle at a time, those close to each other joined | 16.667 |

In the gate of the last row the other scenes in a window (text, list, transforms, lines)
are where they were as well, 16.667 ms a frame on both sides, and the first frame of the
wall comes after 685 ms where it came after 972 ms.

**Rectangles close to each other are one rectangle.** A pass for every dirty rectangle was
the second form, and the site said what was wrong with it. The banner of the Home page
clips its content with rounded corners, and four pictures float in it: four dirty
rectangles in every frame, all inside the banner. The masks of such a frame are made for
each of its passes: a frame of four passes uploaded about five masks where a frame of one
rectangle uploads one, 286 masks in a switch to that page against 46 under one rectangle
and a budget of 220. A pass of its own is a walk of the tree, a clear, and
once more every draw that reaches into it and into its neighbour, a background or the mask
of a clip both are under. That is worth it for what is far apart, and not for what is
close.

So two rectangles that fill a quarter of the rectangle that holds them both
(`JOINED_SHARE`) are drawn as that rectangle, the pair that fills the most of it first,
until no pair does (`join_dirty_rects`). A rectangle made of others counts with the area
of those, not with its own, so a chain of small rectangles does not grow over what is
empty. The four pictures become the banner. A page switch, the content area and the two
rows of the drawer, becomes the window, which is what the first form drew and what the
counts below were good for. The clock and the cursor of the still wall fill next to
nothing of the rectangle between them and stay two passes.

**Measured** with the sites of the three forms, each built and walked by the browser job of
its pull request (a runner of the CI, Linux, headless Chrome with its software rasteriser;
the median of three rounds), beside the two sites of the table above:

| Switch | | Before 9.53 | Main | One rectangle | A pass for each | Joined |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Buttons, first visit | masks (pixels) | 34 (169,284) | 190 (3,333,194) | 35 (482,382) | 39 (250,877) | 34 (167,172) |
| CheckBox, first visit | masks (pixels) | 2 (21,328) | 29 to 38 (1,304,000) | 2 (16,216) | 2 (16,216) | 2 (16,216) |
| Buttons, shown again | masks (pixels) | 18 (111,522) | 120 to 127 (2.5 to 3.0 million) | 17 (73,848) | 19.5 (115,624) | 18 (624,669) |
| CheckBox, shown again | masks (pixels) | 2 (21,328) | 27 to 36 (1,270,000) | 1 (9,362) | 1 (9,362) | 1 (9,362) |
| Home, shown again | masks (pixels) | 93 to 98 (22 to 23 million) | 422 to 443 (76 to 79 million) | 46 (11.8 million) | 286 (4,760,866) | 48 (11,374,694) |

The masks of a switch are again those of its glyphs and paths. The draw calls are more
than before section 9.53 because a switch has more frames than it had then (20 to 29 on
the runner, two or three in the build before 9.53: the animations of the pages that came
since), each of a few draws; the masks do not grow with them. The Home page uploads a
mask in every frame of its animation, a path Ganesh rasterises on the processor, on every
side; the runner draws fewer frames of it in the time of a switch (47 against 94 to 100),
so its count is not to be compared with the two columns beside it.

Times are left out on purpose. On the machine of these numbers a switch ends after 500 to
630 ms and is painted after 860 to 900 ms on both sides, with the software rasteriser of
headless Chrome, with the GPU of the machine and with the processor slowed down six
times: the wait for the page's assets and the animation of the switch are most of it, and
a desktop processor rasterises and uploads the masks inside the frames it has. The delay
that was reported is what a slower processor and a slower upload make of the same masks,
which is why the gate counts them.

**The gate.** The count is the regression test and the benchmark gate of this section.

- `scripts/browser/tests/navigation_cost.test.mjs` opens the site in headless Chrome,
  walks Buttons, CheckBox and Home three times and holds the masks and the pixels of masks
  of every switch against the budget of its page (`BUDGET` of
  `scripts/browser/navigation-cost.mjs`: about twice what a frame of one rectangle
  uploads, a third of what the frames of regions did). It also checks that the frames are
  drawn with WebGL on the thread of the page, where they are counted, and that a page
  shown again links no program and uploads no more than its first visit. On a ProGPU site
  (WebGPU) the check is that no switch links a pipeline again (one of a descriptor it linked
  before: `scripts/browser/gpu-pipelines.mjs`); the pipelines a switch links for the first
  time are printed. A pipeline that only a state of an animation needs (the composite of an
  opacity group, for the selection indicator of the drawer that fades out; the clip masks of
  such a group under a clip) is linked by the first frame that draws that state, and the few
  frames of a switch on SwiftShader fall on it by chance, in any switch. It runs in the
  browser job of every pull request, in the browser workflow for the modules without and
  with threads, and in the Pages workflow before the site is published.
- `scripts/perf/gate.py --only browser --browser-site <folder or address>` puts the same
  budget into the table of the local gate, and with `--browser-base-site` compares the
  counts of two sites (section 8.1).
- `node scripts/browser/navigation-cost.mjs <folder or address>` prints the table of a
  site; `--gate` fails over the budget, and it takes the address of the published site as
  well as a folder.

Both fail on the site of the main branch before this section (190 masks against 80 on the
first visit of Buttons) and on the site of the second form (286 masks against 220 on the
Home page), and pass on the sites of the first form and of this one.

**What stays as it was.** What is on the screen: a frame draws its dirty rectangles, on
whole pixels, and what lies between those that are close to each other, never less, and
what it draws there is drawn as it was. The rectangles a tracker collects, the rules of
section 9.54 and the widening over backdrops are untouched. A target that does not answer
the question draws regions as before, which is every target of the desktop with Graphite,
the raster surface and the targets of the other backends.

**Other backends.** The question and the rule are in `ferroui_base`
(`IRenderTarget`, `IDirtyRectTracker`, the composition target); a backend answers with one
method. Vello and ProGPU clip in the shader or by the scissor and keep the default.
A backend whose clip of a region is a mask, a stencil pass or a layer for each draw
(Ganesh; Direct2D with a geometry clip, should its target be given regions) answers
`true` and gets its frames one rectangle at a time, each under a clip it has a scissor
for, with no code of its own.

**Not upstream.** Upstream's trackers clip with the region they collected on every
backend; `DEVIATIONS.md` has the row.

**Tests.** `i_dirty_rect_tracker.rs`: `rectangles_apart_stay_as_they_are_the_largest_first`,
`rectangles_close_to_each_other_are_drawn_as_the_rectangle_that_holds_them` (the four
pictures of a banner, a page switch, a quarter of the rectangle and less than a quarter, a
joined rectangle that counts with the area of its members),
`rectangles_that_overlap_are_cut_into_pieces_that_do_not` (the pieces never overlap and
cover what the rectangles covered, and no more where nothing is joined) and
`more_pieces_than_a_frame_is_drawn_in_are_their_union`. `multi_dirty_rect_tracker.rs`:
`the_rectangles_of_a_frame_drawn_one_at_a_time_are_its_dirty_rectangles_apart`.
`region_dirty_rect_tracker.rs`:
`the_rectangles_of_a_frame_drawn_one_at_a_time_are_those_of_its_region_apart`.
`compositor_tests.rs`:
`target_that_clips_regions_per_draw_renders_each_dirty_rectangle_under_its_own_clip` (two
dirty rectangles apart from each other: a target that answers `true` gets a pass for each
under a clip of its rectangle, no clip of a region, and nothing of the visual between
them; one that does not gets the region). `composition_winui_material_tests.rs`:
`a_frame_drawn_one_rectangle_at_a_time_draws_a_backdrop_in_its_dirty_area_in_one_rectangle`.
`skia_gpu_render_target.rs`: `only_a_ganesh_context_clips_regions_per_draw`. In a
browser: `navigation_cost.test.mjs`, above.

### 9.57 A hold is inherited with the measure it describes, and a grid of several star columns holds what its cells hold at their share

The layout pass is the largest part of the UI thread's frame at tier 16 of the gauntlet
(40.7 per cent of its samples; the commit of the compositor 29.8, the creation of text
layouts 14.5). The content width of that scene changes in every frame, so what a pass costs
is what its measure holds (section 9.15) do not stop. A count of the measures of one pass
that ran and returned the desired size they had returned before, at another constraint,
by the type of the element:

| Measured again for the same desired size, a pass | |
| --- | ---: |
| `Grid` | 352 |
| `Border` | 296 |
| `StackPanel` | 202 |
| The sparkline of a card | 118 |
| The bar of a card | 118 |
| The card | 84 |
| All | about 1,170 |

Two rules of section 9.15 were behind all of them.

- **An element whose class does not override the measure held nothing.** The measure of
  `Layoutable` gives every visual child the constraint it got and returns the largest of
  their desired sizes: a control without children returns nothing at every constraint, and
  one with children returns the same as long as each child does. It could not say so. A
  hold is a statement about one `measure_override`, and a virtual member is inherited by
  every class below: had the root class reported the hold of its measure, a class that
  overrides `measure_override` alone would have inherited a hold that describes a measure
  it no longer runs. So the root reported none, and every class without a measure of its
  own (the sparkline, the bar, a user control, a panel that only arranges) was measured
  again at every constraint, and so was every border and stack that holds one, since they
  hold what their children hold.
- **A grid with more than one star column held its own size only.** The header of a card
  and its rows of values are such grids.

**The change**, in two parts.

1. *A member of a class may follow another one* (`ferro_class!`, in `ferroui_base`): a
   virtual member declared `follows <member> else <fallback>` is inherited only together
   with the member it follows. An implementation that states what it overrides
   (`ferro_impl_classes!`, `ferro_overrides!`) and overrides neither of the two takes both
   from its base class; one that overrides the followed member alone gets the fallback in
   its slot; one that overrides the following member has its own, as before. An
   implementation that does not state what it overrides (a plain `impl`) cannot be asked
   which of the two it has, and gets the fallback unless it overrides the following member:
   the safe answer. `parent_<member>` is unchanged.

   `LayoutableImpl::measure_hold_override` follows `measure_override`, with "holds
   nothing" as its fallback, and the root class reports the hold of its measure: the
   intersection of the holds of its visible visual children, and every size without one. The
   classes that report a hold of their own (section 9.15) are as they were. The same rule
   closes a hazard those classes had: a class derived from `Border`, `Decorator`,
   `StackPanel` or `Grid` that overrides `measure_override` alone used to inherit the hold
   of the measure it replaced, and now holds nothing until it says what it holds.

2. *A grid of several star columns holds what its cells hold at their share.* A cell of
   weight `w` among star columns of weight `Σw` gets `(W − fixed) · w / Σw` of the width
   `W` of the grid, where `fixed` is the width of the other columns and the spacing. Its
   hold in its own space is a range of that share; in the space of the grid it is the range
   divided by the share (`hold · Σw / w`), moved by `fixed`, and narrowed on each side by a
   rounding step (when the layout is rounded) and by a slack of 1/65536 for the division
   (`STAR_SHARE_SLACK`), both divided by the share as well. The grid holds the intersection
   over its cells. With one star column the share is one and the slack nothing: the hold of
   section 9.15, bit for bit. The conditions are those of section 9.15 (no limits or shared
   sizes on the star columns, auto or pixel rows, no spans, a finite width).

**Measured** with the local gate (section 8.1) against the main branch it was made from:
the median of three to nine rounds, the two sides in turn, time and where they are counted
the instructions.

| Line | Before | After | Time | Instructions |
| --- | ---: | ---: | ---: | ---: |
| Gauntlet tier 16, the UI thread, ms a frame | 11.584 | 10.540 | -9.0 % | |
| Gauntlet tier 16, the render thread, ms a frame | 33.330 | 32.865 | -1.4 % | |
| `SizeChange.star_grid[Leaves=1000]` | 125.2 us | 108.3 us | -13.5 % | -12.86 % |
| `AttachedLayoutProperties.grid_cell[Children=1000]` | 84.2 us | 79.7 us | -5.3 % | -5.19 % |
| `ScrollContent.viewport[Rows=1000]` | 3.549 us | 3.460 us | -2.5 % | -1.00 % |
| `PanelMeasureArrange`, its eight panels | | | -1.7 to +0.2 % | -0.64 to -0.89 % |

The UI thread has a millisecond more of every frame of the gauntlet. The rate of its
window is set by the render thread at this tier, which is where it was, so the frames a
second are too. The frame benchmarks and the windows of the gate are inside their
tolerances.

The first form of the grid's hold cost a line of its own. It read the length of the
column of every cell, a property of the column definition, to see whether the cell is in
a star column: `grid_cell`, a grid of a thousand cells in columns of a length in pixels,
went up by 2.27 per cent of its instructions, the one line of the 387 of the gate over
its tolerance there. The hold now reads the column of a cell only in a grid that has a
star column, and the length of that column only where there are several of them; a grid
without one reads neither, which it did before this section, and the line is 5.19 per
cent under the main branch.

Nine lines of the `trees` suite were over their tolerance in time alone in that run, by 10
to 39 per cent, with the instructions of the main branch (between -0.06 and +0.16 per
cent). A second run of the suite, against the main branch of that day, had six of them
inside their tolerance and three over it again: a font family and a font weight set on
the root of 2,000 tiles, and a class toggled on them. They were looked at by the rule of
section 8.1. No object the benchmarks use has changed its size, the instructions are those
of the main branch, and a profile of the two programs has the same share of the time in
every function, in the change that is timed and in the layout pass after it: the whole of
it was slower by a sixth, and nothing in particular. The program of the branch was then
built once more with 36 bytes in front of the code of the libraries (a `global_asm!` of
`.space 36` in the benchmark crate), which moves every function and changes none. The
medians of 600 iterations, the two programs of the gate and that one, run directly:

| Line | | Main | Branch | Branch, moved by 36 bytes |
| --- | --- | ---: | ---: | ---: |
| `Propagation.font_family[Tiles=2000]` | time | 1.15 to 1.19 ms | 1.52 ms | 1.13 to 1.17 ms |
| | cycles | 4.30 to 4.47 million | 5.73 million | 4.25 to 4.42 million |
| | instructions | 12,585,453 | 12,579,623 | 12,581,527 |
| `Propagation.font_weight[Tiles=2000]` | time | 1.15 to 1.16 ms | 1.50 ms | 1.14 to 1.22 ms |
| | cycles | 4.34 to 4.36 million | 5.63 million | 4.32 to 4.59 million |
| | instructions | 12,540,727 | 12,536,814 | 12,539,026 |
| `Styling.toggle_class[Tiles=2000]` | time | 339 to 340 us | 388 us | 330 to 333 us |
| | cycles | 1.28 million | 1.46 million | 1.25 to 1.26 million |

The same code 36 bytes further on runs at the speed of the main branch. The time of these
three lines is that of where a build puts the code, not of what the code does; an earlier
build of the main branch took 4.94 million cycles for the first of them at the same
instructions. The gate is not told to pass them, and the pull
request shows them with their counts.

**What stays as it was.** The desired sizes and the arranged bounds: a hold only says that
a measure would return what it returned. The layout pass, its order and its invalidations
are untouched, and so is every `measure_override`. A class that reported a hold reports the
same one. A class with a plain `impl` that overrides `measure_override` holds nothing, as
before, and one that overrides only `arrange_override` in a plain `impl` holds nothing
either, as before; `ReversibleStackPanel` and the preview adorner of `GridSplitter`, which
keep the measure of their base class, now state their overrides and keep its hold.

**Other backends.** All of it is in `ferroui_base` and the controls; the layout does not
know what draws it, and Skia, Vello and ProGPU get the same smaller pass.

**Not upstream.** Upstream has no holds (section 9.15) and its virtual members are
inherited one by one; `DEVIATIONS.md` has the row.

**Tests.** `virtual_dispatch_tests.rs`:
`member_that_follows_another_is_inherited_only_with_the_member_it_follows` (nine classes:
which of the two members each overrides, stated or in a plain `impl`, directly and below a
class that overrides the followed one; the results and the slots). `measure_hold_tests.rs`
of the controls: `a_hold_is_inherited_only_with_the_measure_it_describes` (a decorator
holds; a decorator class that overrides the measure holds nothing and is measured again;
one that states an arrange alone holds; a control without children holds every width; a
panel holds what its visible children hold);
`a_grid_of_several_star_columns_holds_what_its_cells_hold_at_their_share` (the hold of the
grid against the hold of its cell at shares of a half, two thirds and a quarter, at 58
widths); `a_grid_of_several_star_columns_measured_inside_its_holds_lays_out_as_a_new_one`
(seven grids, among them weights of 1.5 and 3, a fixed and an auto column between the star
columns, spacings and cells that are panels without a measure of their own; with and
without layout rounding: measured at a width and then at every width a quarter pixel apart
around it, each has the desired sizes and the arranged bounds of a tree laid out at that
width from nothing, and holds at more than fifty of those widths).

### 9.58 Tried and left out: a shared resource of a recording as the slot of its batch

The frame data that crosses from the UI thread to the render thread was the subject of a
proposal of its own: publish it as shared blocks that are not written and read again, with
a difference in place of the whole. The profile was asked first what there is to gain (tier
16 of the gauntlet, the share of the samples of each thread):

| Tier 16 | |
| --- | ---: |
| UI thread: writing render data and visuals into the batch | 2.7 % |
| Render thread: reading them, and releasing the content they replace | 4.0 % |
| UI thread: the commit as a whole | 29.8 % |
| UI thread: recording the drawings that changed (inside the commit) | 15 % |

The transport is a small part of a frame, and most of what the proposal describes is how
it already works. A batch carries only what changed since the batch before it (the visuals
and the drawings that are dirty), which is the difference. The resources of a recording
(brushes, pens, glyph runs, bitmaps, geometries) cross by reference and are never copied.
The opcodes of a recording are a short copy into a buffer that is kept between frames. A
form in which a recording itself is one shared block was looked at and left: the render
thread reads a recording once into the server render data, which is what it draws from in
every frame after, so a block would save one short copy into a buffer that is kept and
cost an allocation for every recording that is sent.

What the transport does pay for is a box for every resource: one allocation on the UI
thread and one release on the render thread for each brush, pen, glyph run and bitmap of
each recording that is sent. That was the part worth a trial. It is recorded here with what
it measured. It is not merged: no line of the gate says a frame is shorter for it. The code
is on the branch `perf/frame-blocks-slots`.

**What was tried.** A resource that is one counted reference to a value both threads read
is the slot of the batch itself (`BatchObject::Shared`, an `Arc<dyn Any + Send + Sync>`):
the shared form of a brush or a pen, a glyph run, a bitmap, the snapshot of a 3D scene.
Nothing is allocated for the slot, and nothing is released for it on the render thread but
the reference. A resource that is a reference to a trait object (a geometry, an effect, a
custom draw operation) crosses in a box as before. What a batch carries and the order it
is read in are untouched, the server render data holds what it held, and a backend sees
nothing of it.

**Measured** with the local gate (section 8.1; every suite, nine rounds, against the main
branch the trial was made from):

| | Main | The slots | |
| --- | ---: | ---: | ---: |
| Gauntlet, tier 16: UI thread, ms a frame | 11.680 | 11.595 | −0.7 % |
| Gauntlet, tier 16: render thread, ms a frame | 33.236 | 33.299 | +0.2 % |
| Gauntlet, tier 16: ms a frame | 33.243 | 33.306 | +0.2 % |
| Start of the items scene (`frames/items startup_ms`), ms | 11.709 | 10.901 | −6.9 % |
| Start of the tiles scene (`startup/tiles startup_ms`), ms | 2062.7 | 2014.4 | −2.3 % |
| Its first frame, resident memory (`first_frame_mb`), MB | 470.6 | 616.9 | +31.1 % |
| `forced_stationary_vertical_layouts` of the TreeDataGrid, instructions | | | +2.6 % |

- **The frame is what it was.** The UI thread's 0.7 per cent is inside what two runs of
  one build differ by, and the render thread, which sets the rate of the window at this
  tier, did not move. What the boxes cost is below what the gate can tell of a frame.
- **The start of the items scene** is the one line the gate called faster, and more than
  half of it is the base of this run: a gate of the same base commit a few hours before
  measured 11.235 ms for it, and 11.056 ms for a change that does not touch the transport.
  What is left is about three per cent of eleven milliseconds.
- **The memory of the first frame** is the allocator, not the slots: the same base commit
  held 572.2 MB there in the gate a few hours before and 470.6 MB in this one, and the
  whole start differs by 3.9 per cent (1895.4 and 1969.9 MB), inside its tolerance. A slot
  holds a reference in place of a box, so there is nothing in the change that could keep
  146 MB.
- **The instructions of the TreeDataGrid line** rose by 2.56 and 2.63 per cent in a
  benchmark that invalidates a measure and runs the layout pass: it sends no batch, and
  the code of the trial is not on its path. That leaves the build (what the compiler puts
  where once a crate has another variant and four more functions) as the cause. It was
  not followed further for a change that is not merged.

**Why it is left out.** A change of the transport is merged for a shorter frame, and this
one does not make one. It adds a variant to a public enum of `ferroui_base` and a second
way for a resource to cross, for an allocation whose cost the gate does not find.

**Other backends.** The batch and its slots are in `ferroui_base`; Skia, Vello and ProGPU
read the same server render data, and none of them would see the change. Should a backend
or a scene measure the boxes (a start that sends hundreds of thousands of recordings in
one batch is where they are most), the branch is where to take it from.

**Not upstream.** Upstream's batch stream carries its objects as references of the managed
heap, where a slot costs nothing; the box is a cost of this port.

**Tests on the branch.** `batch_stream.rs`: `a_shared_payload_is_its_own_slot`.
`render_data_tests.rs`: `shared_resources_cross_a_batch_as_its_slots`.

**Since then: a brush and a glyph run.** These two are handles of one and of two words, which
fit the slot a batch has. They are variants of their own now (`BatchObject::Brush` and
`BatchObject::GlyphRun`), without a type that is asked for at run time and without a larger
slot (an assertion at compile time holds the size). The reason is not a shorter frame, which
the trial above did not find: it is the block that nearly every recording that is sent asked
for on one thread and freed on the other. A pen, a bitmap, a geometry and an effect cross in a
box as before. Test: `a_brush_and_a_glyph_run_are_sent_without_a_block`.

### 9.59 A class names the properties its `on_property_changed` reacts to

A change of a property is told to the object it changed on
(`FerroObject::notify_property_changed`), and the object hands it to
`on_property_changed`, a virtual member every class of the object may override; each
override calls the one of its base class first. A `TextBlock` has seven
of them. At tier 16 of the gauntlet the notification is 6.0 per cent of the samples of the
UI thread, and what the handlers do for the change is the smaller part of it:

| Of the UI thread at tier 16 | per cent |
| --- | ---: |
| `notify_property_changed`, all of it | 6.0 |
| of it from `Layoutable::arrange_core`, the bounds after an arrange | 2.7 |
| The handlers of the six base classes, their own time | 1.1 |
| Lookups of thread-local cells from those handlers | 0.55 |

The six handlers of the base classes (`Animatable`, `StyledElement`, `Visual`, `Layoutable`,
`InputElement`, `Control`) each compare the property of the change with the properties
their class reacts to, one after the other: thirteen comparisons, and each of them calls
the accessor of a property, which reads a cell of the thread. For the changes a frame of
the scene makes (a text, a width, the bounds) none of the thirteen is true, except the
bounds for `Control`.

**The change.** A class names the properties its handler reacts to, once, and the handler
asks whether the property of a change is one of them before it compares.

- `PropertyChangeHandler` has a variant for each of the six classes.
  `PropertyChangeHandler::reacts_to(&[..])`, called from the static constructor of the
  class, sets the bit of the handler on each property it is given.
- `FerroPropertyChangedEventArgs::reaches(handler)` is the question: a load and a test of
  a bit. A handler leaves when the answer is no.
- `FerroPropertyChangedEventArgs::is_for(handler, property)` is the comparison a handler
  makes, and `FerroProperty::has_change_handler` reads the bit.

The static constructor of a class runs before the first instance of the class exists, and
those of its base classes before it, so a handler never runs before its properties are
named.

**No memory for it.** The bits are a word in the state a property shares with the
properties added to other owners, beside the count of its holders (section 9.21): the
shared block is two words where it was one, once for each registered property. The
property struct, the value store and the objects are the sizes they were
(`sizes_of_an_element` of the frame benchmarks prints the same on both sides:
`FerroObject` 320 bytes, `Layoutable` 1304, `Control` 1544).

**A handler that reacts to a property its class did not name** would miss the change in a
release build. A debug build therefore answers `reaches` with yes for every change, runs
the comparisons, and `is_for` fails, with the names of the property and of the handler,
when a comparison is true for a property that was not named. Every test that changes such
a property finds the missing name.

**Measured** with the local gate against the main branch (section 8.1, the median of
three rounds; 387 lines in four runs, none over its tolerance):

| Line | Main | Branch | Time | Instructions |
| --- | ---: | ---: | ---: | ---: |
| `ControlWrite.local_changed`, `Border` | 35.68 ns | 25.42 ns | -28.8 % | -29.22 % |
| `ControlWrite.local_changed`, `Button` | 45.68 ns | 35.18 ns | -23.0 % | -23.74 % |
| `ControlWrite.local_changed_affects_measure`, `Border` | 36.00 ns | 24.82 ns | -31.1 % | -28.94 % |
| `ControlWrite.attached_changed`, `Border` | 39.18 ns | 27.55 ns | -29.7 % | -29.68 % |
| `ControlWrite.inherited_changed`, `Border` | 33.35 ns | 23.42 ns | -29.8 % | -30.37 % |
| `ControlWrite.non_copy_changed`, `Border` | 64.66 ns | 50.81 ns | -21.4 % | -20.19 % |
| `ControlWrite.set_and_clear`, `Border` | 111.76 ns | 88.21 ns | -21.1 % | -17.90 % |
| `SetterApply.plain`, 1000 controls, 8 setters | 681.4 us | 580.4 us | -14.8 % | -12.86 % |
| `SetterApply.plain`, 1000 controls, 32 setters | 2.399 ms | 2.064 ms | -14.0 % | -14.02 % |
| `Propagation.theme_variant`, 2000 tiles | 1.340 ms | 876.0 us | -34.6 % | -24.90 % |
| `Propagation.data_context`, 2000 tiles | 1.302 ms | 967.3 us | -25.7 % | -22.73 % |
| `Propagation.is_enabled`, 2000 tiles | 2.009 ms | 1.634 ms | -18.7 % | -11.85 % |
| `Propagation.flow_direction`, 2000 tiles | 2.329 ms | 2.092 ms | -10.2 % | -10.80 % |
| `SizeChange.wrap`, 1000 leaves | 83.40 us | 70.79 us | -15.1 % | -10.63 % |
| `AttachedLayoutProperties.dock`, 1000 children | 101.96 us | 87.09 us | -14.6 % | -10.67 % |
| `Visibility.stack_panel`, 1000 children | 93.02 us | 81.11 us | -12.8 % | -10.50 % |
| `Text.narrow_and_lay_out`, 2000 labels | 51.48 us | 44.98 us | -12.6 % | -8.85 % |

A write of a property that changes its value is a quarter to a third shorter, and so is
everything made of such writes: the setters of a style, an inherited value on its way down
a tree, the bounds of the children of a panel after an arrange. In the frame benchmarks it
is the build of a scene and its start:

| Frame benchmarks | Main | Branch | |
| --- | ---: | ---: | ---: |
| `frames/items`, build | 5.963 ms | 4.994 ms | -16.3 % |
| `frames/items`, start | 11.545 ms | 10.004 ms | -13.3 % |
| `frames/deep`, build | 28.769 ms | 25.480 ms | -11.4 % |
| `frames/cards`, build | 23.944 ms | 21.625 ms | -9.7 % |
| `frames/wall`, build | 140.861 ms | 128.212 ms | -9.0 % |
| `startup/tiles`, build | 422.164 ms | 383.747 ms | -9.1 % |
| `frames/rows`, start | 236.063 ms | 218.124 ms | -7.6 % |
| `frames/recolor`, start | 291.796 ms | 271.381 ms | -7.0 % |
| `gauntlet/16`, the UI thread a frame | 11.933 ms | 11.916 ms | -0.1 % |

The frame of tier 16 is what it was. The profile gave the six handlers 1.1 per cent of its
UI thread and their lookups 0.55, and a frame of that scene changes few properties beside
the bounds, which `Control` reacts to as before: what is saved there is below what the
gate tells apart. The gain is where properties are written in numbers.

Two lines are faster in time alone, at the instructions of the main branch
(`Propagation.is_visible` -13.5 per cent, `Styling.resource_changed` -26.3): where the
build put the code, as in section 9.57 and in the other direction. They are not counted.
The benchmarks of the tree data grid have two lines of it, the recycling of template
cells (`same_template_provider` 1.190 to 1.022 us, -14.0 per cent in time and -11.65 in
instructions; `alternating_template_providers` -15.0 and -12.12). In a window the frames
are those of the display on both sides; the first frame of the wall comes after 586 ms
where it came after 631, and that of the list after 187 where it came after 206, both
inside the tolerance of the gate.

**What stays as it was.** What a handler does for a property it reacts to, the order of
the handlers, and every handler of a class outside the six, which compares as before. A
class derived from one of the six is called as before: the base handler returns early,
the override goes on.

**Proposal 8, handles of a pass instead of lookups in the thread, is closed with this
section.** The lookups of thread-local cells are 1.3 per cent of the UI thread at tier 16
(`_tlv_get_addr`, its own time). The six handlers were 0.55 of it. What is left is spread
over more than twenty callers, the largest `Visual::cache_mode` with 0.15 per cent and
`Layoutable::use_layout_rounding` with 0.09, the rest 0.02 to 0.07 each: accessors of
properties in the measure, the arrange and the render of single controls. A handle handed
down the layout pass would replace none of them, since what they look up is the property,
not the pass, and there is no place left that is worth an API of its own.

**Other backends.** All of it is in `ferroui_base` and the controls; nothing of it knows
what draws.

**Not upstream.** Upstream's `OnPropertyChanged` compares in every class;
`DEVIATIONS.md` has the row.

**Tests.** `property_change_handler_tests.rs` of the base crate:
`a_class_names_the_properties_its_handler_reacts_to`,
`a_property_added_to_another_owner_is_named_with_the_property_it_was_added_from`,
`a_change_reaches_the_handlers_its_property_was_named_for`,
`a_handler_that_reacts_to_a_property_its_class_did_not_name_fails_in_a_debug_build`.
`property_change_handler_tests.rs` of the controls:
`control_names_the_bounds_for_its_handler_and_no_class_names_a_text`,
`a_change_of_the_bounds_still_raises_size_changed`.

### 9.60 A dynamic resource follows its element by a token, and a style instance is made with room for its setters

Styling is the seventh of the architecture proposals. It is 0.4 to 0.5 per cent of the UI
thread at tier 16 of the gauntlet, whose controls are styled once and then only laid out
and drawn, so the window benchmarks cannot measure it; the benchmarks of the styling
subsystem can (`styling_subsystem::`, section 8). What they time is the cost of a page
shown for the first time, a list that realizes its rows and a theme that is changed: the
theme of a control attached, its template applied, the control taken out of a tree and put
back.

A profile of the timed part of `ControlThemeApply.attach[TextBox, 200]`, the theme of a
text box attached to 200 of them (1.93 ms, 9.7 µs a control), by what the time is spent in
(a function counts with what it calls, so the lines overlap):

| Of the attach of a control theme | per cent |
| --- | ---: |
| The effective values are evaluated again (`reevaluate_effective_values`) | 75.8 |
| A dynamic resource is started (`DynamicResourceExpression::start_core`) | 37.5 |
| of that, the resource is looked up, converted and published | 20.6 |
| of that, the expression subscribes to its element | 14.3 |
| The new values are stored and their changes raised | 28.4 |
| of that, the handlers of the classes for a changed property | 13.0 |
| The style is instanced (`StyleBase::try_attach_instance`) | 9.3 |
| The expressions of the setters are made | 6.2 |

Nearly half of an attach is the dynamic resources of the theme's setters: a brush, a
thickness or a font size the theme takes from the resources of the application, each one
an expression that looks its resource up from the control, converts it for the property
and follows the resources and the theme variant of the control from then on.

**What a started expression allocated.** To follow its element it made two closures, a
subscription for each of them (the closure that removes the handler again, shared and
counted), and a list for the two subscriptions: five allocations, released again when the
expression stops. The subscriptions are what the public events of an element return, and
are right for a subscriber that may outlive the element or forget it. An expression does
neither: it is owned by the value store of the object it is the value of, it knows the
element it follows, and it stops before it lets go of it.

**The change**, in four parts, none of which changes what a property reads.

1. *A dynamic resource follows a styled element by a token.* `StyledElement` gives out the
   token of a handler (`add_resources_changed_handler`,
   `add_actual_theme_variant_changed_handler`, and the two that remove; hidden from the
   documentation, for the markup crate) and the expression keeps the two tokens where it
   kept the list. A started expression allocates its two closures and nothing else. An
   expression released while it runs takes its handlers out as the subscriptions did
   (`Drop`), and a host that is no styled element, the application, is subscribed to as
   before.
2. *A style instance is made with room for its setters.* The entries of an instance were
   pushed one by one into a list that grew as it went, four or five times for the theme of
   a control; it is now made once, with the number of the style's setters, and no larger.
3. *The entries of a frame unsubscribe without a copy of the list on the heap.* A frame
   that is removed copied its entries to unsubscribe them; the copy is now on the stack
   for frames of up to sixteen entries.
4. *A handler is found by its token with a binary search.* The tokens of every list come
   from one counter and a handler is added at the end, so a list is in the order of its
   tokens. A control with thirty dynamic resources has thirty handlers in each of two
   lists, and each expression that stops removes one from each.

**Measured** with the benchmarks of the styling subsystem in the local gate, the commit
before this section against it, three rounds a side (the median; instructions are those
the processor counted for the timed part, which a busy machine does not move):

| Benchmark | Before | After | Time | Instructions |
| --- | ---: | ---: | ---: | ---: |
| `ControlThemeApply.attach[Button, 200]` | 924 µs | 878 µs | -5.0 % | -8.0 % |
| `ControlThemeApply.attach[CheckBox, 200]` | 987 µs | 939 µs | -4.9 % | -7.3 % |
| `ControlThemeApply.attach[TextBox, 200]` | 1.888 ms | 1.833 ms | -2.9 % | -6.1 % |
| `StylesChanged.remove_from_root[1000]` | 212 µs | 192 µs | -9.3 % | -11.3 % |
| `Activation.pseudo_class_set_unobserved[1000]` | 40.1 µs | 35.6 µs | -11.3 % | -5.2 % |
| `Activation.pseudo_class_set[1000]` | 154 µs | 152 µs | -1.8 % | -1.8 % |
| `SetterApply.template[1000, 8]` | 1.051 ms | 1.018 ms | -3.1 % | -3.8 % |
| `SetterApply.binding[1000, 8]` | 1.422 ms | 1.377 ms | -3.2 % | -2.7 % |
| `DetachReattach.detach[1000]` | 746 µs | 745 µs | -0.2 % | -2.9 % |
| `DetachReattach.move_same_styles[1000]` | 2.129 ms | 2.085 ms | -2.1 % | -0.8 % |
| `ControlThemeApply.switch_theme_variant[Button, 200]` | 721 µs | 741 µs | +2.7 % | -1.4 % |
| `StylesInScope.inactive_by_class[100]` | 16.03 ms | 16.02 ms | -0.0 % | +0.9 % |
| `SelectorMatch.pseudo_class[1000]` | 358 µs | 359 µs | +0.3 % | +0.6 % |
| `ResourceLookup.switch_theme_variant[1000]` | 778 µs | 816 µs | +4.9 % | +0.5 % |
| `DynamicResources.detach[1000]` | 1.397 ms | 1.389 ms | -0.6 % | +0.5 % |

The gate measured 62 lines and none is over its tolerance. The attach of a theme executes
6 to 8 per cent less, which is what the profile promised for the subscriptions and the
list of the instance, and a style collection taken from the root 11 per cent less: every
frame it removes unsubscribes its entries without a list of its own. The last four lines
stand for the ones that execute more, none of them by one per cent: the selectors with a
class and the styles that are not active, and the resources of a control that is detached
or changes its theme variant. The likely causes, not profiled: a style of one setter asks
for its room before its first entry where the list used to ask with it, and an expression
looks its element up to take its handlers out. Of the 47 lines that are not in the table
none executes one per cent more, most are within a tenth of a per cent, and the times are
within the noise of the machine (`SelectorMatch.none`, which executes the same
instructions to the last, is 4.5 per cent apart).

**What was looked at and left.** Three larger changes were sized and are not in this
section; they belong to the shared styled values of the work that follows, and each has a
hazard that a bounded change does not.

- *A memo of the resolved resources of the application.* The lookup, the conversion of a
  colour to a brush and the cast to the type of the property are 13 per cent of an attach,
  and the same few hundred resources are resolved for every control. A memo by key, theme
  variant and target type would answer them. It needs to know that the value came from
  the application and not from a dictionary between the control and it, an epoch that
  every change of a resource moves, and an answer for resources that give a new object for
  each lookup; and the brushes made from colours would become shared objects.
- *The instance of a style that is not active, made when it becomes active.* A control
  holds the entries and expressions of every pointer-over, pressed and disabled style of
  its theme from its first attach on. The errors of a setter are reported while it is
  instanced, the value store and the developer tools read the entries of a frame that is
  not active, and a binding may have effects when it is instanced.
- *The notification of a control taken out of its tree.* Every dynamic resource of the
  control looks its resource up again and publishes that there is none, which costs about
  what the attach of the theme cost. Leaving it out would change what the properties of a
  detached control read, which upstream does not do either.

The other half of the seventh proposal, compiled bindings by default, was merged before
the proposals were written (#603, PR 637); what is left of that ticket is about the size
of the binary.

**What stays as it was.** The value of every property, the order of the notifications and
the handlers, and what the public events of an element return. An object of the class
model is as large as it was: the tokens are kept by the expression, and the element has
the two handler lists it had.

**Other backends.** All of it is in `ferroui_system`, `ferroui_base` and the markup crate;
styling does not know what draws it.

**Not upstream.** Upstream's expression subscribes to the events of its host;
`DEVIATIONS.md` has the row.

**Tests.** `handler_list.rs`:
`a_handler_is_removed_by_its_token_wherever_it_is_in_the_list`.
`dynamic_resource_expression_tests.rs`:
`an_expression_takes_its_handlers_out_of_the_element_it_follows` (two expressions of an
element stopped in turn, one stopped twice, one released while it runs with the object it
is the value of, and one whose element is gone before it stops).

### 9.61 A binding expression keeps the state few expressions have apart

The first frame of a start is on the screen with the heap its controls left, and how much
that is decides how many controls a page can have before memory, not time, is what a
start costs. The start of the controls scene of the frame benchmarks (`startup/controls`,
1,600 templated controls: buttons, check boxes, text boxes, sliders and progress bars
under the Fluent theme) leaves 192,057,582 bytes in 1,453,268 blocks when its window is
shown. The census of the heap by allocation site (section 8, `FERROUI_HEAP_SITES=show`
and `scripts/perf/heap-sites.py`) says whose they are:

| Left by the show of 1,600 templated controls | MB | blocks | bytes a block |
| --- | ---: | ---: | ---: |
| The elements (`type_system::instantiate`) | 39.08 | 29,229 | 1,402 |
| Effective values (`ValueStore::create_effective_value`) | 19.77 | 134,509 | 154 |
| Template binding expressions | 18.97 | 45,214 | 440 |
| Style instances (`StyleBase::try_attach_instance`) | 9.97 | 76,832 | 136 |
| Lists of children and classes (`FerroList::new`) | 6.79 | 103,930 | 69 |
| Dynamic resource expressions of setters | 6.57 | 14,838 | 464 |
| The tables of the effective values of an element | 6.46 | 25,651 | 264 |
| Setter instances (`Setter::instance`) | 4.69 | 61,616 | 80 |
| Class activators of selectors | 4.48 | 45,204 | 104 |
| Dynamic resource expressions of elements | 4.47 | 18,406 | 255 |
| The handlers of the lists (`add_collection_changed`) | 3.48 | 45,626 | 80 |
| All | 183.16 | 1,453,268 | 126 |

This section is the first of a series that takes the rows of that table in turn, each
measured by the same number. It starts with the expressions: a template makes one for
every `TemplateBinding` of every control it builds, 28 for each control of the scene, and
a theme one for every dynamic resource of its setters.

**What an expression carried.** Every expression has the state of
`UntypedBindingExpressionBase`, 248 bytes, and a template binding 424 with its own. Most
of it is for what few expressions do:

- an error, the default value of the target property (read when the expression has no
  value) and the adapter of an expression that is observed instead of bound: three fields
  and 64 bytes, of which a template binding that follows its parent uses none;
- the sink, the frame, the target and the value, each a `RefCell` of an option whose
  reads clone and whose writes replace: a borrow flag of eight bytes each;
- in a template binding, a converter with its culture and its parameter (56 bytes), and
  the handler and the subscription for the property changes of the target (40 bytes),
  which only the modes that write to the source have.

**The change.**

- `UntypedBindingExpressionBase` keeps the error, the default value and the adapter in a
  `RareState` it makes with the first of them (one `OptionCell<Box<RareState>>`). No
  error where there was none makes nothing. The sink, the frame, the target and the value
  are `OptionCell`s (section 9.40); a null value is the empty cell.
- `TemplateBindingExpression` keeps the converter, its culture and its parameter in a
  `Conversion`, boxed, of an expression that has a converter; the culture and the
  parameter are read for a converter alone. The handler and the subscription of the
  target are a `TargetLink` made when an expression of a mode that writes to the source
  starts for the first time. The subscription to the templated parent is an `OptionCell`.

| Bytes | Before | After |
| --- | ---: | ---: |
| `UntypedBindingExpressionBase` | 248 | 144 |
| `TemplateBindingExpression` | 424 | 224 |
| `BindingExpression` | 400 | 296 |

**Measured** with the census of the same start:

| The show of 1,600 templated controls | Before | After | |
| --- | ---: | ---: | ---: |
| Bytes left | 192,057,582 | 180,032,550 | -6.3 % |
| Blocks left | 1,453,268 | 1,456,096 | +0.2 % |
| Template binding expressions, MB | 18.97 | 10.35 | -45 % |
| Dynamic resource expressions of setters, MB | 6.57 | 5.09 | -23 % |
| Dynamic resource expressions of elements, MB | 4.47 | 3.56 | -20 % |
| Binding expressions, MB | 2.38 | 1.82 | -24 % |

The blocks that are new are the states that were made: 2,028 expressions of the scene
publish an error and have a `RareState` of 56 bytes (0.11 MB), and its 1,600 template
bindings that write to their source have a `TargetLink` of 32 (0.05 MB).

**The gate** (section 8.1; macOS, the base with the census of the heap in it):

| Part | Metrics | Over tolerance |
| --- | ---: | --- |
| Framework benchmarks | 171 | none in the second run (three in time alone in the first) |
| Counters, gauntlet, frames | 130 | 14, in time alone (below) |
| TreeDataGrid | 71 | none |
| Window | 15 | none |

| `startup/controls` | Base | This section | |
| --- | ---: | ---: | ---: |
| `show_ms` | 206.958 | 206.638 | -0.2 % |
| `startup_ms` | 266.157 | 265.377 | -0.3 % |
| `show_mb` (resident) | 198.2 | 186.0 | -6.2 % |
| `startup_mb` (resident) | 285.0 | 272.9 | -4.2 % |

*The three lines of the framework benchmarks.* `trees::Propagation.is_visible`,
`trees::Styling.toggle_class` and `trees::Styling.resource_changed` at 2,000 tiles were 11
to 27 per cent over in time with the instructions of the base (+0.83, +0.08 and +0.00 per
cent). The second run, five rounds, has them at -0.8, -4.4 and +0.6 per cent.

*The fourteen lines of the frames.* The show of the scenes of tiles (`frames/wall`,
`wall+pointer`, `grow`, `pile`, `recolor`, and `startup/tiles`) took 9 to 12 per cent
longer, and their start, and that of `moves` and `reorder`, 5.5 to 8.5 per cent. These
scenes have no binding: a profile of `startup/tiles` has no frame of an expression on
either side, so the code of this section does not run in them. The checks of section 8.1,
with `frames/wall` (the test program of the gate, run by itself, the sides in turn):

| `frames/wall` | Base | This section | Padded by 36 bytes | Padded by 100 bytes |
| --- | ---: | ---: | ---: | ---: |
| Instructions of the process, million | 18,614 | 18,624 | 18,639 | |
| Cycles of the process, million | 6,070 | 6,268 | 6,171 | 6,207 |
| `show_ms`, the median | 252.6 | 288.6 | 271.8 | 273.2 |
| `show_ms`, the runs | 250 to 262 | 255 to 296 | 257 to 290 | 260 to 284 |

(The medians are of nine rounds; the last column is of a run of seven, in which the base
showed the scene in 257.0 ms and this section in 288.0.) The instructions are those of the
base. The program of this section showed the scene in
255 ms in one of its 26 runs and in under 272 in four more, and the same sources with a
few bytes in front of the code of the libraries are in between: the time moves with where
the build put code that this section did not change. The gate is not told to pass these
lines; they are here with their counts.

**What stays as it was.** What an expression publishes, when, and in which order; the
errors it reports and logs; the public API of the expressions. An expression that has no
value still reads the default value of its target property once and keeps it, now in the
state it makes for it.

**Other backends.** All of it is in `ferroui_base`; the expressions do not know what
draws their targets, and Skia, Vello and ProGPU start with the same smaller heap.

**Tests.** `binding_typed_expression_tests.rs`:
`an_expression_makes_the_state_few_expressions_have_with_the_first_of_it` (the three
sizes; a value, a null value and no error make nothing; an error makes the state, is read
back and is taken away by the next value without one) and
`a_template_binding_that_follows_its_parent_makes_no_rare_state` (bound to a control with
a templated parent and following it; the default value of a binding that lost its parent
is kept in the state).

### 9.62 An effective value keeps its base value only where an animation is over it

The second row of the table of section 9.61 is the effective values: 134,509 of them at
the show of 1,600 templated controls, 19.77 MB, 154 bytes each on average. An effective
value is what a property of an element currently is, with the priority it came from. It
also has a base value: what the property would be without its animations, which is what
a transition starts from and what `get_base_value` returns.

**What an effective value carried.** Two values of the property's type, the value and the
base value, each with its priority, and the two entries they came from, each a `RefCell`
of an option. Nearly every value of a tree has no animation over it, and then the base
value is the value: a second copy of a thickness, a brush reference or a string, kept in
step with the first by a clone and a comparison in every set.

**The change.** The base value is a field only of a value that has one of its own.

- `EffectiveValueState::base_is_value` says that the base value is the value. It is set
  by a set at a priority that is a base priority (local value or below) which nothing
  above overrides, and cleared by an animation that takes the value alone.
- `EffectiveValue<T>::base_value` is an `OptionCell<Rc<T>>` (section 9.40), empty while
  the flag is set and while there is no base value at all. It is filled when an
  animation is put over a value (the value that was moves there), and emptied when the
  last animation leaves and the base value becomes the value again.
- The two entries are `OptionCell`s as well.

The three states are told apart by the flag and the cell: neither (no base value: an
animation alone), the flag (the base value is the value), the cell (a base value of its
own, under an animation). Both at once is not a state, and the tests assert it wherever
they read one.

| Bytes | Before | After |
| --- | ---: | ---: |
| `EffectiveValue<bool>` | 120 | 96 |
| `EffectiveValue<f64>` | 128 | 96 |
| `EffectiveValue<Option<BoxedValue>>` | 144 | 104 |
| `EffectiveValue<Thickness>` | 176 | 120 |

A set without an animation over it now makes one clone and one comparison of the value
fewer than it did.

**Measured** with the census of section 9.61 (what the show of 1,600 templated controls
leaves allocated), on a branch with sections 9.61 to 9.66 together against section 9.61
alone. The five sections change different owners, so each is read from its own rows; the
whole and the gate are at the end of section 9.66.

| Left by the show | MB before | MB after | blocks |
| --- | ---: | ---: | ---: |
| `ValueStore::create_effective_value` | 19.77 | 15.21 | 134,509 |

119 bytes a value where they were 154, 4.56 MB.

**What stays as it was.** The value, the base value and their priorities as every reader
sees them (`get_value`, `get_base_value`, the changes raised to
`on_property_changed_core` with their old and new base values, the transitions that start
from the base value); coercion, which coerces both. The construction and the coercion
oracles of the tests, which state the rules of upstream's `EffectiveValue` member by
member, run against the new representation unchanged in what they expect.

**Other backends.** All of it is in `ferroui_base`.

**Not upstream.** Upstream's `EffectiveValue<T>` has both values inline; `DEVIATIONS.md`
has the row.

**Tests.** `effective_value_base_tests.rs`:
`an_effective_value_has_no_field_for_a_base_value_that_is_the_value` (the sizes),
`a_value_without_an_animation_over_it_is_kept_once` (counted by the live copies of a
value type that counts them), `an_animation_over_a_value_leaves_the_value_as_the_base_value`
and `a_value_set_under_an_animation_that_came_first_is_the_base_value_alone`; the
construction and coercion suites of the effective values (sections 9.28 and 9.59).

### 9.63 The logical children of an element are read without making their collection

The collection of the logical children of an element is made by the first to ask for it
(`StyledElement::logical_children`): a list, the vector it shares with its snapshots, and
the handler that keeps the logical tree, three blocks and about 210 bytes. That is right
for the code that adds a child. It was also what a read cost, and one read is made of
every element of every template: `TemplatedControl::apply_templated_parent` gives an
element its templated parent and walks on to its logical children. Most elements of a
template are leaves (a text, a rectangle, a path, a presenter without content), and each
of them kept from then on the collection the walk had asked for. The census of the start
of section 9.61 gave that function the lists of 12,008 elements:

| Left by the show of 1,600 templated controls | MB | blocks |
| --- | ---: | ---: |
| Lists made by `apply_templated_parent` | 1.56 | 24,016 |
| Their handlers | 0.92 | 12,008 |

**The change.** `StyledElement::logical_children_snapshot` gives the children of an
element that has a collection and `None` for one that never had it, and
`logical_children_count` the number; neither makes anything. They are what
`Visual::visual_children_snapshot` and `visual_children_count` are for the visual
children. The readers ask them: `apply_templated_parent`, the members of
the logical tree extensions (`get_logical_children`, `get_logical_siblings`,
`get_logical_descendants`, `find_logical_descendant_of_type`), the group of a radio
button, the scroll viewer a selection adapter looks for and the recycled rows of a
`TreeDataGrid` presenter. `logical_children` is unchanged and is for the code that adds
or removes.

**Measured** as in section 9.62:

| Left by the show | MB before | MB after | blocks before | blocks after |
| --- | ---: | ---: | ---: | ---: |
| `FerroList::new` | 6.85 | 5.29 | 104,734 | 80,718 |
| `FerroList::add_collection_changed` | 3.48 | 2.56 | 45,626 | 33,618 |
| `TemplatedControl::apply_templated_parent` | 0.37 | none | 12,008 | none |

The 24,016 blocks of the lists and the 12,008 handlers are gone, and with them the 12,008
blocks of 32 bytes the function itself was counted for: 2.85 MB and 48,032 blocks.

**What stays as it was.** What a read returns: an element without a collection has no
children. The collection, its handler and the order of the logical tree events of an
element that gets a child. The public API: two methods are new.

**Other backends.** All of it is in `ferroui_base` and the controls.

**Not upstream.** Upstream makes the collection with the element. Here it is made for
the first to ask, and this section is the read that does not count as asking.

**Tests.** `logical_extensions_tests.rs`:
`reading_the_children_of_a_leaf_makes_it_no_collection` (the readers on a leaf and on its
tree, then the same readers after the first child). `templated_control_tests.rs`:
`templated_children_without_children_get_no_logical_children_collection` (a template of a
decorator, a panel and two leaves: all four have the templated parent, and the leaves no
collection).

### 9.64 A style instance keeps what only a style with animations needs in a box

A style that matches a control leaves an instance on it: a value frame with the entries of
its setters and the activator of its selector (`StyleBase::try_attach_instance`). The
census of the start of section 9.61 has 38,416 of them, 240 bytes each with the counts of
their `Rc`, 8.79 MB.

128 of the 224 bytes of a `StyleInstance` were four fields that an instance of a theme
style never uses: the setter instances that are no value entries, the animations of the
style, what applying them made, and the subject that triggers them. A style of value
setters, which is nearly every style of a theme, has entries and an activator and nothing
else.

**The change.**

- `StyleInstance` keeps the four in a box of their own (`StyleInstanceExtras`), made for
  the first of them (`update_extras`). An instance of value setters alone has no box and
  one word for it.
- `ValueFrameBase::owner` is an `OptionCell` instead of a `RefCell` of an option: one word
  less in every frame, the style instances and the others.

| Bytes | Before | After |
| --- | ---: | ---: |
| `StyleInstance` | 224 | 112 |
| `ValueFrameBase` | 64 | 56 |
| `ImmediateValueFrame` | 72 | 64 |

**Measured** as in section 9.62:

| Left by the show | MB before | MB after | blocks before | blocks after |
| --- | ---: | ---: | ---: | ---: |
| `StyleBase::try_attach_instance` | 8.79 | 5.87 | 38,416 | 76,832 |
| `ValueFrameBase::reserve` | 1.18 | none | 38,416 | none |

The second row is the vector of the entries of an instance, which the build with this
section counts for the first: the same 76,832 blocks, 9.97 MB before and 5.87 MB after.

**What stays as it was.** What an instance does: the order of its entries, its
activation, its animations and their disposal on detach. An instance with animations pays
one allocation more, once. No public API changes.

**Other backends.** All of it is in `ferroui_base`.

**Not upstream.** Upstream's `StyleInstance` has the four as fields; the fields and what
they do are the same, and where they are kept is not.

**Tests.** `style_animation_tests.rs`: `only_a_style_instance_with_animations_keeps_extras`
(of two instances with the same activator only the one of the style with an animation has
extras; both are activated and deactivated together, the animation runs and stops, and
both are gone on detach; the sizes of a frame and of an instance are held against their
fields).

### 9.65 The layers of an element keep what few elements have behind one word

The elements themselves are the largest owner of the census of section 9.61:
`type_system::instantiate` leaves 39.08 MB, 29,229 elements of 1,402 bytes on average. An
element carries the fields of every layer below its class (`FerroObject`, `Animatable`,
`StyledElement`, `Visual`, `Layoutable`, `Interactive`, `InputElement`), and several of
those fields are state that few elements ever have: every text block had 120 bytes for
transitions it is never given.

**The change.** Such state is kept behind one word and made when it is first needed.

| Layer | What | Before | After |
| --- | --- | ---: | ---: |
| `Animatable` | The transitions: their states, the subscriptions to the collection, the instance being applied, the context (`TransitionData`) | 120 | 8 |
| `Visual` | The subscriptions to the render transform and to the values that affect the rendering (`VisualSubscriptions`) | 64 | 8 |
| `Visual` | The composition visual of the children | 16 | 8 |
| `Layoutable` | The subscription to the layout manager for `layout_updated` | 32 | 8 |
| `InputElement` | The attachment of an interactive effect | 40 | 16 |
| `StyledElement` | The name | 32 | 16 |
| `StyledElement` | The resources | 16 | 8 |

- The transitions are in a `OnceCell` of a box, with the cells they had inside it: a
  transition that is applied calls back into the object, and the context is entered across
  that call, so the data has to stay where it is while it is read. The box is made by the
  first transitions that are added while transitions are enabled, and stays. The path of
  every property change reads one pointer and returns where there is no box.
- The subscriptions of a visual are in an `OptionCell` of a box that stays once made: a
  visual whose brush changes with every frame makes it once. Removing a subscription from
  a visual that has none makes no box. They are not part of the composition extras of the
  visual, whose existence says that the visual needs a composition visual of its own.

The layers, each with the layers below it:

| Bytes | Before | After |
| --- | ---: | ---: |
| `Animatable` | 440 | 336 |
| `StyledElement` | 712 | 584 |
| `Visual` | 1,016 | 824 |
| `Layoutable` | 1,304 | 1,088 |
| `Interactive` | 1,336 | 1,120 |
| `InputElement` | 1,408 | 1,160 |

**Measured** as in section 9.62:

| Left by the show | MB before | MB after | blocks before | blocks after |
| --- | ---: | ---: | ---: | ---: |
| `type_system::instantiate`, with `RepeatButton::new` | 40.45 | 35.34 | 30,029 | 30,043 |
| `Visual::update_affects_render_subscription` | 0.85 | 1.15 | 15,206 | 21,609 |
| `Animatable::subscribe_to_collection` | 0.07 | 0.16 | 1,602 | 2,403 |
| `Layoutable::subscribe_layout_updated` | 0.01 | 0.02 | 401 | 802 |

The first row is the elements: 1,233 bytes on average where they were 1,412 (the 800
repeat buttons of the scene are counted for their constructor in the first build and for
`instantiate` in the second, so the row has both). The other rows are the boxes of the
elements that have the state: 6,403 visuals with a subscription, 801 objects with
transitions and 401 elements with a `layout_updated` handler. 5.11 MB less in the
elements and 0.40 MB more in the boxes.

**The blocks.** The census counts the bytes that were asked for. What the process keeps is
the block the allocator gives, and above 1,008 bytes the allocator of macOS has four block
sizes for each doubling: 1,024, 1,280, 1,536, 1,792, 2,048, 2,560 and so on (`malloc_size`
of blocks of every size). An element is allocated with its two counts, 16 bytes, and nearly
every element type moves to the size below:

| Element, with its counts | Bytes before | Bytes after | Block before | Block after |
| --- | ---: | ---: | ---: | ---: |
| `ScrollViewer` | 1,888 | 1,640 | 2,048 | 1,792 |
| `Border` | 1,880 | 1,632 | 2,048 | 1,792 |
| `TextBlock`, `ContentPresenter` | 1,848 | 1,600 | 2,048 | 1,792 |
| `Grid` | 1,840 | 1,592 | 2,048 | 1,792 |
| `ScrollBar`, `Slider` | 1,816 | 1,568 | 2,048 | 1,792 |
| `Button`, `CheckBox`, `ToggleButton` | 1,760 | 1,512 | 1,792 | 1,536 |
| `Rectangle`, `Path` | 1,728 | 1,480 | 1,792 | 1,536 |
| `ItemsPresenter` | 1,680 | 1,432 | 1,792 | 1,536 |
| `ContentControl`, `Thumb` | 1,592 | 1,344 | 1,792 | 1,536 |
| `Panel`, `StackPanel`, `Canvas` | 1,576 | 1,328 | 1,792 | 1,536 |
| `RepeatButton` | 1,776 | 1,528 | 1,792 | 1,792 |
| `TextBox` | 2,032 | 1,784 | 2,048 | 2,048 |

So an element of nearly every type keeps 256 bytes less, which is a little more than the
248 bytes it asks less for. `RepeatButton` is 8 bytes and `TextBox` 8 bytes short of the
size below; section 9.67 takes them there.

**Two lines of the gate in time alone.** The gate of this change alone against the commit
before it has two lines over tolerance, with the instructions of the base, in benchmarks
that read 10,000 controls that are not in the cache:

| Read of 10,000 controls | Before | After | Time | Instructions |
| --- | ---: | ---: | ---: | ---: |
| `ControlRead.hot_copy` | 4.45 ns | 2.38 ns | -46.5 % | +0.00 % |
| `ControlRead.unset_beside_values` | 6.89 ns | 6.24 ns | -9.4 % | +0.00 % |
| `ControlRead.local_value` | 5.95 ns | 5.00 ns | -16.0 % | +0.00 % |
| `ControlRead.non_copy_value` | 8.66 ns | 7.41 ns | -14.4 % | +0.00 % |
| `ControlRead.inherited_unheld` | 4.15 ns | 3.48 ns | -16.1 % | +0.00 % |
| `ControlRead.attached_unset` | 7.11 ns | 6.25 ns | -12.1 % | +0.00 % |
| `ControlRead.inherited_held` | 10.29 ns | 12.89 ns | +25.3 % | +0.65 % |
| `TextBlockConstraintBenchmark.measure_then_arrange_rounded[Texts=Paragraph]` | 2.712 us | 3.163 us | +16.6 % | +0.00 % |

Six reads get faster and one slower; the same reads of 16 controls, which stay in the
cache, do not move. The two lines stayed in a second run, so they were checked as section
8.1 asks, and a step further:

- *The code.* The read of an inherited value touches no field of this change, and the
  value store of an element is at the same offset before and after (the layouts of both
  builds, `-Zprint-type-sizes`).
- *Where the blocks are.* The 10,000 borders of the benchmark are made one after another.
  Their blocks are 2,048 bytes apart before and 1,792 after (the addresses in both
  builds). The blocks of their values and of their inherited lookups are where they were,
  192 and 96 bytes apart in both.
- *The block size alone.* The commit of this change against itself with 192 unused bytes
  at the end of `Border` and `TextBlock`, which puts them back into blocks of 2,048 bytes:
  `inherited_held` 15.17 to 10.61 ns, `Paragraph` 3.155 to 2.766 us, `hot_copy` 2.87 to
  4.28 ns. All three go back to what the base measures.

So the lines are what a walk over blocks 1,792 bytes apart costs on this processor against
one over blocks 2,048 bytes apart: the same instructions over the same fields at other
addresses, faster for six reads and slower for two. Nothing of the change is slower by
itself, and the tree of an application is not 10,000 blocks at one distance. The lines are
recorded here as they are; the gate is not told to pass them.

**What stays as it was.** What the elements do: transitions run, are interrupted and
removed as before, a visual hears the changes of its brushes, effects and transforms, and
`layout_updated` is raised. An object with transitions, a visual with a subscription and
an element with a `layout_updated` handler pay one allocation more, once. No public API
changes.

**Other backends.** All of it is in `ferroui_base`.

**Not upstream.** Upstream has these as fields of the classes; what they hold is the
same.

**Tests.** `transitions_tests.rs`: `only_an_object_with_transitions_keeps_data_for_them`.
`visual_render_tests.rs`:
`only_a_visual_with_a_value_that_tells_its_changes_keeps_subscriptions`. The transition,
rendering, layout, effect and resource suites cover the rest.

### 9.66 The activator of a class selector is the listener of the classes of its control

A control has an activator for every style with a class selector that matches its type
(`TypeNameAndClassSelector`), whether or not it has the class: the activator is what
turns the style on when the class is set. The census of the start of section 9.61 has
45,204 of them, 104 bytes each with the counts of their `Rc`, 4.48 MB, and 45,204 closures
of 24 bytes beside them, 1.03 MB: what the classes of the control called when they
changed was a routine that held the activator weakly and called it.

**The change.**

- `Classes` tells objects (`IClassesChangedListener`, internal to `ferroui_base`), and a
  `StyleClassActivator` is added as itself (`add_changed_listener`): no closure, no block.
  `Classes::add_listener` takes a routine as before and wraps it.
- The token the activator listens with is an `Option<NonZeroU64>`: the tokens of a
  `HandlerList` start at one, so none needs no word of its own.
- The sink of `StyleActivatorBase` is an `OptionCell` instead of a `RefCell` of an option:
  no borrow flag, in every activator and not only those of classes.

| Bytes | Before | After |
| --- | ---: | ---: |
| `StyleClassActivator` | 88 | 72 |
| `StyleActivatorBase` | 32 | 24 |

**Measured** as in section 9.62:

| Left by the show | MB before | MB after | blocks before | blocks after |
| --- | ---: | ---: | ---: | ---: |
| The activators (`TypeNameAndClassSelector`, `evaluate`) | 4.48 | 3.79 | 45,204 | 45,204 |
| Their closures (`StyleClassActivator`, `initialize`) | 1.03 | none | 45,204 | none |

1.72 MB and 45,204 blocks.

**Sections 9.61 to 9.66 together.** What the show of 1,600 templated controls leaves
allocated:

| | bytes | blocks |
| --- | ---: | ---: |
| Before section 9.61 | 192,057,582 | 1,453,268 |
| Section 9.61 | 180,032,550 | 1,456,096 |
| Sections 9.61 to 9.66 | 160,852,624 | 1,368,851 |

16.2 per cent of the bytes and 84,417 blocks less than before section 9.61.

**The gate** (section 8.1), run once for sections 9.62 to 9.66 together on top of section
9.61, against the commit before section 9.61:

| Part | Metrics | Over tolerance |
| --- | ---: | --- |
| Framework | 171 | 3 (below) |
| Counters, gauntlet, frames | 130 | none |
| TreeDataGrid | 71 | none |
| Window | 15 | none |

The start of 1,600 templated controls in that run:

| `startup/controls` | Before | After | |
| --- | ---: | ---: | ---: |
| `show_mb` | 198.0 | 166.9 | -15.7 % |
| `startup_mb` | 285.0 | 252.8 | -11.3 % |
| `show_ms` | 203.4 | 195.9 | -3.7 % |
| `startup_ms` | 262.6 | 254.8 | -3.0 % |

The three framework lines:

- `ControlRead.inherited_held[Objects=10000]` and
  `TextBlockConstraintBenchmark.measure_then_arrange_rounded[Texts=Paragraph]`, in time
  alone. They stayed in a second run and are the block size of section 9.65, where they
  are followed to their cause.
- `ResourceLookup.find_merged[Depth=8, Merged=16]`, +6.3 per cent of instructions with the
  time unchanged: the hash of a resource key was a call where it had been inlined into the
  lookup of a dictionary. No code of that path changed, and the build of section 9.61
  alone has the call as well. Marking the hash and the comparison of `ResourceKey`
  `#[inline]` was tried and does not bring the count back (5,549 instructions without it,
  5,616 with it, against 5,220 before section 9.61), so it was not made; the count of
  today is the base of the gate from here. What would take more off that lookup than the
  line added is hashing the key once for a lookup through merged dictionaries, which
  hashes it for each of them today.

**What stays as it was.** When an activator is told and what it tells its sink. The
classes hold the activator that listens, where they held a closure with a weak reference
to it: until it unsubscribes, which a style instance does on detach, or until the control
goes away. The activator holds its control weakly, so the two make no cycle. No public API
changes.

**Other backends.** All of it is in `ferroui_base`.

**Not upstream.** Upstream's activator is the listener of the classes as well
(`IClassesChangedListener`); this section brings the port back to that shape. The option
cell and the token are of this port.

**Tests.** `classes.rs`: `an_object_that_listens_is_notified_and_held_until_it_is_removed`.
`style_class_activator.rs`:
`the_activator_listens_to_the_classes_itself_while_it_is_subscribed` (one listener and the
activator held while subscribed, the sink told once for each change of the match, nothing
after unsubscribing, and let go when the control goes away),
`an_activator_keeps_no_word_for_what_is_absent`.

### 9.67 An element fits the block below: parents without a borrow flag, rare lists behind a word

Section 9.65 showed that what the process keeps for an element is the block the allocator
gives it, one of four sizes for each doubling (1,280, 1,536, 1,792, 2,048), and that
several element types asked for a little more than the size below:

| Element, with its counts | Bytes | Block | Over the block below |
| --- | ---: | ---: | ---: |
| `TextBox` | 1,800 | 2,048 | 8 |
| `RepeatButton` | 1,544 | 1,792 | 8 |
| `ScrollBar`, `Slider` | 1,584 | 1,792 | 48 |
| `Grid` | 1,608 | 1,792 | 72 |
| `TextBlock`, `ContentPresenter` | 1,616 | 1,792 | 80 |
| `Border` | 1,648 | 1,792 | 112 |
| `ScrollViewer` | 1,656 | 1,792 | 120 |
| `Control` | 1,312 | 1,536 | 32 |
| `Panel`, `StackPanel`, `Canvas` | 1,344 | 1,536 | 64 |
| `Decorator` | 1,352 | 1,536 | 72 |
| `ContentControl`, `Thumb` | 1,360 | 1,536 | 80 |
| `Track` | 1,400 | 1,536 | 120 |

So the bytes that matter are the ones between an element type and the size below it. The
fields of the layers were read again for words that buy nothing.

**The change**, in three parts, all in the fields of the layers.

1. *A parent is a cell without a borrow flag.* The visual parent, the logical parent, the
   logical root, the templated parent, the inheritance parent, the inheritance ancestor of
   the value store and the presentation source of a visual were a `RefCell` of an option:
   the value and eight bytes of borrow flag. Each is read by upgrading or cloning and
   written whole, which is what `OptionCell` is for (section 9.40). A read that calls out
   while it holds the value (the renderer asked whether it keeps a departed composition
   visual, the layout scaling of the presentation source) clones the handle first, so what
   it calls can read the field.
2. *The local value bindings of a value store are made with the first one.* The store kept
   two lists, the local value bindings and those of them that are binding expressions: 64
   bytes of every object, used by 2,421 of the 30,043 elements of the scene. They are one
   box behind a `OnceCell` (`LocalBindings`). The questions about them (is there one for
   this property, which expression) answer without it where there is none.
3. *The events few elements have a handler for are made with the first handler.* A handler
   list is one word. `StyledElement` had six and `Visual` three. Attached to and detached
   from the logical tree, the data context changed and initialized are one box of the
   styled element; attached to and detached from the visual tree and the effective
   visibility changed are one box of the visual (`RareEvents`, a `OnceCell` of a box each).
   The resources changed and the theme variant changed stay in the element: every dynamic
   resource subscribes to them, 15,248 lists in the scene.

152 bytes less for every element:

| Bytes | Before | After |
| --- | ---: | ---: |
| `FerroObject` (its value store 216 to 152) | 320 | 248 |
| `Animatable` | 336 | 264 |
| `StyledElement` | 584 | 464 |
| `Visual` | 824 | 672 |
| `Layoutable` | 1,088 | 936 |
| `InputElement` | 1,160 | 1,008 |

| Element, with its counts | Bytes before | Bytes after | Block before | Block after |
| --- | ---: | ---: | ---: | ---: |
| `TextBox` | 1,800 | 1,648 | 2,048 | 1,792 |
| `ScrollViewer` | 1,656 | 1,504 | 1,792 | 1,536 |
| `Border` | 1,648 | 1,496 | 1,792 | 1,536 |
| `TextBlock`, `ContentPresenter` | 1,616 | 1,464 | 1,792 | 1,536 |
| `Grid` | 1,608 | 1,456 | 1,792 | 1,536 |
| `ScrollBar`, `Slider` | 1,584 | 1,432 | 1,792 | 1,536 |
| `RepeatButton` | 1,544 | 1,392 | 1,792 | 1,536 |
| `Track` | 1,400 | 1,248 | 1,536 | 1,280 |
| `ContentControl`, `Thumb` | 1,360 | 1,208 | 1,536 | 1,280 |
| `Decorator` | 1,352 | 1,200 | 1,536 | 1,280 |
| `Panel`, `StackPanel`, `Canvas` | 1,344 | 1,192 | 1,536 | 1,280 |
| `Control` | 1,312 | 1,160 | 1,536 | 1,280 |
| `Button`, `CheckBox`, `ToggleButton` | 1,528 | 1,376 | 1,536 | 1,536 |
| `Rectangle`, `Path` | 1,496 | 1,344 | 1,536 | 1,536 |
| `ItemsPresenter` | 1,448 | 1,296 | 1,536 | 1,536 |

The last three rows stay in their block, 96, 64 and 16 bytes over the one below; section
9.68 takes them there.

**The order of the fields of a value store was measured and left to the compiler.** With
152 bytes less, the fields a read touches (the effective values, the inherited lookups and
their generation) are no longer in one cache line of 128 bytes: the compiler puts the
lookups across the end of the first one. A store with the order written out (`repr(C)`:
the generation, the ancestor, the effective values and the lookups in the first 88 bytes)
against the store as the compiler lays it out, the reads of 10,000 controls that are not in
the cache: the inherited read of a held value 9.44 to 8.90 ns, that of a value nobody holds
2.49 to 2.72 ns, a value that is not copied 6.13 to 6.37 ns, the other five within a
fiftieth of a nanosecond; the eight together 40.78 ns on both sides. It moves time from one
read to another and wins nothing, so the order stays the compiler's.

**Measured** as in section 9.62, against sections 9.61 to 9.66:

The census and the gate of this change and of the five after it are at the end of section
9.72.

**A parent is read where it is.** A read of an option cell takes the value out, reads it
and puts it back, which is more than the borrow flag it replaced where the value is only
looked at. The parents of an element are read in every walk up a tree, and the first gate
of this change said so: the effective viewport of 1,000 listeners, which reads the visual
parent of each, took 9.3 per cent more instructions
(`LayoutListeners.effective_viewport_idle`). A cell of a weak handle now upgrades it in
place (`OptionCell::upgrade`), and `is_some` looks without taking. Both read through the
pointer of the cell, in two lines of `unsafe`: the cell is not `Sync`, and an upgrade
reads and writes the counts of the allocation the handle points to and runs no code of the
object, so nothing can write to the cell while it is looked at. The eight reads of a
parent use it (the visual parent, the logical parent and root, the templated parent, the
inheritance parent and ancestor, the owner of a value frame, the target of a binding
expression). The same benchmark then takes 10.0 per cent fewer instructions than before
the change, and `effective_viewport_moved` 3.6 per cent fewer.

**One frame scene in time alone.** `frames/reorder` (a wrapping panel of thousands of
tiles, two of which change places in every frame) is over tolerance in the UI thread and
in wall time, in every run:

| `frames/reorder`, a frame | Before | This change alone | Sections 9.67 to 9.72 |
| --- | ---: | ---: | ---: |
| UI thread | 1.34 ms | 1.62 ms (+20.7 %) | 1.65 ms (+23.3 %) |
| Render thread | 2.39 ms | | 2.35 ms (-1.4 %) |
| Wall time | 2.39 ms | | 3.27 ms (+36.5 %) |

The checks of section 8.1:

- *The instructions.* The scene retires the same instructions on both sides: 19.45 and
  19.30 thousand million in two runs of the base, 19.31 and 19.34 with the change
  (`/usr/bin/time -l` of the benchmark of the scene, the whole process). The cycles are 3
  to 5 per cent more.
- *The block size alone.* The change with 152 unused bytes at the end of every element,
  which puts the elements back into the blocks they had, against the base, three runs of
  each side twice: 1.30 to 1.44 ms of UI thread and 2.36 to 2.50 ms of wall time a frame,
  where the base has 1.24 to 1.35 and 2.36 to 2.48, and the change without the bytes 1.40
  to 1.57 and 2.84 to 3.19.
- *What the wall time is.* The scene runs without a display clock, as fast as its two
  threads go. On the base a frame takes what the render thread takes (2.39 ms of wall
  time, 2.39 ms of render thread): the UI thread has its next batch ready before the
  render thread asks. With the change the render thread waits for the batch in every
  frame (3.27 ms of wall time, 2.35 ms of render thread), though the UI thread works 1.65
  ms of them.

So the line is the walk over the tiles in blocks at another distance, a few per cent of
cycles as in section 9.65, and what the hand-over between the two threads of a scene
without a display clock makes of them. Nothing of the change does more work. The line is
recorded as it is; the gate is not told to pass it. That the wall time of the scene turns
on a few per cent of its UI thread is a finding of its own, for the frame pacing.

**What stays as it was.** What the fields hold and when the events are raised. An element
without a handler for those events reads one pointer where it read the list; one with a
handler pays one allocation, once, and the box stays. A local value binding pays the box
of the two lists once for its object. No public API changes.

**Other backends.** All of it is in `ferroui_base`.

**Not upstream.** Upstream has these as fields of the classes; what they hold is the
same.

**Tests.** `tree_tests.rs`:
`only_an_element_with_a_handler_keeps_the_events_few_elements_have_one_for` (two leaves
through the same life in the trees: the one with handlers hears all of it, the other one
makes no box, and a handler taken away hears nothing).
`ferro_object_tests_binding.rs`:
`only_an_object_with_a_local_value_binding_keeps_the_lists_of_them`. The tree, binding,
styling and rendering suites cover the rest.

### 9.68 A control keeps what few controls have behind one word

After section 9.67 `Button`, `Rectangle`, `Path` and `ItemsPresenter` were 96, 64 and 16
bytes over the block below theirs, and `Control` had four fields that few controls ever
use, 120 bytes of every control:

| Field | Bytes | Used by |
| --- | ---: | --- |
| The focus adorner | 24 | A control that has the keyboard focus from the keyboard |
| The handlers of a context flyout | 24 | A control with a context flyout |
| The handlers of a context menu | 48 | A control with a context menu |
| The automation peer | 24 | A control an accessibility client asked about |

**The change.** The four are one box (`RareState`) behind a `OnceCell`, made with the first
of them. A control without any reads one pointer where it read the field; taking away a
context menu or a context flyout that was never set makes no box. The cells of the
handlers were handed out by `Control`; it now has a method that takes them and one that
sets them, so that the read does not make the box.

112 bytes less for every control:

| Element, with its counts | Bytes before | Bytes after | Block before | Block after |
| --- | ---: | ---: | ---: | ---: |
| `Button`, `CheckBox`, `ToggleButton` | 1,376 | 1,264 | 1,536 | 1,280 |
| `Rectangle`, `Path` | 1,344 | 1,232 | 1,536 | 1,280 |
| `ItemsPresenter` | 1,296 | 1,184 | 1,536 | 1,280 |
| `Border` | 1,496 | 1,384 | 1,536 | 1,536 |
| `TextBlock`, `ContentPresenter` | 1,464 | 1,352 | 1,536 | 1,536 |
| `Grid` | 1,456 | 1,344 | 1,536 | 1,536 |
| `Panel`, `StackPanel`, `Canvas` | 1,192 | 1,080 | 1,280 | 1,280 |

The last four rows stay in their block and come closer to the one below; sections 9.69 to
9.71 take the first three of them there.

**One line of the gate in instructions.** `ScrollContent.offset[Rows=1000]` (the offset of a
scroll viewer over 1,000 rows changes) takes 224,482 instructions before sections 9.67 to
9.72 and 232,474 with them, 8 for a row and 3.6 per cent more; its time is inside its
tolerance. What was established, each branch against the same base:

| Branch | Instructions of `ScrollContent.offset` |
| --- | ---: |
| Section 9.67 alone | -0.08 % |
| Section 9.72 alone | +0.01 % |
| Sections 9.67 and 9.69 | -0.04 % |
| Sections 9.67 and 9.70 | -0.03 % |
| Sections 9.67 and 9.71 | -0.05 % |
| Sections 9.67 to 9.71 before the parent read of section 9.67 | +0.04 % |
| Section 9.67 and this section | +3.55 % |
| The same, `Control` padded back to its size | +3.48 % |

So it needs this change and the parent read of section 9.67 together, it is not the size of
the control, and no code of this change is on that path: layout reads neither the focus
adorner nor the context handlers nor the automation peer. Forcing the two reads of the
option cell inline, and the walk to the visual parent of `Visual::elided_origin` written
without a closure, do not move it. It is in the code the compiler makes of the controls
crate for that combination; which function was not found. The line is recorded as it is,
and the gate is not told to pass it.

**What stays as it was.** When a focus adorner is built and removed, what the context menu
and the context flyout handle, and when an automation peer is made. A control with one of
them pays one allocation, once, of 128 bytes. No public API changes.

**Other backends.** All of it is in `ferroui_controls`.

**Not upstream.** Upstream has these as fields of `Control`; what they hold is the same.

**Tests.** `context_menu_tests.rs`:
`only_a_control_with_a_context_menu_keeps_the_state_few_controls_have`. The context menu,
flyout, focus and automation suites cover the rest.

### 9.69 A border makes its renderer with the first render that has something to draw

A `Border` and a `ContentPresenter` each held a `BorderRenderHelper`, 144 bytes: the
geometries, the pen and the values it was last asked to draw with. An element with no
background, no border brush and no shadow never asks it for anything: `DrawingContext`
leaves a draw without a brush, a visible pen and a shadow out. A content presenter is such
an element nearly always, and so is a border that is there for its padding or its layout.

**The change.** The renderer of the two is one word and a box made by the first render
that has a brush or a shadow (`LazyBorderRenderHelper`, in the crate). A render with none
returns before it, where it updated the geometries of the renderer for nothing. What is
drawn is the same. `BorderRenderHelper` and its public API are untouched; the other
elements that hold one (a layout panel, the ink toolbar, the text field border of the
Material theme) keep it as a field.

136 bytes less for every border and content presenter:

| Element, with its counts | Bytes before | Bytes after | Block before | Block after |
| --- | ---: | ---: | ---: | ---: |
| `Border` | 1,384 | 1,248 | 1,536 | 1,280 |
| `ContentPresenter` | 1,352 | 1,216 | 1,536 | 1,280 |

A border that draws keeps 1,280 and 176 bytes where it kept 1,536.

**What stays as it was.** What a border and a content presenter draw, and when. One that
draws pays one allocation, once, of 176 bytes, and reads one pointer more in its render;
the gate below has the frames. No public API changes.

**Other backends.** All of it is in `ferroui_controls`.

**Not upstream.** Upstream has the renderer as a field of both classes.

**Tests.** `compositor_hit_testing_tests.rs`:
`only_a_border_with_something_to_draw_makes_its_renderer` (a border with a background
inside the compositor makes its renderer, the one without does not until it is given a
brush).

### 9.70 The extended data of a grid is in a box made on demand

A grid kept its extended data (the definitions, the cell caches and the cell groups)
inline behind a `OnceCell`: 168 bytes of every grid, also of one without definitions, which
never makes it. With sections 9.67 and 9.68 a grid with its counts was 1,344 bytes, 64 over
the block of 1,280, and the start of 1,600 templated controls has 3,201 of them.

**The change.** The extended data is a box made on demand, as upstream has it in an object
of its own. A grid with definitions pays one allocation of 160 bytes when they are first
read. 160 bytes less for every grid: 1,184 with its counts, in a block of 1,280.

**What stays as it was.** When the extended data is made and what it holds. No public API
changes.

**Other backends.** All of it is in `ferroui_controls`.

**Tests.** `grid_tests.rs`: `a_grid_without_definitions_makes_no_extended_data`.

### 9.71 A text block keeps its layout state in cells without a borrow flag

With sections 9.67 and 9.68 a `TextBlock` with its counts was 1,352 bytes, 72 over the
block of 1,280.

**The change.**

| Field of `TextBlock` | Before | After |
| --- | ---: | ---: |
| The text layout | 16 | 8 |
| The run properties | 24 | 16 |
| The paragraph properties | 24 | 16 |
| The text run cache | 16 | 8 |
| The subscription to the inlines | 32 | 8 |
| The subscription to the font features | 32 | 8 |

The first four are read by cloning and written whole: an `OptionCell` (section 9.40), eight
bytes less than a `RefCell` of an option. The two subscriptions, which few text blocks
have, are a box each. 80 bytes less for every text block: 1,272 with its counts, in a block
of 1,280.

`OptionCell` was private to `ferroui_base` and is public in `ferroui_base::utilities`, so
that the controls can use it: the one addition to the public API.

**What stays as it was.** When a layout, its properties and its run cache are made, kept
and dropped. A read of the layout clones the handle as before.

**Other backends.** The fields are in `ferroui_controls`, the cell in `ferroui_base`.

**Tests.** The text block, selectable text block and text layout suites.

### 9.72 A binding expression reads its target type from the target property

The second block of the census of section 9.61: `TemplateBindingExpression::new` leaves
10.35 MB in the start of 1,600 templated controls, 45,214 expressions of 224 bytes.

**The change.** Every binding expression kept a copy of the type its values are converted
to (`target_type: Cell<ValueType>`, 32 bytes). It was always the type and the type name of
the target property, or `object` where there is none, set where the property is set.
`UntypedBindingExpressionBase::target_type` reads it from the property: two fields behind
a pointer the expression already has.

| Bytes | Before | After |
| --- | ---: | ---: |
| `UntypedBindingExpressionBase` | 144 | 112 |
| `TemplateBindingExpression` | 224 | 192 |
| `BindingExpression` | 296 | 264 |

`TemplateBindingExpression::new` leaves 8.97 MB where it left 10.35 MB.

**What stays as it was.** What the type is, and when it changes: with the target property.
No public API changes.

**Other backends.** All of it is in `ferroui_base`.

**Tests.** `binding_typed_expression_tests.rs`:
`an_expression_makes_the_state_few_expressions_have_with_the_first_of_it` holds the three
sizes.

**Sections 9.67 to 9.72 together.** The six changes were measured as one branch. The heap
the show of 1,600 templated controls leaves:

| | Before | After |
| --- | ---: | ---: |
| Bytes asked for | 160,852,624 | 151,028,736 (-6.1 %) |
| Kept in the blocks of the allocator (`heap-sites.py --kept`, an estimate) | 160.90 MB | 150.35 MB |
| Elements in blocks of 1,792 bytes | 14,008 | 803 |
| Elements in blocks of 1,536 bytes | 8,011 | 2,803 |
| Elements in blocks of 1,280 bytes | 2 | 18,816 |
| The blocks of the elements | 35.68 MB | 28.49 MB |

`heap-sites.py --kept` counts the blocks the allocator gives instead of the bytes asked
for: every site is taken as blocks of its average size, and a block as the size the
allocator of macOS gives for it.

**The gate** (section 8.1):

| Part | Metrics | Over tolerance |
| --- | ---: | --- |
| Framework | 171 | 1: `ScrollContent.offset`, in instructions (section 9.68) |
| Counters, gauntlet, frames | 130 | 2: `frames/reorder`, UI thread and wall time, in time alone (section 9.67) |
| TreeDataGrid | 71 | none |
| Window | 15 | none |

The TreeDataGrid and window parts are from the run of sections 9.67 to 9.71 before the
parent read of section 9.67 and without section 9.72. The framework table is the median of
three rounds of the base and of two and a half rounds of the branch: a disk fault ended
the last round, and the table was made from the logs of the rounds.

| `startup/controls` | Before | After | |
| --- | ---: | ---: | ---: |
| `show_mb` | 166.8 | 157.7 | -5.5 % |
| `startup_mb` | 252.7 | 243.2 | -3.8 % |
| `show_ms` | 197.7 | 193.1 | -2.3 % |
| `first_frame_ms` | 42.2 | 40.6 | -3.9 % |
| `startup_ms` | 255.0 | 247.9 | -2.8 % |

What the smaller blocks and the cells without a flag do for the walks of a tree:

| Framework benchmark | Before | After | Time | Instructions |
| --- | ---: | ---: | ---: | ---: |
| `ControlRead.inherited_held[Objects=10000]` | 13.16 ns | 8.45 ns | -35.8 % | -2.56 % |
| `ControlRead.inherited_unheld[Objects=10000]` | 3.48 ns | 2.30 ns | -33.9 % | +0.00 % |
| `ControlRead.hot_copy[Objects=10000]` | 2.39 ns | 1.73 ns | -27.6 % | +0.00 % |
| `trees::Lifetime.detach[Tiles=2000]` | 4.520 ms | 3.316 ms | -26.6 % | -2.76 % |
| `trees::Lifetime.attach[Tiles=2000]` | 5.345 ms | 4.000 ms | -25.2 % | -5.86 % |
| `trees::Propagation.font_family[Tiles=2000]` | 1.387 ms | 1.018 ms | -26.6 % | -1.94 % |
| `trees::Lifetime.lay_out[Tiles=2000]` | 7.271 ms | 6.454 ms | -11.2 % | -0.10 % |
| `ElementConstructionBenchmark.create_attach_and_lay_out[Tiles=1000]` | 16.783 ms | 15.215 ms | -9.3 % | -2.74 % |
| `PanelMeasureArrange.canvas[Children=1000]` | 101.440 us | 92.156 us | -9.2 % | +0.27 % |
| `LayoutListeners.effective_viewport_idle[Leaves=1000]` | 6.348 us | 6.658 us | +4.9 % | -10.01 % |

The inherited read of a held value, which section 9.65 left slower by the distance between
its blocks, is faster than before that section.

### 9.73 The size limits of an element are made in the measure and the arrange, not in a call

The search for the scroll line of section 9.68 compared the functions of two builds, and
one that came and went between them was `MinMax::new`: the four limits of an element (its
width and height with their minima and maxima), which `measure_core` and `arrange_core`
make for every element they lay out. It reads six values the element keeps (section 9.28)
and clamps them. Whether the compiler inlined it turned on code that has nothing to do
with it, and on the main branch it was a call.

**The change.** `MinMax::new` is `#[inline(always)]`.

**Measured** against the commit before it (the framework part of the gate, the layout
benchmarks):

| Benchmark | Before | After | Time | Instructions |
| --- | ---: | ---: | ---: | ---: |
| `PanelMeasureArrange.stack_vertical[Children=1000]` | 99.160 us | 90.745 us | -8.5 % | -8.18 % |
| `PanelMeasureArrange.stack_horizontal[Children=1000]` | 97.408 us | 90.165 us | -7.4 % | -8.13 % |
| `PanelMeasureArrange.grid[Children=1000]` | 117.455 us | 105.147 us | -10.5 % | -7.10 % |
| `PanelMeasureArrange.grid_spans[Children=1000]` | 129.378 us | 116.605 us | -9.9 % | -6.91 % |
| `PanelMeasureArrange.dock[Children=1000]` | 114.793 us | 106.456 us | -7.3 % | -7.76 % |
| `PanelMeasureArrange.wrap[Children=1000]` | 100.438 us | 93.729 us | -6.7 % | -7.76 % |
| `PanelMeasureArrange.canvas[Children=1000]` | 101.510 us | 93.743 us | -7.7 % | -8.14 % |
| `PanelMeasureArrange.uniform_grid[Children=1000]` | 91.089 us | 82.122 us | -9.8 % | -8.75 % |
| `NestedDepth.remeasure_rearrange[Depth=200]` | 45.072 us | 43.227 us | -4.1 % | -5.67 % |
| `NestedDepth.remeasure_rearrange_unrounded[Depth=200]` | 42.889 us | 41.188 us | -4.0 % | -6.33 % |
| `SizeChange.wrap[Leaves=1000]` | 72.079 us | 70.233 us | -2.6 % | -5.07 % |
| `SizeChange.stretch_stack[Leaves=1000]` | 101.298 us | 97.432 us | -3.8 % | -3.94 % |
| `SizeChange.star_grid[Leaves=1000]` | 98.237 us | 94.783 us | -3.5 % | -4.04 % |
| `trees::Lifetime.lay_out[Tiles=2000]` | 7.027 ms | 7.303 ms | +3.9 % | -2.45 % |

30 metrics of the layout, scroll, tree and construction benchmarks, none over tolerance.
The scroll line of section 9.68 is not this: `ScrollContent.offset` is at -0.12 per cent
of instructions with it alone, and stays where it was with it on top of sections 9.67 and
9.68.

**What stays as it was.** The limits and where they are made. No public API changes.

**Other backends.** It is in `ferroui_base`.

### 9.74 An element that only moves keeps the arrangement of its inside

Experiment #757 asked whether a scroll can move the content as one unit.
`ScrollContent.offset[Rows=1000]` took about 232,000 instructions on the main branch, 230
for every row of the content, though no row changes its place in the content. The presenter of a
scroll viewer arranges its content at another place when the offset changes, with the size
the content had. `Layoutable::arrange` saw another rectangle and ran `arrange_core`, which
arranges the inside of the element: the stack asked each of its thousand rows to arrange
itself where it already was, and each answered that it is valid. Upstream does the same.

**The change.** An element that is arranged at another place keeps the arrangement of its
inside when all of this holds: its arrangement is valid, the rectangle it is given has the
size of the rectangle it was arranged at, and it is in a visual tree. `arrange_core` then
takes the size the element took last time (the size of its bounds) where it would call
`arrange_override`, and computes the place as it always does, with the margin, the alignment
and the rounding. Nothing the arrangement of the inside reads can have changed: a property
that affects it invalidates the arrangement, a child that desires another size invalidates
the measure of its parent, and an invalid element is not taken this way.

- An element below it whose arrangement is invalid is in the queue of the layout manager and
  is arranged in the same pass, as it is below any valid element.
- An element that is in no tree has no layout manager. A tree that is measured and arranged
  by hand relies on the visit to reach what is invalid below, so it is visited as before
  (a test of the scroll presenter arranges such a tree).
- The classes that override `arrange_core` (the window base, the handle of a text selection,
  the remote widget, the tray icon of Windows) are as they were unless they call the base.
- The flag that says so (`arrange_moved_only`) is a byte among the flags of `Layoutable`,
  where four bytes were free: the element is as large as it was.

The test of an element that stays where it is, which most elements of a pass are, is the
test it was. The arrangement itself moved out of line (`arrange_at`): with it in `arrange`
the function was no longer inlined into the loop of a panel, and a pass that visits four
thousand children for one that changed retired 3 per cent more instructions
(`Invalidation.resize_one_leaf`).

**Measured** against the commit before it (`scripts/perf/gate.py`, 3 rounds):

| Benchmark | Before | After | Time | Instructions |
| --- | ---: | ---: | ---: | ---: |
| `ScrollContent.offset[Rows=1000]` | 9.682 us | 1.182 us | -87.8 % | -90.65 % |
| `ScrollContent.offset[Rows=4000]` (added) | | 1.19 us | | |
| `LayoutListeners.moved[Leaves=1000]` | 11.634 us | 269.39 ns | -97.7 % | -97.67 % |
| `LayoutListeners.effective_viewport_moved[Leaves=1000]` | 23.988 us | 11.793 us | -50.8 % | -53.10 % |
| `SizeChange.wrap[Leaves=1000]` | 69.970 us | 63.679 us | -9.0 % | -11.21 % |
| `trees::Text.narrow_and_lay_out[Labels=2000]` | 45.050 us | 35.032 us | -22.2 % | -24.06 % |
| `Invalidation.resize_one_leaf[Leaves=4000]` | 47.683 us | 46.559 us | -2.4 % | -0.91 % |
| `ScrollContent.content_resized[Rows=1000]` | 18.745 us | 18.503 us | -1.3 % | +0.01 % |
| `ScrollContent.viewport[Rows=1000]` | 3.164 us | 3.178 us | +0.4 % | +0.08 % |
| `frames/reorder`, UI thread and wall time of a frame | 1.822 ms, 3.433 ms | 1.616 ms, 2.604 ms | -11.3 %, -24.1 % | |
| `frames/moves`, UI thread time of a frame | 0.974 ms | 0.900 ms | -7.6 % | |
| TreeDataGrid `forced_stationary_vertical_layouts` | 1.791 us | 1.426 us | -20.4 % | +0.50 % |

The cost of a scroll step no longer depends on the number of rows: a thousand rows and four
thousand take the same 1.2 microseconds. What is left of the step is the presenter, the
content and the offset of the viewer. The gain reaches further than scrolling: a wrap panel
whose rows shift, a child that moves in a canvas, the items after two that change places.

**What stays as it was.** The bounds every element gets, the order in which invalid elements
are measured and arranged by the layout manager, the events of the layout. No public API
changes. The deviation is recorded in `DEVIATIONS.md` (Layout).

**Other backends.** It is in `ferroui_base`.

### 9.75 A child added to a panel makes no list of itself

Experiment #754 asked whether a parent that is given many children can take them in one
operation, and whether anything in the attachment of a child grows faster than the number of
children.

**The benchmark.** `trees::Children` adds 64, 256 and 1,024 children to an empty panel, one
by one (`children().add`) and as one range (`children().add_range`), to a panel a root shows
and to a panel in no tree. The time is that of one child. On the main branch:

| Per child | 64 | 256 | 1,024 |
| --- | ---: | ---: | ---: |
| One by one, attached | 394 ns | 373 ns | 367 ns |
| Range, attached | 283 ns | 273 ns | 274 ns |
| One by one, detached | 168 ns | 155 ns | 149 ns |
| Range, detached | 76 ns | 78 ns | 78 ns |

The cost of a child does not grow with the number of children: nothing here grows faster
than its input. A range is one change, one invalidation and one walk of the lists of the
parent already, and it is a quarter cheaper for an attached parent and half for a detached
one. What was left to explain is what a single `add` pays beside the attachment of the
child, 70 to 90 nanoseconds.

**What it paid.** A panel put the child of an `Add` into its logical and its visual children
with `insert_range`, which collects what it is given into a list before it inserts it: two
allocations for every child added one at a time, which is how markup and most code add
children.

**The change.** A panel inserts one child as one item (`insert`); the lists raise the change
they raised. `FerroList::insert_range` collects a range of up to four items without the
heap, and a longer one, or one that does not say how long it is, as before.

**Measured** against the commit before it (`scripts/perf/gate.py`, 3 rounds):

| Benchmark | Before | After | Time | Instructions |
| --- | ---: | ---: | ---: | ---: |
| `Children.one_by_one[Children=1024, Parent=detached]` | 148.8 ns | 106.2 ns | -28.6 % | |
| `Children.one_by_one[Children=256, Parent=detached]` | 155.3 ns | 110.6 ns | -28.8 % | |
| `Children.one_by_one[Children=64, Parent=detached]` | 167.9 ns | 127.2 ns | -24.3 % | |
| `Children.one_by_one[Children=1024, Parent=attached]` | 366.6 ns | 347.4 ns | -5.3 % | |
| `ElementConstructionBenchmark.create[Tiles=1000]` | 5.054 ms | 4.876 ms | -3.5 % | -4.95 % |
| `ElementConstructionBenchmark.create_and_attach[Tiles=1000]` | 7.301 ms | 7.180 ms | -1.7 % | -3.70 % |
| `ElementConstructionBenchmark.create_attach_and_lay_out[Tiles=1000]` | 14.907 ms | 14.956 ms | +0.3 % | -2.59 % |
| `ElementConstructionBenchmark.create[Tiles=10000]` | 57.186 ms | 55.858 ms | -2.3 % | -4.95 % |
| `ElementConstructionBenchmark.create_attach_and_lay_out[Tiles=10000]` | 178.118 ms | 172.942 ms | -2.9 % | -2.63 % |
| `trees::Lifetime.build[Tiles=2000]` | 10.887 ms | 10.630 ms | -2.4 % | -4.99 % |
| `trees::Lifetime.attach_top_down[Tiles=2000]` | 11.895 ms | 11.651 ms | -2.1 % | -4.87 % |

The rows of `Children` are five alternating runs of the two programs (the benchmark is new,
so the gate has no base for it). 182 metrics of the trees, element construction, the layout,
the counters, the gauntlet and the frame benchmarks; four of the eight `trees::Propagation`
lines were over in time alone with the instructions of the base (11 to 36 per cent), and a
second run of nine rounds had them between -1.0 and +9.8 per cent and others of the eight 11
to 13 per cent faster. The eight move together with any build: they did so for the three
changes before this one, which touch no propagation either.

**Left out.** Markup could add the children of a panel as one range. It would save what is
left between the two ways (about 30 ns a child now) and change the order in which a child is
attached and its next sibling is built, for less than one per cent of the build of a tile.

**What stays as it was.** The changes the lists raise, their order, the order of the
children. No public API changes.

**Other backends.** It is in `ferroui_base` and `ferroui_controls`.

### 9.76 What a tree records when it is attached for its first frame (left out)

Experiment #753 supposed that a tree shown for the first time makes records visual by visual
(dirty rectangles, composition changes, entries of the layout and render queues) that the
first frame does not need, because that frame draws the whole window, and that the root
could stand for all of them.

**Counted** between the build and the first frame of the two start scenes, with the counters
of the framework and four more for this measurement (the requests of a visual to be drawn
again, the visuals put into the dirty set of the renderer, the requests for a place in the
queues of the layout manager, the entries of those queues). The four are not kept: the
counters are a public enumeration, and a patch release adds nothing to one (section 3.1 of
`docs/release.md`); they can come back with the next minor version.

| | `startup/controls` | `startup/tiles` |
| --- | ---: | ---: |
| Elements attached | 23,616 | 352,186 |
| Layout queue requests, entries | 400, 800 | 0, 0 |
| Measures, arranges executed | 24,418, 23,217 | 352,187, 352,187 |
| Visual invalidations requested | 46,569 | 704,376 |
| Visuals queued for the update pass | 24,017 | 352,187 |
| Visuals recorded | 24,017 | 352,187 |
| Composition visuals created | 9,073 | 58,699 |
| Composition batch objects | 123,487 | 1,760,940 |
| Composition batch value bytes | 1.18 MB | 28.2 MB |
| Dirty rectangles on the UI thread | none | none |
| Shown in, memory of the show | 261 ms, 158 MB | 757 ms, 295 MB |

**What the counts say.**

- The layout queues are not filled element by element. A tree that is attached is measured
  and arranged from its root, each element once; the 800 entries of the controls scene are
  400 elements that invalidate their measure during the pass, each queued for its measure
  and then for its arrange.
- The record of a visual for the update pass is one entry of eight bytes in the dirty set
  and a few bits in the visual. A visual asks about twice; the second request finds the bits
  set. The set of the tiles scene is 2.8 MB at its largest (352,187 entries of eight bytes),
  one per cent of the memory of the show, and a request is a few loads and a test of the
  bits.
- The UI thread makes no dirty rectangles: the render side computes them, and its first
  frame draws the target whole.
- What is large is the composition batch: 14 objects for each composition visual of the
  controls and 30 for each of the tiles, 28 MB in the tiles scene. It is the state the first
  frame draws from (the properties and the drawing of each visual), so the root cannot stand
  for it.
- The containers of that burst give their storage back already: the serialization queues of
  the compositor, the streams of a batch and the passes of the server compositor release
  what they hold beyond 4 MB (`ReleaseExcess`).

**Outcome.** Nothing is changed in the renderer. Marking the root in place of the visuals
would save the requests and the entries of the dirty set, which the counts show to be small
beside the show, and the update pass would walk the tree to find what the set lists now. The
time of the requests alone was not measured.

**Other backends.** Nothing changed.

### 9.77 A census of the construction of an element (one change tried and left out)

Experiment #756 supposed that part of the construction of an element is repeated or empty
for most elements, and asked for a census of it.

**The census.** `layout::ElementCensus` constructs a thousand elements of a class, with
nothing set and not attached, and reports the instructions and the time of one. The
difference between a class and its base is what the class adds to every element of it.

| Class | Instructions | Time |
| --- | ---: | ---: |
| `Visual` | 782 | 39 ns |
| `Layoutable` | 958 | 57 ns |
| `Interactive` | 984 | 61 ns |
| `Control` | 1,082 | 69 ns |
| `Decorator` | 1,093 | 73 ns |
| `Border` | 1,160 | 84 ns |
| `TextBlock` | 1,188 | 91 ns |
| `Rectangle` | 1,162 | 97 ns |
| `Panel` | 2,589 | 135 ns |
| `StackPanel`, `Canvas`, `Grid` | 2,595, 2,594, 2,640 | 143 to 156 ns |
| `ContentControl` | 3,111 | 171 ns |
| `ContentPresenter` | 3,172 | 187 ns |
| `Button` | 3,184 | 174 ns |

The steps after the construction, for the elements of a tile of the wall:

| Step | Instructions |
| --- | ---: |
| The first value of a border (`Width`) | 1,249 |
| The five values a tile sets on its border | 5,616 |
| The three values a label sets on its text block | 5,205 |
| Drop of a border, a text block, a stack panel, a button with nothing set | 485, 540, 1,604, 1,532 |
| Drop of a border with five values, of a text block with three | 2,088, 1,968 |

A tile of seven elements is 87,065 instructions to create and drop
(`ElementConstructionBenchmark.create[Tiles=1000]`). Its seven constructions are 9,886 of
them, 11 per cent. The values it sets are about a third (about 1,100 instructions a value,
1,700 for the values of a text), and the rest is the children it adds and the drop.

**What the census points at.**

- A panel adds 1,500 instructions to a control when it is constructed and 1,100 when it is
  dropped: its list of children, the handler of the changes of that list, and a list of the
  handlers of the changes of its child indexes.
- A content control, a content presenter and a button add 2,000: the `:empty` pseudo-class
  they set when they are constructed makes the classes of the element. Styles select
  `:empty`, so it stays.
- The lookups that find nothing are not in the construction. The implicit theme and the
  styles are looked up when an element is attached (section 9.76 has the counts of a start).

**Tried and left out.** A panel that makes the list of the handlers of its child indexes
with the first handler (few panels get one: a style that selects a child by its position
asks for it) is 234 instructions less to construct and 213 less to drop, and a thousand
tiles are 86,178,623 instructions in place of 87,064,804 to create and drop (-1.0 per cent).
The frame benchmarks of the gate said otherwise about the start of a scene, over nine
rounds:

| Start of a scene | Before | After | Change |
| --- | ---: | ---: | ---: |
| `frames/wall`, built in | 104.900 ms | 109.268 ms | +4.2 % |
| `frames/wall`, shown in | 204.492 ms | 221.078 ms | +8.1 % |
| `frames/wall+pointer`, shown in | 204.299 ms | 223.228 ms | +9.3 % |
| `frames/reorder`, shown in | 59.479 ms | 64.036 ms | +7.7 % |
| `frames/grow`, shown in | 148.994 ms | 160.256 ms | +7.6 % |
| `frames/recolor`, shown in | 148.237 ms | 157.746 ms | +6.4 % |
| `frames/cards`, shown in | 30.635 ms | 32.634 ms | +6.5 % |
| `startup/controls`, shown in | 195.208 ms | 189.933 ms | -2.7 % |

Eleven lines were over their tolerance, all of them the start of a scene with many panels.
The wall run by itself retired the instructions of the base (18.0 thousand million for the
process on both sides) in the memory of the base (750 MB) and was shown in 226 ms against
215. The work is the same; what differs is where the elements lie on the heap (the candidate
has one small block less between a panel and what is allocated after it), which was not
looked into further. A change that removes instructions and makes the start of a wall slower
is not kept.

**Not tried.** The list of children of a panel and its handler (four allocations) could be
one allocation with the panel, which would take about 600 more instructions off a panel; it
changes the list every collection of the framework is made of. The classes of an element
could keep the well-known pseudo-classes as bits. Neither is done here, and the result above
says that a change of what a panel allocates is measured on the start of a scene before
anything else.

**What stays as it was.** Everything: the pull request adds the benchmark.

**Other backends.** Nothing changed.

### 9.78 The first frame of a first launch, measured again (nothing to change)

Experiment #759 started from a first frame that took 2.1 to 2.6 seconds on a first launch of
the gauntlet against half a second on a later one, with the pipelines of the first frame
compiled on the UI thread inside the first paint, and proposed to compile them on the
prewarm thread and to keep a record of them between launches.

**Measured** on the main branch before anything was changed: the time from the start of the
process to the first frame of the benchmark application (Metal, macOS), a first launch being
one after the cache of compiled Metal shaders of unbundled applications is removed, as the
comparison's harness makes one.

| Scene | First launch | Later launch |
| --- | ---: | ---: |
| Gauntlet, tier 16 (five launches each) | 0.242 to 0.280 s | 0.209 to 0.230 s |
| Patchwork, tier 17 (three launches each) | 0.409 to 0.436 s | 0.384 to 0.402 s |

A first launch is three hundredths of a second behind a later one. The gap the experiment
set out to close is not there: a first launch no longer waits for Metal. (The numbers of the
experiment were the harness's of 13 November; what moved the compilation since then was not
traced back.)

One launch is slow, and it is not the one the harness measures: the first run of an
executable file the system has not run before. The file just built took 1.66 s to its first
frame, and a copy of the same file at another path, with the caches of Metal in place, 1.06
s, then 0.24 and 0.22 s. A sample of that launch has about 0.8 s in the loader of the system
before the program starts (`_dyld_start`) and no compilation of a Metal library or pipeline
on any thread of the application. That time belongs to the system's first run of a new
executable, and what an application can do about it is to be a smaller file.

**Not measured.** A machine on which Metal has never seen the shaders (its front-end cache
empty as well). The harness does not remove that cache, and it is shared by every
application of the user; removing it is the owner's call.

**Outcome.** Nothing is changed: there is no first-launch cost of this size left to move to
another thread. The prewarm of the effects of a theme and of the frame stays as it is.

**Correction (section 9.81).** The launches measured here started the same file again, and
that is not a first start: the system had run the program before, and Metal's own cache of
compiled sources, which is not the one removed here, still had every shader. A first start
of a program the system has never run does wait, for both, and section 9.81 measures it.

**Other backends.** The browser's first frame (step 4 of the experiment: one draw, not one
to find the pipelines and one to show) was not measured and stays open.

### 9.79 The frames drawn whole at launch, counted (nothing to remove)

Experiment #758 asked how many frames a launch draws whole, and why: a frame drawn whole
after the first one is work a window should not do (section 9.53 removed one such cause on
the patchwork screen, which drew the whole window in every frame of its first seconds).

**Counted** on the main branch with a line a drawn frame, written for the measurement and
not kept: the share of the target inside the bounds of the dirty region, and what made the
frame whole when it was (a new layer, a change of the target that asks for a whole frame, a
target that keeps no frame, or a dirty region that covers the target by itself).

| Launch | Frames | Whole | Share of the target in the frames after the first (median) |
| --- | ---: | ---: | ---: |
| macOS, Metal: gauntlet, tier 16, 4 s | 213 | 1 | 89 % |
| macOS, Metal: still wall, tier 16, 4 s | 188 | 1 | 9 % |
| macOS, Metal: patchwork, tier 17, 4 s | 198 | 1 | 92 % |
| macOS, Metal: control catalog, 5 s | 138 | 1 | 20 % |
| Android, OpenGL ES (emulator): wall, 6 s | 35 | 1 | 10 % |
| Android, OpenGL ES (emulator): text, 6 s | 86 | 1 | 84 % |
| Android, OpenGL ES (emulator): transforms, 6 s | 41 | 1 | 78 % |
| Android, OpenGL ES (emulator): list, 6 s | 47 | 1 | 90 % |

The Android rows are the scenes of the frame benchmarks (`tests/FerroUI.FrameBenchmarks`),
each started twice; both launches of every scene have one whole frame.

**The one whole frame** of every launch is its first: the target has just been given its
size and its root, which asks for a whole frame, and the layer the frame is drawn into is
new. It is the frame that carries the content, so there is no frame to make partial.

**The frames after it** are as large as what changes. The gauntlet and the patchwork animate
across the window, and the bounds of what moves are nine tenths of it; the wall changes a
few tiles a frame. The control catalog draws 128 frames of a fifth of its window in its
first 2.3 seconds and then stops: three elements of its first page animate, and the fifth is
the bounds of the three together (their rectangles move by a fraction of a pixel a frame).
None of these frames waits for a policy before it is partial: the first frame after the
whole one already is.

**Why there is no second whole frame.** A window target of the Skia backends is drawn
through a layer that keeps the frame (`RenderTargetProperties::default()`: the target is
not drawn directly), so a surface that hands out a cleared image each frame costs a blit of
the layer and not a redraw of the tree. A whole frame is drawn again when the layer is made
again (a change of size, a lost context) or when the target changes (its size, its scaling,
its transparency), and a launch does neither after its first frame.

**Outcome.** Nothing is changed and no counter is added. A frame drawn whole after the first
one would show as a time in the window suite of the gate (`first frame`, `second frame` and
the frame times of a scene).

**Not counted.** The browser (WebGL): the build needs a toolchain that is not on the
measuring machine. Its window target is the same Skia target drawn through a layer, so the
same rule holds by construction, with one case of its own, a resize of the canvas, which
makes the layer again.

### 9.80 Scaling pairs in the gate, and a panel that loses its children one at a time

Experiment #755. The regressions that cost the most were quadratic: the disposal queue, the
buckets of the hit test, the removal of every child of a parent. Each was linear at the size
its benchmark had. The gate compared a branch with the main branch at one size, so a cost of
that kind passed as long as the size of the benchmark was below the knee.

**What is added.** `trees::Scaling` (`tests/FerroUI.Benchmarks/trees/scaling.rs`): seven
operations on a wall of tiles at 1,000 and at 4,000 tiles, each one whole operation, built
from the benchmarks of `trees::Lifetime` and `trees::Styling`. The gate pairs the two sizes
of a benchmark (and those of `layout_subsystem::ScrollContent.offset`, which has both sizes
since section 9.74) and reports the instructions at the larger size over those at the
smaller, with a limit of 4.6 (section 8.1, "Scaling pairs"). The verdict reads instructions
and not times, so it does not move with the machine: two runs of one build differ by a
hundredth of a percent.

**The pairs of the main branch**, before the fix below.

| Pair | Instructions at 1,000 | at 4,000 | Ratio | Time at 1,000 | at 4,000 |
| --- | ---: | ---: | ---: | ---: | ---: |
| `start` (build, show, lay out) | 129.3 M | 517.0 M | 4.00 | 7.74 ms | 42.1 ms |
| `attach` | 24.9 M | 99.9 M | 4.00 | 1.67 ms | 10.2 ms |
| `detach` | 12.0 M | 47.9 M | 4.00 | 1.06 ms | 9.39 ms |
| `clear` | 24.1 M | 96.5 M | 4.00 | 1.53 ms | 9.07 ms |
| `remove_half` | 38.2 M | 450.0 M | **11.77** | 1.83 ms | 21.9 ms |
| `toggle_class` | 2.14 M | 8.57 M | 4.00 | 150 us | 819 us |
| `resource_changed` | 0.44 M | 1.74 M | 3.99 | 78 us | 833 us |
| `ScrollContent.offset` (rows) | 21,633 | 21,619 | 1.00 | 1.20 us | 1.19 us |

Seven of the eight are linear to the third digit, and the scroll offset does not grow with
the rows at all (section 9.74).

**The finding: a child removed from a panel.** Removing half the children of a panel one at
a time took 11.8 times the instructions for four times the children: 76,000 instructions a
removal among 1,000 children and 225,000 among 4,000, about 50 for every child the panel
has, on top of what the tile itself costs to take out. `Panel::children_changed` removed
the child from the logical and from the visual children with `FerroList::remove_all`, which
walks the whole list for the items to remove, whatever their number and wherever they are:
two lists, every child of each, once a removal. Where the child was did not matter; the
last child cost as much as the first.

**The fix.** The two lists mirror the children of the panel, and the change says where the
children had what they lost. The panel removes that range from each list when the list has
the children there, and falls back to the search when it does not (a derived panel that
keeps a visual of its own among them). The lists report the same change either way.

| Removal of half the children, one at a time | Main: 1,000 | 4,000 | Ratio | Fix: 1,000 | 4,000 | Ratio |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| the one before the last (`remove_half`) | 38.2 M | 450.0 M | 11.77 | 13.1 M | 52.4 M | 4.00 |
| the last | 38.2 M | 449.6 M | 11.79 | 13.0 M | 52.1 M | 4.00 |
| every second, from the last down | 42.8 M | 525.9 M | 12.28 | 17.7 M | 128.3 M | 7.25 |
| the first | 41.5 M | 503.7 M | 12.13 | 16.4 M | 106.1 M | 6.47 |

In time, at 4,000 children: 21.9 to 4.95 ms for the pair of the gate (-77 %), 26.9 to 10.5 ms
for every second child (-61 %), 23.8 to 9.2 ms for the first (-61 %).

**What is left** in the last two rows is the list itself. A child taken from the middle or
the front of an array has what follows it moved down, in the children of the panel and in
the two lists that mirror them: a sample of the removal of the first child has half its time
in that move, and nothing else that grows. That is about 7 instructions for every child the
panel has, against the 50 before, and it is what the reference's list does as well. The pair
of the gate removes the child before the last, which moves one child and still fails for
anything that walks or searches the children for every removal (it had 11.77 on the main
branch).

**Tests.** `panel_tests.rs`:
`children_removed_one_at_a_time_and_as_a_range_leave_the_lists_in_step` (the lists and the
changes they report) and `a_child_is_removed_from_a_list_that_has_it_at_another_index`.

**The times.** Four of the linear pairs take 5.5 to 10.6 times the time for four times the
instructions (`detach` 8.9, `resource_changed` 10.6): the elements of 4,000 tiles no longer
fit the caches that hold those of 1,000. That is the memory an element takes, which the heap
census of the start is about, and not a cost that grows faster than the tree; the pairs do
not judge it.

**`measure` and `arrange` say what is inline.** The gate of this change failed on lines the
change does not run: `Invalidation.resize_one_leaf` took 4.4 % more instructions,
`ScrollContent.content_resized` 3.2 % and the forced layouts of the TreeDataGrid 3.3 %. A
few new functions in the file of the panel had moved where the compiler cut the crate, and
with it whether `Layoutable::measure` and `arrange` were inlined into the decorators that
call them for their child. That is not a thing to leave to where a build puts its code.
Both now have the same shape: the test for what most calls of a pass are (an element offered
the size it was measured at, or one inside its hold; an element arranged where it is) is
`#[inline]` and is all a caller gets, and everything else is one function out of line
(`measure_at`, `arrange_at`), the checks for a size or a rectangle that is not one included:
such a value was never the one an element had, so it reaches them. Against the main branch,
in instructions: `resize_one_leaf` -11.7 %, `content_resized` -15.7 %, the text block
measured at one width and arranged at another -52.9 %, the forced layouts of the
TreeDataGrid +1.5 %, the panels within 0.2 %.

### 9.81 A first start: the pipelines of the first frame compile side by side

The published comparison of 0.5.0 has the first frame of the gauntlet 2.6 seconds after a
first start, against 0.7 to 1.2 seconds for the frameworks that lead it, and a rate over
the ten seconds of the run that the wait takes a quarter of. Section 9.78 looked for that
wait and did not find it, because it did not make a first start.

**What a first start is.** The comparison's harness copies the program, signs the copy
again with a code hash the system has not seen, removes the cache of compiled Metal shaders
and launches it; the first frame is the first picture of the window, taken from outside the
application. Measured here the same way, with the comparison's own FerroUI application
(the declarative layer, the Simple theme, a 46 MB program) built from the main branch, the
gauntlet at tier 16, a display at 60 Hz with other windows on it:

| | First frame, first start | Rate of the run | First frame, second start | Rate |
| --- | ---: | ---: | ---: | ---: |
| Main | 2.30 s (2.35, 2.24) | 29.3 fps | 0.57 s | 37.0 fps |

**Where the 2.3 seconds go** (a sample of the main thread of a first start; a sampled start
is slower, so these are shares more than times):

| Part | Sampled time |
| --- | ---: |
| Before the first instruction of the program: the system checks a program it never ran | 420 to 630 ms |
| The first paint, waiting for Metal: libraries compiled from source | 550 to 700 ms |
| The first paint, waiting for Metal: pipeline states | 215 to 260 ms |
| The application: platform set-up, mount of the tree, first layout | about 300 ms |
| From the application's first tick to the window on the display | about 300 ms |

The check before the first instruction grows with the size of the program (the harness's
own notes have 214 ms for 3 MB, 270 ms for 12 MB and 380 ms for 24 MB, about 8 ms a
megabyte), so the size of an application is a part of its first start: the comparison's
application is 30.5 MB stripped, 10 MB of code more than hello world, because the
declarative layer keeps the tables of types and with them every control.

A sample also shows 120 to 180 ms in `-[NSApplication finishLaunching]`, where AppKit loads
a library for the text input items of the main menu. That time is the sampler's: the
system tells an attached sampler of every library a process loads and waits for its answer
(`notifyDebuggerLoad`). It is not a cost of a start that nothing watches.

**The first paint.** Graphite makes the pipeline of a draw when the recording that holds it
is added to the context, and without a thread pool it makes them one after another on the
thread that does that: on a first start the UI thread, inside the first paint. Each pipeline
is two Metal libraries compiled from source and a pipeline state, tens of milliseconds
each, and the first frame of the gauntlet needs a few dozen.

**The change.** The Graphite context of the process is given a thread pool
(`ContextOptions::fExecutor`, `skia_metal_gpu.rs`), which Graphite's pipeline manager uses
as it is: the pipelines a recording needs become tasks of the pool, and the thread that
adds the recording waits for the last of them. The Skia binding has the option as a field
and no way to make an executor, so a file of its own asks Skia for one
(`gpu/graphite/pipeline_executor.cpp`). One pool for the process, a thread for each core
and eight at most; `FERROUI_PIPELINE_THREADS` sets the number, and 0 leaves Graphite as it
was. The threads sleep when nothing compiles.

| Pipeline threads | First frame, first start (two starts) | Rate of the run |
| ---: | ---: | ---: |
| none (before) | 2.35, 2.24 s | 28.4, 30.1 fps |
| 2 | 1.83, 1.78 s | 32.0, 32.2 |
| 4 | 1.61, 1.43 s | 32.5, 32.9 |
| 8 (the default on this machine) | 1.38, 1.37 s | 33.6, 33.9 |
| 12 | 1.56, 1.44 s | 32.4, 32.0 |

The first paint of the sampled first start goes from 814 ms to 259 ms, 194 of them the
wait for the pool. The second start is the same with and without (0.54 to 0.57 s, 37 to 38
fps): its pipelines come from Metal's cache.

**What is left of a first start**, in the order of what it costs: the system's check of
the program (its size), the application's own start, and the wait for the pool (pipelines
that could be asked for before the first paint).

**Tests.** `gpu/metal/tests.rs`: `the_pipeline_threads_follow_the_cores_and_the_environment`
and `the_process_has_a_pipeline_pool_unless_the_environment_asks_for_none`; the drawing
tests of that file make their contexts with the pool and read their pixels back.

### 9.82 The declarative layer: an effect that runs again does not search the subscribers of its sources

The published comparison measures a gauntlet written on the declarative layer
(`ferroui-view`: signals, effects, a keyed list), which is not the program of
`samples/GauntletBenchmark` (the controls themselves, a virtualizing list that recycles its
rows, bars and sparklines that draw themselves). The two draw the same screen; at tier 16
the sample of this repository runs at 53 to 60 frames a second and the declarative program
at 37 to 38.

**Where the declarative program was** (a sample of its UI thread in the steady state, four
seconds): 45 % in the layout pass, 34 % in the reactive runtime of the declarative layer,
2 % idle, against 32 %, none and 30 % for the sample of this repository. Two thirds of the
time in the runtime was bookkeeping: `Runtime::clear_sources` and `Runtime::track`.

**The cause.** A screen like this has one frame signal that thousands of effects read. An
effect that ran again first left the subscribers of every source it had
(`subscribers.retain`, a walk of the whole list of the signal) and then, as it read the
signal again, asked whether it was among them (`subscribers.contains`, another walk) and
was appended. Every frame each of N effects walked a list of N twice.

**The change** (`src/FerroUI.View/reactive.rs`). A node is among the subscribers of exactly
what it has as a source, so whether it follows a source is a question to its own few
sources. A run keeps what the run before read (`previous`): a source read again, in the
order of the run before or in another, is taken from there and the subscribers of the
source are not touched; a source read for the first time is appended to them; what the run
did not read again is left at its end, which is the one walk that remains and happens only
when an effect stops reading something. The order in which the effects of a signal run is
the order they were made in and no longer rotates.

| The comparison's FerroUI program, gauntlet tier 16, its harness (two starts each) | Before | After |
| --- | ---: | ---: |
| Second start: frames a second over the run | 37.8, 37.4 | 42.5, 43.4 |
| Second start: CPU a frame | 64.6, 65.4 ms | 60.3, 58.0 ms |
| First start: frames a second over the run | 33.2, 33.8 | 37.1, 38.1 |
| UI thread in the reactive runtime (sampled) | 34 % | 13 % |
| UI thread idle (sampled) | 2 % | 14 % |

**What is next for that program**: the layout pass (48 % of its UI thread), of which a
quarter makes text layouts again every frame.

**A run asks for no memory** (a later change to the same lists). The start of a run moved
what the run before read into `previous` and left the list of the run empty, without its
room, and `Vec::split_off(0)` on the emptied `previous` made a list of the same room to
throw away: every run of every effect made two lists and freed two. The two lists now
change places at the start of a run (`begin_tracking`: `swap`, then `append` for what a run
that did not end left unread), so a run fills the list of two runs ago. The comparison's
program runs about two thousand effects a frame; over three starts each its frames a second
go from 44.0 to 44.5 on a second start and from 40.8 to 41.6 on a first one, and its CPU a
frame from 57.2 to 56.7 ms: one in a hundred, for nothing.

**Tests.** `src/FerroUI.View/tests/reactive_tests.rs`:
`effects_that_run_again_stay_one_subscriber_each_in_the_order_they_were_made`,
`a_source_a_run_does_not_read_again_is_followed_no_more`,
`sources_read_in_another_order_are_all_kept`,
`a_source_disposed_while_its_subscriber_runs_is_forgotten` and
`an_effect_that_runs_again_fills_the_list_of_two_runs_ago`.

### 9.83 A first start: pipelines from a record, asked for when the platform starts

After section 9.81 the first paint of a first start still waits for the pipelines of the
frame, side by side on the pool. This section asks for them before the first paint.

**What other renderers do** (the research is in #786). A renderer with a closed set of
shaders compiles them when it is built (Flutter's Impeller, Qt's shader tool). One with an
open set records what an application draws and compiles the record before it is needed
(Unreal's bundled pipeline caches, Chrome's start with Skia Graphite, the framework that
leads the published comparison, which also draws its first frames with a few simple
pipelines compiled first and alone). Skia is of the second kind. All of them draw the first
frame on the GPU, and so does this.

**The record.** Graphite reports every pipeline it makes with a key that can be stored, and
makes a pipeline from such a key before a draw needs it. A record is the keys of the
pipelines an application made: `FERROUI_PIPELINE_RECORD=<file>` writes one, an application
ships its own (`ferroui_skia::register_pipeline_record`), and the Skia crate carries one of
ordinary drawing, 37 pipelines in 2.3 kB (fills, rounded rectangles, borders, text, the
shadow of a box, a small gradient, clips), for macOS on Apple silicon, where it was
recorded. When the context is made, the keys go to the pipeline pool on a thread of their
own.

**The context, sooner.** The render context was made by the first frame. With
`FirstFramePipelines::Prewarm` (the default; `FERROUI_FIRST_FRAME=wait` is the behaviour
before) the native platform makes it when it starts (`Compositor::prepare_render_interface`),
so the record compiles while the application builds its first screen.

**What a record cannot hold** in the pinned Skia: a pipeline that samples a texture (14 of
the gauntlet's 45: the path from a key fails in the snippet that normalises the coordinates
and the process ends) and Skia's own runtime effects (the passes of a blur: refused in a
context that has not drawn with them). They are made at their first draw, on the pool.

**Measured** as section 9.81 measures a first start (the comparison's own application built
from the branch, gauntlet tier 16, three starts each):

| | `wait` | `prewarm` |
| --- | ---: | ---: |
| First frame, first start | 1.370, 1.385, 1.391 s | 1.345, 1.418, 1.259 s |
| First frame, second start | 0.562, 0.572, 0.556 s | 0.553, 0.565, 0.600 s |
| First paint of a sampled first start | 259 ms | 137 ms |
| of it, the wait for pipelines | 194 ms | 70 ms |

The first paint is half of what it was, and the first frame moves by less than its own
scatter (0.04 s at the median): a first start of this application is now the system's
check of a 30 MB program it never ran (0.42 s), the application's own start and the time
to the window on the display. The context made sooner without a record changes nothing
(1.39 and 1.40 s).

**What is next for the pipelines** (#786): the texture pipelines, through the form of
Graphite's precompile that takes paint options (what Chrome uses), and shader libraries
compiled when the application is built, loaded where Skia hands text to Metal. Both need the
patched Skia binding. **And for the first start**: the size of an application on the
declarative layer, which keeps every control because one selector is a string.

**Tests.** `gpu/graphite/pipeline_record.rs` (the format of a record; what stays out of
one), `gpu/metal/tests.rs`: `the_record_of_ordinary_drawing_is_taken_whole_where_it_is_used`
(a Metal device takes every key of the record the crate carries; it found the refused blur
keys), `rendering/first_frame.rs` (the names of the environment). The Metal drawing tests
make their contexts with the record asked for.

### 9.84 The declarative program: texts of one colour share their layouts

**What was counted.** The comparison's own FerroUI program and the sample of this repository
were built with the counters of the UI thread (`perf-counters`, `FERROUI_FRAME_TIMES=1`) and
run at tier 16. A frame of each, side by side:

| A frame, gauntlet tier 16 | The declarative program | The sample of this repository |
| --- | ---: | ---: |
| Text blocks whose layout was dropped for a new text | 732 | 745 |
| Text layouts made | 781 | 431 |
| Layouts found in the cache of the font manager (section 9.29) | 7 | 347 |
| Measures run | 4,457 | 1,148 |
| Objects made | 1,122 | 493 |

Both change the same 740 texts a frame (400 quotes of two texts each). The sample finds 45 %
of them in the cache; the declarative program found one in a hundred.

**The cause.** The cache told brushes apart as objects, because a brush that can change may
get another colour after a layout was made with it. An element of the declarative layer
that is written `.foreground("#64748B")` made a brush of its own from the text, so 400 quotes
of one colour had 400 brushes and no two of them could share the layout of `+0.12%`. The
sample holds one brush a colour.

**The change**, two parts.

- `text_layout_cache.rs`, `same_brush`: two brushes are the same brush to the cache when they
  are one object, or when neither can change (`IBrush::as_immutable_brush`) and they are
  equal (`IBrush::equals`: for an immutable solid colour brush its colour, opacity and
  transforms) with the same transform origin. A brush that can change is still told apart
  from every other object. This holds for any application: a colour written in a data
  template or parsed for each item is an immutable brush of its own.
- `src/FerroUI.View/conversions.rs`, `brush_of`: a colour given to a setter of the
  declarative layer (a `Color`, `"#1E293B"`, a name) is one brush for the thread, for the
  first 1,024 colours; a value that runs through colours gets brushes of its own past that.
  A screen of ten thousand elements in a dozen colours holds a dozen brushes.

**Measured** (the comparison's program built from the branch with its own profile, its
harness, gauntlet tier 16, three starts each, the median; the counters from the build with
counters):

| | Before | After |
| --- | ---: | ---: |
| Text layouts made a frame | 781 | 435 |
| Layouts found in the cache a frame | 7 | 353 |
| Second start: frames a second over the run | 44.4 | 48.9 |
| Second start: CPU a frame | 57.3 ms | 52.6 ms |
| First start: frames a second over the run | 41.1 | 45.5 |
| First start: first frame | 1.12 s | 1.14 s |

**What is left in that program**: four times the measures of the sample. Its quotes hug
their texts, so a text that changes its width measures the tile around it; each card
replaces the two column definitions of its progress bar every frame (545 definitions made a
frame) and sets the points of two shapes, which measure for them.

**Tests.** `text_layout_cache_tests.rs`:
`a_layout_is_shared_for_the_same_brush_and_for_equal_brushes_that_cannot_change` (equal
immutable brushes share, another colour or opacity does not, two brushes that can change do
not). `src/FerroUI.View/tests/builder_tests.rs`:
`elements_that_name_a_color_share_its_brush`.

### 9.85 A first start: shader libraries made when the application is built

**Where the time of a pipeline goes.** After sections 9.81 and 9.83 the pipelines of a first
start are made on eight threads, most of them before the first frame asks. A sample of those
threads (the comparison's program, a first start): of the time in
`MtlGraphicsPipeline::Make`, three quarters is `newLibraryWithSource:` (313 of 424 samples
on a thread, the same on each), Metal compiling the text of a shader in a helper process,
and a quarter is `newRenderPipelineStateWithDescriptor:`.

**The change.** The first part is done ahead. The Metal compiler of Xcode makes the same
library from the same text (`scripts/perf/metal-libraries.py`), a table holds the libraries
by their text, and the device is asked through a front on its own
`newLibraryWithSource:options:error:` (`gpu/metal/shader_libraries.m`), which loads the
library of a text the table has and lets the device compile any other. The crate carries
the table of ordinary drawing for macOS on Apple silicon, 77 libraries, 115 KB packed;
an application registers the table of its own screens beside it
(`ferroui_skia::register_metal_libraries`). The mechanism, why it is a front on the device
and not a change of Skia, and what the other platforms have, are in
`docs/porting/gpu-rendering.md` ("Pipelines made ahead of their first draw").

**Measured** (the comparison's own program built from the branch with its profile, its
harness, gauntlet tier 16, five starts each of one binary, the table of the crate asked
and, with `FERROUI_METAL_LIBRARIES=off`, not asked; the median, and the five):

| | Table off | Table of the crate |
| --- | ---: | ---: |
| First start: first frame | 1.246 s | 1.018 s |
| the five | 1.142, 1.147, 1.246, 1.269, 1.320 | 1.003, 1.005, 1.018, 1.024, 1.081 |
| First start: frames a second over the run | 40.6 | 42.1 |
| Second start: first frame | 0.524 s | 0.523 s |
| Second start: frames a second over the run | 44.0 | 44.3 |
| The program | 23,064,208 bytes | 23,180,752 bytes |

A first start shows its first frame 0.23 s sooner and its starts differ by 0.08 s where
they differed by 0.18 s; a second start, which finds what the system kept of the first, is
the same. The pictures are the same: no pixel differs between a frame drawn with the table
and one drawn without (gauntlet tier 5 and patchwork tier 5, frame 120). The texts are the
same from run to run and from build to build (two recordings of 71 texts, the same 71 keys),
and the 71 of the comparison's program are among the 77 the sample of this repository
writes.

**What is left of a first start**: the system's check of a program it never ran, the
pipeline states themselves (a quarter of a pipeline; Metal's binary archives are of one GPU
and one system version, so they are not shipped), and the application's own start.

**Tests.** `metal_libraries.rs` (the key, the table, a packed table unpacked by the system,
what a library is given for, the table the crate carries), `gpu/metal/tests.rs`:
`the_libraries_of_ordinary_drawing_are_found_by_the_pipelines_of_the_record` (fails when
Skia writes other texts than the table was made of). The 648 tests of the crate, the Metal
drawing tests among them, run with the table in front of the device.

### 9.86 Measure holds: a canvas, star rows at a set height, an axis cut to the available size

**What was counted.** After section 9.84 the declarative program of the comparison still ran
4,457 measures a frame at tier 16, against 1,148 of the sample of this repository, on a
screen whose width changes every frame: the case measure holds are for (section 9.15). A
count by class and by reason (a temporary one) said why its cards were measured again: 926
borders, 573 grids and 200 stack panels a frame were valid and offered a width outside their
hold, and 386 more borders had none. Three rules gave up where they need not.

- *A canvas held nothing.* `Canvas` has a measure of its own (every child at an infinite
  size, no desired size) and no hold, so it held at the width it got and nowhere else, and so did
  the stack around it: one sparkline in a card, and the card was measured at every width. Its
  measure does not read the constraint: it now holds at every size (`MeasureHold::ANY`).
- *A grid of one star row at a finite height held nothing.* A grid without row definitions
  has one star row; in a box of a set height (the track of a progress bar) that row has a
  finite height, and the grid reported no hold at all. The row is the height of the grid, so
  at the same height every cell gets the height it got: such a grid now holds at that height
  alone, over the widths its columns give it. A grid of several rows of which some are star
  rows holds nothing at a finite height, as before: the first form of this change held there
  too, and the walk of the cells it needs cost a grid of a thousand cells 17 % more
  instructions a measure (`PanelMeasureArrange.grid` of the gate), for a hold a grid of rows
  seldom needs.
- *An element cut on one axis held nothing on either.* A desired size larger than the
  available size is cut to it, so that axis depends on the available size; the hold of the
  other axis was dropped with it. At tier 16 every size is multiplied by 0.12, a bar is 0.72
  of a pixel high, its rounded height is one pixel, and so every fill was cut and nothing
  above it held. The cut axis now holds at the available size it was measured at
  (`map_axis_or_its_size`) and the other over its range.

With the third rule an element that is cut has a hold where it had none, and a measure asked
its hold before it looked whether the size was the one it had: `Layoutable::measure` now
looks at that first, which is what most measures of a pass are, and asks the hold only for
another size.

What is left is the rounding step a grid takes from the hold of a cell of a star column on
each side: at 0.12 the hold of a wrapped title is narrower than two pixels and nothing of
it is left, so the header of a card, and with it the card, still holds one width. At the
sizes applications have, a hold is tens of pixels wide.

**Measured** (the comparison's program at tier 16; the counts from a build with counters,
the rates from its harness, three starts each, the median, against the same commit without
the change):

| | Before | After |
| --- | ---: | ---: |
| Measures a frame | 4,457 | 2,410 |
| Second start: frames a second over the run | 49.0 | 50.0 |
| First start: frames a second over the run | 45.1 | 46.0 |
| Second start: CPU a frame | 52.4 ms | 51.1 ms |

Half the measures and a fiftieth of the frame: a measure that returns what it had costs
about a third of a microsecond. The rules hold for any tree: a canvas inside a stack no
longer makes the stack measure at every width of a window that is resized.

**Tests.** `measure_hold_tests.rs`:
`a_canvas_holds_at_every_size_and_the_stack_around_it_what_its_other_children_hold`,
`a_bar_of_two_star_columns_in_a_track_of_a_set_height_holds_at_other_widths` (a bar 6 and
0.72 high, rounded and not), and four grids in a box of a set height among the grids of
`a_grid_of_several_star_columns_measured_inside_its_holds_lays_out_as_a_new_one`, which lays
each out at every quarter of a pixel around a width and compares it with a tree made for
that width (one box is lower than a line of text: its texts are cut and hold nothing).
`layout/measure_hold.rs`: `an_axis_cut_to_the_available_size_holds_at_that_size`.

### 9.87 A text block that is only resized is not drawn again

**What was counted.** After section 9.86 recording for the render thread is the largest part
of the UI thread of the declarative gauntlet (a third of its busy time). A count of the
drawings that come out the same as the one before, by class: 880 text blocks a frame were
invalidated, recorded again and drew what they had drawn. They are the texts of the cards:
the width of the screen changes every frame, each block is arranged as wide as its column,
and a visual whose size changes is drawn again (section 9.13 took the position out of that
rule, not the size). A text block draws its layout from its padding; as long as it keeps the
layout, a new width draws the same glyphs at the same places.

**The change.**

- `Visual` has a member a class can override, `resize_changes_drawing(old, new)`: whether a
  change of size alone changes what `render` draws. The default is that it does. When a
  class says it does not, a resize marks the visual for its composition properties and not
  for its drawing: the new size, and with it the clip to the bounds, reaches the compositor
  as the offset does (section 9.13), and nothing is recorded.
- `TextBlock` says so when it has no background, no inlines, and is as tall as its text
  before and after (below that height the vertical alignment moves the text). The classes
  derived from it draw more than the text and keep the default.
- A new layout is a new drawing whether the size changes or not, so `measure_override` and
  `arrange_override` of the text block invalidate the visual where they make one. Before,
  a block whose layout was made again at the same size was drawn again only because
  something else had invalidated it.

**Measured** (the declarative gauntlet of the comparison, tier 16; the counts from a build
with counters, the rates from its harness, three starts each, the median, against the branch
below):

| | Before | After |
| --- | ---: | ---: |
| Text blocks drawn a frame | 1,708 | 836 |
| Visuals recorded a frame | 5,695 | 4,812 |
| of them, drawings that came out the same | 1,316 | 441 |
| Second start: frames a second over the run | 49.3 | 50.7 |
| First start: frames a second over the run | 45.1 | 46.9 |
| Second start: CPU a frame | 51.6 ms | 50.4 ms |

No pixel differs between a frame of the two builds (gauntlet tier 5 and patchwork tier 5,
frame 120, taken twice each).

**Left out: an assignment of the value a property has** (the first part of experiment
#761). The setters of the animated properties of a composition visual send the property
again when it is assigned the value it has, to stop an animation; that would be wasted for
a visual that never had one. Counted in the same program: 760 assignments a frame, none of
them of the value the property had (section 9.59 stops them before the setter). There is
nothing to drop, and the change was not made.

**Tests.** `text_block_tests.rs`:
`a_text_block_that_is_resized_and_keeps_its_layout_is_not_drawn_again` (a renderer that
keeps how each visual was marked: a plain and a wrapped block resized within their layout
get their properties alone; a block with a background, a block whose layout is made again
and a block lower than its text are drawn again).

### 9.88 A shape keeps its geometry when what the geometry is made of changes

**What was counted.** The declarative gauntlet draws a sparkline in every card as a
`Polygon` and a `Polyline` whose `Points` it replaces every frame: 522 geometries a frame.
A sample of its UI thread has the two shapes at 7 % of its busy time: their measure (which
builds the geometry), the invalidation of the shape, and the geometries let go while the
frame is recorded.

**The cause, which is not the polyline's.** A shape drops its geometry when a property its
geometry is made of changes (`Shape::affects_geometry`), and makes another when it needs
one. That is every shape that makes its own geometry: a `Rectangle` or an `Ellipse` whose
size changes (the size is one of those properties), a `Line` whose end moves, a `Polyline`
or `Polygon` given other points. Each change was a subscription to the geometry dropped,
the geometry object dropped, a new object made, and a new subscription; for the two shapes
with points also a copy of the points that the new geometry let go at once, because it was
given the live collection right after.

**The change** is in `Shape`, for every shape (section 8.4, rule 1).

- `ShapeImpl::update_defining_geometry(geometry)`: a class gives the geometry the shape has
  what the shape is now, and says whether it could. `Shape` asks it when a property of the
  geometry changes: the geometry is then kept and builds itself again (its own properties
  invalidate it), and the shape is measured again as before. A class that cannot, and the
  default, lets the geometry go as before.
- `Rectangle` (the rectangle and the radii), `Ellipse` (the rectangle), `Line` (the two
  points), `Polyline` and `Polygon` (the collection of points, which the geometry then
  follows; another fill rule is another geometry) implement it.
- `PolylineGeometry::of_points`: a polyline geometry of a collection, which it follows.
  `Polyline` and `Polygon` make their geometry of their own collection; nothing is copied.
  `PolylineGeometry` builds its figure from the collection in place.
- **An update is inherited only with the geometry it updates.** `update_defining_geometry`
  follows `create_defining_geometry` in the declaration of the class: a class that derives
  from one of these shapes and makes a geometry of its own has no update unless it says how,
  so its geometry is made again by its own code, as before, and never filled by the code of
  its base class. `SelectionIndicator` is such a class in this repository (a rectangle whose
  radii are fitted to its size): a render test of the navigation indicator showed the caps of
  a plain rectangle in its place before the rule, and it now updates its own geometry with
  the fitted radii.

**Looked at and not changed** (section 8.4, rule 2). `Arc` and `Sector` build a stream
geometry, or an ellipse, by their angles: keeping one means writing a stream geometry again
in place, which no geometry does yet. `Path` draws the geometry it is given and makes none.
`Border` draws equal corners and thicknesses without a geometry; for unequal ones its
render helper keeps two stream geometries by the size and makes them again when the size
changes, which is the case of `Arc` and `Sector`. A stream geometry written again in place
would serve all three, and is a change of its own.

**The benchmark of the gate** (section 8.4, rule 3): `layout_subsystem::ShapeGeometry`, 500
shapes on a canvas, each changed, laid out and asked for the geometry it draws:
`polyline_points_replaced`, `polygon_points_replaced`, `rectangle_resized`,
`ellipse_resized`, `line_moved`. Against the main branch (the benchmark copied to the base,
two rounds):

| `layout_subsystem::ShapeGeometry`, 500 shapes | Main | This change | Time | Instructions |
| --- | ---: | ---: | ---: | ---: |
| `polyline_points_replaced` | 636.2 us | 461.4 us | -27.5 % | -24.6 % |
| `polygon_points_replaced` | 615.1 us | 428.6 us | -30.3 % | -26.0 % |
| `rectangle_resized` | 796.3 us | 643.5 us | -19.2 % | -19.4 % |
| `ellipse_resized` | 481.6 us | 401.7 us | -16.6 % | -18.0 % |
| `line_moved` | 388.6 us | 276.1 us | -28.9 % | -28.3 % |

**Tests.** `shapes/shape_tests.rs`:
`a_shape_whose_geometry_properties_change_keeps_its_geometry` (a rectangle resized and given
other radii, an ellipse resized, a line whose end moves: the same geometry object, with the
new values, and a change reported). `shapes/polyline_tests.rs`:
`a_polyline_given_other_points_keeps_its_geometry_which_takes_them` (the new collection is
followed; without points the geometry is let go) and
`the_geometry_of_a_polyline_has_the_collection_of_the_polyline`.

### 9.89 A visual that draws nothing of its size is not drawn again when it is resized

**The rule of section 9.87, where it belongs** (section 8.4, rule 1). Section 9.87 found
text blocks that were recorded again for a new width and drew what they had drawn, and gave
`Visual` a member a class can answer: whether a new size alone changes its drawing. The
text block was the class the count named. The same holds for every visual whose `render`
does not read its size, and on a screen that is resized most visuals are of that kind: the
panels, borders and presenters that hold the layout together and draw nothing.

**The change.**

- `VisualImpl::resize_changes_drawing` is declared as following `render`: a class has the
  answer of its base class only where it has the `render` of its base class. `Visual`
  draws nothing and answers that a new size changes nothing; a class that overrides
  `render` without answering, and any class written as a plain `impl`, is drawn again when
  it is resized, as every visual was. `Layoutable`, `InputElement` and `Control`, which do
  not draw, pass the answer of the base on.
- `Panel`: draws its background, as large as it is; without one a new size is not a new
  drawing.
- `Border` and `ContentPresenter`: draw a background, a border and shadows; with none of
  them, nothing.
- `Shape`: draws its geometry under the transform of its arrange, not its size. A geometry
  that changes has the shape measured and recorded again (also the geometry of a rectangle
  or an ellipse, which is made of the size), and a transform that changes now invalidates
  the visual where the arrange sets it.
- A visual that is not drawn again has its size, and the clip to its bounds, sent to the
  compositor as properties, as its position is (section 9.13).

**Looked at and not changed** (rule 2). `Image` draws its source scaled to its size.
`TemplatedControl` and the controls derived from it draw nothing themselves and get the
answer of `Visual`. A control with a `render` of its own that this pass did not read keeps
the answer every visual had.

**Measured** (the declarative gauntlet of the comparison, tier 16; the counts from a build
with counters, the rates from its harness, three starts each, the median). The column
before is the stack below this change (sections 9.87 and 9.88); the main branch is beside
it:

| | Main | Before | After |
| --- | ---: | ---: | ---: |
| Visuals recorded a frame | 5,695 | 4,812 | 3,387 |
| Objects sent to the render thread a frame | 10,587 | 10,641 | 7,391 |
| Objects made a frame | 1,116 | 1,122 | 602 |
| Second start: frames a second over the run | 49.7 | 50.4 | 51.9 |
| First start: frames a second over the run | 46.4 | 46.4 | 49.6 |
| Second start: CPU a frame | 51.5 ms | 51.2 ms | 49.4 ms |

No pixel of the content differs between the bottom and the top of the stack on frozen
frames of five scenes (gauntlet tier 5, frame 120; gauntlet tier 12, frame 300; patchwork
tier 5; wall tier 8; chat), the two that are redrawn most taken three times on each build.
(A frame taken right after a program is built can differ from every other frame of the same
program: it is taken again.)

**What the question costs, and what the gate found.** The whole gate on the stack stopped
after its first round: a resize of a thousand borders took 2.9 and 4.1 % more instructions
(`layout_subsystem::SizeChange.stretch_stack` and `star_grid`), the first layout of two
thousand tiles 2.2 % (`trees::Lifetime.lay_out`) and a forced layout of the rows of a
TreeDataGrid 2.2 %. A layout benchmark records nothing, so it shows the question and not
what the answer saves; the question was made cheap where it is asked:

- A visual that had no size is not asked: it gets its first size (every element of a tree
  that is laid out for the first time) and is drawn, as before.
- `Panel`, `ContentPresenter` and `TextBlock` look at their brush where it is
  (`with_value`) and do not take a reference to it.
- `Border` keeps its answer with the values it keeps for layout (section 9.28), and the
  read of those values from the value store is a function of its own, out of line. It was
  part of every reader before: a reader that found the values kept still carried the six
  reads of the store. That was 42 of the 65 instructions the question cost a border, and
  it was in every measure and arrange of a border on the main branch as well.
  `Visual::composition_styled_inputs`, the other group of kept values that is read from
  several properties, reads them out of line too; the kept values that are one property
  (`Decorator::padding`, the sizes of a grid definition, `Visual::is_visible`) are left.

Against the main branch after that (two rounds, instructions): the forced layout of the
TreeDataGrid -0.15 %, `trees::Lifetime.lay_out` +1.1 %, and the resize of a thousand
borders +0.7 % against the bottom of the stack, of which the question is a virtual call
and a comparison of two generations.

**A follow-up: said once.** The whole gate of the stack had `frames/text` at the same
picture for 0.18 % more instructions a frame (97.57 and 97.75 million). Two things were done
twice for a text block whose text changes and whose size changes with it:

- A new layout is a new drawing, and since section 9.87 a new size alone is not, so the
  block has to say so. It said so where the layout was made, in `measure_override` and
  `arrange_override`, also when the text or the font had changed and had invalidated the
  visual already. It now says so where the layout is let go (a measure that was
  invalidated, a constraint or an alignment that no longer fits, embedded controls measured
  again), and only when there was a layout to let go
  (`TextBlock::drop_drawn_text_layout`).
- A visual whose size or place changed is put in the set of the visuals whose composition
  properties are synchronized. The pass leaves out of that set the visuals whose drawing it
  records again, which it synchronizes there; such a visual is not put in the set to begin
  with (`CompositingRenderer::add_dirty_properties`).

The local gate (the gauntlet, the frame scenes, the text and layout benchmarks, the forced
layouts of the TreeDataGrid; two rounds; the frame scenes with the instructions of a frame,
section 8.1): 343 metrics. `frames/text` takes 0.18 % fewer instructions a frame, what it
had gained, and 3.561 ms on the UI thread where it took 3.721 ms. Two lines were over their
tolerance, `wall/20 render_ms_per_frame` and `wall_ms_per_frame` of the sample (+8.3 %,
1.637 and 1.773 ms; the sample does not count instructions). Counted and measured again
(section 8.1): the two programs of that gate, run three times in turn, retire 204.30 to
204.71 and 204.08 to 204.67 thousand million instructions for the whole run, and the line is
1.62, 1.68, 1.62 ms against 1.64, 1.69, 1.69 ms.

**Tests.** `panel_tests.rs`:
`a_visual_that_draws_nothing_of_its_size_is_not_drawn_again_when_it_is_resized` (a renderer
that keeps how each visual was marked; of a panel with and without a background, a border
with and without a border, a decorator, a content presenter, a rectangle and a polyline,
resized, the panel with a background and the border with a border are drawn again).

### 9.90 The drawing items of a composition visual are asked by ranges whose bounds are kept

Experiment #762, in two halves: one left out, one kept.

**Left out: a finer rule for joining the dirty rectangles of a frame.** The hypothesis was
that a frame with many small changes far apart draws what lies between them, and that more
rectangles, joined by the pixels a join adds, would draw less. Traced on the declarative
program of the framework comparison (what the rectangles a frame adds cover, each point
once, beside what the frame draws with the eight rectangles of the default tracker and the
rules of section 9.54):

| Scene | Rectangles added a frame | They cover | The frame draws |
| --- | ---: | ---: | ---: |
| Patchwork, tier 12 | 268 | 25 to 41 % | 32 to 43 % |
| Patchwork, tier 17 | 354 | 19 to 40 % | 26 to 42 % |
| Patchwork, tier 20 | 430 | 19 to 40 % | 23 to 42 % |
| Still wall, tier 20 | 4 | 0.1 % | 0.1 % (three rectangles) |
| Gauntlet, tier 16 | 2,500 to 3,500 | 86 to 92 % | 87 to 93 % (one rectangle) |

A frame draws between a point and seven points of the surface more than what changed. No
rule can win more than that, and each further rectangle is a further clip for every drawing
of the frame (section 9.54). (The counter `render: pixels of the dirty bounds` says 92 % for
the patchwork: it is the box around the rectangles, not what is drawn.)

**Kept: a frame does not look at every item.** A composition visual shows the drawings of
the visuals below it that have no composition visual of their own as its drawing items
(section 9.42); a wall of tiles is one composition visual with an item for every drawing.
A frame looked at every item of it three times: for the bounds of the content
(`ServerDrawItems::bounds`, in the update pass), for the items that changed
(`drain_dirty_rects`), and for the items that meet the clip and the dirty area (`render`:
the bounds of the item, moved into the space of the walk, against the clip and against the
region). The still wall at tier 20 has about 290,000 items and draws 13 of them in a frame; the
three walks were a third of what its render thread did.

The items are in the order they are painted in, which is the order of the tree, so the
items of a range lie close together. `ServerDrawItems` keeps, for each range of 64 items,
the bounds of the range and whether an item of it changed. The bounds of the content are
the union of the ranges; the dirty region is told of the items of the ranges that changed;
the render walk asks a range first and looks at its items only when the range meets the
clip and the dirty area. An item knows where it is among the items and tells its range when
its drawing, its place or its clip changes, or a resource of its drawing; items that come
or go move the ones after them, whose ranges are made again. A range that was told nothing
has the bounds it had, so the pictures are the same: an item is drawn when its own bounds
meet the area, as before.

**Measured** (the declarative program of the comparison, its harness, two rounds, second
start; CPU a frame, the frames a second are the same):

| Scene | Main | This change |
| --- | ---: | ---: |
| Still wall, tier 20 | 26.2 ms | 14.7 ms |
| Patchwork, tier 20 | 79.4 ms | 74.9 ms |
| Patchwork, tier 17 | 41.3 ms | 39.8 ms |
| Gauntlet, tier 16 | 49.5 ms | 50.2 ms |

The local gate (the gauntlet and the frame scenes, two rounds): 127 metrics, none over its
tolerance, seven faster. The scenes of the gate that have many items under one composition
visual hold the change (section 8.4, rule 3):

| Line of the gate | Main | This change | |
| --- | ---: | ---: | ---: |
| `frames/deep render_ms_per_frame` | 2.187 ms | 1.585 ms | -27.5 % |
| `frames/deep ui_ms_per_frame` | 0.244 ms | 0.181 ms | -25.7 % |
| `wall/20 wall_ms_per_frame` | 1.713 ms | 1.614 ms | -5.8 % |
| `startup/tiles show_ms` | 550.7 ms | 499.5 ms | -9.3 % |
| `gauntlet/16 render_ms_per_frame` | 33.282 ms | 33.408 ms | +0.4 % |

**Looked at and not changed** (section 8.4, rule 2). The child composition visuals of a
visual are walked one by one in the same passes (`ServerCompositionVisual::render`, the
update pass): they carry their own bounds and the walk leaves a child whose bounds miss the
area at once, without looking below it. The hit test on the UI thread has its own index
(sections 9.2 and 9.49).

**Tests.** `compositor_tests.rs`: `an_item_among_many_is_found_and_drawn_where_it_is` (300
items in more than four ranges: an item that changes is the one rectangle of the dirty
region and the one drawing of the frame, at the ends of the ranges and in their middle, after
items before it went, and after it moved).

### 9.91 A mounted control without handlers has no owner for them

The first step of experiment #811 (the start of a large tree of the declarative layer,
section 8.5). The wall of the framework comparison at tier 20 mounts 293,480 controls and
holds 2.1 GB at its first frame; by the function that asked, the declarative layer itself
has about 2 kB and 14 blocks of an element (its owners, the nodes of the runtime, the slots
and the properties of the builder).

`mount_control` made two owners for every control: one for what the control owns (its
effects, its children) and one for its handlers, so that a patch with other handlers can
let the old ones go. The second was made whether the element had handlers or not, and most
elements of a tree have none: a label, a border, a panel. A node of the runtime for each
was the price. The owner for the handlers is now made when an element has handlers, at the
mount and at a patch (`ControlState::handlers` is an `Option`); an element that gets its
first handlers in a patch gets its owner then, and one that loses them all lets it go.

**Measured.** The allocation sites of the wall at tier 10 (5,025 tiles of five controls;
the stacks of the system's allocator), for a tile:

| | Main | This change |
| --- | ---: | ---: |
| The nodes of the reactive runtime: bytes | 3,078 | 1,525 |
| The nodes of the reactive runtime: blocks | 5.0 | 2.0 |
| The heap of the scene at its first frame | 229.6 MB | 221.6 MB |

The benchmark of the gate is `declarative::ViewBenchmark` (a thousand rows mounted on the
declarative layer, beside the same controls made directly), which the gate now runs by
default (`FRAMEWORK_FILTER`, section 8.1). Two rounds against the main branch:

| `declarative::ViewBenchmark` | Main | This change | Time | Instructions |
| --- | ---: | ---: | ---: | ---: |
| `mount_list_run_once` | 733.7 us | 681.9 us | -7.1 % | -6.75 % |
| `mount_list_rerender` | 734.4 us | 683.8 us | -6.9 % | -6.69 % |
| `mount_list_controls` (the controls made directly) | 407.0 us | 410.5 us | +0.8 % | +0.05 % |

The other seven lines of the class are within 0.2 % in instructions. A row mounted on the
declarative layer still costs 1.7 times the control alone: what else an element keeps is
the rest of the experiment (its own owner where it owns nothing, the boxed properties it
was built from, a font family made for every text block).

**Tests.** The tests of `ferroui-view` (79): handlers attached at the mount, swapped by a
patch with the same identities, attached again by a patch with other ones, and let go with
the control.

### 9.92 The number of bands of a frame follows what the frame costs

Experiment #810. A frame of a pipelined layer is recorded in horizontal bands, each by a
thread of its own, and is in the context when its slowest band is (section 9.33). The
number of bands was the number of the options, two by default: at the gauntlet of tier 16
the slowest band was as slow with four bands as with two, and every further band cost 4.5
ms of a core. A frame that costs more than two bands record between two frames ran at half
the rate of the display: the patchwork of the declarative program of the comparison at tier
20 had its UI thread busy 29 % of the time, its render thread 50 %, and its two band
threads 87 and 81 %. A fixed higher number is wrong the other way (section 8.5): three
bands cost the frames that fit a tenth more processor time for nothing, and four cost the
patchwork at tier 17 ten frames a second, six busy threads on five performance cores.

**The rule** (`BandBalance::recount`). The layer already measures how long each band works,
to move the rows the bands meet at. It has no clock of the display, as the policy that
decides whether a layer pipelines has none; what it adds is how far apart its frames are.
At every look (eight frames):

- when the slowest band worked for six tenths of the time between two frames or more
  (`GROW_SHARE`), three looks in a row, the layer takes a band more, up to the most it may
  have. Such a band is what the frames wait for, whether they come one display interval
  apart or two;
- the band taken last has to make the slowest band a tenth faster by the next look
  (`GROW_GAIN`). If it does not, it is given back, and the layer asks again after looks
  that double, up to 64: a cost that cannot be divided stays in one band however many
  there are;
- when the bands, one fewer of them, would fit four tenths of the time between two frames
  (`SHRINK_SHARE`, with a quarter added for what a band of fewer does more), eight looks in
  a row, the layer gives a band back.

The bands of a new number start at the rows that divide the cost kept so far evenly
(`resize`), and the frames after a change are not counted while each band draws the glyphs
that are new to its recorder.

**How many a layer may take** (`most_bands`). The performance cores of the machine less the
UI thread and the render thread, and two more than the default at most: three on a machine
of five performance cores. A band on an efficiency core finishes after the others and is
what the frame waits for. Only a layer with the default number follows its frames; a number
an application sets in `SkiaOptions::frame_pipelining_bands` is kept as it is. The threads
of a context are made for the most its first layer may take: one thread and one recorder
more than before on that machine, idle until a frame needs them.

**Measured** (the declarative program of the comparison, its harness, second start, two
rounds; frames a second):

| Scene | Two bands (main) | Three bands, fixed | Four bands, fixed | This change |
| --- | ---: | ---: | ---: | ---: |
| Patchwork, tier 20 | 34.3 | 43.2 | 45.0 | 41.7, 42.4 |
| Patchwork, tier 17 | 55.4 | 55.5 | 45.2 | 55.3, 54.9 |
| Patchwork, tier 12 | 57.4 | | | 57.4, 57.4 |
| Gauntlet, tier 16 | 52.4 | 52.3 | 51.4 | 50.9, 51.5 |
| Still wall, tier 20 | 48.6 | | | 48.4, 48.1 |

The run of this change was made while the machine indexed its drive (three to six cores of
other processes, where the other columns had half a core); the scene that was limited by
its bands gained what a fixed third band gave it, and the scenes that fit kept their bands.

The local gate (the window scenes, which draw through a pipelined layer, and the gauntlet;
two rounds): 24 metrics, none over its tolerance; every window scene keeps its 16.667 ms a
frame. (The first frames of two of the window scenes came sooner in that run, 1.03 to 0.71 s
and 0.22 to 0.17 s; the machine was busy and nothing is claimed for them.)

**Looked at and not changed** (section 8.4, rule 2). The layers of the other backends are
not pipelined (the pipelined layer is the Metal layer of Graphite), so there is no number
of bands to follow there. The picture of a frame is replayed by every band without a
spatial index; whether an index makes a third band cheaper is experiment #817.

**Tests.** `pipelined_layer.rs`:
`a_layer_takes_bands_while_its_frames_wait_for_the_slowest_and_gives_them_back` (frames of
an even cost at the pace of a display: two bands become four, the most, and two again when
the frames are light), `a_layer_whose_frames_fit_keeps_its_bands`,
`a_band_that_does_not_help_is_given_back` (a cost in one strip of rows: the band is given
back, and after three thousand frames the layer asks once in five hundred),
`a_layer_with_a_fixed_number_of_bands_keeps_it`. `pipelined_frames.rs`: a frame in any
number of bands shows what the layer draws; a layer has no more bands than its context has
threads.

### 9.93 Tried and left out: the rounding step in the hold of a star column, and what the measures of the gauntlet are

Experiment #802. The hold of a cell in a star column of a grid maps back to the widths of
the grid less a margin on each side, and under layout rounding the margin had a rounding
step in it (section 9.57). At the sizes of the gauntlet at tier 16, where a wrapped title
holds a pixel or two of width, two steps are all of the hold, and the hypothesis was that
about a thousand of the 2,400 measures of a frame are cards that could have held.

**The step is not needed.** A measure gives a cell of a star column its share as it is; the
columns are rounded when they are arranged, which a hold says nothing about. Without the
step the two sweeps of `measure_hold_tests.rs` pass as before (a tree laid out again inside
its holds is the tree made for that width: eleven shapes of grids, the layout rounded and
not, every quarter of a pixel), and so does a sweep of narrow trees at every sixteenth. The
change is on the branch `perf/grid-hold-under-rounding`.

**It is not what costs the measures.** The declarative gauntlet runs 2,402 measures a frame
on the main branch and 2,401 with the exact hold. The measures are not elements that were
offered a size outside their hold: they are invalidated. A frame invalidates 2,054
measures, counted by class and by what invalidated them:

| Class | A frame | By |
| --- | ---: | --- |
| `TextBlock` | 758 | itself: its text changes |
| `Border` | 399 | itself: a size set by an effect |
| `Grid` | 264 | itself: the column definitions of a progress bar replaced (#803) |
| `Polyline` | 259 | itself: the points of a sparkline replaced |
| `Polygon` | 259 | itself: the points of a sparkline replaced |
| `Canvas` | 88 | a child whose desired size changed |
| Others | 27 | |

A card holds nothing because what is in it changes, not because its hold is too narrow. The
change is left out (section 8.4, rule 6): it does not improve what it was made for. What is
left to win in the measures of this scene is in the grids whose definitions are replaced
every frame and in the shapes that are measured again for every change of their points.

### 9.94 The value of a reactive property is written into the box of the run before

A first step of experiment #804. A property of the declarative layer that follows a signal,
a memo or a closure is an effect: when what it read changes it computes the value again,
puts it in a box (`BoxedValue`, an allocation) and sets the property from the box, which
takes a copy of the value; the box is then dropped. The declarative gauntlet of the
comparison runs about 2,000 such effects a frame: 2,000 boxes asked of the allocator and
given back.

The closure that computes the value keeps the box of the run before (`KeptBox` in
`builder.rs`): a run writes its value into that box when nothing else holds it any more,
and makes a new one only then. A property that is computed once keeps nothing: the box is
kept from the second run on, so a tree of rows that each follow a signal that never changes
holds what it held. The representation of a property value (`PropValue`) is the same, and
so is the untyped setter the value goes through; the typed path of #804 is what is left.

**Measured** with the gate, against the commit that adds the benchmark (two rounds):

| `declarative::ViewBenchmark` | Before | After | Time | Instructions |
| --- | ---: | ---: | ---: | ---: |
| `shared_signal_changed` (a thousand properties follow one signal, the signal written) | 84.7 us | 70.6 us | -16.7 % | -22.50 % |
| `fine_grained_one_row_changed` (one text follows its signal) | 213.4 ns | 190.4 ns | -10.8 % | -9.53 % |

The other nine lines of the class are within 0.2 % in instructions (one within 1.3 %).

**Tests.** The 79 tests of `ferroui-view`; the benchmark `shared_signal_changed` is new and
runs with the gate (section 9.91).

### 9.95 A figure of points is given to the path of the backend as one run of lines

Experiment #819. A shape keeps its geometry when its points change (section 9.88), which
saved the objects of the framework. The path of the backend was still built point by point:
`PolylineGeometry` read each point from its collection and called `line_to` on the geometry
context, a virtual call and one or two calls into Skia for every point (one for the path of
the stroke, one more for the path of the fill where the two are apart), each time the path
was made again. A frame of the declarative gauntlet makes the paths of 518 sparkline shapes
again (section 9.93).

`IGeometryContext` gets `lines_to(points, is_stroked)`, with `line_to` for every point as
its default, so every context is right without knowing of it. `PolylineGeometry` reads its
points once (the snapshot of the collection) and gives the figure as one run. The Skia path
builder takes a run of stroked lines with one call for each of its paths (`polyline_to`),
which is what Skia has for it: nothing of Skia is done again here, fewer calls are made.

**Measured** with the gate (`layout_subsystem::ShapeGeometry`, 500 shapes of 24 points, each
changed, laid out and asked for the geometry it draws; two rounds):

| `layout_subsystem::ShapeGeometry` | Main | This change | Time | Instructions |
| --- | ---: | ---: | ---: | ---: |
| `polyline_points_replaced` | 452.1 us | 431.8 us | -4.5 % | -8.55 % |
| `polygon_points_replaced` | 431.0 us | 407.0 us | -5.6 % | -9.20 % |
| `rectangle_resized` | 643.0 us | 647.7 us | +0.7 % | +0.49 % |
| `ellipse_resized` | 399.3 us | 402.6 us | +0.8 % | +0.70 % |
| `line_moved` | 276.9 us | 276.0 us | -0.4 % | +0.66 % |

**Looked at and not changed** (section 8.4, rule 2). The other backends keep the default
until they are measured: a run is the same lines there. `PathGeometry` and the parser of
path markup give their segments one by one as they read them; a run of line segments in a
path figure could use the same operation and is not done here.

**Tests.** `stream_geometry_builder.rs`: `a_run_of_lines_is_the_path_of_its_lines` (figures
of 1, 2, 3 and 48 points, filled and not, closed and open: the path of the stroke and the
path of the fill are the ones the same lines give point by point). The tests of the shapes
and of the geometries.

### 9.96 An effect leaves a signal of many subscribers without a search

Experiment #818. The reactive runtime of the declarative layer keeps, for a signal, the list of
the effects that read it, and for an owner the list of what it owns. An effect that was
disposed, or that stopped reading a signal, was searched for in the list of the signal
(`retain`), and a node disposed by itself in the list of its owner. A signal every element of a
screen follows (a frame counter, a theme, a selection) has as many subscribers as the screen has
elements, so each element that went cost the size of the screen, and a screen of n elements
cost n squared to dispose. Counted with a new pair of benchmarks (below): at 4,000 effects the
three ways of leaving cost 14 times what they cost at 1,000.

**The change** (`src/FerroUI.View/reactive.rs`). A list of up to 16 entries is searched as
before. A longer list keeps the entry of what left it and is marked (`Runtime::leave`); it is
swept (`Runtime::sweep`) in one pass:

- before the source notifies its subscribers, so nothing that left is run or even looked at
  twice;
- before a subscriber is added to a list that is full, so a list is never longer than what it
  had room for (a list did not give its room back before either);
- before a node that may have an entry among what left follows the source again, so a node
  has one entry.

Nothing is recorded for an entry. A disposed node is told from the others by its generation,
which its entry carries; a node that stopped reading is told by what it follows now (its own few
sources), and the list remembers only whether such a node may be in it. The list of what an
owner owns is swept of disposed nodes before it would grow. A node of the runtime is no larger
(216 bytes, held by a test), and the order in which a signal notifies is the order in which its
subscribers came, as before.

**Measured** (`declarative::Leaving`, instructions of one whole operation; the pair is the
larger size over the smaller, 4.0 for a cost that is linear):

| `declarative::Leaving` | Main, 1,000 | Main, 4,000 | Pair | This change, 1,000 | 4,000 | Pair |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `rows_leave` (rows disposed one by one) | 9.25 M | 133.02 M | 14.4 | 1.21 M | 4.86 M | 4.0 |
| `owner_disposed` (a screen disposed) | 5.23 M | 74.92 M | 14.3 | 0.72 M | 2.89 M | 4.0 |
| `stop_reading` (a condition goes) | 4.97 M | 67.88 M | 13.7 | 0.96 M | 3.83 M | 4.0 |
| `broadcast` (the signal is written) | 0.615 M | 2.455 M | 4.0 | 0.617 M | 2.463 M | 4.0 |

At 4,000 effects (the gate, two rounds) rows that leave take 0.21 ms where they took 5.07 ms, a
disposed screen 0.12 ms where it took 2.49 ms, and effects that stop reading 0.15 ms where they
took 2.69 ms. A write of the signal costs 0.3 % more instructions (2 for each subscriber), and
a write of a signal with one subscriber as much as before (`fine_grained_one_row_changed`,
+0.28 %): the sweeps are out of line, so the usual path is one look at the mark. The first
version looked the source up twice there and cost that benchmark 2.0 %, which the gate
refused. The gate holds the three pairs from now on (`SCALING_CLASSES`).

A mounted screen, measured once with a benchmark that is not kept: a panel of text blocks whose
opacity follows one signal, mounted and then disposed with its owner. Disposing 4,000 rows took
89.4 M instructions (3.35 ms) and takes 17.4 M (0.92 ms); the pair of the two sizes was 10.1 and
is 4.0, so nothing else in the unmounting of controls grows faster than the rows. Mounting is
the same (45.0 M against 44.9 M).

**Looked at and not changed** (section 8.4, rule 2). `dispose` of a source takes itself out of
the sources of each subscriber, a search of the few sources of a node. The queue of dirty
effects and the cleanups of an owner are not searched. `notify` copies the list of
subscribers for each write, which is linear and is what a write costs.

**Tests.** `reactive_tests.rs`: rows that leave a signal of many subscribers are not notified,
nor are effects that take their places in the runtime, and the rows that stay are notified in
the order they came; the lists do not grow with what comes and goes; effects that stop reading
are not run by the signal, and one that reads it again has one entry and runs once; a memo of
many subscribers and an owner of many forget what left, and each cleanup runs once; the size
of a node.

### 9.97 Counted and left out: drawing items replaced one for one

Experiment #820. When the drawing items of a composition visual come or go,
`ServerDrawItems::deserialize` gives every item after the change its new place and makes every
range of 64 items after it unknown (section 9.90). That is what an insertion or a removal
needs; a replacement of as many items as it removes moves nothing and would not need it. The
experiment was to count how the changes of real frames divide before writing that case.

**Counted** (a temporary count in `deserialize`, removed; the declarative program of the
framework comparison, nine seconds of each scene):

| Scene | Changes of the items | As many added as removed | Only added | Only removed | Both, unequal | Items after a change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| gauntlet, tier 16 | 4,000 | 0 | 2,702 | 1,292 | 6 | 22 in all |
| patchwork, tier 17 | fewer than 2,000 | | | | | |
| wall, tier 20 | fewer than 2,000 | | | | | |

No change of the gauntlet replaces items one for one, and no insertion or removal has an item
after it: rows come and go at the end of the items of their holder, and what changes in a row
that stays is an update of its item (its content, its offset, its clip), which touches one
range already. The patchwork and the wall change their items so seldom that the count, which
prints at every 2,000 changes, printed nothing.

**Left out.** The walk of the items after a change and the ranges made again after it cost
nothing in these scenes, because nothing is after a change. The case of an equal replacement is
not written: no frame has one. What would have one is an element replaced by another at its
place among many siblings that share a holder (a tile of a wall given another control); a scene
of that kind is the measurement to make first if it is taken up again.

### 9.98 What a closed screen leaves: idle text layouts and the queues of its passes

Experiment #761, part (b). Whether memory comes back after a burst was not measured: the
starts (section 9.40) end at the first frame. A start can now go on (`FERROUI_GATE_CLOSE=1`,
section 8.1): the content is taken out of the window, the two threads run for half a second,
and the heap that is left of the scene is printed, with the allocation sites of what was
allocated before and during the close and is still there.

**Counted** on main. `startup/tiles` (58,696 tiles, 352,187 elements) has 1,600 MB allocated at
its first frame; after the close 350.0 MB in 1.61 million blocks were left. `startup/controls`
(1,600 templated controls) left 38.4 MB of 211 MB.

| What kept it, `startup/tiles` after the close | MB |
| --- | ---: |
| Text layouts of the 59,696 text blocks, in the cache of the font manager, with their runs and glyphs | 198 |
| The layout queues: the entries of a loop and the queue (`LayoutQueue`) | 65 |
| Emptied buffers of the compositor, the renderer and the render thread, up to 4 MB each (section 9.40) | about 64 |
| The frame buffers of the surface | 16 |
| The queue of the loaded controls (a hash table kept at 6.5 MB) | 6 |

**The text layouts.** The cache of plain text layouts (section 9.29) keeps the layouts
something holds and, of the ones nothing holds, the 4,096 used last. It looked for idle
layouts when layouts were added. A screen that is closed makes every layout of its texts idle
and adds none, so they stayed until other text was laid out. A holder that lets a shared layout
go says so already (`TextLayout::dispose`, which a text block calls when it leaves the tree
and before it asks for another layout). The cache now counts, on the thread, how many of its
layouts may be idle: a holder that lets one go adds one, a request that finds an idle layout
takes one off, and a look sets the number that is. When 4,096 more than the cache keeps idle
may be idle, and at least a quarter of the layouts kept more, the cache looks for idle layouts
as an addition does. A look goes over every kept layout, so it costs each holder that left at
most four layouts looked at. The idle layouts are then at most the 4,096 and as many more.

The first version counted the holders that left and nothing else, and looked at every 4,096 of
them. A text block lets its layout go between its measure and its arrangement and gets the same
one back, so the show of the tiles looked through a cache of up to 59,696 held layouts ten
times and found nothing: 31 ms of a show of 485 ms (sampled), which the gate refused
(`startup/tiles show_ms` +10.3 %, and the shows of five frame scenes by 6 to 12 %). With the
count of the layouts that may be idle the show looks for nothing: five starts of each side in
turn gave a show of 485 to 518 ms for main and 489 to 515 ms for the change.

**The queues.** `LayoutQueue` kept the entries of its largest loop (a list and a hash table of
every element of a first layout, and again of the layout that follows a removal) and its
queue; the renderer kept the list of the visuals that left the tree. They give back what is
beyond what an emptied buffer keeps, as the other queues of a first frame do.

**Measured.**

| After the close | Main | This change |
| --- | ---: | ---: |
| `startup/tiles`: heap left of the scene | 350.0 MB in 1,612,591 blocks | 135.2 MB in 164,608 blocks |
| `startup/controls`: heap left of the scene | 38.4 MB | 38.4 MB |

The gate (counters, frames and the gauntlet; 130 metrics, two rounds) has no line of a show
or a start over its tolerance: `startup/tiles` shows in 494 ms where main takes 505 ms and
starts in 1,636 ms against 1,647 ms. Two lines of a run were over in time (`frames/cards` on
the UI thread with the instructions of main, and the first frame of `startup/controls`);
seven starts of each side in turn gave a first frame of 39.7 ms for main and 39.6 ms for the
change.

**Tried and left out: a smaller buffer kept.** With 1 MB kept for an emptied buffer instead of
4 MB (and a hash table shrunk to what fits in it: a table shrunk to a number of items has up to
sixteen sevenths of it in places, which is how the limit of 4 MB keeps tables of 6.5 MB) the
tiles left 87.8 MB and the controls 33.5 MB. The gate refused it (130 metrics, two rounds,
against the change above): eight lines over, all of them the show and the start of scenes with
many elements (`startup/tiles` `show_ms` +12.2 % and `startup_ms` +7.0 %, `frames/reorder`
`show_ms` +9.9 %, `frames/cards` `show_ms` +8.6 %, the starts of `grow` and `pile` +5 to 6 %),
none a steady frame. A show runs several passes, and a buffer that is shrunk at the end of one
is grown again by the next. The limit stays at 4 MB.

**What is left, and what it would take.** About 95 MB of the 135 MB are emptied buffers at
their limit, about 24 MB the idle layouts the cache keeps by design, 16 MB the frame buffers.
The buffers could go lower without the cost above if they were released once, when the burst
is over, and not at the end of each pass: one job at the idle priority of the dispatcher,
posted when a buffer is emptied above its limit. Every buffer would have to be known to that
job, which is a change of its own. Resident memory does not follow the heap: it was 1,898 MB at
the first frame and 1,855 MB after the close with 1,465 MB freed, because the allocator keeps
the pages it was given.

**Part (a) of the experiment, counted and left out: writes that change nothing.** A setter of
a composition visual sends nothing for a value equal to the one it has, except the fifteen
properties that can be animated, which send it to stop an animation of the property. Counted
in those setters (a temporary count, removed; the declarative program of the framework
comparison, nine seconds of each scene): none of the 550,000 writes of the gauntlet at tier 16
and none of the 100,000 of the patchwork at tier 17 had the value the visual had; the wall at
tier 20 wrote fewer than 50,000 times. Values that do not change are stopped before the setter
(section 9.59), so a batch carries no equal write to drop.

**Looked at and not changed** (section 8.4, rule 2). The other holders of text layouts
(`TextPresenter`) call `TextLayout::dispose` already. The reactive runtime of `ferroui-view`
keeps its table of nodes at the size of the largest screen (216 bytes a node); its slots are
used again, and giving them back needs the generations kept apart from the nodes.

**Tests.** `text_layout_cache_tests.rs`:
`the_layouts_of_holders_that_leave_are_let_go_without_an_addition` (12,288 held layouts whose
holders dispose them: at most 8,192 are kept, all idle, the ones let go last).

### 9.99 A font family is read from its text once

Experiment #811, part (c). An application writes the family of a text where the text is built
(`FontFamily::from("Inter")` for every text block of a list), and markup compiled for a
template names it once for every element made from the template. `FontFamily::new` read the
text each time: the list of its sources, its collection of names and, for a list of names or a
font of the application, its key with their URLs. A family of one name took 123 ns and 2,786
instructions and left 385 bytes in five blocks; the declarative program of the framework
comparison had 769 bytes of families for every tile of its wall (section 8.5).

**The change** (`src/FerroUI.Base/media/font_family.rs`). A family is what its text and its
base URI make it and never changes. A thread keeps the families it made by their text
(`Made`, at most 256 families, emptied when it is full, so text that is made up at run time
costs a bounded memory; a text of more than 256 bytes is read each time). `FontFamily::new`
and `with_base_uri` return the family made first. A text with a source that is resolved
against the base URI has one family for each base URI; any other text has one family whatever
base URI it is given. `FontFamily::ptr_eq` holds for families made from the same text, where it
held only for copies of one family before; the equality and the hash of a family are the same,
and are found by the first comparison (the same instance) where they compared the names.

**Measured** (`property_subsystem::FontFamilyMade`, a thousand families made in turn):

| `property_subsystem::FontFamilyMade` | Main | This change | Instructions, main | This change |
| --- | ---: | ---: | ---: | ---: |
| `named` (`"Inter"`) | 122.8 ns | 7.5 ns | 2,786 | 204 |
| `list` (`"Inter, Arial"`) | 768.6 ns | 7.8 ns | 16,306 | 201 |
| `sourced` (`"resm:Application.Fonts#Inter"`) | 336.9 ns | 10.1 ns | 7,263 | 221 |
| `set_unchanged` (the family of a control set to one made from its name) | 126.3 ns | 14.9 ns | 2,970 | 390 |

The gate (`property_subsystem`, `declarative`, the text block benchmarks and the construction
of elements; 63 metrics, two rounds) has nothing over its tolerance; the four lines above take
92.5, 98.8, 97.0 and 86.9 % fewer instructions.

**Looked at and not changed** (section 8.4, rule 2). `FontFamily::default_family` is one family
of a thread already. `Typeface` and the key of a glyph typeface hold a family and compare it:
they find equal families of one text by the instance now. The other values an application
makes from text for every element (a brush from a colour name, a thickness) are plain values
without a block of their own, or are made once by the compiled markup.

**Tests.** `font_family.rs`: `a_text_is_read_once_on_a_thread` (the instance, the base URI of
a relative source, a family without a base URI), `the_families_a_thread_keeps_are_bounded`.

### 9.100 What a static element costs on the declarative layer: no owner, shared boxes

Experiment #811, parts (a) and (b). The wall of the declarative program of the framework
comparison builds 293,480 elements before its first frame, and building them is about 40 % of
its start (section 8.5). Two benchmarks now hold what the declarative layer adds to that
(`declarative::ViewBenchmark`): a wall of a thousand tiles of five elements, with the
properties an application writes for them (a size, a corner radius, a fill, a font, a font
size, a weight, alignments, margins), made of controls directly and let go
(`mount_wall_controls`), and the same wall as elements, mounted and taken out
(`mount_wall_run_once`).

**Counted.** The wall of elements took 147.5 million instructions and 9.2 ms where the wall of
controls takes 86.7 million and 4.8 ms. Sampled, function by function against the wall of
controls (self time for the thousand tiles): the allocator has 2.2 ms more (`free` 0.9, `malloc`
0.85, the clearing of new blocks 0.2), the mounting itself about 1.0 ms (`mount_instance`, the
collecting of the properties and children, `Runtime::create`, `Owner::with`). The setting of
the properties, the adding of the children and the controls themselves cost what they cost the
wall of controls. So what the layer adds is blocks: the description of an element (a box for
every value, lists) and what it keeps mounted (an owner, an instance, its slot, its values).

**An element that starts nothing has no owner.** Every mounted control had an owner in the
reactive runtime: a node, a cleanup that kept the instance alive, an entry in what the owner
above owns. An owner is for what an element starts: the effects of the values that follow
state, the handlers, what its mount hooks registered. An element with values only, no handler
and no mount hook starts nothing, and most elements of a tree are of this kind. It is mounted
without an owner (`ControlInstance::owner` is an option): what is mounted below it belongs to
the nearest owner above, as does what a patch starts for it later, and taking the instance out
takes those out one by one (`ControlInstance::dispose`). Section 9.91 did this for the second
owner an element had for its handlers; this is the first.

**Elements that give a property the same plain value share its box.** A value an element gives
a property is described as a box (`PropValue::Value`), which cannot change and is compared by
its value. The boxes of the last eight values of a type are kept on the thread, and a value
among them takes its box from there (`builder::boxed`). Only for plain values of up to 32
bytes that own nothing: a number, an alignment, a weight, a margin, a corner radius. A value
that owns something (a text, a brush, a font family) is as costly to compare as to box and is
boxed as before; brushes and font families are shared one level below (the brush of a colour,
section 9.99 for a family). A new value takes the place at the end of the eight and moves
towards the front as it is used again, so values that come once pass through one place. Of the
27 values of a tile of the benchmark, 19 take a box that is there.

**Two lists.** `flatten` made a new list of the children of every element, to take fragments
and lists apart, also where none was among them: a list that is flat already is the one given.
The list of the values of an element grew from nothing to four to eight entries as its setters
ran; it takes room for eight once.

**Measured** (`declarative::ViewBenchmark`, the gate, two rounds for each step against the step
before; the change of the instructions):

| `declarative::ViewBenchmark` | No owner | Shared boxes | Two lists |
| --- | ---: | ---: | ---: |
| `mount_wall_run_once` | -5.73 % | -4.23 % | -4.28 % |
| `mount_list_run_once` | -11.58 % | +0.03 % | -0.43 % |
| `mount_list_rerender` | -11.50 % | +0.17 % | -0.40 % |
| `run_parent_of_components[memoized by default]` | +0.86 % | -3.67 % | -5.55 % |
| `run_unchanged` | -1.24 % | +0.15 % | -1.28 % |
| `mount_wall_controls` (the wall of controls) | +0.01 % | +0.00 % | -0.01 % |

The wall of elements took 9.16 ms before the three steps and takes 7.25 ms. With the font
family of section 9.99, which both walls make for every text, it takes 122.9 million
instructions against 81.7 million for the wall of controls: one and a half times, where it was
1.7 times. None of the three gates (25 metrics each) has a line over its tolerance.

**Looked at and not changed** (section 8.4, rule 2). A dynamic list and a component that runs
again keep their owners: they start an effect. The instance of a control, its slot and the
lists of what a parent mounted are two to six blocks an element more than a control needs; a
description that is mounted once and never patched would not need to be kept at all, which is
the part of (b) that is left, with the typed setter of #804.

**Tests.** `rerender_tests.rs`:
`an_element_that_starts_nothing_has_no_owner_and_takes_out_what_is_below_it` (twenty-one
static elements make no node of the runtime; a row without an owner that goes takes the effect
of the text below it and the one a patch started for it). `builder_tests.rs`:
`elements_that_give_the_same_plain_value_share_its_box`.

### 9.101 An inherited value is raised on an object only where something there can hear it

Experiment #803, part (a). A value of an inherited property that a root or a theme sets (the
font, the foreground, the theme variant, the colour of the system bars) is a change for every
element below: each one is told when the value changes above it, and each one is told again
when it gets or loses its inheritance parent. Telling is a change notification like any other:
the change handlers of every class of the element (`on_property_changed`, seven classes deep
for a border), the handlers of the property for classes, the listeners of the object. Most
elements do nothing with it: a border has no use for a font.

**Counted** (the start of the wall of tiles of the gate, 58,696 tiles of a border, a panel and
two texts; a temporary count in the two walks, `ValueStore::inherited_value_changed` for an
object that gets a parent and `InheritedChange::reaches` for a value that changes
above):

| | Notifications |
| --- | ---: |
| Reached an object, all | 1,760,930 |
| Stopped at a value the object sets itself | 234,784 |
| Raised on a border or a panel, which do nothing with them | 1,173,924 |
| Raised on a text for the font family, which it uses | 117,392 |
| Raised on a text for the theme variant and the colour of the system bars | 234,784 |

A sample of that start has 163 ms in the two walks: about 100 ms in the notifications (43 in
the change handlers of the classes, 39 in the handlers of the properties) and 24 ms in the
typed copies of the two values and their comparison before a change is raised.

**What can hear a change.** Three things, and all three can be asked before the change is
raised:

- *The listeners of the object*: a list that is empty for most objects.
- *The handlers of the property* (`PropertyChangedObservable`): each is for a class
  (`add_class_handler`) or for every class (`subscribe`). The observable of an inherited
  property now keeps the class of each handler. `affects_measure`, `affects_arrange` and
  `affects_render` were handlers for every class that looked at the class themselves; they are
  class handlers.
- *The change handlers of the classes of the object*. The type information of a class now says
  what the handlers of the class itself are (`ChangeHandlerLayer`): absent (the class overrides
  neither `on_property_changed` nor `on_property_changed_core`, which
  `ferro_impl_classes!` and `ferro_overrides!` state already for the table of the class),
  stated, or unknown. A class states its reactions in the block that holds its handlers:

  ```rust
  ferro_overrides! { impl FerroObjectImpl for Border {
      inherited_reactions: InheritedReactions::to(|property| {
          matches!(property.name(), "UseLayoutRounding" | "BorderThickness" | "CornerRadius").into()
      });

      fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
          // ..
      }
  } }
  ```

  The answer for a property is never, always, or while a question to the object is true
  (`InheritedReaction`): an animatable follows every value while it has transitions under way,
  a styled element passes the theme variant on while it has listeners for it, a visual redraws
  for the theme variant while it may cast the shadow of the theme. A class that states nothing,
  and every class written as a plain `impl`, is taken to react to everything, as before.

The six base classes already named the properties their handlers compare with (section 9.59)
and state exactly that; `Border`, `Shape` and `TextBlock` state the names their handlers
match. The handler of the colour of the system bars was a class handler for every control that
did something only for a top level and for the control right below one: it says so
(`add_class_handler_where`, a class handler with a condition on the object).

**The answer is kept by class.** For an inherited property the observable keeps, for each class
it was asked for, whether a change reaches anything in an object of that class: no, yes, or the
question to ask the object (three questions at most; more are a yes). It is found the first
time an object of the class is reached (the handlers of the property for the class, then the
layers of the class up to the root) and dropped when a handler of the property comes or goes. A
walk finds it in a table of sixteen places, at the place of the class or the next one: twelve
classes are always found there, and past these some come from a map. (There were eight places at
first, for eight classes. A place has the answer in the bits of a word that the address of the
class leaves, so sixteen take 64 bytes more for a property that inherits.) The place is the top
bits of the address of the class times a multiplier of the table: when a new class finds both of
its places taken, the table chooses another multiplier that gives every class it holds a place of
its own two (#1736), so which classes share a place no longer depends on where the link puts
their type information. The two walks raise the change where the answer is yes or the object has
a listener, and go on to the children in every case: a value below an object that does not
hear it is passed on as before, and reads of the value never depended on the notification. What
most objects answer, that they have no value of their own, no listener and no transition, is
asked in the walk itself, without a call, and a step of the walk takes the object and one
reference to all that is the same for each of them.

**A question has to cost less than the change it saves.** The handlers of the six base classes
already leave after a test of a bit (section 9.59), so raising a change nothing reacts to is a
hundred instructions or so, most of them the two copies of the value and the list of the
handlers of the property. The first version asked its questions with a checked cast (a walk up
the classes of the object) through a list behind a cell, and a change of the font family took
2 % more instructions than before although two thirds of the notifications were gone. A
question is only asked for objects of the class that states it, so it takes the object as that
class without the walk, and a single question is called directly.

Nothing is kept for an object, and a property that does not inherit keeps nothing. The type
information of a class is 16 bytes larger.

**Counted again**, the same start: of the 1,526,146 notifications that did not stop at a value
of the object, about 1.41 million are not raised; what is left is the font family on the texts
(117,392).

**Measured** (the gate, two rounds, against the commit before the change; the change of the
instructions):

| | Instructions |
| --- | ---: |
| `trees::Propagation.theme_variant` (the theme variant of a scope above 2,000 tiles) | -49.8 % |
| `trees::Propagation.font_family`, `font_weight` | -10.6 %, -10.5 % |
| `property_subsystem::InheritanceParent.definitions_replaced` | -10.7 % |
| `property_subsystem::InheritanceParent.leaf_moved` | -10.5 % |
| `property_subsystem::InheritanceParent.text_moved` (a text hears the font) | +1.6 % |
| `styling_subsystem::ResourceLookup.switch_theme_variant` | -9.7 % |
| `styling_subsystem::DynamicResources.detach`, `reattach` | -9.0 %, -6.3 % |
| `startup/tiles`: build, show, first frame, the whole start | -4.8 %, -2.4 %, -3.3 %, -3.8 % |
| The show of the frame scenes (`items`, `moves`, `deep`, `pile`, `wall`, `cards`, `rows`) | -8.2 % to -4.0 % |
| `startup/controls` show | -2.2 % |
| `trees::Propagation.flow_direction` | +2.4 % |
| The lines of `layout_subsystem` | within 0.7 % |

`InheritanceParent` is new (`tests/FerroUI.Benchmarks/property_subsystem/inheritance_parent.rs`):
the column definitions of a grid replaced, a border and a text moved from one parent to another,
below a panel that holds the values the theme of a window gives it.

The flow direction is the case the rule costs: every visual reacts to it (it mirrors its
transform), so every change is raised as before and the question is added for every element.

The times of the two last runs of the gate are not given: other work ran on the machine and
moved them by tens of per cent in both directions. A run of an earlier state of the change on a
quiet machine had the show of the tile start at 514 ms where it was 559 ms.

The harness of the framework comparison does not resolve the change (two rounds in turn, the
commit before against the change, on a machine that idled at 1.3 to 2 cores; second start):

| Scene | First frame before | After | Frames a second before | After |
| --- | ---: | ---: | ---: | ---: |
| Wall, tier 20 | 1.77 s, 1.86 s | 1.82 s, 1.84 s | 49.4, 48.9 | 49.1, 49.0 |
| Gauntlet, tier 16 | 0.51 s, 0.55 s | 0.50 s, 0.53 s | 52.1, 50.8 | 52.6, 50.7 |
| Patchwork, tier 17 | 0.71 s, 0.73 s | 0.70 s, 0.74 s | 55.2, 55.2 | 55.5, 55.1 |

The program of the comparison is 16.5 kB larger (23,296,928 to 23,313,472 bytes).

Counted in that program (the gauntlet at tier 16, the counters of a build with them, 1,500 layout
passes): 11,668 property changes are raised a frame before the change and 8,258 after it. The
column definitions the cards replace every frame still walk (1,036 changes of an inheritance
ancestor a frame, 4,142 inherited values that differ, 4,663 objects visited): 3,410 of those
values are no longer raised on a definition, which has no use for a font. What is left of part
(b) of the experiment is that walk.

**Two reads found by the gate.** The first runs had the lines of the layout benchmarks 2 to 5 %
up in instructions, which the change does not touch. Sampled, base against candidate: a small
accessor on the path of every child was a call where it had been inlined
(`StackPanel::orientation`, read for every child of an arrangement to hand it to
`arrange_child`; then `Decorator::padding` and `Decorator::child`, which the measure of every
border reads). What the optimizer inlines moves with code elsewhere in the crate; the reads no
longer depend on it: the orientation is read once for an arrangement, and the two accessors are
inline by statement. Reading the orientation once is a gain of its own: resizing one leaf of a
wall of stack panels takes 18.9 % fewer instructions than before the change
(`layout_subsystem::Invalidation.resize_one_leaf`), a resized row of a scrolled list 11.4 %
(`ScrollContent.content_resized`).

**Not a change of what an application sees.** A handler that reacts is called as it was, with
the same values in the same order. What is not called did nothing. An application class written
as a plain `impl`, or one that overrides the change handlers without stating its reactions,
hears every change, as do the objects below it.

### 9.102 A property that follows a closure is set with the value of its type

The second step of experiment #804, after section 9.94. Counted first in the gauntlet of the
framework comparison at tier 16: about 900,000 runs of the effects of reactive properties in
14 seconds, 31 % of them giving a value equal to the one the property had; by property `Text`
45 % of the runs (31 % of them equal), `Points` 22 % (none equal), `Width` 17 % (5 % equal) and
`Foreground` 17 % (99 % equal).

The closure that the builders make for a reactive property knows the type of its value. Run by
the effect of the property, it finds the control and the property on the thread and sets the
property through the typed setter (`FerroObject::try_set_value_typed`), where every run put the
value in a box and the untyped setter looked it up by type and took a copy of it out of the box
(a text was cloned for every run). `PropValue` is unchanged: a closure written by hand is set
untyped as before, and a closure run outside its effect returns its value boxed. An equal value
is still computed and compared by the property store, which raises nothing; the copy before the
comparison is gone.

**Measured** (the gate, `declarative::`, two rounds, against the commit that adds the
benchmarks; the change of the instructions):

| `declarative::ViewBenchmark` | Instructions |
| --- | ---: |
| `shared_text_changed` (a thousand texts from one signal, each new) | -13.92 % |
| `shared_text_equal` (each text equal to the one before) | -20.03 % |
| `fine_grained_one_row_changed` | -11.71 % |
| `shared_brush_equal` (a thousand foregrounds, each the same brush) | -2.47 % |
| `shared_signal_changed` | -1.78 % |
| The other lines of `declarative::` | within 0.3 % |

The times of that run are not given: other builds ran on the machine. New:
`FerroObject::try_set_value_typed`, `FerroProperty::as_direct`.

### 9.103 Three measured steps of 0.5.1: grid text in place, run-once descriptions, selectable text runs

Each was gated against its own benchmark commit or its base on main (`scripts/perf/gate.py`, two
rounds; the change of the instructions; the times of those runs are not given, other builds ran on
the machine).

- **Grid definitions given as text take new sizes in place** (#803 part (b)). The rows and columns
  a declarative element gives a grid as text are values of the grid (`GridDefinitionsText`): a new
  text with the same count and kinds of definitions writes the sizes into the definitions the grid
  has, where an effect gave the grid new definitions. `declarative::ViewBenchmark`: a thousand bars
  that follow one signal take 7.50 million instructions as text (`grid_definitions_followed`)
  against 14.28 million with new definitions (`grid_definitions_replaced`), -47.5 %; the other
  lines of the class within 0.7 %. `Grid::set_column_definitions` is unchanged: a program that
  calls it in an effect of its own (as the declarative program of the framework comparison does)
  replaces the definitions as before.
- **An element that no reconciler reaches again keeps no description of its values** (#811, the
  rest of part (b) and part (c)). Text blocks with the same typeface, size and foreground share
  their default run properties. No line of the gate is worse; `trees::Text.create_and_measure`
  -5.56 %, `change_and_lay_out` -1.83 %. What the descriptions kept is memory, which this gate does
  not count; it is to be counted with the heap of the wall. The shared properties are kept with
  the glyph typeface generation of the thread and let go when it changes (a web font face loaded
  or deleted, a font collection added, removed or replaced, a font manager disposed of), as the
  text layout cache does: they found their glyph typeface once, and a text block made again for
  new fonts would otherwise find the typeface of the old ones (#1205). Test:
  `shared_run_properties_are_let_go_when_the_fonts_change`.
- **A selectable text block keeps the shaped runs of its text between layouts** (#649, the first
  fix of step 4): `text::SelectableTextBlockWidths.measure_at_the_other_width` -72.4 %; the rest of
  `text::` and `trees::Text` within its tolerance (the largest rise +1.5 %).


### 9.104 Left out: a spatial index in the picture of a frame for its bands (#817)

The picture of a frame was recorded with Skia's bounding-box hierarchy (`begin_recording` with a
bounding-box factory), so that each band of a pipelined frame replays only the commands that touch
it. The index was on from 2,000 commands of the picture before; `FERROUI_BAND_PICTURE_INDEX`
(`off`, `always`, a count) chose it for a run without a new build.

Measured with the harness of the framework comparison on the binary of the change, second start,
two rounds a mode on a quiet machine (frames a second, and the CPU a frame in brackets):

| Mode | patchwork, tier 17 | patchwork, tier 20 | gauntlet, tier 16 |
|---|---|---|---|
| off (the picture of main) | 52.6, 52.2 (57.5, 61.9 ms) | 37.4, 34.9 (94.2, 102.6 ms) | 41.7, 41.2 (68.7, 70.2 ms) |
| always | 52.1, 52.4 (63.1, 64.3 ms) | 34.9, 31.4 (102.5, 114.9 ms) | 39.0, 39.5 (70.4, 74.0 ms) |
| default (from 2,000 commands) | 51.6, 52.1 (64.4, 66.0 ms) | 29.3, 35.4 (121.1, 101.6 ms) | 33.8, 39.2 (84.6, 70.4 ms) |

At tier 17 the rate is the same and the CPU a frame grows by 5 to 10 %; at tier 20 and in the
gauntlet the rate falls. The hierarchy is built when the picture is recorded, on the render thread,
and the bands of these scenes cross most of the commands of the picture, so it culls little of what
a band replays. Left out (PR 872 closed); the bands keep replaying the whole picture under their
clip, which Skia's canvas rejects per draw.

### 9.105 A stream geometry written again in place: arcs, sectors, borders (#805)

Section 9.88 keeps the geometry of a shape and gives it what the shape is now, for rectangles,
ellipses, lines, polylines and polygons. Three places were left, because a stream geometry could
not be written again: `Arc`, `Sector`, and `Border` when it draws with geometries.

- `StreamGeometry::reopen` opens the geometry to define it again. The figures written on the
  context replace the ones it has; the object, its transform and what listens to it are kept, and
  it raises its change once, when the context is disposed. `open` keeps its meaning: it adds
  figures, as in the source.
- `Arc` and `Sector` write the stream geometry they have when an angle, the size or the stroke
  thickness changes (`ShapeImpl::update_defining_geometry`). A change between a full turn and a
  partial figure makes another geometry, as before.
- `BorderRenderHelper`: a border drawn with geometries that is resized writes its background
  geometry and the two stream geometries of its combined border geometry again. After a size with
  no geometry (an empty rectangle) new ones are made. Unequal corners with one thickness and the
  default sizing make no geometry on Skia and Vello, so the benchmark's border has unequal
  thicknesses too.

The local gate (macOS arm64, four rounds), against the commit that adds the three scenes of
`layout_subsystem::ShapeGeometry`:

| Line | Before | After | Time | Instructions |
|---|---:|---:|---:|---:|
| `arc_swept[Shapes=500]` | 455.8 us | 392.7 us | -13.9 % | -14.94 % |
| `sector_swept[Shapes=500]` | 428.6 us | 363.2 us | -15.3 % | -15.74 % |
| `border_unequal_resized[Shapes=500]` | 5.325 ms | 5.010 ms | -5.9 % | -6.01 % |
| The five scenes of section 9.88 | | | -1.4 to +1.4 % | -0.62 to +0.05 % |

Against the `main` of that day, frames and framework suites, 364 metrics: the one line that takes
more instructions is `ResourceLookup.switch_theme_variant` (+2.89 %). This change does not run it,
and another pull request showed the same amount against the same base. Resident memory of
`startup/tiles` varies within each side, and the other lines over their tolerance moved in time
alone.

An earlier two-round gate reported `frames/recolor` at +3.53 % instructions a frame. It came from
one disturbed round that presented 223 of its 240 frames, which the gate scales by. Three more
alternating runs of the same two binaries, each presenting 239 or 240 frames, gave +0.1 % a frame
and +0.3 % for the show.

The objects made a frame by an animated progress ring and by a resized border, which the ticket
also names, were not counted. Kept (PR 871).

### 9.106 A dynamic resource of compiled markup takes its place once per parent (#1520)

Every `{DynamicResource}` of compiled markup found its place through the service provider of the
compiled context (`Place::of`):

- the control template service;
- three walks of the parents for the anchor (an element, a resource provider, a host);
- a walk for the theme variant of its dictionary.

The time attribution of #994 put this at 0.37 ms across the first window of the WinUI theme. The
setters of one control theme and the elements of one template have the same parents, so the answer
was the same for each of them.

**How the context keeps it.** `XamlIlContext::for_stack` keeps what is computed from the parents
and services of the context:

- Every pushed entry gets an id, which names the stack below it.
- A kind of value names the parents it looks at:
  - theme variant providers for the variant and the control template flag;
  - elements, resource providers and hosts for the anchor.
- The value is kept for the stack up to the nearest such entry. The setters and the elements of a
  template, pushed and popped above it, do not change it. Whether an entry is one is asked once per
  entry and kind.
- The key also has the changes of the services that are not on the stack (scoped static providers,
  the inner service provider) and the changes of the context above it, whose stack is part of the
  parents.
- The key of a theme variant provider is still read for each resource. Whether the target is an
  element stays per resource.
- A service provider that is not a context walks as before.
- The capture of deferred content of #1519 is keyed on the same record: the ids of the stack, its
  pops and the counter of the changes off the stack (which also counts the root object and an
  extension, the cases the capture needs). Its generation is derived from them, so each change
  bumps one counter. The place of a dynamic resource adds the changes of a context above it,
  whose stack is part of its parents. The capture does not need them: it keeps the parent
  service provider and reads through it when the deferred content is built.

**Code size.** The first version added 6.9 KB of `__text` to every application with compiled markup:
three generic walks of the parents for the anchor in their own function, a second copy of the walk
for the theme variant, and the cache of `for_stack` instantiated per kind. Now:

- the anchor is found in one walk, which keeps the nearest element, resource provider and resource
  host. Each parent is asked only for what can still be the anchor: a resource provider until one
  is found, a host while there is neither. A walk that asked every parent for all three kept the
  code smaller (2.7 KB in all) but gave back three of the four points of instructions of
  `first_window`;
- `StaticResourceExtension::walk_parents` is the one walk for the anchor, the theme variant
  providers and the dictionary variant of a static resource;
- the keeping of a value of `for_stack` is one non-generic function with a slot per kind; the
  generic part only boxes and downcasts.

That is 3.4 KB of `__text` against #1519 in the dist HelloWorld and TodoMvc of the Vello backend
(9,943,548 to 9,946,936 bytes for HelloWorld), from 6.9 KB.

A key on every push would not do: each setter of a control theme is pushed before its
`ProvideValue` and popped after it, and the elements of a template are each pushed on the one
before. With only the top entry skipped, the variant part was still computed 319 times for the 696
dynamic resources of the first window of the WinUI theme. With the key on the nearest entry a kind
looks at, it is computed 75 times; the anchor part is computed 242 times.

**Measured** (macOS arm64):

- The local gate, dist, 2 rounds, counters and the framework benchmarks of markup and themes,
  against `main`:
  - the new `themes::FirstWindowBenchmark.first_window` (a new Fluent theme, then a window of
    eleven common controls: the setters of their control themes and their templates are made for
    the first time) went from 3.792 ms to 3.619 ms (-4.6 %), with -2.75 % instructions;
  - none of the other 15 lines moved beyond its tolerance; the largest change in instructions is
    +0.65 %.
- The same gate against #1519 (one deferred capture for the packed rows), which this change lands
  on, with the smaller code: `first_window` -4.41 % instructions (3.451 to 3.091 ms, on a machine
  that also ran a virtual machine and other builds); `init_winui_theme` +0.07 % instructions; none
  of the 17 lines beyond its tolerance. Before the code was made smaller: -4.26 % and -0.04 %.
- The first window of the WinUI theme (`set_content` and `show` of a window of 16 controls),
  7 alternating launches each: the medians moved within the noise of the launches, from -1.2 % to
  +0.4 % in one series of 7 and from -0.2 % to +5.0 % in another. The time is too short against
  the noise of a launch to show a change of this size; the gate counts the instructions.
- Paired dist start-up, the first frame, 60 rounds alternating, the medians of the paired
  differences:
  - `hello_window` +0.47 %;
  - `themed_window` with Simple -5.56 % and with Fluent -1.84 %;
  - the HelloWorld sample of the WinUI theme -0.28 %.
  None is slower. The 95 % intervals reach from about -4 % to +4 % (Simple from -13 % to
  +10 %): the machine ran other builds and a busy browser tab in the first 20 rounds, which were
  not decisive.

**Left as it is.** `{StaticResource}` also walks the parents for the theme variant of its
dictionary, and its lookup by name was +0.06 ms in the attribution of #994, too small for a ticket
there. It can take the same `for_stack` when a measurement shows it.

### 9.107 The common elements in a block of 1,024 bytes (#1503)

Section 9.65 moved the common elements from the allocator's blocks of 2,048 bytes to those of
1,792, and sections 9.67 to 9.71 to 1,280. Reads across 10,000 elements that reach the heap
buffers of their value stores then took up to twice as long in time with the same instructions
(`ControlRead.inherited_held` 10.4 to 11.7 ns in 0.5.0 on an Apple M1, 23.9 to 24.7 ns on main).
Section 9.65 found the cause in the stride of the elements, not in the code: the same build with
`Border` padded into a block of 2,048 or 4,096 bytes read at the earlier speed, at 1,536 or 1,792
it did not. A stand-in on the M1 with the same pattern of memory read at 5.7 ns with allocations
of 960 to 1,024 bytes (a stride of 1,024) and at 14.0 ns with 1,040 to 1,792. Padding back to
2,048 would cost every element 60 per cent more memory; a block of 1,024 costs less than the
1,280 of main.

**The layers.** `InputElement`, the layers every element has, was 1,008 bytes, a whole block of
1,024 before a class added a field. The layers are `repr(C)` in the order their fields are
declared, so a small field between two words was padding, and several words held what few
elements have. 208 bytes less:

| Layer | Change | Bytes |
| --- | --- | ---: |
| `FerroObject` | The inheritance children, a `RefCell` of a deque (40 bytes), are made with the first child: a `OnceCell` of a box. The leaves of a tree never have one. | -32 |
| `StyledElement` | The resource dictionary and the styles join the box of the events few elements have a handler for (now `RareState`). The implicit theme is an option cell and a flag, where a `RefCell` of a three-state enum was 32 bytes. The name is a box of one word. The small fields are together. | -72 |
| `Visual` | The composition extras, kept once made, are a `OnceCell` of a box with the borrow flag inside. The small fields are together. | -24 |
| `Layoutable` | The previous measure, the previous arrangement and the measure hold have no tag: `AbsentCell`, where a first coordinate that is not a number is none (a measure at a size that is not a number and an arrangement in a rectangle that is not one panic before they are kept). The two events few elements have a handler for and the subscription one of them needs are behind one word. The small fields are together. | -48 |
| `Interactive` | The handlers of the routed events of the instance are made with the first one. | -24 |
| `InputElement` | The effect input is an option cell. | -8 |

**The classes.** With `InputElement` at 800 bytes:

- *Options without a borrow flag.* A part, a timer or an owner kept as a `RefCell` of an option
  is read by cloning and written whole: an `OptionCell`, eight bytes less each (`TemplatedControl`,
  `ContentControl`, `ContentPresenter`, `ScrollBar`, `Slider`, `ToggleSwitch`, `AccessText`). The
  layout thickness of `Border` and `ContentPresenter` is an `AbsentCell`.
- *What few have, behind one word.* `Control`'s data templates join its rare state (every control,
  -8). A button's command subscription, `IsDefault` / `IsCancel` handlers and flyout
  subscriptions (-144). An image's variant and its two subscriptions (-88). The UTF-16 form of
  the text of a text block, whose box is reused for the next text (-56).
- *What a layout pass does not read, in a box made with the element.* The classes that were in
  blocks of 1,536 and 1,792 (`ScrollContentPresenter`, `TextPresenter`, `ScrollViewer`, `TextBox`,
  `ItemsControl` and the selecting item controls, `ComboBox`, `MenuItem`,
  `VirtualizingStackPanel`) keep their gestures, anchors, snap points, caret and selection, undo
  history, change notification values and subscriptions in a box of their own. The fields a
  layout pass reads stay in the element: the extent, the viewport, the zoom, the text layout,
  the realized elements. Each of these elements costs one allocation more, and less memory than
  before: a scroll content presenter is a block of 1,024 and a box of 432 bytes where it was a
  block of 1,536.

Every class the default themes build most is now at most 1,024 bytes with its counts:

| Element, with its counts | Bytes before | Bytes after | Block before | Block after |
| --- | ---: | ---: | ---: | ---: |
| `Border` | 1,248 | 1,016 | 1,280 | 1,024 |
| `TextBlock` | 1,272 | 984 | 1,280 | 1,024 |
| `ContentPresenter` | 1,216 | 968 | 1,280 | 1,024 |
| `Grid` | 1,224 | 1,008 | 1,280 | 1,024 |
| `Panel`, `StackPanel`, `Canvas` | 1,080 | 864 | 1,280 | 1,024 |
| `Button`, `ToggleButton`, `CheckBox` | 1,264 | 888 | 1,280 | 1,024 |
| `ContentControl`, `Label`, `ListBoxItem` | 1,096 | 864 | 1,280 | 1,024 |
| `ScrollBar` | 1,320 | 1,016 | 1,536 | 1,024 |
| `ScrollViewer` | 1,392 | 944 | 1,536 | 1,024 |
| `ScrollContentPresenter` | 1,744 | 1,024 | 1,792 | 1,024 |
| `TextBox` | 1,536 | 904 | 1,536 | 1,024 |
| `ListBox` | 1,648 | 1,000 | 1,792 | 1,024 |
| `ComboBox`, `MenuItem` | 1,872 | 984, 992 | 2,048 | 1,024 |

`element_size_tests.rs` holds 43 classes to 1,024 bytes; its ignored test `element_sizes_report`
prints the size and block of every layer and class.

**Not padded.** A class far below 1,024 bytes (a button is 888) is kept in a block of the
allocator's steps of 16 bytes, so its elements are not a power of two apart; the stand-in found
896 bytes slow. Padding them to 1,024 would add memory to every element and fit the sizes to one
allocator: Windows and Linux place blocks differently. The allocator side, a size-class arena for
elements, would be a ticket of its own.

**Measured** (macOS arm64; the machine had a load of 9 to 17 from other work):

- *Direct runs* of the layers and the common controls (the first two parts) against main, dist,
  5 rounds a side, alternating. `ControlRead[Objects=10000]` (borders, 1,016 bytes): every read
  11 to 35 per cent faster with the same instructions, `inherited_held` 10.07 to 8.24 ns, below
  the 10.29 ns this Mac measured in blocks of 2,048 before section 9.65. `trees::Propagation`
  (tiles of borders, text blocks and panels): `is_visible` 416.8 to 226.3 us, six of the other
  seven lines faster beyond their tolerance. The new `property_subsystem::ElementRead` reads
  10,000 elements of one class: `Border` (1,016) and `Grid` (1,008) 15 to 35 per cent faster,
  `TextBlock` (984) and `ContentPresenter` (992) 5 to 22 per cent, `Button` (888) 16 per cent
  faster on one read and inside tolerance on the other two (+4.6 and +9.5 per cent).
- *The reduced gate* of the whole change against main (counters, the property, tree, layout
  and styling benchmarks), dist and release, with main merged in. The counter checks pass. The
  machine had a load of 11 to 40, so the times decide nothing and the instructions do. Over two
  per cent in both profiles, and the same in the median of five runs of each line:
  - the elements with handlers of `layout_updated` or of the effective viewport read them
    through their new box: `LayoutListeners.layout_updated_idle` +5.9 per cent,
    `effective_viewport_moved` +3.4 per cent, with 1,000 such elements;
  - taking a tree down frees the boxes made for it: `trees::Lifetime.clear` and
    `Scaling.clear` +4.1 per cent, `remove_half` +3.8 per cent, in less time.
  A measure and an arrangement that do nothing compare the kept size or rectangle directly
  (`AbsentCell::holds`): `Invalidation.resize_one_leaf` -1.0 per cent, where asking whether one
  is kept first had cost it +3 per cent. The first gate also had two lines over in dist only
  (`Propagation.is_visible` +10.6 and `Scaling.toggle_class[Tiles=4000]` +9.0 per cent, in its
  first and only round). They are not in the code: under that load the instruction count of
  one run of the same binary moves by up to 30 per cent, and the median of five runs of each of
  the two binaries of that gate is the same within 0.1 per cent (`is_visible` 1,118,592 and
  1,117,705 instructions), as it is for a build of both with symbols and for the gate of the
  merged change (0.00 and -0.09 per cent).
- *The heap of a start* (`startup/controls`, 1,600 templated controls, section 9.61): 150.77 to
  146.38 MB asked for (-2.9 per cent), in 33,698 blocks more (the boxes); 150.01 to 143.81 MB in
  the blocks of the allocator (-4.1 per cent). The elements alone: 27.87 to 22.59 MB in their
  blocks.

**What stays as it was.** What the elements do. No public API changes; `AbsentCell` is a new
hidden utility beside `HotValue`. The value store is not touched.

**Not upstream.** Upstream has these as fields of the classes; what they hold is the same.

**Tests.** `absent_cell.rs` (a cell holds none until a value is set, and after none is set, in
the bytes of the value), `instance_data_adds_nothing_to_an_object` (`FerroObject` at 216 bytes),
`element_size_tests.rs`. The base and control suites cover the rest.


### 9.108 Cross-platform and all-backend startup optimization + Vello mega-scene chunking

Startup latency across all rendering backends (`Skia`, `ProGPU C++`, `ProGPU Rust`, `Quartz Metal`,
`Vello GPU`, `Vulkan`, `OpenGL/EGL`) and desktop/mobile hosts (`macOS`, `iOS`, `Win32`, `X11`) was
profiled and optimized using the Cranpose desktop comparison harness (`gauntlet:12`, `wall:9`,
`patchwork:17`), with visual rendering parity verified against Skia across all 5 macOS backends.

**Changes by layer:**

1. **Shared Metal PSO persistence & AOT shader lookup (`FerroUI.Metal`)**:
   - Fixed `read_given()` lock race and language-version fallback in `shader_libraries.rs`.
   - Swizzled `newLibraryWithSource:options:completionHandler:` in `shader_libraries.m` so Skia
     Ganesh async library compilation hits bundled AOT `.fmz` tables.
   - Added a persistent per-app, per-renderer `MTLBinaryArchive` PSO disk cache
     (`~/Library/Caches/<exe_name>/metal-pso/pso-<renderer>-<registryID>-<osHash>.metallib`,
     keyed by `arguments[0].lastPathComponent` so app cache state is cleanly isolated and reset on
     fresh installs; disabled via `FERROUI_SHADER_CACHE=0`, `FERROUI_METAL_LIBRARIES=off`, or
     `MTL_SHADER_CACHE_DISABLE=1`, overridable via `FERROUI_SHADER_CACHE_DIR`).
   - An archive that was opened is only read, and each start writes the pipelines it did not find into one of its own beside
     it. Adding to an opened archive made the file larger with every start, because Metal writes all of it again with each
     addition: six starts of a program with the same pipelines took it from 1.0 to 21.5 MB, and the first frame from 602 to
     1,207 million instructions over five starts (on macOS 26 Metal can also fail to write such an archive at all). Up to
     seven files of 4 MB in all are opened; where there is more, the pipelines of the process take the place of all. What a
     process left that ended while it wrote is removed after a day (`shader_archive_tests.rs`).
2. **Core framework, declarative mount, and macOS host (`FerroUI.Base`, `FerroUI.View`, `FerroUI.Native`)**:
   - Deferred system font enumeration (`SystemFontCollection::ensure_families_loaded`) and
     `GlyphTypeface` `glyf`/localized-name/vertical-metric parsing until first access.
   - Wired cross-platform `Compositor::prepare_render_interface()` (fixing a no-op on Win32, X11,
     Wayland, Android, and LinuxFB) and immediate Frame-1 wake in `SleepLoopRenderTimer`.
   - Batched `Host::Panel` child insertions via `add_range`/`insert_range` in `FerroUI.View/mount.rs`
     and exposed optional multi-backend `FERROUI_RENDERER` selection (`skia`, `progpu`,
     `progpu-rust`, `quartz-metal`, `vello-gpu`) in `FerroUI.View` and `benchmarks/comparison/compare.py`.
   - Guarded `ThreadingInitializer`, removed macOS Dock activation bounce in `app.mm`/`main.mm`,
     and reused the probed Metal device and CGL context in `FerroUI.Native`.
3. **ProGPU C++ and Rust parity (`FerroUI.ProGPU`, `FerroUI.ProGPU.Rust`, `ProGPU#529`)**:
   - Bypassed `wgpu-hal 31`'s unconditional 40–100 ms Metal ICB probe in `FerroUI.ProGPU.Rust`
     (`InstanceFlags::STRICT_WEBGPU_COMPLIANCE` + direct `hal_adapter.open`) and enabled iOS Metal
     parity.
   - Replaced eager `FontCatalog::warm_system_async()` with fast multi-candidate default family lookup
     (`FAST_DEFAULT_CANDIDATES`) and lazy per-character `cmap` `PlainAsciiTable` (eliminating 95×
     eager `probe_native_ascii` per face) in both C++ and Rust backends.
   - Enabled default per-app persistent `PGPR` pipeline records
     (`~/Library/Caches/<exe_name>/progpu/{cpp,rust}-<fmt>-<exeHash>.pgpr`, hermetic under
     `#[cfg(test)]`) with Frame-2/Frame-16 background async persistence and Frame-1 `LoadOp::Clear`
     in `pipelined_layer.rs`.
   - Split eager `ProGPU.Native` C++ pipeline bundles (`ensure_native_fast_pipelines`,
     `ensure_native_text_clip_pipeline`, `Text.wgsl`, `Vector.wgsl`) into fine-grained lazy helpers
     (`wieslawsoltes/ProGPU#529`).
4. **Skia, Vulkan, Quartz Metal, Vello GPU, and other platform hosts**:
   - **Skia**: Lazy `FontManagerImpl` with cached OS default family; moved Graphite Frame-2
     `prewarm_runtime_effects()` off the live canvas into a background `GraphitePrewarmContext`;
     enabled `skip_gl_error_checks` in release; removed duplicate `gr_context.flush()`; tried
     `GL_DEPTH24_STENCIL8` first on desktop GL FBOs.
   - **Vulkan**: Reused the probed `VulkanDevice` instead of disposing and recreating it; guarded
     Frame-1 `vkDeviceWaitIdle` when no swapchain image has been acquired yet.
   - **Quartz Metal**: Installed `ferroui_metal` PSO archive hooks; lazily compiled 8 of 11 Metal
     pipelines and deferred 4096-slot `MTLCommandQueue` creation (removing a throwaway queue and
     startup event sync); cached default font family name.
   - **Vello GPU**: Fast-path OS default/common font lookup bypassing `fontique::Collection::new`
     system disk scans; bypassed `wgpu-hal 31` Metal ICB probe + installed `ferroui_metal` PSO
     archive hooks; skipped unused `VelloGlWindows` when GPU init succeeds; **fixed `patchwork:17`
     GPU bump-allocator overflow** (`vello_encoding 0.11` fixed `bin_data`/`lines` limits caused a
     blank white Frame 1 and huge white holes across subsequent dirty-rect frames, `MAE 111.99/255`)
     by splitting oversized frames into automatic on-GPU `overflow_chunks` composited through a
     scratch texture (`vello_gpu_scene_sink.rs`, zero overhead on normal frames).
   - **X11 / OpenGL EGL / Win32 / iOS**: Lazy `XCreateFontSet` in `x11_info.rs`; single-config
     `eglChooseConfig` fast path when `probe.is_none()` (with fallback when `single[0] == 0`);
     skip monitor enumeration in `win32_platform.rs` when `sleep_loop_render_timer` is `None`;
     guard Frame-1 `waitUntilCompleted()` in `FerroUI.iOS`.

**Measured (macOS arm64, Cranpose comparison harness, diagnostic runs under background build load):**

| Backend | Scenario | Baseline Cold / Warm First Frame | Optimized Cold / Warm First Frame | Baseline → Optimized Warm FPS | Visual Parity vs Skia (Frame 30 MAE) |
|---|---|---:|---:|---:|---:|
| Skia | `gauntlet:12` | 1.380s / 0.440s | 1.700s* / 0.510s* | 30.3 → 38.3 (+26%) | Reference |
| Skia | `wall:9` | 1.210s / 0.470s | 1.210s / 0.480s | 50.7 → 50.7 | Reference |
| Skia | `patchwork:17` | 1.560s / 0.840s | 1.700s* / 1.030s* | 6.3 → 9.7 (+54%) | Reference |
| ProGPU (C++) | `gauntlet:12` | 2.600s / 0.570s | 1.900s (−27%) / 0.540s (−5%) | 30.7 → 45.3 (+48%) | 1.07 / 255 (`>64`: 0.02%) |
| ProGPU (C++) | `wall:9` | 1.630s / 0.520s | 1.330s (−18%) / 0.480s (−8%) | 49.7 → 50.7 (+2%) | 0.79 / 255 (`>64`: 0.00%) |
| ProGPU (C++) | `patchwork:17` | 2.450s / 0.990s | 1.840s (−25%) / 0.910s (−8%) | 21.0 → 29.7 (+41%) | 1.61 / 255 (`>64`: 0.35%) |
| ProGPU (Rust) | `gauntlet:12` | 2.330s / 0.640s | 1.520s (−35%) / 0.440s (−31%) | 21.7 → 47.0 (+117%) | 1.07 / 255 (`>64`: 0.02%) |
| ProGPU (Rust) | `wall:9` | 1.560s / 0.460s | 1.190s (−24%) / 0.440s (−4%) | 51.0 → 51.7 (+1%) | 0.79 / 255 (`>64`: 0.00%) |
| ProGPU (Rust) | `patchwork:17` | 2.270s / 0.900s | 1.740s (−23%) / 0.850s (−6%) | 17.0 → 35.3 (+108%) | 1.56 / 255 (`>64`: 0.22%) |
| Quartz Metal | `gauntlet:12` | 1.450s / 0.460s | 1.500s* / 0.540s* | 6.3 → 12.3 (+95%) | 1.70 / 255 |
| Quartz Metal | `wall:9` | 1.460s / 0.540s | 1.300s (−11%) / 0.520s (−4%) | 49.0 → 49.7 (+1%) | 2.20 / 255 |
| Quartz Metal | `patchwork:17` | 2.130s / 1.060s | 1.920s (−10%) / 1.150s* | 5.3 → 10.3 (+94%) | 3.03 / 255 |
| Vello GPU | `gauntlet:12` | 2.320s / 0.510s | 2.600s* / 0.560s* | 12.3 → 21.7 (+76%) | 1.10 / 255 |
| Vello GPU | `wall:9` | 2.250s / 0.550s | 2.380s* / 0.530s (−4%) | 48.0 → 49.3 (+3%) | 2.51 / 255 |
| Vello GPU | `patchwork:17` | 2.800s / 1.450s | 2.860s* / 1.070s (−26%) | 4.0 → 8.3 (+108%) | 111.99 → **5.95 / 255** (white holes fixed) |

*\*Measured while unrelated background builds held 8–10 CPU cores (`other_cores` 7.7–9.5 vs lighter baseline load).*

**Tests.** 6,708 unit tests passed across all 9 modified crates (`ferroui-base`: 5,617, `ferroui-vello`: 548, `ferroui-view`: 146, `ferroui-progpu`: 103, `ferroui-progpu-rust`: 94, `ferroui-vulkan`: 88, `ferroui-opengl`: 78, `ferroui-quartz`: 31, `ferroui-metal`: 3); `private-references.py` and `size-rules.py --check --duplicates` pass.

### 9.109 Full `gui-bench` Suite & Interactive Scaling Optimizations (Core Framework + All 5 GPU / 3 Raster Backends)

To validate interactive scaling on realistic applications (33,228 real retained elements in `app:3000` with zero app-side virtualization/culling, and 1,000,000 virtualized rows in `list:1000000`) across every FerroUI backend and platform, we added [`benchmarks/gui-bench/`](../../benchmarks/gui-bench/README.md) implementing the full [`huacnlee/gui-bench`](https://huacnlee.github.io/gui-bench/) specification (`1280×800`, 17 `app` steps + 7 `list` steps, `APP_CHECKS` 9/9 + `LIST_CHECKS` 4/4 pixel verification, `idle_frames == 0`, standalone windowed mode + deterministic GPU/raster benchmark harness + `run.py` matrix driver) and executed three optimization waves across `FerroUI.Base`, `FerroUI.Controls`, `FerroUI.ProGPU`, `FerroUI.ProGPU.Rust`, `FerroUI.Quartz`, and `FerroUI.Vello`.

**Changes:**
1. **Core framework (`FerroUI.Base`, `FerroUI.Controls`):**
   - **Zero-geometry sharp `BorderRenderHelper` fast path (`utils/border_render_helper.rs`)**: sharp-corner borders (`CornerRadius::default()`) of any non-uniform thickness or `BackgroundSizing` emit direct `fill_rectangle` calls instead of allocating 3 `StreamGeometry` + 1 `CombinedGeometry(Exclude)` per border (eliminated 12,000 geometry `FerroObject`s on `app:3000`).
   - **In-place child reordering (`FerroList::reorder_by_indices`, `Panel::reorder_children`)**: permutes children, logical children, and visual children in place using `Move` semantics without tree detach/attach, style/inheritance churn, or `TextLayout` eviction; made `Panel::child_index_changed` lazy (`OnceCell`).
   - **Per-item draw visibility (`DRAW_ITEM_VISIBLE`) & hidden-visual elision (`composition_draw_item.rs`, `server_draw_items.rs`, `visual.rs`, `compositing_renderer.rs`, `update.rs`)**: removed `is_visible` from `affects_render` and `needs_own_composition_visual`, skipped `visual.render()` on hidden visuals (`ELIDED_SKIPPED_HIDDEN_RENDER`), added `DRAW_ITEM_VISIBLE` so toggling elided visibility updates draw items in place without rebuilding `ScrollContentPresenter`'s draw-item list, raised `ELIDED_MOVE_VISUALS` (`8 -> 16`) & `ELIDED_MOVE_NODES` (`32 -> 48`), skipped no-op `PropertiesDirty` on non-drawing resized containers (gated on `ELIDED_SEEN`), and gated `drain_dirty_rects` `add` on `!are_dirty_regions_disabled()`.
   - **Parent-grouped viewport-deferred offscreen recording (`visual.rs`, `compositing_renderer.rs`, `render_data_writer.rs`)**: defers `visual.render()` for elided visuals outside their `ClipToBounds` holder's 1-viewport padded rect (`ELIDED_DEFERRED_OFFSCREEN`), tracks only top-most deferred containers with targeted `DEFERRED_GEOMETRY_VERSION` (`ELIDED_HAS_DEFERRED`), caches holder clip rects per pass, prunes unrecorded offscreen branches in `collect_composition_entry`, and shrinks `RenderDataWriter` initial capacity (`256 -> 48` bytes).
   - **Attach/styling/inheritance/events fast paths (`styled_element.rs`, `styles.rs`, `value_store.rs`, `control.rs`, `visual.rs`)**: added `Styles::has_any_rules()` and top-down `AttachStylingContext` caching `implicit_theme` by `style_key()`; batched all changed inherited properties into a single DFS + single `inheritance_generation::advance()`; skipped `SizeChanged`/`Loaded`/`Unloaded` `EventArgs` allocation & routing when unoverridden and unlistened; replaced `LoadedQueues`'s 33k-entry `HashMap` with an intrusive `loaded_queue_slot: Cell<u32>` inside existing `Control` alignment padding (0 net bytes added); fast-pathed `render_transform`, `z_index`, `invalidate_mirror_transform`, and subtree `recalculate_children`.
   - **Layout & text caching (`text_layout.rs`, `text_layout_cache.rs`, `text_block.rs`, `canvas.rs`, `scroll_content_presenter.rs`)**: fast-rejected `try_create_single_line_ascii` when wrapping exceeds `max_width`; raised `MAX_TEXT_LENGTH` (`256 -> 1024`) & `IDLE_TEXT_CAPACITY` (`64 -> 256 KB`); canonicalized `NoWrap` + `TextTrimming::None` + `TextAlignment::Left` `max_width = INFINITY` in `TextBlock::create_text_layout_core`; avoided eager `TextRunCache` allocation for shareable plain text; bumped `SHARED_RUN_PROPERTIES` (`8 -> 32`); skipped `invalidate_arrange` on kept left-aligned text; added `Canvas` size-independent arrange fast path and `ScrollContentPresenter::measure_hold_override`.
2. **ProGPU C++ & Rust (`FerroUI.ProGPU`, `FerroUI.ProGPU.Rust`):**
   - Fixed `pipelined_layer.rs` frame-pacing stalls by raising `MIN_LATE_COST` (`250 µs -> 4 ms`) and measuring `last_frame_cost` before `session.dispose()` so GPU fence waits never false-trigger 2-tick `draw_ahead` + 8 ms sleep loops (`list:1M` `scroll` 5.0–5.6× faster, `click-menu` 4.4–6.4× faster).
   - Guarded degenerate `> 8192 px` box-shadow targets in `drawing_context.rs`; raised `SHAPE_CACHE_MASK` (`4095 -> 8191`), `MAX_LEN` (`128 -> 256`), added isolated ASCII sub-slice caching, and added an all-ASCII fast path in `ProGPU.Rust/text_shaper.rs` bypassing `canonical_combining_class`/`script`/`itemize_scripts_into`.
3. **Quartz Metal (`FerroUI.Quartz`):**
   - Fixed CoreText default family resolution in `native.m` (`q_font` passed `kCTFontSymbolicTrait: @(0)` with no family name, causing CoreText on macOS to match the first alphabetical font `Academy Engraved LET` which lacks bold faces and forced every `SemiBold`/`Bold` label through synthetic-bold `CGPathCreateCopyByFlattening` + Metal compute passes instead of the glyph atlas) and guarded `FontSimulations::Bold` on `font.weight.0 < 600` in `fonts.rs`.
   - Enabled `MetalTarget::clips_regions_per_draw() -> true` (`metal.rs`), made `BOX_SHADOWS` cache keys translation-invariant (`effects.rs`), and added a 4096-entry `ferro_thread_local!` `QUARTZ_SHAPE_CACHE` (`fonts.rs`).
4. **Vello GPU (`FerroUI.Vello`):**
   - Extended closed-form Gaussian box shadows to `radius <= min_edge / 3.0` (`drawing_context_impl/box_shadows.rs`), reused `platform_queue` directly in `gpu/metal.rs` so `order_platform_after_device` is a zero-cost no-op (reverted by #2030: a queue of the platform with 64 command buffers hangs a frame of many layers, `vello-backend.md`, section 11.2), bypassed intermediate `region_texture` + copy on full-target covered frames (`scene/vello_gpu_scene_sink.rs`), and skipped dead `rounded_rect_path(rect)` construction for plain rectangles.

**Measured (`app:3000` = `33,228` elements, `1280×800`, macOS M3 Pro, 3 iterations, p50 ms, 100% Pixels `OK`, `idle_frames=0`):**

| Backend (Surface) | `start` (base→opt) | `rss` (base→opt) | `h-nav` | `h-row` | `cmp` | `filt` | `sort` (base→opt) | `menu` (base→opt) | `srch` | `p-msg` | `p-ovw` | `rsz` | `rsz-m` | `scrl` | `live` |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| **skia** (Metal, quiet) | 517→**316.8** | 254→**159.6 MB** | **1.03** | **1.24** | **1.38** | **5.96** | 371→**5.09** | 1.90→**0.99** | **8.13** | 247.3 | **311.9** | **18.16** | 34.74 | **2.24** | 1.20 |
| **progpu** (Metal, quiet) | 636→447.0 | 282→191.2 MB | 1.25 | 1.31 | 2.72 | 6.53 | 383→5.98 | 10.1→2.30 | 9.75 | 265.6 | 342.2 | 19.93 | **33.52** | 4.28 | 1.28 |
| **progpu-rust** (Metal, quiet) | 666→461.1 | 278→186.0 MB | 1.39 | 1.43 | 3.32 | 6.79 | 386→5.59 | 9.76→1.52 | 8.24 | 255.0 | 326.3 | 19.46 | 35.37 | 3.68 | 1.28 |
| **quartz-metal** (Metal, fat LTO*) | 950→**353.3** | 268→163.6 MB | 3.33* | 3.37* | 4.10* | 8.77* | 440→9.30* | 1.67→5.58* | 12.17* | **243.9** | 338.8 | 20.65 | 40.18 | 5.96* | 3.07* |
| **vello-gpu** (Metal, quiet) | 543→336.0 | 257→162.5 MB | 2.48 | 3.00 | 3.98 | 7.81 | 382→6.53 | 3.37→2.66 | 9.55 | 247.9 | 353.7 | 20.34 | 36.85 | 3.90 | 2.26 |
| **skia** (Raster, fat LTO) | 556→319.0 | 248→156.6 MB | 1.60 | 1.71 | 2.30 | 7.11 | 368→5.38 | 1.76 | 9.65 | 252.7 | 335.1 | 18.28 | 37.12 | 3.43 | 1.47 |
| **vello** (CPU, fat LTO) | 515→**253.4** | 250→**154.8 MB** | 1.13 | 1.98 | 2.83 | 6.85 | 466→5.02 | 1.94 | 10.23 | **232.7** | 347.9 | 20.01 | 39.22 | 5.29 | 1.00 |
| **vello-hybrid** (Raster, fat LTO) | 463→255.2 | 249→155.0 MB | **1.01** | 1.59 | 2.78 | 7.74 | 453→5.87 | 1.88 | 9.96 | 237.6 | 338.3 | 19.81 | 39.68 | 5.61 | **0.95** |

`list:1,000,000` (with `IRecyclingDataTemplate` in-place row recycling): `skia` Metal `start=66.4 ms`, `rss=57.1 MB`, `scrl=2.55 ms`, `fling=3.45 ms` (`0%` missed @ 144 Hz); `progpu` `scrl=15.77→3.18 ms`, `progpu-rust` `scrl=16.27→2.89 ms` (`0%` missed); `quartz-metal` `start=148.6→46.4 ms` (#1 fastest GPU startup), `scrl=10.76→5.69 ms*`, `fling=19.32→6.73 ms*`; `vello` CPU `start=12.0 ms`, `rss=51.7 MB`, `scrl=3.90 ms`, `fling=4.41 ms` (`0%` missed).
*\*`quartz-metal` final fat-LTO sweep ran under concurrent 4–8 core background `clang++` load (quiet `quartz-metal` `hover-nav` was `1.42 ms` and `live` `0.98 ms` prior to the CoreText fix).*

**Tests.** Unit tests passed across every modified crate (`ferroui-base`: 271/271 targeted + 11/11 `text_layout_cache_tests`, `ferroui-controls`: 906/906 targeted including `element_size_tests`, `loaded_queue_tests`, `border_render_helper`, and `text_block_tests`, `ferroui-progpu`: 103/103, `ferroui-progpu-rust`: 94/94, `ferroui-quartz --features metal`: 70/70, `ferroui-vello --features gpu`: 620/620); all CI source convention and codegen checks (`private-references.py`, `size-rules.py --check --duplicates`, `convert-thread-locals.py --check`, `generate_composition.py --check`, `generate_view_builders.py --check`, `generate_api_model.py --check`, `idioms/inventory.py --check`) pass.

### 9.110 LLVM IRPGO and hybrid thin-LTO + PGO release pipeline (#2235)

Memory-map profiling (`vmmap`) of `ferroui-gui-bench` (`app:3000`, macOS arm64) showed that only
**14.3 / 36.7 MB (39.0 %)** of `__TEXT` becomes resident during a full interactive session, while a
cold launch faults **1,098** pages (`+260 ms`). Combined with the `llvm-profdata` function census
(`86.1 %` cold at startup `app:30`; `69.1 %` cold across `app:30+300+3000+list:1M`), profile-guided
compilation is the primary native lever for shrinking hot code footprint without paying fat-LTO
build times (`1,204 s`):

- `scripts/perf/pgo_build.py` automates Stage 1 (`-C profile-generate`), Stage 2 two-tier training
  (`startup.profdata` + `full.profdata` with automatic cold-function census), and Stage 3
  (`-C profile-use` with optional `--hybrid-cold-crates` `opt-level="z"` on cold theme crates and
  `--cargo` wrapper support), cleaning temporary `.profraw` and Stage 1 target directories as soon
  as Stage 2 completes.
- Measured on `ferroui-gui-bench` (`quartz` raster): `pgo_thin_lto` shrinks `__text` from
  `15.18 MB -> 13.56 MB` (`-10.7 %`), and `hybrid_pgo_order` reaches `13.15 MB` (`-13.4 %`),
  matching `fat_lto_dist` (`13.15 MB`) in `3.0×–7.8×` less build time (`docs/binary-size.md`,
  section 4.37).
- `.github/workflows/perf.yml` exposes an opt-in `pgo` `workflow_dispatch` job on `macos-15`.

### 9.111 Startup code layout: hash-mapped linker symbol ordering and BOLT (#2237)

Passing raw `llvm-profdata` function names directly to Apple `ld64 -Wl,-order_file` or LLD
`-Wl,--symbol-ordering-file` across PGO stages fails in Rust because `rustc` hashes `RUSTFLAGS`
(`-C profile-generate` vs `-C profile-use`) into the trailing `17h<16hex>E` symbol disambiguator:
raw matching resolved only **66 / 78,548 (0.08 %)** symbols on `ferroui-gui-bench`, yet even those
66 matched symbols collapsed from a **14.10 MB / 51-page** span into **1 single 16 KB page**.

Two complementary mechanisms eliminate this hash drift:

1. **In-pass exact emission (`tools/ferroui-llvm-pass`, #2236):** `ferroui-emit-order` writes
   post-pass `F.getName()` directly from `opt` during `scripts/ferroui-llvm-trim.py --order-file auto`.
2. **Post-build hash-mapped ordering (`scripts/perf/gen_order_file.py`, #2237):** strips Rust
   `17h<16hex>E` / v0 `Cs<id>_` / `.llvm.<hex>` suffixes to map two-tier `startup.profdata`
   (Tier 1) and `full.profdata` (Tier 2) onto the exact `nm -n` text symbols of the unstripped PGO
   binary, then passes `-Wl,-order_file,<path>` (macOS `ld64`),
   `-Wl,--symbol-ordering-file=<path>` (Linux/Android `lld`), or `/ORDER:@<path>` (Windows
   MSVC/LLD via `--format coff` / `--print-link-flag`) and measures hot `__text` span &
   page count with `--measure-span`:

```sh
python3 scripts/perf/gen_order_file.py \
  --binary target/release/ferroui-gui-bench \
  --startup-profdata pgo/startup.profdata \
  --full-profdata pgo/full.profdata \
  --out pgo/startup.order
python3 scripts/perf/gen_order_file.py \
  --measure-span target/release/ferroui-gui-bench pgo/startup.order --page-size 16384
```

On Linux x86-64/arm64 and Android arm64, ELF binaries linked with `-C link-arg=-Wl,--emit-relocs`
can additionally run post-link `llvm-bolt` (`--bolt-cmd` in `scripts/perf/gen_order_file.py`) for
`ext-tsp` basic-block reordering, `hfsort+` function layout, and cold-block splitting.

### 9.112 Theme switching: zero-layout color repaint, sparse handler lists, and O(1) cached DynamicResource dispatch (#2396)

Profiling Light ↔ Dark theme switches on `ControlCatalog` (`WinUITheme`, 1,058–4,274 visuals per
page), `frames/theme_switch`, and `styling_subsystem::ThemeSwitch` uncovered seven compounding
bottlenecks (the same class of issue documented in Avalonia #23004):

1. **O(K²) `HandlerList::remove` FIFO memmove churn** on shared theme `SolidColorBrush::invalidated`
   and global event lists: replaced `HandlerList`'s internal storage with an 8-byte
   `HandlerState::Compact` / `HandlerState::Sparse` (> 32 entries) representation with O(log K)
   tombstoned removal and automatic compaction at `live == 0` or `live * 2 <= entries.len()`
   (0 bytes struct growth).
2. **Full layout pass + HarfBuzz text re-shaping on color-only brush changes**:
   - Added `draw_with_foreground` across `TextLayout` / `TextLine` / `DrawableTextRun` /
     `ShapedTextRun` and a `text_layout_foreground_dirty: Cell<bool>` flag (0 bytes growth in
     `TextBlock` tail padding): plain `TextBlock::Foreground` swaps skip `invalidate_measure()`,
     keep the shaped `TextLayout`, and paint with the updated foreground brush (lazily rebuilding
     only if `text_layout()` is inspected externally).
   - `TextPresenter::Foreground` / `SelectionForegroundBrush` calls `invalidate_text_layout_for_color`
     (skips `invalidate_measure()`, preserves `text_run_cache`).
   - `Shape::Stroke` only invalidates measure when brush presence changes
     (`old_stroke.is_some() != new_stroke.is_some()`).
3. **Uncached O(N·R·(D+M)) `DynamicResource` resolution & theme-invariant re-evaluation**:
   - Added per-key non-materializing `may_vary_by_theme` and `contains_resource_key` across
     `IResourceNode`, `ResourceProviderImpl`, `ResourceDictionary`, `Styles`, `StyleBase`,
     `StyledElement`, `ApplicationHost`, `ResourceInclude`, `StyleInclude`, and all four theme
     crates (`WinUI`, `Fluent`, `MacOS`, `Material`) — avoiding eager materialization of
     `IndexedDeferred` entries in inactive variants.
   - Added `ApplicationHost` pre-cast `(key, theme, target_type)` string resource caching and
     thread-local ARGB `ImmutableSolidColorBrush` interning in `ColorToBrushConverter` (cap 512).
   - `DynamicResourceExpression` caches `fast_host` for O(1) theme-switch lookup (0 ancestor hops),
     keeps theme-invariant keys unsubscribed from `actual_theme_variant_changed` (re-subscribing on
     newer `ResourcesChanged`), and preserves the cache on stale startup `ResourcesChanged`
     notifications (`!e.is_newer_than(looked_up_at)`).
   - `SetterBindingEntry::on_changed` early-returns when neither value nor error changed;
     `ValueStore::on_entry_changed` updates the winning entry in place in O(1) when already active
     at the exact priority (`styling == 0`).
4. **Unbounded `ImmediateValueFrame` leak on `TopLevel`**: `TopLevel::application_theme_value` now
   retains the `Subscription` returned by `set_value_with_priority(..., Template)` and sets the new
   value before disposing the old one.
5. **Redundant OS dark-mode `ResourcesChanged` broadcasts**: `SystemAccentColors` (Fluent, WinUI,
   MacOS, Material) and `WinUITheme::SystemColors` skip `notify_hosted_resources_changed` when the
   observed accent/high-contrast colors did not change.
6. **Wildcard `property_changed` fan-out breaking `hears_inherited` pruning**: replaced
   `FerroObject::property_changed` with an 8-byte `PropertyChangedListeners` (0 bytes growth on
   `FerroObject`) supporting `property_changed_for(property_id, ...)` and wired
   `TemplateBindingExpression`, `DataContextNode`, `ParentDataContextNode`, `TemplatedParentNode`,
   and `FerroPropertyAccessorNode` to per-property subscriptions.

**Measured impact (M3 Pro, `--release`, zero growth in `sizes_of_an_element`):**

| Benchmark | Baseline (`origin/main`) | Optimized | Improvement |
|---|---:|---:|---:|
| `ThemeSwitch.switch_and_layout[Controls=200]` | 2.308 ms (`35.24M` instr) | **0.494 ms** (`6.28M` instr) | **4.68× faster (-82.2% instr)** |
| `ThemeSwitch.switch_and_layout[Controls=800]` | 11.747 ms (`146.18M` instr) | **2.213 ms** (`24.93M` instr) | **5.31× faster (-82.9% instr, linear)** |
| `ThemeSwitch.shared_brush_switch[Visuals=1000]` | 559.0 us (`9.99M` instr) | **412.0 us** (`7.61M` instr) | **1.36× faster (-23.8% instr)** |
| `ControlThemeApply.switch_theme_variant[Button, 200]` | 682.1 us (`9.81M` instr) | **349.2 us** (`4.85M` instr) | **1.95× faster (-50.6% instr)** |
| `ResourceLookup.switch_theme_variant[Controls=1000]` | 633.2 us (`9.83M` instr) | **447.1 us** (`6.91M` instr) | **1.42× faster (-29.6% instr)** |
| `frames/theme_switch` (Raster) | `66.48M` instr/f, 114.0 MB | **`37.18M` instr/f**, 98.6 MB | **-44.1% instr/f, -15.4 MB** |
| `frames/theme_switch` (Metal) | 3.041 ms UI, 4.456 ms wall (`46.91M` instr/f), 105.1 MB | **0.914 ms UI, 1.713 ms wall (`18.63M` instr/f)**, 86.8 MB | **3.33× UI, 2.60× wall (584 fps), -60.3% instr/f, -18.3 MB** |
| `ControlCatalog` `Calendar` (4,274 visuals, warm sync/lay/tot) | 9.23 / 1.97 / 14.73 ms | **2.30 / 0.05 / 5.36 ms** (`tb_drop_para=0`, `hosts_probed=0`) | **4.0× sync, 39× lay, 2.75× tot** |
| `ControlCatalog` `Settings` (1,821 visuals, warm sync/lay/tot) | 4.36 / 0.53 / 6.99 ms | **0.98 / 0.02 / 2.97 ms** (`tb_drop_para=0`, `hosts_probed=0`) | **4.45× sync, 26× lay, 2.35× tot** |

`frames/theme_switch` is permanently registered in `tests/FerroUI.FrameBenchmarks` (gated by
`scripts/perf/gate.py`), alongside `styling_subsystem::ThemeSwitch` in `tests/FerroUI.Benchmarks`
and `theme_switch_benchmark` + `theme_switch_updates_rendered_pixels_on_catalog_pages` in
`samples/ControlCatalog`.

### 9.113 Per-band picture recording for Graphite pipelined frames (#1364)

Section 9.104 (#817) tested recording the whole frame into one `SkPicture` with Skia's R-tree
bounding-box hierarchy and left it out because building the R-tree on the render thread cost more
than Skia's per-draw clip rejection saved. Yet when a pipelined Graphite layer splits a frame into
`B` bands and replays one whole-frame `SkPicture` on every band worker, each worker still walks all
draws of the frame and discards `(B - 1) / B` of them: measured with `FERROUI_FRAME_TIMES=1` on an
Apple M1 Air (Metal, `perf-compare-ferroui` with `counters`), `patchwork:17`, `patchwork:20`, and
`gauntlet:16` walked **49.5–49.9%** out-of-band draws at 2 bands, **66.0%** at 3 bands, and
**74.4%** at 4 bands (`176,458.6` walked vs `45,107.9` inside on `patchwork:20`, 4 bands).

Instead of recording one whole-frame picture and indexing it in Skia, the compositor now records
one `SkPicture` per active dirty band without an R-tree (`IDrawingContextLayerImpl::record_in_bands`
-> `ISkiaSurface::record_in_bands` -> `PipelinedLayerSurface::record_in_bands` with
`PendingPictures::PerBand`), letting `ServerCompositionTarget::render_root_to_layer` reuse the
composition tree's existing `LtrbRect` culling against each band strip (inflated vertically by 1 px
for antialiased seam safety) while clipping and clearing each band to its exact pixel strip.
Frame-N per-band recording still overlaps frame-(N-1) worker replay (`flush_pending()` runs inside
`play_band_pictures()` after recording), and direct-frame fallback guards `Frame::DirectBegun` so
`PipelinePolicy` is never advanced twice. Because `PipelinedLayerSurface` is shared across Graphite
Metal and Vulkan and `render_root_to_layer` lives in `ferroui-base`, every platform using pipelined
Graphite layers inherits the change automatically.

**Measured out-of-band draw reduction (Apple M1, Metal, `FERROUI_FRAME_TIMES=1`):**

| Scene | Bands | Before: walked / inside (out-of-band %) | After: walked / inside (out-of-band %) |
| --- | ---: | ---: | ---: |
| `patchwork:17` | 2 | 46,419.9 / 23,260.0 (49.9%) | **23,812.0 / 23,723.9 (0.37%)** |
| `patchwork:17` | 3 | 69,629.8 / 23,644.3 (66.0%) | **24,106.7 / 23,972.1 (0.56%)** |
| `patchwork:17` | 4 | 92,793.6 / 23,801.2 (74.4%) | **24,189.8 / 24,003.9 (0.77%)** |
| `patchwork:20` | 2 | 88,254.5 / 44,422.2 (49.7%) | **44,644.3 / 44,426.1 (0.49%)** |
| `patchwork:20` | 4 | 176,458.6 / 45,107.9 (74.4%) | **45,237.0 / 44,728.8 (1.12%)** |
| `wall:20` (`PERF_PIPELINING=on`) | 2 | 22.0 / 22.0 (0.0%) | **58.0 / 58.0 (0.00%)** |
| `wall:20` (`PERF_PIPELINING=on`) | 4 | 44.0 / 34.0 (22.7%) | **58.3 / 58.3 (0.14%)** |
| `gauntlet:16` | 2 | 23,264.3 / 11,744.1 (49.5%) | **11,752.2 / 11,738.7 (0.12%)** |
| `gauntlet:16` | 4 | 46,518.7 / 11,917.9 (74.4%) | **11,850.4 / 11,815.1 (0.30%)** |

**Measured steady-state FPS and process CPU/frame (clean release without counters, quiet Apple M1,
3 alternating A/B rounds of 240 measured frames after 30 warmup frames, median):**

| Scene | Bands | Before: FPS / p95 / CPU | After: FPS / p95 / CPU | Delta |
| --- | ---: | ---: | ---: | ---: |
| `patchwork:17` | 2 | 31.51 fps / 37.7 ms / 49.2 ms/f | **32.52 fps / 37.0 ms / 47.1 ms/f** | **+1.01 fps (+3.2%), -4.3% CPU** |
| `patchwork:17` | 3 | 32.42 fps / 36.7 ms / 56.0 ms/f | **34.36 fps / 34.9 ms / 50.8 ms/f** | **+1.94 fps (+6.0%), -9.3% CPU** |
| `patchwork:17` | 4 | 32.34 fps / 40.7 ms / 63.5 ms/f | **34.01 fps / 39.6 ms / 54.7 ms/f** | **+1.67 fps (+5.2%), -13.8% CPU** |
| `patchwork:20` | 2 | 16.92 fps / 68.8 ms / 91.5 ms/f | **17.29 fps / 65.9 ms / 88.0 ms/f** | **+0.37 fps (+2.2%), -3.8% CPU** |
| `patchwork:20` | 4 | 20.30 fps / 56.4 ms / 103.2 ms/f | **22.19 fps / 53.6 ms / 87.3 ms/f** | **+1.89 fps (+9.3%), -15.4% CPU** |
| `gauntlet:16` | 2 | 38.20 fps / 30.1 ms / 36.2 ms/f | **38.97 fps / 29.3 ms / 34.9 ms/f** | **+0.77 fps (+2.0%), -3.7% CPU** |
| `gauntlet:16` | 4 | 38.82 fps / 29.9 ms / 43.5 ms/f | **39.76 fps / 31.8 ms / 39.3 ms/f** | **+0.94 fps (+2.4%), -9.7% CPU** |

At 4 bands on `patchwork:20`, per-band picture recording cuts process CPU per frame by **15.4%**
(`103.2 -> 87.3 ms/f` — less total CPU than the 2-band baseline's `91.5 ms/f`) while raising steady
FPS by **+9.3%** (`20.30 -> 22.19 fps`), and every 2-, 3-, and 4-band case improves cleanly. Exact
pixel parity against whole-frame banded rendering (0 differing pixels across 2 bands, 4 bands, and
partial dirty-rows updates) is locked by `per_band_recording_matches_whole_frame_pixels_and_culls_out_of_band_draws`
in `ferroui-skia-graphite` (`metal::tests::pipelined_frames`).

### 9.114 The drawing context tells Skia less: clips that cut nothing, text drawn together

The render thread walks the visuals, and the threads of the bands play what it recorded. A page of
small controls costs most where nothing can be seen: a control clips to its bounds and draws only
inside, and a caption is a draw of its own. The drawing context of the Skia backend keeps both back
until a draw needs them. What it keeps back and why the pixels are the same is in
`docs/dotnet-architecture.md`, "What the Renderer Is Not Told"; the laws are in
`formal/FerroLean/Src/Skia/FerroUISkiaCore/HeldDrawing.lean`.

Texts that are drawn together are made anew in each frame, at a cost per letter; a text by itself is
made once, and found again at a cost per text. So only short ones wait for each other: up to 48
letters in a frame that is recorded, and up to 24 in one that is drawn on its surface at once. The
second number is counted, on Metal with 0, 6, 10, 14, 20, 28 and 48 (million instructions of a
frame, all threads):

| Scene | None | 6 | 14 | 20 | 28 | 48 |
|---|---:|---:|---:|---:|---:|---:|
| `text`, 1,168 changing texts of about 5 letters | 56.0 | 52.8 | 52.8 | 52.7 | 52.8 | 52.8 |
| `list`, 51 texts of about 20 letters that stay | 2.20 | 2.21 | 2.21 | 2.21 | 2.21 | 2.30 |

### 9.115 A clip around a few drawings is a drawing item

An element that clips to its bounds and has something under it had a composition visual, and a
`Border` that clips had one always, for its corners. That is the most common reason for a
composition visual that is left: 225 of the 683 of the gauntlet, and every tile of a wall whose
tiles clip, 28,000 of them in the wall of the comparison as .NET builds it. Each is two objects
and a draw list (1.7 KB), a step of the walk of the render thread, and a clip that is pushed and
popped whether its drawings need it or not.

The items of a composition visual are in the order of the visual tree, each element before what is
under it. So what an element clips follows it in the list, with nothing else between, and one
number says all of it: how many items after its own its clip cuts.

- **Which elements.** One that clips to its bounds and needs a composition visual for nothing else,
  with 1 to 32 elements under it that are all items. More of them are better left out as one, by
  a composition visual that is outside the changed area. When a composition visual comes to be
  under it (an opacity, a caller that asks for one), it gets one as well, and so does every
  element above that clips, up to the nearest composition visual: an item cuts items only.
- **The item.** `ItemClip`: the size, and the corners a `Border` or a `ContentPresenter` clips with
  (`clip_to_bounds_radius`). An element that clips and draws nothing has an item without a
  drawing, made when the holder lists what is below it, and gone when it clips nothing.
- **The scope.** `place_scopes` goes over the list once and gives each item the nearest one whose
  clip cuts it. The UI thread asks for it in a hit test, which tests the rectangles of the clips
  around a drawing that was hit, up to the element the test began at. Corners are painted and not
  hit, as before. The law is `ItemScopes.lean`: for every tree the walk finds the nearest element
  above that clips.
- **The render thread.** A clip keeps what the clips around it leave of it, so the bounds of an item
  need no walk, and an item that a clip leaves nothing of is not drawn. A frame pushes a clip
  before the first item that is drawn in it and pops it before the first one outside; a clip
  nothing is drawn in is never pushed. Primitive batches end where a clip begins or ends.
- **What is drawn again.** A clip has a number that is another one when its size, its place, its
  corners or a clip around it changed. An item placed in a clip with another number than before
  is drawn again; what the clip does not cut is not.
- **Size.** An item is 64 bytes on the UI thread, as before, and 112 on the render thread (120
  before): its clip is in a box of its own. A clip is 56 and 96 bytes.

What is observable is what section 9.42 says for an element that draws: the composition tree has no
visual for it until it is asked for. The scenes `wall`, `moves`, `recolor` and `grow` of the frame
benchmarks and the start `tiles` have tiles that clip.

Measured with the sections around it: the table of section 9.147.

### 9.116 The paints of solid draws stay where they are

The Skia drawing context keeps one paint for solid fills and one for solid strokes and sets only the
values that differ from the draw before (section 9.31). Each draw still took the paint out of the
context, put it into a wrapper with room for three things to release, and brought it back: about 200
bytes moved twice and three optional closures looked at, for a rectangle of one colour. In a profile
of the patchwork (tier 20, Rust) that was 7.5 % of the render thread's own time (`create_paint` 3.6,
`release_fill` 2.4, the wrapper's end 1.5), a third of what the thread spends in the drawing context.

A solid draw now sets the values on the kept paint where it is (`KeptPaint`) and draws with a
reference to it. Only a draw with a shader or dashes has a paint of its own (`DrawPaint::Own`), from
the cache of paints and back to it, reset. A kept paint never has anything but the values of a solid
draw, so nothing has to be reset or remembered as unknown between two of them. Text that is drawn
together with other text needs no paint of its own: the kept one is given the colour of a glyph run
only when the run is drawn by itself (`TextPaint`), so the rectangles before and after a label find
the paint as they left it.

No call of Skia is added; the values and their order are the same. Tests: those of section 9.31 and
`kept_paints_draw_what_fresh_paints_draw_through_solid_gradient_dashed_and_option_changes`.

Measured with the sections around it: the table of section 9.147.

### 9.117 The bounds and the transform of a drawing item

After section 9.115 a page of tiles is one composition visual with an item for each drawing, so what
the render walk does for one item it does tens of thousands of times a frame. In the profile of
section 9.116 the bounds of the items and the test of them against the clip and the dirty area were
7 % of the render thread's own time. Three of the costs were for numbers that were known:

- **The bounds of an item that did not change.** The update pass tells the dirty region the bounds of
  each changed item and keeps them (`announced`); the walk made them again from the drawing, the
  offset, the clip and the clips around it. An item that is not marked changed now answers with the
  kept ones. The mark is the one the dirty region already goes by: an item whose bounds change without
  it would not be drawn again either. Builds with debug assertions compare both on every question.
- **Bounds under a transform that only scales and moves** (`LtrbRect::transform_to_aabb`): two corners
  instead of four, without the products with zero. The rest of the compositor asks the same function.
  Under every other transform without a perspective each edge is one sum, of the smaller or the larger
  of two products with x, that of two products with y, and the offset: rounding keeps the order of
  numbers, so it is the smallest or the largest of the four corners to the last bit. It takes 1.9
  instead of 4.1 ns (M3), and the four corners are only computed under a perspective.
- **The transform of an item** is a translation before that of its holder, which changes the last row
  of the matrix alone: six products instead of 27.

Each gives the number it gave before, bit for bit.

Tests: `the_edges_of_a_transformed_rectangle_are_those_of_its_corners` (scales, translations, turned
and skewed transforms and six rectangles, with infinities and numbers that are none, against the four
corners), `a_moved_transform_is_the_product_with_the_translation`, and the assertion in
`ServerDrawItem::bounds` in every test of the compositor.

**Considered and left out:**

- *The transform folded into the coordinates of a draw*, so that a rectangle at another place needs
  no `setMatrix`. The device coordinates are the same where the numbers are exact, but the GPU
  computes the edge of a rounded rectangle from the local coordinates in single precision, and larger
  ones leave fewer bits for it: some pixels of the edges would be another level.
- *Rectangles in a list of our own, drawn by the bands without a picture.* It would spare the render
  thread the recorder for them, by estimate a tenth of its time, and would be a second recorder beside
  the one of Skia, with its own rules for clips and order.

Measured with the sections around it: the table of section 9.147.

### 9.118 What a clip that waits costs

A clip that cuts nothing never reaches Skia (section 9.114), but the drawing context still pushed and
popped it as a value of about 500 bytes, moved several times: the shape with a second copy of its
rounded rectangle in double precision, the transform three times (as FerroUI has it, as the device
has it, and as a matrix of 16 numbers for the canvas), and the arcs of its corners. A frame of tiles
that clip does that 28,000 times.

A held clip is now under 200 bytes, and what only a few are asked for is made then:

- The matrix of the canvas is made when a canvas is given it. A drawing that is merged with others
  (short text) and a clip that is never applied need none.
- The transform of the context is kept beside that of the device only where the two differ (a context
  that draws at another resolution).
- A clip keeps one rectangle of the pixels it does not touch. The arcs are worked out for a draw that
  is not inside that rectangle.
- A fill of the shape of its clip is known by the numbers Skia was given for the clip, in single
  precision, not by a second copy.

**Rounded clips inside rounded clips wait, too.** On a GPU surface a rounded clip inside another, or one
with corners of different kinds, is a clip shader (`rounded_rect_coverage`), and it was made and
applied for every push, with programs of their own for the draws below it. A card with rounded corners
that holds rounded parts has one for each part. Such a clip is now a shape like the others
(`ClipShape::Coverage`) and becomes a shader when a draw needs it. It counts as cutting nothing one
pixel further in than the others. At a point that is at least a pixel and a half inside, the shader
gives full coverage: the function of the corner is convex, so its value over the length of its
gradient is never closer to zero than the distance to the arc, and the ramp of the coverage ends half
a pixel inside. A fill of the same shape is not exempt from it, because a shader multiplies the
coverage of the edge where the clip stack of Graphite joins the two shapes.

Tests: `clip_shaders_that_wait_for_a_draw_they_change_give_the_pixels_of_those_set_at_once` (300 random
scenes), `a_clip_shader_keeps_the_pixels_that_are_one_further_in`, `a_held_clip_is_small`, and those of
section 9.114.

Measured with the sections around it: the table of section 9.147.

### 9.119 The elements of a layout share the way to the root

An element that becomes invalid asks the layout manager for a layout and the renderer to draw it, and
the manager goes from each element of its queues to the root, since an element above it that is
invalid comes first. When a class of an application turns a value of 1,000 elements on, that is 1,000
times the same way, with the same answer: all of it is visible and valid. And when an element gets
another size, everything above it is invalid too and stands in the queue behind it: each of those
goes to the root, so an element 50 levels deep looked at 50 + 49 + 48 ... elements.

- **Asking.** A presentation source that is its own layout root lends its layout manager and its
  renderer (`IPresentationSource::layout_and_renderer`), so an element looks its source up once and
  counts no reference to either. That the element is in the tree of the manager is known then, and
  not asked. Any other source is asked as before.
- **The queue.** An element is looked up once when it is queued, not twice.
- **The way to the root.** The manager keeps the way it went last: elements above one another, the
  root first, all of them visible, in its tree and valid. Each knows by a bit that it is on the way.
  The next element of the queue goes up to the first one that is, and not on from there. What makes
  the answer another one takes elements off: one that is to be laid out leaves the way with all below
  it, and nothing is left of it when an element is shown, hidden or taken from the tree. With the pass
  the way ends.
- **How far down it goes.** The way of another element comes to it at one with more than one child, so
  nothing below the lowest of these is on it: a number in twelve boxes of its own does not put these
  on the way and take them off again for the next number. Only when an element that nothing else is
  queued with gets another size, and the one above it is invalid with that, the whole way stays: those
  above it come next, one after the other, and each would go up all of it, so the steps would grow
  with the square of the depth.

The order in which elements are measured and arranged, and what each is given, are the same. The law
is `formal/FerroLean/Src/FerroUIBase/LayoutWays.lean`: for any tree and any queue the shared way does
what it does when each element goes to the root. `layout_ways_tests.rs` lays trees out while they
change, also from within the layout and with elements that go to another window, and compares every
call with those of a manager that does not share. It holds for any choice of the elements that stay on
the way. `elements_leave_only_the_way_that_another_one_can_take` counts the elements put on it and the
steps of a chain that gets another size.

The scene for the last rule is `deep`, where each of the 48 numbers that change in a frame sits in twelve boxes of its own: the way was put on them and taken off
again for nothing. The table in section 9.147 is from before that rule. Its other scenes, where many elements beside each other are laid out, changed in other ways as
well, so it does not say what the shared way gives there.

### 9.120 The values, the styles and the resources of an element take less memory

Measured with the memory benchmark (`cargo bench -p ferroui-capi --bench memory`), a button of the
Fluent theme with its three elements kept 22,140 bytes in 153 blocks. What its values, styles and
resources had of that was mostly room for something that did not come, and copies of what is the
same for every button. The rules now:

- **What a template gives an element is one block** (`property_store/template_part.rs`): a head of 48
  bytes and 16 bytes for each value. Which properties the values are of, and what each follows, is
  the same for the elements of a step of a template, so it is a list that they share
  (`TemplateShape`). An element goes on in the list of the one of its class before it for as long as
  it gets the same properties, and the list says how much room to make: one allocation, and none that
  grows. A template that gives an element something else has a list of its own from there on.
- **One entry at the templated parent.** What follows several properties of an object, the values of
  a template or the rows of `follow_unset`, has one entry among those that hear it (`Hearer`), not
  one with a handler for each property. It still counts as a subscription of each: the order in which
  handlers are called, and how often, is what it was. A binding expression of a template is told
  without a closure of its own.
- **Entries of setters are made when they are asked for** (`StyleExtra`). There was a place for each
  setter of the theme that could need an entry, 24 bytes each, and an element needs a few of them.
  Now there is a list of those that were made. What runs beside the values, that is listeners,
  activators and animations, is in a block of its own that few elements have.
- **The rare part of a store** is 176 bytes and was 320. Local bindings and expressions are one list
  with room for one. The list of effective values is as long as the state says there will be.
- **Inherited values.** An object that asked for an inherited property kept what it found, in a list
  and a rare part made for that. Only the holders of inherited values keep something now, for
  everybody below them, and only what is more than three holders away. Asking three holders costs
  what looking into the list did.
- **A setter that names a resource** (`ResourceEntry`) has 80 bytes and had 112.
- **A property that follows another one of its object** (the text of the default data template, which
  shows the data context) is one block (`bind_to_own`), where an observable, an observer, a handler and
  two subscriptions were eight.
- **The default template of a content control** in code gives its presenter values that follow the
  control, as a template in markup does, and no binding expressions. Each cell of a table has one.
- **Boxes.** The default value of a property for a class, and a member of an enumeration, have one
  box for the thread (`property_store/shared_boxes.rs`), which everything that follows them holds.
- **Coercion is a matter of a class.** A property that any class coerces had an effective value in
  every object: a text box coerces its text, so each text block of the application had 640 bytes for
  its own. The property knows now for which classes its values are coerced (`FerroProperty::coerces`),
  and the objects of all others keep the value in a slot, take it from a template without an
  expression, and answer a language binding as if nobody coerced it.
- **A binding to a named element** whose target has the nullable form of the source's type has the light
  expression of one block too: three of the six bindings of the scroll gesture of each scroll viewer had
  the general one, with four nodes each. The light one hears its property without a handler of its own.

With a language binding the setters that name a resource are values of the states that elements
share (`styling/engine/found.rs`), so an element has no entries and no effective values of theirs.
Without it, each element looks its resources up itself.

The laws are `TemplateShape.lean`, `FollowedRows.one_place_for_many` and
`InheritedRecord.asked_is_a_walk` in `formal/FerroLean/Src/FerroUIBase`. Tests on random histories:
`template_shape_tests.rs` (shared lists against a list of each element),
`property_changed_listeners_tests.rs` (one place for several subscriptions against one for each),
`differential_tests.rs` of the styling engine (values of a template as a part and as entries), the walk up the parents in
`value_store_tests_inheritance.rs`, and the binding of a property to its own object in
`ferro_object_tests_get_observable.rs`.

Measured on 22 December 2026 with 400 elements of each kind, after the drawing (bytes kept and blocks of values,
bindings, styles, resources and handlers together, for one element with the parts of its template):

| Element | Before | After | Factor | With a language binding |
|---|---:|---:|---|---:|
| Button | 8,350 in 68 | 4,877 in 53 | 1.7x less | 4,269 in 40 |
| Text box | 77,167 in 682 | 59,950 in 560 | 1.3x less | 57,173 in 516 |
| Check box | 23,115 in 179 | 13,898 in 144 | 1.7x less | 14,298 in 134 |
| Item of a list | 5,889 in 46 | 2,416 in 27 | 2.4x less | 2,512 in 23 |
| Row of a table | 44,927 in 389 | 16,816 in 183 | 2.7x less | 17,942 in 167 |

The values alone went from 6,258 bytes to 3,041 for the button, and from 22,271 to 8,593 for the row.

### 9.121 What a first window is drawn with is made while the application starts

**What a start does.** The table has the parts of a start in the order in which they begin, with the
thread each was on. The counters that time them came with this section, so the times are those that
were known before it, of an application in Rust (milliseconds since the start of the process) and of
one in .NET without a screen; a dash is a part nobody had timed alone.

| Part | Needs of the application | Thread before | Time |
| --- | --- | --- | ---: |
| The library is loaded, its table read | | UI | 5.4 + 1.2 ms (.NET) |
| The culture of .NET is sent | | UI | 2.9 to 3.6 ms (.NET) |
| The platform of the system starts | | UI | 39 to 94 ms |
| Device and queue | nothing | UI | 94 to 102 ms |
| Shader libraries, context of the renderer | the device | UI | - |
| Pipelines of the records | the context | pool | beside the rest |
| Theme, application, view | all of it | UI | - |
| List of the fonts of the system, first face | nothing | UI, in the first layout | 13 ms |
| First layout, first record | the view, the fonts | UI | - |
| The window is in front | the view | UI | 178 ms |
| First texture of the screen | the window | drawing | 222 ms |
| First frame handed to the screen | the pipelines, the glyphs | drawing | 235 ms |

**What changed**, for the binding of another language (feature `language-binding`): the device, the
context and the fonts are begun with the first call into the library that says which platform and
which renderer the application has, on two threads that end with their work.

- `ferroui-start` makes the device and its queue, hands them over, and goes on with the shader
  libraries, the context and the keys of the pipelines, which the pool then makes
  (`ferroui_native::ahead::begin`, `ferroui_skia::start_ahead::metal_context`). The platform takes the
  device when it asks whether there is one, and no longer makes the context on the UI thread
  (section 9.83): the drawing thread takes it with the first frame.
- `ferroui-fonts` reads the list of the fonts and finds the face an application has that names none.
  All font managers of the process have that one list; each thread that shaped text had read its own.

It is not the drawing thread that does this: it does not exist yet, and it is the one that needs all
of them at once. Everything stays on the GPU, the first frame too; nothing is drawn sooner in another
way.

**Who waits.** `MadeAhead` (`utilities/made_ahead.rs`) is a place for one value: promised before its
thread is started, given once. Who asks while it is being made waits for the rest of it; who asks
where nobody promised it, or where the thread ended without it, makes it as before. So a machine
without Metal, an application that asks for another way to draw, a second device and a second window
take the way they always took.

**Who pays.** Nothing is begun by the platform without a screen, nor by a program that loads the
library for something else. An application with a desktop but without a window has the device and the
context, as before, when they were made on its UI thread. No thread is joined: a process that ends
does not wait for them.

**The switch.** `FERROUI_FIRST_FRAME=prewarm` leaves all of it to the platform, as it was, and `wait`
to the first frame; so one library shows both. An application in Rust has none of this: it builds its
first view in the time in which .NET compiles its own.

**The counters.** `FERROUI_START_TIMES=1` (or the name of a file) prints each part with when it began
and ended, how long it was going on, how often, and whether another thread did it
(`diagnostics/start_times.rs`), once the system says that the first frame is on the screen. The places
are no code without `language-binding` or `perf-counters`, and one load of a flag after the second frame.

**A window at rest** wakes no thread: `Activity` counts the turns of the UI thread, its timers, the
ticks of the render loop and the frames for as long as the program runs, and .NET reads the four
numbers where they are (`ferro_avalonia_activity`). The test for windows (`DesktopTest rest`) opens
one with a text, a button and a box, waits ten seconds and fails where one of them changed. The timer
of .NET that ends its pause of the collector after five seconds is ended with the second frame, when
the pause is over.

Other systems read the fonts ahead as well; their devices are made by their platforms as before.

**Tests.** `made_ahead.rs` (nobody waits for what was not promised, nor for a thread that ended; of
eight who ask one has it), `start_times.rs` (what goes on inside itself counts once),
`metal.rs::the_first_graphics_take_the_device_that_was_made_ahead`,
`start_ahead.rs::nothing_is_begun_without_a_screen`, `DesktopTest ends` (a program that sets the
application up and ends while the threads are at work).

Measured with the sections around it: the table of section 9.147.

### 9.122 An object is written to where it stays

`construct` of a class gives its data by value: that of the base class is made on the stack and copied into that of the
next one, and the whole is copied to the block of the object. The data of a border is 816 bytes, so making it wrote about
three times as much as it has.

The attribute `constructor` on the function writes `construct_in` beside it, which writes the same values, in the same order,
to where the object stays, the base class first (`src/FerroUI.Ident.Macros/in_place.rs`). `instantiate!(Self::construct())` calls it. The macro and
the function `instantiate` have one name, so a class of an application, which has neither, is made as before. A class whose
base class has no `construct_in` does not compile, and `scripts/check_constructors.py` finds a class that forgets the attribute
or the macro: all 1,015 classes of elements have both.

It is on with the feature `language-binding`, whose applications make their elements one by one. Without it the attribute
leaves the function as it is.

| Making one, without a parent (`cargo bench -p ferroui-capi --bench making`) | Copied | Where it stays | Factor |
|---|---:|---:|---|
| Border | 57.8 ns, 779 instructions | 25.2 ns, 328 | 2.3x faster |
| Text block | 46.2 ns, 601 | 24.6 ns, 330 | 1.9x faster |
| Panel with a list of children | 66.0 ns, 1,073 | 39.3 ns, 665 | 1.7x faster |
| Button | 82.1 ns, 1,536 | 57.2 ns, 1,122 | 1.4x faster |

### 9.123 A change is told to the classes that react to it

A change of a property that somebody hears went through the handler of every class of the object: nine for a button, each of
which compares the property with those it knows and calls the next one. A class states what it reacts to beside its handler
(`inherited_reactions`), which was used where a change concerns none of them. It is used for the others now as well:

- The classes of an object that react to a property are found once for each class and property (`language_binding::find_layers`),
  as the addresses of their handlers. A change carries them, and `parent_on_property_changed` calls the next one in place of that
  of the base class. A handler that does something before and after the call of its base class does so at the same places. Another
  object that a handler gives the change to is told by all its classes, and so is every object of a class that states nothing.
- Then the handlers of the property are called, and those who listen to the object, as before.
- A transition concerns its own property. An object with one transition, as every button of the Fluent theme, had all its changes
  raised. The object is asked with the property now, and only that change is raised. The same goes for a style: of the changes
  between two states those are told that the element hears itself, and the others are given together (`Quiet::effects_but`).
- A value that is inherited is settled on the object it is set on, and told to those below as before.

The order of what is heard is the same: `LayersTold.lean` has the two laws, and
`a_change_is_told_to_the_classes_that_react_as_to_all_of_them` compares what classes, handlers and listeners see of the same
changes with and without it. It is on with the feature `language-binding`.

### 9.124 What a transition knows of its object is made when it starts

An element that comes into a tree got a state for each of its transitions: the base value of the property in a box, and the cells
for the instance that runs. With the lists that hold them these were six blocks for a button of the Fluent theme, made each time
it was attached and freed when it was detached. Most transitions of a page never start.

An element keeps its transitions in place now, beside the subscription to their collection. The state is made with the first
change of the property: the property had its base value until then, so that is the old value the change tells
(`Animatable::keep_base_value`). It is kept from the start where the property shows another value than its base value: under an
animation, with a value set over the one of a style, or with a coercion.
`a_transition_starts_from_the_value_it_would_have_kept` compares both ways after random histories of values, styles, animations
and transitions that come and go.

### 9.125 A property that follows others of its own object is one entry

The constructor of `TextBox` bound the visibility of the horizontal scroll bar to two properties of the text box, with an
observable for each, one that combines them, their observers, handlers and subscriptions, and the entry of the binding. That was
more than half of the blocks of memory of a new text box, which has 41 before it has a template.

`FerroObject::follow_own` makes an entry that reads its value from the object, and hears the changes of the properties it is told
to follow through the one place that `follow_unset` has for its rows (section 9.120). It starts, stops and publishes at the
moments the entry of a binding does; `an_object_follows_itself_as_a_binding_has_it` compares both on random histories.

### 9.126 An element that leaves a tree looks for its resources once

An element that leaves a tree or comes into one is asked for its resources twice: when the theme variant it inherits changes, and
when it is told that resources did. The second answer is the first. A state of a set with resources now knows for which place,
theme variant and version all of its resources were looked for last (`StyleState::looked`), and an element that has the state and
is there stays with it (`found::find_anew`). Only a look for all of them says so: where a class turned a rule on, the resources
that were known before may be those of another place until the element is told
(`FoundResources.who_has_the_answer_stays`; builds with debug assertions look anyway and compare).

Whether an element is at a place is asked without making the place, which took two references to the record of what is above it
(`shared_lookups::Place::is_of`).

### 9.127 Per-band spatial recording and `BAND_PRECULLED` fast path for ProGPU (#2465)

Section 9.113 (#1364) eliminated `(B - 1) / B` out-of-band draw replays on Skia Graphite pipelined
layers by recording one picture per active dirty band via `IDrawingContextLayerImpl::record_in_bands`.
Before this change, `FerroUI.ProGPU` (C++ `ProGPU.Native`) and `FerroUI.ProGPU.Rust` (pure-Rust
`ProGPU.Rust`) still recorded one whole-frame scene stream per frame and replayed all `N` commands on
every band worker, relying on each worker's per-command bounds filter to drop commands outside its
horizontal strip.

Upstream `ProGPU` (#572) added explicit per-band pre-culled recording and submission across all three
implementations (C++ `ProGPU.Native`, Rust `ProGPU.Rust`, and .NET `ProGPU.Scene` /
`ProGPU.Backend.Native`):

- **`BAND_PRECULLED` fail-closed flag**: `PROGPU_NATIVE_SCENE_FRAME_BAND_PRECULLED` (`16`) in C++
  and `NativeEngineFrame::band_preculled` in Rust tell the scene compiler/executor that the caller has
  already spatially pre-culled the band's scene stream, bypassing redundant per-command vertical culling
  while keeping the exact hardware `damage_rect` scissor active. Both implementations reject
  `BAND_PRECULLED` without `DAMAGE_RECT` (fail-closed) and expose multi-band helpers
  (`compute_band_splits`, `active_bands_for_dirty_rows`, `render_scene_bands_borrowed`, and
  `band_scene_recorder` / `NativeBandSceneRecorder` / `SceneBandPartitioner`).
- **FerroUI integration (`FerroUI.ProGPU` & `FerroUI.ProGPU.Rust`)**: Both `ProGpuPipelinedLayer`
  implementations override `IDrawingContextLayerImpl::record_in_bands`, skip bands disjoint from
  `dirty_rows`, record each active band into its own `SceneBuilder` with `with_band_clear()` (so
  `PRESERVE_TARGET` remains set), dispatch `WorkerJobData::PerBand` payloads with `BAND_PRECULLED`
  enabled, and guard `BandPolicy` against double-advancing when falling back to direct mode
  (`policy_checked_this_frame`).
- **Formal verification**: `FerroLean` (`ProGpuBatchingAndBrowserRenderPerf.lean`) proves dirty-row
  band-skip soundness, single-advance `BandPolicy` gating, and fail-closed `BAND_PRECULLED` scissor
  enforcement (`formal/tools/verify.py --all` passes 100%).

**Pixel parity (`perf-compare-ferroui`, `PERF_BANDS=4`, `BAND_PRECULLED` active, Apple M3 Pro Metal):**
All 6 PNG captures (`progpu` and `progpu-rust` across `patchwork:17`, `patchwork:20`, and
`gauntlet:16`) are byte-for-byte identical (`0` differing pixels out of `4,198,400`) to whole-frame
4-band rendering. Unit tests `per_band_recording_matches_whole_frame_pixels` and
`per_band_recording_dirty_rows_skips_untouched_bands` pass on both `ferroui-progpu` and
`ferroui-progpu-rust` on Apple Metal, and all 12 `ferroui-progpu-rust` `pipelined_layer::tests` pass
on Linux Vulkan (Lavapipe).

**Measured steady-state impact — Apple M3 Pro (Metal, 3 alternating A/B rounds, quiet machine, median):**

| Renderer | Scene | Bands | Baseline: FPS / p95 / CPU% / RSS | Per-band + `BAND_PRECULLED` | Delta |
| --- | --- | ---: | ---: | ---: | ---: |
| `progpu` (C++) | `patchwork:17` | 2 | 53.85 / 26.53 ms / 115.4% / 772 MB | **58.11 / 23.73 ms / 115.2% / 760 MB** | **+7.9% FPS, -10.6% p95** |
| `progpu` (C++) | `patchwork:17` | 4 | 55.41 / 24.82 ms / 134.1% / 795 MB | **57.79 / 25.17 ms / 123.8% / 791 MB** | **+4.3% FPS, -7.7% CPU** |
| `progpu` (C++) | `patchwork:20` | 2 | 34.59 / 34.63 ms / 122.9% / 1215 MB | **37.87 / 31.25 ms / 122.2% / 1207 MB** | **+9.5% FPS, -9.7% p95** |
| `progpu` (C++) | `patchwork:20` | 4 | 38.51 / 30.18 ms / 143.9% / 1309 MB | **41.99 / 27.48 ms / 140.8% / 1275 MB** | **+9.0% FPS, -8.9% p95, -34 MB** |
| `progpu` (C++) | `gauntlet:16` | 2 | 53.86 / 28.46 ms / 98.8% / 410 MB | **54.55 / 27.48 ms / 98.9% / 421 MB** | **+1.3% FPS, -3.4% p95** |
| `progpu` (C++) | `gauntlet:16` | 4 | 55.40 / 27.90 ms / 115.2% / 449 MB | **57.63 / 24.00 ms / 112.0% / 438 MB** | **+4.0% FPS, -14.0% p95** |
| `progpu` (C++) | `wall:20` | 2 | 60.01 / 17.88 ms / 57.3% / 2048 MB | **60.01 / 18.44 ms / 57.4% / 2048 MB** | +0.0% FPS (60 Hz cap) |
| `progpu-rust` | `patchwork:17` | 2 | 41.23 / 30.24 ms / 112.2% / 1840 MB | **58.54 / 20.20 ms / 88.1% / 1119 MB** | **+42.0% FPS, -33.2% p95, -21.4% CPU, -721 MB** |
| `progpu-rust` | `patchwork:17` | 4 | 57.13 / 25.51 ms / 127.6% / 1119 MB | **57.81 / 24.56 ms / 94.4% / 1116 MB** | **+1.2% FPS, -3.8% p95, -26.0% CPU** |
| `progpu-rust` | `patchwork:20` | 2 | 30.13 / 35.85 ms / 108.2% / 2021 MB | **38.38 / 30.88 ms / 99.8% / 2016 MB** | **+27.4% FPS, -13.9% p95, -7.7% CPU** |
| `progpu-rust` | `patchwork:20` | 4 | 35.00 / 32.26 ms / 137.5% / 2019 MB | **42.60 / 29.01 ms / 112.1% / 2023 MB** | **+21.7% FPS, -10.1% p95, -18.5% CPU** |
| `progpu-rust` | `gauntlet:16` | 2 | 37.71 / 33.51 ms / 132.1% / 594 MB | 36.97 / 33.47 ms / 133.4% / 642 MB | -2.0% FPS, -0.1% p95 |
| `progpu-rust` | `gauntlet:16` | 4 | 37.37 / 33.94 ms / 143.9% / 612 MB | **37.68 / 33.04 ms / 145.9% / 681 MB** | **+0.8% FPS, -2.6% p95** |
| `progpu-rust` | `wall:20` | 2 | 59.99 / 17.21 ms / 51.9% / 2045 MB | **60.00 / 17.24 ms / 51.5% / 2048 MB** | +0.0% FPS (60 Hz cap) |

**Measured steady-state impact — Apple M1 Air (Metal, 3 alternating A/B rounds, quiet machine, median):**

| Renderer | Scene | Bands | Baseline: FPS / p95 / CPU% / RSS | Per-band + `BAND_PRECULLED` | Delta |
| --- | --- | ---: | ---: | ---: | ---: |
| `progpu` (C++) | `patchwork:17` | 2 | 37.66 / 34.29 ms / 95.5% / 739 MB | 37.15 / 36.44 ms / 89.8% / 761 MB | -1.4% FPS, -6.0% CPU |
| `progpu` (C++) | `patchwork:17` | 4 | 33.78 / 58.49 ms / 101.6% / 782 MB | **36.02 / 51.26 ms / 94.3% / 796 MB** | **+6.6% FPS, -12.4% p95, -7.3% CPU** |
| `progpu` (C++) | `patchwork:20` | 2 | 28.63 / 40.34 ms / 114.8% / 1219 MB | **30.51 / 43.51 ms / 114.6% / 1289 MB** | **+6.6% FPS** |
| `progpu` (C++) | `patchwork:20` | 4 | 28.54 / 50.27 ms / 128.0% / 1273 MB | **32.71 / 43.98 ms / 126.4% / 1271 MB** | **+14.6% FPS, -12.5% p95** |
| `progpu` (C++) | `gauntlet:16` | 2 | 38.54 / 33.82 ms / 71.7% / 391 MB | 31.74 / 33.86 ms / 72.8% / 381 MB | -17.6% FPS (p95 +0.1%, vsync bucket) |
| `progpu` (C++) | `gauntlet:16` | 4 | 26.59 / 33.89 ms / 61.5% / 438 MB | **26.62 / 33.98 ms / 62.9% / 429 MB** | +0.1% FPS, +0.3% p95 |
| `progpu` (C++) | `wall:20` | 2 | 59.90 / 17.40 ms / 68.6% / 2040 MB | **59.89 / 17.32 ms / 68.4% / 2040 MB** | 0.0% FPS (60 Hz cap) |
| `progpu-rust` | `patchwork:17` | 2 | 17.79 / 39.31 ms / 66.6% / 2552 MB | **48.98 / 27.49 ms / 59.3% / 2276 MB** | **+175.3% FPS, -30.1% p95, -11.0% CPU, -276 MB** |
| `progpu-rust` | `patchwork:17` | 4 | 16.25 / 41.27 ms / 72.6% / 2437 MB | **56.69 / 24.80 ms / 64.7% / 2568 MB** | **+248.9% FPS, -39.9% p95, -10.9% CPU** |
| `progpu-rust` | `patchwork:20` | 2 | 25.08 / 42.46 ms / 64.9% / 3335 MB | **30.35 / 33.86 ms / 53.5% / 3008 MB** | **+21.0% FPS, -20.3% p95, -17.5% CPU, -327 MB** |
| `progpu-rust` | `patchwork:20` | 4 | 9.03 / 49.97 ms / 70.5% / 3632 MB | **35.57 / 31.47 ms / 56.1% / 3221 MB** | **+293.9% FPS, -37.0% p95, -20.5% CPU, -411 MB** |
| `progpu-rust` | `gauntlet:16` | 2 | 21.33 / 51.28 ms / 80.4% / 542 MB | **21.33 / 51.38 ms / 80.1% / 552 MB** | 0.0% FPS, +0.2% p95 |
| `progpu-rust` | `gauntlet:16` | 4 | 21.33 / 51.17 ms / 80.6% / 545 MB | 21.32 / 64.92 ms / 80.5% / 554 MB | 0.0% FPS |
| `progpu-rust` | `wall:20` | 2 | 60.01 / 17.44 ms / 70.4% / 1967 MB | **60.03 / 17.63 ms / 70.0% / 1967 MB** | 0.0% FPS (60 Hz cap) |

On dense multi-band workloads (`patchwork:17` and `patchwork:20`), per-band spatial recording with
`BAND_PRECULLED` raises C++ `progpu` throughput by **+4.3% to +14.6%** (up to **-12.5% p95**) and
dramatically relieves `progpu-rust` CPU/memory pressure (**+21.7% to +42.0% FPS** and up to **-26.0%
CPU** on M3 Pro; eliminating `CAMetalLayer::nextDrawable` drawable starvation on M1 Air for
**+21.0% to +293.9% FPS** and **-276 to -411 MB RSS**), while keeping `wall:20` pinned at 60.0 FPS.

### 9.128 Children that change places change places in the list

Section 9.115 made an element that clips up to 32 things an item of the list of the composition visual above it, so a panel of 1,000 cards
is 2,000 and more items of one list. Two children that change places made that whole list anew: every child was asked for its items
again, the order of all of them was compared, and the render thread placed every item behind the first that differed. A move is known
to the panel as what it is, a range of children that goes somewhere else, and the visuals in between:

- **UI thread.** `Visual::reorder_composition_items` collects the items of the children from the first to the last that changed place, in their new
  order, and `DrawItemList::reorder` writes them over the range they had. The list checks that they are the ones of that range, all of them and
  nothing else, and that no composition visual lies within it. If a check fails nothing was written, and the list is made anew as before: a child
  with a composition visual in the range, a Z index, another change of the same holder that is not listed yet.
- **What is sent.** The list notes the range it changed since the last batch instead of a copy of itself (`Replaced`): two moves of a frame are
  the range around both. The copy was as long as the list and was made at the first change of each frame.
- **Render thread.** A range that is replaced by as many items ends there: the items after it keep their index, their range and their clips.
  Only what a clip within the range cuts is placed again.
- **Pass.** `IRenderer::children_reordered` asks for a pass and marks no visual: no child is asked for its composition children.

`composition_work_of_children_that_change_places` counts the lists that are made (none for moves, one with any other change), and
`what_is_shown_is_what_is_below_after_any_moves` compares both threads with a walk of the tree after 3,600 passes of random changes.

### 9.129 A list is of a part of the window

The list of a composition visual (section 9.42) had what is below the visual down to the next composition visuals, however much that is. With
the elements that clip in it (section 9.115), the window of a dense application is one list of tens of thousands of entries, and four
things of a frame are as long as that list: listing it when a child comes or goes anywhere in the window, the render thread's look at every
range, the map of the places of the items (section 9.47), and the search for what a dirty area meets.

- **A visual with more than 48 children, or with more than 48 visuals below it in all, has a composition visual of its own.** The first is
  known when the visual is recorded, before anything below it is placed; the second when it is listed, and what was found below it is one entry of
  the list from there on. A window is a tree of short lists, and a change makes one of them. The cost is one composition visual for that many
  visuals. The visuals are counted, not the entries: those that draw nothing are looked at, too, when a list is made.
- **The limits.** They were 128 children and 256 entries first. A row of 20 tiles is 140 visuals with 100 entries, so the rows of a scrolled list
  were all in the list of their panel. With each row that came or went the UI thread looked at the visuals of every row, and the render
  thread got the items of all rows anew, because the list differs at both ends then. In the patchwork at tier 17, whose UI thread took 3.45 ms for
  a frame before section 9.115, that made 4.69 ms. Counting visuals gives 2.32 ms with a limit of 256, 2.29 with 128, 2.27 with 64, 2.23 with 48
  and 2.30 with 32 (two rounds each); the scenes of the frame benchmarks are the same within their noise with all five, as is the memory. The
  limit is 48, that of a move (section 9.41), since it bounds the work of a change the most without lists of a few entries.
- **What is far outside of a clip stays unrecorded below such a visual.** Whether a drawing is near the viewport was asked of the composition
  visual that shows it, which had to be the one that clips. The way goes on to the one that clips now, through composition visuals that are
  there for their size or their moves alone. A scrolled panel gets its composition visual at its first move, and until now everything
  below it was recorded then; it is recorded as it comes near.
- **The map of the places has at most 512 entries.** The visuals of a pass come in the order of the tree, so what the next one needs is among the
  last entries. Without an end the map had one for each visual with children, was that large from the first frame on, and emptying it
  wrote to all its room in each frame that changed anything.
- **The render thread asks blocks of 64 ranges before ranges.** For the one list that is still long, a panel with thousands of children.

`composition_work_of_a_change_is_the_list_of_its_part_of_the_window`, `what_is_far_outside_the_clip_is_not_drawn_below_a_long_list` and
`a_list_of_more_items_than_a_block_draws_what_changed` check the three; the numbers are in section 9.147.

### 9.130 An item is placed in the clip around it

An item of the list (section 9.42) said where it is in the composition visual that shows it. When a tile of a wall moves, everything the tile clips
moves with it, so five items said another place for one move, and the UI thread went through the visuals below the tile to find them: a line of
the cache for each, 0.19 ms of a frame of `moves`. Before section 9.115 the tile had a composition visual, and its place was one number.

It is one number again, without the composition visual. The place of an item is told from the nearest visual around it whose own item cuts it, and
from the composition visual where there is none:

- **UI thread.** A visual whose item cuts others is the end of the way down when it moves, or when one above it does: what is below is
  placed in it and has not moved there. `composition_item_offset` adds the bounds up to that visual, `composition_offset` up to the
  composition visual as before, and the map of the places (section 9.47) has both for each visual on the way.
- **When a clip begins or ends to cut.** The items below are placed again, once: with the first child an element that clips gets, with the last it
  loses, when it clips no more, and when it gets a composition visual. All of these make the list anew already.
- **Render thread.** `place` goes over the range of a clip that moved, as before, to say what the clips leave of each item. It also keeps where each
  clip is in the composition visual, and an item adds its own place to that of the clip around it.
- **What is drawn again.** A rectangle that is there already is not told twice.

`the_places_of_what_clips_cut_are_told_after_any_changes` compares the places of both threads with the sums of the bounds in the tree after 2,400
steps of random changes: moves, clips that come and go, children that come and go, and elements that get a composition visual.

### 9.131 Another size is drawn where it is seen

A composition visual that got another size was drawn again with everything in it, whatever it showed: `Size` counts as a change of the fields,
of the transform and of the bounds of a visual, and each of them says that it is drawn again. Panels that draw nothing had no composition
visual (section 9.41), so it was seen only where a scroll viewer or a page got another size. Since section 9.129 a panel with many children has one. The
scene `width` narrows such a panel of 300 cards in every frame, and the cards move in 12 of 240 frames; all 240 were drawn.

The size of a visual is seen in four things. Its clip and its transform are computed again, as before, and compared with what they were. A mask, an
effect, a backdrop or a clip object may be of its size: with one of these it is drawn again, as before. And its content may draw by the size: a content
says so (`IServerVisualContent::draws_by_size`, yes unless it says no). The list of drawings and the plain container do not: what an element
draws in another size it records again. What is left is a visual that is the same on the screen, and nothing is drawn.

What asks for the size of another visual is told as before: a child with a relative size or offset, an adorner, which is clipped to the visual it is for,
and a visual surface without a size of its own, which is as large as its source. The surface looked only whether its source had something to draw; it
compares the size as well now.

**The gate did not see it.** Its times are those of a frame that was drawn, because a scene that leaves out frames would look fast otherwise. A scene
that draws frames it need not looked faster, too: 0.46 ms of the UI thread for each of 12 frames before, 0.06 ms for each of 240 after. The gate
has a line for the frames that were drawn of a hundred now, and the scene `width` fails where more than one frame of ten is drawn.

`another_size_is_drawn_where_it_is_seen` has a panel with a background, a clip, a mask and a rotation, and without, and
`a_visual_surface_follows_the_size_of_its_source` a surface of a source that draws nothing by its size.

### 9.132 An animation that stands still asks for no frames, and many end in as many steps

**Hidden on the UI thread.** The animation of a style is paused while its element is not visible. It stayed on the clock, and the clock
asked for a frame every 16 ms as long as anybody was on it: a progress bar in a collapsed panel kept the UI thread awake. A paused animation keeps its
place among the observers and tells the clock that it rests (`IClock::subscriber_rests`), and the clock asks for frames only on behalf of those that do not.
It gets each pulse that comes for another reason, so the order of the ticks is the one it was. When it is shown again its time goes on from where it stood:
the ten seconds it was hidden count as the one frame there would have been before it was shown, with and without other animations that keep the clock going.
`an_animation_that_is_not_visible_asks_for_no_frames_and_goes_on_where_it_was` has both cases and compares them.

Not treated: an element of opacity 0 or outside of the view of a scroller is visible as far as this goes, and its animations run on. A clock an
application made and subscribed to the global one rests with it when it is paused itself, not when all that is on it is.

**Paused on the render thread.** The same holds for an animation of the compositor under a controller that is paused, has a rate of 0, or went back to its start: it
stays on the clock of the compositor and needs no tick (`AnimationControllerClock::stands_still`). What moves it, a batch or an animation of the progress,
brings a tick itself. `animations/clock_tests.rs` has the paused one, the one moved by its progress, and those that go away while they rest.

**As many steps as animations.** A tick of the compositor put each animated object into a queue, and looked through the queue for it first: 5,000 animated
visuals compared 12.5 million pointers a frame. The object knows whether it is queued. The two clocks copied the list of their observers for each
tick, one reference counted up and down for each; they go through a snapshot of a `HandlerList` now, which is copied only where the list changes meanwhile.
Those that end leave it by their number: before, each of N transitions that end in one tick looked through the N rows.

**What a run needs.** Each run of a key frame animation had a clock of its own on the clock of its element, with a list of observers for one observer. It keeps
its time itself (`ClockTime`). And it listened to all properties of its element to hear the one it animates, which made each inherited value that
changed above the element a change that is told on it (section 9.101); it listens to that one.

**Considered, not built: transitions the render thread runs alone.** A transition of the opacity could be sent to the compositor as one key frame animation, and the UI thread
could sleep until its end. Opacity is the case for it: a change of it records no drawing and starts no layout. A transform of operations would need an
interpolation of operations on the render thread; a brush would need recorded drawings that name a brush of the compositor; sizes and corner radii need
layout or a new drawing in each frame. A read of the property would have to give the value of the moment, which makes a second source of truth for a value: the
value store would calculate it from the ends, the easing and the time of the last pulse, and .NET, which reads values from shared memory, would have to be sent to
it. Whoever hears the property (a handler, a binding, a style) needs the change of each frame, so such a transition would have to run as it does now, and go
back to that when somebody starts to listen. Two numbers decide whether this is worth its price: the part of a frame of the UI thread that transitions take,
and the share of the transitions of opacity in real pages that nobody hears. An application has this for its own elements today, with the transitions of the
composition facades (`visual/composition_facades.rs`).

### 9.133 A still frame costs what changed in it

The big still wall (58,696 tiles, a clock text that changes in every frame) took 0.019 ms of the UI thread for a frame where main took 0.014 ms, and the gate said
nothing: it ignores differences under 0.05 ms, and the instructions it compares were those of the process, in which the 3.7 million of the render thread
cover the 90,000 of the UI thread. Two places did work that followed the size of the tree.

**A table the size of the first frame.** The set of the objects that wait for a commit keeps the places of the biggest commit it had, as long as they are
below the 4 MB from which buffers are given back after a burst (section 9.98), and `HashSet::clear` writes a byte for each place, for the few objects of a
still frame. In a profile this was 55 of the 58 samples the UI thread had more than on main. A set with few items for its places loses them one by
one now (`utilities::clear_items`). The set of the brushes, pens and geometries of a recording is emptied the same way.

**A list the size of the panel.** With the pointer in the window each frame has a hit test. A tile that clips was a composition visual, found through the
index of the children; as an item (section 9.115) it is in one list with all that is under it, about 235,000 items. The list had bounds for every 32 items, and a
hit test looked at each of these bounds, which was 53 of the 72 samples of the hit tests. The blocks have levels now (`item_blocks.rs`): 32 items, 32 blocks of them, and so on, and a pass over the
list leaves out the biggest block it misses. An item whose clip is missed is left out with everything the clip cuts, and where the clips around an item
are is asked once for neighbours, not for each item through its holder.

**What each thread does is counted.** The lines of the frame harnesses have the instructions of the UI thread and of the render thread
(`thread_selfcounts` on macOS), and the two losses of this section are visible in them. The gate itself (`scripts/perf/gate.py`) does not judge these
two numbers yet.

The turns of the UI thread that have no job are neither timed nor counted since then. Over all scenes this is up to 0.16 million instructions a frame in the
large scenes and up to 0.024 million in the still ones, on both sides alike; no scene changed its place against main by it.

### 9.134 A list is told which of its children changed

The list of a composition visual is made by a walk over everything below it, and the walk ran in full when one child came or left (`DrawItemList::set`
compared the result with what was there and told only the difference). For a canvas with 6,000 boxes, of which 94 leave and come back at the end in each frame, that is 6,000
visuals looked at for 188 that changed. A panel whose rows come and go while it scrolls did the same for all of its rows.

The list is a sequence of what the children of the visual show, one child after another. So it is enough to know which children changed:

- **Notes.** A child that comes, and one that shows something else (it draws now, or no more; something below it does; its clip began or
  ended), is noted at the list of the composition visual that shows it, with about where it is among the children. An item whose visual leaves is noted with its place in
  the list. `Visual::note_shown_again` goes up to the composition visual and notes the child of it that it came from.
- **The pass** lists the noted children again and puts what they show between what their neighbours show (`Visual::list_noted_children`,
  `DrawItemList::set_ranges`). The items of all others are not looked at, keep their place among each other, and keep their clips.
- **Where the noted children are** is mostly known: a child is behind the one noted before it, or about where it was noted. One that is not found there costs
  looks at the others, and all of them together have as many looks as there are children. What is left then is found in one walk (`Visual::places_of_noted`), so
  finding them never costs more than two walks over the children.
- **The whole list** is made where the notes do not say enough: a composition visual comes, leaves, or is needed; the children have the order of a Z index; more than half
  of the children are noted. A child that is listed by itself is looked at with its neighbours, about two visuals for one, so from there on the notes would save nothing. Both ways
  give the same list. A child that comes and then draws is noted for both, so of those a quarter of the children is the most.
- **A long panel that showed nothing** has no list, as it had nothing to put in one. It gets an empty one with the first note. Without it the first child of 3,000 that
  shows something had all of them looked at.
- **One notice instead of two.** The renderer was told of a change of the visual children by the visual that changed, and once more by the collection of the logical children.
  The order and the number of what is shown are those of the visual children. They say so themselves (`IRenderer::children_reordered`), and the second notice is gone.

In a debug build every list that was made from notes is compared with the whole one.
`composition_work_of_children_that_come_and_leave_is_theirs` and `children_that_change_in_a_long_panel_are_found_together` count the visuals that are looked at,
and `what_is_shown_is_what_is_below_after_children_come_and_leave` compares both threads with a walk of the tree after random changes.

### 9.135 The place below a parent is found once

Where a visual without a composition visual is shown (section 9.47) is the place below its parent and its own bounds. A visual that is recorded asks
for it up to three times: whether it is far outside, where its item is, and what moves with it. Each question went into the map of the places by the parent. The
entries of the map got larger with the second place of section 9.130, and so did the price of a question.

The answer for the parent that was asked for last is kept beside the map. The three questions of a visual and those of the visuals beside it, which mostly come
one after another, compare a handle and add the bounds. The map is for the way up from a new parent. The two versions that say whether anything moved are one
thread-local value, as each question compares both. `the_places_of_the_visuals_below_one_parent_are_found_with_one_search` counts the searches.

### 9.136 Who is painted before whom, after a batch

The items and the child visuals of a composition visual are painted in one order (section 9.42). When two of them change places, neither is another one, and
what both of them cover is another picture. The render thread saw it for items that moved among each other. For the others:

- **An item and a child visual.** It was seen where the items around the child visual were told anew, and then every item that stayed behind the first child
  visual was drawn again. Where the number of items before the child visual was the one thing that changed, nothing was drawn, and the old order stayed on the
  screen.
- **Two child visuals.** Nothing was drawn. The list of the child visuals is made anew with the same parent for each of them, and the same parent is no change.

A batch has the list of the child visuals and the list of the items as two objects, in any order, and neither says what the other one was. Each leaves its change
with the compositor, and when the batch is read to its end both are compared (`child_order.rs`):

- The child visuals that stay are found by who they are, not by their numbers, which change when one before them comes or leaves (`ChildOrder`). The fewest that
  leave the others in the order they had are taken for moved, as with the items, and each of them is drawn again with all that is under it.
- For each child visual that stays in its order, the items that stay and are on its other side are noted (`ServerDrawItems::note_passed`). The next frame draws
  again what the bounds of such an item and of the child visual have in common, and nothing else. Outside the replaced range these are the items between the two
  places of the child visual, and inside it those of which another number of child visuals is before them. The search ends at as many pairs as there are items and
  child visuals together, and then all child visuals are drawn again.
- A child visual that paints what is behind it reads that beyond its own bounds; where a target has one, the whole item counts.

A batch that changes neither list costs nothing, and one that changes the items of a visual whose child visuals are all painted after them is not looked at.

`every_pixel_that_changed_is_drawn_again` compares pictures after random changes of both lists, in one batch or several before a frame.
`what_an_item_and_a_child_visual_that_change_places_cover_is_drawn_again` asks for exactly the common area,
`a_child_visual_that_passes_an_item_is_known_when_others_come_and_go` for the same when the numbers change, and
`two_child_visuals_that_change_places_are_drawn_again` and `a_child_visual_that_passes_an_item_while_another_one_leaves_is_drawn_again` for the frame.

### 9.137 A clip with other corners is drawn again

A visual that clips to its bounds compares the rectangle of its clip with the one it had, and is drawn again with all that is under it when it is another one.
The corners are not in that rectangle: they belong to the content of a border, which took the new radius and told nobody. A border that draws something
itself was drawn again for its own drawing, over all its bounds. One that only clips showed the old corners until something under it changed. The content
says it now (`ServerCompositionVisual::clip_shape_changed`), and only for another radius, as the radius is sent again with every later change of the visual.
The material and the corners of an acrylic visual were taken without a word in the same way.

`a_clip_with_other_corners_is_shown` compares the pixels with those of a new window, for a clip that is an item (section 9.115) and for one that is a
composition visual; `an_acrylic_visual_with_other_corners_is_drawn_again` asks for the area.

The histories of random changes in the same file are of two kinds. Without a rounded corner every pixel is that of a new window. With rounded corners the
renderer may round the pixels of a curved edge in another way when another clip is around it (the calls of the library alone do that, see
`held_drawing_tests.rs`): eight pixels may be 32 steps apart, and only in the squares of the rounded corners and a pixel around them.

### 9.138 What is left out is recorded when it can be seen

What is far outside a clip is not recorded (section 9.129) and is looked at again when something moves on the way from it to that clip. Four things were
missed: it stayed blank, or an old picture stayed on the screen.

- **Nothing is left out below a visual that is shown elsewhere than the layout put it**: one with a transform, an effect or state of the composition API, or
  whose composition visual was given out. This was the rule for what is recorded for the first time; what had been left out before stayed so until the next
  layout. The renderer looks at it again when it synchronizes such a visual, and the same frame shows it. A composition visual that was given out
  may be moved by an animation or a simulation of the render thread, of which the UI thread hears nothing. So everything below is recorded at the
  moment it is given out (`IRenderer::composition_visual_given_out`, called once and only when something was left out), and nothing is left out there
  afterwards. What the clip of the visual itself cuts stays left out: it moves with that clip. Only a caller that makes the clip larger than the
  layout by more than 256, on the render thread, sees something missing.
- **What has a composition visual is not left out**, wherever it is. A clip that ends has what it left out looked at again.
- **A child is left out with its parent only while it is in the parent**, or cut by it. One that is elsewhere is looked at where it is: a panel at -5000 with a
  child at 5010 showed nothing. A child may stick out by 4, as many a focus rectangle does.
- **What moves far outside follows its visual there.** It kept its old place in the list and was seen there.
- **The marks reach the clip.** A visual that knows of something left out below it was taken to have told the ones above it, up to the clip. That was the clip
  of that time, which may have been a nearer one than now. The visuals from the one that shows the item up to the clip are marked once in a pass.

What a pass brings in is recorded in a second pass for the same frame; a frame that brings nothing in has one pass as before. The tests are in
`compositor_tests/left_out_tests.rs`.

### 9.139 The segments of a path are read where they are

The bounds of a stroked line are computed from its segments, for every line that changed in a frame. `skia_safe::path::Iter` gives each segment with a new list
of its points, so a line of 32 points made 32 blocks and gave them back (the scene `lines` has 600 such lines). A path of lines alone has one point for each move
and each line, in their order, and the bounds read the points and the verbs of the path itself. What walks through curves as well (the closed version of an
outline, the path data for printing) takes the segments of `Path::iter`, which are places in the path, too (`for_each_segment`).

`path_segments_tests.rs` compares the segments with those of the library and the bounds with those of the outline it makes, for paths of random contours, and
counts blocks: a line of 400 segments makes no more than one of four. Its counter is the allocator of all tests of the crate.

### 9.140 A line of plain text is one piece

Most texts of a screen are one line of plain text: a label, a price, a counter. Their layout was a dozen blocks of memory: the text in UTF-16, the
glyphs, the storage they are in, the shaped buffer, the run, the list of the runs, the line, the order of its runs, the glyph run and the layout itself.
A text that changes every frame made them and let them go every frame, and nothing asked for more than the size of the text and its drawing.

The layout of such a text holds the text and its glyphs itself (`PlainTextLine`): two blocks, the layout and the glyphs. The width is the sum of
the glyphs, the height and the baseline are the box of an empty line of the paragraph (`LineBox`, the function that measures the lines of the formatter),
and the drawing is the platform glyph run at its place. The recording takes that directly (`draw_glyph_run_at` of a drawing context), where it took a push,
a glyph run and a pop: the same operations are recorded, with the same resources. A sink that needs the glyph run itself says so by default.

**The line is made when something asks for it**: a caret, a selection, a hit test, the ink of a text, its geometry. It is the line the formatter makes, of the same
glyphs, and it takes the platform glyph run over that was drawn, so nothing is drawn twice. From there on the layout answers with it.

What is a line in one piece: printable ASCII in one run with one glyph for each character, from left to right, on the baseline, without decorations, a
background, tab stops or features, and it fits. A ligature, a mark, a character of another font, a trimmed or a wrapped text take the general way, which is as it was.

`a_line_in_one_piece_answers_as_the_line_of_the_formatter` lays out 3,000 random texts both ways and compares every answer, before and after the line is made;
`a_plain_text_is_recorded_as_the_glyph_run_of_its_line` compares the recordings, and `a_plain_text_shaped_into_a_list_has_the_glyphs_of_its_buffer` the shaper.

This section and the four after it were counted together, with the other changes of the table in section 9.147. The scene for them is `text`, where the texts of a window
change in every frame: from main to now the UI thread went from 26.1 to 16.6 million instructions a frame, the show of the window from 48.9 to 35.9 million, and the
memory from 108 to 95.0 MB. The wrapped text of `paragraph` takes the general way and gained least, from 12.5 to 12.0 million.

### 9.141 The glyph run of a short text is one block

The glyph run Skia draws was made of a run, a list of its glyph indices, a list of their positions, and a lock around a cache of text blobs; on macOS a lock
that is taken for the first time takes a block of memory as well. A text that changes every frame is drawn once (section 9.22) and needs neither a blob nor a
lock, and its release took the lock again to empty a cache nothing was in.

A run holds up to 16 glyphs in itself now, and the cache is made with the first blob. A label or a number is one block; a longer text has its two lists, as before. Its memory falls
by the cache, which most runs never use, and rises by the room for 16 glyphs that it has instead of two lists.

`a_glyph_run_drawn_once_is_one_block_and_the_blob_of_the_second_draw_draws_the_same` compares the pixels of the first draw, which is of the glyphs, with those of the blob.
`a_glyph_run_draws_the_same_from_two_threads_with_other_options_and_many_glyphs` draws one run from two threads, with two text options in turn, with fewer and with more
glyphs than it has room for.

The numbers are with those of section 9.140.

### 9.142 A service every text asks for is looked up once

A text asked the locator for the font manager, the formatter, the shaper and the render interface each time it was laid out and drawn. Each lookup goes from the current resolver
over a table, a closure and two handles to the service; the one for the render interface alone was 0.8 % of the UI thread in `gauntlet`.

`FrequentService` keeps what a lookup found until something is registered, or another resolver is the current one, which a counter of the thread says. It keeps it only
if it is a constant: a factory, and a resolver that does not know (`get_constant_untyped`), are asked each time, as before. It does not hold the service. A constant is in the
table itself now, not in a closure that returns it, which every other lookup has too.

`a_frequent_service_follows_registrations_scopes_and_resolvers` compares it with a lookup after each of these changes.

The numbers are with those of section 9.140.

### 9.143 A changed text is laid out in the place of the last one

A text block whose text changes let its layout go and made another one at its next measure: a block for the layout and one for the glyphs, given back and asked for again. The
layout it lets go of stays with it now, marked as retired, and the next one is written over it with the same list of glyphs. The block has no layout in between, for everyone
who asks.

A layout is written over only when nothing else holds it: `Rc::get_mut` decides, so whoever took the layout or one of its lines keeps what it took. The platform glyph run is
always a new one: the recording and the render thread hold the old one. A layout that blocks share, a layout of several lines or of inlines is let go as before, a block that leaves the
tree keeps nothing, and the list of a long text is given back when a short one follows.

The random comparison of section 9.140 writes each layout over the one before it.

The numbers are with those of section 9.140.

### 9.144 A text block asks its layout whether it holds

A text block that is measured with another width asked the store for its wrapping and its trimming, and so did the answer how long a measure holds. Both are inherited, so each
question goes up to the element that has the value; together they were half of the 3 % of the UI thread in `gauntlet` that these two functions take.

A layout knows what it was made with, and a change of either property lets it go. `TextLayout::has_whole_lines` answers without the store, and answers for what a derived class
laid out too. A text block reads its text where it is when it lays it out; it was copied first. A derived class and a text with inlines get the copy, as before, because their code
can change the text in the meantime.

`a_layout_is_kept_by_what_it_was_made_with` has a derived text block that wraps while its `TextWrapping` says that it does not: it kept the layout of the first width before.

The numbers are with those of section 9.140.

### 9.145 A list is told as the runs it is made of

What the UI thread told of a list that changed was the range around everything that changed, with every item in it written whole, about 200 instructions
each. For the boxes that go from the start of a canvas to its end this is the whole list. The render thread then had to find out which of its items the records
are of, by their drawings, and which of them had moved.

The UI thread knows both. `ItemRuns` (`item_runs.rs`) is what the list is made of: runs of neighbours of the list the server has, by where they are there,
and new items. A box that goes to the end is two runs, 28 bytes for 6,000 items.

- **Where an item comes from** is asked when a list changes: the item has its place in the list as it is before the change, and that place is taken only when
  the list has this very item there. Which place of the server's list that is, the runs of before say, with a search among the runs, of which there is
  mostly one. No item keeps a second number for it.
- **Several changes before a commit** are put into the same runs. An item that left a list and comes back with a later change of it, or that another holder had,
  comes as a new one.
- **There is no change-over.** A run is eight bytes, and a new item at least 22 with a reference to its drawing, so a list in which every item is a run of
  its own, shuffled, costs less than the same list written whole.
- **What else changed** of an item that stays is an update with the parts that changed, as for any other item. A new item is an update with all parts:
  there is one way to write an item and one to read it.
- **The room for the changed items** stays with the list from one frame to the next, as a scene that moves changes about as many again, and is given back
  after a frame that needed less than a quarter of it.

On the render thread the items of a run are the ones that are there. Which runs moved in the order follows from where they start: those with the fewest
items that leave the rest in order (`find_moved`, which the child visuals of section 9.136 use too), and only these are drawn again. The search for the
items by their drawings is gone.
`the_runs_are_the_list_by_where_its_items_come_from` compares the runs with a list after random changes, and
`what_is_shown_is_what_is_below_after_commits_that_are_read_together` both threads after commits that were read later, or whose list was gone by then.

### 9.146 What a frame of the window reads, makes and waits for on Graphite

**The rows a frame changes are divided.** The bands of a pipelined layer (section 9.33) meet where the cost of a whole frame is halved. A frame that changes
only some rows leaves out the bands it does not touch, and what it draws may lie in one band then. In `moves` 4,000 tiles lie in the pixel rows 48 to 248 of
1,640 and the bands meet at row 820, so one thread drew all of them: it worked 97 % of the time and the render thread waited for it 62 % of the time.
Frames that leave bands out moved nothing, because a band that was left out is not a cheap band.

The rows such frames change have a balance of their own now (`LayerBands`), by the rules the layer has: it begins with the bands of the layer the rows lie in,
takes a band more when the slowest has worked for most of the time between two frames for three looks, moves the bands inside the rows, and gives a band
back that did not help or is no longer needed.

- **Frames that are not late** are played as before, by the same thread. Rows lower than two bands, a caret that blinks, never have a balance.
- **The bands of whole frames** learn nothing from it: the scroll after an animation in a part of the window begins with the bands that fit a scroll.
- **Rows that move** from frame to frame keep the number of bands they needed, in equal strips.

This lowers the time of a frame, not its instructions: the shapes across the row where two bands meet are drawn by both, one line of 200 tiles in `moves`.
`the_rows_a_late_frame_changes_are_drawn_by_more_than_one_band` counts what each band draws: 4,000 tiles in one band before, 2,000 and 2,200 in two after.
`the_rows_of_late_frames_are_drawn_in_bands_of_their_own_and_show_the_same` compares the bytes on Metal.

**The window is filled with the layer.** The layer was drawn onto the window as an image that replaces its pixels. Graphite begins a render pass without the
pixels of its target only for a paint that floods it; an image is a rectangle to it, whatever it covers. A tile-based GPU therefore read the whole window
into its tiles in every frame, 16.8 MB at 2,560 by 1,640 pixels, before each of these pixels was replaced. The layer is the shader of a paint that fills
the canvas now (`PipelinedLayerSurface::blit_replacing`): the same step with the same shading. `a_target_the_layer_replaces_is_not_read` counts the passes on
Metal and what each loads (`metal/tests/device_work.rs`), and `a_replaced_window_shows_the_layer_to_the_byte` compares the window with a clear and a blit.

**An image that replaces another takes its texture and upload buffer.** When an uploaded image was freed, the next four flushes freed every resource that was
not in use at that moment. A video, an animated bitmap or a list whose pictures scroll frees an image in every frame, so every frame made the texture, the
upload buffer and all else again that the frame before had. While images are uploaded, what a freed image leaves stays for 250 ms now; when none was
uploaded for four flushes everything is freed at once, as before. The budget of the caches holds all the time:
`pictures_of_changing_size_stay_under_the_budget_of_the_caches` holds them against it with 200 pictures of changing size, and
`an_image_that_replaces_another_takes_the_texture_and_the_buffer_it_had` counts what is made on Metal.

### 9.147 The numbers of the sections above

All scenes, main at `23c0c29a3d` against `7ba18f0732`, the state with the sections 9.119 to 9.145. Both are counted by the same test programs, built with the
profile `dist`, on one machine: 240 frames of each scene. The threads and the start are in million instructions, a thread for one frame (the render thread of
`cards` for one picture), the start for all of it up to the first frame; the memory is in MB. The factor is main divided by now: above 1 is less than main.

| Scene | UI, main | now | factor | render, main | now | factor | start, main | now | factor | MB, main | now | factor |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `cards` | 8.94 | 7.11 | 1.26x | 305 | 298 | 1.02x | 449 | 360 | 1.25x | 183 | 146 | 1.26x |
| `deep` | 1.05 | 0.927 | 1.14x | 6.72 | 6.43 | 1.05x | 491 | 416 | 1.18x | 190 | 161 | 1.18x |
| `grow` | 0.102 | 0.085 | 1.19x | 9.97 | 8.86 | 1.13x | 1,898 | 1,481 | 1.28x | 465 | 342 | 1.36x |
| `items` | 11.1 | 8.72 | 1.27x | 136 | 116 | 1.18x | 107 | 80.7 | 1.33x | 172 | 89.9 | 1.91x |
| `lines` | 15.1 | 14.4 | 1.05x | 176 | 168 | 1.05x | 25.3 | 22.6 | 1.12x | 81.6 | 77.7 | 1.05x |
| `list` | 0.118 | 0.095 | 1.24x | 21.9 | 21.9 | 1.00x | 33.3 | 21.9 | 1.52x | 79.5 | 76.1 | 1.04x |
| `moves` | 3.54 | 2.55 | 1.39x | 350 | 346 | 1.01x | 536 | 415 | 1.29x | 184 | 147 | 1.25x |
| `paragraph` | 12.5 | 12.0 | 1.05x | 45.5 | 45.4 | 1.00x | 72.3 | 68.7 | 1.05x | 84.4 | 82.5 | 1.02x |
| `pile` | 0.051 | 0.040 | 1.28x | 5.50 | 5.11 | 1.08x | 850 | 661 | 1.29x | 246 | 191 | 1.29x |
| `recolor` | 0.990 | 0.835 | 1.18x | 19.1 | 17.5 | 1.09x | 1,892 | 1,476 | 1.28x | 469 | 345 | 1.36x |
| `reorder` | 12.8 | 1.87 | 6.82x | 13.8 | 6.02 | 2.30x | 778 | 606 | 1.28x | 235 | 183 | 1.28x |
| `rows` | 59.1 | 26.6 | 2.22x | 1,359 | 1,319 | 1.03x | 1,913 | 1,519 | 1.26x | 475 | 343 | 1.38x |
| `text` | 26.1 | 16.6 | 1.57x | 89.6 | 88.4 | 1.01x | 82.8 | 62.0 | 1.33x | 108 | 95.0 | 1.14x |
| `theme_switch` | 10.9 | 9.19 | 1.18x | 27.6 | 27.0 | 1.02x | 161 | 129 | 1.24x | 91.2 | 84.2 | 1.08x |
| `transforms` | 0.111 | 0.105 | 1.05x | 178 | 178 | 1.00x | 34.2 | 27.7 | 1.23x | 93.8 | 89.0 | 1.05x |
| `wall` | 0.098 | 0.081 | 1.21x | 8.05 | 6.63 | 1.22x | 2,631 | 2,053 | 1.28x | 616 | 434 | 1.42x |
| `wall+clock` | 0.094 | 0.073 | 1.29x | 4.79 | 3.32 | 1.44x | 2,632 | 2,054 | 1.28x | 616 | 434 | 1.42x |
| `wall+pointer` | 0.123 | 0.085 | 1.44x | 8.05 | 6.60 | 1.22x | 2,631 | 2,054 | 1.28x | 618 | 434 | 1.42x |
| `width` | 0.232 | 0.202 | 1.15x | 1.26 | 1.26 | 1.00x | 37.8 | 30.8 | 1.23x | 81.0 | 76.9 | 1.05x |
| `gauntlet/16` | 56.4 | 47.5 | 1.19x | 374 | 366 | 1.02x |  |  |  | 190 | 159 | 1.20x |
| `patchwork/17` | 33.6 | 22.5 | 1.50x | 597 | 585 | 1.02x |  |  |  | 516 | 373 | 1.38x |
| `wall/20` | 0.090 | 0.078 | 1.16x | 3.67 | 3.65 | 1.00x |  |  |  | 1,627 | 1,101 | 1.48x |
| `wall/20+pointer` | 0.234 | 0.089 | 2.62x | 3.67 | 3.65 | 1.01x |  |  |  | 1,634 | 1,101 | 1.48x |
| `startup/controls` |  |  |  |  |  |  | 2,272 | 1,765 | 1.29x |  |  |  |
| `startup/tiles` |  |  |  |  |  |  | 17,144 | 14,082 | 1.22x |  |  |  |

**What is above main or above the state before.** The sums do not show it. Setting the content of `startup/tiles` takes 265 million instructions against 214 of
main; the whole start of that scene is below main. The first frame of `startup/controls` takes 257.5 million: 337.3 on main, but 251.2 in the state these sections
began with (`c2e27a8fa7`). Building the elements of a scene, a part of its start, takes up to 1.5 % more than in that state in most scenes, and no more than main in any.

**`cards`.** Main drew 210 of its 240 frames there, the state now all 240. The line of the UI thread is for each frame that was asked for, which favours main; the one
of the render thread is for each picture.

**What is not in it.** The scenes are drawn into memory, without a window: the table says nothing of the bands or of Metal, and section 9.146 came after the count. So
did the last rule of section 9.119, how far down the shared way goes. There is no number for either here.

**The numbers are of all changes together.** They were made side by side and counted on one branch, so what a single section gave cannot be read here, except
where its text says so. Two counts of one build were apart by up to 2,500 instructions a frame on the UI thread, 0.6 % on the render thread, 1.3 % for a start and
1.7 % for the memory: a factor closer to 1 than that says nothing. How long a thread waits, instructions do not show.

### 9.148 A character of a long text is asked once less

What a paragraph with a changed word costs is little for the word: the shaper gets a piece of it (step 7 of
[text-layout-performance.md](text-layout-performance.md)), but some questions were still put to every character.

- **A change of level.** The runs of a paragraph are cut where the bidi level changes, and the walk that looks for it went over the characters one by one, also where the
  scan before it had said that all of them have level 0. A paragraph with one level throughout is not walked now: each of its text runs is one range. That is asked of the
  levels themselves, so it holds whatever they came from: an embedding, an object that counts as a letter, or a paragraph from the right all of level 1. For the
  left-to-right text the scan finds (no character from the Hebrew block on), no list of levels is made either.
- **Its script and its glyph.** The length of a run is found with two tables for ASCII, a character at a time. In a typeface with a glyph for each of the 95 printable
  characters only the script can end a run at one of them, and they have two: letters are Latin, the others common. So a stretch of them is one step, read in chunks.
- **What the edit left of it.** The break opportunities compared the two texts unit by unit, to find where the edit is, right after the shaping had compared them in blocks.
  Both use the comparison in blocks now.

`a_paragraph_of_one_level_has_the_runs_of_the_walk` compares both ways for 4,000 random paragraphs of both directions with digits, controls, embeddings and objects;
`only_a_paragraph_with_a_change_of_level_is_walked` counts the characters: none for 2,000 words around an object, all of them when the last word changes the level.
`a_stretch_of_ascii_characters_gives_the_runs_of_the_cluster_walk` compares the runs and their scripts for 3,000 random texts and counts the characters looked up one at a
time, none in a long text; the edits of break tables are compared with a new table as before (`text_break_table_tests.rs`).

### 9.149 A line is measured from its own start

Where a line ends was a search in the sums of the advances of its paragraph, which the first line had made for all of it: an edit makes new glyphs, so a changed letter made the
sums again for thousands of words of which a screen shows a part. A line reads its own glyphs now (`ShapedBuffer::fit`), from its first character up to the one that does not fit,
and its width is their sum (`ShapedBuffer::advance`). It was the difference of two sums over the text before it, so the same line had another width, in the last digits, further
down in a paragraph; now it has the same one wherever it is, which the next section builds on.

- **Text that gets narrower.** With a negative letter spacing a text can fit as a whole where a part of it does not. Whether the glyphs of a text have a negative advance is
  found once and taken over by an edit, which looks at the new glyphs only; such a text is measured with the sums as before.
- **What still makes the sums.** The place of a character in a line, trimming and justification ask for ranges of a text. They make them once for a text, and the parts of it share them.
- **A run that is cut** keeps the metrics of its typeface; they were read again for both parts.

`what_fits_in_a_width_is_what_the_sums_over_the_text_say` compares both ways for 4,000 random buffers (clusters of several characters and glyphs, both directions, parts of a text,
negative advances); `the_lines_of_a_text_read_their_own_glyphs` counts the glyphs read for three lines of 200 and of 4,000 words: the same number.

### 9.150 A frame is drawn where it changed

What changes in a frame is often many small places: every eighth tile of a wall, a digit in each row of a table, the points of a chart. The frame was
drawn in 24 rectangles at most, and two of them became one where fewer than 1,000 clean pixels were between them (`MultiDirtyRectTracker`). Tiles of 10 by 8 pixels in a
row are that near to each other whatever is between them, so whole rows became one rectangle. On a GPU the pieces were joined again, and more than 16 were
the one rectangle around them all (section 9.56). In `moves` 500 of 4,000 tiles change in a frame and 3,876 were drawn; in `items` 281 of 6,000 elements changed, and
5,792 were drawn (counted on Metal).

**Up to 24 rectangles** (`ChangedPlaces`) are kept as they come. A change becomes one with the first rectangle that has little between it and the change, and is a new one
otherwise. They come in the order of the first change in each. These are the rules of `MultiDirtyRectTracker` and its number. So a frame that had room in that one has the
same rectangles in the same order, on every target but those of the last kind in the table below. On these, only changes with no more than 64 clean pixels between them are joined at
once, and others when all are known, by what a rectangle costs; the order is the same. Where the target draws one rectangle at a time, up to 16 come with the largest first, and
those of one size in that order, as before.

**When a change needs a 25th**, the surface is divided into cells of 32 pixels. Each cell keeps the rectangle around what changed in it, in four bytes. A change is
added to the cells it touches, and one inside the largest one so far is not added again. No change is joined with another one before all of them are known.

**The rectangles of such a frame** are made in two steps:

1. The rectangles of neighbouring cells become one where no more than 64 clean pixels are between them, first along each row of cells and then with the row above. A change
   that reaches over many cells is one rectangle again.
2. Two of these become one where drawing what is between them costs less than another rectangle. Each is compared with the nearest of the ones before it, at
   most 64, and with fewer where there are thousands. Where there are more rectangles than the limit, more is allowed between two of them until the limit holds, and no more
   are joined than have to be.

If 24 or fewer are left, they come in the order in which the first 24 changes touch them, and those that no such change touches after them from the top to the bottom. That is at most 576
comparisons of two rectangles, in a frame with more than 24 changes, and nothing in any other. More than 24 come from the top to the bottom, without a sort. The tracker of
before had no order of the changes there either: without a free place it joined the two that were nearest and put the new one in the place of one of them.
The order changes nothing of the picture: each rectangle is clipped, cleared and drawn completely by itself. The histories below compare every frame with one painted anew, half
transparent visuals among them.

The order of the steps matters: with one step the part of a change in one cell is joined with the part of the next change in another cell, and the rectangle of both grows over
everything near them.

A rectangle has whole pixels and one more on each side, for the edge of a shape that covers a part of a pixel. Two rectangles may have pixels in common. Both clear and draw them
completely, so the picture is the same (on Graphite as far as that of any frame that draws a part is, section 9.33). If the rectangles fill seven eighths of the one around them, that one is drawn (section 9.54), and all of it changes as before
when a backdrop is in the area.

**What another rectangle costs** is up to the target:

| The target | Rectangles | Clean pixels rather than one more |
| --- | ---: | --- |
| Draws under a clip of a region (raster surfaces) | 24 | 1,000, as before |
| Draws one rectangle at a time and makes masks again for each (Ganesh, ProGPU, Quartz), or tells the platform the rectangles | 24, of which 16 apart from each other are drawn | 1,000, and the rule of section 9.56, as before |
| Draws under the clip of one rectangle after the other for the price of what is drawn (Graphite, `IRenderTarget::draws_rects_freely`) | up to 512 | by the last frame |

For the last kind the target counts what the last frame drew (`LastWalks`): how many drawings on how many pixels, how many layers were opened, and what the rectangles cut. A drawing
in two rectangles is drawn once more, and each part needs the clip that is its rectangle: that counts as three drawings. One that reaches over the edge of a single
rectangle needs a clip: one. A rectangle is reckoned as two drawings for its clip and its clear, what it cuts, and 20 for each layer. A clean pixel is reckoned as the drawings that were
on a pixel of the last frames (`dense_after`), and as a 16,384th of a drawing for the pixel itself, which counts where next to nothing is drawn. From both follows how many clean
pixels a rectangle is worth. These weights are estimates; no scene was fitted to them.

The last frame alone does not say what is between two changes. On a still wall a clock and a cursor change: the clock is a few drawings on many pixels, so a frame that draws only
these says that a pixel costs next to nothing. The old and the new place of the cursor became one rectangle then, with all tiles between them. That frame knew better, so the next one was right, and
the one after it wrong again: the render thread did twice the work of main, 1.9 instead of 0.9 million instructions. So the most drawings on a pixel in the last frames counts, and a 64th of it is forgotten with each
frame, as with what rectangles cut. A mistake costs little that way: a rectangle too many, and not all that is between two of them. An area smaller than a cell of 32 pixels, such as a caret, says little. The
first frame of a window counts as well, though its target has not said yet how it draws (`a_cursor_that_jumps_along_a_row_does_not_draw_the_row`).

A frame that is one rectangle does not say what rectangles cut. What the frames before it said is kept then, and a 64th of it is forgotten with each frame, so that a scene that
changes is tried again. Before it was kept, a frame drawn as one made rectangles look cheap, the next one was cut into them, and the one after that was one again: `text`, whose texts change in
every tile, was drawn with 1,062 clips on the canvas for a picture, where 7 do.

**One walk of the scene draws into all rectangles** on such a target (`Places`, `RenderContext::places`). With a walk for each, a frame of `items` went through the tree 281 times
to draw 329 elements, and each time cost as much as 20 to 30 drawings. Now all rectangles are cleared first. Then the scene is walked once, in its order, and what a visual or an
item draws is drawn once in each rectangle it touches, under a clip that is the rectangle.

- No two rectangles have a pixel in common: of each, what is in one before it is cut away. So no pixel is drawn twice, and each one gets what a whole frame draws there, in the
  same order (`a_walk_for_all_of_them_draws_each_pixel_as_a_whole_frame_does`).
- Which rectangles a drawing touches is found by an index: a list of the rectangles for each 32 rows of pixels. The children of a visual are left out by the table of
  their bounds, and the items of a list by the bounds of 64 items and of 64 such ranges, as in any walk; those of a range are asked whether any rectangle touches them.
- Most drawings lie in one rectangle as a whole. The Skia canvas holds a clip back until something is drawn that it could change (section 9.114), so that these
  need none.
- What is drawn as a whole is walked once for each rectangle it touches, under its clip, as before: a visual with an opacity, an effect, a mask, a backdrop, a cache or a kept
  surface, one below a perspective, an adorner, and one whose content does not say what it draws (`IServerVisualContent::own_drawing`).
- With lights in the scene, or a layer around the frame, there is a walk for each rectangle, as before. The bands of a frame that is recorded on several threads have one walk each.

**Measured on Metal**, in million instructions of all threads for a picture that is drawn, 240 frames of each scene, with main as it was before the new style engine:

| Scene | main | This | Factor |
| --- | ---: | ---: | ---: |
| `rows` | 970.8 | 41.2 | 23.6x |
| `patchwork`, tier 17 | 327.4 | 75.9 | 4.31x |
| `moves` | 250.0 | 64.1 | 3.90x |
| `patchwork`, tier 17, without bands | 310.5 | 90.2 | 3.44x |
| `cards` | 253.6 | 103.4 | 2.45x |
| `list` | 2.3 | 1.0 | 2.29x |
| `wall` | 5.6 | 2.6 | 2.14x |
| `text` | 58.2 | 32.9 | 1.77x |
| `items` | 65.2 | 42.0 | 1.55x |
| `transforms` | 35.6 | 23.5 | 1.51x |
| `paragraph` | 14.5 | 10.1 | 1.43x |
| still wall, tier 20, with the pointer in the window, UI and render thread | 1.15 | 0.82 | 1.40x |
| `gauntlet`, tier 16, without bands | 282.5 | 203.0 | 1.39x |
| `lines` | 34.8 | 25.7 | 1.36x |
| `theme_switch` | 18.7 | 14.6 | 1.28x |
| `gauntlet`, tier 16 | 283.4 | 224.8 | 1.26x |
| still wall, tier 20, UI and render thread | 1.00 | 0.81 | 1.23x |

The factors are of everything that differs from main, not of this section alone. `rows` and `list` scroll: there it is the copy of section 9.152. What this section is about shows in
`moves`, which took 162.3 with a walk for each rectangle and 64.1 with one walk for all: it is drawn without bands now, since little of the window is. `items` went from 51.9 to 42.1.
`moves` has been counted between 64 and 69 with bands, as they are used in some of its frames and not in others.

The pixels that are drawn for a picture, counted on Metal in the same scenes (the target has 4,198,400):

| Scene | Before | This | Factor |
| --- | ---: | ---: | ---: |
| `moves` | 464,150 | 83,523 | 5.56x |
| `items` | 1,506,168 | 745,460 | 2.02x |

In `text`, whose texts change in every tile, all of the target is drawn with either, and 7 clips are put on the canvas for a picture.

**What is not measured** is a scene with thousands of composition visuals, where a walk costs most.

An application that sets `CompositionOptions::max_dirty_rects` or `dirty_rect_merge_eagerness` has the tracker of before with its numbers.

`up_to_as_many_rectangles_as_before_are_those_of_before` compares the area with `MultiDirtyRectTracker` for 4,000 random frames, the order included.
`the_rectangles_hold_what_changed_of_any_frame` compares the area with a picture of all changed pixels for 2,000 random frames and limits.
`every_pixel_of_the_rectangles_is_in_one_of_the_places` and `each_place_a_rectangle_touches_is_found_once` compare the rectangles of the one walk, and their index, with a picture
of pixels for 2,000 random frames each. `small_changes_all_over_the_window_draw_only_what_changed` counts: 64 of 1,600 elements change, and 64 are drawn. The histories
(`drawings_in_any_history_are_shown_where_only_what_changed_is_drawn`) compare the picture after each frame with one painted anew from the tree, and
`a_window_that_is_drawn_place_by_place_has_the_soft_edges_of_a_new_one` compares the bytes of the raster surface with those of a new window.

### 9.151 A changed word makes the lines around it

A layout kept the lines of a paragraph that is as it was and made all lines of the others again: a letter typed in a long paragraph shaped a few words of it (step 7 of
[text-layout-performance.md](text-layout-performance.md)) and formatted every line down to the end of the view. A line follows from the runs of its paragraph from its own start on,
as far as it reaches, and from the width; so the lines an edit does not reach are found (`kept_lines.rs`), not made.

- **Before the change.** The text a line is made of ends in the line after it, with the word that did not fit, and the rules of line breaks look a few characters further. So a line
  stays when the line after it ends before the change: all but the line of the change and the one before it, which a shorter word can move up to. With `WrapWithOverflow` a line can
  follow from the end of a long word that is further away, and none of them is kept.
- **After the change.** From the first line on that starts at a character where an old line started, all lines are the old ones. The break opportunities have to be the same there
  as well: that is so behind the first space between two letters or digits, which no rule looks across, the same place the table of the opportunities is taken again from. A text
  without such a place in it (Chinese or Japanese, for example) is wrapped from the change to its end, or to the next run, as before.
- **The place of a line.** It counts from its own start, so an old line is a line of the new text only where a line starts there and has the indent the old one had.
- **What is compared.** The glyphs, not the characters: runs of the same level, typeface, size and style whose glyphs have the same advances. A shaping made of an edit knows which
  glyphs it took over, so this reads two numbers; other runs are compared glyph by glyph. Text with a negative advance is formatted as before: the whole of it can fit where
  a part does not.
- **What a kept line holds.** It is made again over the runs of the new text, with its metrics, its ink and the glyph run of the renderer (and what that knows about its last place).
  Nothing of it is measured, and nothing keeps the text or the glyphs before the edit: a paragraph has one shaping after a hundred edits as after the first.
- **A layout that ends before its text**, at a height or a number of lines, kept no lines, since it never saw the end of the paragraph. It keeps those it made now, with the one that
  did not fit any more, and the next layout goes on where they end.

- **The sums a width comes from.** The width of a line was the difference of two sums over its paragraph, and so its last bit depended on the text before it, and both sums on all of
  the paragraph. It is the sum of its own glyphs now. Only a text of fewer than 256 characters in several styles is still measured as one text that its styles cut
  (`ShapedBuffer::measure_as_one`): the places in it are those of the text in one style.

An unchanged paragraph is asked the same way, so the first line of a text that gets a paragraph before it loses its indent; it was kept with it.

`a_changed_word_formats_the_lines_around_it` counts: at most five lines formatted for a word anywhere in 2,000, with and without a height, and none when nothing changed.
`edits_of_a_long_paragraph_have_the_lines_of_a_new_layout` compares 600 random edits with layouts made from nothing (both directions, both kinds of wrapping, indents, selections,
paragraphs cut and joined, limits), and `a_paragraph_edited_often_holds_one_shaping` counts the glyph storages over 100 edits.

### 9.152 What a scroll moves is moved, not drawn

When the content of a list moves by whole pixels under a clip that stays, nearly every pixel of the next frame is in the kept layer of the window already, only at another
place. The frame drew all of it again: the bounds of a visual whose transform changed are dirty, where it was and where it is. In the scene `rows` this was up to
860 of the 897 million instructions of a frame.

Now the layer copies these pixels to where they are now (`IDrawingContextLayerImpl::move_pixels`), and the frame draws the rest.

**Which visuals.** The pass over the changed properties notes a visual of which only the translation is another one, when it is large enough (128 by 128 units) and nothing is made
of its drawing as a whole: no effect, no opacity mask, no cache, no backdrop (`ServerCompositionVisual::transform_changed`). At most four in a frame, the largest. The
update pass comes to it with the transform and the clip around it. There the move has to be a whole number of pixels of the target, whatever the scale is. The
content of a `ScrollViewer` snaps to the pixels of the target, so it always is.

**What is drawn** (`moves.rs`). The rectangle is the part of the clip in which the visual was or is, in whole pixels. The dirty area gets

1. the strip that came into view, and the pixels an edge of the clip goes through,
2. what changed below the visual: the update pass adds it at its new place, and where it was before as well, as the transform of the visual is the new one for both,
3. what changed beside the visual, once more where the copy puts it,
4. what is seen in the rectangle and does not move, behind the visual and over it: where it is, and where the copy puts it,
5. what an application draws by itself in the visual, at its new place.

For the fourth the drawings of the other visuals in the rectangle are looked at, once for each such frame and at most 512 of them. One color is the same after the move wherever it
reaches over itself: a background behind the list, or the track of a scroll bar beside it, costs nothing, and the thumb of the scroll bar costs its two ends. Text,
pictures, gradients, corners and shadows are drawn at both places.

**What depends on the place in the window.** An application that draws by itself, with a custom drawing operation or the handler of a custom visual, is given the transform of the window and
may draw another picture at each place. `Placed` finds these drawings in what moved, and with them what may show one: a visual or a composition brush that draws other visuals. Where an effect,
a mask or a cache is made of such a drawing, all of that is drawn again. In a process in which no application has drawn so, nothing is looked for (`has_application_drawings`). All other drawings
know the space of their visual only, and move by whole pixels with it:

| What | Moved or drawn again | Decided by |
| --- | --- | --- |
| Custom drawing operations, custom visuals, visuals and brushes that show other visuals | drawn again | `Placed::find`, `RenderDataResources::has_application_drawing` |
| Gradients | moved: their points are in the space of the shape, and no fill is dithered | `configure_gradient_brush` |
| Image and tile brushes, absolute units as well | moved: the tile begins in the rectangle that is filled | `configure_tile_brush`, whose shader has the transform of the brush alone |
| Drawing and visual brushes, and what an application draws in one | moved: the tile is a picture of its own, which has no place in the window | `configure_scene_brush_content` |
| Noise of an acrylic material | moved: the texture repeats in the space of the visual. One that reads what is behind the visual is a backdrop | `create_acrylic_noise_shader` |
| Dashes | moved: they are laid along the outline before the transform | `try_create_dash_effect` |
| Shaders and filters of effects | moved: their area begins at the first whole pixel of the visual, which moves with it | `ShaderLayer::new` |
| 3D scenes | moved: the scene is an image of the size of its bounds | `draw_scene_3d` |
| Caches that snap to pixels | moved: what they round off is a part of a pixel, which a whole pixel leaves | `ServerCompositionVisualCache` |
| Pixel snapping of a visual, at any scale | moved: it rounds the offset in the visual above it | `compute_own_transform_from_properties`; `Moves::begin` refuses a part of a pixel |
| Glyphs at parts of a pixel, and baselines on a pixel | moved: Skia keeps four positions in a pixel and rounds a baseline to one, which are the same after whole pixels | `make_text_blob`; the bytes are compared at three scales |
| Text for subpixels of the display | moved with what is behind it. Where that does not move and is not of one color, both are drawn again | `Look::around` |
| Backdrops, lights | nothing is copied | `backdrop_regions`, `can_move_pixels` |

**When nothing is copied.** The visual is drawn again as before when less than half of the rectangle stays in it, when more than three quarters would be drawn anyway, or when fewer than 32
drawings are in what stays. So it is when something is there whose pixels depend on others: an effect, a mask, a clip with corners or a turned transform above the
visual, a backdrop in the rectangle, lights, two moves that touch each other. So it is, too, when the layer has not the last frame as a whole (a new one, a frame that was not drawn yet),
and on a target that shows only the dirty rectangles (`supports_partial_presentation`), which would have to show the whole rectangle.

**The copy on the GPU** (`draw_moved_pixels`, `pipelined_layer.rs`). A texture is not read while it is drawn on, so the pixels go through a layer of the canvas
(`save_layer`): Skia takes its texture out of the cache of scratch textures and gives it back. That is two render passes without a filter and without a
blend, the same on Metal and Vulkan, and nothing goes through the memory of the CPU. In a frame that is drawn directly it is the first draw. A frame in the threads
of the bands (section 9.33) comes after the frame before was shown, so its moves do as well: the recorder of the context draws them after that flush, and the
threads insert their bands after them.

The other layers of Skia have no such threads: those of Ganesh (OpenGL, OpenGL ES, WebGL, Vulkan and Metal), of Graphite on Dawn, and surfaces in memory. They move pixels with a copy that Skia makes of the
rectangle and draws back (`move_pixels_by_copy`), on the GPU where the layer is there. All rectangles of a frame are copied before the first copy is drawn, so the order of them
changes nothing (`a_kept_pixel_is_the_one_that_was_there`). The copy is of the whole rectangle, whose size stays while a list scrolls, and not of the part that is kept, whose size changes: so the cache of the GPU
gives the same texture again in each frame. A surface in memory copies 32 rows at a time, those that move up from the top and those that move down from the bottom (`rows_in_order_are_one_copy`):
a copy of the whole rectangle was another 16 MB in the scene `list`. The layers of ProGPU, Vello and Quartz say that they move nothing, and their frames are as before.

**The same picture.** `moved_pixels_in_any_history_show_what_a_drawing_of_all_shows` makes random histories in which visuals move, with others over them, behind them and in them that change,
and compares the picture after each frame with one painted anew. The mock layer spoils what the copy leaves open, so a strip that is not drawn is seen. The Metal tests
(`moved_pixels.rs`) compare bytes: those that were moved with those that were there, and a list that is scrolled with one that is drawn whole, at the scales 1, 1.25
and 1.5. `check_moved_pixels` compares the bytes of a layer in memory and of one of Ganesh on Metal, in which every pixel has another color, after eight moves. Where the edge of the strip cuts a corner, a pixel may have another shade, as in any frame that draws a part of the window (section 9.33).

`a_scrolled_list_draws_what_came_into_view` counts the drawings of a frame of a list of 30 visible rows. The counter `render: pixels moved in the layer` tells what is copied in an
application.

`what_an_application_draws_by_its_place_is_right_in_moved_pixels` makes such histories with visuals whose color is their place in the window.

**Measured on Metal**, in million instructions of all threads for a picture, 240 frames, with main as it was before the new style engine: `rows`, rows of 150 tiles that scroll by a row in each
frame, 970.8 and now 41.2 (23.6x). `list`, 2.3 and now 1.0 (2.29x). `cards`, whose cards move by their render transforms, took 103.4 before the copy and takes 103.4 with it. The
copy costs the look at the other visuals, two passes, and for a frame in the threads one more recording.

**The time on the GPU.** On an Apple M1 the GPU takes 1.39 ms for a frame of `list`, where main takes 1.83 (1.32x), and the whole frame takes 2.29 ms instead of 3.54 (1.55x). The two passes of the
copy had cost the GPU more than drawing the simple cards of that list, 2.16 ms, as long as the layer was copied as a whole to be put onto the window (section 9.156).

### 9.153 A shadow is blurred the same way wherever it is

Skia blurs the shadow of a rectangle with four equal round corners with a mask of nine parts that it keeps, one for each radius and blur, and draws in a single pass
(`AnalyticBlurMask`). Any other shape it draws onto a texture of its own, which it blurs in more passes. It takes the four corners for equal when
their radii are the same number once the transform is applied, and it reads these radii from the points of the outline then. Each is the difference of two coordinates, rounded by itself.
So a card at 26.3 has equal corners and the same card at 60.3 has not: at 7 to 8 of 100 random places, worked out with the arithmetic of Skia, the shadow was
drawn the long way.

The shape is now given in pixels of the device, with no transform left to apply (`round_shadow_in_pixels` in `drawing_context_impl.rs`): the rectangle that Skia's own
transform makes, four times the radius times the scale, and the blur times the scale. That is done where the transform scales both ways the same and moves. A shadow
under a turned or uneven transform, or with corners that differ, is drawn as before. It holds for every backend of Skia, and nothing of the picture is
made by other means than before.

Tests: `a_round_shadow_has_equal_radii_at_every_place` compares the shape with the one of Skia's transform at 1,600 places, 182 of which had unequal radii.
`the_shadow_of_a_card_is_the_same_at_every_place` draws one card at 144 places at the scales 1, 1.25 and 1.5, all whole pixels apart, on Metal: each frame has as many passes as the first,
and its pixels are those of the first to within one step of a channel.

**What is not measured.** The time of the frames of a list of cards. A shadow costs two changes of the matrix more than before where it had no offset or no scale.

### 9.154 Every thread that draws a band has glyphs of its own

Skia keeps the glyphs it has rasterized, and their metrics, in one cache for the process, behind one lock. A text that is drawn for the first time takes this lock
twice: for the places of its glyphs and for their pictures in the atlas. It is held for a moment only, but a thread that finds it taken sleeps in the kernel until it is
woken. The threads that draw the bands of a frame (section 9.92) ask at the same moment, thousands of times in a frame. Samples of the gauntlet with three bands
showed each of them waiting for this lock for 34 to 37 % of its time, and working for 31 %.

Skia has a switch with which every thread has a glyph cache of its own. It is turned on with the first pool of band threads (`glyph_caches.rs`), and stays on for the
process. A program without bands draws its text on one thread, and nothing changes for it. The glyphs are the same.

What comes with it:

- **A glyph is rasterized once for each thread that draws it**, not once for the process. The bands are parts of one page, and most of their text is in one of them.
- **Skia never frees the cache of a thread that ended.** The threads that draw text through this crate free their glyphs when they end, and when the memory of a layer
  is trimmed. A thread of an application that draws text with Skia directly, beside a window with bands, has to call `SkGraphics::PurgeFontCache` before it ends.
- **The limit of the cache, 2 MB and 2,048 fonts of a size, holds for each thread.** The counter of the glyph cache's bytes tells those of the thread that asks.

**The bands move only when a frame waits for them.** A thread that gets other rows makes the glyphs in them anew, so a move has a price now. The bands were moved whenever
one thread worked 15 % longer than the mean, also when all of them were done long before the next frame needed them. Then a move makes nothing faster. Now the time a frame
waits for the threads of the one before is measured, and while it is below 5 % of the time between two frames the edges stay where they are.

One program, with one cache and with one a thread in turns, three runs each, on an Apple M1 with three bands (Metal, 1280x820 at a scale of 2, 240 frames):

| Scene | Number | One cache | One a thread | Factor |
|---|---|---:|---:|---:|
| `gauntlet:16` | time of a frame | 14.62 ms | 11.81 ms | 1.24x |
| | 95 of 100 frames within | 21.5 ms | 16.0 ms | 1.35x |
| | the slowest frame | | | 1.27x |
| | time of the GPU | 8.67 ms | 7.84 ms | 1.11x |
| | instructions of all threads | 242.5 M | 217.2 M | 1.12x |
| | the frame waits for the bands | 4.5 to 4.9 % | 0.1 % | |
| `wall:20` | time of a frame | | | 1.00x |

The peak of the memory is the same. The time of the thread of the application rises by 5 % in `gauntlet:16`, at the same number of instructions.

Tests: `each_thread_has_its_glyphs_and_takes_them_along`, `bands_that_are_in_time_stay_wherever_the_cost_is`.

### 9.155 A visual that cannot be kept whole does not stand in the way of those below it

A part of the page that is drawn unchanged for some frames is kept in a surface of its own, and drawn as one picture afterwards (section 8.6). Only the topmost unchanged
visual is considered, so that a part and what is in it are not kept both. Two things kept a part from ever getting its surface.

**The parent stood in the way.** Three cards slide in a panel, one after the other. The first two have surfaces. The panel counts as unchanged when the third one comes in, so the
third is not considered: something above it is. But the panel itself cannot be kept, as what it shows is drawn from surfaces already. So the third card was drawn with its 212 commands
in each strip of the frame, for as long as it moved. The same holds for a panel in which something has to be drawn anew in each frame. Since a frame is one walk over the page
(section 9.150), and no longer one walk for each rectangle that changed, this was met more often.

Now such a visual is noted as *divided* (`KeptSurfacePool::divide`): it is no candidate, and does not count as unchanged for what is below it. The note is a bit of the visual and an
entry of a list with at most 128 places. It goes when nothing of the kind was drawn below the visual for 120 frames.

**A frame that draws little began the count again.** A part got its surface after 8 frames that replay it (since section 9.r8-frame-1 the drawings are counted). A frame that moves its pixels (section 9.152) or changes something small beside
it draws only a few of its commands, and that was taken for a change of the part. Now only another size or a change of the part begins the count again; a frame that draws little is not
counted.

In `patchwork:17` with an edge of the bands through one of the cards, a frame drew 4,763 commands where it draws 2,673 with the edge elsewhere. Which of the two it was depended on where
the bands had come to lie.

Tests: `kept_surfaces_tests.rs`: with either of the two rules left out, a card is drawn 40 times where none is expected.
`visuals_kept_in_surfaces_in_any_history_show_what_a_drawing_of_all_shows` changes random trees in random ways while every visual is kept as soon as it is drawn unchanged a second time, and compares
each picture with one that keeps nothing. It fails when a divided visual can still get a surface.

### 9.156 The layer of a window goes onto it without a copy

A frame is drawn onto a layer that keeps its pixels, and the layer is drawn onto the window. A layer that is drawn by one thread was given to the window as a *snapshot* of its surface. For the
older GPU backend of Skia that costs nothing, as it copies a surface only when it is drawn on while a snapshot of it is held. Graphite copies the pixels at once: all of the window, in every frame.
The layer that is drawn in bands did not do so.

Now a drawing on a surface of the same context takes the texture of the layer itself (`ISkiaGrContext::image_of_surface`). A drawing that is recorded, to be played later, still takes a snapshot, as does
a layer in memory.

Test: `an_ordinary_layer_is_drawn_onto_the_window_without_a_copy_of_it` counts the passes and the copies the device is asked for: two passes and no copy, where one copy was made before. It draws on the layer
again before the GPU has the frame, and the window shows what the layer had when it was drawn onto it.

### 9.157 A frame is late by the display, not by the frame before it

A layer that is drawn by one thread goes over to the threads of the bands, or to a frame that is made ready while the one before is shown, when four frames in a row are late (`PipelinePolicy`). A frame was
late when it cost more than half of the time since the one before it began. That hides the frames that matter most: one that needs a little more than an interval of the display misses its refresh, so the
next one begins after two intervals, and is called in time for twice the time it had. In the scene `moves`, at 60 pictures a second on an Apple M1, 12 of 240 frames came late for that reason, where main
had none: main worked so much longer on each frame that it went over at once.

The time a frame has is now the interval of the display where the frames begin further apart than that (`DisplayInterval`). The interval is learnt from the frames: the least of the periods, each the middle one
of three, so that a tick that comes early after a late one does not count. A pause does not end it. Where the frames begin further apart for long, it goes there by a 256th of the way with each
frame, so a program that shows 15 pictures a second is not taken for late.

| Scene, 240 frames at 60 Hz (Apple M1) | Refreshes missed on main | Before the rule | With it |
|---|---:|---:|---:|
| `moves` | 0 | 12 | 0 |
| `cards` | 0 | 0 | 0 |
| `gauntlet:16` | 15 | 0 | 0 |
| `patchwork:17` | 9 | 10 | 10 |

This pace alone gives the lighter program the slower cores, in `patchwork` 1.2 GHz against 3.0 of `main` (section 8.7): missed refreshes of it say less than its work, or a window, does.

Tests: `a_frame_that_misses_its_refresh_by_little_is_late`, `a_tick_that_comes_early_is_not_the_interval_of_the_display`, `drawings_that_change_less_often_than_the_display_are_not_late`.

### 9.158 The class of an object is a bit

A check of a class (`Ref::is`, `downcast_ref`) walked up the classes of the object until it met the one it was asked for. The walk is short for a class near the top and long for one near the bottom, and
the trees ask for few classes: an element, a visual, something that is laid out, a control. Thirteen of them have a bit now (`type_kinds` in `type_system.rs`). The type of each class
has the bits of its base and its own, so a check for one of these reads a number. Any other class is found by the walk, as before. In a build with debug assertions each answer is compared
with the walk.

Test: `a_check_by_kind_gives_the_answers_of_the_type_check`.

### 9.159 The way up to the root takes no handles

An element that is laid out first looks at all those above it, up to one that is known to be in order (`LayoutManager::lay_out`). It took a handle to each of them, two writes to its count, though most of
them are laid out already and nothing is done with them. Nothing runs during that look, so the tree holds them. Now it takes handles only for those that are laid out with the element, and for
those that stay known to the next one.

### 9.160 A changed resource is told to those who hear it

A resource that changes concerns all elements below the one that has it, and each of them was told, though most have nobody who hears it: no dynamic resource, no style with one and no handler. An element
is marked now when somebody begins to hear at it or below it, and one without the mark is passed by with all that is below it (`StyledElement::hear_resources`). The library of the .NET packages did this
already; a program in Rust alone does it now as well, with a byte that was empty in the element. The same holds for the notification an element gets when it comes into a tree or leaves it.

A class can pass the change on itself, by overriding `notify_child_resources_changed`, and may tell somebody who is in no tree of the element. Such an element is told each time, as before, unless the class
says that it tells only its children (`tells_only_children_of_resources`), as the templated control and the manager of the layers do. A build with debug assertions walks below each element that is passed by
and asserts that nobody hears.

Whether a class overrides the member is known from `ferro_impl_classes!` and `ferro_overrides!`. An `impl StyledElementImpl` without them says nothing of what it overrides, so its elements, and those of
all classes made from it, are told each time. The classes of the framework use the macros for this trait. The table of a class then has the functions of its base class themselves for all it does not
override, where it had one more function for each that called them.

Law: `HearersBelow.whoever_hears_is_told`. Tests: `a_class_that_passes_changed_resources_on_is_told_though_nobody_below_it_hears`, `changed_resources_go_by_the_controls_where_nobody_hears`.

### 9.161 The rows of the data grid get their numbers when one is looked for

The rows of a hierarchical source have rising numbers, so that the place of a row is found by halving the list. Expanding a row gave each new one its number at once, a write to an object that is used for
nothing else then. Now the rows that came last have none until the place of a row is asked for that is neither before them nor behind them, or others come (`HierarchicalRows::number_rows`). Only one run
of rows is without numbers at a time.

Law: `RowNumbers.a_number_says_on_which_side_its_row_is`. Test: `rows_get_their_numbers_when_one_of_them_is_looked_for`.

### 9.162 Candidates for the anchor of a scroll share the way up

A scroll viewer that keeps an anchor asks each candidate where it is in the content, after each scroll. The candidates of a list or a grid have one parent, and each of them multiplied the transforms of all
that is between it and the content. Now the way from the parent is worked out once and used for all that follow with the same parent (`TransformsTo`), and a visual that is only moved adds to two numbers
instead of a product of two matrices.

Test: `transforms_to_one_visual_are_those_of_each`.

### 9.163 A run of an effect begins with one look at its node

A signal that is written runs the effects that read it. To begin, a run took the nodes of the runtime four times: to dispose of what the last run made, to turn the list of what was read, to clear the mark
and to take the closure. The first three find nothing to do for most effects. It takes them once now, and a read records itself and gives the value in one look. The effects that wait are taken from the
list of their depth without a search.

### 9.164 The sources of a rule have one frame at an element

A setter whose value is an observable gives each element a subscription of its own, which tells its values to a frame. Each of them had a frame for itself. Those of one rule share it now
(`ValueStore::frame_of_rule`), as an instance of a style has one frame for all its setters. The element has the entries already, so the frame lists none: it has a bit for each property it was given an entry
for, and one for each whose source ended. A property whose bit is there already gets another frame.

Test: `a_source_that_ends_leaves_the_others_of_its_rule`.

### 9.165 A lookup of a resource passes by the elements without a dictionary

A resource is looked for at the element and at each one above it. Every one of them was asked four times: for a value converted before, for the value, for whether a dictionary of a theme variant has the
key, and for the next element. Most have neither a dictionary nor styles, and are asked for the next element only.

An element that is told of changed resources asked for each of its resource setters twice whether it gives the property its value, to look up those that give nothing first. It asks once, and only for the
setters that were not looked up since the change was made.

The answers of a host are kept until a resource changes (`shared_lookups.rs`). They were found by the text of the key, which was hashed for each host on the way. Whoever follows a resource asks with the
same key object each time, so 64 answers are found by the address of the host and of the key as well (`Known`), and the text is looked at only by those that ask with another copy of it.

### 9.166 The accessor of a property holds the read

Reading a property that has a value in the object, or none at all, is a test of a bit and a load. The look for an inherited value was a part of the same function, which made it save registers for every
read and kept it from being a part of the accessor. It is a function of its own now (`ValueStore::inherited_or_default`), called where an ancestor has a value.

### 9.167 A value of a Rust program counts its holders without atomics

A font family, box shadows and the settings of a font share a list with their copies. The list was held by an `Arc`, as a binding of another language takes such values to any thread, and an application in Rust
paid the atomic count for each element that has a font. `utilities::ValueRc` is an `Rc`, and an `Arc` with the feature `values-on-any-thread`, which the crates of the C ABI and `language-binding` turn on. The
generator of the C ABI knows the name, so these values stay among those that belong to no thread, and a build where the feature is missing does not compile. Making 1,000 font families from a source took 30%
longer than on `main` with the `Arc`, and takes as long as there with the `Rc`.

### 9.168 What sections 9.101 to 9.167 gave together

Measured on 24 December 2026 against `main` at `23c0c29a3d`, profile `dist`, both sides in turns. A factor above 1 is better than `main`. The parts were not measured one by one at the end: a section says what it
does and which test holds it, this table what all of them give.

| Frames, Apple M1, Metal | main | This | Factor |
|---|---:|---:|---|
| `rows` | 99.6 ms | 4.85 ms | 20.5x |
| `patchwork`, tier 17, with band threads | 15.4 ms | 4.00 ms | 3.86x |
| `patchwork`, tier 17 | 35.4 ms | 9.45 ms | 3.75x |
| `moves` | 26.4 ms | 8.35 ms | 3.16x |
| `wall+clock` | 2.40 ms | 1.12 ms | 2.14x |
| `cards` | 22.5 ms | 13.3 ms | 1.69x |
| `list` | 3.54 ms | 2.28 ms | 1.55x |
| `gauntlet`, tier 16, with band threads | 16.1 ms | 11.4 ms | 1.42x |
| `gauntlet`, tier 16 | 35.3 ms | 26.6 ms | 1.33x |
| `paragraph`, the least gain of 19 scenes | 3.34 ms | 3.05 ms | 1.10x |

| Benchmarks of the framework, Apple M3 Pro | main | This | Factor |
|---|---:|---:|---|
| All 313, geometric mean (202 are more than 10% faster) | | | 1.52x |
| Data grid, all 71, geometric mean | | | 1.25x |
| 1,000 styles of one type in scope (`StylesInScope.rejected_by_type`) | 15.2 ms | 71 µs | 214x |
| A resource changed, 4,000 tiles (`Scaling.resource_changed`) | 741 µs | 69.5 µs | 10.7x |
| Styles added to the root, 1,000 controls (`StylesChanged.add_range_to_root`) | 2.50 ms | 0.35 ms | 7.2x |
| Data grid, small vertical scrolls | 12.6 µs | 5.3 µs | 2.4x |
| A hello world in Rust without Skia, stripped | 9,745,760 bytes | 9,276,672 bytes | 1.05x |

What is worse than on `main`, line by line with its cause, is in [performance-review.md](../performance-review.md#where-this-branch-is-worse-than-main).

Two things are easy to undo by accident. Link-time optimization over all crates decides what is inlined: the walk of the theme variant had 10% fewer instructions without it and 10% more with it, until its calls
were cut. And a write that changes nothing is not free: a class that no selector names wrote an empty mask into its element, one more line of memory for each, which cost 7% of the time with the same number of
instructions.

### 9.r8-controls-1 Who follows one property hears that one

An object asks whether one of its listeners hears a property before it tells a change, and an inherited change that nobody at an element hears is not raised there. A listener of all properties
(`property_changed`) answers yes to each. Listeners in 25 files of the controls followed one to four properties that way and compared the property in the handler: a hot key, a popup and the ancestors of its target, an
adorner, a text box and its presenter, the headers and cells of a table view, a native host, a title bar, a state trigger, a navigation view, an auto suggest box, a pivot, a page host, the
editor, the ink toolbar, a video in full window, the column headers of the data grid. They name the properties now. `utils::HeardProperties` holds several properties of several objects with one handler, and gives
them back when it is dropped. The order of the listeners is the same: one list, in the order they came.

What stays with all properties: automation peers and the text input method, which follow the properties of whatever control they are given, and drawing helpers that repaint for any of them.

A transform that is tracked to the root (`TransformTrackingHelper`: an adorner, a popup, the text input method of a focused text box) made a handler and a subscription for every element on the way. One handler
hears the bounds of all of them.

Tests: `heard_properties_tests`, `a_tracked_transform_hears_everything_above_with_one_handler`.

### 9.r8-controls-2 The handles of a touch selection wait for a touch

A text box that got the focus made a canvas with three thumbs, gave them their template and styles, put them into the layer of the selection and took them out again with the focus: 65 of 100 samples of a focus change
between two text boxes. The handles are hidden until a finger or a pen touches the text. The presenter notes that they are due (`handles_are_due`) and makes them at the first press or tap that is not one of a
mouse, and before a menu opens, as the handles close it when the text changes.

Tests: `the_handles_are_made_by_the_first_touch`, `a_change_of_the_text_closes_the_menu_of_the_text_box`.

### 9.r8-controls-3 A press asks once what is under the pointer

- A button of a mouse that went down tested its position three times: for the raw event, for the press, and for the pointer that was captured. The element the raw event was tested for is taken for the press, and a
  capture for the element the pointer is over already changes nothing there.
- `PointerCaptureChanging` and `PointerCaptureLost` are told to each element of the way up with args of their own. The same args go on where nobody kept them (`go_on_with`).
- `GotFocus`, `PointerEntered` and others that go to one element built a route, a list and a counted reference to the element, for the class handlers alone. Without a handler at the element the walk along a route gets a
  route of one marker on the stack (`EventRoute::raise_to_classes`).
- An element that loses the focus told every element it is in to clear a flag, and the way down to it looked through all children of each. The way goes up from the element (`clear_focus_within_below`).
- Every control above the one that lost the focus looked through its template for the element that its focus visual adorns, to end a glow that is hardly ever shown. It looks while there is one.
- A press in a text box made a copy of its text in UTF-16, and each move of the caret one or two. They are made for the selection of a word, and a position is checked against the text up to it.

The walk along a route stayed one function with the listeners of the classes in it: with a second caller of its inner part the compiler took that out of the loop, and a move of the pointer took 187 instructions more.

Tests: `a_press_takes_the_element_its_event_was_tested_for`, `the_args_of_a_lost_capture_somebody_keeps_stay_those_of_their_element`, `a_direct_event_only_a_class_hears_makes_no_route`,
`only_what_the_focus_leaves_and_enters_is_told_so`, `losing_the_focus_looks_through_no_template`, `a_position_of_the_caret_is_kept_within_the_text`.

### 9.r8-controls-4 A place in a text is found by one walk

- The run under a distance was found by asking every run before it for its own hit. The runs are walked by their widths, and the one that is hit is asked.
- The place of a character asked its run for the distance of its two edges, each from the first glyph on. The second goes on from the first (`GlyphRun::get_distances`), and nothing is allocated.
- The line at a height was found by a walk from the first one. The lines of a text mostly have one height, so the line at `y / height` is looked at first (`line_index_at_y`).
- The metrics of a run are read by each step. The function that gives them held the one that measures, and was never a part of its callers: they got a copy of 56 bytes for one number.

What is left of the hit is the walk along the advances of the glyphs, a chain of additions in which each needs the one before. The result has to be the sum in this order, to the last bit: a click on the edge of a
character is compared with it.

Tests: `the_caret_and_the_hit_of_a_character_agree_with_its_bounds` (every character of 26,272 cases, both directions, objects between the runs, surrogate pairs), `a_hit_on_or_behind_an_object_next_to_a_run_from_right_to_left_finds_what_is_there`.

### 9.r8-controls-5 Texts that differ in their brush have different hashes

The caches of layouts and of prepared paragraphs compare the brush of a text and left it out of the hash. The same text in 81 brushes was one bucket, and finding one of them compared up to 81: 3,240 comparisons for the
first page of them, 3,321 for each one after it. The hash has what the comparison compares: the color of a solid brush that cannot change, the address of any other. The first page compares nothing now, and
each one after it 81.

Tests: `a_text_is_not_compared_with_the_same_text_of_another_brush`, `the_same_brushes_have_the_same_hash`.

### 9.r8-controls-6 What sections 9.r8-controls-1 to 9.r8-controls-4 gave

Counted on 25 December 2026 on an Apple M3 Pro, profile `dist`, against the state before these sections: a window with controls of the theme, input as the platform sends it, and 880 characters in lines of 300
pixels. Instructions of a hundredth more or less are scatter.

| | Instructions before | After | Factor | Blocks before | After |
|---|---:|---:|---:|---:|---:|
| The focus goes to the next text box | 332,547 | 87,995 | 3.78x | 265.0 | 26.0 |
| A press on the next text box, with the release | 588,918 | 291,522 | 2.02x | 375.6 | 84.1 |
| A press on a button, with the release | 160,912 | 142,249 | 1.13x | 77.5 | 56.5 |
| The focus goes to the next button | 33,138 | 29,142 | 1.14x | 16 | 13 |
| The pointer goes to the next button | 44,298 | 43,236 | 1.02x | 14 | 14 |
| The pointer moves in a button | 7,276 | 7,300 | 1.00x | 2 | 2 |
| The place of a character | 6,209 | 2,761 | 2.25x | 2 | 0 |
| The character at a point | 1,553 | 1,099 | 1.41x | 0 | 0 |
| A combo box opened and closed, in the window | 638,827 | 619,568 | 1.03x | 366 | 325 |
| A combo box opened and closed, in a window of its own | 879,049 | 859,189 | 1.02x | 535 | 494 |

Times, the median of eight runs of each program in turns: the focus to the next text box 20.7 us before and 5.5 after (3.77x), a press on it with the release 39.5 and 19.3 (2.05x), a press on a button 10.0 and 9.1
(1.10x), the place of a character 372 ns and 195 (1.91x), the character at a point 129 and 99 (1.29x). The two combo boxes take the same time before and after: their runs differ by more than what was saved.

Through the library for .NET, the least time: the place of a character takes 191 ns, where the official packages need 276, and the character at a point 81 ns, where they need 65.

What is left of a focus change and of a press are the pseudo-classes, each set for itself, with the rules and transitions they turn: 55 of 100 samples of the focus, more than half of a press on a button. The layout of the
content is half of a popup that opens.

### 9.r8-pixels-1 A frame has one command buffer

Skia adds what a recorder drew to the command buffer that is open, and only a submit sends that to the GPU. Two places submitted in the middle of a frame.

**The bands of the frame before.** The threads of the bands (section 9.33) insert what they drew after the flush of their frame, and the next frame sent it when it began, so that the GPU draws while the frame is
recorded. That is worth a command buffer when the recording takes long. A frame of `rows` reaches its flush after 0.7 ms on an Apple M1, and its own command buffer takes the bands along as soon. The sooner the
threads are done, the more frames had the third command buffer: that the bands are drawn in fewer instructions than on `main` made it more. The bands are sent by themselves when the frame before took 4 ms or longer
from its beginning to its flush, a quarter of a frame at 60 Hz (`sends_bands_first`, `pipelined_layer.rs`).

**A surface that is drawn for a frame.** A render target that no window shows flushes its context when its drawing ends, so that the memory of the drawing is given back at once. Where a frame draws such a surface
for itself, a visual that is kept as an image for example, that was a submit in the middle of the frame. The context counts the frames that are being drawn on it (`OpenFrame`, `i_skia_gr_context.rs`), and a surface that is drawn
meanwhile leaves the flush to the end of the frame. The order stays: what the recorder of the context has is inserted before the bands that read it.

The copy of the pixels a scroll moves (section 9.152) is a recording and no submit, and had no part in it.

Apple M3 Pro, Metal, 240 frames, the mean of two rounds in turns. On the left each frame waits until the GPU has drawn it, as in the gate, and one of the command buffers is that of the harness. On the right the frames
come at the pace of a display of 60 Hz and wait for nothing, as in a window.

| Command buffers for a frame | main | Before | Now | At 60 Hz: main | Before | Now |
|---|---:|---:|---:|---:|---:|---:|
| `rows`, three band threads | 2.21 | 3.00 | 2.00 | 1.04 | 2.00 | 1.00 |
| `cards`, three band threads | 1.86 | 2.58 | 2.05 | 0.96 | 2.00 | 1.13 |
| `patchwork`, tier 17, three band threads | 2.42 | 3.16 | 2.09 | 1.89 | 2.17 | 1.10 |
| `gauntlet`, tier 16, three band threads | 2.81 | 2.89 | 2.54 | 1.89 | 2.00 | 1.64 |
| `patchwork`, tier 17 | 2.02 | 2.17 | 2.00 | | | |

`cards` has fewer on `main` since 17 of its 240 frames do not reach the screen there; those that do have 2.00 for each. Here all 240 do, and 12 of them send the bands of the frame before by themselves, as it took 4 ms or
longer to record.

| At 60 Hz, three band threads | The GPU is busy, before | Now | Factor | Refreshes missed in two rounds, main | Before | Now |
|---|---:|---:|---:|---:|---:|---:|
| `rows` | 3.78 ms | 1.97 ms | 1.92x | 505 | 0 | 0 |
| `cards` | 4.89 ms | 3.26 ms | 1.50x | 384 | 5 | 0 |
| `patchwork`, tier 17 | 4.13 ms | 2.81 ms | 1.47x | 1 | 2 | 1 |
| `gauntlet`, tier 16 | 10.43 ms | 8.28 ms | 1.26x | 10 | 4 | 3 |

The refreshes are those of the emulated display, which alone gives the lighter program the slower cores, in `patchwork` 1.2 GHz against 3.0 of `main` (section 8.7).

Memory: about 37 lines of the patchwork get an image of their own in one frame, some 150 frames after the start. Each flushed the context, so 37 command buffers were under way at once, and the program took 22 to 26
MB more in that frame. With three band threads the second half of the 240 frames adds 8 MB now, before 24 and on `main` 15 (the mean of four rounds), and at 60 Hz all frames together add 26 MB in place of 70. All 240 frames of
the gate add 17 MB in place of 27; on `main` nothing is left of that, since `main` gives back some 30 MB of its start in the first frames. It ends at 857 MB, and this at 688.

**What it costs in the gate.** The harness waits for the GPU at the end of each frame, and a frame whose bands are sent later has less of the GPU's work behind it when it begins to wait. The frames of the gate with three
band threads take 0.3 to 2.4 ms longer than before for that. They stay below `main` in all four scenes:

| Time of a frame of the gate, which waits for the GPU, three band threads | main | Before | Now | More than before | Against main |
|---|---:|---:|---:|---:|---:|
| `rows` | 38.6 ms | 2.7 ms | 3.0 ms | 0.3 ms | 12.9x faster |
| `cards` | 28.9 ms | 4.6 ms | 7.0 ms | 2.4 ms | 4.1x faster |
| `patchwork`, tier 17 | 13.0 ms | 3.3 ms | 4.3 ms | 1.0 ms | 3.0x faster |
| `gauntlet`, tier 16 | 14.6 ms | 10.5 ms | 12.3 ms | 1.8 ms | 1.2x faster |

No window waits for the GPU. What a window gets is in the second table of this section: at 60 Hz the GPU is busy for 1.26x to 1.92x less time, and no more refreshes are missed. The bands and the frame would be one command buffer that
the GPU gets at once if the window was composed before its layer is recorded; the order of the two is the compositor's.

**What leaves the context before the frame ends.** Whoever hands out a texture or its pixels sends the commands first, so nothing depends on the flush that a surface did at its end:

| What leaves | Who sends the commands |
|---|---|
| Pixels read back, a bitmap that is saved, the snapshot for another thread, a frame that is captured, a page that is rasterized | `ISkiaGrContext::snapshot_to_raster`: Graphite flushes and then reads, Ganesh flushes while it reads |
| The API of the device, leased by a program | `ISkiaApiLease::try_lease_platform_graphics_api`, before it gives the API away |
| An image from another device or queue (video, embedded views, a drawing surface) | nothing of the frame goes over, the image comes in. The import flushes before it signals its semaphore, and a frame of a video goes back when the command buffer that read it is done |
| A scene in 3D | its own commands read the frames of a video and pixels in memory only. What they write is not written again before the flush of the frame that shows it (`flush_count`) |
| Another context of the same device | nothing goes over: an image of a context is drawn on that context only (`frame_context_id`) |

Test, on Metal for Ganesh and Graphite: `pixels_of_a_surface_drawn_within_a_frame_are_sent_before_they_leave`.

Tests: `the_bands_go_to_the_gpu_with_the_next_frame_unless_that_takes_long`, `a_surface_drawn_within_a_frame_is_sent_with_the_frame`; both count the command buffers of a Metal device.

### 9.r8-pixels-2 The threads of the bands destroy the pictures of the frame before

The render thread kept the pictures of a frame until the threads had played them, and destroyed them when it received their answers, while the next frame waited for it. The pictures go with the bands of the next frame to
the threads now (`Band::spent`, `pipelined_layer.rs`), one to each, which destroy them after they have inserted what they drew and have answered. All that a picture holds counts its holders with atomics, and a texture of
Graphite goes back to its cache through a queue, from whichever thread. A band that failed is still drawn by the render thread, which has the pictures until the answers are there, and where no frame follows it destroys them
as before.

| Millions of instructions a frame, Apple M3 Pro, Metal, three band threads | Render thread, main | Before | Now | Factor | Band threads, before | Now | All threads, before | Now |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `gauntlet`, tier 16 | 61.8 | 62.1 | 60.2 | 1.03x | 113.5 | 115.9 | 228.8 | 229.3 |
| `patchwork`, tier 17 | 71.4 | 14.9 | 14.6 | 1.02x | 23.3 | 23.5 | 57.2 | 57.1 |
| `cards` | 44.4 | 40.7 | 40.3 | 1.01x | 51.0 | 52.0 | 100.0 | 100.5 |
| `rows` | 250.5 | 6.92 | 6.83 | 1.01x | 6.29 | 6.36 | 42.1 | 42.1 |
| `moves` | | 31.7 | 31.1 | 1.02x | 35.3 | 36.0 | 69.7 | 69.8 |
| `items` | | 17.4 | 17.0 | 1.02x | 20.6 | 21.0 | 47.1 | 46.9 |

In none of 22 scenes the render thread does more, and the sum differs by less than it does from one run of the same program to the next. Test: `the_bands_destroy_the_pictures_of_the_frame_before`.

### 9.r8-pixels-3 Where the copy of a scroll is tested

`check_moved_pixels` (`unit_tests/moved_scenes.rs`) gives every pixel of a layer another color, moves rectangles and compares each byte. It checks a move by itself, before a frame that draws over it, and before
one that is drawn in bands, since the copy has to come after the frame before and in front of the next one.

| Layer | Test | Runs on |
| --- | --- | --- |
| In memory | `moved_pixels_of_a_layer_in_memory_...` (`ferroui-skia-core`) | everywhere |
| Ganesh, Metal | `moved_pixels_of_a_layer_on_the_gpu_...` (`ferroui-skia-ganesh`, feature `metal`) | macOS |
| Ganesh, OpenGL 3.3 and OpenGL ES 3.0: the surface Skia makes, and a frame buffer both ways up | `moved_pixels_of_a_layer_on_open_gl_...` (`ferroui-skia-ganesh`) | where EGL has the platform without surfaces (Mesa) |
| Ganesh, Vulkan | `moved_pixels_of_a_layer_on_vulkan_...` (`ferroui-skia-ganesh`, feature `vulkan`, `--test vulkan_frames`) | any Vulkan device |
| Graphite, Metal | `moved_pixels.rs` (`ferroui-skia-graphite`, feature `metal`) | macOS |
| Graphite, Vulkan: an ordinary layer, and one whose frames the threads draw | `moved_pixels_of_a_layer_on_vulkan_...` (`ferroui-skia-graphite`, feature `vulkan`) | any Vulkan device |

Without a driver a test says why it does nothing and passes. `FERROUI_OPENGL_TEST_REQUIRE=1` and `FERROUI_VULKAN_TEST_REQUIRE=1` make it fail instead.

### 9.r8-motion-1 What moves is a row of the table of its clock

A transition that started made an observable of its progress, one of its values, a binding with its observer and a subscription to the clock, boxed the value it came from and the one it went to, and all of it
was disposed of at the end. A run of key frames subscribed to the clock too.

An object has one row for each of its transitions now (`TransitionRow`), made with the first change of the property. The row has the values in their own type and is itself the entry of the property in the store,
with the priority of animations. A start gives it a time and two values. The rows of a clock are one table (`ClockRows`) with one subscription: a tick is one walk over them in the order they began, and one that
ends leaves by its number. Runs of key frames are rows of the same table, and the clock is asked for no frames when all rows rest.

A transition that is replaced while it runs stays in the store and goes on from the value shown. The value it went to before was told in between until now, and is not any more (DEVIATIONS.md).

A class of transitions says how it goes from one value to another (`Transition::STEPS`). One that does not, as the springs of the Material theme, a class of an application or any other `ITransition`, is applied for
each change as before.

An animation read its key frames for every element it started on, and copied the list of all registered animators for each setter. It reads them once for all elements now, and again when a frame, a setter, a value
or the list of animators has changed. Animators of an application and values from a binding are made for each start. A run asked its animation for all its properties in each tick, and does that when one of them has
changed.

From .NET a transition that starts asks what it is only when one of the transitions has changed since; a curve with numbers is asked for each start, as nobody says that they are others.

| Instructions for one element, `dist`, Apple M3 Pro | Before | This | Factor | Blocks before | This |
|---|---:|---:|---:|---:|---:|
| A change without a transition | 427 | 425 | 1.00x | 0 | 0 |
| A transition starts | 7,781 | 4,024 | 1.93x | 8 | 2 |
| A transition is replaced | 11,336 | 2,299 | 4.93x | 10 | 1 |
| A transition is replaced before a tick | 9,925 | 3,261 | 3.04x | 9 | 1 |
| A tick of a transition | 1,240 | 1,192 | 1.04x | 0 | 0 |
| A transition ends | 3,099 | 2,828 | 1.10x | 0 | 0 |
| A transition ends, with 8,000 that do | 3,118 | 2,847 | 1.10x | 0 | 0 |
| A transition of a brush starts | 10,573 | 6,466 | 1.64x | 9 | 3 |
| The first transition of an element | 8,641 | 6,229 | 1.39x | 14 | 8 |
| An animation with key frames starts | 17,746 | 9,426 | 1.88x | 32 | 21 |
| A tick of an animation with key frames | 1,679 | 1,647 | 1.02x | 0 | 0 |
| An animation with key frames ends | 10,239 | 8,225 | 1.24x | 0 | 0 |
| Value: by a style with an animation | 21,561 | 13,222 | 1.63x | 36 | 25 |

Both states in turns on one machine, a thousand elements in each case, twice, the lesser of the two. A tick that moves a number takes 54 ns where it took 67. From .NET a transition that starts takes 244 ns and
242 ns with the official packages, one call where there were two, no managed memory and 928 bytes with the packages; an earlier run without the table had 684 ns and 286 ns. The 2 blocks of a start are the frame the
property store makes for the animation.

A transition of an element that is not visible runs to its end, as in the reference: it is short, and an application may wait for its last value. Key frames of styles rest there (section 9.132).

Tests: `a_row_does_what_a_binding_of_the_values_does` runs 180 random courses of 120 steps with rows and with bindings and compares all that can be seen after each step;
`all_runs_of_a_transition_are_one_row_and_all_that_start_in_a_frame_one_subscription`, `an_animation_that_has_changed_does_what_a_new_one_does`, `a_run_goes_on_with_what_its_animation_is_now`,
`frames_are_asked_for_as_long_as_one_of_all_that_runs_needs_them`.

### 9.r8-pixels-4 The memory of the still wall, and which number says it

Apple M3 Pro, Metal, `wall/20`, 240 frames after the warm-up, five rounds in turns, each process read with `vmmap -summary` while it was held after its last frame. "This state" is `743f11c7e7`, the common state `9ad5fe42ee`.

| MB, the mean of five rounds | Footprint, main | Common state | This state | Factor | Resident, main | Common state | This state | Factor |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Without band threads | 2,060 | 1,506 | 1,505 | 1.37x less | 1,870 | 1,333 | 1,333 | 1.40x less |
| Three band threads asked for | 1,957 | 1,596 | 1,595 | 1.23x less | 1,786 | 1,410 | 1,411 | 1.27x less |

There is no frame with a maximum: the 240 frames add 0.4 to 1.3 MB in 29 of the 30 runs, with the most in the last 60 frames, and in one run of `main` they gave back 6. The largest footprint since the start is 2.0 against 1.5 GB, with band threads 2.1 against 1.6. By kind, without band threads,
the heap has 966 MB in use against 1,434 on `main`, and the textures 203 against 212. The 90 MB more with band threads are nearly all heap, 39 of them large blocks that were given back and that the allocator keeps; the common
state has them, too.

**What is resident cannot be compared between two runs.** The system compresses what a program does not touch when memory is short, and compressed memory is not resident. The same program of `main` had 1,870 MB resident here and
963 when four scenes were counted at once, with a footprint of 2,060 and 2,065. In one of the five rounds 133 MB of `main` were compressed: 126 less were resident, and the footprint was the same. The footprint counts what is
compressed and is the number to compare; what is resident says something only where nothing is compressed.

### 9.r8-motion-2 A transition keeps its entry in the property store

A transition that started gave its element a frame for the priority of animations with one entry, looked at all that gives the property a value, and did the same when it ended. The store has one frame for all
transitions of an element now, in which each has its entry from its first run on (`property_store/transitions.rs`). A run that begins puts its value over the base value, and one that ends takes it away; the
other sources of the property are looked at only where one of them may have changed since. What runs on a clock belongs to it and goes with it: the table of a clock that never ticked again was kept until the
thread ended.

| Instructions for one element, `dist`, Apple M3 Pro | Before the table | With the table | This | Factor, before / this | Blocks before | Table | This |
|---|---:|---:|---:|---:|---:|---:|---:|
| A transition starts | 7,781 | 3,687 | 3,168 | 2.46x | 8 | 2 | 1 |
| A transition is replaced | 11,336 | 2,326 | 2,322 | 4.88x | 10 | 1 | 1 |
| A transition is replaced before a tick | 9,924 | 3,275 | 3,276 | 3.03x | 9 | 1 | 1 |
| A tick of a transition | 1,240 | 1,179 | 1,183 | 1.05x | 0 | 0 | 0 |
| A transition ends | 3,100 | 2,711 | 2,495 | 1.24x | 0 | 0 | 0 |
| A transition ends, with 8,000 that do | 3,118 | 2,730 | 2,514 | 1.24x | 0 | 0 | 0 |
| A transition of a brush starts | 10,565 | 6,130 | 5,609 | 1.88x | 9 | 3 | 2 |
| The first transition of an element | 8,649 | 5,859 | 5,733 | 1.51x | 14 | 8 | 8 |
| An animation with key frames starts | 17,892 | 9,455 | 9,443 | 1.89x | 32 | 21 | 21 |
| A tick of an animation with key frames | 1,679 | 1,633 | 1,635 | 1.03x | 0 | 0 | 0 |
| An animation with key frames ends | 10,239 | 8,257 | 8,291 | 1.23x | 0 | 0 | 0 |
| Value: by a style with an animation | 21,688 | 13,244 | 13,194 | 1.64x | 36 | 25 | 25 |
| A change without a transition | 427 | 437 | 428 | 1.00x | 0 | 0 | 0 |

The three programs in turns on one machine, a thousand elements in each case, twice, the lesser of the two. "With the table" is section 9.r8-motion-1 with the store of the same day, which is why it is lower than there.
"This" has the change of section 9.r8-motion-3, by which a transition that starts costs 36 less.

An end of key frames costs 34 more than with the table: what ends an animation in the store (`ValueStore::animation_ended`) has two callers now and is a call, where it was a part of its one caller. As a part of both it
would be there twice, with 1 KB each. A tick of a transition asks whether its run has begun, which is 4.

From .NET a transition that starts takes 234 ns, and 240 ns with the official packages in the same run: one call, and no managed memory where the packages have 928 bytes.

What is left of a start is spread: in a profile of starts and the ends between them the largest function has 5.6 % of the time. The store has 38 %, the transition and its row 33 %, telling the
change 17 %, the handler list of the clock 7 % and the allocator 5 %. A start is three changes of the property, each of which is told: the base value, the value shown over it, and the first value of the run. The
block that is left holds the base value while another one is shown over it. Three times fewer instructions than before, 2,594, would need one of these parts to go, and each is something that an application can
hear or ask for.

Tests: `a_clock_that_never_ticks_again_goes_with_what_ran_on_it`, `what_runs_on_a_clock_that_ends_stands_still`, `who_subscribes_to_the_clock_itself_comes_before_the_rows_when_others_began_since`; the random courses
of section 9.r8-motion-1 compare the runs that keep their entry with bindings. The laws of the table are in `ClockRows.lean`.

### 9.r8-themes-1 The styles of a control theme are data until an element needs them

The first window of Fluent made 682 nested styles, each with a selector, setters and bindings, for the control themes of the controls it shows, and a rule for each of those that may match. The markup compiler
had written them as a table already (`theme_styles.rs`), and the table was turned into objects when the theme was built.

The control theme keeps the table now (`styling/style_table.rs`), and the engine reads the steps of a selector itself (`styling/engine/table.rs`). What depends on the place a theme is built at is still made there: the
theme it is based on, templates and static resources, so an error has its line, position and moment as before, and a static resource is the one from when the theme was built. A nested style becomes an object when its
selector matches or may match in another state, or when somebody reads it. For a control that is shown that is nearly every one (657 of 682), so the gain is not in the styles but in what they had: no selector is built,
and a `{DynamicResource}` of a setter is its key until the resource is looked up.

Tests: `every_control_theme_has_the_rules_of_its_document` runs over all control themes of the three themes and compares the rules of the table with those of the objects (selector, order, priority, frame, property,
kind and value); `a_nested_style_becomes_an_object_when_it_matches_an_element_or_is_read`, `a_change_of_a_theme_that_was_data_reaches_the_elements_that_are_styled_next`,
`a_theme_of_data_is_based_on_one_of_objects_and_the_other_way_round`, `a_static_resource_is_the_one_from_when_the_theme_was_built`. Section 2.6 of [xaml-themes.md](../xaml-themes.md) describes the form.

### 9.r8-themes-2 A resource that names another one is looked up without a context

`<StaticResource x:Key="A" ResourceKey="B"/>` and a brush whose colour is a static resource are rows of a table. Building one made what a page needs for its statements: a service provider for the captured parents, a
context with a name scope and its services, and the extension itself, for a value that is there already: 1,224 blocks in the first window of Fluent, as one names the next. The parents a row captured say where to
look, so they are asked directly (`theme_resources::Place`). The order, the theme variant and the error with its line and position are those of the extension.

Test: `a_row_that_names_a_resource_is_built_without_a_context` counts the contexts.

### 9.r8-themes-3 A dynamic resource of an element does not ask for its place

`{DynamicResource}` in a template asked its place for the anchor and the theme variant of a dictionary, by a service provider with a target property that was set and cleared around it. An element is its own anchor and
has a theme variant, so nothing of it was used. The compiled context answers directly whether the target is an element, and whether the place is in a control template.

Test: `the_resources_of_the_elements_of_a_template_ask_the_services_of_the_place_once`.

### 9.r8-themes-4 What sections 9.r8-themes-1 to 9.r8-themes-3 gave

Million instructions for the first and the second window of one control of every kind, Apple M3 Pro, profile `dist`, each state measured in the same job. The column on the left is the engine of the original in the same
build: it gets faster by the second and the third section as well, so the last factor is smaller than the gain.

| Window | Original, before | Before | With 1 | With 1 and 2 | With all | Blocks, before | Blocks, after | Factor to before | Original, after | Factor to the original |
|---|---:|---:|---:|---:|---:|---:|---:|---|---:|---|
| First, Fluent | 18.12 | 18.74 | 15.53 | 14.61 | 14.26 | 21,212 | 15,897 | 1.31x | 15.55 | 1.09x |
| First, Simple | 10.87 | 11.06 | 9.89 | 9.71 | 9.55 | 12,519 | 10,691 | 1.16x | 10.07 | 1.05x |
| First, WinUI | 23.31 | 24.32 | 19.72 | 18.70 | 18.39 | 26,392 | 19,299 | 1.32x | 20.85 | 1.13x |
| Second, Fluent | 8.80 | 7.08 | 7.02 | 7.02 | 6.71 | 6,452 | 6,078 | 1.05x | 8.50 | 1.27x |
| Second, Simple | 6.49 | 5.39 | 5.32 | 5.33 | 5.20 | 4,915 | 4,750 | 1.04x | 6.34 | 1.22x |
| Second, WinUI | 11.83 | 9.22 | 9.10 | 9.16 | 8.80 | 8,137 | 7,782 | 1.05x | 11.56 | 1.31x |

What is left is spread out: of the first window of Fluent, building the control themes is 4%, their static resources 2%, finding and applying the styles 16%, the templates 18%, layout 20%. The second window, where
the theme has everything already, needs 6.7 million instructions by itself, which is the least that a change of the themes can reach.

### 9.r8-motion-3 A value is validated in its write, and what rests on a clock is counted where it comes and goes

**The validation.** The check of a value that an application sets was a function between the setter and the write, once for each type of values. For a property that refuses nothing it ran 17 instructions, nearly all of them its
frame, before each write. The write itself (`ValueStore::set_local_stored_value`) asks the validation now, where there is one: it is made once for each type of values as well, and has a frame anyway. A binding has asked before,
and says so.

| Instructions for one element, `dist`, Apple M3 Pro | Main | Before | This | Factor, main / this |
|---|---:|---:|---:|---:|
| A change of a number (`Opacity`) | 508 | 434 | 425 | 1.20x |
| A change of a number that may be refused (`MinWidth`) | 467 | 405 | 405 | 1.15x |
| A binding of a number with the priority of a local value | 538 | 488 | 493 | 1.09x |
| A binding of a number, below it | 1,119 | 970 | 970 | 1.15x |
| The same, which tells `NaN` again | 770 | 146 | 146 | 5.27x |
| A binding of a flag, below it | 959 | 834 | 834 | 1.15x |
| A direct property that is set, with nobody who listens | 74 | 117 | 117 | 0.63x |

A small program that is the same for all states, a thousand elements in each case, three times in turns, the least of the three. None of the cases allocates. One in which an
observable tells the change is left out: it moved between 1,058 and 1,139 from state to state, also where its code was the same. The code of the program is 852 bytes smaller than before, that of the
style benchmarks 564.

- A binding with the priority of a local value has 5 instructions more: it says that it has asked.
- That a binding tells `NaN` once adds 2 to one that tells another number, and saves 485 where it tells `NaN` again.
- A direct property costs more than on main, which section 9.r8-motion-4 repairs. Of the 43 instructions 2 are the comparison of `NaN`. The handlers of the property (`PropertyChangedObservable::notify`) and those who listen to the object
  (`FerroObject::tell_listeners`) are calls now, which save their registers before they find that nobody is there: about 30 instructions, read from the machine code, for each change of any property. The rest is the setter, which on
  main was a part of the loop of the program.

**What rests.** `ClockRows::count_rest` had become a call: two for a transition that is replaced, one for each that ends. The part that always runs is in its callers again, and telling the clock, which is rare, is the call.
A transition that is replaced costs 2,322 instructions, where it had 2,370.

The operations of the gate have `a number` and `a number that may be refused`: 351 and 624 instructions for one element on an Apple M1. The gate lets an operation cost 1 % more, so a call more in the write fails there.

Test: `each_value_is_validated_once_and_one_that_is_refused_changes_nothing`.

### 9.r8-motion-4 One function raises a change, and calls those who hear it

A change of a property is told to the classes of the object, to the handlers of the property and to those who listen to the object. Most changes are heard by nobody. That was found by two calls, which saved up to 14 registers
each before they looked (`PropertyChangedObservable::notify`, `FerroObject::tell_listeners`), and the rest of the telling was a part of each function that sets a direct property.

`FerroObject::raise_property_changed_values` is one function for all setters now. It asks whether there is anybody, for the handlers one load and one comparison, for the listeners the bit of the property, and calls those who hear
alone. It asks at the same moments as before, after the classes and after the handlers, so a listener that comes while a class is told hears the change; and those who hear are told from a counted copy of the list, so that no
borrow is held while they are.

| Instructions for one element, `dist`, Apple M3 Pro | Main | Before | This | Factor, main / this |
|---|---:|---:|---:|---:|
| A direct number of an object by itself, with nobody who listens | 74 | 79 | 78 | 0.95x |
| A direct number of a control | 202 | 200 | 100 | 2.02x |
| The same, with a listener of another property | 263 | 222 | 105 | 2.50x |
| A direct number with one listener | 810 | 831 | 757 | 1.07x |
| A direct number that is set by its property | 285 | 241 | 137 | 2.08x |
| A direct number that a binding reads | 1,363 | 1,325 | 1,165 | 1.17x |
| A direct flag that a style reads | 3,158 | 2,916 | 2,700 | 1.17x |
| A direct text of a control | 1,186 | 1,184 | 1,083 | 1.10x |
| A direct object of a control | 265 | 263 | 161 | 1.65x |

A small program that is the same for all states, a thousand elements in each case, three times in turns, the least of the three. "This" has sections 9.r8-motion-5 and 9.r8-motion-6 as well: a control
that sets a direct value gains from the first of them. A direct number of an object by itself stays 4 instructions above main, for the question whether a selector asks about the property; section 9.r8-motion-8 goes on there.

Test: `the_first_listener_that_comes_while_the_classes_are_told_hears_the_change`. The operation `a direct number` of the gate counts a direct value that is set beside `a number`.

### 9.r8-motion-5 What a change costs that concerns no class, and what it tells the window

A change of a property goes through `on_property_changed` of each class of the object. The handlers of the framework name the properties they react to (section 9.59), and most changes concern none of them. The question was asked in the
handler itself, before the work it does for the properties it named, so a change that concerned nobody paid for the registers that work needs: `Animatable::on_property_changed_core` with the replacement of a collection of
transitions, and `Control` with the handlers of `InputElement`, `Layoutable` and `Visual` in it.

- The work of each class is a function of its own, which is called behind the question.
- `Control`, the last class of the line, asks once for all handlers from `StyledElement` to its own (`FerroPropertyChangedEventArgs::reaches_up_to`) and returns where the change concerns none of them. The line is fixed:
  each class derives from the one before, and `Interactive` between two of them has no handler. A class of a program derives from one of them, and its handler is called for each change as before.
- `Animatable` looks for two things: whether the object has transitions, and whether the change gives it some. Any other change goes on at once.
- `Visual::presentation_source` copies the handle where it is. It took it out of its cell and put it back, which was a part of the cost of each invalidation.
- `Visual::invalidate_visual` and `invalidate_composition_properties` use the renderer the presentation source lends, as the invalidation of the layout does (section 9.118). The source itself is held by a counted handle as long as the
  renderer is told: a renderer and the signal of a platform may run code of a program, which can take the element out of its window.
- `Layoutable::ask_for_layout` has the way of a presentation source that lends nothing in a function of its own.

| Instructions for one element, `dist`, Apple M3 Pro | Main | Before | This | Factor, main / this |
|---|---:|---:|---:|---:|
| A change of a number (`Opacity`) | 559 | 467 | 381 | 1.47x |
| A change of a number that may be refused (`MinWidth`) | 518 | 447 | 355 | 1.46x |
| A change of a flag | 340 | 318 | 212 | 1.60x |
| A change of an attached number | 358 | 318 | 212 | 1.69x |
| A change of an object | 589 | 507 | 382 | 1.54x |
| A change of a text | 1,313 | 1,268 | 1,162 | 1.13x |
| A change of a brush | 3,346 | 1,521 | 1,435 | 2.33x |
| A change of a width, with the request for a layout | 1,040 | 822 | 740 | 1.41x |
| A binding of a number with the priority of a local value | 594 | 535 | 449 | 1.32x |
| A binding of a number, below it | 1,170 | 1,012 | 926 | 1.26x |

The same program and the same three states as in section 9.r8-motion-4. On an Apple M1 the operations of the gate count 250 instructions for `a number` (351 before), 537 for `a number that may be refused` (624) and 98 for
`a direct number`, which is new.

Tests: `a_class_of_a_program_hears_every_change_at_every_level` (a class on each of the five levels, one that derives from it, and one that does not call its base class: who hears what, in which order, and what is done by then),
`one_question_is_for_a_class_and_its_base_classes`.

### 9.r8-frame-1 What touches a part that scrolls does not stop its pixels from being moved

In `patchwork` most frames move the pixels of a list in the layer (section 9.152) and draw what came into view. 32 of 240 frames took three to ten times as long: they drew the whole list, about 10,000 drawings. In these frames
a row of the panel above the list left through the lower edge of the panel, which is where the list begins.

**The edge of a clip is an edge.** Before pixels are moved, the frame looks for what is seen in the same place and does not move (`Look`). A drawing may reach out of its bounds by a pixel, for its soft edges, so each was taken one
pixel larger. But the clip of the panel cuts that pixel off. Each of the drawings at the lower end of the row counted as one thing over the list, a pixel high, that is not there. Now the pixel around a drawing ends where the clip of
the drawing does.

**Many things over a list are few rectangles.** More than 48 of them, and the list was drawn whole. The 49th is made one with the rectangle that grows least by it now. How much is drawn again for all of them decides, as
before: up to three quarters of the list.

**Many changes beside a list are few rectangles.** What changed over the list or came into it is drawn again there, so the frame keeps the places that changed elsewhere, up to 256 of them, and with one more the list was drawn whole.
From there on there is one rectangle in each of 16 by 16 parts of the target, around all those whose middle is there (`Changed`): no more than 256 again, each about as large as what changed near it.

**The price of a surface is one drawing.** Where pixels cannot be moved, a part gets a surface (section 8.6), and the rule asked for 8 frames that draw all of it. For a card of 4,700 drawings these are the heavy frames. A
surface is made now when as much as it costs was drawn a second time (`KeptSurfaceEntry::needed`): whatever comes then, no more than twice of what had to be drawn was. What counts are the drawings that were replayed, not the
frames: a part of 32 drawings still needs 8 frames, one of 4,700 needs two. A part whose surface went before it was drawn from, because something in it changed, has to wait twice as long the next time, up to 32 times. One
that changes in every tenth frame is therefore drawn no more often than without surfaces, but for the first few.

**A surface that is in use stays.** One went for another when the 16 MB were full, also when it was drawn from in each frame. With more parts than there is room for, all of them were made again in each frame. Only a
surface that the last frame did not draw from goes now.

`patchwork_tier_17` on Metal with three band threads, without a pace, 240 frames, the middle one of six runs in turns on an Apple M3 Pro, with the repairs up to section 9.r8-frame-8:

| A frame | `main` | before | now | now against before |
|---|---|---|---|---|
| Instructions of all threads | 333.8 M | 57.2 M | 44.4 M | 1.29 times less |
| Instructions of the render thread | 71.4 M | 15.0 M | 10.3 M | 1.45 times less |
| Time, the middle frame | 12.60 ms | 2.25 ms | 2.19 ms | the same |
| Time, 95 of 100 frames within | 18.93 ms | 8.12 ms | 4.39 ms | 1.85 times less |
| Time, 99 of 100 frames within | 21.65 ms | 11.68 ms | 6.67 ms | 1.75 times less |
| Time, the worst frame | 24.89 ms | 14.05 ms | 7.39 ms | 1.90 times less |

Tests: `what_is_clipped_at_the_edge_of_a_scrolled_list_costs_nothing`, `many_things_over_a_scrolled_list_are_in_the_way_only_where_they_are`, `many_rectangles_are_held_by_few`, `many_things_that_change_beside_a_scrolled_list_do_not_have_it_drawn`, `many_changes_are_held_by_one_rectangle_in_each_part`,
`a_card_with_many_tiles_is_drawn_whole_three_times_at_most`, `a_card_that_changes_whenever_it_has_a_surface_is_kept_less_and_less_often` and `a_surface_that_is_in_use_does_not_go_for_another_one`.

### 9.r8-frame-2 Child visuals that pass each other are drawn again where they cover each other

Another order of the children of a visual changes the picture only where a child covers one that it was under before, or the other way. The fewest children that explain the new order (section 9.136) were drawn again whole, with
everything under them: two cards that swap places drew both cards, though they may not touch.

The new order gives the pairs that are painted the other way round (`ChildOrder::passed`): for each child that moved, those between its old place and its new one. The update pass, which knows where each child is, adds what the
two of a pair both cover. Where that is nothing, nothing is drawn. Where more than 1,024 children would have to be looked at (a long list that is sorted anew), or drawing items lie between the children, the
children that moved are drawn again as before. Under a backdrop the whole of both is added, since it reads beyond its bounds.

Tests: `what_two_child_visuals_that_change_places_do_not_both_cover_is_not_drawn_again`; `the_pairs_that_passed_each_other_are_those_in_the_other_order` compares the pairs with a search through all of them on 2,000 random changes.

### 9.r8-frame-3 What nobody sees is not drawn, and an animation without an end rests there

An animation of the compositor that repeats for ever asked for a tick of the render thread 60 times a second also when its visual, or one above it, was hidden. Nothing was drawn, but the thread never slept. Below a visual with an
opacity of 0 the frame was drawn as well, with nothing new in it. The animations of styles were repaired before (section 9.132).

It rests now, as a paused one does: it gets each tick that comes for another reason, and none is asked for on its behalf. Whether nobody sees it is asked only after a tick that drew nothing, so an animation that is seen costs no way
up the tree. What shows it again is a batch, which brings a tick, or another animation, after which one more tick is asked for. Its value is that of its time, so it is where it would have been. It goes on where something can still see
the value: another animation reads it, a visual elsewhere follows the visual, or a visual surface shows it. Only an animation without an end rests: one with an end tells the application when it is over.

What changes in or below a visual that is hidden or transparent is not a place to be drawn again now. The visual is drawn again when it is shown or hidden: the update pass keeps whether it showed something when it was there last.

An animation of the opacity or of the visibility says at each of its steps that what is below may be seen from now on, and one more tick is asked for. It does not say so where a visual above hides it all the same, and rests there as any other.

An element outside of the view of a scroller is not hidden as far as this goes, since its own animation may bring it into view, nor is one that has the opacity of 0 itself.

Tests: `an_animation_without_an_end_needs_no_ticks_while_nobody_sees_it`, `what_shows_an_element_goes_on_by_itself_and_wakes_what_rests_below_it`, `an_element_that_is_seen_again_shows_the_time_that_has_passed`,
`what_fades_or_blinks_below_something_hidden_rests`, `an_animation_with_an_end_ends_on_time_where_nobody_sees_it` and `what_changes_below_a_visual_that_shows_nothing_is_not_drawn_again`.

### 9.r8-frame-4 What an application draws is not kept in a surface

A drawing of an application (`ICustomDrawOperation`) may show another picture in each frame and at each place, and says nothing. It was drawn into a surface with all that is around it, and stood still there; on `main` as well. The
same was repaired for pixels that are moved (section 9.152). A part of the page with such a drawing is divided now (section 9.155), as one with a backdrop is: what is beside the drawing can still be kept.

Tests: `what_an_application_draws_by_itself_is_not_kept`, and `what_an_application_draws_beside_visuals_kept_in_surfaces_shows_its_place_in_any_history`, which changes random trees and compares each picture with one that keeps
nothing.

### 9.r8-frame-5 An operation and a batch make no lock of the system

A frame makes three or four operations of the dispatcher and one batch of the compositor, and each of them had a `Mutex` and a `Condvar`, the batch three of both, so that another thread can wait for them. Next to nobody does. On
macOS both are objects of the system: each is an allocation and two calls when it is first used, and two more and the end of the allocation when it is dropped. `main` does the same.

What they hold is an `Awaited` now (`threading/awaited.rs`): the state behind a word that is locked for a moment, made of nothing but that word on every system, and a note that a thread waits. Threads that wait do so at one place of the
process. Who changes a state that nobody waits for does not go there; who waits and is woken for another state looks at its own and waits on. On Linux and Windows, where a lock was a word already, this changes nothing that can
be measured.

The queue of the animation frames that are asked for keeps its room from one frame to the next as well.

The numbers are with those of the next section.

No wake-up is lost, and the two locks never hold each other up, in whatever order the steps of who waits and who tells come: this is proved in `formal/FerroLean/Src/FerroUIBase/AwaitedState.lean`, with the order in which one would be lost if
who tells did not take the lock of the place where threads wait.

Tests: `who_waits_is_woken_for_the_state_it_waits_for`, `a_wait_ends_with_its_limit`, `nobody_sleeps_through_what_is_told`, and the tests of the dispatcher that wait for an operation from another thread.

### 9.r8-frame-6 What is drawn again where nothing moves has the place it had

A visual without a composition visual is drawn by the nearest one above it that has one. Which one that is, and where in it, is found with a walk up the tree, once for the visuals of a frame that have the same parent (section 9.135), and
whether it is far outside of a clip is asked of the clip around it (section 9.129). Both answers were forgotten at the end of each frame, as they hold on to visuals. A window where nothing moves and one element is drawn again
in each frame (a caret, a bar of progress, a cell that changes its colour) made the same walk each time.

The last place is known in the next frame now, without holding a visual. It counts for as long as nothing moved and no visual came, went or got a composition visual, which two numbers say, as within a frame. The rectangle around the clip
that was asked for last is kept too, for one use only: what reaches into it is near enough to be drawn. That is right wherever the clip is by now; what seems to be outside is still decided with the clip itself.

Instructions of the UI thread in a frame, millions, with the repairs of this section and the one before:

| Scene | `main` | before | now | now against before |
|---|---|---|---|---|
| `pile` | 0.054 | 0.049 | 0.037 | 1.32 times less |
| `wall` with the clock | 0.106 | 0.083 | 0.071 | 1.17 times less |
| `wall` | 0.104 | 0.086 | 0.078 | 1.10 times less |
| `wall` with the pointer | 0.132 | 0.096 | 0.087 | 1.10 times less |
| `list` | 0.136 | 0.098 | 0.089 | 1.10 times less |
| `grow` | 0.117 | 0.096 | 0.088 | 1.09 times less |

Test: `what_is_drawn_again_where_nothing_moved_is_not_looked_for_again` counts the walks.

### 9.r8-frame-7 A surface holds what it was drawn from, and nothing that comes from outside

A picture that is kept is right for as long as everything it was drawn from is the same. Four things were not asked for, and `main` has all four faults. The clip is a fifth, which could be seen only when the fourth was
repaired.

**What is behind.** A backdrop shows what is behind it: the blur of a sheet of acrylic, a backdrop effect, a brush that lets the desktop through. While a part is drawn into a surface of its own nothing is behind it, so its backdrop is empty,
and it stayed empty for as long as the surface was used. A visual with a backdrop effect got no surface; one that had the backdrop as a brush did, in a fill, a pen, a mask, a shadow or anywhere below. `main` keeps a part after eight
frames in a row that draw it, which a sheet that opens seldom reaches, and so showed it seldom.

There is no list of such brushes. All of them are drawn by one function, and that one says so (`note_shows_what_is_behind`); the two materials that take away what is behind them say it as well. Whoever draws a part to keep it reads
the number before and after. A part that is only walked is known in the same way, with everything above it. One that was cut away in every frame until its surface is made is found there, and the surface is not used. A new kind of
brush has nothing to declare.

**The scale and the origin.** The layer of a `BitmapCache` was drawn again as a whole when it needed another number of pixels. A window that is turned or goes to another screen can need the same number at another scale (1280 x 960 at
1 and 1024 x 768 at 1.25), and content that grows on one side and shrinks on the other has the same size at another place. The layer then kept what it had, and only what changed besides was drawn into it, at the new scale and place.
The scale is part of the layer now, as its pixels are, and another origin draws all of it again.

**What the root shows itself.** A visual with a `BitmapCache` that got another background kept its old one: the visual itself is dirty then, and its place was added to what the window draws again, but nothing to what its layer draws
again. The same with a child that left while the root moved. The layer is drawn again now for a change of the content of its root, and for places of its root that the frame would have lost; a root that only moves keeps it.

**The pixels.** A kept surface was made as if its visual stood on a whole pixel, and drawn wherever the visual was. Between two pixels, which every place can be at a scale of 1.25 and where a slide may end at any scale, its texts and
edges were drawn from two pixels each: up to 120 steps of 255 beside the picture that is drawn directly, for as long as the visual rested there. The surface has the pixels of the window now, at the place its visual has when it is made,
and is exact at every place that is whole pixels away. A visual that moves is still drawn from it between the pixels, since nobody sees that in something that is elsewhere in the next frame, and nothing of what such a card saves is
lost. When it has been at one place for 100 ms, it is drawn once more, exactly. The render loop sleeps after that frame, not before.

What the other things that are kept ask after a change of the scale: the target draws its whole frame and forgets what it wanted to move; a kept surface compares its scale, bounds, options and context.

**The clip.** The clip of a visual to its bounds was put around its surface. Between two pixels, a clip cuts a picture in another way than it cuts the shapes in it: with Ganesh a tile that begins where the clip does lost its first
row of pixels, 109 of them in the scene of the test. That clip is in the surface now, where it cuts what it cuts in the window, and the surface is drawn without it. Another size makes a new surface only where the clip is less than a
pixel from what is shown.

Tests: `what_shows_what_is_behind_it_is_not_kept` (four ways to draw a backdrop), `what_shows_what_is_behind_it_out_of_view_is_not_kept`,
`a_bitmap_cache_is_rendered_again_for_another_scale_or_origin_of_the_same_pixels`, `a_bitmap_cache_is_rendered_again_for_a_change_of_its_root`,
`what_is_kept_is_drawn_on_the_pixels_of_the_window_where_it_rests`, `what_is_kept_and_moves_by_whole_pixels_keeps_its_surface`, `what_is_kept_is_clipped_in_its_surface`. The first check that asks for the picture alone is `window_histories` (software Skia, Ganesh and Graphite on Metal): a window with a wallpaper in a
`BitmapCache`, a sheet of acrylic, a scrolled part and texts goes through random steps (size, scale, both in one batch or in two, parts hidden and shown, opened, faded in and slid, notes that come and go, still frames, frames that draw everything
again, with a render loop that sleeps when nobody wants a tick), and shows after each the picture of a new window in the same state, 300 courses of ten steps each on each of the three
without a difference before the clip was moved into the surface, and the 60 of them that the test goes through each time after it.

**What is left.** **The row of pixels at the edge of a clip that is between two pixels, with Ganesh.** Ganesh asks each shape whether the clip cuts it (`RawElement::contains` in its `ClipStack.cpp`, with the exact rectangles of both) and leaves the clip
out if not. A tile that begins at the edge then covers a part of the row there. A shape that is cut is cut at whole pixels, and the row is gone. So it is there or not by what else is cut from the shape: with a part of the window that is
drawn again, 30 pixels of the row are lost when notes come to a sheet over the end of the tile. `main` loses the same 30, with surfaces and without them, and none when the whole window is drawn anew. The other way is a list that is kept
below the clip of its viewport: its picture is one shape, and is cut. A surface cannot repair that, since the list moves and the clip does not. Rounding each clip to whole pixels would make all of it the same, and take the row from every shape that has it today. Graphite and the software renderer cut the row always, so nothing is lost there. The window test has five
histories for it, with the exact number of pixels that differ by more than 2 steps, and fails when one of them gets worse or better.

What a scrolled list loses, for whoever draws one: a list of rows with four tiles each, below a clip that is between two pixels, at a scale of 1.25. Eleven histories of scrolling and resting; at the end of eight the list rests
between the pixels, of three on whole ones. The pixels that differ by more than 2 steps of 255 from a new window in the same state:

| Apple M1, Metal, 1.25 | `main` without kept surfaces | `main` | This |
|---|---:|---:|---:|
| Ganesh, the rows begin at the edge of the clip | 0 | 9,224 to 9,540 | 91 after a long scroll, else 0 |
| Ganesh, the rows begin half a pixel inside | 0 | 10,017 to 10,223 | 0 |
| Graphite, the rows begin at the edge of the clip | 0 | 9,241 to 9,465 | 0 |
| Graphite, the rows begin half a pixel inside | 0 | 9,996 to 10,092 | 0 |

`main` is `681fbd457e`, and its second column has the pictures at the end of the eight that rest between the pixels; at the end of the other three it is right. The other two columns are of every step of all eleven. In memory there is
no difference in any of them. With `FERROUI_KEPT_SURFACE=off` a program can have the first column at the price of drawing the list in each frame. Ending the picture at the last whole pixel and drawing the row at the edge beside it would walk the list a second time in each frame, and would not bring the row: a clip
around that row is joined with the clip of the viewport, and cuts the tile as the part that is drawn again does above.

In memory, corners are drawn again with other bytes at their edges when a part of the window is drawn again: a frame with a backdrop in what it draws again is one rectangle around all of it, and Skia rounds a
curved edge by the clip around the shape. The scene of the test has square corners there, and every other pixel counts; on the GPU they are round.

### 9.r8-frame-8 The bands go to the GPU at once while it is behind

The bands of a frame are inserted by threads after its flush, and the flush of the next frame sends them. Sending them when that frame begins costs a command buffer of its own, and gives the GPU the time the frame takes to be recorded.
`main` always sends them then. The state before this section did so where the frame before took 4 ms or more to be recorded: short frames have less to gain. That holds only where the GPU has nothing to do. Where it is what the
frames wait for, everything it gets later is waited for longer, however short the recording was.

The question at the beginning of a frame is now whether the frame before took long, or whether the GPU is behind:

- It is behind while work that was flushed before is not finished. The context is asked, without waiting for it.
- It is also behind when the window took the frame before only 0.3 ms or more after its flush, where its device waits for nothing but the GPU (`note_frame_taken`). The work is finished by then, and the question comes too late.

A window that is ahead of the display waits too, for its next texture. The GPU is done then, and no command buffer is added.

Measured on 25 December 2026 on an Apple M3 Pro (Metal, three bands, 240 frames, the middle of six runs in turns without a pace and of three at 60 Hz). "Before" is the state before the saving of command buffers, "by time" the
saving where the frame before took 4 ms:

| | `main` | Before | By time | With the GPU |
|---|---:|---:|---:|---:|
| `gauntlet`, no pace: time of a frame, ms | 15.51 | 10.61 | 12.07 | 10.28 |
| `gauntlet`, no pace: 95 of 100 frames within, ms | 21.97 | 15.14 | 18.33 | 14.77 |
| `patchwork`, no pace: time of a frame, ms | 12.78 | 2.99 | 4.13 | 3.11 |
| `patchwork`, no pace: 95 of 100 frames within, ms | 18.93 | 8.12 | 9.83 | 7.89 |
| `rows`, no pace: time of a frame, ms | 38.12 | 2.43 | 2.76 | 2.57 |
| `cards`, no pace: time of a frame, ms | 28.88 | 4.76 | 6.73 | 4.67 |
| `gauntlet`, 60 Hz: command buffers a frame | 1.87 | 2.00 | 1.63 | 1.62 |
| `patchwork`, 60 Hz: command buffers a frame | 1.87 | 2.17 | 1.13 | 1.13 |
| `rows`, 60 Hz: command buffers a frame | 1.02 | 2.00 | 1.00 | 1.00 |
| `cards`, 60 Hz: command buffers a drawn frame | 1.00 | 2.00 | 1.12 | 1.12 |

Without a pace a frame waits for the GPU as long as before the saving (`gauntlet` 4.11 ms, 4.15 before, 6.04 by time), and has as many command buffers as then. The differences of `patchwork` and `rows` to the column "before" are
within the runs (2.75 to 3.31 against 2.93 to 3.25, 2.19 to 3.27 against 2.25 to 2.60). At 60 Hz the question adds no command buffer in any of the four. `cards` has more than `main` there: about one
frame in eight takes 4 ms or more to be recorded (calculated from the command buffers), and its bands are sent first for that reason, as before this section. `main` draws 34 frames a second in that scene, and this 60.

Tried and not taken: one command buffer for each picture. The copy of a finished frame to the window and its bands went in one buffer, before the next frame was recorded ("first shown"). A second form also sent the bands
of a frame that was not ready yet ("both"). Middle of four runs in turns without a pace; the last row is from three runs at 60 Hz, 744 pictures:

| | `main` | Now | First shown | Both |
|---|---:|---:|---:|---:|
| `gauntlet`, no pace: time of a frame, ms | 14.62 | 9.71 | 12.84 | 10.76 |
| `patchwork`, no pace: time of a frame, ms | 12.43 | 2.54 | 3.28 | 2.54 |
| `cards`, no pace: time of a frame, ms | 28.13 | 4.56 | 5.80 | 4.72 |
| `gauntlet`, no pace: command buffers a frame | 2.80 | 2.91 | 2.00 | 2.45 |
| `patchwork`, no pace: command buffers a frame | 2.47 | 2.99 | 2.00 | 2.45 |
| `cards`, no pace: command buffers a frame | 1.88 | 2.54 | 2.00 | 2.24 |
| `gauntlet`, 60 Hz: pictures on the display three refreshes or more after their recording began | 26 % | 12 % | 36 % | 6 % |

One of the command buffers of each frame without a pace is that of the benchmark, which waits for the GPU with it. With "first shown" the GPU begins later, and
without a pace the frames wait for it. "Both" is not as clear: in three more runs `gauntlet` took the same time (10.34 ms now, 10.20 with both), but 95 of 100 frames within 15.4 ms and not 14.4 (in the four runs 16.7 and 14.6).

All bands of a frame are often ready when the next one begins: without a pace in 96 % of the frames of `patchwork` and 56 % of those of `gauntlet` and `cards`, at 60 Hz in all of them (three traced runs each). "Both" has 2.45 command
buffers in `patchwork` all the same, because in 44 to 46 % of the ticks the frame is drawn before the window is asked for its surface (`layer_to_draw_ahead`, for batches that miss frames of the display), and without the surface the
frame before cannot be copied. At 60 Hz it has more than now since it sends bands early in those ticks without asking whether the GPU is behind.

Test: `the_bands_go_to_the_gpu_at_once_while_it_is_behind` counts the command buffers of a frame: one after waiting for the display, two after waiting for the frame, two while the GPU is held back.

### 9.r8-themes-5 The items of a menu are made when somebody first reads them

A theme gives every text control a context menu as a resource, so the first text box of a window made each item of it with its bindings, for a menu that few people open. The items wait for their first reader now
(`docs/xaml-themes.md`, 2.7). That is a property of the class, which `MenuFlyout` has, and not a list of menus.

The first opening then does what the start did before, and at first it cost 1.04 to 1.08 times as much as before. Four repairs took that back. None of them knows a menu, so templates and resources gain as well:

- **The error of a broken path.** An item is made before it has a parent, so most of its bindings find no source at first. Each wrote the description of its path and of the place in it. The expression keeps the message and the
  node now, and writes the texts when somebody asks for the error (`UntypedBindingExpressionBase::error`).
- **The path of a binding** is built in one block instead of two (`CompiledBindingPathBuilder::build`).
- **Static resources and what deferred content captures.** The context asked itself for its services, each in a block of its own, and put every parent into a box to see whether it has resources. It asks its parents directly now
  (`Surroundings::parents`).
- **Compiled bindings** of deferred content are described in the binding that the extension would provide, instead of in the extension, through casts, and copied from there. The header of a menu item, a dynamic resource of a property
  of any type, is bound with one call like the others.

Instructions, Apple M3 Pro, profile `dist`, one control of every kind, the lowest of the runs in turns. The state before the menus is an earlier one of all work, so what other sections gave in between is in these factors:

| Case | Before the menus | Now | Factor | Blocks, before | Blocks, now | Original, now | Factor to the original |
|---|---:|---:|---|---:|---:|---:|---|
| First window, Fluent | 14,173,240 | 11,939,705 | 1.187x | 15,911 | 12,537 | 12,810,132 | 1.073x |
| First window, Simple | 9,520,164 | 7,825,376 | 1.217x | 10,696 | 8,064 | 8,314,680 | 1.063x |
| First window, WinUI | 18,321,689 | 15,964,323 | 1.148x | 19,310 | 16,509 | 17,577,150 | 1.101x |
| Second window, Fluent | 6,608,108 | 6,188,898 | 1.068x | 6,052 | 5,613 | 8,049,453 | 1.301x |
| Second window, Simple | 5,080,011 | 4,784,933 | 1.062x | 4,715 | 4,397 | 6,048,077 | 1.264x |
| Second window, WinUI | 8,696,219 | 7,621,576 | 1.141x | 7,752 | 6,695 | 10,516,960 | 1.380x |
| First opening of the menu of a text box, Fluent | 4,648,220 | 4,430,479 | 1.049x | 4,871 | 4,785 | | |
| First opening of the menu of a text box, Simple | 3,393,493 | 3,291,803 | 1.031x | 3,528 | 3,556 | | |
| First opening of the menu of a text box, WinUI | 10,600,841 | 9,979,147 | 1.062x | 10,018 | 9,808 | | |

What the four repairs gave alone, against the state with the menus and without them:

| Case | Before | Now | Factor |
|---|---:|---:|---|
| First window, Fluent | 12,750,916 | 11,939,705 | 1.068x |
| First window, Simple | 8,354,222 | 7,825,376 | 1.068x |
| First window, WinUI | 17,570,743 | 15,964,323 | 1.101x |
| Second window, Fluent | 6,614,073 | 6,188,898 | 1.069x |
| Second window, Simple | 5,069,494 | 4,784,933 | 1.059x |
| Second window, WinUI | 8,688,547 | 7,621,576 | 1.140x |
| A value by a binding | 4,958 | 4,931 | 1.005x |

**What is worse.** The first opening makes more bytes than before, and in Simple 28 blocks more:

| Bytes made | First opening, before | First opening, now | First window and first opening, before | First window and first opening, now |
|---|---:|---:|---:|---:|
| Fluent | 461,145 | 475,028 | 2,123,411 | 1,902,838 |
| Simple | 333,993 | 351,744 | 1,418,473 | 1,250,683 |
| WinUI | 931,146 | 977,986 | 2,945,476 | 2,845,882 |

It is work that moved: the opening makes the items and their bindings, which the window made before, with the same statements. The menu of a text box, read from the resources and filled, makes less in total than when it was built at once:

| The menu of a text box alone | Instructions, before | Now: the menu | Now: its items | Bytes, before | Now: the menu | Now: its items | Blocks, before | Now |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Fluent | 351,255 | 25,171 | 303,600 | 37,717 | 2,992 | 34,622 | 451 | 421 |
| WinUI | 1,071,796 | 111,150 | 799,797 | 113,071 | 17,600 | 89,495 | 1,316 | 1,128 |

The columns of the items are what the first opening makes and the window does not make any more.

The engine of the original gains from all of this too, because the themes, the bindings and the markup are the same for both. The second window, which has its theme already, is the least that the first can reach.

**What hello world has left.** The repairs above first made hello world a page larger. It is 16 bytes smaller now than before them: a static resource has one look-up, what a context keeps for dynamic resources are fields of their types
instead of values of any type that a closure makes, and a static resource that waits for its element is kept as a key and a type. Bytes, macOS arm64, `dist`, without Skia, stripped:

| | With a theme, before | Now | Without a theme, before | Now |
|---|---:|---:|---:|---:|
| The file | 9,128,744 | 9,128,728 | 8,945,736 | 8,945,720 |
| Code and texts, left in the last page | 9,148 | 8,004 | 5,348 | 3,060 |
| Constants with pointers, left | 13,112 | 13,240 | 616 | 688 |
| Data, left | 8,520 | 8,568 | 9,088 | 9,136 |
| The list of the starts of functions (functions) | 39,567 (26,948) | 39,549 (26,939) | 38,693 (26,234) | 38,682 (26,230) |
| The places of pointers | 23,662 | 23,661 | 23,151 | 23,150 |

The first three are free until their page of 16,384 bytes is full, and then the file grows by the whole page. The last two are exact, in steps of 8: a function costs one byte, or two from 128 bytes on, and each separate group of pointers in the
data about two to four. A closure behind `dyn Fn` and a value behind `dyn Any` therefore cost in all of them, and a plain field in none.

A first form of the one look-up had the size and made fewer blocks, and still cost instructions: up to 0.65 % in the second window of WinUI and 0.56 % in the first menu. It asked every parent of the place for its class again, twice for each resource, and took
a handle of each. An entry of the parent stack keeps what it is now, and the walk says what it looks for, so that it passes over the elements of a template that have no resources. Against the state before the repair of the size, instructions
(least of six turns, of three for the menus) and blocks:

| | Fluent | Simple | WinUI |
|---|---:|---:|---:|
| First window | 11,910,560 to 11,766,559 (1.012x) | 7,830,532 to 7,802,163 (1.004x) | 15,981,721 to 15,805,538 (1.011x) |
| its blocks | 12,542 to 12,239 | 8,064 to 7,962 | 16,516 to 16,080 |
| Second window | 6,179,205 to 6,138,871 (1.007x) | 4,788,736 to 4,768,257 (1.004x) | 7,620,210 to 7,602,647 (1.002x) |
| The first menu | 4,433,413 to 4,417,728 (1.004x) | 3,288,429 to 3,281,000 (1.002x) | 9,967,372 to 9,956,653 (1.001x) |

The signature of a program contains the name of its file. States that are compared are stripped under one name, or names of other lengths make a difference of 8 to 32 bytes.

### 9.r8-motion-14 Each thread numbers its own properties

A property has a number, and an object keeps the numbers of the values in its eight slots in 16 bits each. A property belongs to the thread that registers it, but one counter numbered those of the whole process. Each thread that uses controls registers
several hundred of its own, so a process in which a few hundred threads had done so had no numbers left below 65,535: on every later thread no value had a slot, and each went into an effective value with a block of its own. Such a process is a test program
with a thread for each test, or a benchmark that starts a thread for each operation. What a thread keeps for each property is a list by the number too, so it grew with what other threads had registered.

Each thread counts from the start now. All crates together declare about 3,700 properties, and registration asserts, in a build with debug assertions, that a thread stays below 65,535. The binding of .NET keeps the numbers once for a program, which the comment at the counter
says is sound as long as the library has one UI thread.

What was measured or tested before on a late thread ran without slots. That is so for most tests of `ferroui-base`, and for the operations that a benchmark process counts after `first_animation_of_type`, which starts a thread each time: they are counted again with a process
for each class.

Test: `a_new_thread_has_slots_however_many_properties_the_others_have` lets one thread pass the limit and asks the store of the next one for the slot.

### 9.r8-motion-6 Values of any type in a box: a comparison and a binding

Markup, resources, styles from markup, bindings of boxed values and a language binding hand values of any type to a property in a box.

**A binding of boxed values** (`UntypedRoutes.bind_untyped`) needed 51 to 64 instructions more between the source and the store than before the storage
types were shared (docs/binary-size.md, section 4.40), for each of the five kinds of value. A faster store hid it for four of them; only the brush was
slower than main, by 3.4 %. Three causes:

- The local value went to the store through a closure that another function called back, also where the box was there already. The box is an
  argument now; the closure is for a source that writes the value itself.
- The type of the value was asked three times, each time with a call for what the box stands for and one for the type: when the value was
  resolved, when it was validated, and when it was stored. The type of the box itself is asked once, which is that of the property for nearly every
  value. What comes out of the resolution is of the value type, so the validation is asked only where the property has one.
- A value that stands for another (an object of .NET, a member of an enumeration made from its number) was asked for the other one again for the
  copy. It is asked once.

The same function resolves the values of a binding with another priority and of a direct property.

**A comparison** (`BoxedCompare`) looked at the tables of operations of both values in a function that every type reached through a copy of its own.
The two tables are compared there first, and two values with one table, which are of one type, go on to the comparison of that type at once. Values with different tables are asked for their types, and a value that stands for another is asked for that one
last, in a function by itself. Before, it was asked first, which was one call more than main for two values of different types.

The first form of this had the comparison of the type as an entry in the table of operations. It took 19 instructions less for two equal numbers in a small program (27 instead of 46), and 8 bytes more in the table of each type that is ever put into a box: 6,720 bytes of constants
in the smallest program without a theme, which has 840 of them and 616 bytes left in that page. The function of each type hands its comparison along instead, as it did before.

| The smallest program, `dist`, stripped, bytes | Before | With the entry | Without it |
|---|---:|---:|---:|
| With a theme: the file | 9,128,760 | 9,112,264 | 9,112,248 |
| code | 7,326,000 | 7,313,916 | 7,319,328 |
| left in the page of the constants | 13,112 | 6,112 | 13,112 |
| Without a theme: the file | 8,945,752 | 8,945,752 | 8,945,736 |
| code | 7,229,604 | 7,218,072 | 7,223,220 |
| left in the page of the constants | 616 | 10,280, one page more | 616 |

"Before" is the state before this section and 9.r8-motion-8, the other two have both.

| Instructions, `dist`, Apple M3 Pro | Main | Before | This | Factor, main / this |
|---|---:|---:|---:|---:|
| Two equal numbers in boxes are compared | 75 | 48 | 46 | 1.63x |
| Two equal values that may be null | 80 | 62 | 60 | 1.33x |
| Values of two types | 70 | 76 | 70 | 1.00x |
| A local binding of boxed values: a number | 716 | 688 | 525 | 1.36x |
| an enumeration | 703 | 687 | 534 | 1.32x |
| a handle | 2,993 | 1,581 | 1,398 | 2.14x |
| a brush | 3,015 | 1,256 | 1,087 | 2.77x |
| a structure | 779 | 742 | 624 | 1.25x |

A small program that is the same for all states, a thousand elements in each case, three times, the least of the three. "This" is the state with this section, the two before it, section 9.r8-motion-8 and the numbers of the
properties for each thread (9.r8-motion-14), and nothing else; the other two columns are from earlier runs of the same program. Of the difference of a binding, 89 instructions are not of this section: so much less a change of a number takes by itself (467 before, 378 now).

| Instructions of one comparison in the gate (`BoxedCompare`), seven processes for each case | Main | Before | This | Factor, main / this |
|---|---:|---:|---:|---:|
| `equal` | 69.2 | 42.2 | 40.2 | 1.72x |
| `different` | 72.2 | 45.2 | 43.2 | 1.67x |
| `different_type` | 64.2 | 70.2 | 64.2 | 1.00x |
| `not_a_number` | 72.2 | 45.2 | 43.2 | 1.67x |
| `nullable` | 74.2 | 56.2 | 54.2 | 1.37x |

The number of instructions decides. `cargo test -p ferroui-base` has the tests: a value that stands
for another is asked once, each value is validated once, and a comparison that does not know the table finds the type.

### 9.r8-motion-8 A direct value has a raise of its own

A direct number that is set still took four instructions more than on main (section 9.r8-motion-4). All four belong to one question that main does not ask: whether a
selector asks for the property. Such a change is counted while it is told, so a value kept a register and a second question for the end of the telling, for every change of
every property.

The question is asked once now, and what is told while the count is held is told by a function of its own (`FerroObject::tell_tested_change`). A direct value is always the
one that holds and always a local one, so its setters no longer say so each time: `raise_direct_value_changed` is one function for all of them.

| Instructions, `dist`, Apple M3 Pro | Main | Section 5 | This | Factor, main / this |
|---|---:|---:|---:|---:|
| A direct number that is set | 74 | 78 | 73 | 1.01x |
| A change of a number (`Opacity`) | 559 | 381 | 378 | 1.48x |
| A change of a number that may be refused (`MinWidth`) | 518 | 355 | 352 | 1.47x |
| A change of a flag | 340 | 212 | 209 | 1.63x |
| A change of an object | 589 | 382 | 396 | 1.49x |

The same program and the same state as in section 9.r8-motion-6. A direct number of an object by itself is no longer above main. The change of an object has a comparison of two boxed values
in it: with the first form of that comparison it took 380.

### 9.r9-pixels-1 An element that only moves: its handles are read where they are, and a wrapping panel asks it less

When a panel gives its children other places and nothing else, two things were done for each child that no result depended on.

**Handles.** `OptionCell::get` takes the value out of the cell, clones it and puts it back, because the clone of a type it does not know may read the cell. For a handle that is counted (`Rc`, `Arc`, a weak one, a
reference to an object) the clone only raises a count, so there is nothing to protect it from: the empty cell that is written, the value that is read again before it is replaced, and the code that would drop it are work for
nothing. `OptionCell::handle` clones such a handle where it is. The types it takes are a closed list inside the crate (`CountedHandle`), so a type of a program never is one of them, and `get` stays what it was for every type.
The handles of a visual that layout and the renderer ask every element for use it: the presentation source for the layout scale, the composition visual, the drawing item, the child composition visual. Whether a visual that
moved has a composition visual or an item is asked without a clone. The other cells are read with `get` as before.

**The wrapping panel.** Its measure and its arrange each asked a child twice in one turn of the loop whether it is visible, and the arrange a third time after the child had its place. The answer matters for the spacing beside
the child alone. It is asked once in each loop now, and not at all where there is no spacing. Where a line ends it is asked again: the code of a program runs while the line is arranged, and can hide the child the next line
begins with.

| Instructions for a pass, `dist`, Apple M3 Pro, three runs in turns | Main | Before | This | Factor, main / this |
|---|---:|---:|---:|---:|
| `SizeChange.wrap`, 1,000 leaves | 1,209,578 | 1,218,389 | 1,155,017 | 1.05x |
| `Text.narrow_and_lay_out`, 2,000 labels | 653,155 | 660,725 | 629,289 | 1.04x |
| `PanelMeasureArrange.wrap`, 1,000 children | 1,691,437 | 1,613,882 | 1,533,972 | 1.10x |
| `PanelMeasureArrange.stack_vertical`, 1,000 children | 1,570,967 | 1,493,495 | 1,468,418 | 1.07x |
| `SizeChange.stretch_stack`, 1,000 leaves | 1,370,307 | 1,350,708 | 1,334,049 | 1.03x |

- The runs of a line lie within 0.02 % of each other, but for `PanelMeasureArrange.wrap` (0.5 %).
- The panels that do not wrap show what the handles give alone: 17 to 25 instructions for each child. The rest of the two wrapping lines is the panel.
- The code of the benchmark program is 1,984 bytes smaller.

Tests: `a_handle_is_cloned_where_it_is` and `the_handles_of_an_element_are_read_where_they_are` count the reads that take the value out; `a_value_whose_clone_reads_its_cell_finds_the_cell_empty` holds `get` to what it does for
every other type; `an_item_is_asked_whether_it_is_visible_only_for_the_spacing_beside_it` counts the questions of the panel, and `an_item_hidden_while_the_line_above_is_arranged_takes_no_spacing` hides a child from the arrange of
the line above.

### 9.r9-pixels-2 A code point of the basic plane is looked up in one way

The tables of Unicode are tries: an index that says where the values of 32 code points are, and the values. The original has two values for a lead surrogate (U+D800 to U+DBFF): at its place in the index that of the
code unit, which only a reader of UTF-16 asks for, and that of the code point in a section after the index. So `UnicodeTrie::get` compared every code point with the ends of this range first, and here nobody
ever asked for the code units: text is walked by code points. The 32 entries of the code points are at their own place now, laid there by the script that makes the tables and by `UnicodeTrieBuilder::freeze`. The size of
the tables is the same, and every code point has the value it had.

| Instructions, `dist`, Apple M1, three runs in turns | Main | Before | This | Factor, main / this |
|---|---:|---:|---:|---:|
| `UnicodeTrieBenchmark`, one table, code points of the basic plane | 73,760 | 65,568 | 49,181 | 1.50x |
| The same, code points of the other planes | 111,303 | 103,635 | 79,057 | 1.41x |
| `get_all_tries_per_codepoint`, basic plane | 155,695 | 167,986 | 147,501 | 1.06x |
| `get_all_tries_per_codepoint`, other planes | 276,667 | 277,770 | 238,067 | 1.16x |
| `ShapedBufferOps.shape_and_prime`, 2,048 characters | 1,193,675 | 1,189,275 | 1,138,083 | 1.05x |
| `ShapedBufferOps.shape_and_prime`, 512 characters | 301,971 | 300,030 | 287,239 | 1.05x |

`get_all_tries_per_codepoint` was the line that cost more than on main: it asks all tables for each code point.

Test: `every_code_point_has_the_value_of_the_original_and_the_bmp_is_looked_up_in_one_way` compares all code points of all tables with the way of the original, and that the entries are where every other one is.

### 9.r8-frame-9 A drawn item looks once at its clip

The items that visuals without a composition visual of their own draw lie in one list (section 9.42), and a walk over that list draws them. For each item the walk took the clip out of its cell and put it back up to five times: to see
whether the clip cuts others, for the items below it, for its corners, for the batches, and to push it. Without a surface that was some 48,000 instructions a frame for the 1,176 items of `transforms`, more than the smaller number of
changed places had given back, so the scene cost what it costs on `main`, and `list` 3 % more. Now the walk looks once, and knows the innermost clip that is pushed without a look at the list of them.

The render thread, instructions of a frame, Apple M3 Max, harness9, `main` at `71f1be7c4a`. The first two rows are five runs in turns, the others the middle of two:

| Scene, without a surface | `main` | before | now | `main` / now |
|---|---:|---:|---:|---:|
| `transforms` | 1,051,374 (1,051,317 to 1,051,441) | 1,056,618 (1,056,470 to 1,057,188) | 1,008,749 (1,008,703 to 1,013,039) | 1.04 |
| `list` | 118,339 (117,863 to 118,414) | 121,928 (121,903 to 121,931) | 117,361 (116,892 to 117,389) | 1.01 |
| `cards` | 12,774,170 | 10,258,070 | 9,739,820 | 1.31 |
| `moves` | 20,356,399 | 15,068,700 | 14,366,947 | 1.42 |
| `rows` | 90,330,031 | 49,737,592 | 47,124,886 | 1.92 |
| patchwork, tier 17 | 34,459,190 | 21,087,084 | 20,028,936 | 1.72 |
| gauntlet, tier 16 | 33,021,143 | 23,855,661 | 23,340,496 | 1.41 |

Of all 23 scenes 22 fell, by 0.2 to 5.3 %, and `wall` with the clock is level. With Metal, where the work of Skia is by far the larger part, all are level (0.5 % to either side; the smallest ones differ by the number of frames that were drawn),
with the same render passes and command buffers. The smallest program has the same size with a theme and without one, with 128 bytes more of code.

No test of its own: what is drawn is the same, and `transforms` and `list` of the frame benchmarks count it.

### 9.r8-frame-10 What the first frames of patchwork hold on the GPU

In a run of 240 frames without a pace, what the GPU held late in the run was 77.5 MB on `main` and 81.5 MB on the branch. The difference is a number of buffers of 1 MB that the first nine frames draw with, before anything is kept in a
surface: 31 to 35 are made on the branch, 111 to 119 on `main` in the whole run. Both sides give back every 120 frames what was not used for 1.5 s. A run without a pace ends sooner on the side that is faster, so "late in the run" is another moment
on each side: on the branch the run is over before the second time something is given back. At 60 Hz all sides are at the same frame at the same time. Megabytes held on the GPU after the first texture of the window was made, patchwork at tier 17,
M3 with Metal, harness9, middle of three runs in turns (lowest to highest):

| after | 0.5 s | 1.0 s | 1.5 s | 2.0 s | 2.5 s | 3.0 s | 3.5 s | 4.0 s | 4.5 s | 5.0 s | 5.5 s | most |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| main | 110 | 110 | 109 | 109 | 109 | 120 | 89 | 94 | 96 | 96 | 83 | 119 to 120 |
| branch | 98 (80 to 98) | 99 (81 to 99) | 99 (81 to 99) | 99 (81 to 99) | 99 (82 to 99) | 66 (51 to 66) | 66 (51 to 66) | 66 (51 to 66) | 66 (51 to 66) | 65 (50 to 65) | 65 (50 to 65) | 82 to 99 |
| main / branch | 1.12 | 1.11 | 1.10 | 1.10 | 1.10 | 1.82 | 1.35 | 1.42 | 1.45 | 1.48 | 1.28 | |

At no moment does the highest run of the branch reach the lowest of `main`. Nothing was changed for this.

### 9.r9-pixels-3 A clip that does not wait is a saved state and no more

A context holds a clip back until a draw touches it only where a frame is recorded for layers or drawn on the GPU. A context with one canvas that is given everything at once (a bitmap, the CPU renderer) saves the canvas for
every clip. Its stack was the same as that of the clips that wait: a level of 192 bytes for every push, and a walk over the canvases that said they all have it. That cost about 95 instructions for every clip, for a transform and
one bit. The clips that wait and the saved states are two stacks now. That needs no order between them: a state is saved after every clip is applied, and no clip waits over a state, so all the clips are below all the states.
`needed`, `apply` and `pixels` go over clips alone.

Two more costs of a plain drawing went with it:

- A rectangle without shadows asked its shadows whether one of them is inset.
- Every draw with a gradient, a picture or dashes took a paint from the cache of its thread and gave it back. The context keeps one for them, as it does for solid fills and strokes.

| Instructions of `SkiaDrawing`, `dist`, Apple M3 Pro, five runs in turns | Main | Before | This | Factor, main / this |
|---|---:|---:|---:|---:|
| `clipped_visuals` | 591,088 | 620,016 | 590,954 | 1.00x |
| `images_gradients_and_dashes` | 543,654 | 553,021 | 536,569 | 1.01x |
| `rounded_rectangles` | 738,861 | 712,629 | 690,269 | 1.07x |
| `solid_fills_and_strokes` | 389,254 | 327,508 | 320,012 | 1.22x |

The runs of a line lie within 0.1 % of each other. The first two lines were the ones that cost more than on main.

Tests: `a_state_is_over_the_clips_and_leaves_them_as_they_were` holds the order of the two stacks, `a_saved_state_is_its_transform_and_no_more` the size of a state, and
`gradients_and_dashes_are_drawn_with_one_paint_of_the_context` counts the paints that are taken from the cache of the thread.

### 9.r9-pixels-4 A typed binding is one shared core that asks nothing it knows

A typed binding (`TypedBindingExpression<TSource, TValue>`) carries a value from a property of one type to a property of one type without a box. For the size of a program its code had been divided: the parts that know the types
were compiled for each pair, the parts that do not were a controller that every pair shares. For each value they called each other through a table up to six times, and the controller asked for a new handle of the expression, of the
source and of the target where the caller had them.

Now all of the binding is one type that is compiled once, `TypedBindingCore`. What differs by the types belongs to the property and is asked of it: read the source into the place of the value, write the value of the target into the
source, copy the value out, box it, drop it. The place holds a value of up to three words as it is (numbers, strings, handles) and a larger one in one box that every later value uses again. What the binding listens with has a direct
handle of the core.

A getter may tell of a change of its own property while it is read, and may read the binding again. The value goes into its place after the getter has returned, and the one before is dropped after the place is free.

Tests: `a_typed_binding_gives_the_accessors_the_handle_it_has` counts the handles that are made for a value, `a_getter_may_tell_of_a_change_and_ask_the_binding` does what its name says, and
`a_held_value_is_in_place_or_in_one_box` counts what is dropped.

| Instructions, `dist`, Apple M3 Pro, five runs in turns, the whole case | Main | Before | This | Factor, main / this |
|---|---:|---:|---:|---:|
| `TypedBindingValues.produce_typed_one_way` | 107,191 | 112,447 | 89,355 | 1.20x |
| `TypedBindingValues.produce_typed_two_way` | 235,344 | 289,819 | 225,373 | 1.04x |
| `TypedBindingValues.typed_source_comes_and_goes` | 494,581 | 501,019 | 450,710 | 1.10x |
| `TypedBindingSetup.setup_typed_one_way` | 736,317 | 585,570 | 550,968 | 1.34x |
| `TypedBindingSetup.setup_typed_two_way` | 741,263 | 622,566 | 636,960 | 1.16x |

The setup of a two way binding costs 2 % more than before this change. It still costs less than on main.

### 9.r9-pixels-5 A binding asks once what a value is, and for a culture only where it converts

A compiled binding, or one with a path, takes a value through a few questions: is it the marker of no value, the one that says to do nothing, null, or of the type of the target. Each of them read the type of the value again, five
times for a value that is of the right type from the start, and the conversion that gives such a value back as it is came after the culture of the binding had been read: the rare settings, the preview settings of the target and a
copy of the culture of the thread.

The value has a `ValueKind` now that is found once and again only where a converter, a format or a replacement gives another value. A value of the type of the target is passed on before the culture is read, on the way to the
target and on the way back. The values for null and for a failure are read when there is null or a failure.

Test: `a_value_of_the_type_of_the_target_asks_for_no_culture` counts the cultures that are read, for both ways and for values that are converted.

| Instructions, `dist`, Apple M3 Pro, five runs in turns, the whole case | Main | Before | This | Factor, main / this |
|---|---:|---:|---:|---:|
| `TypedBindingValues.produce_compiled_binding_one_way` | 233,755 | 243,136 | 207,753 | 1.13x |
| `TypedBindingValues.produce_compiled_binding_two_way` | 750,832 | 784,890 | 694,651 | 1.08x |
| `TypedBindingValues.compiled_binding_source_comes_and_goes` | 1,250,225 | 1,068,082 | 1,042,041 | 1.20x |
| `TypedBindingValues.produce_reflection_one_way` | 404,798 | 369,518 | 329,520 | 1.23x |
| `TypedBindingValues.produce_reflection_two_way` | 1,198,575 | 1,164,576 | 1,060,282 | 1.13x |
| `BindingValues.produce_data_context_property_binding_value_one_way` | 24,918 | 23,685 | 23,289 | 1.07x |
| `BindingValues.produce_data_context_property_binding_value_two_way` | 702,236 | 698,886 | 634,187 | 1.11x |
| `TemplateBindingValues.produce_template_binding_value_one_way` | 386,996 | 380,929 | 376,788 | 1.03x |
| `TemplateBindingValues.produce_template_binding_value_two_way` | 1,166,648 | 1,245,542 | 1,237,293 | 0.94x |
| `TypedBindingSetup.setup_compiled_binding_one_way` | 1,634,915 | 1,549,680 | 1,500,407 | 1.09x |
| `TypedBindingSetup.setup_compiled_binding_two_way` | 1,773,307 | 1,703,688 | 1,654,384 | 1.07x |
| `TypedBindingSetup.setup_reflection_one_way` | 2,463,933 | 2,333,906 | 2,287,021 | 1.08x |
| `TypedBindingSetup.setup_reflection_two_way` | 2,609,050 | 2,487,809 | 2,441,071 | 1.07x |

With this change a two way binding of a template still cost more than on main. Section 9.r9-pixels-8 has the part that was missing.

### 9.r8-controls-7 A subtree that leaves is not walked over for its scopes

An element keeps the number of the scope of styles above it, and forgets it where the styles above are others. The parent of a subtree that leaves its tree is none, so everything below was walked over to forget
its scope, and walked over again to be detached, where each forgets it for itself. The first walk is left out (`Leaving`, `styled_element.rs`): it was all that made an element without styles slower to take out than
with the engine of the original. Until each element is detached it still has the number of the place it leaves. No element answers with a number it keeps in that time, and none keeps another one (`Counts::first_kept`): who asks
meanwhile, a handler of the detach or a selector, has the hosts above it looked for, as in an element that keeps nothing. That holds for everything that leaves while
others do: a handler may take an element that is just leaving away once more.

An element may inherit from one that leaves and stay in the tree itself, as the content of a presenter that leaves alone. An element from which others than its logical children inherit, or did, is marked
(`StyledElement::others_inherit`). Those that inherit from it are looked at when it is detached, and forget their scope at the end if they still have one. All others, nearly every element, are not asked. A first form that
asked each of them cost as much as the walk it replaced.

A subtree that goes from one parent to another in one step (`set_parent`) is walked over as before.

| Instructions (M3), main / before / after | | | |
|---|---:|---:|---:|
| TextBlock leaves a tree | 3,938 | 2,771 | 2,726 |
| Border | 1,906 | 1,581 | 1,540 |
| StackPanel | 1,906 | 1,583 | 1,540 |
| ContentPresenter | 2,699 | 2,318 | 2,275 |
| Slider, three turns | 131,995 | 132,843 | 132,407 |
| Button leaves a window | 46,853 | 41,850 | 41,846 |
| TextBox leaves a window | 183,294 | 147,296 | 146,411 |
| a page of 1,000 leaves a window, each: Fluent | 40,133 | 32,598 | 32,538 |
| Simple | 26,313 | 20,749 | 20,827 |
| WinUI | 55,419 | 40,517 | 40,520 |
| a text leaves a pop-up | 9,475 | 7,867 | 7,893 |

All but the Slider are one run. In three turns, with the next step, the page in Simple is 0.2 % less than before and the text that leaves a pop-up 0.1 % more. The style engine of the original takes 2,731, 1,543, 1,545 and 1,544 for the first four. By itself the step is worth about 40 instructions for each element; the one after it stands on it.

Tests: `who_asks_for_the_styles_above_while_a_subtree_leaves_is_told_the_same` (random trees and handlers, beside the walk of before; what each element keeps is compared with what is above it after each step and in each
notification), `nobody_walks_over_a_subtree_that_leaves_to_have_its_scopes_forgotten`,
`what_inherits_from_a_subtree_that_left_does_not_keep_its_styles`, `what_inherits_from_an_element_that_leaves_twice_at_once_does_not_keep_its_styles`. `FERROUI_TEST_SEEDS=<times>` runs that many times as many
random histories as usual, and all of those that differ are told.

### 9.r8-controls-12 Two pieces of code that were larger than needed

- The children of a visual with Z indexes were put in order by a sort of their handles, which asked two visuals for their Z index in each comparison and was compiled for this one type. One number for each child has its Z index and
  its place, and those are sorted.
- A service that is kept for the next look-up (section 9.142) is found by one function for all services, where each had its own. It is looked up again after a registration of a service that is kept, not after any registration.

| Instructions (M3, built as it ships, medians of three turns), main / before both steps / after both | | | |
|---|---:|---:|---:|
| another child of 4 with a Z index becomes the last one, and the frame | 69,160 | 69,304 | 69,339 |
| of 20 | 123,020 | 132,353 | 132,313 |
| of 100 | 362,653 | 396,420 | 346,577 |
| without a Z index, of 4 | 92,365 | 90,269 | 90,329 |
| of 20 | 200,655 | 215,746 | 216,059 |
| of 100 | 711,935 | 732,927 | 732,906 |
| the first of 100 gets another opacity, and the frame | 50,597 | 39,325 | 39,401 |
| the four services of a text | 781 | 303 | 303 |
| after another service is registered | 2,460 | 2,240 | 1,497 |
| after one of the four is registered | 2,146 | 1,809 | 1,917 |
| Button leaves a window | 46,828 | 40,805 | 40,996 |
| TextBox leaves a window | 183,641 | 142,928 | 142,876 |
| a page of 1,000 leaves a window, each: Fluent | 40,303 | 31,566 | 31,466 |
| Simple | 26,383 | 20,165 | 20,128 |
| WinUI | 55,636 | 38,676 | 38,552 |
| a pop-up opens | 470,298 | 372,105 | 373,062 |
| a pop-up closes | 270,323 | 227,966 | 227,920 |

The orders of 20 and of 100 children without a Z index are above main before and after: by samples, about a twelfth of the frame of 100 is how the server finds out who passed whom (`ChildOrder::between`), which main does not ask. The style benchmark has 7,372 bytes of code less with both steps than without.

Tests: `children_are_in_the_order_of_their_z_index_and_then_of_their_places`, `a_registration_of_another_service_leaves_a_frequent_one`.

### 9.r8-controls-11 The character at a point asks its line once

What was left of section 9.r8-controls-4 for the character at a point.

- The layout asked the line for its hit, and then ten times for its measures, each time through a table of functions. It asks once (`TextLine::hit_test_point`), and the line reads its own measures. A line of a program that says
  its hits and its measures itself is asked for them as before.
- The run that a distance is in is the last one of the line where it is none of those before it. The width of the last run was asked for all the same, and most lines have one run.
- The advances of the glyphs are added up in fours, so that an addition waits for a quarter of those before it. That sum differs in the last bits from that of one advance after the other, which decides what is hit. It is taken
  where the distance is further from the edges of the glyph and from the middle of its character than two ways to add up the advances can be from each other, and the walk of before is made otherwise: on an edge or a middle to
  the last bit, among the last three glyphs of a run, and in a text with a negative advance.

| Instructions (M3, built as it ships, medians of three turns) | main | before | after |
|---|---:|---:|---:|
| the character at a point | 1,318 | 963 | 853 |
| at a point of a line of 4,800 pixels | 4,331 | 3,689 | 2,855 |
| the place of a character | 5,934 | 2,604 | 2,596 |

The turns are equal to the instruction but for the last row (0.2 %). Called from .NET, in three turns with other steps beside it, the character at a point takes 44 ns; before it took 82, and 66 with the official packages.

Test: `a_distance_finds_the_character_that_one_addition_after_the_other_finds` (random runs in both directions, with their edges and middles, beside the walk that defines the hit; it counts those that are found by that walk).

### 9.r8-controls-13 An event asks its args for their state once

The args of an event have their state (the pass, handled or not, the source) in the base they embed, which `IRoutedEventArgs::as_routed_event_args` gives by a call of a table. Since a pass that nobody listens to is left out (section 9.28)
and the class of an element is asked last, the state was asked for three times more at each element than before. A raise gets the state once and reads it at each element (`EventRoute::raise_along`); it is the same object for as long as the args live.

The handlers of an element go on the route together. The class handlers of an element run before its first handler, or at its marker: an element with handlers has no marker any more.

Who hears an event, in which order and in which pass is as before, also where a handler handles the event, writes another pass into the args, or adds and removes handlers.

| M3, built as it ships, medians of three turns | main | before | after |
|---|---:|---:|---:|
| nobody listens, instructions | 214 | 212 | 188 |
| a handler of each of 16 elements | 5,192 | 5,163 | 4,601 |
| a class handler | 5,059 | 4,692 | 4,386 |
| a class handler that runs for none of them | 3,907 | 4,052 | 3,762 |
| a handler of each, ns | 208 | 215 | 170 |
| a class handler, ns | 250 | 215 | 170 |
| a class handler that runs for none, ns | 211 | 216 | 171 |

The turns differ by 0.1 % in instructions and 4 % in time at most. In the style benchmark, on a chain of 16 elements as well, a handler of each element goes from 5,146 to 4,584 instructions, three of each from 11,354 to 9,576, and a class handler with a handler of each in two passes from 8,294 to 6,534; main takes 5,154, 11,266 and 10,911.

Tests: `an_event_asks_its_args_for_their_state_whatever_the_depth_is`, `the_handlers_of_random_routes_run_in_their_order`, `a_pass_nobody_listens_to_visits_no_element`.

### 9.r8-themes-6 A method of a class is called by markup without a handle for each argument

An event that markup connects to a method reads the arguments of the event as the types the method declares. The readers of arguments are shared by all methods, and each took
the argument with its box before it looked at the type, and the instance too. Nearly every argument is of the declared type already. It is looked at where it is now, and only the value of the declared type is copied. The conversion of other types,
the untyped form of a control for an untyped parameter and the errors are as before. Instructions of one, `dist`, macOS arm64, the least of three runs:

| Case | Main cfcb914247 | Before | Now | Against main | Against before |
|---|---:|---:|---:|---:|---:|
| `CompiledHandlers.invoke` | 1,479 | 1,603 | 1,249 | 1.18x | 1.28x |
| the same in ns | 66.0 | 69.2 | 51.0 | 1.29x | 1.36x |
| `CompiledHandlers.raise_repeatedly` | 223,963 | 232,859 | 210,203 | 1.07x | 1.11x |
| an argument that is a number, as it is | 143 | 191 | 138 | 1.04x | 1.38x |

The blocks are the same (one for an event, 256 for the repeated ones). Hello world does not have this code and keeps its size and the room it has left. A program with handlers and all themes gets 272 bytes of code more.

### 9.r8-trees-2 An empty control has no list of classes until somebody asks for them

Every control that can have content says that it is empty when it is made, and most get their content a moment later. `:empty` made the list of the classes of the control, three allocations, for a class that was taken away
again at once. It is a mark at the element now (`StyledElement::has_unlisted_class`). Who asks for the classes, as a rule does that names one, gets the list with `:empty` in it, and from then on everything is as before. A
class that nobody asked for tells nobody of a change, so nothing is missed: rules that were applied without a list did not name a class.

A control gets its first other class when it is hovered, pressed or focused for the first time. Its list is made there now, once.

| Instructions of the UI thread (M3, as it ships, 15 turns, least / middle), main / before / after | | | |
|---|---:|---:|---:|
| a page of 200 buttons is made and shown | 66,638,940 / 66,866,307 | 35,496,062 / 35,565,948 | 34,942,216 / 35,017,018 |
| a page of 20 rows of a form | 109,688,411 / 109,959,565 | 70,263,967 / 70,465,775 | 69,713,006 / 69,852,480 |
| a press of a button (50 of them), the middle operation | 391,630 / 391,914 | 263,328 / 263,427 | 264,637 / 264,771 |
| the same buttons from the second time on, the mean | 388,761 / 389,266 | 244,502 / 245,619 | 244,478 / 245,849 |
| a hover | 170,477 / 170,717 | 115,629 / 115,755 | 115,631 / 115,906 |
| the next control gets the focus (20 rows) | 641,920 / 644,196 | 369,500 / 369,684 | 369,405 / 369,561 |
| a class of one of 1,000 controls | 45,537 / 45,721 | 30,361 / 31,923 | 30,234 / 31,850 |

| Bytes, main / before / after | | | |
|---|---:|---:|---:|
| 200 buttons are shown | 7,683,120 | 4,190,928 | 4,098,128 |
| the pointer goes over 30 of them for the first time | 61,333 | 36,267 | 50,187 |
| both together | 7,744,453 | 4,227,195 | 4,148,315 |
| 20 rows of a form are shown | 10,268,912 | 6,925,616 | 6,828,928 |
| the focus goes through all 80 controls for the first time | 269,346 | 288,791 | 292,631 |
| both together | 10,538,258 | 7,214,407 | 7,121,559 |

What the first way over the controls takes is calculated from its last 18 of 30 steps and its last 68 of 80, which are counted; the first twelve only warm the program up. From the second way on, the bytes are the same before
and after. The first press of a control takes 0.5 % more instructions than before (1,300), and a page whose controls all have classes 0.2 % to 0.5 % more to start.

Tests: `a_style_for_empty_controls_follows_the_content`, `a_rule_that_comes_later_finds_that_a_control_is_empty`, `an_empty_element_has_a_list_of_its_classes_once_somebody_asks`. Builds with checks fail when a set that asks for a class
meets an element whose list was not made.

### 9.r8-themes-7 Resources that name each other, and what an application keeps

**Resources that name each other are an error.** A dictionary kept the key of the last resource it began to build, so that a resource that is defined again from the one above it finds that one. Two resources that name each other overwrote that
key and built each other until the stack was full, and a resource that had found another one first was built once more when it then named itself. All resources that are being built are known now, each with its dictionary, whichever dictionary they
are in. The entries lie on the stack of their builds, so the list has no block, and a look-up of a built resource does not read it. A dictionary is 32 bytes smaller by the key it kept. What a program sees: the error "Static resource '...' not
found." with its line and position, where it ended with a full stack before (`DEVIATIONS.md`).
Counted (M3, as it ships, the least of three to six runs in turns, before and after): 1,000 resources built 1,114,199 and 1,104,572 instructions, 1,000 built ones looked up 225,916 and 225,922, the first window of Fluent, Simple and WinUI
inside the scatter of the runs, with the same blocks.

**An application keeps no answer that is one of the moment.** It keeps what it found for a key, for types, for texts and for converted values. While its own resource is built, a look-up of the same key finds the one of its theme, and that answer
was kept first and won from then on: a control theme that an application bases on the one of its theme under the same key was right at the first question and the one of the theme at each later one. The counter of the shared look-ups moves when
an answer is one of the moment, also for a resource that is made anew for each question. The application asks it before and after a look-up and keeps the answer only if it did not move.
Counted the same way: 1,000 resources built 1,104,572 and 1,100,175 instructions, 1,000 built ones looked up 225,922 and 225,922, the first windows inside the scatter of the runs.

### 9.r8-motion-19 The properties of a type are a list

A property is registered with its type on the first use of the type on a thread, for a `Border` some hundred of them. The registry had a hash map for each type, from the number of a property to the property, one more over all, and one from the types to these maps. All
of them had the hash of the standard library, which is made to stand an attack, and each map grew three or four times while the properties came. Of the first element of a thread that was the largest single part.

A thread numbers its properties in the order it makes them. So each map is a list in the order of the numbers now: a new property goes to its end, and only one that a type takes over from another is put between. A number is found by halves, and the lists of a type, which were
sorted each time, are the list. The maps from the types have the hash that the kept answers for direct properties had already. The list of all properties is one of these too and not an array by number: the numbers of a thread may have holes and need not begin at zero.

The program of the framework gate with the profile for shipping, on an Apple M3, a process for each class, the least of three runs in turns, main as in the sections before. "Before" and "now" differ by this change alone. Instructions, each count a thread of its own that ends after it:

| | main | before | now | main / now |
|---|---:|---:|---:|---:|
| the first element of a thread | 467,254 | 474,586 | 421,236 | 1.11x |
| and an animation that is made | 508,953 | 517,204 | 456,656 | 1.11x |
| and applied | 535,220 | 548,404 | 487,264 | 1.10x |
| and its first frame | 538,122 | 553,048 | 491,431 | 1.10x |
| `first_animation_of_type` | 543,105 | 555,474 | 494,102 | 1.10x |

What is allocated and still there after the first element is 72,656 bytes on main, 84,864 before and 80,720 now; with ten threads that are there together it is 645,760, 767,840 and 726,400. With an animation it is 71,328, 84,880 and 80,256, and 697,760, 833,280 and 787,040 for ten. The number of blocks is the same before and now.
The other cases of the gate stay where they are. Those that allocate move by steps of 72 instructions for each operation from one program to the next, up and down, and so do the ones that run code of the benchmarks alone.

`the_registry_answers_as_maps_by_number_do` registers properties in random orders with types and their bases, attached and direct ones and two with one number, before and after somebody asked, and compares each answer with maps from the number to the property. The direct properties of one type came in
the order of a hash map before, a different one each time; they come in the order they were made in now.

### 9.r8-motion-7 A value that is in no slot

Main keeps every value of an object in one sorted list, and a read is one search in it, made at the caller. Here most values are in a slot of the object. What has more than one source (a local value over that of a style, an animated or a coerced one) is an
effective value beside the slots; what only a template or a style gives stays there; an inherited value stays with the holder that has it. A read of one of those went through two or three calls, each of which saved the registers for every place that was left, and
handed the value back in an `Option` that was copied once more. The read into a box (`get_value_untyped`, which markup, bindings and the C ABI use) had functions of its own for the same places, and made a second box for a value of a template or a style, which is in
a box already.

Each place has one function for each storage type now, and both reads use it:

- `get_value`, in the accessor: a value in a slot, and the default one. A value of the parent is one call, and what an effective value, a template or a style gives is another.
- `get_given_value`: the effective value, else the one the styles give now. Both are read there without a further call where the type has nothing to release: the bytes are copied and the clone is made of the copy, because a clone is code of the program, which may take
  the value away. `get_value_from_elsewhere` is behind it: a template, a style that is going, the parent, the default.
- `inherited_value`: the nearest holder is looked at first and at once, for a slot and an effective value; `held_further_up` walks on only when it has none. Only values of at most eight bytes without anything to release were read like this.
- `get_value_boxed`, the read into a box: a value in a slot, and else one call that looks at the effective value and leaves every other place to a last one.

The list of effective values is sorted. The last number is looked at first, because it ends the search for every property behind it and lets the walk that follows go on without a check of the end; up to 16 of them are looked through in turn, more
are searched by halves. The search by halves began at the ninth, in about 44 instructions for nine of them. A read of a type with nothing to release does not lock the list either: it copies the bytes of the value, and whoever changes the list runs no code of others before the change is
over, which the three places that change it say. The same holds where a clone runs no code of a program: that of an object handle, a counted reference or a shared storage type, which are the brushes, the geometries and the templates, counts one more who has the value, and that of a text copies its bytes.
Such a type states it (`StyledValue::CLONE_RUNS_NO_PROGRAM_CODE`). Because memory is read by that statement, it is a value that `unsafe` code alone can make, and it belongs to its type: safe code can neither state it for a type of its own nor hand on the one of another. Every other type is read under a lock
of the list and the value until its clone is made, as in main. A read into a box hands out the box a style or a
template has, and for a default value the one that all objects of a class share; nobody changes a value in such a box, and the entries that follow another property have shared both before. The form of a value type has the three functions of its conversion as they are, so that one look says whether it is kept as another type.

The program of the framework gate with the profile for shipping, on an Apple M3, a process for each class, the least of three runs in turns, main as in the sections before. Instructions of the cases, each of which makes 900
typed reads, counted together with the change of section 9.r8-motion-18:

| | main | before | now | main / now |
|---|---:|---:|---:|---:|
| `get_local_values_with_style_values` | 118,560 | 161,464 | 101,562 | 1.17x |
| `get_inherited_values[Depth=1]` | 163,160 | 207,769 | 152,563 | 1.07x |
| `get_inherited_values[Depth=200]` | 163,160 | 207,766 | 152,567 | 1.07x |
| `get_local_values` | 118,561 | 75,268 | 72,361 | 1.64x |
| `get_default_values` | 34,957 | 25,762 | 26,060 | 1.34x |

Instructions of one read into a box (`UntypedRoutes`), main / before / now:

| a value read into a box | number | enumeration | handle | brush | structure | text |
|---|---:|---:|---:|---:|---:|---:|
| its own | 527 / 522 / 507 | 532 / 148 / 125 | 555 / 561 / 539 | 555 / 552 / 526 | 537 / 546 / 514 | 1,010 / 999 / 974 |
| the default one | 520 / 519 / 155 | 521 / 145 / 141 | 534 / 547 / 155 | 534 / 539 / 155 | 529 / 536 / 155 | 549 / 548 / 159 |
| of a style | 527 / 549 / 169 | 532 / 361 / 155 | 555 / 778 / 169 | 555 / 579 / 169 | 537 / 571 / 169 | 1,014 / 1,030 / 173 |
| of a template | 527 / 571 / 531 | 532 / 196 / 143 | 555 / 612 / 561 | 555 / 607 / 549 | 537 / 596 / 538 | 1,014 / 1,072 / 1,003 |
| of the parent | 587 / 592 / 573 | 592 / 214 / 182 | - | 611 / 658 / 629 | - | - |

A number and a handle of a template are 4 and 6 instructions above main, and a brush of the parent 18.

`a_value_that_is_read_in_a_box_is_found_at_every_place` reads numbers, members of an enumeration, texts, spans of time and spans that may be missing at each of these places, in a box and as their type, for a property that inherits and one that does not.
`a_value_of_a_style_or_a_template_is_read_in_the_box_it_is_in` compares the boxes. `a_clone_that_changes_the_object_it_is_read_from_still_gives_the_value` reads a value whose clone takes it away or replaces it and
gives the object twelve more effective values, in a slot, in an effective value and at the parent, and `a_clone_that_lets_the_parent_go_still_gives_its_value` one whose clone lets the parent go. The framework gate has the reads of a default value and of one from a style, a template and the parent beside that of a local value (`UntypedRoutes`).

### 9.r8-motion-12 A local value for a property without a slot

A property with a coercion never has a slot, and one that has a value of a style or an animation as well has an effective value instead. The setter of a local value looked
through the slots, asked whether the property could have one, and called a function that found the effective value and asked it for its state through a virtual call. After
the slots it looks for the effective value itself now, and only a property without one goes on to the questions.

The numbers are those of the next section: the two changes were counted together.

### 9.r8-motion-15 A change that nothing follows is told at once

A change of a styled value is told by one function for all types and both places of a value. It asked whether the property announces its changes, told the change, asked whether others inherit the value, and asked the first question again. For that it kept six registers over the call, and
the function that tells a change could not take its place. Nearly every property does neither: the two questions come first now, and the function that tells the change is the last thing that is done. A property that announces its changes, or whose value is inherited, goes the way it went.

Nobody hears less by it. The classes of the object, the handlers of the property, its effect on the layout and the picture, a transition, the binding of another language and those who listen to the object are all told by the function that both ways call.

The program of the framework gate with the profile for shipping, on an Apple M3, a process for each class, the least of three runs in turns, main as in the sections before. Instructions of the cases with this change and the one of
section 9.r8-motion-12, which were counted together; "before" has the reads of section 9.r8-motion-7:

| | main | before | now | main / now |
|---|---:|---:|---:|---:|
| `set_coerced_int_property_local_value` | 39,493 | 47,234 | 40,672 | 0.97x |
| `set_local_values_with_style_values` | 267,863 | 310,571 | 253,924 | 1.05x |
| `fire_local_value_bindings_with_style_values` | 436,406 | 481,662 | 421,671 | 1.03x |
| `property_changed_subscription` | 525,821 | 534,356 | 506,022 | 1.04x |
| `bind_int_property_multiple_priorities` | 278,265 | 294,646 | 288,069 | 0.97x |
| `set_int_property_local_value` | 26,408 | 22,295 | 19,597 | 1.35x |
| `set_values` | 267,863 | 207,361 | 181,860 | 1.47x |
| `fire_local_value_bindings` | 445,328 | 371,079 | 342,634 | 1.30x |

A write into a box is 27 instructions less for each kind of value that is no member of an enumeration, which has a function of its own (`set_untyped`: a number 362 to 335, a brush 570 to 543, a structure 430 to 403; main has 497, 754 and 518). A coerced number is 12 instructions above main
for a read and a write.

`only_a_property_that_announces_or_is_inherited_does_more_than_tell` counts the ways, for a slot and an effective value. `a_change_told_at_once_reaches_all_who_hear_it` compares what a class, a handler, the layout, a listener and those who come while the change is told hear in both ways;
`a_transition_hears_a_change_wherever_the_value_is`, `a_visual_is_drawn_again_wherever_the_value_is` and `the_binding_hears_a_change_wherever_the_value_is` do the same for the other three.

### 9.r9-pixels-6 Effects come to a Graphite context while none of its pipelines compiles

Graphite keeps the code of the runtime effects of a context in one array, and the threads that compile its pipelines read the entries where they lie. With the 9th and the 18th effect the array moves, and a thread that compiles at that moment reads what is no longer there. How a context, its frames, its prewarms and its leases go around that is in [gpu-rendering.md](gpu-rendering.md), "Skia, Graphite: effects that come while pipelines compile". What it costs is here. All of it was measured on an Apple M1 with Metal.

**The crash.** A test begins 200 windows on 8 threads, half of the runs with freed memory overwritten. Without the gate 46 of 46 runs ended with a crash, with it 0 of 46, and 0 of 78 more with earlier forms of the gate. All tests of the Graphite crate but one ran 40 times in one process and passed each time; the one left out takes 287 seconds, with and without the gate.

**The cold starts**, one window each, 60 of each state in turns; a start gets a new name, so the system has no compiled shaders for it. Mean time of a frame on the render thread, in ms:

| Frame | Before | With the gate | Difference | Its scatter |
| --- | ---: | ---: | ---: | ---: |
| 1 | 26.994 | 27.089 | +0.095 | 0.113 |
| 2 | 1.804 | 1.797 | -0.007 | 0.016 |
| 3 | 1.454 | 1.483 | +0.029 | 0.019 |
| 4 | 0.244 | 0.292 | +0.048 | 0.046 |
| 5 | 0.187 | 0.164 | -0.022 | 0.010 |
| 6 | 0.179 | 0.159 | -0.021 | 0.011 |
| 7 | 0.191 | 0.180 | -0.012 | 0.007 |
| 8 | 0.228 | 0.217 | -0.012 | 0.008 |

- The first frame costs the same. The third frame draws the effects of the library ahead, and each that is new is now drawn twice: once alone, so that its code is there before a thread needs it, and once where it belongs. A probe in the frame gives 0.03 ms for that; the third frame was 0.00 to 0.08 ms longer in five turns. It is one frame of a start, and the price for not crashing.
- The difference of the fourth frame is one late frame of 2.96 ms; its median is 0.229 against 0.231.
- What the new effects are drawn on is a surface of one pixel that stays with the context. A program has one context, whatever number of windows. Five runs each, the memory of the process grows by 344 to 1,688 KB when a context is made with the surface and by 279 to 1,638 KB without it: the difference is below what can be seen. The surface goes when the memory is trimmed, when the context ends, and when its list of effects is full (512): its recorder keeps the draws, and effects that come again and again would add up there. The next new effect makes it again.
- In a first form the surface went with the eighth flush, which cost that frame 0.10 to 0.13 ms in three turns: Skia made a pass of draws nobody needs, with two buffers of 2,048 and 16,384 bytes. The recorder now goes before its surface, and then nothing is made. To let go of both in that frame still cost it 0.04 ms (0.260 against 0.218, one turn), so they stay.

**Late frames** (after the first, over 2.6 ms). Of 310 starts of each state in five turns, 10 have one with the gate and 1 without. Chance gives a difference like that in 0.6 % of cases, so it is one.

- *Measured.* In two of the turns a probe told what a frame waits for. All 5 late frames there wait for the drawable of the window, 2.2 to 2.9 ms longer than usual, and none of that is in the gate, in an effect or in a wait for a pipeline. One turn also has the times of the display, 60 starts each: in 5 starts with the gate and in 3 without, the system shows the third frame one refresh later than usual, and in all eight the fourth frame is then shown at the same refresh, 50.0 ms after the second. Two of the five, both with the gate, began the fourth frame 3 ms earlier and waited those 3 ms for its drawable, which makes it a late one. Nothing is shown later.
- *Measured.* The effects drawn ahead do not keep the GPU busy into the next frame. They take 13 ms after the first frame and end about 30 ms before the second asks for its drawable.
- *Only a conclusion.* The other 5 late frames with the gate and the one without are of the same kind. Those starts tell neither what the frame waited for nor when it was shown.
- *Not known.* Why the fourth frame begins 3 ms earlier in some starts with the gate.

**Not proven, and not covered.** With 200 windows that begin at once the first use of an effect waited up to about 0.5 s for the pipelines of its context; no start of one window had a wait. The checks for Vulkan and Dawn compile the code; nothing was run there. A context that is dropped while a prewarm holds its list of effects has no test. Effects an application draws itself on the recorder of a context, without a lease, do not pass the gate.

### 9.r8-frame-11 A surface gets what is seen of its visual, when it is seen

A visual that stays the same is drawn into a surface, and later frames draw that (section 9.r8-frame-1). The surface was made at once and with the whole visual. A card of `patchwork` slides into the window over some twenty
frames. When it was promoted, all of its drawings were replayed in one frame, those outside of the window too: 31.6 to 34.3 million instructions and 2.8 to 7.1 ms of the render thread on an Apple M1. Without the bands that was one long
frame for each card (30 of 240 frames longer than twice the middle one before the first repair, 1 to 2 after it, none on `main`).

**In parts.** A surface has the size of the visual, and holds the part of it that was seen. What comes into sight is drawn into it then, clipped at whole pixels, and nothing is drawn into it twice. The parts are blocks of an eighth of each side,
16 pixels at least, so that a card that slides by one pixel a frame does not open its surface in each of them. A surface is made when as much as the last frame drew of the visual was drawn a second time, 256 drawings at least, so a part that
comes in slowly gets one as soon as a whole one. The memory of a surface and its limits are the same.

A visual with an effect somewhere below it is drawn into its surface at once: a blur or a shadow of a layer reads what is beside it, and the edge of a part would cut that.

**Between two pixels.** A visual that rests between two pixels was drawn again into its surface as a whole, after 100 ms at one place (section 9.r8-frame-7). Up to 256 drawings that is still so. A visual with more is drawn once in the window, exactly,
and keeps the surface it moved with, which is right again when it moves by whole pixels or goes on. Something small that changes above it, a caret or a spinner, would draw what is under it in each of its frames. So it gets an
exact surface when more than three frames need it at that place: the one it came in, the one that draws it exactly, and one other. Only the blocks that are needed are drawn into that. Where something moves over the visual while it comes to
rest, as one card over another in `patchwork`, that is so at once, and it is drawn once and not in the window first.

**At the border of a part.** With Graphite one pixel differs by 3 of 255 from a surface that was drawn at once, where a box with a shadow and round corners ends exactly where a part begins. A clip keeps the shadow out of the box, and takes a trace
of it from the pixel beside the beginning of a corner; where all that is drawn begins with that pixel, the clip does not reach it and is left out. A window that is drawn again from that pixel on shows the same (`check_a_card_in_parts`). The test has this case, and passes on Graphite with and without `language-binding`.

What it gives:

`patchwork_tier_17` on Metal without a pace, 240 frames, an Apple M1, six runs in turns (four on the processor), the middle one with the lowest and the highest. `main` is `71f1be7c4a`, "before" the same state as "now" without this change:

| | `main` | Before | Now |
|---|---:|---:|---:|
| No band threads: middle frame, ms | 35.22 | 9.30 | 9.29 |
| 95 of 100 frames within | 44.60 (44.22 to 47.14) | 13.12 (12.76 to 13.49) | 12.81 (12.57 to 13.08) |
| 99 of 100 | 49.72 | 18.01 | 18.86 |
| Three band threads: middle frame, ms | 15.24 | 3.50 | 3.43 |
| 95 of 100 frames within | 21.66 (21.48 to 22.07) | 5.50 (5.13 to 5.84) | 4.72 (4.54 to 5.11) |
| 99 of 100 | 24.03 | 8.13 | 5.81 |
| On the processor: 95 of 100 | 45.04 | 23.12 | 23.16 |

**Each frame against the same frame of `main`.** The middle of the runs for each of the 240 frame numbers: none is slower than on `main`, in none of the three lines, and the smallest factor of a single frame is 1.72.

| | `main` | Before | Now |
|---|---:|---:|---:|
| Frame numbers slower than on `main`: no bands, three bands, processor | | 0, 0, 0 | 0, 0, 0 |
| Longest frame, ms: no bands | 56.0 | 18.7 | 18.5 |
| Three bands | 28.1 | 7.0 | 8.6 |
| On the processor | 47.9 | 25.1 | 25.0 |
| Frames longer than twice the middle one of the same side: no bands | 0 | 2 (1 to 2) | 3.5 (2 to 4) |
| Three bands | 0 (0 to 1) | 3.5 (2 to 4) | 2 (1 to 3) |
| On the processor | 0 | 0 | 0 |

One column is not better than before: with three band threads the longest frame is 8.6 ms, before 7.0 (`main` 28.1), though the 95th and 99th of 100 are shorter.

The last three lines count against the middle frame of each side, which is 3.8 and 4.4 times as fast as that of `main`: a frame is counted from 18.6 ms on here and from 70 on `main` without bands, from 7.4 and from 30.5 with three. The frames that are
left are single ones, no two of them follow each other, and each is faster than on `main`: a card that comes to rest between two pixels under another one is drawn for that place once, in one frame (numbers 39 to 41, 103, 168 and 231, 18 to 20 ms;
30 to 42 on `main`), and the UI thread builds a card for the first time (number 56 with bands, 7.2 ms; 12.8 on `main`).

On an Apple M3 the render thread draws `patchwork` with 0.96 times the instructions of before; the passes are 2.11 for a frame (2.02 before, 5.51 on `main`), the command buffers 1.99 (1.99, 2.02). No other of the 23 scenes rises by more than the runs differ.
A small change in each frame over a large panel that rests between two pixels, render thread, instructions of a frame: 138 854 on `main`, 70 855 before and 70 328 now without a surface, 361 909, 357 222 and 355 063 on Metal, with the same passes.

Tests: `a_card_that_slides_into_sight_is_drawn_part_by_part`, `what_is_not_seen_of_a_card_is_not_drawn_into_its_surface`, `a_card_with_an_effect_is_drawn_into_its_surface_at_once`,
`a_large_card_that_rests_between_the_pixels_is_drawn_once_and_keeps_its_surface`, `a_small_change_over_a_large_card_that_rests_between_the_pixels_does_not_draw_it_in_each_frame`, `a_large_card_that_comes_to_rest_under_something_that_moves_is_drawn_once`. `check_a_card_in_parts` of `window_histories` compares a surface
that got its content in parts with one that was drawn at once and with the visual itself: at whole and fractional places, at scales of 1, 1.25 and 2, from above and from the side, with a shadow and a text over the border of two parts, with
and without a blur, on the software renderer, Ganesh and Graphite. The model of `tree_history_tests` knows surfaces that are drawn on over what they have.
The operation `over a panel that rests between pixels` counts the small change.

### 9.r8-frame-12 A lighter frame at 60 Hz runs on slower cores, and that is not lateness

At 60 Hz the frame benchmark gives `patchwork` a longer 95th percentile between frames than `main` has, though each of the 240 frames costs the UI thread fewer instructions. Two causes were found, and neither is work of the frame.

**The wait of the emulated display.** The benchmark slept until the next refresh with one plain sleep. The system ends such a sleep up to half of its length late where nothing else is awake, so the side that is finished sooner sleeps longer and is
woken later. The benchmark waits strictly now, on both sides (section 8.7, "The refreshes of the emulated display").

**The clock of the cores.** What is left is the clock. The system lowers it for a program that leaves its cores idle most of the time. Apple M1, 60 Hz, three band threads, the middle of five runs in turns:

| A frame of the UI thread | `main` | Now |
|---|---:|---:|
| Instructions, million | 26.1 | 16.8 |
| Cycles, million | 10.9 | 5.0 |
| Clock, GHz | 3.00 | 1.17 |
| Time, ms | 3.62 | 4.31 |

Both run on the big cores for more than nine tenths of the time. The class of service of the threads changes nothing:

| 95 of 100 frames within, ms | `main` | Now |
|---|---:|---:|
| As the benchmark starts its threads | 18.62 | 19.13 |
| The UI thread in the class of a window | 18.37 | 19.47 |
| Both threads in that class | 18.48 | 19.22 |

A time is therefore given with the clock beside it (section 8.7). The control keeps the clock up on both sides, with one thread beside the program that only counts:

| Apple M1, 60 Hz, three band threads, five runs in turns | `main` | Before the parts of a surface | Now |
|---|---:|---:|---:|
| Alone: clock of the UI thread, GHz | 3.02 | 1.18 | 1.16 |
| Work of the UI thread for a frame, ms | 4.66 | 4.47 | 4.43 |
| The same in cycles, million | 14.0 | 5.3 | 5.1 |
| 95 of 100 frames within, ms | 18.32 (18.20 to 18.59) | 19.31 (19.06 to 19.52) | 19.53 (19.41 to 20.55) |
| With the thread that counts: clock, GHz | 2.61 | 2.92 | 2.93 |
| Work of the UI thread for a frame, ms | 6.04 | 2.12 | 2.09 |
| The longest 5 of 100, from, ms | 10.67 | 3.01 | 3.12 |
| The same in cycles, million | 15.9 | 6.2 | 6.1 |
| 95 of 100 frames within, ms | 29.44 (26.43 to 32.22) | 18.07 (17.90 to 18.20) | 18.16 (17.90 to 18.70) |
| Late frames of 240 | 19 | 0 | 0 |

These times are taken around all the jobs of the UI thread, those of the table above around its work alone. The thread that counts takes one of the four big cores: `main` has five threads for a frame and misses it, so its times are longer than alone. With the
clock of 2.9 GHz and its cycles without that thread, `main` would need 4.8 ms for a frame (calculated), against 2.1.

What the program needs of the machine:

| The whole program in a window, 60 Hz | `main` | Now | |
|---|---:|---:|---:|
| Instructions of a frame, million | 322.1 | 44.5 | 7.2x |
| Cycles of a frame, million | 105.4 | 14.6 | 7.2x |
| Cycles of a second, million | 4 124 | 876 | 4.7x |
| Energy of a frame, mJ, as the system counts it for the process | 122.9 | 8.2 | 15x |
| Energy of a second, J | 4.81 | 0.49 | 9.8x |
| Of one core | 1.33 | 0.56 | 2.4x |

**In a real window** on the display of the same machine, with its own refreshes, five runs in turns:

| | `main` | Now |
|---|---:|---:|
| The UI thread runs in the middle frame, ms | 5.00 | 2.75 |
| 95 of 100 frames within | 6.00 | 4.00 |
| In the tenth longest of 600 frames | 13.0 (13.0 to 13.5) | 8.75 (8.75 to 9.25) |
| In the longest | 15.0 (14.75 to 15.5) | 11.0 (10.75 to 12.75) |
| 95 of 100 frames within, between two frames, ms | 32.5 | 16.8 |
| Frames a second | 39.1 | 59.9 |

The first four are from a sample of the thread every quarter of a millisecond, the last two from three runs without it. The numbers without the control stay in the table above: 95 of 100 frames within 19.53 ms against 18.32 is what the emulated display
gives, and it is the clock.

Nothing in the product raises the clock or the class of its threads for this. It would draw more power to finish sooner what is on time already.

One frame is slow on both sides and at the same place: number 422 of the scene takes `main` 12.3 ms of the UI thread, where its frames take 5.3, and about 9.3 here, where they take 2.4. The word that changes in a paragraph goes from its end back to its
beginning there, so two parts of the text change at once, and `shape_edited` looks for one.

### 9.r8-frame-14 A question about a visual clones nothing

The passes of a frame ask many things of each visual they come to: whether it has an effect, a mask, a clip, a cache, an adorner, a parent. Such a property is an optional handle, and its read gives a clone of it. In 65 places the clone was made
only to see whether there is one, and dropped at once: the handle was taken out of its cell, counted up, put back and counted down again, for an effect, a backdrop effect and a clip with two atomic operations.

- **A question of its own.** The generator of the composition properties writes `has_<property>` for each optional property that something asks about. It looks at the cell alone. For the properties that nearly no visual sets it is one test of the
  pointer to their block, and the same test for all that are asked one after another. The list is in the generator (`QUESTIONS`), and the functions are of the crate: a public function of a block would be an export of the C ABI, too.
- **A read where the value is.** Where the value is needed, the generator writes `with_<property>`, which lends it to a function. The padding of an effect, the bounds of a clip, the id of the target and the flags of the parent are read so.
- **The visuals above are told in a loop.** A change is told to the parent, and to the ones above as far as that is new to them. The parent is asked where it lies, and only one that did not know yet costs a handle, for the way up from there. It is no
  call inside a call, so the depth of a tree is not limited by the stack of the render thread, which is 1 MB.
- **The walk knows the parent.** The update pass read the parent of each visual it left. The walk comes from the parent, and hands it over. It holds a handle only of a visual whose children it visits; for all others the list of the children holds
  it.
- **The visual that is drawn is a pointer.** Each drawn visual was put on a list of its thread and taken off again, twice, for the few brushes that ask which visual shows them. The thread keeps a pointer for the time the visual is borrowed, and
  makes a handle when it is asked for one.
- **The pass over covered visuals asks for a class once.** It compared the class of the content up to seven times with one virtual call each, and asked what keeps a visual from covering others once for its children and once more for itself. Both are
  one answer.

Instructions of a frame, before (`cc538075a1`) and after (the same state with this change, `a64e439dfd`, the code of this commit), on an Apple M3, 240 frames, the middle of two rounds in turns, the ninth harness. Without a surface the
render thread does the work of the composition alone; on Metal it draws, too:

| Scene | Render thread, no surface | | Render thread, Metal | UI thread |
|---|---:|---:|---:|---:|
| `cards` | 9 740 200 / 9 642 264 | 1.010x | 1.003x | 1.003x |
| `deep` | 656 032 / 646 024 | 1.015x | 1.002x | 0.999x |
| `grow` | 247 668 / 245 054 | 1.011x | 0.998x | 0.997x |
| `items` | 8 502 949 / 8 305 530 | 1.024x | 1.004x | 1.001x |
| `lines` | 7 783 672 / 7 762 853 | 1.003x | 0.996x | 1.003x |
| `list` | 117 534 / 113 706 | 1.034x | 1.007x | 1.004x |
| `moves` | 14 381 164 / 14 213 788 | 1.012x | 1.000x | 1.001x |
| `paragraph` | 73 604 / 71 624 | 1.028x | 1.000x | 1.001x |
| `pile` | 166 734 / 157 342 | 1.060x | 0.998x | 1.105x |
| `recolor` | 860 700 / 844 195 | 1.020x | 1.003x | 0.999x |
| `reorder` | 326 610 / 308 670 | 1.058x | 1.008x | 1.005x |
| `rows` | 47 152 981 / 46 784 968 | 1.008x | 0.994x | 1.000x |
| `text` | 7 340 340 / 7 259 782 | 1.011x | 1.001x | 0.999x |
| `theme_switch` | 4 045 732 / 3 916 542 | 1.033x | 1.021x | 0.999x |
| `transforms` | 1 010 914 / 984 226 | 1.027x | 1.004x | 0.993x |
| `wall` | 217 156 / 213 864 | 1.015x | 0.998x | 1.002x |
| `wall+clock` | 50 238 / 48 368 | 1.039x | 0.984x | 0.994x |
| `wall+pointer` | 217 345 / 212 560 | 1.023x | 0.993x | 0.999x |
| `width` | 68 946 / 67 216 | 1.026x | 1.078x | 1.003x |
| `gauntlet/16` | 23 313 586 / 22 873 220 | 1.019x | 1.003x | 1.006x |
| `patchwork/17` | 20 104 694 / 19 827 082 | 1.014x | 1.003x | 1.003x |
| `wall/20` | 165 661 / 160 012 | 1.035x | 1.040x | 1.040x |
| `wall/20+pointer` | 166 110 / 160 124 | 1.037x | 1.017x | 1.064x |

The starts on Metal stood up to 1.5 % higher in those two rounds. Four more rounds in turns, one program at a time, the lowest and the highest, before and after:

| Instructions of the start, Metal, million | Before | After |
|---|---:|---:|
| `grow` | 1 529.9 to 1 531.1 | 1 521.5 to 1 537.9 |
| `pile` | 681.5 to 682.3 | 676.3 to 684.3 |
| `deep` | 418.9 to 422.2 | 418.9 to 422.4 |
| `rows` | 1 549.7 to 1 553.7 | 1 550.0 to 1 557.3 |
| `moves` | 428.6 to 429.8 | 427.3 to 433.3 |

They are level: the middles differ by 0.0 to 0.2 %, and one program differs from itself by up to 1.4 %. Without a surface the starts are 0.994x to 1.010x. The memory of the frames is level, too: in megabytes 338 in `grow`, 205 in `pile`, 158 in `deep`,
157 in `moves`, 1 333 in `wall/20`, 401 before and 398 after in `patchwork/17`, 343 and 332 in `rows`. The passes and the command buffers are the same. Not measured here: the size of the smallest program.

Tests: `a_question_says_what_the_read_of_the_property_finds` sets and clears each of the properties, `the_walk_of_the_tree_clones_no_handle_of_a_visual_to_look_at_it` counts the handles while the walk is at a visual,
`a_change_is_told_to_each_of_ten_thousand_visuals_above_it` runs on a stack of the size the render thread has,
`the_visual_that_is_drawn_is_known_without_a_handle_of_it` holds for one drawn inside another and for a drawing that ends with a panic, `what_is_drawn_in_another_way_covers_nothing` for each way a visual or its parent can be drawn.

### 9.r9-pixels-7 What a two way binding has published does not go back to the source

A binding does not write back what it has just published, for a converter may not be able to turn it back. To see that, it compares what the target has with what was published. The value of the target was opened first, a text that may be null to a text, and what was published for such a target is the one that may be null: never equal. So every two way binding of a text or of an object sent each value back to the source it came from and converted it again, and one with a format wrote the rounded number into the source.

The value is compared as the property has it now, lent and without a box. The opened value is compared only where that is not equal, which is for null. A value the target itself was given is written back as before.

Tests, for a compiled binding and for one with a path: `a_two_way_binding_of_a_text_does_not_write_back_what_it_published`, `a_two_way_binding_of_a_text_writes_back_what_the_target_changed`, `a_number_that_was_published_does_not_go_back`, `a_value_that_is_compared_stays_in_the_binding`.

The cases of the bindings had numbers alone as their target. Two are new: a number of the source as a text of the target and back, `produce_compiled_binding_text_two_way` and `produce_reflection_text_two_way`.

| Instructions, `dist`, Apple M3 Pro, five runs in turns, the whole case | Main | Before | This | Factor, main / this |
|---|---:|---:|---:|---:|
| `TypedBindingValues.produce_compiled_binding_text_two_way` | 2,424,007 | 2,469,135 | 1,914,819 | 1.27x |
| `TypedBindingValues.produce_reflection_text_two_way` | 2,877,275 | 2,854,387 | 2,294,760 | 1.25x |
| `TypedBindingValues.produce_compiled_binding_two_way` | 751,079 | 694,758 | 635,442 | 1.18x |
| `TypedBindingValues.produce_reflection_two_way` | 1,198,869 | 1,060,290 | 1,001,009 | 1.20x |
| `TypedBindingSetup.setup_typed_two_way` | 741,335 | 630,274 | 637,020 | 1.16x |
| `TypedBindingSetup.setup_compiled_binding_two_way` | 1,787,798 | 1,647,373 | 1,661,816 | 1.08x |

The two setups cost about 1 % more than before this change; the other lines of the bindings are within 0.4 % of what they were, but for `setup_compiled_binding_one_way` (+1.0 %).

### 9.r8-motion-18 A value stays where it is while code of a program clones it

A read clones the value where it is. The clone of a type of a program is code of the program: it can write or clear the same property, or take away the style the value is from, and the value it is made of was released under it. The slots brought this. An effective value refuses such a
write, because the read has it borrowed, and a store without slots, as main has it, refuses it everywhere.

- A slot is lent as long as such a clone is made, with the count that `with_value` uses, so a write of the value it is made of panics with the same words. This holds for a read as the type, for a read in a box, for `get_base_value` and for a diagnostic.
- The value of a style or a template is in a box, and the box is held as long as the clone is made: for a read, and for the first local value over it, which tells who listens what was there before.
- What has nothing to release is copied first and cloned from the copy (section 9.r8-motion-7), and a type that states that its clone runs no code of a program needs none of this. The handles of objects, `FontFamily`, `BoxShadows`, `Transitions`, `NameScopeRef` and `ThemeVariant` state it now, so a read of one takes no loan. All of it is decided when the program is compiled.

The end of a loan looks at the place where the slot was first, which is where it still is unless another slot was removed meanwhile. `with_value` gains by that as well.

`a_clone_cannot_write_the_value_it_is_made_of` writes and clears the value in its clone, for a type that fits a slot and a larger one, in a slot, in an effective value and at the parent, as its type and in a box, while another slot is removed. `a_clone_for_a_box_cannot_write_the_value_it_is_made_of` does it
for the value below a frame and for a diagnostic, and `a_clone_that_ends_the_style_it_is_from_still_gives_the_value` clears the styles while the value of one is cloned, for a read and for a write.

### 9.r8-motion-23 A value is written into the slot of its own property alone

A write over a value in a slot looked for the slot, compared the two values, cloned the new one for who is told, and wrote at the place it had found. The comparison and the clone of a type of a program are code of the program, and so is the comparison of a brush, because a program can implement `IBrush::equals`. If that
code clears another property, the last slot moves into the free one: the value was written into an empty slot and lost, or into the slot of another property, whose value may be of another type. If it wrote the property itself, the value it compared was released under it. The slots brought this: without them every value is behind a
lock of its own.

The rule is now that no place is used after code of a program ran, unless nothing has changed. Which way a type goes is decided when the program is compiled:

- **A type that states that neither its clone nor its comparison runs code of a program** is written as before, with no question: numbers, `bool`, the structures of FerroUI (thickness, size, point, rectangle, corner radius, matrix, color, length of a grid and so on), members of enumerations, texts, handles of objects, families of fonts, lists of shadows and of transitions. Only `unsafe` code can state it, so a type of a program does not by accident.
- **What has nothing to release, and what is counted** (a structure of a program; a brush, a list, any value that is kept shared) is held apart from its slot while it is compared: a copy of its bytes, or one more count. After that the generation of the store is asked: one load and one comparison. If it is another one, the write begins again with what there is then.
- **A type of a program with something to release** is compared and cloned where it is, with its slot lent, because holding it apart would be a clone of the program more for each write. The end of the loan looks at the number of the slot once, which it does anyway, and gives the place where the slot is then.

The second beginning needs no function of its own. A property that has its slot still gets an effective value, which is where every value goes that needs more than a slot; one that was cleared meanwhile is written as one that has no value. There a second comparison that writes the property once more is refused, so it ends.

What comes of a write of 2 over 1 while the comparison or the clone of the value does something else with the object, as the tests have it for every kind of value:

| value | it clears or writes another property | it clears the same property | it writes 9 to the same property |
|---|---|---|---|
| structure of a program; a brush, a list, `Rc` | 2, and what it did | told 1 to default, default to 2 | told 1 to 9, 9 to 2 |
| of a program, with something to release | 2, and what it did | refused, 1 stays, nothing told | refused, 1 stays, nothing told |
| number, structure of FerroUI, text, handle, member of an enumeration | no such code | no such code | no such code |

In each case the last change that is told is the one to the value the property has, and each one begins where the one before ended. Without slots a write of the same property is refused for every kind while two values are compared.

A property that has no value of its own compares the new one with the default, the inherited value or that of a style. That comparison and the clone before it are followed by the same question, which takes the place of a second look for a free slot: fewer instructions for a first value of every type.

A binding of another language writes through the same function. `put_over`, by which it gives a value over the default one without telling anybody, asks whether the store changed while the default was cloned, and then leaves the value to the ordinary write. The values .NET has in slots run no code of .NET between the look and the write: they are
numbers, structures and members of enumerations, and an object of .NET is a counted number that is compared by that number, with nothing called; `Equals` of an object is asked by .NET before the call.

`a_value_is_written_into_its_own_slot_whatever_its_comparison_does` and `..._whatever_its_clone_does` write a value of each of these kinds, among them a brush of a program, while its code clears another property, gives a third one a value, writes or clears the property itself, does both in either order, or gives the object more values
than there are slots, with the slot before, between and behind others and without one, and compare every change that is told. `a_write_stands_over_a_comparison_that_changes_the_object_each_time` has code that does the same at every comparison. `a_value_put_over_the_default_goes_into_no_slot_that_is_taken` has the write of a binding.
`a_value_is_not_written_into_the_slot_of_another_property` has the two shortest ways to another slot. `the_types_whose_comparison_runs_no_code_of_a_program_say_so` holds who pays. `property_subsystem::LocalWrites` counts a write by the kind of the value, another one and an equal one.

### 9.r9-pixels-8 A value goes through a template binding between two properties of any type in its box

A template binding between two properties of one type gives a value on in the box it has. Between two that take any value, as the content of a control and that of its presenter, it opened the value, asked for its type and made a box for it again, for a value of any type may hold a nullable, another value of any type, or a mark that says that there is none. Only those have to be opened. Every other value goes on in its box now; it is the rule that the values a template has without an expression follow already (`fits` in `property_store/template_part.rs`).

An expression decides with its first value whether its two properties are of one type, of any type, or neither, and keeps the answer. One that gives its value to no property, as each of the bindings of a multi binding, keeps none.

The way back of a two way binding is the same: the value of the target is read without a box of its own, and the source keeps the bindings and styles it has.

Tests: `a_value_of_any_type_is_opened_where_it_is_not_plain`, `a_value_between_two_properties_of_one_type_is_not_converted`, `a_value_that_goes_to_no_property_decides_nothing`, `a_multi_binding_takes_what_its_template_bindings_give`, and 6,000 histories chosen by chance that go this way and the one with a conversion, `a_value_that_goes_on_as_it_is_says_what_one_says_that_is_converted`.

The cases had `Tag` alone. New are the content and the header of a control as the content of a presenter, `TemplateBindingContents.produce_content` and `produce_header`, and the content in the way of a compiled theme, `TemplateContents.produce_content`, which has no expression and is not changed by this. (On main that case has an expression.) The themes of the framework bind the content 430 times and the header 100 times, always one way.

| Instructions, `dist`, Apple M3 Pro, five runs in turns, the whole case | Main | Before | This | Factor, main / this |
|---|---:|---:|---:|---:|
| `TemplateBindingValues.produce_template_binding_value_two_way` | 1,166,589 | 1,209,195 | 815,693 | 1.43x |
| `TemplateBindingValues.produce_template_binding_value_one_way` | 387,004 | 369,812 | 292,637 | 1.32x |
| `TemplateBindingContents.produce_content` | 425,132 | 411,591 | 334,345 | 1.27x |
| `TemplateBindingContents.produce_header` | 423,439 | 415,100 | 337,862 | 1.25x |
| `TemplateBindingSetup.setup_template_binding_one_way` | 798,239 | 755,824 | 669,602 | 1.19x |
| `TemplateBindingSetup.setup_template_binding_two_way` | 964,253 | 919,046 | 840,113 | 1.15x |

The content in the way of a compiled theme, `TemplateContents.produce_content`, was counted in another turn with the same settings: main 415,936, with this change 263,052, 1.58x. What it gains against main comes from the list of the template, not from this change.

The other lines of the bindings are within 0.4 % of what they were, but for `compiled_binding_source_comes_and_goes`, which takes one of two numbers 0.7 % apart from run to run, and `fire_local_value_bindings` (2 % less). "Before" has the parts of sections 9.r9-pixels-4, 5 and 7 already. The count was made without the rule for an expression that gives its value to no property; that question comes with the first value of an expression alone.

### 9.r8-styles-1 Filters, facts, types and names: the cases that seemed dearer

The style benchmark was counted with the program as it ships, 147 cases in three turns, with the engine of the original in the same program. After the five
steps that make lists of rules cheaper to find (the filter, the facts of an element, properties, types and the names of classes) no case is above the engine of
the original by more than the turns of one program differ. Two cases of an element that leaves are one and two instructions above it: a border, 1,508 / 1,510,
and a content presenter, 2,139 / 2,140.

Nine cases were above the state before the steps in all three turns, against 57 below it. By chance alone about seven would be, so these nine were counted in ten
more turns of a process of their own. Instructions for each element, the middle of ten turns with the least and the most of them:

| Case | Engine of the original | Before the steps | With them |
|---|---:|---:|---:|
| `selector: nested 2 deep, attach` | 7,274 | 2,225 (2,210 to 2,243) | 2,218 (2,202 to 2,253) |
| `selector: descendant of a class at 10 levels, match` | 18,812 | 11,769 (11,758 to 11,819) | 11,782 (11,748 to 11,820) |
| `selector: descendant of a class at 50 levels, match` | 60,356 | 35,579 (35,535 to 35,608) | 35,615 (35,572 to 35,646) |
| `selector: descendant of a class at 50 levels, no match` | 51,962 | 34,460 (34,427 to 34,476) | 34,479 (34,452 to 34,523) |
| `two styles: the weaker after the stronger` | 9,655 | 5,341 | 5,249 |
| `two styles: the stronger after the weaker` | 10,391 | 6,427 | 6,335 |
| `style: added to a panel` | 7,048 | 5,162 (5,147 to 5,162) | 5,100 (5,100 to 5,146) |
| `style: added to the window` | 7,051 | 5,164 (5,163 to 5,167) | 5,149 (5,148 to 5,164) |
| `attach: ContentPresenter` | 6,543 | 5,396 (5,393 to 5,400) | 5,394 (5,393 to 5,394) |

None is above in every turn. The engine of the original was counted in the turns of all cases, where a process has more behind it, which adds a few percent to
both engines. A case with a place in a table of the engine differs from start to start, as the place follows from the address of a type or an element.

### 9.r8-frame-13 Children that stay are told nothing when another one goes elsewhere

Where the children of a visual, or their order, had changed, the list of its composition children was cleared and each of them was put in again. Each one lost its parent and got it back, and with it all that is below lost the window and
got it back: so all of them were written into the batch, read by the render thread and gone through by the next update pass, for a list in which one child is at another place. With 32 children or more, which have an index for the hit
tests, each one that was put in again also numbered all the others again.

`CompositionVisualCollection::set_all` takes the whole list. While the children are the ones there are, no list is made. Else those who left are told so, the list is put in place of the one before, and those who came get
their parent, after another visual that showed them let them go: the order in the batch is the one it had. A child that stays is told nothing, wherever it goes in the list, and the index of the hit tests is numbered once.

The render thread compares the list it reads with the one it had, to know which children stay in the order they had and which moved (sections 9.136 and 9.r8-frame-2). Each comparison made a hash table of all that stood between the
first and the last changed place. The two lists are read side by side now (`side_by_side` in `child_order.rs`): where they go on with different children, the next one of each list says whether another one was put there, one was taken away, or
one stands in the place of another, and a child that was taken from one place and put at another has moved. No fewer can have moved: at the first of its two places a child that moved stands on the other side of the next one, which stays;
where two do so at the same place, they stand on the other side of each other too. A place that is nothing of this ends the reading, and a table is made as before.

The next frame draws what a child that moved and one that it passed both cover. The pairs are two numbers of the list each, and no longer two references for each child. A list that is read before the update pass has looked at them draws the
one that moved again as a whole, since the numbers are those of the list before.

(Table still to be filled in with the counts of the final state.)

Tests: `children_that_are_put_at_once_are_shown_as_those_of_a_list_that_is_filled_again` runs 40 histories of 40 frames twice, with this and with a list that is cleared and filled again: the drawings, the places that are drawn again and the
children on the render thread are the same, with an opacity, a clip and an adorner below each child, and what is sent is a part of what was sent, in its order. `child_visuals_that_stay_are_not_sent_again_when_another_one_goes_to_another_place`
counts what is sent for 4 and for 40 children. `many_composition_visuals_in_any_history_are_shown_and_hit_as_the_visuals_are` has so many children that they have an index. `lists_that_are_read_side_by_side_say_the_same_as_a_table`
compares 5,000 lists with other orders, new and missing children.

**Other backends.** It is in `ferroui_base`, before a frame reaches a backend: nothing to do in any of them.

### 9.r8-frame-15 An adorner follows a place

The render thread shows an adorner where the visual it adorns is, so that the border of the focus stays on a control that is scrolled or animated there. For that the adorned visual had to have a composition visual, and its parent got one too. In most controls nothing
else needs one: the visual that clips a few drawings to its bounds is an item of the visual that shows it (section 9.115). The first focus of a control therefore made two composition visuals with all they hold on both threads, took the drawings of the control out of
the list they were in, and from then on each frame visited them.

**The place.** An adorner is given the composition visual that shows the adorned visual, and where that is in it: `AdornedPlace::Within`, the corner, and the rectangle to which the visuals between the two cut it, which have no composition visual either.
`AdornedPlace::Itself` is the visual itself, where the adorned one has a composition visual for another reason, and `AdornedPlace::Nowhere` hides the adorner of a visual that left its tree. The render thread puts the place before the transforms it follows, and the cut
after the clips of the visuals above. What moves by itself on the render thread, an animation or a scrolled page, has a composition visual, and the adorner moves with it there as before.

**What changes the place.** `Adorners` of the renderer has the adorners with what they follow. An update pass that looks at a visual asks whether it came or left as an adorned one, or whether it moved or cut something else and places are told through it, which the
marks of section 9.41 say. A visual that gets a composition visual asks the same. If one did, the places are found again at the end of the passes of the frame, and only another place is sent. A frame without an adorner asks whether there is one.

`Visual::adorn` says whom an adorner follows, in place of the property of its composition visual, and shows the adorner there at once. A visual that leaves its tree is looked at when it says so, as no pass comes to it. `CompositionVisual::adorned_visual` of such an adorner still gives the composition visual of the adorned visual, and makes it for whoever asks.

**The layer of the adorners** was taken to be at the corner of the composition visual that holds it. It is where its manager is, and a manager without a composition visual may be anywhere in one: the adorners of such a layer were shown and cut as far off as the manager is
from the corner. Both are told from the layer now.

(Table still to be filled in with the counts of the final state.)

Tests: `an_adorner_follows_a_visual_that_has_no_composition_visual` moves what is above the adorned visual, gives it a composition visual, asks for that of the adorned one, and takes it out of the tree and back. `adorners_in_any_history_are_where_the_visuals_are_that_they_follow`
compares the picture of 2 x 9 x 40 random histories, with layers, clips, moves and children that leave and come back, with one that is painted from the visual tree.

**Other backends.** It is in `ferroui_base`, before a frame reaches a backend: nothing to do in any of them.

### 9.r8-frame-16 What was read back is listed for those who read the list

`ReadbackIndices` lists which readbacks the latest revisions wrote (section 9.49), so that the index of the hit tests of a visual with many children reads the children that changed and no others. It listed up to 4 096 entries of 16
bytes, whether there was an index or not. Every program that ran long enough held 64 KB for it on the render thread, and each time the list had doubled was a block that an operation seemed to leave behind.

Each index is a reader of the list now (`ReadbackIndices::reader`). It says up to which revision it heard. The render thread drops what all of them heard before it writes the next revision, and lists nothing where there is no reader, which
is a window in which no visual has 32 children with composition visuals of their own, or where no hit test came yet. An index that hears in each frame, as with a pointer that moves, finds its frame there and nothing older. The list ends
with its readers: they are counted by reference, and nobody has to sign off.

A reader that sleeps while others change is behind by more and more. The list is never longer than the compositor has objects, each readback being that of an object: a reader whose revision has left it has more entries behind it than there
are readbacks, and is told that the list does not know. It then reads each readback it follows, as before. What was written while nobody read is answered in the same way.

An index is made by reading every child, and hears from that revision on. It read every child once more at its first question, since it began at revision 0.

(Table still to be filled in with the counts of the final state.)

Tests: `what_was_written_is_kept_for_those_who_did_not_hear_of_it` has two readers of different habits, one that leaves and one that comes after revisions that were not listed. `the_list_of_written_readbacks_is_as_long_as_what_was_not_heard_of`
goes through 400 frames of 20 children that move, with an index and without. `a_reader_that_sleeps_through_many_frames_misses_no_readback` sleeps through 600. `a_hit_test_index_that_hears_the_written_children_finds_what_one_that_reads_every_child_finds`
compares random histories, as before. `a_child_that_changes_among_many_does_not_have_the_index_read_the_other_children` expects no second reading after the index is made, where it expected one.

**Other backends.** It is in `ferroui_base`, before a frame reaches a backend: nothing to do in any of them.

### 9.r8-frame-17 One child that shows something else is listed and sent alone

A composition visual shows what is below its visual down to the next composition visuals: the drawings of the visuals between, and those composition visuals (section 9.42). Of a long panel in which a
child came, left or showed something else, that child alone is listed again (section 9.134), but only while drawings were all that changed. Where a visual got a composition visual of its own, as one does at its first focus, its first
opacity or its first animation, or where one with a composition visual came or left, the whole of the panel was looked at, two lists were made, and the render thread read all of the second one: the work of one control in one of 80 rows
was that of all rows.

**The UI thread.** A visual that gets a composition visual is noted by the visual that shows it (`note_shown_apart`), as is one that leaves with it (`note_child_visual_left`). `list_noted_children` lists the noted children, and what
they show takes the place of all that stands between the entries of the neighbours that stay: a range of the drawings and one of the composition visuals (`ReplacedEntries`). An entry before or after is looked for once along the list,
however many children are noted. The shadow of a child is an entry just before it and goes with it. Children that change places below a visual without a composition visual, or get another Z index there, are noted when they say so, and not in the next pass:
between the two something may ask for a composition visual, for which the list is made between its neighbours as they are. The whole list is made again where children have a Z index, where the notes are more than half of the children, and where a list has no
drawings and few children.

**The batch.** `ServerListProxyHelper`, the list of every collection of composition objects, wrote all of its items for any change. It keeps how many items at its start and at its end are those the render thread has, and writes these two numbers and the
items between. `CompositionVisualCollection::replace_ranges` has the order of section 9.r8-frame-13: those who left, the list, those who came.

**The render thread.** `ServerList` puts the items into the range. The visuals as the walks have them, the table of their bounds (section 9.48) and the order that says who was painted before whom (section 9.136) are changed in that range alone. A child after it gets
another number, and the bounds of 64 children are united again where one of them is another one.

A debug build makes the whole list after each of these and compares the two.

(Table still to be filled in with the counts of the final state.)

Tests: `composition_work_of_a_child_that_gets_a_visual_of_its_own_is_its_own` counts the visuals that are looked at and the items that are written where one of 100 children gets a composition visual, leaves with it and comes back, with drawings around it and
with composition visuals around it. `many_children_that_get_composition_visuals_in_any_history_are_shown_and_hit_as_the_visuals_are` runs random histories in which visuals are asked for a composition visual between two frames.
`a_list_that_is_changed_child_by_child_is_the_one_the_render_thread_has` changes a list up to five times before a batch, 500 times. `lists_that_are_read_side_by_side_say_the_same_as_a_table` leaves out any part of what is the same at both ends.

**Other backends.** It is in `ferroui_base`, before a frame reaches a backend: nothing to do in any of them.

### 9.r8-frame-18 What is not in the place that changed is asked for once

**Between child visuals.** A composition visual paints its drawings and its child visuals in one order (section 9.42). A frame walks the child visuals that meet the place that changed, and leaves the others out by the table of their bounds (section 9.48). The
drawings between those that are left were looked through child by child: for each child a range of one or two drawings, a transform and a clip that were made for it, and the question whether they are seen. Nothing is drawn between two children that are left. All
drawings that stand before them are one range now, and the bounds that are kept of 64 drawings and of 4,096 (section 9.90) answer for them together.

**A tick without a change.** While something may still come the render thread ticks with the display, and most of those ticks find nothing. Such a tick walked the tree of each window as far as its root, set up a list for the batches that wait and copied the list
of the windows twice. It counts the batches now, and a tree is walked where its root was told of a change, which is what the walk asks at each child of a visual with many children.

(Table still to be filled in with the counts of the final state.)

Tests: `the_items_between_child_visuals_that_are_left_are_one_range` counts the ranges that a frame looks through below 40 and 90 rows. `items_between_child_visuals_that_are_left_are_drawn_as_where_none_is_left` compares 200 random frames with those of a walk
that comes to every child. `a_tick_that_changed_nothing_walks_no_tree` counts the walks of ticks with a change and without.

**Other backends.** It is in `ferroui_base`, before a frame reaches a backend: nothing to do in any of them.

### 9.r8-motion-26 A write parts at the comparison of the two values

What sections 9.r8-motion-18 and 9.r8-motion-23 cost, and what of it was not theirs. The questions they ask are for types whose clone or comparison may be code of a program. A number, a structure of FerroUI, a text and a family of fonts state that they have none, and still a write of one had 2 to 6 instructions more and a read of a text 14.
Both came from the form of the code, not from a question:

- A write gave back the value before and an `Option` of the clone for who is told. Two ways end in one result there, so the answer of the comparison is kept as a flag over the write and asked again behind it. The write tells the change in the branch that found it now.
- A read decided first whether to copy and then whether to hold, and both ways ended at one clone. The place of a text was then asked twice whether a text is there. A value that needs neither is cloned at the first line now, and nothing meets behind it.

Counted before this commit, M3, `dist`, the least of three runs, instructions for a write of another value and of an equal one, main / the third round / the fourth round: number 229; 117 / 146; 69 / 148; 75, structure 234; 132 / 153; 88 / 156; 90, text 1,177; 623 / 1,061; 570 / 1,065; 573, family of fonts 321; 139 / 218; 83 / 218; 85. `get_local_values` 118,563 / 70,962 / 72,362, `get_default_values` 34,960 / 25,760 / 26,060. It compiles with its tests; its own count and its tests have not run yet.

The types that state nothing keep the price of the repair: a brush, a counted value and a type of a program ask the generation of the store once, or lend their slot.

### 9.r8-motion-27 A value of its own memory takes the place of the one before

The values of the types few properties have (`styled_value!(shared ...)`: lists, tuples, `Box`, `Arc` and about sixty types of the libraries) are kept as one pointer to a `StoredShared`, the value on the heap beside the number of those who have it. The store has one copy of its code for all of them. A write made that memory first, in
`into_storage`, and compared then. With a list of two numbers an allocation with its release is about 430 instructions, and there were two pairs for an equal list: that of the list, which its writer makes, and that of the store.

`StyledValue::into_storage_unless` gives the value to the store before it has memory (`UnboxedShared`: the same form, a head and the value, in the memory of who writes it). `ValueStore::write_in_place` looks for the value of the property, in its slot or in its effective value, and, where the property is the only one that has it:

- one more takes the value before and compares the two. Then it asks the generation of the store, as for every value whose comparison may be code of a program (section 9.r8-motion-23). An effective value is lent while it is compared, as before, so that code cannot write it;
- exchanges the two values in their memory. An equal value takes the place as well: two values that are equal need not be the same, and a read after a write gives the one that was written;
- tells the change if they differ. Who is told has the new value through the one more that has it, and the value before from the memory of the writer. A write from there finds that one more has the value, and gets memory of its own.

In every other case the value is given back and moves into memory of its own, by one function for all types. Such are the first value of a property, a value under an animation, one with a base value of its own and one that is coerced. A property that is checked asks its check with the value where it is, once. A value in a box (`set_value_untyped`, a binding, .NET) takes the same way after the clone out of its box.

Counted before this commit, M3, `dist`, the least of three runs, instructions, main / the third round / the fourth round: a list over another one 1,137 / 1,301 / 1,318, over an equal one 578 / 1,024 / 1,041. It compiles with its tests; its own count and its tests have not run yet.

`value_of_its_own_memory_tests.rs` holds that the place stays the same for each kind of value, that a value somebody else has is not touched, that both values stay what they are while who is told of them writes the property again, and that each value is released once. The tests of section 9.r8-motion-23 have a list as one of their kinds.

### 9.r8-motion-25 A step of a transition makes no animator

A transition keeps a function for the value between two (`TransitionSteps::between`). For twelve kinds, among them numbers, colors, thicknesses and points, this function made a new animator in every frame, called its calculation and dropped it. An animator has a list of key frames, which the calculation does not read.

The compiler removes all of it in a program that aborts on a panic, so the shipped build never showed it. In a program that unwinds the empty list stayed: 15 instructions to make it and call its release, 15 to release it. The benchmarks of the gate are such a program, because a test program unwinds in every profile, and so is an application built with `dist-unwind`. The steps are the calculation of the animator itself now (`DoubleAnimator::interpolate_core`), as those of brushes and effects were already.

Counted on the M1 in `dist-unwind`, two runs in turns, 251 cases on each side, instructions, before / now: `TransitionBenchmark.new_transition` with 10 frames 2,828 / 2,528 (1.12x), with 100 frames 16,599 / 13,599 (1.22x). No other case rose by more than 0.3%. In a program that aborts on a panic nothing changes that a count sees.

A repair is therefore counted in both builds. A number that is lower in the shipped build alone says that the compiler took the work away there, not that nobody asks for it.

### 9.r8-motion-17 A subject with one observer has no list

`LightweightSubject` kept its observers in a list that is allocated for the first one and given up with the last one, so that a transition or a binding that comes and goes paid for 80 bytes each time. Nearly every subject has one observer at a time: the source of a binding, the progress of a
transition. That one is kept in the subject itself. When a second one comes, both go into the list, in the order of their coming, and stay there until the last one has left.

A first form of this change was counted in the build that aborts on a panic: `TransitionBenchmark.new_transition` 2,306 with 10 frames and 11,847 with 100, main 2,506 and 12,407. This form compiles with its tests; its own count and its tests have not run yet. `EventRaise` and `SubjectTell` are the cases for it.

The bytes of a subject with its counts, main / before / now: 64 / 32 / 48 without observers, 160 / 112 / 48 with one, 160 / 112 / 128 with two (calculated from the sizes of the types).

`a_list_is_made_for_the_second_observer_and_not_for_the_first`, `a_change_of_the_observers_counts_from_the_next_value_on`, `the_only_observer_may_leave_while_it_is_told` and `the_end_is_told_to_every_observer_once` compare what the observers hear, and in which order.

### 9.r8-motion-21 A value is asked for its type once

A binding of a path finds a member of its source by name: in a model that is registered, in an object of the class hierarchy, or by the metadata of the type. `markup_types_of` asked the value for its object first and then for its type; `ValueTypes::as_object` asked for the type twice, once in the
comparison with the handle of the root class. A boxed value answers in two calls through its table, for the value it stands for and for the type of that one, and since the function that was in the table for both is gone (docs/binary-size.md, section 4.40) each question is three to six instructions longer than in main. The type is
asked once now, and handed to a function that takes it. The reference to the root handle still comes from the checked conversion.

Counted before this commit, M3, `dist`, the least of three runs, instructions, main / before: `method_accessor_match` 476 / 517, `inpc_accessor_match` 485 / 526, `match_accessor_new` 1,219 / 1,294, `match_accessor_old` 2,237 / 2,353, `method_accessor_start` 4,860 / 5,034, `inpc_accessor_start` 3,018 / 3,117. It compiles with its tests; its own count and its tests have not run yet.

`the_object_of_a_value_is_found_through_whatever_stands_for_it` reads the object and the types of handles of the root class, of a class and of an interface, of references to an element that is there or gone, of handles that may be missing, of a member of an enumeration, a structure, a model, a number and a text, each by itself
and through a value that stands for it, and compares it with the object by reference. `a_value_is_asked_for_its_type_once` counts the questions. The framework gate has `ValueObjects`: the object of a value of five kinds, and whether it is the same one as another.

### 9.r8-motion-20 Three reads and a coerced write do nothing twice

What was left above main after sections 9.r8-motion-7 and 9.r8-motion-12. The nearest holder of an inherited value was asked, and the walk over the holders behind it joined with `Option::or_else`: the compiler left that function where it is and moved the value through the stack for it, 18
instructions for a brush. A value that is found is returned at once now, and the walk is the last call. A read into a box of a value that a template gives asked for its place, which looks at the styles as well, before it took the box; the part of the template is read directly now. A write of a coerced value
looked at the rare part of the effective value twice, each time with the check whether there is one, and kept its place over the write; it looks once now.

Counted before this commit, M3, `dist`, the least of three runs, instructions, main / before: the value of a template read into a box, number 527 / 530, handle 555 / 561; an inherited brush 611 / 627; a coerced number `set_coerced_int_property_local_value` 39,493 / 40,574. It compiles; its own count and its tests have not run yet.

### 9.r8-motion-22 A property has room for handlers from the first one on

Every property has an observable of its changes, in a block of its own because the properties that are added to other owners share it. A list of handlers was all it had. Since then the class each handler is for came beside it, in a small vector with room for four, and the routes that are kept for the classes
of the objects: 152 bytes for each property where it was 32. A thread has every property of the types it uses, and most of them never have a handler.

The handlers, their classes, their routes and, with a language binding, their effects are one block now, which is made with the first handler. A change of a property that never had one looks at one pointer, as before. The order of the handlers, when a route is given up, and what `has_observers` answers are the
same.

Counted before this commit, M3, bytes, main / before: a thread with its first animation 72,656 / 80,720, ten threads 645,760 / 726,400. That a thread has about 20,000 bytes fewer with it is calculated. It compiles with its tests; its own count and its tests have not run yet.

`a_property_has_room_for_handlers_from_the_first_one_on` compares what is told and answered before the first handler, with several, and after the last one went.

### 9.r8-motion-28 No list of animators until one is registered

`Animation::can_animate_property` asks first whether an application registered an animator for the type of the property. Section 9.r8-motion-1 put what is registered into an object of its own, so that an animation that has read its key frames sees by the pointer whether that is another one now. The object was made at the first question of a thread and stayed empty in nearly every
program, and each question went through it.

It is made with the first animator that is registered now. Until then the thread keeps nothing for it, needs no function that runs before the first question, and a question ends at a pointer that is null.

Counted before this commit, M3, `dist`, the least of three runs, instructions, main / before: `can_animate_lookup` 57,333 / 60,034. It compiles with its tests; its own count and its tests have not run yet.

## 10. Y-X Banded `PixelRegion`, Exact Dirty Regions, Opaque Occlusion Culling & Overlay Slicing (#2489)

Milestone `0.7.0` introduces `PixelRegion` (`src/FerroUI.Base/pixel_region.rs`) as FerroUI's zero-UI-dependency Y-X banded integer region solver (0 heap allocations for up to 12 disjoint Y-bands, Miri strict-provenance verified raw-pointer scanline sweep outperforming `SkRegion` by **1.47×** on x86_64 and **1.38×** on ARM64 for 128-cell grid unions). See [regions-and-overlays.md](regions-and-overlays.md) for full architecture, benchmarks, and platform backend details:

- **Exact Dirty Regions & Vello 16×16 Active Tiles (#2496)**: `IDirtyRectTracker::dirty_pixel_region()`, non-diagonal high-rect-count decomposition in `RegionDirtyRectTracker` / `MultiDirtyRectTracker`, and `VelloActiveTileMask` + `debanded_clear_rects` across Vello GPU, Hybrid, and CPU sinks prevent scattered opposite-corner cell updates from inflating to fullscreen clears.
- **Front-to-Back Opaque Occlusion Culling (#2497)**: `CompositionOptions::use_opaque_occlusion_culling` (on by default) subtracts conservatively opaque `SpriteVisual` / `CompositionSolidColorVisual` inscribed pixel rectangles front-to-back via `PixelRegion::difference_ltrb` and terminates traversal early when `visible_dirty` empties, skipping GPU draw recording for completely covered background visuals.
- **Debanded Linux Surface Regions (#2498)**: Wayland (`wl_surface.damage_buffer`, `set_opaque_region`, `set_input_region`) and X11 (`XFixesSetWindowShapeRegion` with 16-rect stack buffers) consume minimal non-overlapping `PixelRegion` bands directly.
- **Demand-Rooted `NativeControlHost` Overlay Slicing (#2499–#2504)**: `OverlaySlicePlanner` folds non-intersecting post-host visuals onto the base GPU surface, merges non-conflicting overlay layers, and splits sparse corner widgets into tight GPU tiles (>50% pixel savings) with exact `PixelRegion` pointer/touch pass-through and +0 B binary-size cost for apps without `NativeControlHost`.

### 9.r8-controls-18 An element that has nothing of its own ends without looking for it

An element that ends called the end of its store of values and that of the cell beside it, and each made room for what it might find. A new element has no value, no state of styles and nothing from a template, and many that end
have only one of these. The two are asked for in the code of the element now, one word each, and what is there goes in functions of their own (`ValueStore::let_go_of_values`, `SideCell::let_go`).

A list of handlers counts its owners itself (`SharedState`): nobody has a weak reference to it, so the count of those is gone and its block is a word smaller. One that ends gives each handler to its type by reference instead of a copy of its two words.

What is released, and in which order, is as before.

Instructions, on an M1, together with the two steps after this one, main / before / after, as it ships, three turns: Border 477 / 502 / 464, TextBlock 502 / 527 / 489, Button 1,339 / 490 / 452, StackPanel 1,238 / 1,305 / 1,238. In a test program, which unwinds, main / after: 564 / 506, 592 / 533, 1,444 / 502 and 1,355 / 1,300.

Tests: `what_an_object_has_is_released_once_when_it_ends`, `a_list_that_ends_releases_each_handler_once`.

### 9.r8-controls-19 The places of an event's route end in the loop over them

In a program that unwinds a panic has to find what is left of a place of the route that ends. The compiler made the end of a place a function for that, and it was called for every element on the way, those that heard nothing too. Every test program unwinds, whatever its profile says, and the gate of the benchmarks is one; a program that ships aborts and has the end in place either way. So a line of the gate and the same line in a program that ships are two measurements.

The places end in the loop now (`let_go`, `event_route.rs`). Taking each out of the list to end it there was not enough: the clean-up finds a value in memory, so each place was copied to the stack first, which costs as much as the call. The loop keeps the address of the place whose handler is still to be released and that of the next one, and the clean-up starts there.

The place that marks an element is written where it stays, in the loop of the walk up, and takes the handle of that walk (`EventRoute::add_marker`). An element without handlers of its own is passed without a call (`Interactive::add_own_handlers`), and whether two targets are one is asked by their address (`Ref::ptr_eq`).

Not counted yet in this form. The form before it, on an M1, in a test program, main / after, instructions: a class handler of another class 3,720 / 3,859, a class handler 4,872 / 4,499, a handler of each element 4,800 / 4,626, nobody listens 213 / 194.

Tests: `a_route_that_ends_releases_each_place_once`.

### 9.r8-controls-20 A node of the reactive runtime that ends is looked for twice

An effect that ended was looked for five times, each time with a borrow of its own: whether it lives, what it owns, its sources, its followers and those who hold it. It is looked for before its cleanups, which are code of a program and may end it, and once after them. What it holds is released when the borrow is over (`Runtime::dispose`).

Instructions, on an M1, together with the two steps before this one, main / after: 1,000 rows that leave 977,169 / 953,599 in a test program, which unwinds, and 965,332 / 903,297 as it ships; 4,000 rows 3,909,697 / 3,814,127 and 3,884,260 / 3,646,479. The time was 48.5 / 52.2 microseconds for 1,000 rows in the test program and 47.7 / 48.6 as it ships.

Tests: `an_effect_that_ends_is_looked_for_twice`, `what_a_node_holds_may_use_signals_as_it_is_released`, `a_handle_does_not_answer_for_the_signal_that_has_its_place_now`, `an_effect_in_the_place_of_one_that_waited_runs_for_itself`.

### 9.r8-controls-15 A corner radius makes no composition visual

A content presenter wrote its corner radius to its composition visual whenever it changed, and asked for that visual in the way that makes one where there is none (section 9.41). When a button leaves its window, its resources
are not found any more and the radius goes back to 0: the presenter got a composition visual, was placed among those around it, and lost it a moment later when it left the visual tree. That was the larger part of what a button
that leaves a window costs more than one that leaves a tree without a compositor. The same visual stayed with a presenter whose radius changed while it was shown.

The radius is written where the other properties of the presenter are written to its composition visual, if it has one (`synchronize_composition_properties`). Where the presenter clips and has none, its clip is an item with the
corners, as section 9.115 says. A composition visual that was made for something else cuts with the corners of the moment: one that was made before the presenter clipped or had a radius was a visual without corners for good. So each
composition visual of a presenter can have corners now. One that has none is for the compositor the draw list visual it wraps: its pixels are moved when it is scrolled, and it is not drawn again for another size
(sections 9.131 and 9.152).

What a program can see: `Visual::has_composition_visual` says that such a presenter has none, a class derived from the presenter that overrides `create_composition_visual` is not called for a corner radius, and a renderer
of a program is not told of a visual that was made for one. Who asks for the composition visual of a presenter gets it as before. In the original each visual has one from the beginning.

Counted once, on an M1, together with `BorderVisual`'s answer about its class, before / after: a Button that leaves a window 37,268 / 23,624 instructions and 22.4 / 4.2 blocks, a page of 1,000 elements 9.1 % fewer instructions, 4.7 % with the frame that follows. The frames of the scenes are not counted yet.

Tests: `a_content_presenter_cuts_with_the_corners_it_has_after_any_changes` (random changes of the clip, the radius, the opacity and the place, beside a presenter that asks as before),
`a_presenter_shows_its_corners_after_any_changes` (the pixels, beside those of a new window).

### 9.r8-controls-9 A subtree that leaves asks for a layout once

Each element that is detached from the logical tree becomes invalid and asks for a measure where it goes: it may stay in the visual tree, or come back. It found its source, the layout manager and the renderer, was checked,
took a place in the queue of the one and a place in the sets of the other, which it lost again when its visual parent left in the next step. In a window with the layout manager and the renderer of the framework the first element of
a subtree goes this way. The others are in the same tree and take their places in the queue (`Leaving::queue`, `LayoutManager::queue_left`): the same places in the same order, so each `Measure` and `Arrange` comes as
before, and `IsMeasureValid` and `IsArrangeValid` say the same at each moment. The renderer hears of them at the beginning of the next layout pass, if they are in the tree still. It draws after that pass, so nobody can tell.

Where a program has a layout manager or a renderer of its own, each element goes the whole way: only the renderer of the framework says that it waits (`IRenderer::waits_for_layout`).

Tests: `what_leaves_is_measured_and_arranged_as_if_each_had_asked_for_itself` (random programs: leave, come back, another parent, the logical parent alone, another size during the pass),
`a_renderer_of_a_program_hears_of_each_that_leaves_at_once` (the same programs, with what the renderer hears between everything else), `a_subtree_that_leaves_asks_for_the_layout_manager_once`,
`a_layout_manager_of_a_root_in_a_window_hears_what_is_below_that_root`.

### 9.r8-controls-10 The resources of an element are looked up for one theme variant

An element that leaves or comes has all its resources looked up, up to 14 for the text box of a theme. Each look-up read the theme variant of the element from the property store and compared the value that was found with a copy of
the one before. The variant is read once and again after somebody was told of another value, as a handler may have changed it. The entries are put into one list with their order in it, where there were
two.

Which resource is looked up, when, in which order, and who is told is as before.

Tests: `the_resources_of_an_element_are_looked_up_for_its_theme_variant_of_the_moment`; `ResourceBinding` in the tests of the styles compares the variant with that of the element at each look-up.

### 9.r8-controls-16 Another place of an element is found out once

`Visual::set_bounds` left out bounds that are what they were, and the function that sets a property and raises the change compared them once more. The change is raised from there.

Not counted yet.

### 9.r8-controls-14 Controls state that they react to no inherited value

Section 9.101 leaves out the raise of an inherited value on an object where no class reacts to it and nobody listens. A class that says nothing of its change handler counts as one that may react to anything. The controls of the
library stated what they react to for the calls from .NET alone (`binding_reactions`), as each statement is a function in the program. So in Rust each inherited value that changed above a button, a scroll viewer or a text box
was raised on it, through the handlers of all its base classes.

27 classes react to no property that inherits, and say so now (`InheritedReactions::NONE`), and `ContentPresenter` reacts to the layout rounding alone. All share one function, so nothing is added to a program for each. With the
language binding the statement for all properties holds, as before.

Not counted yet.

A class of a program that says nothing hears every change as before, also below a class with a statement, and so do a class handler, a listener and a binding.

Tests: `a_class_without_inherited_reactions_compares_with_no_inherited_property` reads the handler of each such class and the registrations of all inherited properties. `a_handler_without_a_statement_hears_every_inherited_change`,
`a_class_handler_hears_every_inherited_change`, `a_listener_hears_every_inherited_change` and `a_binding_to_an_inherited_value_follows_it` do so on a `Button`, a `TextBox` and a `ContentPresenter`, and on classes below them.
