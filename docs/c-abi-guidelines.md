# FerroUI C ABI and Language Binding Guidelines

This document is the authoritative engineering guide for designing, generating, optimizing, and
verifying FerroUI's C ABI (`ferroui-capi`) and all language bindings (`C++`, `Go`, `Dart`, `C# / .NET`,
`Python`, `Swift`, `Zig`, `Osprey`, `Lean 4`, and future targets). It synthesizes the verified
architecture and measurements from:

- **Shared-memory C ABI and .NET shim architecture (#2380):** single-store memory sharing,
  selective area compilation (`FERROUI_CAPI_FUNCTIONS`), `_by_value` small structs, thread-agnostic
  opaque values, batched command rings, thin host objects, and zero-allocation hot paths
  ([docs/avalonia-shim-architecture.md](avalonia-shim-architecture.md),
  [docs/avalonia-boundary-map.md](avalonia-boundary-map.md),
  [docs/performance-map.md](performance-map.md)).
- **Full-surface pay-for-use binding architecture (#2442):** 100% C ABI and model-format-2 surface
  coverage paired with 4-layer compiler and linker dead-code elimination, per-area modularization,
  zero runtime metadata bloat, and machine-checked contracts ([docs/lean4.md](lean4.md)).

Companion documents: [docs/c-abi.md](c-abi.md) (ABI specification),
[docs/c-abi-generator.md](c-abi-generator.md) (model format 2 and memory shapes),
[docs/bindings-design.md](bindings-design.md) (binding ergonomics and frame layout),
[docs/c-abi-languages.md](c-abi-languages.md) (per-language FFI details),
[docs/binary-size.md](binary-size.md) (binary size rules), and
[CONTRIBUTING.md](../CONTRIBUTING.md) (mandatory contribution rules).

---

## 1. Core Architectural Principles (Best Results)

Every C ABI extension and every language binding follows eight non-negotiable rules:

1. **One engine, one store, zero mirrored state.** FerroUI in Rust owns the visual tree, property
   store, styles, bindings, animations, layout, text shaping, and GPU rendering. A language binding
   must never maintain a shadow copy of property values, children, or layout results in host memory.
   Host objects should be thin value-type handles (a `u64` handle, or a handle plus a raw pointer
   where a runtime object must be recovered without a dictionary lookup).
2. **Nothing bypasses the C ABI.** If a binding needs framework functionality that is missing from
   the C ABI, add it to `ferroui-capi` or `src/tools/FerroUI.CApi.Generator` so **every** language
   binding gains it uniformly. Never work around missing ABI surface with language-specific hacks.
3. **State flows across shared memory; functions are for what data cannot say.** Use the right
   transport for each frequency tier (see Section 4.1):
   - **Shared-memory signals and slots** for values that change every frame or per input event.
   - **Binary frame buffers and batched command rings** for structural updates and multi-property
     bursts.
   - **Direct typed C calls** for one-time setup, control registration, queries, and rare mutations.
4. **Full surface without paying for unused surface.** Every binding must be able to reach 100% of
   `ferroui.h` and 100% of model-format-2 generated areas, **while guaranteeing that anything an
   application does not import or call contributes 0 bytes to its final stripped binary and 0 ns to
   startup**.
5. **Compile-time safety with zero runtime overhead.** Encode class inheritance, property
   ownership, event ownership, and value types in the host language's static type system (concepts,
   protocols, traits, phantom type parameters, `comptime` checks, or proof terms) so invalid calls
   are rejected at compile time and compile away to raw numeric IDs (`uint32_t`) at runtime.
6. **Zero global roots, lazy symbol resolution, graceful trimming.** Never emit a monolithic table
   referencing all symbols at load time. Resolve symbols lazily on first call per function so a
   binding loads cleanly against a trimmed `libferroui_capi` and returns `FERRO_NOT_SUPPORTED`
   naming `ferroui.json` for any uncompiled optional area or generated function.
7. **Generated code stays deterministic, warning-free, and minimal.** Fix generators, never
   hand-edit generated output. Keep handwritten runtime shims small, audited, and shrinking over
   time; generated bindings must compile cleanly under the strictest warning flags (`-Wall -Wextra
   -Werror`, `-D warnings`, `--wfail`, `TreatWarningsAsErrors=true`, `--warnings-as-errors`).
8. **Every claim is measured and gated.** Performance and binary-size techniques count only when
   verified in release/stripped builds against baselines (`call_overhead`, `size_gate.py`,
   `coverage_gate.py`, `FERROUI_TRIMMED=1` tests, and `formal/tools/verify.py`).

---

## 2. Full API Surface Coverage

A first-class FerroUI binding covers **all four layers** of the C ABI model
(`bindings/model/ferroui-api.json` + `scripts/capi/c_model_v2.py`):

### 2.1 Hand-Written Core and All 26 `ferroui.h` ABI Areas

Generate complete, typed wrappers for every function in `abi.functions` (401 functions across all
26 areas):

| Layer | Areas |
| --- | --- |
| **Core (always compiled)** | `core`, `frames`, `signals`, `controls`, `api-table` |
| **Rendering & Media** | `drawing`, `images`, `composition`, `assets` |
| **Interaction & System** | `input`, `accessibility`, `services`, `system`, `app-name` |
| **Animation & Styling** | `animations`, `transitions`, `theming`, `collections`, `operations` |
| **Runtime & Interop** | `values`, `lifetimes`, `host`, `compiled`, `markup`, `headless`, `diagnostics` |

Key surface requirements:
- **All constants (`FERRO_*`)**: emit status codes, `FERRO_ABI_VERSION`, `FERRO_VALUE_*`
  discriminants, frame opcodes, key/pointer/modifier flags, and area enum constants from the model
  (never hardcode discriminants by hand — derive them from `ferroui.h` / `ferroui-api.json` so
  mismatches are impossible). Put large constant tables in an **opt-in** module/header so
  applications that do not import them pay 0 bytes.
- **Exact C signature fidelity**: derive every parameter and return type directly from the model's
  canonical C signature. Watch specifically for UTF-16 (`const uint16_t*` + `size_t` / `int64_t`)
  vs UTF-8 (`const char*`), two-call string output buffers (`FERRO_BUFFER_TOO_SMALL`), out-pointers,
  and callback trampolines with opaque `void* user_data`.
- **Collision-free naming**: when multiple enums share a property name (e.g., `DisplayMode` across
  multiple enum kinds) or two ABI functions normalize to the same identifier (`ferro_subscribe` vs
  `ferro_subscribe_data`), disambiguate deterministically in the generator using the enum's
  PascalCase name or explicit overrides.

### 2.2 Typed Control Hierarchy, Properties, Events, and Enums

- Generate typed handles/wrappers for every class in `classes`, typed property/event IDs from
  `properties` and `events`, and typed enums/bitflags from `enums`.
- Provide **typed setters and getters** matching each property's exact storage type (`bool`, `i32`,
  `f64`, `String`/UTF-8/UTF-16, `Color`, `Thickness`, `Point`, `Size`, `Rect`, `Handle`, enum)
  rather than forcing callers through untyped boxed `FerroValue` variants.
