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
   Rust code of every public crate of the workspace (published, with a library) and writes API
   model format 2: one file per crate with every item of its public API, and the append-only ID
   tables. It builds nothing.
2. **The generators** read the model: the typed functions of the C ABI, the bindings of every
   language (bindings/README.md) and the reference documentation.

`scripts/generate_api_model.py` runs the extractor and composes the main file of the model
(`bindings/model/ferroui-api.json`) from what it hands over and from the C header, as before.

```sh
python3 scripts/generate_api_model.py           # runs the extractor, writes every file of the model
python3 scripts/generate_api_model.py --check   # fails when a file is stale (CI runs it)
cargo run --profile fast-release -p ferroui-capi-gen -- coverage                   # the coverage by crate
cargo run --profile fast-release -p ferroui-capi-gen -- coverage --crate ferroui_controls --list pending,exportable
```

A change of the public API of any crate (a function, a type, its documentation) changes the
model: run the first command and commit what it writes. The extractor reads the 69,000 items of
the workspace in about 12 seconds.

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

- `crates`: each member of the workspace, with the file of its items and their counts, or why
  it has none (not published, a program, a procedural macro crate);
- `coverage`: the items of every public crate by what the ABI does with them (section 2.4);
- `model_fingerprint`: a hash of the ID tables of the items.

The classes, properties, events and enumerations of format 1 come from the extractor's facts of
the object model of `ferroui-base` and `ferroui-controls` (the classes the generic calls reach),
with the same IDs. The facts are read from tokens, so they have one declaration the old walk of
the text missed: the routed event `TextInputMethodClientRequeryRequested`, whose accessor has its
parentheses on two lines. It is held out of the model and the event table for now
(`HELD_EVENTS` of `scripts/generate_api_model.py`), so the table of event names stays the one of
main and no C library grows: #2242 adds it together with a pay-for-use table of event names.
Every run prints the held event, and a held event the facts no longer have fails the run.

### 2.2 The file of a crate

`bindings/model/crates/<crate>.json`: the crate (`crate`, `package`, `id`, `dir`, `features`),
the `counts` of its items, its `reexports` of items of other crates, and its `items`, one per
line:

| Key | What it holds |
| --- | --- |
| `id` | The stable ID: the crate ID times 2^20 plus the item ID (section 2.3). |
| `kind` | `function`, `method`, `constructor`, `static_method`, `assoc_const`, `struct`, `enum`, `union`, `trait`, `trait_method`, `const`, `static`, `type_alias`, `class`, `macro`. |
| `name`, `path` | The name, and the shortest public path (`ferroui_controls::Button::click`); `paths` holds the other public paths. |
| `module` | The module the item is written in, when it is not the one of its path (a re-export). |
| `thread` | `ui` for what belongs to the UI thread (classes, their members, free functions), `any` for values (structs, enumerations and their members). |
| `abi`, `reason` | What the ABI does with the item (section 2.4), and why when it is not generated. |
| `cfg`, `features` | The `cfg` conditions of the item and of its modules as written, and the features they name. |
| `deprecated` | Set for a deprecated item. |
| `signature` | Of a function: `receiver` (`&self`, `&mut self`, `self`, `self: <type>`), `params` and `output` (each with its `name`, its `type` as written and its `shape` when the shape reads otherwise, section 3), `async`, `const`, `unsafe`, `generics`, `abi`. |
| `fields`, `variants`, `generics`, `repr`, `derives`, `implements`, `supertraits`, `base`, `target`, `type`, `value` | What the kind has: the fields of a struct, the members of an enumeration with their values, the traits a type implements, the base of a class, the target of an alias, the type and value of a constant. |
| `location` | The file (relative to the crate) and the line. |
| `doc` | The documentation, as Markdown. |

### 2.3 Stable IDs

`bindings/model/ids/crates.txt` numbers the crates and `bindings/model/ids/<crate>.txt` the
items of each crate by their key (`<kind> <path>`); `types.txt`, `properties.txt` and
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

The conventions job runs the extractor with `--check` (the crate files and ID tables) and the
script with `--check` (the main file, `api_ids.rs`, the tables of the generic calls), then the
generators of the bindings and their tests.

## 5. Limits

- **Items made by macros** other than the declaration macros of the object model are not in the
  model: their crate states them in a later coverage wave (a hint file), or the macro is read
  like `ferro_class!`.
- **Generic aliases** (`type LocalBoxFuture<'a, T> = ...`) are opaque where they are used.
- **`include!`** of generated code is not followed.
- **A trait method's `Self`** reads as the interface itself.

## 6. Coverage

When the extractor landed (#2095), before any generated function:

| | Items | Generated | Covered | Exportable | Pending | Excluded | Reached |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `ferroui_base` | 15,587 | 0 | 385 | 8,115 | 6,174 | 913 | 2.6 % |
| `ferroui_controls` | 10,313 | 0 | 1,962 | 6,056 | 2,168 | 127 | 19.3 % |
| All 151 public crates | 69,367 | 0 | 5,472 | 37,179 | 23,286 | 3,430 | 8.3 % |
