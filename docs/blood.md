# FerroUI for Blood

FerroUI provides first-class, high-performance, full-surface, pay-for-use trimmable **Blood (`v0.0.25`, [blood-lang.org](https://blood-lang.org/))** bindings over its universal C ABI (`ferroui-capi`, [docs/c-abi.md](c-abi.md)), generated directly from the language-neutral API model (`bindings/model/ferroui-api.json`) and model-format-2 headers (`scripts/capi/c_model_v2.py`).

Every C ABI function (**424/424** functions across all **27** areas), constant (**328** `FERRO_*` constants), control class (**545** classes), property (**1,182** properties), routed event (**107** events), enumeration (**158** enums), and model-format-2 generated area (**150** areas selectable via `ferroui.json`) is generated with **zero-cost `@repr(transparent)` typed handles**, **compile-time pure marker-trait class hierarchy checks (`IsObject`, `IsVisual`, `IsLayoutable`, ...)**, **explicit effect-tracked FFI (`needs { FerroAbi } fails { FerroError }`)**, **fluent move-chaining `VNode` builders**, **zero-copy 8-byte-aligned binary frame commits**, **mapped shared-memory C11 atomic signals (`SharedSlot`, `Signal<T>`, `BatchScope`)**, **custom vector controls (`DrawContext`, `@c_fn`)**, **contract-verified domain models (`requires`/`ensures`)**, **zero-global-root lazy C11 shims**, and **Lean 4 formal verification** (`FerroLean.Bindings.BloodBindings`).

---

## 1. Architecture & Pay-for-Use Trimming

| Layer | Module(s) | What it provides |
| --- | --- | --- |
| **Per-Area C11 FFI Shims** | `c/ferro_shim_common.{h,c}` + `c/ferro_shim_<area>.c` (29 units) | Cross-platform dynamic loader (`dlopen` / freestanding `LoadLibraryA`, `FERROUI_LIBRARY`), **zero global roots** (`FERRO_RESOLVE` per-function lazy caches), zero-copy UTF-8 `[u8]` / `Bytes` slices, mapped `FerroSignalTable` C11 acquire/release atomics, queued event ring buffer |
| **Granular Full-Surface C ABI** | `abi_types.blood`, `abi_constants.blood`, `abi_service.blood`, `abi_<area>.blood` (27 areas) | 100% coverage of all **424 `ferroui.h` functions** across all 27 areas (`core`, `frames`, `signals`, `controls`, `drawing`, `images`, `input`, `engine_host`, `accessibility`, `animations`, `transitions`, `composition`, `operations`, `services`, `collections`, `theming`, `system`, `diagnostics`, `values`, `api_table`, `lifetimes`, `assets`, `host`, `compiled`, `headless`, `app_name`, `markup`) plus all **328 `FERRO_*` constants**, tracked via Blood's `extern service FerroAbi` |
| **Model-Format-2 Generated API** | `generated.blood` + `c/ferro_shim_generated.c` | `Operation`, `SliceView`, `OpaqueHandle`, `MemorySpan`, `@repr(C)` POD structs (`FerroBaseThickness`, `FerroBasePoint`, `FerroBaseRect`, `FerroBaseColorMatrix`, `FerroBaseSharpenEffect`, ...), defines, showcase functions in `full`, and any manifest-selected `"functions"` / `"generated_areas"` across all 150 areas with lazy `FERRO_NOT_SUPPORTED` naming `ferroui.json` |
| **Typed Enumerations** | `enums.blood` | All 158 FerroUI enums (`Orientation`, `HorizontalAlignment`, `VerticalAlignment`, ...) with `to_i64` / `from_i64` |
| **Stable Numeric IDs** | `ids.blood` | Compile-time constant type, property, and event IDs (`ferroui.types.*`, `ferroui.props.*`, `ferroui.events.*`) plus `register_all()` for by-use / trimmed libraries |
| **Zero-Copy Binary Frames** | `frame.blood` | Little-endian 8-byte-aligned `FrameEncoder` over `std.bytes.Bytes` committed in one `ferro_frame_commit_bytes` call, with Blood postcondition contracts (`frame_pad8`, `VNode.net_balance`) |
| **Shared-Memory & Reactive Signals** | `signals.blood` | Mapped `FerroSignalTable` atomic slots (`SharedSlot`) + equality-guarded `Signal<T>` (`set_if_changed`) + `BatchScope` coalescing |
| **Custom Controls & Vector Drawing** | `controls.blood` | `register_custom_class`, `register_custom_property`, and `DrawContext` (omitted completely from selections without `"controls"`) |
| **Zero-Cost Typed Handles** | `handles.blood` | `@repr(transparent)` handle structs (`Window`, `StackPanel`, `Button`, `TextBlock`, ...), pure marker traits (`IsObject`, `IsVisual`, `IsLayoutable`, ...), zero-cost upcasts (`as_visual`, `as_layoutable`, `as_control`, `as_base`), attached property helpers, and compile-time trait-bounded generic functions (`ferroui.set_width<T: IsLayoutable>`) |
| **Fluent Move-Chaining Builders** | `builders.blood` | Zero-clone move-chaining `VNode` constructors (`VNode.stack_panel().spacing(8.0).child(VNode.button().content("Go").on_click(1i64))`) |
| **Contract-Verified Domain Library** | `verified.blood` | Blood `requires`/`ensures`-checked `pad8`, `signal_bit_word`, `signal_bit_pos`, `History<T>` undo/redo stack, and `BoundedTimer` (`elapsed_ms <= duration_ms`) |

### Pay-for-Use Trimming & Dead-Code Elimination

1. **Zero Global Roots in C11**: Every C shim wrapper resolves its own symbol pointer lazily on first call (`FERRO_RESOLVE`) inside its own per-area translation unit (`c/ferro_shim_<area>.c`).
2. **Automatic Dead-Stripping**: Blood dead-strips uncalled `extern service` symbols and unused C functions at link time. Even binaries linked against the full 424-function `bindings/blood/full` package strip unused areas (`headless`, `animations`, `drawing`, `images`, `markup`) down to **0 bytes**.
3. **Per-Application Manifest Selection (`--select ferroui.json`)**: `scripts/generate_blood_bindings.py --select <app>/ferroui.json --out <app>/ferroui` emits only the selected classes, properties, events, enums, ABI areas (`"abi"`), and model-format-2 `"functions"` / `"generated_areas"`, and registers only used class entries in `ferroui.types.register_all()`.
4. **Source Manifest Collection**: `scripts/capi/collect_manifest.py <dir>` understands `.blood` syntax (`VNode.*`, typed handles, `ferroui.props.*`, `ferroui.events.*`, `ferroui.abi.*`, `SharedSlot`, `DrawContext`) and ignores `//` comments.

### Measured Binary Sizes (macOS ARM64, Blood `v0.0.25`, `--release`, `strip -x`)

| Binary | Unstripped | Stripped (`strip -x`) | Delta vs Bare Blood `main` (133.1 KB) | Unused Area Symbols Linked |
| --- | ---: | ---: | ---: | ---: |
| Bare Blood `main` | 136,213 B (133.0 KB) | 136,272 B (133.1 KB) | baseline | — |
| `hello_world` (trimmed `ferroui.json`) | 221,368 B (216.2 KB) | **221,408 B (216.2 KB)** | **+83.1 KB** | **0** |
| `call_overhead` (linked against **full** 424-fn pkg) | 254,362 B (248.4 KB) | **254,400 B (248.4 KB)** | **+115.4 KB** | **0** |
| `binding_test` (full-surface test suite, **full**) | 291,145 B (284.3 KB) | **291,192 B (284.4 KB)** | **+151.3 KB** | — |
| `seven_guis` (all 7GUIs apps + verify_all, **full**) | 370,663 B (362.0 KB) | **370,704 B (362.0 KB)** | **+228.9 KB** | **0** |
| `cranpose_bench` (all 3 Cranpose screens + Chat + Signals, **full**) | 405,067 B (395.6 KB) | **405,120 B (395.6 KB)** *(402,832 B full `strip`)* | **+262.5 KB** | **0** |

> For full head-to-head **Blood vs Rust binary-size & Cranpose frame-time comparisons** (including Mach-O segment breakdowns, shared `libferroui_capi.dylib` amortization, Quartz CPU raster, and Quartz-Metal GPU references), see [docs/blood-cranpose-benchmarks.md](blood-cranpose-benchmarks.md). For the root-cause analysis of why specific C ABI / Blood metrics beat native Rust and the proposed optimization roadmap, see [docs/c-abi-vs-rust-performance-analysis.md](c-abi-vs-rust-performance-analysis.md).

### Compile-Time Class Hierarchy & Effect Safety

Every handle wraps an unboxed `u64` (`@repr(transparent)`) and implements pure marker traits for its full inheritance chain. All native calls declare `needs { ferroui.FerroAbi }` and fallible calls declare `fails { ferroui.FerroError }`:

```blood
// Compiles cleanly: Button implements IsContentControl, IsControl, IsLayoutable, IsVisual, IsObject
let btn = ferroui.Button.create()?
ferroui.set_width(btn, 120.0)?
ferroui.set_is_visible(btn, true)?
let vis: ferroui.Visual = btn.as_visual()

// Rejected AT COMPILE TIME: Button does not implement IsStackPanel!
//   ferroui.set_spacing(btn, 8.0)?
```

---

## 2. Performance (`samples/CApi/blood/call_overhead`)

Measured on Apple Silicon (macOS ARM64, Blood `v0.0.25`, `--release`, median of 9 samples against `fast-release` `libferroui_capi.dylib`):

| Operation | Path | Median (ns/op) |
| --- | --- | ---: |
| Read watched shared-memory signal (`SharedSlot.get_f64`) | Mapped `FerroSignalTable` C11 atomic load | **1.1 ns** |
| Write bound shared-memory signal (`SharedSlot.set_f64`) | Mapped `FerroSignalTable` C11 atomic store + dirty bit | **3.3 ns** |
| Read `FontSize` (`TextBlock.get_font_size`) | Direct C ABI getter (`FERRO_RESOLVE` cached) | **12.1 ns** |
| Raise `Click` (no handler) | Direct C ABI | **32.3 ns** |
| Write `FontSize` (`TextBlock.set_font_size`) | Direct C ABI setter | **39.1 ns** |
| Update 1 bound property inside 100-element frame | Shared-memory signal + `apply_signals` | **52.1 ns** |
| Shared-memory signal store + apply | Mapped table write + `ferro_signals_apply` | **52.2 ns** |
| Raise `Click` into Blood `@c_fn` callback | Native C function pointer callback | **54.2 ns** |
| Write `Text` (`TextBlock.set_text`) | Zero-copy UTF-8 slice | **73.3 ns** |
| Re-encode & commit 100 `TextBlock`s (1 changes) | Pure `Bytes` encoder + `ferro_frame_commit_bytes` | **3,379.0 ns** (3.38 µs) |

Updating a single dynamic property through a bound shared-memory signal slot is **65× faster** than re-encoding and reconciling a 100-element binary frame, following [docs/bindings-design.md](bindings-design.md) section 2.1: **frames for structure, shared memory for values that change, direct calls for setup**.

---

## 3. C ABI Samples (`samples/CApi/blood/`)

| Sample | What it demonstrates | Make / Blood command |
| --- | --- | --- |
| `hello_world` | Trimmed manifest selection (`ferroui.json`), `register_all()`, live window + button counter (`@c_fn` callback + `std.hot.box_*`) | `make -C samples/CApi run-blood` |
| `binding_test` | Comprehensive 9-section C ABI suite: constants, typed handles, upcasts, attached properties, enums, `@c_fn` + queued events, binary frames + dispatcher, shared-memory `FerroSignalTable` + `Signal`/`BatchScope`, custom `@c_fn` controls, optional areas, model-v2 (`Operation`, `SliceView`, `OpaqueHandle`, POD structs), `FERROUI_TRIMMED=1` (`FERRO_NOT_SUPPORTED` naming `ferroui.json`), and `FERROUI_MARKUP=1` runtime XAML | `make -C samples/CApi test-blood` / `test-trimmed-blood` |
| `call_overhead` | Median-of-9 nanosecond benchmark across direct calls, `@c_fn` callbacks, atomic signals, and 100-element binary frames | `make -C samples/CApi bench-blood` |
| `gauge` | Custom `BloodGauge` control (`register_custom_class`, `Level` property with `FERRO_PROPERTY_AFFECTS_RENDER`, `measure`, `DrawContext` render, pointer click) | `make -C samples/CApi run-gauge-blood` |
| `pixels` | Animated shared-buffer `WriteableBitmap` (`buffer_lock` / `buffer_copy_in`), `timer_start`, and custom `BloodPixelZoom` control | `make -C samples/CApi run-pixels-blood` |
| `knob` | Custom animated vector `BloodKnob` with linear gradient, `text_measure`, and eased alternating `animation_*` | `make -C samples/CApi run-knob-blood` |
| `headless_test` | Pixel-for-pixel golden comparison against `samples/CApi/goldens/form.png` & `form.access.json` plus headless pointer, focus, text input, and manual clock advancement | `make -C samples/CApi test-headless-blood` |
| `cranpose_bench` | Full Cranpose benchmark suite (**Still Wall**, **Gauntlet**, **Patchwork + Chat**) in Direct C ABI & Shared-Memory Atomic Signal modes with p50/p95/p99/drift stats and PNG output — see [docs/blood-cranpose-benchmarks.md](blood-cranpose-benchmarks.md) | `make -C samples/CApi bench-cranpose-blood` |

---

## 4. 7GUIs Benchmark Suite (`samples/CApi/blood/seven_guis/`)

All seven tasks of the [7GUIs benchmark](https://eugenkiss.github.io/7guis/tasks) are implemented in `samples/CApi/blood/seven_guis/` using Blood's contract-checked domain models (`models.blood`), move-chaining declarative `VNode` views (`views.blood`), interactive desktop runner (`runner.blood`), standalone contract unit tests (`models_tests.blood`), and live C ABI reconciliation (`verify_all`):

1. **Counter**: `CounterState.increment` with postcondition `ensures { r => r.count > s.count && r.count == s.count + 1i64 }`.
2. **Temperature Converter**: Exact integer round-trip (`f5_to_c(c_to_f5(c)) == c`) and invalid-input preservation (`-40°C = -40°F`, `0°C = 32°F`, `100°C = 212°F`).
3. **Flight Booker**: Calendar leap-year validation (`DD.MM.YYYY`) and contract-guarded `book_return_dates` (`requires ret.to_ord() >= start.to_ord()`).
4. **Timer**: Contract-verified `ferroui.BoundedTimer` enforcing `elapsed_ms <= duration_ms` on `tick`, `set_duration`, and `reset`, driven by `ferro_timer_start`.
5. **CRUD**: Prefix-filtered person list, create/update/delete operations, and live selection synchronization.
6. **Circle Drawer**: Exact integer hit testing, diameter adjustment slider, and `ferroui.History<Vec<Circle>>` undo/redo stack.
7. **Cells**: Recursive descent formula spreadsheet (`+`, `-`, `*`, `/`, `sum(A1:B2)`, `avg(A1:B2)`, `min`, `max`) with explicit cycle detection (`#cycle`) and division-by-zero handling (`#div0`).

```sh
# Pure Blood unit + contract + binary frame tests (no display or shared library needed)
blood test seven_guis

# Live C ABI reconciliation & verification across all 7 tasks
make -C samples/CApi test-seven-guis-blood

# Launch any task interactively on the desktop
blood build seven_guis.main -o target/capi/blood/seven_guis
FERROUI_LIBRARY=$PWD/target/debug/libferroui_capi.dylib ./target/capi/blood/seven_guis counter
# Supported tasks: counter | temperature | flight_booker | timer | crud | circle_drawer | cells
```

---

## 5. Regenerating & Testing

```sh
# Regenerate bindings/blood/full/ and all sample selections (e.g., hello_world/ferroui/)
python3 scripts/generate_blood_bindings.py

# Verify generated files are up to date (CI gate)
python3 scripts/generate_blood_bindings.py --check

# Generate a trimmed selection for your own Blood application
python3 scripts/capi/collect_manifest.py my_app/ --out my_app/ferroui.json
python3 scripts/generate_blood_bindings.py --select my_app/ferroui.json --out my_app/ferroui

# Type-check all Blood packages & run generator unit tests
blood check
(cd samples/CApi/blood/hello_world && blood check)
python3 scripts/test_generate_bindings.py
```