- Verify class inheritance (`Button` → `ContentControl` → `Control` → `Visual` → `StyledElement` →
  `FerroObject`) at compile time using zero-cost language constructs (concepts, traits, protocols,
  `comptime`, or erased proofs).

### 2.3 Full Model-Format-2 Generated Areas (`c_model_v2.py`, 148 Areas / 35,961+ Functions)

Use `scripts/capi/c_model_v2.py` (`load_v2_section`) as the shared model reader in every generator:

- **Universal support types**: emit `Operation` (poll/wait/cancel handle for async Rust futures),
  `SliceView<T>` (zero-copy view over Rust-owned slice with lazy `ferro_slice_release`),
  `OpaqueHandle` (opaque Rust struct handle with lazy `ferro_opaque_release` — thread-safe for
  `values_of_no_thread` plain `Copy` types, UI-thread-bound otherwise), and `MemorySpan<T>`
  (zero-copy pointer + length input view).
- **`_by_value` small structs**: for `Copy` structs with ≤8 plain fields (`c_by_value` /
  `c_value_struct` in the model), prefer the `_by_value` C struct overload so values cross in
  registers/stack with zero handle allocation, zero thread hop, and zero release call.
- **Value semantics**: expose generated `value_equals`, `value_hash`, and `value_default` helpers
  so host languages can implement native equality/hashing without marshaling through strings.
