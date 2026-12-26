# FerroUI.DotNet: The Generated, Binary-Compatible .NET 11 API over the Shared-Memory C ABI of FerroUI

## 1. Executive Summary

`FerroUI.DotNet` is an automatically generated, **100% API- and binary-compatible** implementation of the public API of the official packages (`12.2.1`) targeting **latest stable .NET 11 (`net11.0`, SDK `11.0.101`)**, powered underneath by **FerroUI's native Rust engine** through the fastest shared-memory **FerroUI C ABI**.

Unlike traditional wrapper bindings (`FerroUI.Bindings`), `FerroUI.DotNet.*` ships as a **bait-and-switch NuGet package suite** whose compiled assemblies carry the exact assembly identities of the official packages (`Avalonia.Base`, `Avalonia.Controls`, `Avalonia.Desktop`, `Avalonia.Markup`, `Avalonia.Markup.Xaml`, `Avalonia.Themes.Fluent`, `Avalonia.Themes.Simple`, `Avalonia.Controls.ColorPicker`, `Avalonia.Fonts.Inter`, `Avalonia.Skia`, `Avalonia.Headless`, etc., public-signed with `PublicKeyToken=c8d484a7012f9a8b` and `7ecde292c616a9f3` for `Avalonia.Remote.Protocol`). Existing applications, XAML views, ViewModels, third-party libraries, and **ControlCatalog** compile and execute unmodified directly on FerroUI's native Rust visual tree, layout engine, styling system, themes, windowing backends, and GPU/software rendering backends—while also exposing **every Rust crate of FerroUI** (187 in the catalog of 20 December 2026: Vello, ProGPU, ProGPU.Rust, Quartz, Direct2D, TreeDataGrid, Dock, Charts, LiveCharts, Edit/TextMate, Markdown, WebView, Pdf, Inking, Motion, Media/Camera/Video/Qr, Media3D/Rendering3D, Pretext, ProTranslate, Reactive/ReactiveUI/DynamicData/Splat, WinUI/Material/MacOS themes, DevTools, HotReload, MCP, etc.).

The whole boundary on one page, with diagrams, costs, lifetimes, and links to the code and the proofs, is [the map of the boundary](dotnet-boundary-map.md). It is written from a model that the gate compares with the code: a change of a boundary changes the model, the code and that page in one commit. [The map of performance](performance-map.md) has every benchmark of the repository as a workload over the same model, with what limits it and what would change that.

[The guide to build configurations](dotnet-build-configuration.md) says what to set for an application that is to be small or to start fast, and how to build the native library.

---

## 2. Mandatory Requirements Traceability Matrix

Every requirement specified for this solution is mapped to a verifiable architectural invariant and acceptance gate:

| ID | Mandatory Requirement | Architectural Solution | Verification Gate |
|---|---|---|---|
| **MR-01** | **Fastest FerroUI C ABI with full memory sharing** | Multi-tier shared-memory interop: (1) Lock-free `FerroSignalTable` (`Volatile`/`Interlocked` over pinned `values`/`versions`/`dirty`/`changed`/`kinds`); (2) Shared-memory `FerroFrameBuffer` (`ferro_frame_commit_bytes`, 8-byte aligned records); (3) Values of properties are memory both sides own (section 2), and what a drawing draws goes through a ring in shared memory (`ferro_avalonia_ring_*`), many records with one call; (4) The pixels of a rendered frame, read where they are (the bitmap of FerroUI); (5) Versioned function-pointer table `FerroAvaloniaApiTable` invoked via `delegate* unmanaged[Cdecl, SuppressGCTransition]` (callback-safe leaf reads) and `delegate* unmanaged[Cdecl]` (callback-capable writes); (6) Single `[UnmanagedCallersOnly]` `FerroDispatcher` trampoline with zero per-subscription `GCHandle` allocation; (7) UTF-16 `ferro_set_str16` without transcoding; (8) Handles as plain numbers of 64 bits, without an object for each. | `call_overhead` + `FerroUI.Avalonia.Benchmarks` + `scripts/perf/gate.py` |
| **MR-02** | **The whole public API, generated automatically** | Deterministic .NET 11 generator (`bindings/dotnet/tools/FerroUI.Avalonia.Generator`) inspecting the metadata of the official packages 12.2.1 via `System.Reflection.Metadata` + `bindings/model/ferroui-api.json` + FerroUI Rust crate catalog. Emits 100% of public/protected types, members, generics, constraints, attributes, `StyledProperty`/`DirectProperty`/`AttachedProperty` registrations wired to compile-time `FerroPropertyId` constants, `RoutedEvent` registrations wired to `FerroEventId`, and `TypeForwardedTo` entries. Merged via `partial` types with the handwritten part of a class, which only becomes smaller (rule 10). | `bindings/dotnet/tools/FerroUI.Avalonia.ApiCompat` asserts **100.00%** public/protected type & signature parity across all 29 assemblies (`1,806/1,806` types, `14,785/14,785` members, `87/87` identities, `0` issues on both `lib/` and `ref/`). |
| **MR-03** | **Use FerroUI and ALL its windowing & rendering backends** | `bindings/dotnet/native` (`ferroui-avalonia-native`) exposes full runtime backend selection and capability probing (`ferro_avalonia_capabilities`, `ferro_avalonia_init_backend`, `ferro_avalonia_headless_*`) covering ALL 12 windowing backends (Auto, Headless, X11, Wayland, Win32, MacOSNative, Android, iOS, Browser, LinuxFramebuffer, HeadlessVnc, WinUI) and ALL 13 rendering backends (Auto, Skia, VelloCpu, VelloHybrid, VelloGpu, ProGPU, ProGPURust, Quartz, Direct2D, Vulkan, Metal, OpenGL, HeadlessStub), plus all 5 themes (Fluent, Simple, WinUI, Material, MacOS). | Backend selection, capability matrix, and headless/Skia/Vello rendering tests. |
| **MR-04** | **Target latest stable .NET 11** | `bindings/dotnet/global.json` pinned to `.NET SDK 11.0.101` (`.NET 11.0.1` GA), `<TargetFramework>net11.0</TargetFramework>`, C# `latest`, `<AllowUnsafeBlocks>true</AllowUnsafeBlocks>`, 0 warnings across all projects of the solution, and CoreCLR Composite ReadyToRun (`.mibc` / Partial R2R) and NativeAOT `DirectPInvoke` presets in `FerroUI.DotNet.Deploy.targets`. | `dotnet build -c Release`, `dotnet run` tests, local NuGet feed restore/build/run on `.NET 11.0.1`. |
| **MR-05** | **Bait-and-switch packaging & binary compatibility under `FerroUI.DotNet.*` NuGet packages** | (1) **Compile-time Bait**: `ref/net11.0/Avalonia.*.dll` reference assemblies containing 100% API metadata with exact upstream assembly names, versions (`12.2.1.0`, `0.7.0.0` for DesignerSupport), and OSS public-signed strong names (`PublicKeyToken=c8d484a7012f9a8b`, `7ecde292c616a9f3` for Remote.Protocol). (2) **Runtime Switch**: `lib/net11.0/Avalonia.*.dll` + RID-specialized `runtimes/<rid>/lib/net11.0/Avalonia.*.dll` + `runtimes/<rid>/native/libferroui_avalonia.*`. (3) **Transitive Replacement**: `buildTransitive/FerroUI.DotNet.targets` intercepts transitive upstream `Avalonia.*.dll` assets so third-party NuGet libraries transparently bind to FerroUI-backed assemblies. | Binary drop-in test (`FerroUI.Avalonia.BinaryCompatTest`): compile `UpstreamPlugin` strictly against the official packages `12.2.1`, run unmodified `UpstreamPlugin.dll` on packed `FerroUI.DotNet.*` packages from a clean cache. |
| **MR-06** | **Access to ALL crates FerroUI has & compatibility with ongoing C ABI work** | (1) Automated Rust workspace crate catalog extractor (`scripts/generate_ferroui_crate_catalog.py`) indexing every FerroUI workspace crate (on 20 December 2026: 187 crates, 12,129 public types, 68,301 public functions) into `bindings/dotnet/model/ferroui-crates.json` without mutating format-1 `ferroui-api.json` or breaking `capi_conventions.py`. (2) Complete `FerroUI.DotNet.*` NuGet suite (`FerroUI.DotNet`, `.Desktop`, `.Headless`, `.Themes.Fluent`, `.Themes.Simple`, `.Themes.Extras`, `.Fonts.Inter`, `.Controls.ColorPicker`, `.Backends`, `.Crates`, `.Native.linux-x64`) exposing typed runtime accessors & catalog metadata for every crate family. (3) Forward-compatible with `#2095`–`#2153`, `#2110`–`#2114`, `#2069`–`#2093`, `#2174`–`#2177`, and `#2231`–`#2234`. | Crate coverage audit verifying that every workspace crate is in the catalog & accessible via `FerroUI.DotNet.Crates`; `capi_abi_check.py`, `capi_conventions.py`, `size_gate.py all` pass with 0 problems. |
| **MR-07** | **Benchmarked using FerroUI gates** | Emits FerroUI `scripts/perf/gate.py` `CAPI {...}` protocol lines alongside `ferroui-capi` `call_overhead` baseline. Measures direct Rust vs C ABI vs `FerroUI.DotNet` shim vs shared-memory `FerroSignalTable`, `FerroFrameBuffer`, values in the slots of an element, single-dispatcher events, XAML materialization, and headless Vello layout+render+zero-copy pixel capture, plus GC allocation counts and size gate checks (`+0 B` to core `ferroui-capi`). | `capi_conventions.py`, `capi_abi_check.py --git origin/main`, `size_gate.py all`, `scripts/test_generate_bindings.py`, `cargo test -p ferroui-capi`, `cargo test -p ferroui-avalonia-native`, `call_overhead`, and `FerroUI.Avalonia.Benchmarks`. |
| **MR-08** | **Validated with ControlCatalog** | Full ControlCatalog validation suite (`bindings/dotnet/samples/ControlCatalog`) built strictly against packed `FerroUI.DotNet.*` `.nupkg` packages from a clean local NuGet feed on .NET 11. Boots `ControlCatalog.App`, loads real `.axaml` pages via Roslyn-generated `InitializeComponent()` + `x:Name` fields + runtime XAML loader, exercises all control families, bindings, commands, styles, themes (all 5 themes + Light/Dark), ColorPicker, custom foreign `DrawingContext.Render()`, all backends & the crate catalog, and shared-memory Vello framebuffer pixel verification. | Automated `ControlCatalog --validate-headless` runner passing **23/23** assertions with 6 non-blank pixel-verified renders (12 December 2026). |
| **MR-09** | **Ship-ready packaging, clean artifacts, single draft PR limiting CI usage** | Single reproducible pack pipeline (`scripts/pack_dotnet_packages.sh`) producing the `FerroUI.DotNet.*.nupkg` packages (section 5.3) and verifying clean restore/build/run from a clean local feed. Zero temporary/untracked build artifacts committed (`private-references.py` clean). Single draft PR (`gh pr create --draft`), where FerroUI CI workflows gate on `!github.event.pull_request.draft`. | Clean `git status`, `private-references.py` = 0 findings, local NuGet feed end-to-end install/run test, single draft PR opened. |

---

### 2.1 Mandatory Rules for Every Change

These rules are not guidelines. A change that breaks one of them is not merged, even when it makes a test pass.

1. **The packages stay a drop-in replacement.** The public API is that of the official packages, member for member: names, signatures, attributes, inheritance, defaults and the strong name. Libraries and applications compiled against them run without being compiled again, and their classes can derive from every class they could derive from before. Only what is behind the API changes. The other rules are followed within this one. It is checked by the generator, which reads the official assemblies, by the comparison of the API and the attributes when the packages are built, and by programs compiled against the official packages and run unchanged: TreeDataGrid, the gallery and a large drawing application.
2. **No hacks in C#.** No C# is written to make a test pass. Where an upstream test needs the work of the engine in C#, the test fails and [the report](dotnet-report.md) names it with the reason, or FerroUI is fixed in Rust.
3. **Nothing bypasses the C ABI.** A member of the API is a generated call of FerroUI's C ABI. What the ABI lacks is added to its generator (`src/tools/FerroUI.CApi.Generator`), so that every language binding has it. It is not written in C#.
4. **Memory is shared, not copied.** Structs have the layout of C and are passed as they lie in memory. Values that FerroUI stores are read where FerroUI stores them. A second store in C# of something FerroUI knows is an error.
5. **No work for the collector.** All state and all work that can be on the Rust side of the boundary is there. The .NET object of an element is the pointer and the handle of its element; values, children, styles, animations and layout are FerroUI's, and .NET reads them through shared memory. What stays in .NET is what only .NET has: the objects of the application, the calls of its code, and the expressions of its bindings, which walk objects of .NET. They are those of the original, linked, and write what they give into the slot of the property (`Bindings` in [the map](dotnet-boundary-map.md#bindings)).
6. **Performance is part of the work.** The way with the fewest calls, copies and allocations is the one to take, with an algorithm whose cost grows with the work and not with the size of the tree. What is slower than the official packages is a defect with an entry in the report.
7. **Generated code is unsafe where that is faster.** It may read the memory of FerroUI through pointers, use vector instructions, and call without telling the collector. The generator answers for what the compiler cannot check: the sizes and offsets are compared with those of the library when it is loaded, the fingerprint ties the library to the generated code, a handle keeps its object alive, and objects are touched on the UI thread only. Handwritten code has no such licence.
8. **State flows; it is not called across.** The state of the interface is data in memory that both sides own together, in forms both read and write as they are: tables with the layout of C, slots, bitmaps of what changed, rings. The C ABI describes that data and what may be done with it; a function is for what data cannot say. Work goes over many elements at once, and what nobody asked for costs nothing. Both sides use all they have for it: .NET its unsafe code in generated files and spans where code is written by hand, `Vector128` to `Vector512`, `ref struct`, function pointers, calls without the transition of the collector, native and frozen memory; Rust its `#[repr(C)]` tables, slices, arenas and vector code. Every copy, every transition of the collector and every call for a single element needs a reason in the change that adds it; one without a reason is a defect. The choice is made by measuring both ways in one program.
9. **What is shared is proven first.** A form or a protocol that both sides of the boundary rely on has a model and laws in Lean 4 (`formal/`) before or with its code: the layout and the encoding of values, who owns and frees what, what a filter may miss, that a set of changes loses none, that a handle never finds another object, the order of events. The laws say what the code may leave out: a check, a copy or a call that a law makes needless is removed, and one that no law covers stays. Source contracts tie the laws to the Rust and C# code, and vectors made from the model are replayed against both. [The map of the boundary](dotnet-boundary-map.md) shows every boundary with its laws, its code and what is still open; a change of one changes the model, the code and the map in one commit. The boundary as a whole is a model too: a map of every place where .NET and the C ABI meet, with the owner of the state, its form, the way it crosses and what that costs in calls, copies, allocations and bytes. A new boundary or an experiment is an entry in the map before it is code, and the rules of this section are predicates on it.
10. **Where code comes from, in this order:** generated from FerroUI's model and ABI, with the work done by FerroUI; then, only for what no other than .NET can be, upstream source linked unchanged, with its license notice; written by hand last, and small. Upstream source is not the answer because it is there: declarations are generated, and an algorithm or a state FerroUI has runs in FerroUI. What stays linked are types whose code is .NET's own: generic collections, converters and templates made of functions of the application, `async` and the synchronisation context, reflection over objects of the application, and small maths that is measured to be faster in place. Every such file has its reason in `bindings/dotnet/pulled.json`, and `python3 scripts/dotnet_pulled.py --check` lets the lines and the files without a reason only go down. A body that the generator writes from the code of the official assembly (it keeps a value, gives it, or passes a call on; never a decision, not even a check of an argument) is no linked line any more, but it is no work of FerroUI either: the same script counts these lines apart, for each package, and lets them only go down too. The number of handwritten lines only goes down: `python3 scripts/dotnet_handwritten.py --check` compares the lines, the functions of the library declared by hand and the places with `unsafe` with `bindings/dotnet/handwritten.json` in every pull request. `--write` records less; more needs a reason, which stays in the record.

### 2.2 Mandatory Techniques for Performance

Rules 4 to 8 in detail. A change on a hot path (property access, layout, input, scrolling, building elements, drawing) uses the first technique of its group that applies. "State" says whether the code has it already; a technique that is not there yet is added when its group is touched, not worked around.

**Reading without a call**

| Technique | Use it for | State |
|---|---|---|
| Read the slots of the object: compare the eight property numbers of its value store with one vector instruction, then read the value where it lies (`FerroSlots`) | Every property read | In use: numbers, states, enumerations, structs |
| Read larger values (`Thickness`, `Rect`, `CornerRadius`) through the pointer in their slot | The same | In use |
| Answer from the presence filter and the recorded default when a property is not set | Reads of unset properties, which are the most | In use |
| Structs with the C layout: a field is a field | `Point.X`, `Rect.Width`, `Color.A` | In use |
| Views of sequences that FerroUI keeps (`FerroSlice`, `Span<T>`) | Lists of numbers and points, pixels, glyphs | ABI has them |

**Calling as cheaply as possible**

| Technique | Use it for | State |
|---|---|---|
| One table of function addresses, read once into a static field; the library keeps only the functions in it | Every call | In use |
| No transition of the collector (`SuppressGCTransition`) | Functions of numbers and structs that call nobody and end at once. Never for what can raise an event, run a handler, release an object or wait | In use |
| Structs by value or by address, never converted; no marshalling of `bool`, `string` or delegates | Every parameter | In use |
| Text as UTF-16 where the ABI takes it, in a buffer on the stack otherwise | Text of controls; parsing | Partly |
| One call for many changes: the ring of drawings, ranges of children, frames, batches of releases | Drawing, lists of children, building elements, release | In use |

