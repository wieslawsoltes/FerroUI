# Using FerroUI from your language

FerroUI is a Rust framework with one C ABI (`ferroui-capi`, the header
`src/FerroUI.CApi/include/ferroui.h`) that every language with a foreign function interface
can call. This guide is for application and binding authors: how to call it correctly from
your language, and how to take the fastest path for each kind of work. The core ABI specification
is docs/c-abi.md; the generated per-area reference catalog (every function, struct, enum, callback
table, constant, ownership/threading rule, memory-sharing shape, and 8-language example) is
docs/c-abi-reference.md; the rules generated bindings follow are docs/bindings-design.md.

## 1. Start from a generated binding

If your language has a generated binding (Osprey today, `bindings/osprey`, docs/osprey.md),
use it: it already passes constant IDs, picks the fastest path for each operation and maps
errors and callbacks to your language. Write against the header directly only for a
language without a binding, or to write one. Either way the rules below hold.

## 2. The fastest path

**Frames for structure, shared memory for values that change, direct calls for the rest.**

| You want to | Use | Avoid |
| --- | --- | --- |
| Build a view, or change its structure | A frame: fill a buffer and call `ferro_frame_commit_bytes` once per update (or the scalar writer `ferro_frame_open`, `ferro_frame_str`, ... and `ferro_frame_commit` when your language cannot write memory) | One call per element and property |
| Skip a subtree that did not change | A memo element (`ferro_frame_memo`) and `ferro_frame_reuse` with a version you raise whenever the subtree changes | Building and sending it again |
| Change a value of a view (a counter, a progress, a colour, a text) | A signal slot bound to the property (the frame `bind` record or `ferro_signal_bind`): a store and a dirty bit | Sending the frame again for one value (58 times slower for 100 elements) |
| Change many values at once | Stores and dirty bits for all of them; one apply at the next commit, the end of the dispatch, or `ferro_signals_apply` | A setter per value from a loop that runs every frame |
| Produce values on a worker thread | A store of a numeric slot from that thread | `ferro_post` per value |
| Read what the user changed (text, slider, selection, check state) | A watched slot (`ferro_signal_watch`): a load, and the version or `ferro_signal_take_changed` to know whether it moved | Calling a getter every frame or in a loop |
| Read a text value | A text slot, read with `ferro_signal_get_cstr` only when its version moved | Reading the text on every frame |
| Handle events | `ferro_subscribe_dispatch` into one dispatcher (`ferro_frame_dispatcher`), or `ferro_subscribe` with one function and the token as an index into your table of handlers | A native thunk or closure per handler |
| Set up: create, add children, show, subscribe | Direct calls | |
| Write a property once, outside a hot path | A direct setter (`ferro_set_f64`, `ferro_set_str`, ...): one call is cheaper than a store and an apply | A slot for a value written once |
| Read a property once | A direct getter with a fallback (`ferro_get_f64_or`, ...) | |
| Write or read many properties where each call is expensive (ctypes, a managed runtime) | One `ferro_set_values` or `ferro_get_values` with an array of records (docs/c-abi.md, section 27) | One foreign call per property |
| Receive what an event carries | `ferro_subscribe_values`: the position, the button, the key and a property value as tagged values in one callback | A call per argument from inside the handler |
| Open the library at run time | `ferro_get_api` and the entries of the table, after checking `size` and `features` (section 28) | Looking up every symbol at load |
| Give a handle back from a finalizer | `ferro_release_any` (any thread, no lock); a cache of wrappers with weak handles and `ferro_wrapper_set` (section 29) | Posting a release per object, or keeping controls alive from a cache |

A signal write is not a faster setter: it pays where it batches, comes from another thread,
or updates a bound value of a frame. A signal read is always cheaper than a getter (a load
against a call: 0.3 to 0.6 ns against 7.3 ns in C and Rust). The measurements are in
docs/c-abi.md, sections 13 and 14.

## 3. Calling the ABI from your language

Use the fastest FFI path your language has, and declare the functions with plain scalar
signatures (`int64_t`, `uint64_t` handles, `double`, `bool`, pointer and length for text):

