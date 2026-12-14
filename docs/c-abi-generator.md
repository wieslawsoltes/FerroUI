# The generator of the C ABI

The C ABI of FerroUI (docs/c-abi.md) has a hand-written core (handles, IDs, values, events,
frames, signals, the application loop) and generic calls that reach every class, property and
event of the object model by ID. The generator makes the rest of the public API of every crate
reachable from C with typed functions, at the quality of the hand-written ABI (epic #2107). This
document describes it as it is built: the extractor and model format 2 (#2095); the generated
functions (#2096), the memory shapes (#2097) and the dynamic parts (#2098) are added to it by the
parts that build them.

## 1. Two stages

1. **The extractor** (`ferroui-capi-gen extract`, `src/tools/FerroUI.CApi.Generator`) reads the
   Rust code of every public crate of the workspace (published, with a library) into API model
   format 2: every item of the public API, with its signature, documentation and file. It builds
   nothing.
2. **The generators** read the model: the typed functions of the C ABI, the bindings of every
   language (bindings/README.md) and the reference documentation.

`scripts/generate_api_model.py` runs the extractor and composes the main file of the model
(`bindings/model/ferroui-api.json`) from what it hands over and from the C header, as before.

```sh
python3 scripts/generate_api_model.py           # runs the extractor, writes the generated ABI and the model
python3 scripts/generate_api_model.py --check   # fails when the generated ABI changes (CI runs it)
cargo run --profile fast-release -p ferroui-capi-gen -- extract --full-model target/capi-model  # every item
cargo run --profile fast-release -p ferroui-capi-gen -- coverage                   # the coverage by crate
cargo run --profile fast-release -p ferroui-capi-gen -- coverage --crate ferroui_controls --list pending,exportable
```

**Only the generated ABI is committed.** The repository holds what the C ABI depends on: the area
crates with their generated functions and headers (section 7), the append-only ID tables of the
generated items, and the main file of the model. A pull request trips the check only when the
generated ABI changes: a generated function, C struct, constant or ID is added, removed or
changed. A doc comment, the place of an item, or a public item the ABI does not export (yet)
changes nothing that is committed. The model of every item, with its documentation and file, is
written on request (`--full-model <dir>`): for the reference documentation (#2106), the bindings
and the coverage waves. The extractor reads the 69,000 items of the workspace in about 12
seconds. When the check fails, `python3 scripts/generate_api_model.py` writes what changed (it
runs the tool with cargo; nothing of the workspace is built), and CI uploads the same files as the
artifact `generated-c-abi`.

### 1.1 Why `syn`, and not rustdoc JSON

rustdoc writes JSON only with `-Z unstable-options`, which needs a nightly compiler (or the
bootstrap escape hatch on the pinned stable one); its format changes with the compiler; and it
describes one target and one set of features per run, after building every crate (Skia, the
platform crates). The extractor reads the code as text with `syn`: every `cfg` branch of every
platform at once, recorded with what it guards and never evaluated, in seconds, with no build.
What `syn` cannot see is what macros make. The extractor reads the declaration macros of the
object model itself (`ferro_class!`, `ferro_properties!`, `ferro_property!`); items that other
macros make are not in the model (section 5).

## 2. Model format 2

### 2.1 The main file

`bindings/model/ferroui-api.json` keeps every key of format 1 (bindings/README.md, "The model")
and adds:

- `generated_areas`: the generated areas (section 7.1), each with its crate, feature, header, C
  structs, functions and the areas it uses (the `areas` of format 1 are the groups of calls of
  the core, docs/c-abi.md, section 17.1);
- `model_fingerprint`: a hash of the ID tables of the generated items.

The format-1 sections keep their documentation, as they did before format 2: the bindings show
it.

The classes, properties, events and enumerations of format 1 come from the extractor's facts of
the object model of `ferroui-base` and `ferroui-controls` (the classes the generic calls reach),
with the same IDs. The facts are read from tokens, so they have one declaration the old walk of
the text missed: the routed event `TextInputMethodClientRequeryRequested`, whose accessor has its
parentheses on two lines. It is held out of the model and the event table for now
(`HELD_EVENTS` of `scripts/generate_api_model.py`), so the table of event names stays the one of
main and no C library grows: #2242 adds it together with a pay-for-use table of event names.
Every run prints the held event, and a held event the facts no longer have fails the run.

### 2.2 The file of a crate (the full model, on request)

`ferroui-capi-gen extract --full-model <dir>` writes `<dir>/<crate>.json` (not committed): the crate (`crate`, `package`, `id`, `dir`, `features`),
the `counts` of its items, its `reexports` of items of other crates, and its `items`, one per
line:

| Key | What it holds |
| --- | --- |
| `id` | For a generated item, its stable ID: the crate ID times 2^20 plus the item ID (section 2.3). |
| `kind` | `function`, `method`, `constructor`, `static_method`, `assoc_const`, `struct`, `enum`, `union`, `trait`, `trait_method`, `const`, `static`, `type_alias`, `class`, `macro`. |
| `name`, `path` | The name, and the shortest public path (`ferroui_controls::Button::click`); `paths` holds the other public paths. |
| `module` | The module the item is written in, when it is not the one of its path (a re-export). |
| `thread` | `ui` for what belongs to the UI thread (classes, their members, free functions), `any` for values (structs, enumerations and their members). |
| `abi`, `reason` | What the ABI does with the item (section 2.4), and why when it is not generated. |
| `cfg`, `features` | The `cfg` conditions of the item and of its modules as written, and the features they name. |
| `deprecated` | Set for a deprecated item. |
| `signature` | Of a function: `receiver` (`&self`, `&mut self`, `self`, `self: <type>`), `params` and `output` (each with its `name`, its `type` as written and its `shape` when the shape reads otherwise, section 3), `async`, `const`, `unsafe`, `generics`, `abi`. |
| `fields`, `variants`, `generics`, `repr`, `derives`, `implements`, `supertraits`, `base`, `target`, `type`, `value` | What the kind has: the fields of a struct, the members of an enumeration with their values, the traits a type implements, the base of a class, the target of an alias, the type and value of a constant. |
| `location` | The file, relative to the crate (no line: a line number would change with every edit above the item). |
| `doc` | The documentation, as Markdown. |

### 2.3 Stable IDs

`bindings/model/ids/crates.txt` numbers the crates that have generated items and
`bindings/model/ids/<crate>.txt` the generated items of each by their key (`<kind> <path>`): an
item gets its ID when it is first generated. `types.txt`, `properties.txt` and
`events.txt` number the names the generic calls intern. Every table is append-only: an ID is
never given to another key, a key that goes away keeps its line, and a new key gets the next ID.
The tables started from the IDs of format 1 (the order of the sorted names), so no ID of format
1 changed.

When two branches add lines to one table, the merge keeps both blocks; the extractor gives the
second key of a repeated ID the next free ID and says so. The tables of the generic calls are
checked as tables of the IDs 1 to n: keep the lines of `main` and append the names of the branch.

### 2.4 What the ABI does with an item

| `abi` | Meaning |
| --- | --- |
| `generated` | A typed function of the generated ABI exists for it. |
| `covered` | The generic calls reach it: a class (its type ID), a property or event accessor (its ID), a function of the hand-written ABI, an alias. |
| `exportable` | The generator has a form for every part of it; a coverage wave generates it. |
| `pending` | A form for a part of it is planned (`reason` says which part): an opaque struct (a handle of its own), an enumeration with data, a tuple, a map, a typed receiver. |
| `excluded` | It cannot cross a C boundary (`reason`): generic with no listed instantiation, `unsafe`, a raw pointer, a borrowed iterator without an owned form, `Any` and `TypeId`, a macro, a union. |

The reached share is `(generated + covered) / (items - excluded)`; the coverage gate of #2103
keeps it at 100 %, with an exclusions file that gives each excluded item its reason.

## 3. Shapes

The shape of a type is what it is at the C boundary, with the paths of the definitions it names
resolved through the `use` declarations, glob imports, re-exports and aliases of the crate. The
generator picks the C form of a parameter or a result from it.

| Shape | Rust types |
| --- | --- |
| `bool`, `char`, `i8`..`u64`, `isize`, `usize`, `f32`, `f64` | The primitives. |
| `str`, `&str` | Borrowed text. |
| `string` | `String`, `Box<str>`, `Rc<str>`, `Arc<str>`, `Cow<str>`, `SharedString`, paths. |
| `[T]`, `&[T]`, `vec<T>`, `[T; N]` | Slices, vectors, `Box<[T]>`, arrays. |
| `option<T>`, `result<T, E>` | `Option`, `Result` (and the result aliases of the crates). |
| `ref:<class>`, `weak:<class>`, `class:<class>` | `Ref<Class>`, `WeakRef<Class>`, a class behind a reference: a handle. |
| `enum:<path>` | An enumeration whose members are all units: an integer. |
| `data_enum:<path>` | An enumeration with data. |
| `struct:<path>` | A struct: a C struct when every field is public and plain, else an opaque object. |
| `interface:<path>` | A trait of the workspace (`dyn`, `impl`, `Rc<dyn>`): a callback table. |
| `Fn(A) -> R`, `FnMut`, `FnOnce`, `fn` | Closures and function pointers: a function pointer and user data. |
| `future<T>` | `impl Future`, `async fn`, boxed futures: an operation handle. |
| `iter<T>` | `impl Iterator`: collected when its items are owned. |
| `property_key:<kind>`, `event_key` | The keys of the object model: their IDs. |
| `shared<T>`, `(A, B)`, `map<K, V>`, `duration`, `generic:<T>`, `raw_pointer`, `opaque:<path>` | The rest. |

`impl Into<T>` reads as `T`, `impl AsRef<str>` as `&str`, and a type parameter bound by one of
the two (or by a closure) reads as what the bound says, so a generic signature whose generics
are conversions is not generic at the boundary.

## 4. CI

The conventions job builds the extractor alone (`cargo run -p ferroui-capi-gen`: `syn` and `toml`,
no crate of the workspace) and runs it with `--check` (the area crates, their headers and the ID
tables) and the script with `--check` (the main file, `api_ids.rs`, the tables of the generic
calls), then the generators of the bindings and their tests. On a failure it says which command
writes the files again and uploads them as the artifact `generated-c-abi`. The extractor is in no
default build: nothing depends on it.

## 5. Limits

- **Items made by macros** other than the declaration macros of the object model are not in the
  model: their crate states them in a later coverage wave (a hint file), or the macro is read
  like `ferro_class!`.
- **Generic aliases** (`type LocalBoxFuture<'a, T> = ...`) are opaque where they are used.
- **`include!`** of generated code is not followed.
- **A trait method's `Self`** reads as the interface itself.

## 6. Coverage

When the extractor landed (#2095), before any generated function, and after Waves 1 to 4 (#2099 to #2102):

| | Items | Generated | Covered | Exportable | Pending | Excluded | Reached |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `ferroui_base` (before Wave 1) | 15,587 | 0 | 385 | 8,115 | 6,174 | 913 | 2.6 % |
| `ferroui_controls` (before Wave 1) | 10,313 | 0 | 1,962 | 6,056 | 2,168 | 127 | 19.3 % |
| All 151 public crates (before Wave 1) | 69,367 | 0 | 5,472 | 37,179 | 23,286 | 3,430 | 8.3 % |
| All 159 public crates (after Wave 4, #2102) | 72,628 | 42,434 | 5,769 | 11,151 | 7,913 | 5,361 | 71.7 % |

The coverage gate (#2103, `scripts/capi/coverage_gate.py`, docs/c-abi.md, section 20.4) enforces
100.0 % coverage of the unexcluded exportable surface against `bindings/model/exclusions.json`,
verifies that generated headers, model and bindings are up to date, and publishes the per-crate
report as the CI artifact `capi-coverage-report`.

## 7. The generated functions

`ferroui-capi-gen extract` also writes the typed functions of the C ABI (#2096). They sit beside
the generic calls (`ferro_create`, `ferro_set_*` by ID, frames, signals), which stay.

### 7.1 Areas: pay only for what you use

The generated functions of each area of the API live in a crate of their own, so the core of the
ABI keeps its dependencies and an application compiles and links only the areas it uses (#2118):

| Area | Crate | Covers | Header |
| --- | --- | --- | --- |
| `base` | `ferroui-capi-base` (`src/FerroUI.CApi.Base`) | `ferroui-base` | `include/ferroui_base.h` |
| `controls` | `ferroui-capi-controls` (`src/FerroUI.CApi.Controls`) | `ferroui-controls` (uses `base`) | `include/ferroui_controls.h` |

The coverage waves (#2099 to #2102) add areas. An area crate depends on `ferroui-capi` without
its default features, with the feature `shim` (the helpers of the generated functions, which a
library without an area does not compile, so its core is the same code as without the generated
ABI), and on the crates it covers; nothing depends on an area crate but
`ferroui-capi-app`, the library of an application, which links each area behind its feature
(`area-base`, `area-controls`).

The API model lists them under `generated_areas`: each one's name, crate, feature of
`ferroui-capi-app`, header, C structs, functions and the areas it uses. They are not the `areas`
of the model, the groups of calls of the core an application selects (docs/c-abi.md, section
17.1), whose features are features of `ferroui-capi` and which carry the pay-for-use budgets.

**Selection per function.** A manifest (`ferroui.json`, docs/c-abi.md, section 17) lists the
generated functions an application calls under `functions`, and
`scripts/capi/collect_manifest.py` finds them in C and C++ code. `scripts/capi/app_library.py`
then builds `ferroui-capi-app` with the features of the areas of those functions (and the areas
they use), exports exactly the core of the selection plus those functions, and the selection
fingerprint covers them. A manifest without `functions` builds `ferroui-capi` as before: the
libraries of the samples are the same bytes.

**No roots.** Nothing names every generated function: no table, no `#[used]`, no link section, no
registration. A static program links the functions it calls; a library exports the functions of
its selection.

### 7.2 The shape of a generated function

Every function returns `FerroStatus` and writes its results to out-parameters after its inputs:

```c
// Calls `ferroui_controls::Border::set_border_thickness`. Returns FERRO_OK, or a negative status
// with the message in ferro_last_error(). UI thread only.
FerroStatus ferro_border_set_border_thickness(FerroHandle object, FerroBaseThickness value);
FerroStatus ferro_border_border_thickness(FerroHandle object, FerroBaseThickness* out);
FerroStatus ferro_content_control_set_horizontal_content_alignment(FerroHandle object, int32_t value);
FerroStatus ferro_border_new(FerroHandle* out);
```

| Rust | C |
| --- | --- |
| `&self` of a class | `FerroHandle object` first; the handle is checked (`FERRO_BAD_HANDLE`), its class (`FERRO_TYPE_MISMATCH`) and the thread (`FERRO_WRONG_THREAD`). |
| `&self`, `self`, `&mut self` of a C struct | `const FerroBaseX* this` (`FerroBaseX* this`, written back, for `&mut self`). |
| `&self` of an enumeration | `int32_t this`. |
| numbers, `bool` | the same C type; `usize` and `isize` as `int64_t` (checked); `char` as `uint32_t` (checked). |
| `&str`, `String`, `impl Into<String>`, `Rc<str>`, `Cow<str>` | `const char* name, int64_t name_length` (UTF-8, a negative length up to the NUL); one copy at most, where the framework keeps the text. |
| a unit enumeration | `int32_t` with the constants `FERRO_<AREA>_<ENUM>_<MEMBER>`; an unknown value is `FERRO_INVALID_ARGUMENT`. |
| a value struct | the C struct `Ferro<Area><Name>` by value (`const Ferro<Area><Name>*` behind a reference): a `#[repr(C)]` mirror with conversions both ways. |
| `Ref<Class>`, `&Class` | `FerroHandle`; out: a new handle with one reference counted. |
| `Option<T>` in | `bool has_name` before the parameter (a handle of `0` for a class). |
| `Option<T>` out | `bool* present` after the out-parameter (a handle of `0` for a class). |
| text out | `char* buffer, int64_t capacity, int64_t* length`: the two-call form of `ferro_get_str` (`FERRO_BUFFER_TOO_SMALL` with the length written). |
| `Duration` | microseconds, `int64_t`. |
| `Result<T, E>` | the status: `FERRO_ERROR` with the text of the error in `ferro_last_error()`. |

**Comments.** The header says of each function what it calls, its status and its thread. The
documentation of the framework item is in the reference documentation (#2106), not in the
committed header, so an edit of a doc comment does not change the generated ABI.

**Names.** `ferro_<type>_<member>` for a member, `ferro_<area>_<function>` for a free function;
a name another generated function took gets the area in front. The generator never emits a name
of the hand-written core: the functions, types and constants of `ferroui-capi` and those
`bindings/model/hand-written.json` lists (#2109). An item whose name the core has is not
generated, with that reason in the model: when a hand-written function takes the name of a
generated one, the generated one is dropped, not renamed, and `extract --check` fails until the
model is written again. The C structs are
named `Ferro<Area><Name>` and the constants `FERRO_<AREA>_...`, so they never meet a
hand-written name.

**Thin shims.** A generated function is a small non-generic function over the helpers of
`ferroui_capi::shim`: the panic boundary, the check of the UI thread, handles, text in and out and
out-parameters are compiled once, and error messages are fixed text (no formatting per function).
The UI thread is checked per function from the model: members of classes and free functions
belong to the UI thread; value structs and enumerations work on any thread.

**What is left for later waves**, with its reason in the model: closures, futures, traits,
slices, vectors and maps, tuples, items behind `cfg` conditions (their features are forwarded by a
coverage wave), deprecated items, and types of crates without an area.

### 7.3 Tests

Each area crate has a generated test for every function (`generated_tests.rs`): called with
zeros, `NULL` and the handle `0`, it returns a status and never unwinds, and a function that
needs a handle, the UI thread or an out-parameter fails. `ferroui-capi-controls` has hand-written
tests of each mapping (handles, C structs both ways, enumerations, text in and out, the thread
and type checks) on a UI thread with real objects.

## 8. Memory shared with the language

The generator picks the fastest form of every sequence from its Rust type (#2097). Each form is
measured against the copying form in `src/FerroUI.CApi.Base/benches/memory_shapes.rs`
(section 8.3).

### 8.1 What the generator emits

| Rust | C | Copies |
| --- | --- | --- |
| `&[T]` (numbers, `bool`) | `const T* name, int64_t name_count`: a borrowed view for the call | none |
| `&mut [T]` | `T* name, int64_t name_count`: changed in place, after the other inputs (an in-out parameter) | none |
| `Vec<T>` in | `const T* name, int64_t name_count` | one, into the framework's storage |
| `&[S]`, `Vec<S>` of value structs | `const Ferro<Area><S>* name, int64_t name_count` | one conversion |
| `[T; N]` in | `const T* name` (N items) | the N items |
| a sequence out (`Vec<T>`, `&[T]`, `[T; N]`, `Box<[T]>`) | the caller's buffer, `T* buffer, int64_t capacity, int64_t* count`: the two-call form (`NULL` and `0` ask for the count; `FERRO_BUFFER_TOO_SMALL` writes the count and nothing else) | one, into the caller's memory |
| the same, `_view` form | `FerroSlice* out`: a view the result is moved into, valid until `ferro_slice_release(token)` | none for an owned result (`Vec<T>`), one for a borrowed one |
| value structs with arrays (`[[f32; 4]; 5]`) | C arrays in the C struct (`float rows[5][4]`) | the struct |

`FerroSlice` (`data`, `count`, `item_size`, `token`) and `ferro_slice_release` are part of the
`base` area, which every area uses (`src/FerroUI.CApi.Base/memory.rs`). A view belongs to the
thread that made it. Its token has the generation of its slot in its high 32 bits, as a handle
has: a released token is a checked error (`FERRO_NOT_FOUND`), never a dangling view.

### 8.2 The shapes built on the hand-written primitives

These shapes are built on primitives of the hand-written core. The generator emits them once those
primitives are on `main`, and it recognizes them by name in the model of `ferroui-capi`. It never
duplicates them.

| Shape | Primitive | Status |
| --- | --- | --- |
| **Shared buffer objects:** pixels, audio, vertex and geometry data, large numeric arrays, with lock, write, unlock with dirty ranges and a generation. | `FerroBuffer`, `ferro_buffer_lock`, `ferro_buffer_release` (#2069). The generator maps a class that provides a buffer to these calls instead of a getter of its bytes. | Waits for #2069. |
| **Columnar bulk data:** items sources from struct-of-arrays or array-of-records buffers, change notifications as ranges. | The collections of #2071. The columns are the sequence-in forms of section 8.1, one call per column. | Waits for #2071. |
| **Batched property writes and reads:** many properties of many objects in one call. | `FerroValue` and `ferro_set_values` (#2110). The model gives every property its ID and value kind for the records; `ferro_frame_commit_bytes` already batches the writes of a frame. | Waits for #2110. |
| **GPU shared textures:** import and export of IOSurface/Metal, DXGI, dmabuf/Vulkan and AHardwareBuffer textures, with no CPU readback where the GPU is used. | The media frame path of the framework (#1750) and its hand-written calls. | Planned with #1750. |
| **Cross-process shared memory** (optional): a named region for a host in another process. | The headless frame buffers of #2042. | Optional; with #2042. |
| **The shared signal table:** more value kinds. | `FERRO_SIGNAL_*` (docs/c-abi.md, section 14). | Not needed yet. |

### 8.3 What the forms cost

`cargo bench -p ferroui-capi-base --bench memory_shapes` measures each form against the copying
form of the same data (M1, nanoseconds per call). The numbers are in the pull request of #2097
and in docs/c-abi.md, section 13.6.

## 9. Callbacks, events, asynchronous calls and interfaces

The dynamic parts of the API (#2098).

### 9.1 Closures

A closure parameter (`impl Fn(A) -> R`, `Box<dyn Fn>`, `Rc<dyn Fn>`, `&dyn Fn`, a type parameter
bound by `Fn`) becomes a C function pointer, its user data and a release function, the shape of
`ferro_subscribe_data`:

```c
FerroStatus ferro_base_register_resting_buffers(bool (*release)(void*), void* release_data,
                                                FerroReleaseFn release_release);
```

The function is called with the user data first, then the arguments (numbers, `bool`,
enumerations as `int32_t`, text as a pointer and a length). The framework owns the closure: when
it drops it, the release function is called with the user data, once. The user data is released
at once when the call fails, whatever the failure (the callback is taken before every check), so
a language never leaks what it passed. A closure that must be `Send` or `Sync`, or that takes or
returns other shapes, is left with its reason in the model.

### 9.2 Routed events

Every routed event of a class of an area has a typed subscription that calls the hand-written
`ferro_subscribe_data` with the ID of the event as a constant (no name is looked up):

```c
FerroStatus ferro_button_subscribe_click(FerroHandle object, FerroEventDataFn function, void* user_data,
                                         FerroReleaseFn release, int64_t* subscription);
```

`ferro_unsubscribe(subscription)` ends it and releases the user data.

The members of the argument types of the events become accessors of the event being handled,
called from inside a handler. They have no handle: the arguments are those of the event the
handler runs for. The handled flag is one of them:

```c
FerroStatus ferro_event_routed_event_args_handled(bool* out);
FerroStatus ferro_event_routed_event_args_set_handled(bool value);
FerroStatus ferro_event_pointer_event_args_get_position(FerroHandle relative_to, FerroBasePoint* out);
```

Outside a handler they return `FERRO_INVALID_STATE`, and they return `FERRO_TYPE_MISMATCH` for an
event whose arguments are of another kind.

### 9.3 Asynchronous calls

An `async fn`, or a function that returns a future, becomes an operation of the completion
pattern of #2073 (`ferro_operation_*`). The call returns an operation ID; its result, its
cancellation and its progress are read through that pattern. The generator emits them once the
pattern is on `main`. Until then the model gives these items that reason.

### 9.4 Interfaces and observables

A trait a foreign language implements becomes a callback table, a `#[repr(C)]` struct of function
pointers with user data and a release function (the shape of `ferro_class_register`), and an
adapter that implements the trait over it. The first traits in line are those the coverage report
lists most often, such as `AnyValue`, `IBrush` and `IDataTemplate`. They are generated with the
coverage waves (#2099 to #2102); their reasons are in the model. Observables (`IObservable`) get
a subscribe and dispose pair in the same way.

### 9.5 Errors of a foreign function

A callback reports a failure through its return value. Nothing unwinds across the boundary in
either direction: a panic of the framework inside a callback's caller is the status of the
generated function.