- **Full package vs. manifest selection**:
  - In the `full` package, emit the support types, POD structs, defines, and showcase/representative
    v2 functions (or per-area split modules where the language's compiler/linker cleanly drops
    unreferenced files).
  - Under `--select ferroui.json`, dynamically emit **every** function listed in `manifest["functions"]`
    and **every** area listed in `manifest["generated_areas"]` across all 148 areas.

### 2.4 Idiomatic Declarative, Reactive, and Custom-Control Layers

Beyond raw ABI calls, provide idiomatic ergonomic layers that map directly onto the fastest ABI
primitives:

- **Fluent builders / declarative UI syntax** compiling straight to binary `FrameEncoder` byte
  streams (`ferro_frame_commit_bytes`) or direct setup calls.
- **Reactive signals** wrapping `SharedSignalTable` (`ferro_signals_init` / `ferro_signals_apply`)
  with equality short-circuiting (`setIfChanged`) and explicit `BatchScope` coalescing.
- **Custom controls** (`ferro_register_control`) exposing measure/arrange/render/pointer/key hooks
  over `DrawContext` (`drawing` area) without allocating per-frame closures.

---

## 3. Binary Size Optimization (4-Layer Pay-for-Use Trimming)

An application that opens one window with one `TextBlock` and one `Button` must link **only** those
classes, properties, and core ABI functions — never all 401 `ferroui.h` functions, all 148
generated areas, or thousands of unused class/property descriptors.

Achieve this through **four independent, composable layers**:

```mermaid
flowchart LR
  L1["Layer 1: Native Rust Library<br/>ferroui.json + FERROUI_CAPI_FUNCTIONS<br/>Optional area crates, zero global roots"] --> L2["Layer 2: Binding FFI / C Shims<br/>Per-area split files (.c/.o, modules)<br/>Per-function lazy resolve, hidden visibility"]
  L2 --> L3["Layer 3: Compiler & Linker DCE<br/>-ffunction-sections -fdata-sections<br/>-dead_strip / --gc-sections / LTO / NativeAOT"]
  L3 --> L4["Layer 4: Host Metadata & Manifest<br/>Compile-time raw IDs, zero syntax/RTTI bloat<br/>Opt-in constants, --select ferroui.json"]
```

### Layer 1: Native Rust Library Trimming (`ferroui-capi` & Area Crates)

1. **Optional area crates only.** Every optional ABI area lives in its own optional crate behind a
   Cargo feature (`ferroui-capi-<area>`) listed in `scripts/capi/allowed-dependencies.json` and
   checked by `python3 scripts/capi/size_gate.py all`.
2. **Zero global roots in Rust.** Never use `#[used]`, link-section registries, static constructors,
   or monolithic dispatch tables referencing all generated functions.
3. **Selective function compilation (`FERROUI_CAPI_FUNCTIONS`).** Area crates contain ~13,000+
   generated functions. When building a per-application library (`scripts/capi/app_library.py` or
   `bindings/avalonia/scripts/native_build.py`), pass `FERROUI_CAPI_FUNCTIONS` pointing to the
   manifest's function list so `src/FerroUI.CApi/selected_functions.rs` compiles **only** the
   referenced functions (always preserving C structs and enum conversions).