| Language | How to call | Notes |
| --- | --- | --- |
| C, C++, Zig | include `ferroui.h`, link the library | Optionally link-time optimisation across languages (docs/c-abi.md, 13.4) |
| Rust | `extern "C"` declarations from the header, or `ferroui-capi` as a Rust library | A Rust application uses the framework directly, not the ABI |
| C#, F# | `[LibraryImport]` with blittable signatures; `[SuppressGCTransition]` **only** on callback-free leaf calls (`ferro_get_*_or`, `ferro_get_handle`, `ferro_retain`, signal reads, frame buffer writers) — **never** on writes, `ferro_release`, or `ferro_signals_apply` | Pass `string` through `ferro_set_str16` / `ferro_frame_str16` (UTF-16, no transcoding); use `FerroObject` parameters to avoid boxing |
| Java, Kotlin | Foreign function API (Panama): `Linker.nativeLinker().downcallHandle(...)`, with `Linker.Option.critical(false)` on leaf calls | Keep the method handles in `static final` fields |
| Swift | Import the header through a module map or a bridging header | Strings: `withCString` and a negative length, or the UTF-8 view and its count |
| Dart | `@Native` declarations, `isLeaf: true` on leaf calls | Run the UI on the isolate whose thread called `ferro_init` |
| Go | cgo; call `runtime.LockOSThread()` in `init` of the package that runs the UI | Each cgo call costs more than in other languages: frames and signals matter most here |
| Python | `cffi` in API mode for anything called often; `ctypes` is fine for setup | Keep per-frame work in frames and signals, not in Python loops of calls |
| JavaScript (browser) | The WebAssembly exports of the library | Text as UTF-16 (`ferro_set_str16`) from JS strings |
| Osprey | The generated binding (`extern fn` of scalars, named functions) | docs/osprey.md |
| Lean 4 | Per-area C11 shims (`dlopen` / `LoadLibraryA`) + unboxed `UInt64` handles | docs/lean4.md |
| Blood | `extern service FerroAbi` over per-area C11 shims + `@repr(transparent)` `u64` handles | docs/blood.md |

Rules every caller follows:

- **Check the version and the model once at start**: `ferro_abi_version()` against
  `FERRO_ABI_VERSION`, and `ferro_api_fingerprint()` against the fingerprint of the model your
  IDs come from.
- **Use constant IDs.** Generated bindings pass the stable IDs of the model
  (`bindings/model/ferroui-api.json`). Hand-written code looks each name up once
  (`ferro_type_id`, `ferro_property_id`, `ferro_event_id`) and keeps the integer; never look a
  name up per call.
- **Register the classes you use** before `ferro_app_run`: call the entry of each class
  (`ferro_type_window()`, `ferro_type_button()`; generated bindings call them in
  `registerTypes()`). An entry returns the type ID. A library built without the tables of types
  knows only the classes registered this way, and a program that links it statically keeps only
  those and the theme they need (docs/c-abi.md, section 16).
- **The UI thread.** UI calls run on the thread that called `ferro_init` or `ferro_app_run`
  (the main thread on macOS). From any other thread, post the work (`ferro_post`,
  `ferro_post_data`) or store numeric signal slots.
- **Handles are integers with a reference count.** Release what you created once the tree
  holds it (`ferro_release`); the framework owns its tree. Retain a handle you keep beyond a
  callback (`ferro_retain`). A stale handle is an error, never a crash.
- **Text** is UTF-8 with a length in bytes (a negative length for a NUL-terminated string),
  borrowed for the call, or UTF-16 through `ferro_set_str16` and `ferro_frame_str16`.
- **Errors are return values.** Every call returns a status, an ID, a handle or a value with a
  fallback; read `ferro_last_error_code()` and `ferro_last_error()` after a failure and turn
  them into your language's error. Never ignore a negative status.
- **No structs by value, no varargs.** Everything crosses as scalars or a pointer and a length,
  which every FFI handles (Go's cgo and Python's `ctypes` handle structs by value poorly).