Measured on an Apple M3 Pro with .NET 11: `Rect.Right` takes 0.7 ns in C#, 2.1 ns as a call, 1.4 ns as a call without the transition. A form with the result in a register is no faster for a number and slower for a struct (3.9 against 1.4 ns), so the ABI has one form only. Reading a property from its slot takes 0.9 ns, one that is not set 0.7 ns; a dictionary of boxed values in C# takes 5.6 ns, and the call `ferro_get_f64` 14 ns.

**State that flows**

| Technique | Use it for | State |
|---|---|---|
| What FerroUI has of an element is read where it is, by its address: the library says once at which place a member is, and the generator writes the load. A list has its place, its count and a version in front of its items, so a walk notices a change. A second copy in a table was designed and left out: the elements are the table (section 3.7) | Trees, layout, states of the input | In use (`TreesInPlace.lean`) |
| A value is written, read and cleared in the object itself where nobody hears it: a property is heard by two exact marks, what a one-way binding gives lies in the slot of a local value, and an inherited value is read once for all objects with the same nearest holder until their version changes; a local value over that of a style is given with one leaf call. The default is never shared: it is that of the class | Plain values; bound numbers; bound texts with one call | In use (`SeenValues.lean`, `DirectWrite.lean`) |
| A value that only .NET hears is written by .NET in the object, and .NET tells the change: the record of the object has marks for who hears anything and marks for what FerroUI hears itself. Which properties a class hears is generated from its handlers (`tools/hears.py` writes `ReactsTo` in `Hears.g.cs`, and CI fails when it is not current) | Properties with a listener, a binding in both directions, a class that reacts | In use |
| An object that is the only copy of a value is replaced where it lies, with a new serial number, so that who has the old form finds nothing | Brushes, fonts, data | In use |
| An enumeration numbered from 0 is its number: the property says how many members it has, and a number that is none goes the way with a call | Alignments, orientations, visibilities | In use |
| Each object has a value of its own for a property of .NET and for that of FerroUI beside it, or for neither. What is inherited is then given once, where it is set; a write that leaves the value the same but changes who gives it is followed (`store.rs`, `settled`); and what is taken away leaves the value of a theme of FerroUI. What such a theme changes is told .NET once, with a number for the value, whose object is made when somebody reads it (`shown.rs`) | Every property both sides have | In use (`Givers.lean`, `Shown.lean`) |
| A small value whose form both sides have is one value: numbers, states, enumerations, structs of numbers, and since then weights of fonts, lengths of rows and columns, points with a unit and states that can be none. A type becomes one with a line in `kinds!` and one in `kinds_by_use!` (`slots.rs`), so that a program that is linked has it where it uses the type; the sizes and places of its fields are checked when the library is built | Every property with such a value. A value nobody takes over is an error, not a value to leave out | In use |
| The trees are FerroUI's alone: .NET reads who is above or below an element where FerroUI has it (section 3.7), has a list of children only where somebody asked for one, and hears what happens in a tree only where a class overrides the member for it or somebody listens (section 3.6) | Parents, roots, children, attachment | In use |
| Changes as sets: a bitmap of rows for each group of columns, with an epoch, taken in bulk before layout, styles and drawing | Invalidation, events nobody handles at once | Being designed and measured |
| Spans over the memory of FerroUI (`ReadOnlySpan<T>` of a slice), with vector instructions over whole columns | Children, sizes, pixels, numbers of lists | Pixels, ranges and paths; the rest next |
| Text as `ReadOnlySpan<byte>` or `ReadOnlySpan<char>` where it lies; a `string` only where the public API returns one | Text of controls, names, formats | Partly |

**Being called as rarely as possible**

| Technique | Use it for | State |
|---|---|---|
| FerroUI tells only what somebody asked for: hooks for overridden methods, reports for observed properties, events with a listener | Every callback | In use |
| A route is walked once, with the handlers it meets | Routed events | In use |
| A binding listens only to what its source depends on. Who hears one property is asked for that one alone, not for every change of the object, and gets arguments that are used again (`AvaloniaObject.Rare`) | Bindings | In use |
| The expression of a binding is in .NET, where its source is, and is the original's own. What it gives lies in the slot of the property in FerroUI. FerroUI asks for a binding, with a number, only where it has the setter or the key frame that names it (`managed_binding.rs`). It reads the path of a binding, once for each text (`managed_paths.rs`), and finds the element a binding starts at (`managed_elements.rs`). A binding to a resource, or to a property of the templated parent of the same type and without a converter, is one of FerroUI: no value of it reaches .NET (`IFollowedBinding`) | Bindings | In use |

**Memory and the collector**

