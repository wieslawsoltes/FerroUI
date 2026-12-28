# Bindings of FerroUI

FerroUI is a Rust framework with one C ABI (`ferroui-capi`, docs/c-abi.md). The bindings of
other languages are generated in two stages, so that every language is generated from the
same facts and a new language is one backend:

1. **The API model** (`bindings/model/ferroui-api.json`), language-neutral, built once from the
   metadata of the framework by `scripts/generate_api_model.py`. The script also writes the
   ID table that is compiled into the library (`src/FerroUI.CApi/api_ids.rs`). Since format 2
   (#2095) the Rust code of every public crate is read by the extractor `ferroui-capi-gen`
   (`src/tools/FerroUI.CApi.Generator`, built on `syn`; the script runs it), which also writes
   the generated C ABI and the append-only ID tables of its items (`bindings/model/ids/`), and on
   request the model of every item of every crate (`--full-model`); docs/c-abi-generator.md.
2. **Backends**, one per language, that read only the model and write the files of their
   language: the full bindings (`bindings/<language>/full/`) and the **selection** of each
   application from its manifest (`ferroui.json`: the classes it uses, with their bases, and
   the layers). Osprey is the first (`scripts/generate_osprey_bindings.py`, `bindings/osprey/`,
   docs/osprey.md); C++ is the second (`scripts/generate_cpp_bindings.py`, `bindings/cpp/`, a
   header-only library with RAII handles and typed accessors, `samples/CApi/cpp/`); Go is the
   third (`scripts/generate_go_bindings.py`, `bindings/go/`, a cgo package with the UI thread
   locked, `samples/CApi/go/`); Dart is the fourth (`scripts/generate_dart_bindings.py`,
   `bindings/dart/`, extension types over `dart:ffi`, `samples/CApi/dart/`); C# is the fifth
   (`scripts/generate_csharp_bindings.py`, `bindings/csharp/`, value-type wrappers with
   constrained extension methods, `samples/CApi/csharp/`). Python is the sixth (`scripts/generate_python_bindings.py`, `bindings/python/`, `ctypes`,
   `samples/CApi/python/`), Swift the seventh (`scripts/generate_swift_bindings.py`,
   `bindings/swift/`, a struct and a protocol per class over the library opened with `dlopen`,
   `samples/CApi/swift/`), Zig the eighth (`scripts/generate_zig_bindings.py`, `bindings/zig/`,
   properties and events checked against the chain of a class at compile time, `samples/CApi/zig/`),
   and Lean 4 the ninth (`scripts/generate_lean4_bindings.py`, `bindings/lean4/`, zero-cost typed
   handles, fluent builders, React-like `rsx!`/`ui!` macros and hooks, zero-copy binary frames,
   mapped shared-memory signals, and machine-checked Lean 4 proofs, `samples/CApi/lean4/`,
   `docs/lean4.md`), Lua / Luau the tenth (`scripts/generate_lua_bindings.py`, `bindings/lua/`),
   and Blood the eleventh (`scripts/generate_blood_bindings.py`, `bindings/blood/`, `@repr(transparent)`
   typed handles with pure `Is<Class>` marker traits, effect-tracked `FerroAbi`, move-chaining `VNode`
   builders, zero-copy binary frames, mapped C11 atomic signals, custom vector controls, and
   contract-verified models, `samples/CApi/blood/`, `docs/blood.md`).

```sh
python3 scripts/generate_api_model.py          # the model and the ID table of the library
python3 scripts/generate_osprey_bindings.py    # the Osprey bindings: full, and each sample's selection
python3 scripts/generate_cpp_bindings.py       # the C++ bindings: full, and each sample's selection
python3 scripts/generate_go_bindings.py        # the Go bindings: full, and each sample's selection
python3 scripts/generate_dart_bindings.py      # the Dart bindings: full, and each sample's selection
python3 scripts/generate_csharp_bindings.py    # the C# bindings: full, and each sample's selection
python3 scripts/generate_python_bindings.py    # the Python bindings: full, and each sample's selection
python3 scripts/generate_swift_bindings.py     # the Swift bindings: full, and each sample's selection
python3 scripts/generate_zig_bindings.py       # the Zig bindings: full, and each sample's selection
python3 scripts/generate_lean4_bindings.py     # the Lean 4 bindings: full, and each sample's selection
python3 scripts/generate_lua_bindings.py       # the Lua / Luau bindings: LuaJIT FFI, Luau .d.luau, C module
python3 scripts/generate_blood_bindings.py     # the Blood bindings: full, and each sample's selection
python3 scripts/test_generate_bindings.py      # the tests of all generators
```

Both scripts take `--check`, which CI runs: a change of the framework (a control, a property,
an event, the ABI) that is not generated again fails the build. The design that the model and
the ABI are shaped by (performance and idiom in each language) is docs/bindings-design.md.
End-to-end Cranpose benchmark results, binary sizes, and binding optimization reports across all
12 C ABI languages (C11, C++17, Zig, Swift, C#, Go, Dart, Python, LuaJIT, Lean 4, Osprey, and
Blood) are summarized in [docs/c-abi-all-languages-cranpose-benchmarks.md](../docs/c-abi-all-languages-cranpose-benchmarks.md).

## The model

The main file is one JSON document (format 2, which keeps every key of format 1 and adds `areas`
and `model_fingerprint`; docs/c-abi-generator.md, section 2):

| Key | What it holds |
| --- | --- |
| `format` | The version of the format; a change that breaks a backend raises it. |
| `abi_version` | `FERRO_ABI_VERSION` of the header the model was read from. |
| `fingerprint` | A signed 64-bit hash of the ID tables (`ferro_api_fingerprint()` returns the same value in a library built from this model). |
| `abi` | The functions of the C ABI read from `include/ferroui.h`: name, parameters with an abstract type, result, documentation; the callback types; the status codes. |
| `frame` | The byte layout of a frame (section "Frames" of docs/bindings-design.md): the record header and each record with its operation code, fields and the scalar writer function that writes it. |
| `classes` | Each class: stable `id`, `name`, `words`, `base`, `rust_path`, `creatable`, `control`, where it holds `children` (`children`, `items`, `content`, `child`, `none`), its own `properties` and `events` by name, `doc`. |
| `properties` | Each property name the ABI resolves: stable `id`, `name` (`Owner.Name` for an attached property), `words`, and its `declarations`: the owner, the kind (`styled`, `direct`, `attached`), the `value` (`kind`, the Rust type, `nullable`, the enumeration or class), `default` (the Rust expression of the registration, informative), `read_only`, `doc`. |
| `events` | Each routed event name: stable `id`, `name`, `words`, `declarations` (owner, argument type, whether `ferro_raise` can raise it, `doc`), the `value_property` a frame reads as its value (`Text` for `TextChanged`), and the dispatch styles it supports. |
| `enums` | Each enumeration a property uses: `name`, `words`, `rust_path`, `members` (`name`, `words`, `value`, `doc`), `doc`. |
| `areas` | The generated areas of the C ABI: each one's crate, Cargo feature, header, C structs and generated functions (the selection of an application picks from them). |
| `model_fingerprint` | A hash of the ID tables of the generated items (`bindings/model/ids/`). |

**Names are words.** `FontSize` is stored with `["font", "size"]`, `IsHitTestVisible` with
`["is", "hit", "test", "visible"]`. A backend applies the casing of its language
(`fontSize`, `FontSize`, `font_size`), its reserved words, and the exceptions of its override
file (`bindings/<language>/overrides.json`). The framework names themselves (`name`) are what
the ABI resolves, so a backend never invents a name the library does not know.

**Value kinds.** `bool`, `number` (floating point), `integer`, `string`, `enum` (written by
member name or value), `content` (text or an object), `object` (a handle of a class),
`parsed` (a value the ABI parses from text as markup does: a thickness `"4,2"`, a brush
`"Red"`), and `unsupported` (callbacks, collections, templates: not reachable through scalars
yet). A property name can have declarations of different kinds on different classes
(`Height` is a number on `Layoutable` and a grid length on `RowDefinition`): the backend
decides how to expose both.

**Stable IDs.** Types, properties and events are numbered by append-only tables
(`bindings/model/ids/types.txt`, `properties.txt`, `events.txt`, starting at 1): a name keeps
its ID for good, and a new name gets the next one (until format 2 the IDs were the order of the
sorted names, which the tables started from). The library interns the names of the tables in
that order when it starts (`api_ids.rs`), so the ID of a name is the constant of the model and
generated code calls `ferro_set_f64` with the ID of `FontSize` as a literal, with no lookup. A
binding compares `ferro_api_fingerprint()` with the fingerprint it was generated with at start.
Adding a property appends to a table and changes the fingerprint; both the library and the
bindings are generated in the same build, and a binding against another library refuses to
start. Name lookup (`ferro_property_id("FontSize", -1)`) keeps working for names the model
does not have.

**Events, both styles.** The ABI calls a C function with a token (`ferro_subscribe`) or with a
`void *` and a release function (`ferro_subscribe_data`); frames bind an event to a message
tag that goes to one dispatcher (`ferro_frame_on`, `ferro_frame_dispatcher`). The model lists
`token`, `user_data` and `frame_tag` for every event: a language with closures generates
handlers over `user_data` (one trampoline, a handler table on its side), a language without
them dispatches tags.

## Adding a backend

1. Write `scripts/generate_<language>_bindings.py` (standard library only, like the others): it
   reads `bindings/model/ferroui-api.json` and writes `bindings/<language>/`, with a header
   comment saying the files are generated, and takes `--check`.
2. Map the abstract types of `abi.functions` to the fastest FFI path of the language (see
   docs/bindings-design.md, section 2), and leave out what the language cannot pass, saying so
   in the generated file.
3. Name with `words` and an override file of the language; escape its reserved words.
4. Call the ABI with the IDs of the model as constants and check the fingerprint at start.
5. Generate a selection from a manifest (`{"layers": [...], "classes": [...]}`, optionally with
   the `properties` and `events` it uses): an application builds against what it uses, not the
   whole model, and the names of a selection are the names of the full bindings. Teach
   `scripts/capi/collect_manifest.py` the spelling of the language, so that a manifest can be
   collected from its sources.
6. Add the `--check` to the step "Generated API model and bindings are up to date" of
   `.github/workflows/ci.yml`, tests to `scripts/test_generate_bindings.py`, samples, and a
   benchmark of the same operations as `src/FerroUI.CApi/benches/call_overhead.rs`.