4. **Build by use (no `type-tables`).** Omit the `type-tables` Cargo feature in per-application
   libraries so only the classes and theme units referenced by `ferroui.json` are linked.

### Layer 2: Binding FFI Layer — Zero Global Roots & Per-Area Splitting

Never put all 401 `dlsym` / `GetProcAddress` function pointers into one global struct initialized
eagerly at library load! Doing so roots every symbol name string and every wrapper in the final
binary.

Instead:
- **Per-function lazy symbol cache:** each FFI wrapper resolves its own C symbol on first call via
  a tiny local `static` pointer (with acquire/release or once-init semantics) and returns
  `FERRO_NOT_SUPPORTED` if absent:
  ```c
  #define FERRO_RESOLVE(ret_ty, var, args_paren, sym_name) \
      static ret_ty (*var) args_paren = NULL; \
      if (FERRO_UNLIKELY(!var)) { \
          var = (ret_ty (*) args_paren)ferro_sym_opt(sym_name); \
      }
  ```
- **Per-area compilation units / source files:** split bindings by ABI area (e.g. `Abi/Core.lean`,
  `Abi/Drawing.lean`, `Abi/Headless.lean`; `c/ferro_shim_<area>.c` → separate `.o` archive members
  in `libferro_lean_shim.a`; header-only inline/template wrappers in C++; separate files/packages
  in Go, Zig, Swift, Dart, Python, Osprey).
- **Hidden internal visibility:** compile C/C++ binding shims with `-fvisibility=hidden`
  (`-ffunction-sections -fdata-sections`) so the linker can drop every unreferenced wrapper
  function and its symbol-name string literal individually.

### Layer 3: Compiler & Linker Dead-Code Elimination (Per Language)

Configure every binding's build file/package manifest to enable dead-stripping by default:

| Language | Compiler / Linker Trimming Flags & Patterns |
| --- | --- |
| **C / C++** | Header-only `inline` wrappers or per-area `.o` archive; `-ffunction-sections -fdata-sections -fvisibility=hidden`; `-Wl,-dead_strip` (macOS) / `-Wl,--gc-sections` (Linux/MinGW) / `/OPT:REF /OPT:ICF` (MSVC); LTO (`-flto=thin`). |
| **Rust / Lean 4** | Per-area `.c` → `.o` archive + `moreLeancArgs := #["-ffunction-sections", "-fdata-sections"]` + `-Wl,-dead_strip` / `-Wl,--gc-sections`; strip symbols (`strip -x`). |
| **Zig** | `comptime` lazy function-pointer tables and lazy analysis (Zig never analyzes or emits unreferenced `pub fn` or `struct` declarations!); `ReleaseSmall` / `ReleaseFast` with `--gc-sections`. |
| **Go** | Split optional areas into separate subpackages or avoid package-level `init()` / global maps referencing all wrappers; build with `-ldflags="-s -w"` and `-trimpath` so Go's linker dead-code eliminates unreachable functions and CGo/purego symbol lookups. |
| **Swift** | Separate modules or non-`@objc` `internal`/`public` `struct` methods with `@inlinable` raw-ID wrappers; avoid global arrays/dictionaries of closures; compile with `-Osize` / `-O` + Whole Module Optimization (`-whole-module-optimization`) + `-Xlinker -dead_strip`. |
| **Dart** | Tree-shakeable top-level/static functions with lazy `DynamicLibrary.lookup` per function (never eager lookup tables in `FerroLib` constructor); compile with `dart compile exe` (AOT tree-shaking drops all unreachable bindings and constants). |
| **C# / .NET** | NativeAOT (`PublishAot=true`, `PublishTrimmed=true`, `TrimMode=full`) or Composite ReadyToRun; `delegate* unmanaged[Cdecl]` per-function lazy resolution; zero reflection, zero `DynamicDependency` roots on unused controls; `<IsTrimmable>true</IsTrimmable>`. |
| **Python** | Lazy per-area submodule imports (`__getattr__` on package or `from ferroui.abi import drawing`) and per-function lazy `ctypes` symbol binding so importing `ferroui` loads only core symbols and keeps startup fast and RSS minimal. |
| **Osprey** | Per-selection generated files (`--select ferroui.json`) with `--memory=arc` and no unused extern declarations emitted into selection projects. |