- **Do not cache what is already cheap.** The thread check is one comparison and IDs are
  constants; a wrapper object is its handle and nothing else (a value type where your language
  has one: a `readonly struct` in C#, a `struct` in Swift, a `value class` in Kotlin).

## 4. Callbacks into your language

Events, posted work and (with #974) the members of controls you write call back into your
code. To work in every language and stay fast:

- **A plain function pointer and an integer or a data pointer, no closures.** Give the library
  one function and keep your handlers in a table on your side; the token is the index
  (`ferro_subscribe`), or the `void *` is your object (`ferro_subscribe_data`, with a release
  function the library calls when the handler is gone).
- **Keep the callback and its data alive.** In a garbage-collected runtime the data pointer is
  a pinned handle (`GCHandle` in .NET, a global reference in Java, `Unmanaged` in Swift,
  `cgo.Handle` in Go, a kept `ffi.new_handle` in Python), freed in the release function.
- **Callbacks run synchronously on the UI thread**, and may call the ABI again (set a property,
  add a child, read a value): the library holds none of its own state while it calls out.
- **Never let an exception cross the boundary.** Catch everything in the callback and return a
  result (`0` or a status); the binding reports the failure in your language.
- **Keep callbacks short.** Layout and rendering call back only for elements that changed, and
  rendering is retained (the GPU scene replays what was drawn until the element is
  invalidated), so the cost of a callback matters only for work that runs often.

| Language | Callback mechanism | Typical cost of one callback |
| --- | --- | --- |
| C, C++, Rust, Zig | function pointer | 1 to 2 ns |
| C#, F# | `[UnmanagedCallersOnly]` function pointer (`delegate* unmanaged`) | a few ns |
| Swift | `@convention(c)` function and a context pointer | a few ns |
| Java, Kotlin | upcall stub (`Linker.upcallStub`) | 10 to 20 ns |
| Dart | `NativeCallable.isolateLocal` | tens of ns |
| Go | exported cgo function | 50 to 100 ns or more |
| Python | `cffi` `@ffi.def_extern` (API mode) or `ctypes` callback | around 1 us |
| JavaScript (browser) | imported function of the WebAssembly module | a few to tens of ns |
| Osprey | named function | docs/osprey.md, section 6 |
| Lean 4 | single C trampoline -> `lean_apply_3` | docs/lean4.md, section 3 |
| Blood | `@c_fn` native C function pointer (`std.ffi.CFn`) | docs/blood.md, section 2 |

These costs are typical for each FFI, not measurements of FerroUI; each binding's benchmark
measures its own (docs/bindings-design.md, section 2, item 7).

**Asynchronous calls** (pickers, the clipboard, launching, permissions) return an operation ID
with one completion callback of the same form (docs/c-abi.md, section 21). Wrap the pattern once in
the idiom of your language: the start call makes a `Task`, a `Future` or a promise, the completion
callback resolves it, and its drop or cancellation calls `ferro_operation_release` or
`ferro_operation_cancel`. A language without closures dispatches on the token, or polls
`ferro_operation_status`.

## 5. The signal table from your language

`ferro_signal_table(capacity)` returns a table whose arrays stay at their addresses until the
process ends (docs/c-abi.md, section 14.2). Map it once and read and write it directly:

| Language | View of the arrays |
| --- | --- |
| C, C++, Zig, Rust | the pointers of `FerroSignalTable`; C11 `<stdatomic.h>`, `std::atomic_ref`, Rust atomics |
| C# | `Span<long>` over the pointer, `Volatile.Read`/`Volatile.Write` and `Interlocked.Or` |
| Java, Kotlin | `MemorySegment.reinterpret(capacity * 8)` and a `VarHandle` with `getAcquire`/`setRelease`/`getAndBitwiseOrRelease` |
| Swift | `UnsafeMutablePointer<UInt64>` with `UnsafeAtomic` of the swift-atomics package |
| Dart | `Pointer<Uint64>.asTypedList(capacity)`; write from the UI isolate only |
| Go | `unsafe.Slice` and `sync/atomic` |
| Python | the `ferro_signal_set_*` and `ferro_signal_get_*` calls (no atomics on raw memory) |
| JavaScript | typed arrays over the module's memory and `Atomics` when the memory is shared |
| Osprey | the `signal*` helpers of the binding (calls; Osprey 0.29 has no memory access) |
| Lean 4, Blood | C11 `<stdatomic.h>` acquire/release loads, stores, and bitset ORs inside the mapped `FerroSignalTable` shim |

The protocol, from any language:

1. **Write a bound value:** store the value word (relaxed), then set bit `slot % 64` of
   `dirty[slot / 64]` with a release OR. A language without atomics writes only on the UI
   thread, with plain stores, or calls `ferro_signal_set_*`.
2. **Read a watched value:** read `versions[slot]` (acquire), then the value word; compare the
   version with the last one you read, or test and clear the `changed` bit
   (`ferro_signal_take_changed`).
3. **Text slots** keep the text in the library: the value word is its length, and
   `ferro_signal_get_cstr` reads it when the version moved.
4. Slots are allocated and freed with `ferro_signal_new` and `ferro_signal_free`, bound with
   `ferro_signal_bind` or the frame `bind` record, and watched with `ferro_signal_watch`; the
   kind of a slot is fixed when it is allocated.

## 6. Controls written in your language

A control is a class registered with the library (docs/c-abi.md, section 15) on one of four
bases: `FERRO_BASE_CONTROL` (draws and lays out itself), `FERRO_BASE_PANEL` (children),
`FERRO_BASE_DECORATOR` (one child) and `FERRO_BASE_CONTENT_CONTROL` (a content and a template).

1. **Register the class once**: `ferro_class_register("Gauge", -1, FERRO_BASE_CONTROL)` returns its
   type ID, which `ferro_create`, frames and styles use as any class.
2. **Set the callbacks of the members you override**, and only those: `ferro_class_on_create`,
   `_on_measure`, `_on_arrange`, `_on_render`, `_on_property_changed`, `_on_attached`,
   `_on_detached`, `_on_apply_template`, `_on_pointer`, `_on_key`. A member without a callback
   runs the base class with no call into your language. Each callback is one exported function of
   your binding (the mechanism of section 4) that receives the data pointer of the instance.
3. **Give each instance its data**: the create callback calls `ferro_object_set_data(object,
   data, release)`. In a garbage-collected runtime the data is a pinned handle to your object
   (`GCHandle`, a global reference, `Unmanaged`, `cgo.Handle`, a kept `ffi.new_handle`), freed in
   `release`, which the library calls when the instance goes away. A callback turns the pointer
   back into your object and calls its method.
4. **Register the properties of the class**: `ferro_property_register(class_id, "Level", -1,
   FERRO_SIGNAL_F64, 0.5, NULL, FERRO_PROPERTY_AFFECTS_RENDER)` returns a property ID that the
   setters and getters, frames, signals, styles, bindings and animations use. The flags make a
   change measure, arrange or render the instance again; `FERRO_PROPERTY_ATTACHED` makes an
   attached property (`Gauge.Level` on any control).
5. **Measure and arrange with scalars**: the callback gets the available (final) size and writes
   the desired (used) size through its two `double *` (or calls `ferro_layout_result` where your
   language cannot write memory). Lay out children with `ferro_layout_measure`,
   `ferro_layout_arrange` and `ferro_layout_desired_width`/`_height`; a panel's children are
   `ferro_panel_child_count` and `ferro_panel_child`.
6. **Draw in the render callback** with the context it receives: make brushes and pens once
   (`ferro_draw_brush(0xFF2E7D32)`, `ferro_draw_pen`), then `ferro_draw_rect`, `_ellipse`,
   `_line`, `_path` (path markup), `_text`, and `_push_clip`, `_push_transform`,
   `_push_opacity` with `ferro_draw_pop`. The drawing is recorded into the retained GPU scene and
   replayed until the instance is invalidated: render is not called every frame.
7. **Find template parts** of a content control from the apply-template callback on:
   `ferro_template_part(object, "PART_Track", -1)`.
8. **Return statuses, never throw**: `0` (or `1` for a handled pointer or key event), a negative
   status on a failure, which the library records and answers with the base behaviour.

`samples/CApi/gauge.h` is a complete control in C (registration, data, measure, arrange,
render, pointer) and `samples/CApi/osprey-bindings/gauge_control` the same control in Osprey,
which keeps its state in its registered property instead of instance data. The cost of the calls
against the same control in Rust is in docs/c-abi.md, section 15.4.

## 7. Linking statically

A program that links the static library (`libferroui_capi.a`, `ferroui_capi.lib`) keeps only what
it reaches, if the linker is told to drop the rest, and if the library leaves something to drop:
build it by use (`--no-default-features --features desktop`, docs/c-abi.md, section 16) and
register the classes the program uses with their entries. The C hello world is 36.97 MB linked
statically against the full library and 20.12 MB against the library built by use (macOS,
release, stripped; docs/binary-size.md, section 3.7). A dynamic library exports every entry and so
keeps every class: the per-application library with the exports of a selection is #977.

The native libraries the static library needs (Skia's C++ runtime, the frameworks or system
libraries of the platform) are the ones rustc prints for it:

```sh
cargo rustc -p ferroui-capi --release --lib --no-default-features --features desktop \
    -- --print native-static-libs
```

The flags that drop what a program does not reach, per toolchain:

| Toolchain | Dead code | Notes |
| --- | --- | --- |
| clang or GCC on macOS (ld64) | `-Wl,-dead_strip` | then `strip` the program; `-Wl,-map,<file>` writes the map that `scripts/capi/size_by_crate.py` sums by crate |
| GCC or clang on Linux (GNU ld, lld, gold) | `-Wl,--gc-sections` | Rust objects have a section per function, so the collection reaches into the library; `-s` or `strip` for the symbols |
| MSVC (`link.exe`) | `/OPT:REF /OPT:ICF` | the default of a release link without `/DEBUG`; with `/DEBUG` state them, since the symbols go to the PDB |
| MinGW | `-Wl,--gc-sections` | as on Linux |
| SwiftPM | on by default on Apple platforms (`swift build --disable-dead-strip` turns it off) | add the library with `linkerSettings: [.linkedLibrary("ferroui_capi"), .unsafeFlags(["-L<dir>"])]` and each framework of the native libraries with `.linkedFramework` |
| Go (cgo) | `go build -ldflags='-s -w -extldflags=-Wl,-dead_strip'` (macOS) or `-extldflags=-Wl,--gc-sections` (Linux) | `#cgo LDFLAGS: -L${SRCDIR}/lib -lferroui_capi` and the native libraries; cgo links with the external linker, which does the collection |
| Rust (a Rust launcher) | none: link the `rlib` and let cargo link | the application is then a Rust application (docs/binary-size.md) |

Link-time optimisation across the C program and the library (clang with `-flto=thin` and lld of
the LLVM version of rustc) is docs/c-abi.md, section 13.4: it inlines the small functions of the
ABI into the program; it is not needed for the size, which dead stripping gives.

## 8. Shipping a library for your application

A dynamic library of every class is 36.4 MB (macOS, release, stripped). Build one for your
application from the manifest of its bindings (docs/c-abi.md, section 17):

```sh
python3 scripts/capi/app_library.py app/ferroui.json --out app/ferroui-library --build
```

It exports the calls and the class entries of the manifest only (19.8 MB for a window with a
stack panel, a text block and a button), and `ferro_selection_fingerprint()` tells your bindings
which manifest it was built for. Per language:

| Language | Ship | Notes |
| --- | --- | --- |
| C, C++ | statically linked (section 7), or the library for the application beside the program | include `ferroui_app.h` of the generator: `ferro_app_check()` at start, `ferro_app_register_types()` before `ferro_app_run` |
| Swift | the static library in an XCFramework (`xcodebuild -create-xcframework -library libferroui_capi.a -headers include`), linked with dead stripping | or the library for the application as a dynamic framework; the module map exposes `ferroui.h` |
| Rust | the crates themselves | a Rust application links what it uses with no C ABI (docs/binary-size.md) |
| Go | the static library with cgo (section 7) | one executable; `-ldflags='-s -w'` |
| Zig | the static library (`exe.linkSystemLibrary`, or `addObjectFile` with the archive) | `-dead_strip` / `--gc-sections` as for C |
| Python (`ctypes`, `cffi`) | the library for the application inside the wheel, beside the module | load it by path; check the fingerprint at import |
| C# (P/Invoke, `LibraryImport`) | the library for the application in `runtimes/<rid>/native/` of the package | NativeAOT can link the static library instead (`<DirectPInvoke Include="ferroui_capi" />` and `<NativeLibrary Include="libferroui_capi.a" />`) |
| Java (FFM), Kotlin/JVM | the library for the application in the JAR, extracted and loaded at start, or beside the launcher | `SymbolLookup.libraryLookup` by path |
| Dart, Flutter (`dart:ffi`) | the library for the application in the native assets of the package (or the plugin) | one per platform and architecture |
| JavaScript (Node, Bun, Deno FFI) | the library for the application in the platform package (`optionalDependencies` per platform) | |
| Osprey | the library for the application beside the executable (`LIBRARY_PATH` when building) | the generated runtime checks the fingerprint in `checkApi()` |

A library for one application serves the bindings of its manifest and nothing else: a binding of
another manifest stops at start with both fingerprints. The full library (fingerprint `0`) serves
every binding, for development.

## 9. Images, event data and animations in the generated bindings

The generated bindings of C++, C#, Dart, Go, Python, Swift and Zig wrap three parts of the ABI the same
way in every language, so an application does not call them raw:

| Part | What the bindings have | Reference |
| --- | --- | --- |
| Bitmaps and the shared-buffer pattern (group `images`) | `Bitmap` (create, from pixels, decode, native format, pixel size, generation, write and read a rectangle) and `BufferLock`, whose memory is the bitmap's own (a `std::uint8_t*` row, a `Span<byte>`, a `[]byte`, a `Uint8List`, a ctypes array, an `UnsafeMutableBufferPointer`, a `[]u8`) and whose release is the end of a scope where the language has one (a destructor, `using`, `with`, `deinit`) | docs/c-abi.md, section 32 |
| The data of the event being handled (core) | `Event` (or `event::`, `Event*` functions, `event*` in Zig): `value(field)`, `text()`, `set_handled`, the original element, `capture`, with the fields as constants, and `focus_move` | docs/c-abi.md, section 34 |
| Animations (group `animations`) | `KeyFrameAnimation` (key frames, easing, timing, start), `AnimationRun` (pause, resume, seek, stop) and the manual clock | docs/c-abi.md, section 36 |

A selection that leaves a group out of its manifest (`abi`) gets none of its wrappers, since a library
built for it does not export the calls. The text, geometry and accessibility calls of sections 33 and 35
serve classes written in another language, which the generated bindings of these languages do not
make yet: Osprey declares them, and C calls them directly. Each binding test
(`samples/CApi/<language>/binding_test`) exercises the wrappers.

## 10. Checklist

- Generated binding, or constant IDs looked up once.
- Version and fingerprint checked at start.
- The entries of the classes you use called before `ferro_app_run`.
- A library built for your application from your manifest, or a static link with dead stripping.
- Views as frames, memo elements for subtrees that rarely change.
- Values that change bound to signal slots; values the user changes watched and read with
  loads.
- One dispatcher or one callback function with a table of handlers.
- UI calls on the UI thread only; other threads post work or store numeric slots.
- Handles released once the tree holds them; callbacks kept alive and pinned. With a garbage
  collector: finalizers call `ferro_release_any`, caches hold weak handles, the wrapper of an
  object is found with `ferro_wrapper_get`.
- Calls of optional groups (values, the table, lifetimes, assets, frames, compiled markup)
  resolved on first use, so the binding loads a library built for an application without them.
- Every negative status turned into your language's error; no exception crosses the boundary.
- The benchmark of your binding (`src/FerroUI.CApi/benches/call_overhead.rs` and
  `samples/CApi/call_overhead.c` are the reference) shows the same ordering of paths.

## 10. C# / .NET deployment modes, ReadyToRun, NativeAOT, and mobile CoreCLR hosting

C# applications calling FerroUI (`bindings/csharp/full/FerroUI.cs` or a per-app selection) run
over blittable `[LibraryImport]` signatures, non-boxing `readonly struct` wrappers with implicit
`FerroObject` conversion, `[AggressiveInlining]` fluent extension methods over thin non-generic
`Native` cores, direct shared-memory signals (`FerroSignalTable`), single-call byte-buffer frames
(`FerroFrameBuffer`), and a single `[UnmanagedCallersOnly]` dispatcher (`FerroDispatcher`).

### 10.1 Measured deployment matrix (.NET 10, macOS arm64, headless `ferroui_capi`)

| Deployment mode | Build time | Publish size (`.tar.gz`) | Startup p50 / p90 | Peak RSS | Binding JITs |
| --- | ---: | ---: | ---: | ---: | ---: |
| Self-contained JIT | 5.4 s | 83.2 MB (30.9 MB) | 127.2 / 345.6 ms | 43.0 MB | 107 |
| Per-assembly R2R (default) | 8.2 s | 83.4 MB (31.0 MB) | 58.0 / 72.6 ms | 44.6 MB | 48 (`98%` generic fallbacks) |
| **Untrimmed Composite R2R (avoid)** | 33.0 s | 96.1 MB (`App.r2r.dll` 58.3 MB) | 47.4 / 52.8 ms | 102.7 MB | 0 |
| **Trimmed Composite R2R** (`FerroDeployMode=CoreClrCompositeR2R`) | 12.7 s | 24.4 MB (9.4 MB) | 41.2 / 47.7 ms | 39.3 MB | 0 |
| **NativeAOT (dynamic)** (`FerroDeployMode=NativeAot`) | 10.6 s | 1.37 MB (0.64 MB) + native lib | 15.1 / 17.8 ms | 21.1 MB | 0 |
| **NativeAOT (static `DirectPInvoke`)** | 12.9 s | 23.7 MB (7.47 MB, single binary) | 17.2 / 19.6 ms | 24.1 MB | 0 |

Key takeaways from measurements:

- **Never enable `PublishReadyToRunComposite=true` without `PublishTrimmed=true`.** Untrimmed
  Composite R2R compiles the entire BCL into a 58 MB native blob (`33 s` build, `102.7 MB` RSS).
- **Trimmed Composite R2R eliminates cross-assembly generic R2R fallback.** Standard per-assembly R2R
  could not precompile `48/49` (`98%`) of FerroUI's `where T : struct, I...` binding extensions
  across assembly boundaries; Trimmed Composite R2R drops binding JIT compilations to **0** and cuts
  startup p90 by `7.2x` vs JIT (`345.6 -> 47.7 ms`) while preserving full reflection, dynamic
  loading, plugins, and `1.84x` faster publish times than NativeAOT on 150+ control apps (`9.44 s`
  vs `17.38 s`).
- **Avoid blanket Crossgen2 `--optimize-space`.** Applying `--optimize-space` across all methods
  regressed startup `2.2x` (`36.6 -> 79.1 ms`) while saving only `109 KB`. Prefer profile-guided
  optimization (`.mibc`) and `.NET 11+` Partial Composite R2R (`FerroPartialReadyToRun=true`),
  which precompiles only startup-hot methods and leaves cold methods as compact IL.
- **Keep `[SuppressGCTransition]` strictly callback-free.** Writes (`ferro_set_*`), `ferro_release`
  (which invokes `[UnmanagedCallersOnly] ReleaseHandler` when dropping the last handle of a
  subscribed control), `ferro_signals_apply`, and `ferro_frame_commit*` can re-enter managed code
  and must never carry `[SuppressGCTransition]`.

### 10.2 Opt-in MSBuild presets (`bindings/csharp/FerroUI.Bindings.targets`)

Import `bindings/csharp/FerroUI.Bindings.targets` in your `.csproj` and choose a mode at publish
time (importing it is a no-op during normal `dotnet build`/`dotnet run`):

```sh
# 1. Trimmed Composite ReadyToRun (full .NET/reflection compatibility + fast startup)
dotnet publish -c Release -r osx-arm64 -p:FerroDeployMode=CoreClrCompositeR2R

# 2. Profile-guided / Partial Composite ReadyToRun (.mibc captured via scripts/capi/csharp_startup_mibc.sh)
scripts/capi/csharp_startup_mibc.sh \
  --app ./publish-jit/MyApp --ref-dir ./publish-jit --out ./startup.mibc
dotnet publish -c Release -r osx-arm64 \
  -p:FerroDeployMode=CoreClrCompositeR2R \
  -p:FerroStartupMibc=./startup.mibc \
  -p:FerroPartialReadyToRun=true \   # .NET 11+
  -p:FerroStripIlBodies=true         # .NET 11+ (passes --strip-il-bodies to Crossgen2)

# 3. NativeAOT dynamic (smallest managed host; loads libferroui_capi.{dylib,so,dll})
dotnet publish -c Release -r osx-arm64 -p:FerroDeployMode=NativeAot

# 4. NativeAOT single static executable (DirectPInvoke against libferroui_capi.a)
dotnet publish -c Release -r osx-arm64 \
  -p:FerroDeployMode=NativeAot \
  -p:FerroStaticNativeLibrary=/path/to/libferroui_capi.a
```

On macOS, `FerroUI.Bindings.targets` automatically passes `-liconv` when `FerroStaticNativeLibrary`
is set (required by `libferroui_capi.a`); on Linux it adds `-ldl`, `-lpthread`, and `-lm`. Pass
any additional platform frameworks via `-p:FerroStaticLinkerArgs="..."` (see section 7 for
`cargo rustc ... -- --print native-static-libs`).

### 10.3 Host-driven loops and mobile CoreCLR hosting (`FerroHost` / `FerroView`)

When a desktop or mobile host owns the UI thread loop (for example `.NET` on Android running on
CoreCLR, or an embedded AppKit/Win32/X11/GTK host), initialize FerroUI in host-driven mode instead
of `Ferro.RunApp`:

```csharp
FerroHost.Init();
FerroHost.SetWake(() => PostToHostUiLoop(() => FerroHost.Pump(0)));

using var view = FerroHost.CreateView(nativeParentHandle, FerroViewKind.Android);
var root = TextBlock.Create().Text("Hosted in CoreCLR").FontSize(20);
view.As<ContentControl>().Content(root);
root.Release();
```

- On Android, `FerroApplication` loads `libferroui_capi.so` and sets up the Android platform; pass
  `FerroView.getNativeHandle()` as `parent` with `FerroViewKind.Android`.
- On macOS, Windows, and Linux, pass `NSView*` (`FerroViewKind.NSView`), `HWND`
  (`FerroViewKind.Hwnd`), an X11 `Window` (`FerroViewKind.X11`), or `IntPtr.Zero` with
  `FerroViewKind.Detached` and embed `view.NativeHandle` into the host window hierarchy.
- When `FerroHost.LoopKind()` returns `FerroLoopKind.Pumped`, schedule `FerroHost.Pump(timeoutMs)`
  whenever the wake callback fires or after `FerroHost.NextWake()` milliseconds.
- See `samples/CApi/csharp/hosted_sample/` (`make -C samples/CApi test-csharp-hosted`) for a
  runnable host-driven CoreCLR sample using a minimal core-only manifest (`"abi": []`).

## 11. Model format 2, zero-copy memory sharing, trimmed libraries, and benchmarks (#2105)

All ten full-surface language bindings (`Blood`, `C++`, `C#`, `Dart`, `Go`, `Lean 4`, `Osprey`, `Python`, `Swift`, and `Zig`)
consume API model format 2 (`bindings/model/ferroui-api.json` plus the generated area headers
under `src/FerroUI.CApi.*/include/`).

### 11.1 Zero-copy memory sharing and model-format-2 primitives per language

| Language | Asynchronous operation | Zero-copy slice / buffer view | Opaque handle | Lazy symbol probe & missing-symbol behavior |
| --- | --- | --- | --- | --- |
| C++ | `ferroui::Operation` | `ferroui::SliceView<T>`, `ferroui::MemorySpan<T>` (`std::span<T>` in C++20), `BufferLock::span()` | `ferroui::OpaqueHandle` | `ferroui::has_symbol(...)`; `detail::require_symbol` throws `ferroui::Error(FERRO_NOT_SUPPORTED, "... ferroui.json ...")` |
| C# | `FerroOperation` | `SliceView<T>.AsSpan()` (`ReadOnlySpan<T>`), `BufferLock` (`Span<byte>`) | `OpaqueHandle` | `FerroOperation.HasSymbol(...)`; `Native.RequireExport` throws `FerroException(-12, "... ferroui.json ...")` |
| Dart | `FerroOperation` | `SliceView` (`Uint8List`/`Float32List`/`Int64List`), `BufferLock` | `OpaqueHandle` | `hasSymbol(...)`; `_requireLib` throws `FerroError(ferroNotSupported, "... ferroui.json ...")` |
| Go | `ferroui.Operation` | `SliceView[T].Slice()` (`unsafe.Slice`), `BufferLock.Memory` | `ferroui.OpaqueHandle` | `ferroui.HasSymbol(...)`; `RequireGeneratedSymbol` / `NewOperation` return `*Error{Status: StatusNotSupported, ... ferroui.json ...}` |
| Osprey | `ferro_operation_*` externs | Manifest-selected `functions` / `generated_areas` externs | `ferro_opaque_*` externs | `hasSelectedSymbol(symbol)` + `requireAvailable(symbol, available)` returning `Error` naming `ferroui.json` |
| Python | `Operation` | `SliceView.view` (`memoryview`), `BufferLock.view` + `__buffer__` | `OpaqueHandle` | `has_symbol(...)`; `_LazyFn` raises `FerroError(FERRO_NOT_SUPPORTED, "... ferroui.json ...")` |
| Swift | `FerroOperation` | `SliceView<Element>.elements` (`UnsafeBufferPointer<Element>`) | `OpaqueHandle` | `hasSymbol(...)`; `Library.require` throws `FerroError(status: ferroNotSupported, ... ferroui.json ...)` |
| Zig | `ui.Operation` | `ui.SliceView(T).slice()` (`[]const T`) | `ui.OpaqueHandle` | `ui.hasSymbol(...)`; `ui.requireSymbol` returns `Error.NotSupported` with `lastNotSupportedMessage()` naming `ferroui.json` |
| Lean 4 | `Generated.Operation` | `Generated.SliceView` (`ByteArray` / `FloatArray`) | `Generated.OpaqueHandle` | `Abi.hasSymbol`; lazy C11 shims return `FERRO_NOT_SUPPORTED` naming `ferroui.json` |
| Blood | `ferroui.generated.Operation` | `ferroui.generated.SliceView`, `MemorySpan` | `ferroui.generated.OpaqueHandle` | `ferroui.abi.has_symbol(...)`; lazy C11 shims return `FERRO_NOT_SUPPORTED` naming `ferroui.json` |

### 11.2 Trimmed-library loading (`#2118`)

Every language binding resolves optional and generated area symbols lazily on first call instead of
at library load time. A binary linked or opened against a per-application library built with a
minimal manifest (or `--no-default-features --features type-tables`) loads cleanly, executes core
object/property/event calls normally, and reports `FERRO_NOT_SUPPORTED` (`-12`) with a message
instructing the caller to add the missing area or function to `ferroui.json` and rebuild the
library.

Run the trimmed-library test suite per language with `samples/CApi/Makefile`:

```sh
make -C samples/CApi test-trimmed-cpp    CARGO_FLAGS="--no-default-features --features type-tables"
make -C samples/CApi test-trimmed-python CARGO_FLAGS="--no-default-features --features type-tables"
make -C samples/CApi test-trimmed-swift  CARGO_FLAGS="--no-default-features --features type-tables"
make -C samples/CApi test-trimmed-dart   CARGO_FLAGS="--no-default-features --features type-tables"
make -C samples/CApi test-trimmed-csharp CARGO_FLAGS="--no-default-features --features type-tables"
make -C samples/CApi test-trimmed-zig    CARGO_FLAGS="--no-default-features --features type-tables"
make -C samples/CApi test-trimmed-go     CARGO_FLAGS="--no-default-features --features type-tables,images,animations,input"
make -C samples/CApi test-trimmed-lean4  CARGO_FLAGS="--no-default-features --features type-tables"
make -C samples/CApi test-trimmed-blood  CARGO_FLAGS="--no-default-features --features type-tables"
```

### 11.3 Measured call overhead, memory-sharing, and bulk paths (Apple M3 Pro, release)

Generated functions vs hand-written calls (`cargo bench --locked -p ferroui-capi-controls --bench generated_pairs`):

| Operation | Generated (ns/op) | Hand-written / alt (ns/op) | Rust (ns/op) | Delta |
| --- | ---: | ---: | ---: | ---: |
| Enumeration write (`ClickMode`) | 32.2 | 75.5 | 27.1 | -43.3 ns |
| Enumeration read (`ClickMode`) | 5.6 | 57.6 | 2.4 | -52.1 ns |
| C struct write (`BorderThickness`) | 35.5 | 288.6 | 30.4 | -253.1 ns |
| C struct write vs scalar (`MinWidth`) | 34.6 | 36.7 | 30.3 | -2.1 ns |
| C struct read (`BorderThickness`) | 5.1 | 7.6 | 1.8 | -2.5 ns |
| Text read (`TextBlock.Text`) | 32.0 | 32.8 | 22.4 | -0.7 ns |
| Event subscribe + raise + unsubscribe (`Click`) | 139.0 | 137.0 | 28.9 | +2.0 ns |
| Borrowed slice in (`128 KiB` UTF-16) | 1,650.8 | 1,612.9 | 1,612.9 | +37.9 ns |
| In-place mutable buffer (`1 MiB` RGBA8) | 568,031.2 | 1,603,012.5 | 1,603,012.5 | zero-copy |
| Sequence out (`SharpenEffect::kernel`: caller buf vs `FerroSlice` `_view`) | 2.8 | 21.9 | 1.6 | -19.1 ns |

Bulk data paths (`cargo bench --locked -p ferroui-capi --no-default-features --features areas --bench call_overhead`):

| Operation | Rust (ns/op) | C ABI (ns/op) | Notes |
| --- | ---: | ---: | --- |
| `list: insert and remove 1,000,000 keys` | 2,151,458 | 2,234,313 | 2.23 ms for 1M keys (+3.8% over Rust) |
| `list: read across 1,000,000 keys` | 1.4 | 48.7 | Indexed lookup over 1M-row list |
| `4K frame 3840x2160 zero-copy lock+write` (`33.2 MB`) | 418,500 | 363,583 | 0.36 ms/frame (~91 GB/s, 4.6x faster than copying) |
| `4K frame 3840x2160 copy via ferro_buffer_write` (`33.2 MB`) | 1,036,083 | 1,666,694 | Copying full-frame baseline |

### 11.4 End-to-end Cranpose benchmarks across all 12 languages (#2549)

For full end-to-end Cranpose benchmark results (Still Wall, Gauntlet, and Patchwork + Chat on Quartz CPU, Quartz-Metal GPU, and Shared-Memory Signals), binary/RSS footprints, and per-language binding optimizations across **C11, C++17, Zig, Swift, C#, Go, Dart, Python, LuaJIT, Lean 4, Osprey, and Blood**, see [docs/c-abi-all-languages-cranpose-benchmarks.md](c-abi-all-languages-cranpose-benchmarks.md).