Where this started (20 December 2026, the comparison's screens with the objects of the application): the still wall had 471 MB of .NET objects for 352,000 elements of FerroUI, about 1,400 bytes each, some 500 of them the fields of the classes, before any property was set. The patchwork stood still for 1.3 of 21 seconds while the collector worked. On 22 December 2026 an element takes 144 bytes in .NET (the counted budget "make an element"). The goal is less than 100 bytes for an element that the application did not extend, and no allocation for a property, an event without a listener, or a layout.

| Technique | Use it for | State |
|---|---|---|
| One store: FerroUI has the value, .NET has none | Properties, trees, selection, scroll position | In use for values both sides have, the trees, styles, classes that are styled and the scroll position. Still kept in .NET too: values of types FerroUI has another form for, and what [the map](dotnet-boundary-map.md#what-to-do-next) names as debts |
| Nothing is boxed and nothing allocated on a hot path; typed access per property | Property access, events, layout | Partly |
| The .NET object of an element is found through a pointer the element keeps, not in a dictionary | Results that are objects | In use for the trees, events and hooks; results of generated calls partly |
| No finalizer: after a collection there is one look over the weak handles of those it may have taken (`FerroElements`) | Every element, and every other owner of a handle | In use |
| A small object owns the handle, not the object of the application. Its place in FerroUI has the handle and the weak handle (`managed_owned.rs`) | Every owner that is no element | In use |
| An object of FerroUI is made where it stays, and not copied from the stack (`constructor` and `instantiate!`; `scripts/check_constructors.py`) | Elements | In use |
| A block of memory the UI thread frees goes to the next that needs one of its size; 8 MB wait at most (`ferroui_system::memory::ThreadMemory`, set up in `pool.rs`) | Elements and what they own | In use |
| What a template gives a part is one list of the part, with one handler at the templated parent, and not an entry, an effective value and an expression for each property (section 3.7) | Parts of FerroUI's templates | In use |
| What the collector took is released in one pass at a time without input; what is known by the address of an object is looked for only if something is (`records.rs`) | Elements | In use |
| The thin object: no field for what FerroUI stores (section 3.5) | Every element | Partly: the fields of the trees, of layout and of styles are gone |
| An object without state of the application is not kept, but made again when somebody asks for it | Template parts, plain elements | Next |
| The collector hears how much native memory left the tree | Elements | In use |
| The collector hears how many bytes of pixels a program made and gave back, once for each bitmap from 64 KB on, as with the official packages (`has_pixels`) | Bitmaps made with a size | In use |
| Lists and rare state are made when they are first needed (`ElementExtra`, `Rare`) | Children, classes, handlers | In use |

**Algorithms**

- The cost of a change grows with the change. A search through the siblings, the whole tree or all bindings for one element is an error: ask the element for its parent, its place or its version.
- Adding, removing and showing *n* elements is linear in *n*. Own test 37 measures it.
- What can be compared by a number (a property, an event, a type, a version) is not compared by text.
- Work that several changes need is done once, when its result is asked for.

**Not allowed on a hot path:** reflection (the generator writes what it would find out), LINQ, closures and iterators, values sent as text, a dictionary lookup per access, polling, a copy of state that has to be kept in step, and drawing on the processor what FerroUI draws on the GPU.

**Proof.** A technique counts when it is measured, in the build that ships (`dist`), against the version before and the official packages. Its benchmark stays and its limit becomes a gate.

## 3. System Architecture

### 3.1 Layered Overview

```
+-----------------------------------------------------------------------------+
|  Application / Third-Party Libraries / ControlCatalog                       |
|  (Compiled against the official packages OR FerroUI.DotNet.* on .NET 11)    |
+-----------------------------------------------------------------------------+
                                      |
                    [ NuGet Bait-and-Switch Layer ]
        Compile-Time Bait:  ref/net11.0/Avalonia.*.dll (pkt=c8d484a7012f9a8b)
        Runtime Switch:     runtimes/<rid>/lib/net11.0/Avalonia.*.dll
                            + lib/net11.0/Avalonia.*.dll
                            + buildTransitive/FerroUI.DotNet.targets
                                      |
+-----------------------------------------------------------------------------+
|  Automatically Generated 100% API Shim (29 Assemblies, 1,806                |
|  Types, 14,785 Members) + Partial-Class FerroUI Runtime Kernel              |
|                                                                             |
|  * The public API: generated calls of the C ABI, and the original source    |
|    of what exists in .NET only                                              |
|  * Objects, overrides and handlers of the application                       |
|  * Expressions of bindings, which walk objects of .NET                      |
|  * XAML Runtime Loader & Roslyn Incremental Source Generator (x:Name)       |
|  * FerroUI Crate Accessors (FerroUI.DotNet.Crates — every crate)          |
+-----------------------------------------------------------------------------+
                                      |
               [ Highest-Performance Shared-Memory Interop ]
               (FerroUI.Avalonia.Interop — net11.0 unsafe)
  +-------------------+--------------------+-------------------+--------------+
  | Slots of values   | FerroSharedRing    | FerroFrameBuffer  | FerroApiTable|
  | A store, no call  | Records of drawings| 8-byte Frame Recs | delegate*    |
  | Also the signals  | N records, 1 call  | 1 Commit/Update   | Unmanaged    |
  +-------------------+--------------------+-------------------+--------------+
  | FerroDispatcher   | FerroElements      | FerroBackendHost  | UTF-16 Str   |
  | 1 UnmanagedCaller | Weak handles       | Pixels of a frame | Zero Transcd |
  +-------------------+--------------------+-------------------+--------------+
                                      |
+-----------------------------------------------------------------------------+
|  Native Rust C ABI Layer: libferroui_avalonia (.so / .dylib / .dll)         |
|  * Crate: bindings/dotnet/native (ferroui-avalonia-native)                |
|  * What only .NET needs is behind the feature `language-binding`            |
|  * Ring of Drawings, Backend Router, Headless Capture,                      |
|    Foreign Control Virtual Dispatch, Crate Registry (every crate)           |
+-----------------------------------------------------------------------------+
                                      |
+-----------------------------------------------------------------------------+
|  FerroUI Native Rust Framework (the crates in src/)                         |
|  Engine:    Values | Styles | Trees | Layout | Input | Animation | Drawing  |
|  Windowing: Win32 | X11 | Wayland | macOS Native | Android | iOS | Browser  |
|             LinuxFramebuffer | Headless | Headless.Vnc | WinUI              |
|  Rendering: Skia (Graphite/Ganesh/Raster) | Vello (CPU/Hybrid/GPU) |        |
|             ProGPU | ProGPU.Rust | Quartz | Direct2D | Vulkan | Metal | GL  |
|  Themes:    Fluent | Simple | WinUI | Material | MacOS                      |
|  Controls:  Base | Controls | ColorPicker | TreeDataGrid | Dock | Charts |  |
|             LiveCharts | Edit | TextMate | Markdown | WebView | Pdf | ...   |
+-----------------------------------------------------------------------------+
```

### 3.2 Shared-Memory Interop Architecture (5 Fast Paths)

Following FerroUI's performance doctrine (`docs/bindings-design.md` §2.1 & `#2231`–`#2234`). The times in this section are of 12 December 2026, from before FerroUI was the only engine; what each way is worth today is in [the review of performance](performance-review.md).

1. **Path 1 — Lock-Free Shared-Memory Signals (`FerroSignalTable`)**:
   - Rust allocates pinned `values: [AtomicU64]`, `versions: [AtomicU64]`, `dirty: [AtomicU64]`, `changed: [AtomicU64]`, `kinds: [AtomicU32]` once for the process lifetime via `ferro_signal_table(capacity)`.
   - .NET 11 wraps these raw pointers in a zero-allocation `FerroSharedSignals` using `Volatile.Read`/`Volatile.Write` and `Interlocked.Or`/`Interlocked.Exchange`.
   - A property an application binds to a signal with `FerroSharedSignals.Bind<T>` (slider value, progress, opacity, a counter) is written in shared memory. Properties set through the public API need no signal: their slots are shared memory already (path 2).
     - Managed -> FerroUI write: `Volatile.Write(ref values[slot], bits); Interlocked.Or(ref dirty[slot >> 6], 1UL << (slot & 63));` (**15.97 ns/op, 62.6M ops/s, 0 P/Invoke, 0 B GC alloc**).
     - FerroUI -> Managed read: `Volatile.Read(ref values[slot])` (**0 P/Invoke, 0 B GC alloc**).
   - Batched flush occurs automatically at end-of-dispatch, frame commit, or explicit `ferro_signals_apply()` (**102.84 ns/op amortized across 100 updates, 2.77x as fast as a direct call of `SetF64`**).

2. **Path 2 — Values in Shared Memory, and a Ring for Drawings (`FerroSlots`, `FerroSharedRing`)**:
   - A value of a property is written where FerroUI reads it: the slot of the property in the object. .NET stores it there without a call where nothing listens, and with one call where something does (sections 2.1 and 2.2).
   - What changes the tree is one call each, or one for a whole range of children. .NET goes on with the answer of it, so it cannot wait. What the tree is, is read (section 3.6).
   - A drawing call is no call of the library. `FerroDrawingContext` writes each one as a record into the ring (`FerroDrawRecord` in `drawing.rs`): the drawing, an object, a brush, a pen, and the numbers behind them. The records go when the drawing ends or when something else is asked. They wait with what they name, which .NET keeps until then. FerroUI draws them when `Render` returns, so a control that draws lines, texts and pictures costs the call of `Render` and no other (section 3.4 has what is drawn earlier, and why). What an operation of an application draws on the render thread is recorded the same way.
   - The ring had records for properties, children, classes and invalidations too, for the time of a batch. That was a second way for every write, from before the slots. In the callback of an animation frame, the only batch there was, it kept .NET from writing values with one call and from removing children as a range, and a value read in between had to send the batch first. Those records are gone on both sides: a write is the same everywhere, and what it did is there after it.

3. **Path 3 — Shared-Memory Retained Frame Reconciliation (`FerroFrameBuffer`)**:
   - Direct .NET 11 encoder writing FerroUI's native 8-byte frame records (`open`, `close`, `text16`, `number`, `integer`, `bool`, `on`, `key_text`, `memo`, `reuse`, `bind`) into a reusable pinned managed buffer and committing via one `ferro_frame_commit_bytes` call (**6.98 µs / 50 nodes = 139.5 ns/node, 0 B/op**).

4. **Path 4 — Versioned Function-Pointer Table & Callback-Safe GC Transitions (`FerroAvaloniaApiTable`)**:
   - Single startup query `ferro_avalonia_api_table()` returns a versioned `#[repr(C)]` struct containing raw `extern "C"` function pointers for all entry points of the core and of the .NET extension.
   - **Strict GC-Transition Safety Invariant** (per `#2232`):
     - `[SuppressGCTransition]` (`delegate* unmanaged[Cdecl, SuppressGCTransition]`) is applied **ONLY** to provably leaf, non-reentrant Rust calls that can NEVER invoke a managed callback (`ferro_get_f64_or`, `ferro_get_i64_or`, `ferro_get_bool_or`, `ferro_retain`, `ferro_type_of`, `ferro_is_ui_thread`, `ferro_abi_version`, `ferro_api_fingerprint`, `ferro_signal_version`, `ferro_avalonia_capabilities`, and what `leaves` in `bridge.json` names, as the reads of the trees) — measured at **37.01 ns/op** (**+7.8 ns** over raw Rust `ferroui-capi`!).
     - **NEVER** applied to `ferro_set_*`, `ferro_release`, `ferro_raise`, `ferro_add_child`, `ferro_frame_commit*`, `ferro_signals_apply`, `ferro_avalonia_ring_flush`, or `ferro_app_run`, because any of these may trigger a managed event handler, foreign-control virtual override, or `ReleaseHandler` via `[UnmanagedCallersOnly]`.

5. **Path 5 — The Pixels of a Rendered Frame**:
   - `CaptureRenderedFrame` and `GetLastRenderedFrame` give the bitmap FerroUI has of the frame (`ferro_avalonia_headless_window_extensions_*`): .NET holds a reference of it, and `Lock` has the address of its pixels. Nothing is copied.

### 3.3 One Engine, One Tree, One Queue

FerroUI is the engine: values, styles, trees, layout, input, animation and drawing are its own. The .NET side has the public types, the objects and handlers of the application, the expressions of its bindings and the loader of XAML, and no second implementation of what FerroUI does. The rules:

1. **An object of .NET and an element of FerroUI are one thing.** Each element .NET makes has an element in FerroUI from its constructor on. The .NET object counts one reference of the element; FerroUI knows the object by a weak handle, so neither keeps the other alive forever. Who keeps the .NET objects of what only FerroUI shows is in section 3.6.
2. **FerroUI calls .NET only where a class overrides something.** A class that overrides `MeasureOverride`, `Render` or a member of the input asks for its *hook*. Elements without hooks are laid out, drawn and hit by FerroUI alone.
3. **A value has one owner.** What applications and bindings set is written into the store of FerroUI; styles are given to it once and applied by it. Properties .NET keeps and FerroUI changes too (`reports` in the bridge table) are sent back, without an echo. A direct property FerroUI has is read there: the generator writes its accessors as calls and marks it (`InFerro`), and FerroUI tells its changes to those who hear them, with the value before. A state FerroUI refuses, as a pane whose closing is canceled, stays in .NET too, and nobody hears of a change.
4. **What FerroUI makes gets an object on demand.** For the days of a calendar or the window around a popup, .NET makes the object when somebody can see it: in the tree, in a style or in an event.
5. **One queue of jobs.** A job of `Dispatcher.UIThread` gets its place in the dispatcher of FerroUI at its own priority, and runs when its turn comes. `RunJobs`, nested frames and the main loop run the jobs of both sides. An exception of a job ends the loop and is thrown where the caller of the loop can catch it. `Dispatcher`, its operations, frames, timers, awaiters and the synchronization context are those of the official packages, linked (section 4.7). Two parts are ours: the queue, where a job of .NET waits for its turn among FerroUI's (`ThreadingRuntime.cs`), and the calls of the C ABI for places, loops and the timer (`FerroJobs.cs`). A job that is taken back, or gets another priority, leaves its place empty until its turn, so the order of the others stays. On a thread or platform without FerroUI, the same classes work with the dispatcher of the official packages.
6. **The culture is that of .NET.** FerroUI has the conventions for numbers and dates of `CultureInfo.CurrentCulture`, changes of the user included. It has the name of the culture before the first control is used, and asks for the conventions when it first writes or reads something with them, which most programs do after their first frame or never.
7. **FerroUI shows the content.** `Content` and `Header` are values of the store like any other, and a data template of .NET is an `IDataTemplate` of FerroUI behind a weak handle (`managed_content.rs`). The presenter of FerroUI looks for the template in the template properties, in `DataTemplates` of the controls above it and of the application, sets the data context, and keeps the child or uses it again. .NET is called once for each child: `Match` and `Build` are one call. A presenter in a template of .NET works the same way. The object of what a template built is kept by the presenter that shows it, or by the nearest element of .NET around it, until there is another child.

### 3.4 Drawing Stays on the GPU

Nothing in the binding draws with the CPU where FerroUI draws with the GPU. A custom draw operation gets the canvas of the frame (`Avalonia.Skia` over `FerroUI.SkiaSharp`); bitmaps and pictures of .NET are objects of FerroUI and are drawn by handle.

#### What the Renderer Is Not Told

The render thread walks the visuals and tells Skia what they draw; the threads of the bands play that and make the commands of the GPU. A page of small controls costs most where nothing can be seen: a control clips to its bounds and draws only inside, and a caption is a draw of its own with its own matrix, paint and pipeline state. The drawing context of the Skia backend keeps both back until a draw needs them. That is below the C ABI, so an application of Rust and one of .NET get the same.

| Kept back | Until | Where |
|---|---|---|
| A transform | The next draw, clip or layer | `context_canvas.rs` (desktop-performance.md, 9.28) |
| A clip, with the saved state it stands in | A draw that may touch a pixel the clip does not keep whole. The clips below it go first; those above it stay back. A clip that ends before it was needed never reaches Skia, and one that would be a shader (a rounded clip inside another) is never made | `held_clips.rs` |
| A short glyph run of a window or a layer, in a frame that is recorded and in one that is drawn directly | A draw that may touch one of its pixels, a layer, a lease of the Skia API, or the end of the frame. The clear of a changed rectangle draws only the text that waits in that rectangle. Runs with the same font, size and settings are then one text blob, one draw for each colour | `merged_text.rs` |

**The pixels of a draw.** Every draw names the pixels of the device it can touch, rounded outward, with the reach of its antialiasing or its pen. For text it is the box of the outlines, measured once for each run at 256 pixels per em and scaled, and the room the rasterizer needs around it (`glyph_ink.rs`). That room is small, and has to be: a number in a box that fits it has less than half a pixel around it, and with a pixel too much no text of a list lies inside its box, each needs its clip, and none is drawn with another. So each side has its own room, by the size the text has on the display (CoreText moves the upper edges of glyphs of 7 to 18 pixels to whole pixels, and no others), and the place Skia moves the outermost glyphs to is worked out. `the_masks_of_glyphs_stay_within_their_ink` draws the glyphs and looks at every pixel; `the_numbers_of_a_list_of_tiles_are_drawn_together` counts the texts that wait. A draw of which that is not known (a custom operation, an effect, a perspective, a colour font without outlines) first gives the canvas everything that is kept back. In a layer nothing is kept back: its pixels are not those of the device. The pixels are worked out only where something depends on them: a band, a clip or a text that waits.

**The raster backend is told everything.** A surface without a GPU gets every clip at once, as it always did. There a clip that is a rectangle costs next to nothing for a draw, less than working out the pixels of the draw does, and the backend chooses how it rounds the edge of a curve by the clip around it. So its pictures are the same in every pixel.

**What is seen.** The same pixels. A clip that keeps every pixel of a draw changes nothing of it, and draws that share no pixel can be exchanged; both hold for every blend mode and every kind of antialiasing (`HeldDrawing.lean`: `clips_that_keep_the_area_change_nothing`, `waiting_draws_end_as_drawn_in_order`, `disjoint_draws_in_any_order`). Merged glyphs land on the same positions of the mask atlas as single ones: the place of each is worked out in the precision of the renderer, and a run where the sum of two places would round differently is drawn alone. `held_drawing_tests.rs` draws random scenes both ways and compares every pixel, in one picture and in bands, on a surface without a GPU that keeps clips back for the test (the raster backend of Skia rounds the coverage of a curved edge differently under a clip that cuts nothing, so up to eight pixels of a scene may differ by a small step; in 297 of 300 scenes none does); `pipelined_frames.rs` does it on the GPU.

**What is public.** Nothing changes. A custom draw operation gets a canvas with the clips and the matrix it has always had, and what was drawn before it is on the canvas when it begins. The glyph run, the clip and the paint an application gives are read when it gives them, not later. A render target of an application can be read while it is drawn on, so its text does not wait.

**Memory.** The text that waits has one coverage bitmap for each band (one bit a pixel, in blocks that are made when text falls on them), the glyphs of the frame and its last blobs. A thread keeps up to eight of them for its next frame and gives back what 120 frames in a row used less than a quarter of. A glyph run has the box of its ink (one for its life), and a thread the boxes of the glyphs of the last 16 typefaces.

#### A Clip Around a Few Drawings

An element that clips to its bounds had a composition visual: two objects and a draw list, 1.7 KB, a step of the walk of the render thread in every frame, and a clip that is pushed and popped. A program written in XAML clips often (`ClipToBounds="True"` on a tile, a card, a cell), so it had many that the same program in Rust does not have. Now a clip around 1 to 32 elements that only draw is an entry in the list of drawings of the nearest composition visual above: its size, its corners, and how many of the next entries it cuts (desktop-performance.md, 9.115).

**What is seen.** The same pixels and the same hits. `ElementComposition.GetElementVisual` still gives a visual to every element: asking for it makes the element, and the clipping elements around it, visuals of their own.

**Laws.** `ItemScopes.lean`: for every tree, one walk over the list finds for each entry the nearest element above it that clips. The test in `item_scopes.rs` compares the walk with 500 random trees.

#### What Waits in a Drawing of the UI Thread

A record that names an object was drawn at once, with a call for each: the object may change or go after the call. Three rules make that call unnecessary for what controls draw.

| What the record names | Why it can wait | Where |
|---|---|---|
| A brush, a pen or a geometry of the property system | The renderer follows it: what it becomes later is seen without a new drawing, so what it becomes before the end of `Render` is seen as well. In a bitmap nothing is followed, and the record is drawn at once | `FerroDrawingContext.Record` |
| An immutable brush or pen, shadows, a bitmap | It does not change, and its handle belongs to no thread | `NativeMedia.Named` |
| A `FormattedText`, a `TextLayout`, a `TextLine`, a `GlyphRun` | Whoever calls FerroUI with it reads its handle first. While a record names it, that has the record drawn before it gives the handle, so a change after the call is not seen in it | `FerroOwned.ForRecord` |

Everything else with an object (an image that is a drawing, an effect) is drawn at once, as are the runs an application draws itself inside a text.

A solid brush or a pen of the property system goes by its object too, where its color was taken: a color that is changed or animated later is seen, as with the original packages, and without `InvalidateVisual`.

FerroUI reads the records with the brush and the pen of the one before it at hand (`Paints`): the same color or object is not looked up again.

**Checks.** `TestDrawingsWait` changes, animates and disposes what was drawn, and looks at the pixels.

#### What an Operation of an Application Draws

An `ICustomDrawOperation` draws on the thread that draws the frame, with an `ImmediateDrawingContext`. FerroUI calls it once and gives it memory for records with that call (`FerroImmediateDrawing` in `immediate_drawing.rs`). Each call of the context is a `FerroDrawRecord` there, as on the UI thread, and the generator writes them all from the signatures (`recorded` in `bind.json`). When the operation returns, FerroUI draws the records with the drawing context of the frame, with the rules of `ImmediateDrawingContext`: a rectangle or a pushed state costs a store of about a hundred bytes and no call.

| What | When FerroUI is called |
|---|---|
| Shapes, lines, bitmaps, glyphs, clips, opacity, transforms and their ends | Not at all: the records are drawn after the operation |
| `CurrentTransform`; the 64 KB for records are full; an operation that named an object ends | Once for all that wait |
| `TryGetFeature(ISkiaSharpApiLeaseFeature)` | Once: whether the renderer has a canvas of Skia. Nothing is drawn or leased for it |
| `Lease()` | Once: what waits is drawn, and the canvas is lent. Its `Dispose` is one more |
| The first use of an immutable gradient, image brush or dashed pen | Once in its life: its numbers become a brush for any thread, which keeps its shader in the caches of the renderer from frame to frame |

**Without a lease a frame stays pipelined.** The canvas of Skia was leased before every operation, asked for or not, and a frame with a lease is drawn by the recorder of the context (section 9.33 of desktop-performance.md): one small operation in a window kept its layer from the threads of the bands for 120 frames. Now only an operation that calls `Lease()` does that. It also draws with every renderer, where it had nothing to draw with on one without Skia.

**What a handler sees.** The order is that of the calls, those on a lent canvas included. A brush, a pen, a bitmap and glyphs live until they are drawn: .NET keeps them, and where the operation releases one itself (`Bitmap.Dispose`), what waits is drawn first. While the canvas is lent, the calls of the context are refused (`InvalidOperationException`), and after the operation all of them (`ObjectDisposedException`). A state that is ended out of order is refused where it is ended.

**Memory.** Each thread that draws keeps one block of 64 KB for its next operation, and one more for each operation that was inside another at the same time. A brush for any thread lives as long as the object of .NET it was made of.

**Checks.** `records_draw_what_the_calls_draw` compares the pixels of records and of calls, `what_a_drawing_names_is_drawn_before_it_goes` releases a brush under a record, `a_lease_draws_between_the_records` mixes records and a lent canvas; `TestOperations` does it from .NET.

#### The Start

An application begins with its `AppBuilder`, which has a thread load the library (`FerroNative.LoadAhead`): most of a load is the system changing the addresses in the constants of the library and loading the frameworks it names, and .NET builds the application meanwhile. Whoever calls the library before it is there waits for the thread; the thread of the application first teaches .NET the addresses of assets, which every application needs. Without a builder the first call loads the library. The next thing .NET says is which platform and which renderer the application has (`ferro_avalonia_start_ahead`, from `FerroBackendHost.Initialize`, before the culture is sent and the platform starts). From then on two threads of FerroUI make what the first frame needs and what needs nothing of the application: the device, the context of the renderer and its pipelines on one, the fonts of the system on the other. Meanwhile .NET compiles and runs the code that builds the application. The platform takes the device, the first frame the context, the first layout the fonts, and each waits only for what is not done yet. An application without a screen begins nothing, and no process waits for the threads when it ends. `FERROUI_FIRST_FRAME=prewarm` is the way before: the platform makes the device and the context on the UI thread.

The assemblies with the elements and the controls do nothing when they are loaded, so that .NET compiles nothing of them before the first line of a program. What FerroUI has to know of them they say at their first use. The static constructor of `AvaloniaObject` gives the functions FerroUI calls for an element (`ElementReceivers`). What only the assembly with the controls has, the arguments of its events and what makes the objects of its classes, comes from the static constructors of its classes that derive from one of `Avalonia.Base` or declare such an event (`InputArgumentsOfControls`; the generator writes them). Whatever has FerroUI begin without one of these classes calls the same two: a platform, an event, markup, a theme, a selection, an object by its name. A program that has only `FerroUI.Avalonia.Interop` starts FerroUI without them, and they are given when the first element is there. **This moves the work and does not save it**: a program that shows a window does all of it later, and only one that ends before its first element has less to do. The color picker still says what it has when its assembly is loaded. Test 151 begins a process for each of these ways, and twelve in which nine threads come first at the same moment.

What a start consists of is counted in the library, on whatever thread it is done: `FERROUI_START_TIMES=1` prints it when the first frame is on the screen. `ferro_avalonia_activity` gives .NET the address of four counters: the turns of the UI thread, its timers, the ticks of the render loop and the frames. In a window in which nothing happens none of them changes. Section 9.121 of [desktop-performance.md](porting/desktop-performance.md) has the parts, the times and the tests.

#### What the Packages for Graphics Cost

The packages for graphics cost an application nothing that does not use them: OpenGL, EGL and Vulkan are constants, enumerations, and addresses each context has of its own, without a static constructor or a list made at the start, and no assembly for graphics runs code when it is loaded. An interface that lends something of the renderer names the class that lends it (`[LentBy]` on `ISkiaSharpApiLeaseFeature`), which is made when an operation asks for it. SkiaSharp finds the Skia of the loaded library at its first call (`FerroUI.SkiaApiTable` of `AppContext`), or calls the function itself where the library is linked into the program. Options of a renderer that an application gives with `AppBuilder.With` (`SkiaOptions`) go to FerroUI before its renderer starts.

OpenGL in the composition (`OpenGlCompositionInterop`) is FerroUI's: the context that shares its textures with the one the compositor draws with, the textures, and the frames an application draws into them. .NET has an object for the handle of each, and `GlInterface` calls the functions of the context at their addresses, so no call of OpenGL goes through the C ABI and no pixel leaves the graphics card. What makes a context current is a handle, and its release restores the one from before. A texture keeps its context, and a frame its texture: an application need not hold either. A context that is lost, a frame that is begun twice, and a surface of another compositor are errors with a text.

A display and the contexts an application makes with EGL (`EglDisplay`, `EglContext`) are objects of .NET with their locks and with what the application gave: the functions, the callbacks and the features of its own. What they do with EGL is FerroUI's (`members_egl.rs`): which configuration a display has, how a context and its surface are made, what is current before and after, and what a context imports from other graphics (`IGlContextExternalObjectsFeature`). FerroUI finds the functions in the tables .NET has (`GlInterface.GetProcAddress`, `EglInterface.AddressOf`), once for each display and each feature, and calls them itself, so that making a context current is one call for .NET instead of eight. A context is asked whether it is lost, and made current, through functions .NET gives FerroUI with the first display or feature; FerroUI does not keep it alive. What a callback of the application throws comes to who called, as the same object.

The previewer (`RemoteDesignerEntryPoint`) loads the program and finds its method for the builder in .NET, as both are the application's, and loads each document there. All the rest is FerroUI's (`FerroUI.DesignerSupport`): the arguments, the connection to the designer or the file it watches instead, the page for a browser, the platform it starts with, the window without a screen, its frames and its input. A document comes to .NET as its text with the two paths that belong to it (`PreviewerCalls`), and what became of it goes back as the handle of its window or as what the exception says (`ferro_avalonia_previewer_answer`); no other message crosses.

The options an application gives with `AppBuilder.With` go to FerroUI when the application is set up, before the part they are for starts: those of the fonts, the composition, the dispatcher, Skia, Vulkan, Windows, ANGLE, macOS, X11, Wayland and the framebuffer of Linux. The table `options` of `bridge.json` names each property, how it crosses, and why one is of no use; a property it does not name stops the generator (`scripts/generate_dotnet_bridge.py`), which writes the function in Rust (`given_options.rs`) and the call (`Options.g.cs`). A class of options no application names is not in a trimmed program, and its function is not either.

---

### 3.5 The Thin Object

The goal: the .NET object of an element has two fields, the address of its element in FerroUI and a reference to an extension that most elements never have. On 20 December 2026 it had some fifty, most of them a second copy. Those of the trees, of layout, of styles and of plain values are gone; what is rare is in one extension (`ElementExtra`, `Rare`). What is left are the handle, the address, the record and the weak handle of the element, the name, the classes, the handlers, the states of the input, and references for the collector.

| What | Where it is | How .NET reads it |
|---|---|---|
| Values of properties | The value store of the element | The presence mask, the slots, and a call for what is in neither (section 2.2) |
| Values that are .NET objects (a data context, the content) | The store holds a handle to the object | The object behind the handle |
| Parent, children, templated parent, root | The tree of FerroUI | Loads, and a leaf call for the root (section 3.7). `LogicalChildren` and `VisualChildren` are lists that are made when asked for (section 3.6) |
| Focus, pointer over, enabled, loaded | Flags of the element | In use: a load for each, a leaf call for loaded, and no copy in .NET |
| Classes | List of the element | Planned: today FerroUI reports them, and .NET keeps them |
| Styles, resources, templates | FerroUI | Calls. What an application wrote in .NET stays there as an object |
| Themes | A `FluentTheme` or a `SimpleTheme` of .NET is the theme of FerroUI: its native object is one, in the list of styles the program puts it in | It works for the element or the application with that list, several can exist, and one that is removed is gone. Palettes and density are calls for that object |
| The resource an element found, and its theme variant | A table of 4,096 answers, with the number of the last change that may give another answer (`ResourceAnswers` in `managed_resources.rs`) | A read without a call while that number is the same; then a leaf call that asks what the elements around it answered; then a search |
| Handlers, bindings to .NET sources, properties and fields of the application | The extension, or the fields of its class | .NET |

**Identity.** An application may compare references and derive from every class, so one element has one .NET object as long as anybody in .NET can see it. The element keeps a weak handle to it. When the object is gone and the element is asked for again, a new one is made. For an element FerroUI made, the element of .NET around it keeps the object, so its handlers stay.

**Lifetime.** The collector has to see the references between .NET objects, or a tree with handlers would never be freed, or be freed too early. FerroUI has no strong handle of an element: who keeps what is in section 3.6.

**What it costs to check.** The memory of the wall and the patchwork, the pauses of the collector, own tests 36 to 38, and the counted budgets of `bindings/dotnet/benchmarks/FerroUI.Avalonia.Budgets` before and after.

### 3.6 The Trees Are FerroUI's

There is one logical tree and one visual tree, and FerroUI has both. .NET keeps no parent, no root, no templated parent and no place of an element: it reads them where they are (section 3.7). What happens in a tree reaches .NET only where somebody there would notice. The two halves are [`TreesRuntime.cs`](../bindings/dotnet/src/Avalonia.Base/Runtime/TreesRuntime.cs) and [`managed_trees.rs`](../bindings/dotnet/native/src/managed_trees.rs).

```mermaid
flowchart LR
    subgraph net [".NET"]
        app["Application:<br/>overrides, handlers"]
        element["StyledElement, Visual"]
        list["AvaloniaList of children,<br/>only where asked for"]
        link["ChildrenLink"]
        kept["_kept: what only<br/>FerroUI shows"]
        look["FerroElements:<br/>look after a collection"]
    end
    subgraph rust ["FerroUI"]
        trees["Logical tree,<br/>visual tree, roots"]
        slots["Slots of the class:<br/>Trees, Places, Root"]
    end
    left["Count of elements<br/>that left (shared)"]

    element -- "who is above, who is below,<br/>state (loads)" --> trees
    list <--> link
    link -- "a change of the list:<br/>one call for a range" --> trees
    trees -- "children_changed, for a<br/>list that is followed" --> link
    trees --> slots
    slots -- "tree (attached, detached,<br/>initialized, placed)" --> element
    element --> app
    element --- kept
    trees -- "leaves, returns" --> left
    left --> look
    look -- "handles of objects<br/>that are gone" --> trees

    classDef net fill:#6f42c1,color:#ffffff,stroke:#4c2889
    classDef rust fill:#b35900,color:#ffffff,stroke:#7a3d00
    classDef shared fill:#1a7f37,color:#ffffff,stroke:#116329
    class app,element,list,link,kept,look net
    class trees,slots rust
    class left shared
```

**What .NET asks, and when.** Every question is asked when a member is read. Most answers are loads. One thing is remembered, the .NET object that was above an element (below), and the word of the element says each time whether it still is. The functions that are left only read, call nobody, and are called without the transition of the collector (`leaves` in `bridge.json`).

| Question | Asked by | Answer |
|---|---|---|
| Who is above the element | `Parent`, `TemplatedParent`, `VisualParent` | Loads (`FerroTrees`) |
| The root, the parent on the route of an event, the object values are inherited from | `VisualRoot`, `InteractiveParent`, `InheritanceParent` | `ferro_avalonia_above` |
| Is it in a tree, initialized, drawn mirrored, visible with all above | `IsAttachedToLogicalTree`, `IsInitialized`, `HasMirrorTransform`, `IsEffectivelyVisible` | A load |
| Who is below it | The walks, `GetVisualChildren` | Loads |
| | The lists of the children when they are made, and when they have to be read again | `ferro_avalonia_tree_children` |

The answer is the address of an element, and its record has the weak handle of the .NET object. An element without one gets its object from `FerroObjects.Take` ([section 3.7](#37-the-trees-are-read-in-place)).

**The object above an element is found once.** From its address to the object there are the record, over the blocks of the records, and the weak handle, which is a load the collector must know of. An element (`StyledElement`) therefore refers to the objects above it, one for each of the two trees, once somebody has asked for them (`_parent`, `_visualParent`). A read is one load of such a reference, and a way up is as many loads as steps. The trees stay the ones of FerroUI: .NET sets a bit of the element when it has a reference (`TreePlaces::ABOVE_KNOWN`), and FerroUI, which changes a parent in one place for each tree, takes the bit away there and has .NET forget the reference (`moved`), before anybody hears of the change. An element whose parents nobody read costs nothing when it moves. The two references take 16 bytes for each element: 8 of them are those of the weak handle, which every object had beside the one in its record; other objects, as brushes, are 8 bytes smaller.

These references must not keep a parent alive. The look after a collection takes both away (`IFerroHolder.Forget`), and they come back with the second read after that: who only looks from time to time whether a parent is still there does not keep it. FerroUI shows a window in a host of its own, which .NET does not know: a root of .NET has nothing above it but what .NET put it into.

**Lists on demand.** An element has no list of its children until somebody reads `LogicalChildren` or `VisualChildren`; a panel has its `Children` from the start. A `ChildrenLink` ties such a list to the tree:

- A change of the list is made in FerroUI with one call, for one child or for a range (`ferro_avalonia_tree_change`, `ferro_avalonia_tree_move`). FerroUI refuses a circle, and moves a visual child out of its old parent.
- When FerroUI changes the children itself, as a template does, it tells the place and how many went and came (`children_changed`, asked for once with `ferro_avalonia_tree_watch`). The list takes just those. When the counts do not agree, or a handler changed the children again meanwhile, the list is read as a whole.
- What is no element, as an `ILogical` of an application, is in the list only.
- Adding a logical child without a list makes none (`AddLogicalChild`).

**What tells .NET of attachment and parents.** FerroUI replaces slots in the table of a class only where somebody hears. A class is asked once, by its first object (`OverriddenMembers`): what an application overrides counts, and a class of the packages names the hook for its own work. A handler asks for its object alone (`RequestHooks`).

| Hook | Asked for when | What FerroUI calls |
|---|---|---|
| `Trees` | An override of `OnAttachedTo…`, `OnDetachedFrom…` or `OnInitialized`, or a handler of one of those events | `tree`, with the root, the parent and the source of the change |
| `Places` | An override of `OnPropertyChanged`, `OnVisualParentChanged` or `InvalidateMirrorTransform`, a listener for every property, or one for a parent | `tree`, with the old and the new parent |
| `Root` | The class is an `ILogicalRoot` | Nothing. The element is the root of what is below it, wherever it is |

An element without any of them comes and goes without a call into .NET. Exceptions of an override are kept until FerroUI has returned, and thrown then (`FerroElementBridge.Enter`, `Leave`).

**Who keeps the objects of .NET.** FerroUI knows an object by a weak handle only, so the collector decides, from references it can see:

- What the application holds, and the `Children` of a panel.
- A value of a property that is an element, as `Child` or `Content`: the element that has the value keeps it (`ElementValueChanged`).
- What only FerroUI shows, as the containers of the items and what a template of .NET built: the control it was made for keeps it (`Keep`, `LetGo`).
- An element FerroUI made, once .NET has an object for it: the nearest element around it that .NET made keeps it (`ferro_avalonia_owner_of`), with its handlers and children.

A child does not keep its parent, but for the time from its second read of it to the next collection. Whoever holds a child alone may find that the .NET object of the parent is gone; when the parent is asked for again and still exists in FerroUI, it gets a new object. This is [a recorded deviation](porting/DEVIATIONS.md#ferrouidotnet-bindingsdotnet).

**How the collector learns of elements that left.** The collector sees a small object, not the element of FerroUI behind it. Every element of a .NET class has two slots that mark its record and count when it leaves the visual tree or returns (`returns_slot`, `leaves_slot`); .NET reads the count where it lies (`ferro_avalonia_left`). FerroUI also says how many may wait: as many as take a third of the memory the collector looks after, and an eighth of all there are at least. When there are more, `FerroElements.Weigh` asks for a collection. After one, .NET looks over the weak handles of those it may have taken, in a list FerroUI has (`managed_collected.rs`), and marks those whose object is gone. What FerroUI has for them is taken back 32 at a time, the last ones first: their memory was used last. The UI thread takes back 2,048 at most where it was asked for something else, and the rest when new objects need the memory or nothing else is to do. No element has a finalizer. The looks begin with the first weak handle, which `FerroElements` makes (`Fill`), so no element exists without them. A weak handle goes to another object only after the one it was for is gone, so who finds an object by a handle never finds a wrong one.

**One thread.** The trees belong to the UI thread. Reading what is above or below an element from another thread throws an `InvalidOperationException`; only a parent that was read before is given there too, as in the original.

**Tests.** The [own tests](../bindings/dotnet/tests/FerroUI.Avalonia.Tests) hold this: 17 (changes of a panel and of the visual tree), 36 (parts live as long as their owner), 37 (many children, in linear time), 38 (elements that left), 40 (bound elements are gone), 50 (one child is one value) and 55 (what is shown stays without anybody who holds it). `managed_trees.rs` is an entry of [the map of the boundary](dotnet-boundary-map.md#tree).

---

### 3.7 The Trees Are Read in Place

A walk through a tree takes no call: up, down, by type, and for what holds for all above, as whether an element is effectively visible. .NET reads the words FerroUI itself has for that in the element. The design before this was a table for each window with a row of 64 bytes for each element, written beside the trees. Before it was built the elements were looked at again, and they turned out to be the table already.

**What there is to read.** FerroUI says once where it is (`TreePlaces` in `language_binding.rs`), and the generator writes a load for each member from the entry `FerroTrees` of `places` in `bridge.json`:

| What | Where it is | What .NET does |
|---|---|---|
| Parent, visual parent, templated parent | A weak reference in the element, one word | Two loads: the word, and the count behind it, which is 0 when the parent is gone |
| Children, visual and logical | The list of FerroUI. In front of its items it has a `ListView`: where they are, how many, and a version (16 bytes for a list) | A load for the list, one for a child, one for the version |
| In the logical tree, in a visual tree, initialized, mirrored, effectively visible, effectively enabled, focused, focus within, pointer over | Flags and words of the element | One load. What .NET wrote and FerroUI has not taken yet comes first where it may change the answer |
| Bounds, sizes | In the element (`LayoutPlaces`) | As before |
| A member of a control that gives one cell of the object | In the object or in a box of it (`ferro_cells!`) | One load, or two |
| The object of .NET for an element | The record with the number of the element (`records.rs`), found over the blocks | Three loads and the weak handle |

**Why no table.** An element would have had two names, its address and the number of its row, and somebody would have had to turn one into the other, or to keep both. The record of an object of .NET is no better place either: most elements a walk passes were made by FerroUI and have none, and giving them one would have cost 64 bytes for each. What a row would have had is in the element: the parents and the flags as they are, the children as the list FerroUI walks itself. So there is one name, the address; no copy that could be old; no work when an element comes, goes or is arranged; and elements in no window are walked like the others. The only thing that is written for .NET is the view of a list, with each change of it.

What a row would have had for it: the links of siblings lie together in the cache, and a walk that needs no object of .NET would touch one line for each element and not two. No walk of the public API is of that kind, as each gives objects. The search for a class is, and FerroUI does that one itself (`ferro_avalonia_tree_find`).

**The rules, each with its law** ([`TreesInPlace.lean`](../formal/FerroLean/Bindings/DotNet/TreesInPlace.lean)):

1. *The view is written with every change, before anybody is told of it* (`the_view_is_the_list`). The items move when the list grows, and also when somebody in FerroUI goes through them at the time: then the change makes a copy. A view that is written later names memory that was given back (the counterexample `a_view_written_later_is_of_the_old_items`).
2. *A walk goes on only over the children it began with* (`the_same_version_is_the_same_list`). It compares the version before each child, and throws the `InvalidOperationException` a list of .NET throws when it was changed.
3. *Each element comes once, and before those below it* (`a_walk_is_the_order_of_the_tree`). A walk keeps the lists it is in, not a step for each level in each element, so the way down takes a time that does not depend on the depth.
4. *A name is an address behind a reference* (`an_old_address_finds_no_other`). A weak reference of FerroUI keeps the place until it is gone itself, so no other element comes there, and no generation is needed. A bare address would find another element (`a_bare_address_finds_another`): a walk therefore holds the .NET object of each element whose children it goes through, and that one holds the element.

**What a handler of an application sees.** The same as from the original. A handler that hears of a change finds the change made, in the lists and in the walks. A walk that runs meanwhile gives the children of an element when it goes on after it, so what was put below the element it is at is found; and it ends with the exception when the children it is going through have changed. `GetVisualChildren` gives the children one after the other, and no list is made for it; where somebody reads `VisualChildren` or `LogicalChildren` there is a list, which `ChildrenLink` keeps as before (section 3.6). `IsEffectivelyVisible` is the flag FerroUI keeps by the rule of the original: an element in no window hears of a parent that was hidden before when it comes into one. Before, .NET computed it over the parents and gave another answer there.

**What still calls.**

| Question | Why |
|---|---|
| `VisualRoot`, the parent on the route of an event, what an element inherits from (`ferro_avalonia_above`) | Answers with a rule: a window in a host, an owner of a popup. One leaf call, which gives an address |
| Elements FerroUI made and nobody asked for yet | They get their objects of .NET, once, many with one call (below) |
| `FindDescendantOfType<T>` for a class | One call for the whole search. No object is made for the elements on the way |
| A change of a tree: `Children.Add`, a child of a decorator | One call for one change or for a range. It takes what .NET wrote before it (section 3.8), and a first child nobody hears of is told with its answer (section 3.9) |
| The lists of `VisualChildren`, `LogicalChildren` and of a panel | They are made and followed by calls, for one change or for a range |
| Members of the C ABI, as `TranslatePoint` and `TransformToVisual` | They run in FerroUI |

Selectors, the route of an event, hit tests and the layout have always walked the trees in FerroUI, so .NET has no walk for them to make faster.

**Whether one element is above another** needs no object on the way. `IsVisualAncestorOf`, `IsLogicalAncestorOf`, `CalculateDistanceFromAncestor`, `CalculateDistanceFromRoot` and `FindCommonVisualAncestor` go up by the addresses, two loads for each step, in code both sides have from one source (`ways` in `shared.rs`, `FerroWays` in .NET). Where two elements meet is found without knowing how deep they are: each of two ways goes on with the other element when it is at the top, so both have made as many steps where the ways join. The iterator that gives the elements on a way up (`GetVisualAncestors` and the others) has only the element it is at, and writes one reference for each step; after the end it still has the last one, as an iterator the compiler makes.

**The first way down.** What a template made has no objects of .NET until somebody comes to it, and who walks down a page comes to all of it. A walk therefore says how many it would take (`room` of `Child`): one with each of the first four elements without an object, and then one more for each four this walk had made, up to 64. `ferro_avalonia_take` goes on from that element in the order of the walk, with what is left of each element the walk is in (`WayStep`), so that one call is enough for several controls, and gives for each that has no object its handle, its record with a weak handle, the number of its class and the object that keeps it. .NET makes the objects, and puts all of them into the list the collector is asked about with one more call. That call also tells .NET what some of them have already, as the pages of a pager, which needs the object to be there. Who stops has made at most a quarter more objects than it came to, and none of these within the first four; what an application made itself has its object and does not count. An object takes less with others than alone, so a walk that stops early pays no more than one that asks for each. The walk itself reads the lists as they are when it comes there: what has left the tree meanwhile is not given, and its object is the same one when it comes back. An object of .NET that is not made, as its constructor failed, is one the next look finds gone. The constructor of one may ask for another that is to be made after it: the record says so (`Record::is_due`), and that one is made then, with the handle and the weak handle it has, and not again when its turn comes.

An element FerroUI made tells .NET its changes by the table of its class, as one of a class of .NET does (`made_slot` in `store.rs`); it had a handler of its own before, and a place in a map to take that away again. A class another language made at run time has the table of the class it derives from, so its elements do the same, and each object of .NET an element has one after the other is told a change once. What else it has to hear, as a window or a control with a part of its own does, is a question of its class. The table of the class has the answer (`PatchedHead::connects` in `managed.rs`), so nothing is looked up for a border or a text. The handlers for it stay with the element: they are added for its first object of .NET, and its table says from then on that they are there (`PatchedHead::is_connected`).

**An `ILogical` that is no element** has a place in the lists of .NET only. The first one that is put into a list has every walk down the logical tree go over the lists from then on. The visual tree has none.

**Cost.** Nothing for an element; 16 bytes for each list of children, which an element has once it had a child, and three writes with a change of it. All of it is behind the feature `language-binding`: a program in Rust has neither the fields nor the writes, and the guard of the size of an element holds in both forms.

**Tests.** `the_trees_are_read_where_they_are` compares what lies at the places with what the elements answer, after each of 6,000 random changes, and `a_list_that_changed_has_another_version` the views of lists somebody goes through (`language_binding_tests.rs`). `the_trees_in_place_are_those_of_the_elements` does it with elements of both sides, handlers that make changes and windows that close (`managed_trees_tests.rs`), and compares how far it is between two elements and where they meet with the ways up. Own test 77 compares the walks of the public API with the lists of the children. The budgets have a row for each walk.

**Members that are one cell.** Many members of a class of FerroUI do nothing but give what one cell of the object has: `Button::is_pressed`, `ScrollViewer::viewport`, `Slider::track`. .NET reads 64 of them where they are, too. The class names them once, next to its fields:

```rust
ferroui_base::ferro_cells!(ScrollViewer { extent, large_change, small_change, viewport } state: ScrollViewerState { is_expanded });
```

The generator of the bridge writes a table of their places (`cells.rs`) and the class `FerroCells`, which has the address of each cell by the name of its function in the C ABI. The generator of the packages takes the cell wherever it would have written a call of that function, so no list of properties is kept for it, and the function goes from the table when nobody calls it. A cell in a box of the object, as the state of a text box, takes one more load: the box is read each time, as an object may get another one. A cell with an object gives the .NET object of its address, as a parent does.

What could go wrong without a word is refused when the package is built ([`CellsInPlace.lean`](../formal/FerroLean/Bindings/DotNet/CellsInPlace.lean)):

- A member that does more than give its cell is no cell. The generator reads the member and ends where it is anything but `self.member.get()`, so who changes such a member later has to take its name out of the list. It does the same where the C ABI makes another value of it, as for an enumeration.
- The type of the member has to be the one of the cell, and the box a box: the macro does not compile otherwise.
- What .NET wrote and FerroUI has not taken yet comes first, as before a call.

What a caller sees is the same, with one difference, which is as in the original: on another thread the value is read, where the call was refused. The macro is nothing without the feature `language-binding`.

### 3.8 What Waits, and What Is Shared

Twelve mechanisms save a call, a list or a walk where most changes need none. Each keeps the order of events that a handler of an application sees.

**Effects that are none.** A value .NET writes itself may make a measure, an arrangement or a drawing invalid, which .NET notes for FerroUI. It
looks at the element first: a measure that is not valid does not become it again, and what is in no window is not drawn. So the values of an
element that is being made, and the second value one gets before the next layout, are notes no more, and no call follows for them.

**The call that looks takes what waits.** What .NET noted is taken before anything looks at it. A function that looks, as a change of the trees or a
layout, begins with `take_first!()` (`changes.rs`), so it takes the notes itself and .NET makes no call for them before. The generator of the bridge
reads that line in the source: a function has it, or its declaration calls `ferro_avalonia_changes_take` first where something waits
(`FerroElementBridge.Begin` and `Enter`). A program that builds a tree of borders with a text in each made such a call for each border. Where the notes
cannot be taken the function does nothing and gives the status of that. [`ChangeTakes.lean`](../formal/FerroLean/Bindings/DotNet/ChangeTakes.lean) has the laws
(`the_next_take_gives_everything`).

**One dispatcher.** The queue of priorities, the wake-up of the thread, the loops, the clock and the timers of `Avalonia.Threading.Dispatcher` are those of
FerroUI's dispatcher (`src/FerroUI.Base/threading`). .NET has the delegates of the application with their operations, tasks, awaits and the synchronization
context. The UI thread has one dispatcher for both sides. A dispatcher of another thread, or one whose `IDispatcherImpl` is an object of the application,
has one of FerroUI beside it (`Dispatcher::beside`), whose platform is that object: FerroUI asks it for a signal or a timer, and it calls back
(`managed_jobs.rs`). A `DispatcherTimer` waits as one of FerroUI, at the same priority.

**Which jobs wait.** The queue of FerroUI has one bit for each priority with a job, in a word that .NET reads: no call, no lock. A second word has the
priorities of the turns nobody has looked at yet. FerroUI writes a priority into the first word before it takes it out of the second, so who reads them the
other way round finds the highest one that waits. A job that another thread adds at that moment is seen or not, as with the lock, and wakes the thread in any
case. Handles that wait to be taken back come before all jobs, as they may make some.

**Turns of the jobs of .NET.** .NET keeps the jobs of its dispatcher, and the queue of FerroUI has a turn for each, so that both kinds run in one order.
Both sides have a word for each priority with the number of its turns: a job is one more, which .NET writes. Whoever looks at the queue next gives the turns of
a priority an item behind all that was queued before. A job of FerroUI closes the numbers: the turns there keep their place before it, and the next one is
behind it (`JoinedTurns.lean`: the same jobs run in the same order as with an item for each). .NET calls only to have the thread woken, where the platform
was not asked to call for jobs of that priority since it last did, which is a word too. So jobs that queue each other, at one priority or at several, are one
call for all of them until the platform calls again. A turn has no operation and no closure in FerroUI, and its item is used
again. FerroUI calls .NET for the first turn of an item. .NET runs the next ones at once, and takes them from the number, while the item is the first one
of its priority, no job of a higher one waits, and nothing else has happened in the dispatcher of FerroUI: no job, no change of a timer, no shutdown. The
last turn, and each at a priority that yields to input, is a call of FerroUI. The row ends too when a timer is due, which ticks after the job that runs then:
where one runs, .NET asks FerroUI once in a row how long that takes, and only when another job follows.
`Dispatcher.RunJobs` is one call for all priorities down to the one it is asked for, and so are a loop and what the platform calls for. Each ends at the
first job of .NET that fails, and throws what it threw; the others keep their places for the next call.

**Timers of .NET.** What becomes of a `DispatcherTimer` is noted in a table both sides have, and one job of the highest priority waits for all notes. Of a
timer only the last note is there, so one that starts and stops again before the next job costs no call and no timer of FerroUI. FerroUI takes the notes before
it looks at the timers after a job, so one that is due then ticks before the next job. The job that takes them is none of the program, and no look follows
it: `RunJobs` has a timer tick where a job ran, and not where there is none. FerroUI takes the notes before a tick too, and .NET hears none of a timer that
has ended or begun again since it was due (`TimersAsked.lean`). Another thread sends a job that notes it, and one that starts a timer has it start in that
job: a tick from before finds none to run. The timers end with their dispatcher. A note has what the clock of the dispatcher showed when the time of the timer
began, which .NET reads there (`ferro_avalonia_jobs_now`), and the notes are taken in the order in which the timers began. So timers with the same time between
their ticks tick in the order they were started, as with the original, however late FerroUI hears of them and whatever its clock shows then.

**Values that wait beside their object.** `Border.Background` and `TextBlock.Text` have two properties: the one of .NET, whose value is an object, and the one of FerroUI beside it, which draws. .NET writes the new object into its place, and beside it the color, or where the text is in a buffer both sides have (`Changes::texts`). FerroUI gives its property the value when it takes the notes, before anything looks at the layout or the drawing. The last of several values is enough, so this is only for properties whose handlers make something invalid or listen to the value itself (`may_wait`). Where anybody in FerroUI listens to the property of the object, or the object is watched, the value crosses at once as before. .NET tells its own handlers at once in both cases, so nothing public changes. A text has the time of the buffer it is in: it is read by its object or by nobody (`WaitingTexts.lean`).

**Who hears of resources.** A change of a resource goes to all elements below. An element is marked when it, or one below it, begins to listen or has a value that follows a resource; one without the mark passes nothing on. The mark goes up when an element gets a parent, and stays when the listener goes, so that it may be there for nothing, but never missing (`HearersBelow.lean`). A debug build walks below each element without the mark and asserts that nobody hears. A program in Rust alone goes by the same mark. A class of FerroUI that overrides how the change is passed on is always told, unless it says that it tells only its children (section 9.160 of [desktop-performance.md](porting/desktop-performance.md)).

**What an element found.** .NET reads the resource an element found before, and its variant, where FerroUI wrote it, as long as the number of the last change is the same. A key that gives its number to another one, and answers that go, count as changes. [`SharedAnswers.lean`](../formal/FerroLean/Bindings/DotNet/SharedAnswers.lean) has the law: for every history of questions and changes .NET reads what the elements answer at that time (`what_is_read_is_what_is_answered`), and an example of what would be read without the number (`without_the_version_another_key_answers`).

**Resources as values of a state.** A setter of a style that follows a resource gives most elements the same value. They have it from their shared state, like a value written in the style (`styling::engine::found`). An element whose place and theme variant were asked for before gets the state without a look, as long as no resource, host or parent of an element with children has changed (`FoundResources.lean`): its place is the next element above, or itself, that has resources. When the resources or the theme variant change, the element goes to the state with the new ones, and each property that has another value is told, in the order in which the setters first gave the element a value (`a_change_of_resources_is_told_in_the_order_in_which_the_setters_gave_values`). Where more than 64 sets of resources are in use for the same rules, the next elements keep their values themselves, as before. The test `what_elements_share_is_what_each_of_them_finds` compares both after random histories.

**What is above an element.** An element that comes into a tree needs its root, the hosts whose styles have rules, its control theme, and the values it inherits with who hears them. The original walks up for each of these, for each element. Here the elements below the same hosts share two records, and the second one beside another finds both with a pointer and a comparison.

- `styling::surroundings` has the root, the hosts with rules, and the control themes found for each style key, which go by the version of the resources. An element keeps the number of its record in a word. Whoever has a number, all above it have one, so an element that gets another parent, or becomes a host, has those below it forget theirs; where they are more than 32, one count makes the numbers of all elements invalid (`Surroundings.lean`). The record also says where an element looks for its resources: two elements with the same record and no resources of their own find the same (`shared_lookups::Place`). So an element that comes, goes or moves with others below it leaves what the states of styles know about resources (`engine/found.rs`) as it is for everybody else.
- `property_store::inherited_record` belongs to a holder of inherited values: the nearest value of each property from there up, and for each class that asked, which of them it may hear. It is used again while the holders above are the same with the same values (`InheritedRecord.lean`). An object is asked for the few properties that are left and for those it listens to.

What a handler sees does not change: the values are told in the same order, after the parent was set, and the styles are applied before the element is told that it was attached. A move from one holder to another, and more than 64 inherited properties, go as before. The tests `what_is_shared_is_what_a_walk_finds` and `what_is_told_from_a_record_is_what_changed` compare both records with a walk after random histories, and a debug build does so for the root and for who hears.

**A measure takes in its styles.** The styles of a new element are applied when it is measured. What they change made that measure invalid, and the element was measured twice in its first layout. It has not looked at anything yet, so the measure that runs takes the values in. `MeasureOverride` is called once then (`docs/porting/DEVIATIONS.md`).

**Changes nobody hears.** Where an element goes from one state to another, FerroUI knows for each class which of the changes nobody hears but the layout and the drawing (`KnownQuiet`). These are not told one by one: the element has the new values at once, and is made invalid once. The same goes for a property with a field of its own, such as `Parent`: where no class, handler or listener hears it, there is no change to raise. A brush of .NET is an object of its own beside the one FerroUI draws, and a style gives an element both: .NET is told of its own only where the other one is not the same (`Hears::Unless`), which the change of the state says for all elements. As soon as somebody listens, in .NET or in FerroUI, or the element has a value of its own for one of the properties, the changes are told in their order. Which changes a class reacts to it states beside its handler (`binding_reactions`), and a test reads both and compares them; a class that states nothing hears everything. One that reacts for some of its objects only states a question, which the object is asked: new bounds concern a control only where its size is heard (`SizeChanged`, or a class that overrides the member for it), so a layout pass places the others without raising the change.

One change alone goes the same way (`settle`): the class, the handlers and the binding are asked once, and the effect is given in place of the event. Where a class does more with a change, only the handlers of the classes that react are called, each with the next one of them as that of its base class (`find_layers`, `LayersTold.lean`), then the handlers of the property. Who listens to the object is told last, either way. An object is asked for its transitions by the property that changes: those of a button are for its transform, and concern no other change. Another brush is such a change too: a visual listens to one that can change itself, and is given that task directly (`Visual::follow_value`) where the change is not raised; where neither the old nor the new one can, there is nothing to do but to draw. The effects are the measure, the arrangement, the drawing, and what the compositor reads from the element: a change of the opacity is one of the last kind, and leaves the drawing as it is.

**One class at a time.** `Classes` crosses as the numbers of all names. FerroUI compares them with what the element has, and makes no list for the usual change, one class that comes or goes. Several at once are one change for the styles, as before.

**Ways between states.** Most sets of rules ask for classes of the element only, or for something an activator of the element tells, a yes or no each. There a state notes where an element went from it, by the classes the rules ask for and by what the activators say, with what changes on the way (`StyleState::turn`). The next element for which the same changes goes there: its pointer to the state is replaced, its hold on the set stays, and the effects are given together. The way leads to the state a look at the rules gives, because that goes by the set, those classes and the activators alone (`StyleWays.lean`; a debug build compares both). A program in Rust alone goes the same ways; there each change is told in its order instead of all effects together. An element goes by a look as before where somebody hears one of the changes, where it has a value of its own, a frame or a running change of state, and where a rule asks for the templated parent or has an animation.

### 3.9 The Answer of a Write Tells Its Change

A write .NET makes changes a value, and a handler of .NET may hear that change. It used to hear it in a callback from inside the write: two transitions more for each value somebody hears, and for a value that is an object a third call from the callback, which gave the property of FerroUI beside it what the object is there. Now .NET gives the write room for nine numbers on its stack. FerroUI writes the change there (its priority and its flags, the value before and the new one), returns the status `FERRO_AVALONIA_TOLD`, and .NET calls the handlers itself (`Answered`, which the bridge generator writes from the entry `value_changed` in `bridge.json`: the same member, by either way).

**When a change may wait.** A handler must see the values it saw before, in the same order. Between the event and the return of the write FerroUI may do nothing .NET could see, so a change waits only if all of this holds (`tell` in `store.rs`):

1. it is a change of the object and the property that are being written; what the write causes elsewhere is told at once;
2. nobody in FerroUI hears it after .NET: the class does nothing about it, no style, binding or transition follows it, and no object below inherits it (`ends_with_binding`);
3. the value is not an element, which might be gone when the write is over, and the property is not a direct one, whose value .NET asks for. A first child
   is the exception below.

If the same write makes a second change that has to be told, the one that waits is told before it, by a callback. A write that fails tells it by a callback too, because its status is needed for the failure. Everything else is called back as before. A handler may write again: each write has its own room, so nothing is shared between two of them.

**A first child.** The child of a decorator or a popup is an element, and it comes into the tree after its change, which handlers hear. Where nobody in .NET listens to the property, the change has one effect there: the object of the child is kept as long as it is the child. Nobody can tell when that begins as long as somebody holds the object, and the write does. So such a change waits where there was no child before (`is_only_kept` in `store.rs`). With one before, it is told at once, as that one may be gone when the write is over. A handler of the tree may write the same property again: then what waits for it in the writes under way is told first (`deliver_all`), and .NET keeps the child there is. A window of borders with a text in each took a callback for each border before.

**Two properties in one write.** `ferro_avalonia_slot_write_both` gives the property of .NET its object and the property of FerroUI beside it what that object is there. It now does so also when somebody hears the change, which is told after both have their value. This is the order handlers saw before: .NET sent the second value from the callback before it called them. It is the same without room for the answer (`with_room`). A handler of the second property may write the first one again: that change is told after the one that waits, however deep the write is (`deliver_all`). A value an animation hides is not given to the property of FerroUI, which has the one the object shows.

**What nobody hears is not told.** FerroUI looks into the answers of a property before it tells a change: who hears it on every object, in which classes of .NET, and in the record of the object whether somebody listens to it. This held for styled properties; a direct property of FerroUI (`IsPointerOver`, `IsPressed`, `IsFocused`, `IsEffectivelyEnabled`, and some sixty more) was told every time, and .NET asked for the new value with another call, only to find that nobody hears it. Now the first change of a class asks .NET, whose answer FerroUI keeps, and the next one is told only to who hears it. The change of a direct property has the new value with it where that is a text or has a form both sides know, so a handler costs no call either, and its `NewValue` is the value of this change also when a handler before it set another one, as in the original.

**Who listens is told after the handlers of FerroUI.** A class adds the handlers of its properties before anybody else can, so in the original an application that listens to a property (`ToolTip.IsOpenProperty.Changed`, `PropertyChanged` of an object) finds done what they do: the popup of the tool tip is open. The slot in the table of an object of .NET runs before those handlers. A change that is only for those who listen therefore waits there until they have run (`is_for_listeners` in `store.rs`, `after_handlers` in `language_binding.rs` of the base crate). What a class of .NET hears itself it hears in the slot, as an override does, and whoever listens to the same property of such an object hears it there too. The answers of a property say whether a class hears it (bit 38); for the first change of a class that FerroUI makes itself, it asks (`Concerns`). A property without handlers has nothing to wait for. The law is `who_listens_finds_done_what_the_handlers_do` in [`AnswerRecords.lean`](../formal/FerroLean/Bindings/DotNet/AnswerRecords.lean); own test 139 holds it.

**What a theme of FerroUI changes.** A theme or a style of FerroUI gives only FerroUI's property a value, the one beside that of .NET for an object. What .NET shows is the value of the nearest element that has one of the two, and the object of .NET where an element has both, so FerroUI's property may change what .NET shows without a change of .NET's own. `shown.rs` tells .NET these changes through the same entry, `value_changed`: once each, with what was shown before, whoever gave either value. Where both properties change one after the other (a style of .NET, a binding for both, a write), the first change waits as a note of what was shown, and the second one tells both as one. What a handler on the way kept from coming is told at the end of the change of state. FerroUI looks first whether somebody hears the property: the classes and the listeners that hear one of .NET hear the one beside it too (`hears`, `Place.OwnId`), and nothing is noted, kept or told for others.

A value of FerroUI crosses as a number (flags 128 and 256). .NET makes the brush, the font family or the template when somebody reads `OldValue` or `NewValue` (`ShownChange`, one call), so a handler that only looks at the property costs no object. FerroUI keeps the value for as long as the change is told, and no number is used twice. A template of a theme is an object of .NET that holds FerroUI's: a control it is given to has it there as it is, and `Build` makes its elements in FerroUI. [`Shown.lean`](../formal/FerroLean/Bindings/DotNet/Shown.lean) has the laws: for every history of the two properties each change begins with the end of the one before it (`each_change_begins_where_the_last_one_ended`), the last one ends with what is shown (`the_last_change_is_what_is_shown`), and a number reads its value or nothing (`a_number_reads_its_value_or_nothing`). Own test 134 and `what_a_theme_changes_is_told_once` (`store_tests.rs`) hold both sides to it.

**What the binding writes itself.** A write of the binding into a property of FerroUI is no value of a theme, and is marked where it is made. One that sends on what .NET has is made in `taking` (`store.rs`). One the binding needs for itself is made in `kept_there` (`shown.rs`): the places of the items (`ItemsSource` of an items control, an auto-complete box and a page with several of them) and the template of `DisplayMemberBinding` (`ItemTemplate`). .NET is not told of those and does not read them, and when they are taken back the property shows again what a theme gives.

**Laws.** [`AnswerRecords.lean`](../formal/FerroLean/Bindings/DotNet/AnswerRecords.lean) has the rule: with nothing but reads of FerroUI between the event and the return, every handler sees the same (`waiting_is_no_difference`, `an_answer_is_a_callback`), and a value written after the event is seen as another one (`a_value_after_the_event_is_seen`), which is why rule 2 is there. [`FirstElements.lean`](../formal/FerroLean/Bindings/DotNet/FirstElements.lean) has those of a first child: whatever handlers write meanwhile, each change is told after the one before it (`told_in_the_order_they_happened`), the child is held at each moment (`the_child_is_held_at_each_moment`), and a change that waits names no object that may be gone. The test `a_first_child_is_told_with_the_answer` runs these cases. The test `an_answer_is_what_a_callback_tells` (`store_tests.rs`) runs 400 histories of 60 writes by chance with callbacks only and with answers, with handlers that write again, and compares what each handler heard and every value it could read at that time.

**The calls themselves.** A function that reads, calls nobody and waits for nobody is a *leaf*: .NET calls it without telling its collector. One in the library of the binding says so in its first line (`let _leaf = leaf();`), which the generator reads and the tests hold it to: the functions of .NET cannot be reached while a leaf runs. An operator reaches them too: two objects of .NET are equal when .NET says so, so a leaf does not compare what may be one, a key of a resource, a variant or an untyped value, and answers -1 where that would decide (`ferro_avalonia_variant_of`), after which .NET asks a function that is none (`ferro_avalonia_variant_find`). The leaves of the C ABI are found in the sources: `scripts/dotnet_leaves.py` takes a function whose body asks one member of an object for a number or a struct of numbers, follows the member into the Rust source, and keeps it if there is nothing there but fields, values of the object and members that do the same (`leaves.json`, 950 of the C ABI, 260 of the 1,060 functions .NET calls). A few more that are written by hand are in `leaves` of `bridge.json`. A call that may run code of .NET is `Enter` or `Begin`, the call, `Leave` and then the check of its status, without `try`: nothing is thrown through FerroUI, so there is nothing to unwind. What FerroUI calls of an object is a virtual member of `AvaloniaObject`; the function it calls takes the object from its weak handle and does not look for an interface.

**A call that would do nothing.** `Measure` of an element whose measure holds does nothing at the same size, `Arrange` nothing at the same place, and `InvalidateMeasure` nothing where the measure is invalid already. What FerroUI compares there (the size, the place, two bits) lies in the memory of the element, so .NET compares it itself, after what it wrote has been taken in, and calls only where something is to be done. A panel of an application asks all its children in each layout; the calls are as many as those that changed. What is no size or no place FerroUI refuses, with the texts of the original. Own test 83 holds it.

**The containers of items.** FerroUI made, prepared and cleared a container of a list in steps, each of which .NET was asked for and did with several calls of its own. A class that overrides one of these members still gets every one of them (hook `Containers`), and `ContainerPrepared`, `ContainerIndexChanged`, `ContainerClearing` and the members beside them are told where a class overrides them or a handler hears them (hook `Prepared`). For all others FerroUI does the steps itself, and .NET is called once for a container (`prepare_container`): the item is an object of .NET, so .NET says there what it is, and FerroUI gives the container its content and its data context. A container that is used again is prepared with that one call, too. Whether an item is a container itself is not asked for each item where the list says its items are of a type no element has.

**The updates of a selecting control.** While another data context comes to a `SelectingItemsControl`, and while it is initialized, what an application selects waits until all of its properties have their new values. .NET had a state of its own for this, so it was told the beginning and the end, and whatever happens to the trees, for each control. Now FerroUI counts its updates and marks them in the record of the object (`Updating`). .NET makes its state where an application reads or changes the selection while the mark is there, and only then FerroUI tells it the end of the outermost update. Items that are marked as selected in the markup are selected by FerroUI when the control is initialized.

**Events FerroUI raises.** `Opened`, `Closed`, `Activated`, `Resized`, `Scroll` and the others with `signal` in `bridge.json` called .NET with each turn, heard or not. FerroUI tells such an event from its first handler on (`ferro_avalonia_hear_signal`), and from the start where a class of an application overrides the member that raises it. The first handler of an object is one call more, once. A window asks whether it may close only if its class overrides `OnClosing` or `Closing` has a handler. That a window is open, and that it has closed, is told once each, whoever shows or closes it: .NET keeps the object of an open window, and `Closed` is raised while the window still has its owner.

[`ToldWhenHeard.lean`](../formal/FerroLean/Bindings/DotNet/ToldWhenHeard.lean) has the laws of the last two: for every history of handlers that come and go the same ones run in the same order (`told_from_the_first_handler`), and for every history of updates, reads and writes an application sees and leaves the same (`an_end_told_once_is_enough`).

**The end of a dialog.** The task of `Window.ShowDialog` waits in FerroUI (`Window::when_dialog_ends`), after what FerroUI does itself when a dialog ends: .NET keeps no list of those that wait, and needs to hear neither `Closing` nor `Closed` for it. It ends the same way when the window closes, hides, or goes with its owner. [`DialogEnds.lean`](../formal/FerroLean/Bindings/DotNet/DialogEnds.lean) has the law: everybody who asked is called once, in the order they asked, and who asks after the end at once.

**What is still a callback.** What only .NET can answer or make: an override of an application (measure, arrange, coercion, the members of the input and of the items), a routed event with a handler, whose `Handled` FerroUI reads, whether a window may close, the .NET object of a new container or of a template, a data template of .NET, and a change that must be heard before the next thing FerroUI does (rules 1 to 3 above).

### 3.10 What Is Refused and What Is Thrown

.NET calls FerroUI, FerroUI calls handlers, overrides, converters and templates of .NET, and those call FerroUI again. Neither side can end the frames of the other: an exception does not pass frames of Rust, and a library that ends the process at a panic (`panic = "abort"`) has no unwinding at all. So whatever an application can cause is a result, kept until the call returns.

**FerroUI refuses.** `refuse!(State, return, "...")` (`src/FerroUI.Base/refusal.rs`) stands where the engine cannot do what an application asks: a second parent, a style without a selector, a value out of range. For an application in Rust it is `panic!`. With the feature `language-binding` it keeps the text with the next number of one counter, and the function goes on with the value the line names: nothing has changed yet, or what has changed is what the object keeps. A check that refuses in a function of its own does not end its caller, which asks with `unless_refused!(check, return)`. An exported function reads the counter before and after its work; where the two differ it returns the first refusal of its own as `FERRO_INVALID_STATE`, `FERRO_INVALID_ARGUMENT` or `FERRO_NOT_SUPPORTED`, and .NET throws an `InvalidOperationException`, an `ArgumentException` or a `NotSupportedException` with the text.

**Code of .NET throws.** Each function FerroUI calls catches what its body throws (`FerroElementBridge.Failed`), keeps it with the number of the calls into FerroUI around it, and answers with the value of a failure. FerroUI finishes its work. The innermost call into FerroUI that was around the code throws the exception again when it returns, with its own stack trace, so a handler that catches what its own call threw catches it.

**No platform yet.** A window, a cursor, a bitmap or a text needs a service of the platform. Where nobody registered it the call is refused ("Unable to locate ..."), as an `InvalidOperationException`: an object of a class that has a part of the platform is not begun (`PlatformManager::can_make`), and any other call goes on until it returns with a service that does nothing (`ferroui_headless::stand_in`). What was made with that is nobody's: a font manager, the form of a geometry or a cursor that is made once is not kept, so the next call gets the one of the platform there is by then. A library without `headless` has no such services, and ends there.

**Nobody called.** What a job, a timer, a frame or an event of the platform throws or refuses goes to `Dispatcher.UnhandledException`, as with the original. If no handler takes it, it leaves `Dispatcher.MainLoop` or `RunJobs`.

What an application sees of an exception in the middle of the work of FerroUI:

| Thrown in | Of FerroUI | Of the original |
|---|---|---|
| A handler of a changed property | The value stays, the other handlers of .NET for this change are not called, those of FerroUI are. Who wrote the value gets the exception | The value stays, the handlers after the one that threw are not called. Who wrote the value gets the exception |
| A handler of a routed event | No other handler or member of .NET is called for this event. The controls of FerroUI on the rest of the route get it. Who raised the event gets the exception | The route ends at the handler. Who raised the event gets the exception |
| `MeasureOverride`, `ArrangeOverride` | The element has the desired size 0, or the size it was offered. The pass goes on with the other elements and ends, and a later exception of the same pass is dropped. `UpdateLayout` throws, or the frame reports it | The element counts as measured and keeps its last desired size. The pass ends there, the elements that were left wait for the next one. `UpdateLayout` throws, or the frame reports it |
| A handler, a converter or a template while styles are applied | The styles are all applied, the part that threw has no content or the value of a failed binding | The styles after it are not applied |
| A change of a list | The list has the change, the controls that follow it have it too. Who changed the list gets the exception | The list has the change, those after the handler that threw do not hear of it. Who changed the list gets the exception |
| `Render` | The records written until then are drawn, and the frame is shown | The drawing of the element ends, the exception leaves the frame |
| A job | The next job runs. `UnhandledException` gets it | The same |

So a tree is never left half laid out or half styled by an exception, which is where FerroUI does more than the original; and more than one element can fail in a pass of which only the first exception is thrown.

**What is left as a panic** is a fault of FerroUI: a broken rule between its own parts. In a build that unwinds it arrives as an exception with the text of the panic; in one that aborts it writes its message and place to standard error and ends the process, and the crash report has the stack.

That a refusal is heard once, by the innermost call it happened in, and that a pending exception is thrown by the call it belongs to, are laws (`Refusals.lean`). `scripts/check_dotnet_boundary.py` calls the functions of the binding and those of the values, the tree and the text of the C ABI with null, handles of nothing, of released objects and of other classes, extreme numbers and lengths, and from another thread, and fails where one panics or ends the process.

Calls with made-up arguments must not reach the system: no dialog, no request for a permission, no pasteboard, no file, no process, no address, no notification, no window on the screen. So the check calls only what `bindings/dotnet/native/boundary.json` names, which has beside it what is left out and why; a new exported function of the binding is put into one of the two, and `--check` names one that is in neither and one that is gone. It takes only a library without the backend of a system, starts it with the platform without a screen, and runs the calls in a process in a sandbox that denies the network, other processes, the services of the system and every file outside of a folder of its own:

```sh
cargo build --offline --locked -p ferroui-avalonia-native --no-default-features --features slim-headless --profile fast-release
python3 scripts/check_dotnet_boundary.py --check        # the list against the sources, without a library
python3 scripts/check_dotnet_boundary.py --sandbox      # the sandbox alone, without a library
python3 scripts/check_dotnet_boundary.py target/fast-release/libferroui_avalonia.dylib
```

### 3.7 A Control Appears

A control is not one element: a text box has 22, a slider 14, and each instance of the control builds them. The work for one part (values, template bindings, styles, names, the places in the trees) is what a control costs when it appears. It is done in FerroUI for applications of both languages; .NET makes no object for a part nobody asks for (section 3.6). What each part no longer makes for itself:

1. **What the template gives it is a list, not machinery** (`property_store/template_part.rs`). A fixed value of a template is the box the template has, held once more. A one-way template binding is a row that names the property of the templated parent, and all rows of a part have one handler there. Before, each of them was an entry in a frame, an effective value, and for a binding an expression with an observer and a subscription.
2. **Properties that follow another control are rows of one subscription** (`property_store/follow_entry.rs`): the eight a scroll bar and the five a scroll content presenter take from their scroll viewer. Before, each was an observable, an observer, a subscription and an entry with its handle.
3. **What the parts share is found, not made again** (`styling/engine`). The styles that one instance of a template has for one of its parts do not take away what all other parts have in common ([the style engine](style-engine.md), section 3).
4. **A binding to a property of a named element is an expression of its own** (`data/core/element_property_binding_expression.rs`): no nodes of a path, no observer for each step, one handler for the name and one for the property.
5. **The context of a build makes what is asked for** (`xaml_il/runtime/xaml_il_context.rs`). The parents of a part are boxed, and the services of the document are made, when a markup extension wants them; most templates have none that does. What all builds of a document have (its base URI, its services, its namespaces) is made once.
6. **Events that go to one element are not made when it has no handler** (`Interactive::has_handler_for`): `Loaded`, `Unloaded` and `SizeChanged`, unless a class overrides or handles them.

**The order a handler sees** is the one before. The values of a part are told as they are set, one after the other in the order of the template. A change of the templated parent reaches the parts that follow it in the order in which they began to, together with other listeners of that property, because each row has a token of its own among those of the parent. A name scope gives the same elements and refuses the same names. `OnApplyTemplate`, `TemplatedParent` and the order of the children are those of the build, which nobody skips: a template still runs, and makes new elements each time.

**Where the order could be seen differently, the old way stays.** A property that inherits, is coerced or says that it is about to change, a value that is not valid, and a binding with a converter, a format or another mode are set as before. When somebody asks for the expression, an entry or the diagnostics of a part, the list is written out as the entries it stands for, without a notice. A stronger style of the part stands over a value of the list, which follows the templated parent unseen until the style goes. `StyleTemplateList.lean` has the laws (what is read, what is told and when the list is written out), and the differential tests run both forms side by side.

**Tests.** `styling::differential_tests` (`both_forms_of_a_template_give_and_tell_the_same`), `tests::ferro_object_tests_follow`, `tests::element_property_binding_tests`, `styling::style_host_tests`, and the `memory` tests of `ferroui-system`.

## 4. Automatic 100% API Shim Generation Pipeline

### 4.1 Pipeline Stages

```
Metadata of the official packages   bindings/model/ferroui-api.json       src/*/Cargo.toml + Rust AST
(ref/*.dll + lib/*.dll via SRM)         (544 classes, 1175 props, 107 evts)   (the FerroUI crates)
               \                                     |                                     /
                +------------------------------------+------------------------------------+
                                                     |
                                                     v
                     bindings/dotnet/tools/FerroUI.Avalonia.Generator (.NET 11)
                        + scripts/generate_ferroui_crate_catalog.py (Python)
                                                     |
               +-------------------------------------+-------------------------------------+
               |                                     |                                     |
               v                                     v                                     v
  bindings/dotnet/src/*/Generated/*.g.cs    FerroIds & PropertyMap.g.cs       FerroUI.Crates/*.g.cs
  (100% of the public/protected surface)    (compile-time FerroUI IDs)        (every Rust crate)
               |
               v
  Compile with PublicSign=true + AvaloniaPublicKey.snk (pkt=c8d484a7012f9a8b)
  -> ProduceReferenceAssembly=true -> ref/net11.0/Avalonia.*.dll (BAIT)
  -> RID-specialized builds        -> lib/net11.0 + runtimes/<rid>/lib/net11.0/Avalonia.*.dll (SWITCH)
               |
               v
  bindings/dotnet/tools/FerroUI.Avalonia.ApiCompat (.NET 11)
  Compares the API and the attributes with the official packages 12.2.1
```

The packages for one platform only (`Avalonia.X11`, `Avalonia.Wayland`, `Avalonia.FreeDesktop`, `Avalonia.FreeDesktop.AtSpi`, `Avalonia.Win32`, `Avalonia.Win32.Automation`, `Avalonia.Native`, `Avalonia.Desktop`, `Avalonia.LinuxFramebuffer`, `Avalonia.Browser`) need no official assembly: where one is not in the folder of the others, the generator compiles its source in `third_party/Avalonia` against those and reads what comes of it (`SourceAssembly.cs`), so all of them are of one release. The build of some of them writes code from descriptions of interfaces (D-Bus, COM, Wayland) that is not in the source. What needs that code is internal and is left out, member by member; a package that would show less without it is not made, and the log says why. Nothing but the options of `Avalonia.X11`, `Avalonia.Win32` and `Avalonia.Native` (`Runtime/Options.g.cs`, from `bridge.json`) is beside what is generated there.

### 4.2 Generated, Linked and Handwritten Members of One Class

So that the whole surface is there, and each member does what it says:

1. Every generated type is declared `partial` (`public partial class Button`, `public partial struct Thickness`, etc.).
2. Before emitting members of a type, `FerroUI.Avalonia.Generator` scans the handwritten files (`Runtime/*.cs`) and the linked sources using Roslyn (`CSharpSyntaxTree`) to build an exact signature index of already-implemented constructors, properties, indexers, methods, operators, events, and fields.
3. For every remaining public/protected member of the official packages 12.2.1:
   - **AvaloniaProperty fields** (`StyledProperty<T>`, `DirectProperty<TOwner, TValue>`, `AttachedProperty<T>`): generated with real `AvaloniaProperty.Register*` calls carrying the compile-time constant `FerroPropertyId` from `ferroui-api.json`.
   - **CLR properties backed by an `AvaloniaProperty`**: generated as `GetValue(XProperty)` / `SetValue(XProperty, value)`, which read and write the slot of the property in the object of FerroUI, and call only where a value is elsewhere or somebody hears the change (section 2.2).
   - **Attached property `GetX`/`SetX` methods**: generated as `element.GetValue(XProperty)` / `element.SetValue(XProperty, value)` in the same way.
   - **RoutedEvent fields & CLR events**: generated with real `RoutedEvent.Register` wired to `FerroEventId` + `AddHandler`/`RemoveHandler` forwarding through `FerroDispatcher`.
   - **Non-abstract generated `override` methods**: forward cleanly to `base.<Method>(...)` (matching exact virtual base slots) so derived controls (`Border`, `Window`, `ScrollViewer`, etc.) never swallow the members FerroUI calls (`OnPropertyChanged`, `OnClick`, `MeasureOverride`, `ArrangeOverride`).
   - **Control constructors**: automatically bind `FerroTypeId` from `ferroui-api.json`, so the object of FerroUI is made with it.
   - **Enums, Delegates, Interfaces, Attributes, Value Types, EventArgs**: generated with exact binary layout, underlying types, enum constant values, generic variance, constraints, and custom attributes.

### 4.3 The Bridge Table

`bindings/dotnet/bridge.json` is the one description of the calls between the two sides. `scripts/generate_dotnet_bridge.py` writes the Rust and the C# from it; `--check` fails when a file is out of date, and CI runs it.

| Section | What it says |
|---|---|
| `hooks` | What an object can be asked about (layout, rendering, templates, items, scrolling, input, members, trees). A class or an object that asks for none is never called |
| `members` | Members of FerroUI classes a .NET class can override or call. One whose arguments cross (`parameters`) crosses with one number of them (`value`); .NET asks for the rest while the call runs (`within`), and `args` is what the member of .NET gets |
| `classes` | The crate and the namespace of each class. One of a crate that is a feature of the library has three words more: the feature, the package, and the class that stands for it without the feature. `OpenGlControlBase` is such a class |
| `events`, `plain_events` | Events FerroUI raises for .NET: with their arguments, or that say only that something happens |
| `input_event` | The fields an event of the input has in both languages |
| `reports` | Properties .NET keeps that FerroUI changes too. A direct property is none of them: FerroUI has its value |
| `imports` | Native functions .NET calls, by source file; their C# declarations and comments come from the Rust source |
| `calls` | The functions .NET gives FerroUI |
| `called` | The member of a class of the packages that one of these functions calls, with what it takes and what it answers. A call for several things, as `search` of the box that completes the text, has one for each by its number or its name in the enumeration. Only what holds a delegate or an object of the application is left to write by hand |
| `changed` | What a class of the packages does when FerroUI or somebody else changed one of its properties: a method with the values before and after, an event, the arguments of a routed event, another property, or `X:Kind`, which tells the method `X` the function of the property with that name |
| `leaves` | Functions of the table that call nobody and end at once: no transition of the collector |
| `receivers` | What FerroUI calls in .NET through a function it was given: the method of .NET, by the class. The generated function (`Receivers.g.cs`) takes what crosses as the Rust source says, turns it into what the method takes (the object of a weak handle or of a form, a text, a flag), and gives FerroUI what the method throws. A method that is not called for an object that is gone names an argument to answer with. A class that has all functions of a table gives it to FerroUI in a static constructor written here too. `quiet` after a method answers nothing for what it throws, and `throws M` gives the exception to the method `M`, which writes it where FerroUI reads it |
| `described` | The values that cross as a list of numbers with their kind first (`described.rs`): the constructor of each kind, or its properties, and what each number is |
| `path_nodes` | The nodes of the path of a binding: the class of each, and the texts of the path it is made of (`managed_paths.rs`) |

The table of functions itself is the struct of `api_table.rs`; its C# form (`FerroApiTable.g.cs`) is written from it.

### 4.4 Calls of the C ABI

`AbiBinder` writes a member as a call when FerroUI has one of its name whose parameters it can pass. How a type crosses:

| Form | What .NET has | Examples |
|---|---|---|
| Struct | A struct with the layout of C | `Point`, `Color`, `Codepoint`, `PixelFormat` |
| Inline | A class with such a struct in it | `KeyGesture` |
| Owned | An object or a struct with a `FerroOwned`, the small object that has the handle. A struct nobody made has the default of FerroUI. What an unchanging value gives is made once | `FontFamily`, `BoxShadows`, `TransformOperations` |
| Known | An owned object that stays the same one as long as .NET refers to it: FerroUI has a weak handle of it beside its own object, and gives that object back wherever it is a result. One that is gone is made again, of the class FerroUI has the number of (`known` of `bind.json`, `FerroKnown`, `members_composition.rs`) | the visuals, brushes and animations of the composition |
| Kept | An object of an application FerroUI has to call: it gets a handle that keeps the object alive, which it frees when it has no use for it any more (`Kept` and `Own` in `members_handlers.rs`, `FerroKnown.Keep`). A function that fails frees it too | the handler of a custom visual and its messages, the list of the stops of a gradient of the composition |
| Backed | An abstract class, and a class of the shim behind it that owns the object of FerroUI and has the members the abstract class leaves open | `TextLine` |
| Measured | An object whose measures cross at once, as a struct it keeps | the lines of a text |
| Recorded | An abstract class or an interface whose calls are data: the class of the shim behind it writes each call as its number and the numbers of its parameters, into the ring or into a list that crosses once | `DrawingContext`, `IGeometryContext` |
| Twin | A value that is no object of the property system: FerroUI has one of the class with the same properties for it, as long as the value lives | an immutable brush, pen or effect |
| Parts of a text | An enumerator over a list that crosses once | `GraphemeEnumerator`, `LineBreakEnumerator` |
| Temporary | A value of .NET that FerroUI gets an object of for one call: from a constructor, from its text, or from the items of a list | `Typeface`, `TextTrimming`, `TextDecorationCollection` |
| Object | An object of the property system, which has its handle | `Visual`, `Geometry` |

**Values of a property .NET has another type for.** A property whose type both sides know has one value, in a slot both read. Any other property has one of .NET beside that of FerroUI, which gets each value in one of four forms (`AvaloniaObject.Give`, `values.rs`): a number (the color of a solid brush is one), a text (the name of a trimming, the lines of a transition), the handle of an object or of a value .NET owns (`IFerroOwned`: shadows, a cursor, an icon, the operations of a transform), or a list of numbers (dashes, points). What the form stands for is a matter of the type of the property in FerroUI. A collection of parts, as the stops of a gradient, crosses as the handles of the parts that changed (`MediaParts`).

**Events.** An event without arguments that FerroUI has too is raised by FerroUI only. The generated event asks for it when the first handler is added (`FerroEvent`), and its object is known weakly.

**Parts of an object FerroUI made.** An object of .NET that is made for one of FerroUI reads the collection named in `parts` once (`MediaParts.Take`), and gives FerroUI each change of it from then on. So what FerroUI parses or copies, as the figures of a path, is there.

**Gestures.** The recognizers are those of FerroUI: a pointer that moves does not enter .NET for them, and an element shows those its control has too. A recognizer of an application derives from `GestureRecognizer`, whose four members are slots of the table of its class (`managed_gestures.rs`). The events of the gestures cross with their values, as a swipe does.

**Animations.** FerroUI runs them (`managed_animations.rs`). When one starts on an object, by `RunAsync` or by a style, .NET gives it its time and its key frames at once; a value both sides have crosses in its form, and one for a property of FerroUI beside that of .NET as the handle or the text it has there. Nothing of .NET is called for a step but the animator (`SetAnimator`, `RegisterCustomAnimator`) and the easing an application writes. A property of .NET whose values FerroUI does not know, as a brush, is animated in FerroUI, and its own has a marker at the priority of the animation as long as it runs: a read of it asks FerroUI for the value it has now, written as numbers (`described.rs`: brushes without pictures, effects, transforms, relative points), and .NET does not give that back to FerroUI. A binding for it in a key frame is read when the animation starts.

**Drawing.** `DrawingContext` is the class of the original with its states. The calls it leaves open are records (`drawing.rs`): the generator writes each from the method, and its number from the Rust source, so a new call needs no C#.

**What is read at once.** The graphemes, words, sentences and line breaks of a text, the glyphs a font has, and what a font says of itself cross as one list (`managed_typefaces.rs`), not item by item.

**Fonts.** A collection of fonts is one of FerroUI under its key (`managed_fonts.rs`): FerroUI reads the files, matches families and finds a font for a character. Its members are bound through `views`. An address of an asset of .NET (`avares`) is one the asset loader of FerroUI knows: it asks .NET for the bytes, and for what is in a folder (`FontAssets`, the hook `assets` of `language_binding.rs`), so a family is found by the same name on both sides and .NET parses none.

What a `FerroOwned` has is released on another thread as soon as its memory is gone, so a generated call keeps the owners alive until it returned. A call that takes an object reads its handle first, which may make the object, and then sends what .NET has set.

`recorded` names the classes whose calls are records in shared memory: an abstract one gets a class of records behind it (`DrawingContext`), and one that is its own writer has them in its methods (`ImmediateDrawingContext`). `bind.json` says what names cannot: `members`, `owned`, `inline`, `backed`, `temporary`, `texts`, `handles` and `made` (an object that may be one of .NET), `also` (another interface the class behind one of `backed` has), `converters`, `net` (members for types of .NET, with their body), `parts` (the collection an object of the media is made of, which is there from the start), `recorded`, `twins` and `text_parts` (the forms of the table above), `extends` (static classes whose methods for an object are those of its class: `TransformToVisual` is `Visual::transform_to_visual`), `views` (a class whose members are those of types of FerroUI with other names, and the handle of each), `fed` (a member that is one function of FerroUI, which takes what the arguments and the fields of the object say: `ManagedPopupPositioner.Update` is `ManagedPopupPositioner::place` with the screens and the scaling of the popup of the application, which gets the answer), `heard` (the platform a window of .NET is over: its constructors keep the platform and tell FerroUI what it says), and `calls` (functions the handwritten code uses, as `FerroAbi.ferro_...`).

A member the C ABI has no function for yet has one in `native/src/members.rs`, by the rules of the C ABI: a status comes back, the results go to pointers at the end, and `present` says whether there is one. Its name is `ferro_avalonia_`, the type and the member (`ferro_avalonia_geometry_clone`); the object comes first, as `object` for one of the object model and as `this` for another. The generator reads the signatures (`AbiModel.Native.cs`) and binds them as those of the C ABI, before a function of the same name there, for the classes below the type too. When the C ABI has the member, its function here goes.

What such a function takes and gives says its signature. `has_x` before `x` is a value, a text or a list that need not be there, and `present` after a result or a list says whether that is. Where .NET passes an object or a value that FerroUI has none of, the function asks for what is in it by the names of its properties, and for what is in a value inside it that need not be there by both names: `ImportImage(handle, properties)` is `import_image` with `handle`, `handle_descriptor`, `width`, …, `vulkan_properties_layout`. A function that ends with `completed`, its data and its release is a `Task` or a `ValueTask` of .NET: FerroUI calls it once, with a status and the handle of what came of it (`Told` in `members_composition.rs`). Who waits for the task goes on with a job of its own, not inside the work of FerroUI that ended it; `at_once` of `bind.json` names the classes whose documentation promises the opposite.

**Plain members.** A member whose official code is a line without a branch over the public API (a constant, a cast, a call of another member, a property set from a parameter) is a fact as a default value is. `PlainCode` reads it from the official assembly, and writes it as C#. Anything with logic has no answer there: it is bound to FerroUI, linked from upstream, or written by hand. With the variable `GUESSED` set to a file the generator lists the members it has neither for.

**Classes that keep values.** An easing, a key frame, a transition between pages, an immutable brush or a typeface is values and a few rules about them. The values are properties of .NET, and what is computed from them is one call that gets them all (`ferro_avalonia_spline_easing_ease`, `ShimEmitter.Kept.cs`, `AbiBinder.Held.cs`). The rules are data in `bind.json`: `ranges` (the least and the greatest number, or that the value says itself whether it is one), `either` (properties of which one can be set), `refusals` (the exception of a class whose text cannot be read, where that is not one of the format), `compared` (the values that make two objects equal), `says` (members that give the value of another one, as the text of an immutable brush gives its color), `keeps` (a class that passes its members on to one object), and `served` (an interface whose members the runtime has for all classes of these packages). What an immutable object copies from another one, `Affects…`, `MergeWith` and `CompareTo` follow from the names and types. Such a class has no object in FerroUI, or one with its handle; it never has both.

### 4.5 Recorded Facts

Metadata does not say what a default value is, which values a property refuses, whether it is inherited or how an event is routed. The generator runs the official assemblies once (`--facts`) and records this in `bindings/dotnet/model/avalonia-properties.json`, which the generated code is written from. Prefer a new fact or a new rule of the generator to handwritten code: a class needs a file in `Runtime/` only for behaviour that is of .NET.

### 4.6 Members of the Classes of Elements

`ElementBinder.cs` gives the members of the controls that nobody wrote their calls of the C ABI: methods that are not virtual, properties that can only be read, and lists of elements. What FerroUI gives back becomes an object through `FerroObjects.Take`: the one it has, or a new one of its class (`FerroClasses.g.cs`, by the numbers of the classes). Where .NET must not have an object for an element of FerroUI, as the panel of a template of FerroUI, the member is written by hand; `idle` in `bind.json` names members that stay without a body, or keep their value in .NET. Virtual members are not bound: FerroUI calls them. A direct property that can only be read and has an object of FerroUI, as `ContentPresenter.Child`, reads it in FerroUI. The settings a template reads of a control (`TemplateSettings`) are one object for the life of the control, which keeps it.

### 4.7 Linked Upstream Source

What exists in .NET only (rule 10) is not generated and not written again: the projects compile the upstream file as it is, from the submodule `third_party/Avalonia`, which is the release the packages replace. These are collections of .NET objects, observables, weak events, logging, converters, the dispatcher, data and file transfer, assets, the desktop lifetime, the headless session, attributes, options and arguments of events, the remote protocol, and the contexts of EGL, which run on any thread while the objects of FerroUI belong to the UI thread.

- `bindings/dotnet/links.props` is the one list: a group for each project, a `Linked` item for each file, with its path below `third_party/Avalonia/src`. A `LinkedResource` is embedded under its `LogicalName`.
- `Directory.Build.targets` adds the files to the compilation of the project. When the submodule is not there, the build stops and says the command: `git submodule update --init --checkout third_party/Avalonia`.
- The generator (`LinkedSource.cs`) reads the same list. A type that a linked file declares counts as a whole, and nothing is generated for it. `Runtime/` may add members to a linked type that is `partial`, as to `Dispatcher`; the compiler reports anything declared twice.
- A class that is a table of functions of a native library (`GlInterface`, `EglInterface`) is not linked: the generator (`ShimEmitter.EntryPoints.cs`) writes it from the attributes the metadata has for each method, which say the names of the function, the version or the extension that has it, and whether it may be missing. A method is one call of its address.

**A source with members of our own.** `bindings/dotnet/originals.json` names sources that cannot be linked as they are, because FerroUI has a part of the class. The generator (`OriginalSource.cs`) writes such a source as `partial` classes into `Generated/Originals`, without every member that `Runtime/` declares with the same signature. So a member is replaced by writing it, and comes back by deleting it. For a class FerroUI has most of, `only` lists the members that are taken, and the declarations in the file are the generator's; `without` leaves members out, and `named` gives one another name, so that the member that replaces it can call it. Take a member only when it has no part of the engine in it: it reads and writes the public API, throws for its arguments, or keeps an object of .NET. A source of which only some members are taken keeps the `using` lines of the namespaces these name a type or call an extension method of (`NamespaceNames.cs`).

To link a file: add its line to the group of the project, delete the handwritten declarations of its types, run the generator, and build. If the compiler misses an internal helper, link the file of the helper too. If it misses an internal member of a type that FerroUI implements (`Compositor`, `TopLevel`, `SelectionModel`), do not link the file and do not write the member by hand; `internals` in `bind.json` has those the generator can write. The files are never edited, and these are not linked:

- What FerroUI does in Rust: properties, styles, layout, input, rendering, text, animation and the behaviour of controls. A file that registers an `AvaloniaProperty` belongs here, except for the controls below.
- Files under another license than MIT or BSD. The notices of the others are in `NOTICE.md`, which every package with managed assemblies carries as `THIRD-PARTY-NOTICES.txt`.

A member of an interface that has a body is written with it where that is one call or a constant (`PlainCode.cs`), and else as one that answers nothing. An interface whose members do more has to be linked.

A class whose work FerroUI does itself and that no application makes is in `absent` of `bind.json`, with the reason: its members are declared, and it throws `NotSupportedException` with that reason when it is made. So nothing answers as if it had worked.

**Controls.** The source of a control is linked only when all of this holds:

- Its work is with objects that only .NET has, and it does it with elements that FerroUI lays out, styles and draws. `TableView` makes cells from bindings and templates of .NET; `TransitioningContentControl` hands contents from one presenter to another.
- FerroUI has no state of it that has to agree with .NET. The element in FerroUI is one of the base class, and FerroUI's own class of that name is not used: there is one owner.
- It needs no state inside a type that FerroUI implements. An internal member it calls may be one the C ABI has, or one that follows from public members: `internals` in `bind.json` names it, and the generator writes it.

Such a control must not draw, handle text, virtualize, or measure many elements itself: each member it overrides is a call for each element in each pass. A control with such work stays in FerroUI, also when its tests would pass with the linked source. Its gaps are closed in FerroUI, in the C ABI or in the generator.

A class of linked source counts as one of an application: the generator names it to the runtime (`OwnAssemblies.Linked`), so that FerroUI calls the members it overrides. Its theme is the one the themes of FerroUI have for a control of its name, which are compiled into the library: a package has no document of a theme, because the loader of documents would then be in every application with that theme.

### 4.8 Controls of a Crate Beside the Others

The color picker is a crate of its own in FerroUI (`ferroui-controls-color-picker`), a package of its own in .NET, and a feature of the native library (`color-picker`). It is generated as the controls of `Avalonia.Controls` are. What differs is that a library without the feature has none of it:

- **Classes.** The model of the C ABI numbers the classes of the main crates only. `classes` in `bridge.json` says the feature, the package and the class above for each of the crate, and `FerroIds` has numbers below 0 for them. The objects of FerroUI have other numbers, which the library gives when it loads the crate: .NET asks for the number of a class by its name (`beside.rs`). Without the feature the answer is 0.
- **Functions.** `features` in `bind.json` says which header of the C ABI needs which feature. In a library without it the places of its functions in the table answer that the call is not supported, so the numbers of all others stay the same.
- **Members and events.** They are in `members` with the others. One that changes a value (`changes`) or an event with values (`values`) gets them in the place of four numbers, in the form both sides have.
- **Receivers.** A function of .NET that only the crate calls is under `package_receivers`, and is given to FerroUI when the first object of its class is made. The palettes an application implements (`IColorPalette`) are asked that way; one of FerroUI crosses by its handle, and no call comes back for it.
- **Converters.** They have the numbers in `converting` after those of the controls, and convert through the same function (`ferro_avalonia_convert`), which gives those of a crate to `beside.rs`. The object of .NET has only what is set of it, and an answer that is a value given is the same object of .NET. The static functions of its class are calls as those of a static class.
- **Styles.** An application includes them by the address they have in the official package (`avares://Avalonia.Controls.ColorPicker/Themes/Fluent/Fluent.xaml`, or `Simple/Simple.xaml`). `AvaloniaXamlLoader.Load` asks FerroUI for a document first (`ferro_avalonia_document`): that of `avares://Avalonia.<package>/<path>` is the compiled `ferres://FerroUI.<package>/<path>`, and the include has the styles of FerroUI. Markup that is loaded at run time may name such an address too. The library has the styles for the Simple theme only with the feature `themes-simple`.

A second crate of this kind needs its classes in `bridge.json`, a line in `features`, and in `beside.rs` what it has values of.

---

## 5. Bait-and-Switch NuGet Packaging Strategy (`FerroUI.DotNet.*`)

### 5.1 Assembly Identity & OSS Public Signing

The assemblies of the official packages 12.2.1 use OSS strong-name public signing:
- `Avalonia.Base`, `Avalonia.Controls`, `Avalonia.Desktop`, `Avalonia.Markup`, `Avalonia.Markup.Xaml`, `Avalonia.Themes.Fluent`, `Avalonia.Themes.Simple`, `Avalonia.Controls.ColorPicker`, `Avalonia.Fonts.Inter`, `Avalonia.Dialogs`, `Avalonia.DesignerSupport`, `Avalonia.Skia`, `Avalonia.Headless`, `Avalonia.Win32`, `Avalonia.Win32.Automation`, `Avalonia.X11`, `Avalonia.Wayland`, `Avalonia.Native`, `Avalonia.FreeDesktop`, `Avalonia.FreeDesktop.AtSpi`, `Avalonia.HarfBuzz`, `Avalonia.LinuxFramebuffer`, `Avalonia.Browser`, `Avalonia.OpenGL`, `Avalonia.Vulkan`, `Avalonia.Metal`, `Avalonia.MicroCom`, `Avalonia`:
  - `PublicKeyToken = c8d484a7012f9a8b` (derived from `AvaloniaPublicKey.snk` public key blob)
  - `AssemblyVersion = 12.2.1.0` (`0.7.0.0` for `Avalonia.DesignerSupport`)
- `Avalonia.Remote.Protocol`:
  - `PublicKeyToken = 7ecde292c616a9f3`
  - `AssemblyVersion = 12.2.1.0`

By compiling with `<PublicSign>true</PublicSign>` and `<AssemblyOriginatorKeyFile>` containing the public-only `.snk` blob (standard .NET OSS public signing—no private key required, fully supported by CoreCLR/.NET 11), our generated assemblies have **bit-for-bit identical `AssemblyName` identity** to the official packages.

### 5.2 Bait-and-Switch Package Anatomy

Each `FerroUI.DotNet.*` NuGet package ships:
```
FerroUI.DotNet.12.2.1-ferroui.1.nupkg
├── ref/net11.0/                          <-- BAIT: Portable compile-time reference assemblies
│   ├── Avalonia.dll
│   ├── Avalonia.Base.dll
│   ├── Avalonia.Controls.dll
│   ├── Avalonia.Markup.dll
│   ├── Avalonia.Markup.Xaml.dll
│   ├── Avalonia.Dialogs.dll
│   ├── Avalonia.DesignerSupport.dll
│   ├── Avalonia.Metal.dll
│   ├── Avalonia.MicroCom.dll
│   ├── Avalonia.OpenGL.dll
│   ├── Avalonia.Vulkan.dll
│   ├── Avalonia.Remote.Protocol.dll
│   └── FerroUI.Avalonia.Interop.dll
├── lib/net11.0/                          <-- SWITCH (portable fallback runtime assemblies)
│   └── ... (FerroUI C ABI-backed implementation assemblies)
├── runtimes/
│   ├── linux-x64/lib/net11.0/            <-- SWITCH (Linux x64 runtime assemblies)
│   ├── win-x64/lib/net11.0/              <-- SWITCH (Windows x64 runtime assemblies)
│   └── osx-arm64/lib/net11.0/            <-- SWITCH (macOS arm64 runtime assemblies)
├── build/ & buildTransitive/
│   ├── FerroUI.DotNet.props            <-- XAML items, .NET 11 settings, compatibility props
│   ├── FerroUI.DotNet.targets          <-- Bait-and-switch transitive replacement,
│   │                                         XAML resource embedding & compilation
│   └── FerroUI.DotNet.Deploy.targets   <-- CoreCLR Composite R2R (.mibc) & NativeAOT presets
└── analyzers/dotnet/cs/
    └── FerroUI.Avalonia.Generators.dll   <-- Roslyn incremental source generator for XAML
                                              InitializeComponent() & x:Name fields
```

### 5.3 `FerroUI.DotNet.*` NuGet Package Suite

The packages with managed assemblies, and the native one of one platform. `python3 scripts/release/nuget_packages.py list` names all of them, with those for the framebuffer of Linux, Android, iOS and the browser; [the native packages](dotnet-native-packaging.md) have a document of their own.

| NuGet Package ID | Assemblies / Payload | FerroUI Rust Crates Covered |
|---|---|---|
| `FerroUI.DotNet` | Core shim of the official packages 12.2.1 (`Avalonia`, `Avalonia.Base`, `Avalonia.Controls`, `Avalonia.Markup`, `Avalonia.Markup.Xaml`, `Avalonia.Dialogs`, `Avalonia.DesignerSupport`, `Avalonia.Metal`, `Avalonia.MicroCom`, `Avalonia.OpenGL`, `Avalonia.Vulkan`, `Avalonia.Remote.Protocol`) + `FerroUI.Avalonia.Interop` + XAML Source Generator + Bait-and-Switch MSBuild targets | `ferroui-base`, `ferroui-controls`, `ferroui-markup`, `ferroui-markup-syntax`, `ferroui-markup-xaml`, `ferroui-markup-xaml-loader`, `ferroui-dialogs`, `ferroui-designer-support`, `ferroui-metal`, `ferroui-microcom`, `ferroui-opengl`, `ferroui-vulkan`, `ferroui-remote-protocol`, `ferroui-system`, `ferroui-capi`, `ferroui-avalonia-native`, `xamlx` |
| `FerroUI.DotNet.Desktop` | `Avalonia.Desktop`, `Avalonia.Win32`, `Avalonia.Win32.Automation`, `Avalonia.X11`, `Avalonia.Wayland`, `Avalonia.Native`, `Avalonia.FreeDesktop`, `Avalonia.FreeDesktop.AtSpi`, `Avalonia.Skia`, `Avalonia.HarfBuzz` | `ferroui-desktop`, `ferroui-win32`, `ferroui-x11`, `ferroui-wayland`, `ferroui-native`, `ferroui-freedesktop`, `ferroui-skia`, `ferroui-harfbuzz` |
| `FerroUI.DotNet.Themes.Fluent` | `Avalonia.Themes.Fluent` | `ferroui-themes-fluent` |
| `FerroUI.DotNet.Themes.Simple` | `Avalonia.Themes.Simple` | `ferroui-themes-simple` |
| `FerroUI.DotNet.Themes.Extras` | `FerroUI.DotNet.Themes.Extras` (`WinUITheme`, `MaterialTheme`, `MacOSTheme` + `AppBuilder` extensions) | `ferroui-themes-winui`, `ferroui-themes-material`, `ferroui-themes-macos` |
| `FerroUI.DotNet.Fonts.Inter` | `Avalonia.Fonts.Inter`, with the six font files as its assets | `ferroui-fonts-web`, `ferroui-fonts-web-core` |
| `FerroUI.DotNet.Controls.ColorPicker` | `Avalonia.Controls.ColorPicker` | `ferroui-controls-color-picker` |
| `FerroUI.DotNet.Headless` | `Avalonia.Headless` (shared-memory framebuffer capture + input simulation) | `ferroui-headless`, `ferroui-headless-vnc` |
| `FerroUI.DotNet.Backends` | `Avalonia.LinuxFramebuffer`, `Avalonia.Browser`, `FerroUI.DotNet.Backends` (`UseFerroUI` with its options, or one of `UseFerroSkia`, `UseFerroVelloGpu`, `UseFerroProGPU`, `UseFerroQuartz`, `UseFerroDirect2D`, `UseFerroWayland` and the others) | `ferroui-vello`, `ferroui-progpu`, `ferroui-progpu-rust`, `ferroui-quartz`, `ferroui-direct2d`, `ferroui-linuxframebuffer`, `ferroui-browser`, `ferroui-android`, `ferroui-ios`, `ferroui-winui` |
| `FerroUI.DotNet.Crates` | Typed access & metadata catalog for **every FerroUI crate** (13 categories: TreeDataGrid, Dock, Charts, LiveCharts, Edit, TextMate, Markdown, WebView, Pdf, Inking, Motion, Media/Camera/Video/Qr, Media3D/Rendering3D, Pretext, ProTranslate, Reactive/ReactiveUI/DynamicData/Splat, Behaviors, DependencyInjection, DevTools, Diagnostics, HotReload, Inspect, Mcp, Designer, etc.) | **Every crate of the workspace (`src/*`)** |
| `FerroUI.DotNet.Native.linux-x64` | Native `runtimes/linux-x64/native/libferroui_avalonia.so` (16 MB stripped release; optional `.a` for NativeAOT via `FERRO_INCLUDE_STATIC_LIB=1`) | Compiled `ferroui-avalonia-native` release binary |

---

## 6. Alignment with Ongoing FerroUI C ABI Work

This implementation is explicitly designed to harmonize with all active C ABI tracks in FerroUI:
- **#2095–#2153 (C ABI Generator / Model Format 2 & Area Shims)**: `ferroui-avalonia-native` is a native bridge crate of its own (`bindings/dotnet/native`). What the C ABI lacks goes into its generator, for every language (rule 3); what only .NET needs in the engine is behind the feature `language-binding`, so programs in Rust and in C do not grow ( `size_gate.py all` = 0 problems, `capi_abi_check.py` = 0 breaks, `capi_conventions.py` = 0 problems). Our crate catalog generator (`scripts/generate_ferroui_crate_catalog.py`) produces compatible crate/item metadata across all crates.
- **#2110–#2114 (Tagged Values, Versioned API Table, GC Lifetimes, Host Integration, Compiled Markup)**: `FerroAvaloniaApiTable` adopts the versioned function-table + capability-discovery pattern; `FerroElements` and `FerroWeak` tie the lifetimes of both sides with weak handles only (section 3.6).
- **#2069–#2093 & #2174–#2177 (Shared Buffers, Input, A11y, Animations, Headless Capture)**: the pixels of a rendered frame are read where FerroUI has them (path 5 of section 3.2), for tests of what is drawn and the check of the ControlCatalog.
- **#2231–#2234 (CoreCLR Composite R2R, Zero-Boxing, Signals, Frames, Single Dispatcher, C# Perf Gate)**: The hot ways of `FerroUI.Avalonia.Interop` apply `[AggressiveInlining]`, callback-safe `[SuppressGCTransition]`, `FerroSharedSignals`, `FerroSlots`, `FerroSharedRing`, `FerroSharedFrameBuffer`, `FerroDispatcher`, `FerroUI.DotNet.Deploy.targets` (Composite R2R / Partial R2R / NativeAOT), and emits `CAPI {...}` gate protocol lines for `scripts/perf/gate.py`.

---

## 7. Performance, Quality, and Validation Gates

1. **C ABI Quality & Size Gates**:
   - `python3 scripts/release/capi_conventions.py` -> 0 problems
   - `python3 scripts/release/capi_abi_check.py --git origin/main` -> 0 ABI breaks
   - `python3 scripts/capi/size_gate.py all` -> 0 problems (`roots`, `optional`, `deps`)
   - `python3 scripts/test_generate_bindings.py` -> all pass
   - `python3 scripts/generate_ferroui_crate_catalog.py --check` -> up to date
   - `python3 scripts/conventions/private-references.py` -> 0 findings
2. **Binary Compatibility Gate**:
   - `FerroUI.Avalonia.ApiCompat` -> **100.00%** public/protected type, signature, inheritance, interface, generic constraint, `AssemblyVersion`, and `PublicKeyToken` parity across all 29 assemblies of the official packages 12.2.1 (`lib/` and `ref/`)
   - Binary drop-in test with a program compiled against the official packages 12.2.1 (`FerroUI.Avalonia.BinaryCompatTest`) -> **100% pass without recompilation**
3. **Performance Gates**:
   - Rust `ferroui-capi` `call_overhead` (`CALL_OVERHEAD_GATE=1`) baseline + `ferroui-avalonia-native` unit tests
   - .NET 11 `FerroUI.Avalonia.Benchmarks` (emitting `CAPI {...}` lines) comparing direct Rust, C ABI, `FerroUI.DotNet` shim, `FerroSharedSignals`, values in the slots of an element, `FerroSharedFrameBuffer`, single-dispatcher events, XAML materialization, and headless Vello layout+render+zero-copy pixel capture
4. **Window on a Desktop** (`bindings/dotnet/tests/FerroUI.Avalonia.DesktopTest`, run by hand): jobs, `await`, nested loops, transitions, exceptions and the exit code of an application. Headless tests run the jobs themselves and cannot show that nobody else does.
5. **ControlCatalog End-to-End Validation Gate**:
   - Full ControlCatalog built against packed `FerroUI.DotNet.*` NuGet packages from a clean local feed on `.NET 11.0.101`
   - Automated headless + rendered framebuffer verification (12 December 2026: `23/23` checks passing across 7 `.axaml` pages, all 5 themes, Light/Dark, and 6 non-blank Vello pixel-verified renders).
6. **The Boundary**: the checks of the guide in section 8.

---

## 8. A Guide for Contributors

State is in FerroUI. .NET reads it from shared memory or with a leaf call, changes it with a call, and is told only what somebody there asked to hear. Take the first row that fits; the rules are in section 2.1, the pattern to follow is section 3.6.

| You add | What to do | What fails when a step is forgotten |
|---|---|---|
| A member FerroUI has | Nothing by hand: the generator binds it by its name. Where a name or a type differs, one entry in `bind.json`. What the C ABI lacks is public API in Rust first, then the C ABI and its model are written again (`ferroui-capi-gen extract`), then the C#; what only .NET needs, or needs before that, is a function in `members.rs` (section 4.4) | `ferroui-capi-gen extract --check` and `generate_dotnet_ids.py --check` while the model is old; a library of another run than the C# does not start (fingerprint). The generator lists a member that has no body (`GUESSED`, section 4.4) |
| A member that exists in .NET only | Link its file (`links.props`), or take single members of it (`originals.json`); section 4.7 | The compiler, for a member declared twice or a helper that is missing; `dotnet_handwritten.py --check`, when it is written again by hand |
| A call from FerroUI for what an application overrides or listens to | A hook, below | `generate_dotnet_bridge.py --check`; the compiler of either side; own tests, for a class that does not ask for its hook |
| State of FerroUI that .NET reads | A leaf read, below | `generate_dotnet_bridge.py --check`; the C# compiler, for a function that is not declared |
| A property a class of the packages reacts to | An entry in `changed` of `bridge.json`, or, where that says too little: compare `change.Property` in its `OnOwnPropertyChanged`, then `python3 -I bindings/dotnet/tools/hears.py --write` | `hears.py` without `--write`, in CI. Without the entry the class is not told of a change that is written in shared memory |
| A member that generated classes override, or a list of what is below an element | An entry in `virtuals` of `bridge.json`, with the answer where no class overrides it, or in `lists` | The compiler, for an override of a member that is not there |
| A value of a type both sides have | A line in `kinds!` and one in `kinds_by_use!` (`slots.rs`), and the name of the type in `KIND_TYPES` of the script that writes `ValueKind<T>` | The build of the library compares sizes and places of the fields |
| A new way across, or a change of one | The model in `formal/FerroLean/Bindings/DotNet`, the source contract in `formal/contracts.json`, and [the map](dotnet-boundary-map.md), in the same commit as the code | `python3 formal/tools/verify.py`; `run.sh <library> budgets` in `benchmarks/FerroUI.Avalonia.Budgets`, for more calls or bytes than before |

**A hook.**

1. Name it in `hooks` of `bridge.json`, and add what FerroUI calls to `calls`, with its arguments and a sentence. `python3 scripts/generate_dotnet_bridge.py` writes the constant, the struct and the receiver on both sides.
2. Replace the slot for it in `patched` (`managed.rs`). The slot calls `original_table(this)` first or last, as the original order asks, and never `original(this)`: once the .NET object is gone, the latter is the slot itself.
3. Answer it in C# (`Element…`), and ask for it in `OverriddenMembers`: with `IsOfApplication` for an override, or by name for a class of the packages. An event asks for its object when the first handler comes (`RequestHooks`).
4. Test both: that an override is called, and that an element without one is never called.

**A leaf read.**

1. Write an `extern "C"` function with `#[no_mangle]`, a sentence and a `# Safety` part in a file of `bindings/dotnet/native/src` that `imports` in `bridge.json` names, with `let _leaf = leaf();` as its first line. The generator declares it in C# without the transition of the collector. A function of the C ABI that only reads is found by itself (`python3 scripts/dotnet_leaves.py --write` after a change of the Rust source, checked in CI; `--why NAME` says what is in the way).
2. It reads, returns numbers, structs or weak handles, and calls nobody. It must not call .NET, wait, release an object or raise an event. The tests of the library fail where one that starts with `leaf()` reaches for the functions of .NET; nothing finds one that waits, and the process fails at some later point: when in doubt, it is no leaf.
3. Memory both sides know the layout of needs no function: give its address once, as `ferro_avalonia_left` does.

**A call that may run code of .NET** stands between `FerroElementBridge.Enter()` and `Leave()`, or `Begin()` and `Leave()` where the function starts with `take_first!()` (section 3.8), so that an exception of an override is thrown after FerroUI has returned, and its function runs in `status_of`, so that no panic crosses the boundary. A refusal of FerroUI arrives as an exception with its text.

**An exported function never panics for something an application can cause.** A wrong argument, a null, a handle of an object that is gone or of another class, a value of another type, an index out of range, a call from another thread, an operation the state refuses, and an exception of .NET in a handler, an override, a converter or a template are results: the function returns a status and records its text (`shim::fault`, `shim::failed_as`), and .NET throws the exception that belongs to the status. Where the engine refuses, it does so with a `Result` or a `try_` function, and the exported function passes the error on. Do not write `panic!`, `unwrap`, `expect` or an index that is not checked for any of these, and do not rely on `catch_unwind`: a library built with `panic = "abort"` has none. A panic is left for a fault of FerroUI itself.

**Before a pull request:** the own tests (`tests/FerroUI.Avalonia.Tests`), the tests of the official packages (`tests/UpstreamAvalonia`), and the scripts of the table. What differs from the original is an entry in [the deviations](porting/DEVIATIONS.md#ferrouidotnet-bindingsdotnet).