### Layer 4: Eliminating Host-Language Metadata and Initializer Bloat

Even with linker dead-stripping, **language-level runtime initializers** can silently retain
hundreds of kilobytes if not carefully designed. Real-world pitfalls proven in #2380 and #2442:

1. **Shared default/proof helpers instead of per-method initializers:** In Lean 4 (#2442), putting
   `(_h : ... := by decide)` on ~3,500 methods generated ~3,500 distinct runtime `Lean.Syntax`
   initializer closures (`_initialize_ferroui_FerroUI_Handles`: 164 KB, `Builders`: 109 KB).
   Sharing **one** constant `ClassIds.decideAnchor._auto_1` and marking compile-time predicates
   `noncomputable` eliminated **~603 KB** of `.text` and startup initializers.
2. **Constant-fold raw numeric IDs directly into `@[inline]` / `inline` / `const` accessors:**
   Do not look up property/event IDs through runtime descriptor objects or string tables. Fold the
   `uint32_t` ID constant straight into each typed getter/setter so descriptor tables have 0
   runtime references and are dead-stripped completely.
3. **Make large constant tables opt-in:** Keep all 317+ `FERRO_*` constants in a dedicated
   `Constants` module/header so callers that use typed enums/wrappers pay 0 bytes for raw constant
   tables.
4. **Per-application manifest generation (`--select ferroui.json`):** Support
   `python3 scripts/capi/collect_manifest.py` + `generate_<lang>_bindings.py --select ferroui.json`
   so applications emit **only** their referenced classes, properties, events, enums, `"abi"` areas,
   and `"functions"` / `"generated_areas"`.

#### Verified Binary Size Reference (Lean 4 on macOS ARM64, #2442)

| Binary | Unstripped | Stripped (`strip -x`) | Delta vs Bare Runtime | Unused Area Symbols |
| --- | ---: | ---: | ---: | ---: |
| Bare Lean 4 `IO.println "hello"` | 2,359,184 B | 1,798,584 B (1.72 MB) | baseline | — |
| `hello_world` (trimmed `ferroui.json`) | 2,475,920 B | **1,897,608 B (1.81 MB)** | **+99.0 KB** | **0** |
| `call_overhead` (linked against **full** 401-fn pkg) | 2,927,424 B | **2,263,512 B (2.16 MB)** | **+464.9 KB** | **0** |
| `seven_guis verify_all` (all 7GUIs + proofs, **full**) | 3,105,584 B | **2,391,000 B (2.28 MB)** | **+592.4 KB** | **0** |

Every single unreferenced area (`ferro_headless_*`, `ferro_animation_*`,
`ferro_draw_linear_gradient`, `ferro_pick_files`, `ferro_bidi_algorithm`, `ferro_list_new`,
`ferro_automation_*`) was verified by `nm`/`strings` to be **completely absent (0 symbols)** from
both trimmed and full-linked binaries.

---

## 4. Performance Optimization Guidelines

### 4.1 The Four Transport Tiers (Choose the Fastest Path)

Follow the hierarchy established in [docs/bindings-design.md](bindings-design.md) §2.1 and
[docs/avalonia-shim-architecture.md](avalonia-shim-architecture.md) §2.2:

| Tier | Mechanism | Typical Cost | When to Use |
| --- | --- | --- | --- |
| **1. Shared-memory signals / slots** | Lock-free `Atomic`/`Volatile` reads & writes directly into `FerroSignalTable` memory; Rust drains dirty slots once per frame (`ferro_signals_apply`). | **~14–38 ns/op** (0 FFI calls per write) | Animated values, slider/text/counter state, live telemetry, reactive bindings. |
| **2. Binary frame / command ring** | Encode an entire UI tree or burst of mutations into an 8-byte aligned contiguous byte buffer (`ferro_frame_commit_bytes` / `FerroCommandRing`) and flush in **one** FFI crossing. | **~17 µs per 100 elements** (1 FFI call) | Initial tree creation, structural list/tab changes, batched imperative edits. |
| **3. Direct typed C ABI call** | Inline wrapper calling a cached function pointer (`delegate* unmanaged[Cdecl, SuppressGCTransition]` in .NET, direct C call in C++/Zig/Swift/Lean 4) with raw `uint32_t` IDs and `_by_value` POD structs. | **~14–95 ns/op** | One-time control setup, single rare property queries, custom control registration. |
| **4. Callback / event dispatch** | Single static trampoline dispatching by integer handler ID (`uint32_t` / flat slot table), only registered when an application actually attaches a listener or overrides a method. | **~90–150 ns/op** (0 ns when unlistened) | Click/input events, custom control measure/arrange/render hooks. |

Measured proof on idle M3 Pro (macOS ARM64, #2442 `call_overhead`):
- Updating a bound dynamic property via a shared-memory signal slot takes **105.4 ns/op** vs
  **16,965 ns/op (16.97 µs)** to re-encode and reconcile a 100-element frame — **161× faster**.
- Shared-memory atomic signal load: **23.5 ns/op**; store: **38.0 ns/op**; direct C ABI read
  (`getFontSize`): **28.5 ns/op**; zero-copy UTF-8 write (`setText`): **86.6 ns/op**; event raise
  into host closure: **93.4 ns/op**.

### 4.2 Zero-Copy Memory Sharing Rules

1. **Strings without transcoding or copies:**
   - Pass UTF-8 native languages (`Rust`, `C++`, `Go`, `Swift`, `Zig`, `Lean 4`, `Osprey`, `Python`)
     directly via `(const char* ptr, size_t len)` without copying or NUL-terminating when the ABI
     accepts a length; use stack buffers (e.g. 256–512 bytes) before heap fallback for short
     strings returned via the two-call `FERRO_BUFFER_TOO_SMALL` pattern.
   - Pass UTF-16 native languages (`C# / .NET`, `Dart` where applicable) via `ferro_set_str16` /
     `ReadOnlySpan<char>` without UTF-8 transcoding.
2. **Contiguous arrays, slices, and pixel buffers:**
   - Wrap Rust-owned slices in `SliceView<T>` exposing the raw pointer + length directly as a host
     span/view (`std::span`, `ReadOnlySpan<T>`, `UnsafeBufferPointer`, `[]const T`, `memoryview`,
     `TypedData`) with zero element copying; release deterministically via `ferro_slice_release`.
   - Pass numeric arrays (e.g., gradient stops, geometry points, `FloatArray`, `[]f64`, `List<double>`)
     directly by raw pointer where memory layout matches C.
   - Wrap headless/software pixel buffers directly as BGRA8888 views without copying pixels.
3. **POD structs by value (`_by_value`):**
   - Pass `FerroColor`, `FerroThickness`, `FerroPoint`, `FerroSize`, `FerroRect`, and small
     model-v2 `c_value_struct` structs directly with C layout (`#[repr(C)]`, `StructLayout.Sequential`,
     `extern struct`, `@frozen struct`) — never allocate heap handles or marshal field-by-field.

### 4.3 Equality Short-Circuiting, Batching, and Zero-Allocation Hot Paths

1. **Equality short-circuiting (`setIfChanged`):** Before writing a signal slot or crossing the FFI
   boundary to mutate a property, compare against the current cached/slot value (`PartialEq` /
   `BEq` / `==`). Identical writes become a **0-FFI, 0-invalidation no-op**.
2. **Batched updates (`BatchScope` / `FerroCommandRing`):** Coalesce multiple signal writes or
   property mutations inside a scope so `ferro_signals_apply` / ring flush runs **once** at the
   outermost scope exit instead of triggering N redundant layout/style passes.
3. **Zero allocations on hot paths:**
   - No boxing of primitives, enums, or handles (`u64` value types, never heap objects per handle).
   - No per-call closure or delegate allocations; use one static trampoline + flat slot table.
   - No dictionary/hash-map lookups per property access or per callback dispatch (use integer IDs,
     array indices, or direct pointers).
   - No runtime reflection or string-keyed lookups in generated code.
   - No GC transitions on leaf C calls where the host runtime supports skipping them (e.g.,
     `SuppressGCTransition` in .NET for callback-free reads/writes).
4. **Subscribe only to what is observed:** Register native hooks/listeners lazily only when the
   user overrides a method or attaches a handler. An element with no listeners must incur **0
   callbacks** across the boundary.

### 4.4 Algorithmic Complexity & Benchmarking

- Cost of every operation must scale with **what changed**, never with total tree size (`O(changed)`,
  never `O(tree)`).
- Every binding should include a `call_overhead` microbenchmark under
  `samples/CApi/<lang>/call_overhead` measuring:
  1. Direct C ABI read and write
  2. Zero-copy string write
  3. Event raise (with and without host handler)
  4. Shared-memory signal load, store, and bound update inside a 100-element frame
  5. Full 100-element frame encode + commit
- Measure on an **idle machine**, taking median across multiple runs, and record both binary size
  (stripped + delta over bare runtime) and call overhead in the binding's documentation and PR.

---

## 5. Verification Checklist & Mandatory Gates

Before opening or marking ready any C ABI or language binding PR:

1. **Generator determinism & freshness:**
   - `python3 scripts/generate_<lang>_bindings.py --check` exits `0`.
   - `python3 scripts/test_generate_bindings.py` passes (including unit tests covering the new
     surface, trimming, and manifest selection).
2. **Full C ABI gates (when C ABI / model / scripts change):**
   - `python3 scripts/capi/size_gate.py all` exits `0` (0 global roots, all area crates optional,
     allowed core dependencies).
   - `python3 scripts/capi/coverage_gate.py --check-stale` passes.
   - `python3 scripts/release/capi_conventions.py` and `capi_abi_check.py` pass.
3. **Full-surface & trimmed-library runtime tests:**
   - Full `binding_test` (with `FERROUI_MARKUP=1`) exercises core, handles, frames, signals,
     custom controls, optional areas (Values, Theming, Collections, Operations, Lifetimes,
     ApiTable, Drawing, Markup), and model-format-2 showcase functions.
   - Trimmed `FERROUI_TRIMMED=1 binding_test` against a core-only library
     (`--no-default-features --features type-tables`) verifies the binding loads cleanly and
     reports `FERRO_NOT_SUPPORTED` naming `ferroui.json` for absent optional areas and v2 symbols.
   - `hello_world` (trimmed via `ferroui.json`) builds, runs, and contains **0** unreferenced area
     symbols (verified via `nm` / `strings` / binary-size check).
4. **Zero compiler warnings:**
   - Generated `full` bindings and all samples compile cleanly with warnings treated as errors on
     every supported target.
5. **Formal verification (`formal/tools/verify.py`):**
   - Update `formal/FerroLean/Bindings/` and `formal/contracts.json` when adding binding laws or
     changing monitored boundary contracts, and run
     `python3 formal/tools/verify.py --all --kernel-check --base-ref origin/main`.
6. **Limit CI usage:**
   - Validate locally across available toolchains/machines first, keep PRs scoped cleanly per
     binding, and push once when ready so CI only runs the checks relevant to the changed binding.
