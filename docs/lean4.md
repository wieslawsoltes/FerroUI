# FerroUI for Lean 4

FerroUI provides first-class, high-performance, full-surface, pay-for-use trimmable, formally verified **Lean 4 (`v4.36.0`)** bindings over its universal C ABI (`ferroui-capi`, [docs/c-abi.md](c-abi.md)), generated directly from the language-neutral API model (`bindings/model/ferroui-api.json`) and model-format-2 headers (`scripts/capi/c_model_v2.py`).

Every C ABI function (`401/401` functions across all `26` areas), constant (`317` `FERRO_*` constants), control class (`544` classes), property (`1,175+` properties), routed event (`107` events), enumeration (`156` enums), and model-format-2 generated area (`148` areas / `35,961+` functions selectable via `ferroui.json`) is generated with **compile-time kernel-checked class-hierarchy membership**, **zero-cost typed handles**, **fluent declarative builders**, **hygienic React-like `rsx!` and JSX `ui!` macros**, **reactive hooks with equality short-circuiting and batching**, **zero-copy binary frame commits**, **mapped shared-memory atomic signals**, **custom vector controls**, **compiler/linker dead-code elimination**, and **machine-checked formal proofs** (`0 sorry`, `0` custom axioms, independently replayed by `leanchecker`).

---

## 1. Architecture & Pay-for-Use Trimming

| Layer | Module(s) | What it provides |
| --- | --- | --- |
| **Per-Area C11 FFI Shims** | `c/ferro_shim_common.{h,c}` + `c/ferro_shim_<area>.c` (28 units) | Cross-platform dynamic loader (`dlopen` / freestanding `LoadLibraryA`, `FERROUI_LIBRARY`), **zero global roots** (`FERRO_RESOLVE` per-function lazy caches), `-ffunction-sections -fdata-sections -fvisibility=hidden`, static archive `libferro_lean_shim.a`, zero-copy `String` / `ByteArray` / `FloatArray`, mapped `FerroSignalTable` C11 atomics, single trampoline per callback kind |
| **Granular Full-Surface C ABI** | `FerroUI.Abi.Types`, `FerroUI.Abi.Constants`, `FerroUI.Abi.<Area>` (26 areas) + `FerroUI.Abi` | 100% coverage of all **401 `ferroui.h` functions** across all 26 areas (`Core`, `Frames`, `Signals`, `Controls`, `Drawing`, `Images`, `Input`, `Accessibility`, `Animations`, `Transitions`, `Composition`, `Operations`, `Services`, `Collections`, `Theming`, `System`, `Diagnostics`, `Values`, `ApiTable`, `Lifetimes`, `Assets`, `Host`, `Compiled`, `Headless`, `AppName`, `Markup`) plus all `317` `FERRO_*` constants (opt-in) |
| **Model-Format-2 Generated API** | `FerroUI.Generated` + `c/ferro_shim_generated.c` | `Operation`, `SliceView`, `OpaqueHandle`, `MemorySpan`, POD structs (`FerroBaseThickness`, `FerroBasePoint`, `FerroBaseRect`, `FerroBaseColorMatrix`, `FerroBaseSharpenEffect`, ...), defines, showcase functions in `full`, and any manifest-selected `"functions"` / `"generated_areas"` across all 148 areas with lazy `FERRO_NOT_SUPPORTED` naming `ferroui.json` |
| **Typed Enumerations** | `FerroUI.Enums` | All 156 FerroUI enums (`Orientation`, `HorizontalAlignment`, `VerticalAlignment`, ...) with `toInt64` / `ofInt64?` |
| **Erased Compile-Time Class Graph** | `FerroUI.Ids` | Stable numeric IDs, `noncomputable` ancestor chains and decidable kernel predicates (`ClassIds.hasProp`, `ClassIds.hasEvent`, `ClassIds.isSubclassOf`), single shared `decideAnchor._auto_1` tactic constant, and single-field unboxed `PropDef` / `EventDef` descriptors |
| **Verified Binary Frames** | `FerroUI.Frame` | Pure functional `ByteArray` encoder for little-endian 8-byte wire records committed in one zero-copy `ferro_frame_commit_bytes` call + **proven 8-byte alignment (`pad8_dvd_8`, `attrWireSize_dvd_8`) & open/close nesting balance (`netBalance_eq_zero`)** |
| **Shared-Memory & Reactive Signals** | `FerroUI.Signals` | Mapped `FerroSignalTable` atomic slots (`SharedSlot α`) + fine-grained `Signal α` (`setIfChanged` `BEq` short-circuiting + `BatchScope` coalescing) / `Memo α` + **proven 64-bit bitset indexing bijection (`signal_bitset_bijection`)** |
| **Custom Controls & Vector Drawing** | `FerroUI.Controls` | `CustomControlSpec`, `registerCustomControl`, `DrawContext` (modularized separately so selections omitting `controls` never compile or link custom-control code) |
| **Zero-Cost Typed Handles** | `FerroUI.Handles` | `HandleOf (cls : ClassId)` erased to unboxed `UInt64`, constant-folded raw IDs, verified `upcast`, compile-time checked getters/setters/events |
| **Fluent Builders** | `FerroUI.Builders` | `StackPanel.build \|>.orientation .horizontal \|>.spacing 8.0 \|>.child (...)` mirroring Rust `ferroui-view` builders |
| **Declarative Macros** | `FerroUI.Syntax` | Hygienic zero-`import Lean` macros for **both** Rust-style `rsx! { ... }` and JSX-style `ui! { <.../> }` (supporting dot-enum shorthand, boolean shorthand `<TextBox isReadOnly />`, `if`/`else`, `for x in xs => ...`, `{expr}`, `{...children}`) |
| **React-Like Hooks & Runtime** | `FerroUI.View` | `App.runComponent` + `useSignal` / `useState` / `useRef` / `useMemo` / `useMountEffect` / `batch`, pure MVU `App.runDeclarative`, GPU & headless PNG capture (`captureWindowPng`) |
| **Formal Verification Library** | `FerroUI.Verified` | Machine-checked `History α` (exact undo/redo inverse algebra), `BoundedTimer` (`elapsedMs ≤ durationMs`), `evalWithCycleGuard` (total cycle-safe evaluator), `guardedWrite_same_noop`, and `selection_filter_le` |

### How Compiler & Linker Trimming Works (4 Layers)

1. **Zero Global Roots in C11**: Every C shim wrapper resolves its own symbol pointer lazily on first call (`FERRO_RESOLVE`) inside its own `-ffunction-sections -fdata-sections` section within a per-area `.c` → `.o` member of `libferro_lean_shim.a`.
2. **Linker Dead-Code Elimination**: `lakefile.lean` compiles Lean-generated C with `moreLeancArgs := #["-ffunction-sections", "-fdata-sections"]` and links with `-Wl,-dead_strip` (macOS) / `-Wl,--gc-sections` (Linux/Windows). Even when linking against the full 401-function package (`bindings/lean4/full`), unused areas (`headless`, `animations`, `drawing`, `services`, `collections`, `accessibility`, `generated`, etc.) and their symbol name strings are stripped down to **0 bytes**.
3. **Zero Runtime Metadata Bloat in Lean 4**:
   - `ClassIds.ancestors`, `hasProp`, `hasEvent`, and `isSubclassOf` are `noncomputable` (0 bytes in C codegen).
   - Every typed setter, getter, builder, event, and upcast shares one `ClassIds.decideAnchor._auto_1` tactic constant (eliminating ~3,500 per-method `___auto__1` runtime `Lean.Syntax` initializers).
   - Property and event IDs are constant-folded directly into `@[inline]` bodies (`Handles.c` and `Builders.c` contain `0` runtime `PropDef` allocations).
   - `FerroUI.Abi.Constants` (317 constants) is opt-in so apps that do not import it pay 0 bytes.
4. **Per-Application Manifest Trimming (`--select ferroui.json`)**: Emits only the selected classes, properties, events, enums, ABI areas (`"abi"`), and model-format-2 `"functions"` / `"generated_areas"`.

### Measured Binary Sizes (macOS ARM64, Lean 4.36.0, `strip -x`)

| Binary | Unstripped | Stripped (`strip -x`) | Delta vs Bare Lean 4 `IO.println` (1,798,584 B) | Unused Area Symbols Linked |
| --- | ---: | ---: | ---: | ---: |
| Bare Lean 4 `IO.println "hello"` | 2,359,184 B (2.25 MB) | 1,798,584 B (1.72 MB) | baseline | — |
| `hello_world` (trimmed `ferroui.json`) | 2,475,920 B (2.36 MB) | **1,897,608 B (1.81 MB)** | **+99.0 KB** | **0** |
| `call_overhead` (linked against **full** 401-fn pkg) | 2,927,424 B (2.79 MB) | **2,263,512 B (2.16 MB)** | **+464.9 KB** | **0** |
| `seven_guis verify_all` (all 7GUIs + proofs, **full**) | 3,105,584 B (2.96 MB) | **2,391,000 B (2.28 MB)** | **+592.4 KB** | **0** |
| `binding_test` (full-surface test suite, **full**) | 3,136,960 B (2.99 MB) | **2,446,248 B (2.33 MB)** | **+647.7 KB** | — |

### Compile-Time Kernel Type & Property Checking

Every property setter, builder attribute, event handler, and `upcast` carries a compile-time proof obligation solved automatically by Lean 4's kernel (sharing a single `ClassIds.decideAnchor._auto_1` constant):

```lean
-- Compiles cleanly: Button inherits ContentControl -> Control -> Layoutable -> Visual
let btn ← Button.create
btn.setWidth 120.0
let vis : Visual := btn.upcast ClassIds.Visual

-- Rejected AT COMPILE TIME by Lean 4's kernel (`by decide` proves false!):
--   btn.setSpacing 8.0        -- Button does not inherit StackPanel.Spacing!
--   btn.upcast ClassIds.Window -- Button is not a subclass of Window!
```

---

## 2. Three Ergonomic Declarative Syntaxes (Same Zero-Copy Frame IR)

All three styles compile to the exact same statically typed `Builder cls` chain and encode into a single zero-copy 8-byte-aligned binary frame:

### A. Rust-style `rsx!` (matching `samples/SevenGuis/Macros`)
```lean
rsx! {
  StackPanel { orientation: .horizontal, spacing: 8.0, margin: "16",
    TextBox { name: "Count", text: toString state.count, isReadOnly: true, width: 110.0 },
    Button { name: "Increment", onClick: onInc, "Count" }
  }
}
```

### B. React / JSX-style `ui!` (with boolean shorthand, `if`, `for`, and closing-tag checks)
```lean
ui! {
  <StackPanel orientation={.horizontal} spacing={8.0} margin="16">
    <TextBox name="Count" text={toString state.count} isReadOnly width={110.0} />
    <Button name="Increment" onClick={onInc}>"Count"</Button>
  </StackPanel>
}
```

### C. Fluent Builders (matching `samples/SevenGuis/Builders`)
```lean
StackPanel.build
  |>.orientation .horizontal
  |>.spacing 8.0
  |>.margin "16"
  |>.child (TextBox.build |>.name "Count" |>.text (toString state.count) |>.isReadOnly true |>.width 110.0 |>.toVNode)
  |>.child (Button.build |>.name "Increment" |>.content "Count" |>.onClick onInc |>.toVNode)
  |>.toVNode
```

---

## 3. Performance (`samples/CApi/lean4/call_overhead`)

Measured on Apple M3 Pro (macOS ARM64, Lean 4.36.0, median of 9 samples, `100,000` iterations for scalars/signals, `20,000` for events, `2,000` for 100-element frames):

| Operation | Path | Median (ns/op) |
| --- | --- | ---: |
| Read watched shared-memory signal (`SharedSlot.getFloat`) | Mapped `FerroSignalTable` C11 atomic load | **20.3 ns** |
| Read `FontSize` (`TextBlock.getFontSize`) | Direct C ABI getter (`FERRO_RESOLVE` cached) | **28.9 ns** |
| Write bound shared-memory signal (`SharedSlot.setFloat`) | Mapped `FerroSignalTable` C11 atomic store + dirty bit | **35.6 ns** |
| Raise `Click` (no handler) | Direct C ABI | **42.6 ns** |
| Write `Text` (`TextBlock.setText`) | Zero-copy UTF-8 `lean_string_cstr` | **83.7 ns** |
| Raise `Click` into native Lean 4 closure | Single C trampoline -> `lean_apply_3` | **94.2 ns** |
| Write `FontSize` (`TextBlock.setFontSize`) | Direct C ABI setter | **96.6 ns** |
| Update 1 bound property inside 100-element frame | Shared-memory signal + `applySignals` | **101.6 ns** |
| Re-encode & commit 100 `TextBlock`s (1 changes) | Pure `ByteArray` encoder + `ferro_frame_commit_bytes` | **16,718.5 ns** (16.7 µs) |

Updating a single dynamic property through a bound shared-memory signal slot is **164× faster** than re-encoding and reconciling a 100-element frame, following the exact performance rule of [docs/bindings-design.md](bindings-design.md) section 2.1: **frames for structure, shared memory for values that change, direct calls for setup**.

---

## 4. 7GUIs Showcase: Full Power of Lean 4 (`samples/CApi/lean4/seven_guis`)

All seven tasks of the [7GUIs benchmark](https://eugenkiss.github.io/7guis/) are implemented in `samples/CApi/lean4/seven_guis/`, with every domain invariant **formally proven in Lean 4** (`SevenGuis/VerifiedModels.lean`, `0 sorry`, independently kernel-checked by `lake env leanchecker --fresh SevenGuis`).

### Task 1: Counter — React Hooks + JSX `ui!`

![7GUIs Counter in Lean 4](images/seven-guis/lean4-counter.png)

**Kernel-verified invariant:**
```lean
theorem counter_increment_strict_monotone (s : CounterState) :
    s.count < (s.increment).count ∧ (s.increment).count = s.count + 1 := by
  simp [CounterState.increment]
```

**View (`SevenGuis/Counter.lean`):**
```lean
def view (state : CounterState) (onInc : EventHandler) : VNode :=
  ui! {
    <StackPanel orientation={.vertical} spacing={10.0} margin="16">
      <TextBlock text="7GUIs #1 — Counter (Lean 4 JSX ui! + Hooks)" fontSize={13.0} foreground="#4A5568" />
      <StackPanel orientation={.horizontal} verticalAlignment={.center} spacing={10.0}>
        <TextBox name="Count" text={toString state.count} isReadOnly width={110.0} />
        <Button name="Increment" onClick={onInc}>"Count"</Button>
      </StackPanel>
      <TextBlock text="Proven: ∀ n, n < (increment n).count" fontSize={11.0} foreground="#2E7D32" />
    </StackPanel>
  }
```

---

### Task 2: Temperature Converter — Rust-style `rsx!` + Exact Round-Trip Proof

![7GUIs Temperature Converter in Lean 4](images/seven-guis/lean4-temperature.png)

**Kernel-verified invariants:**
```lean
theorem temp_exact_roundtrip (c : Int) : f5ToC (cToF5 c) = c := by
  unfold cToF5 f5ToC; omega

theorem temp_reference_points :
    cToF5 0 = 32 * 5 ∧ cToF5 100 = 212 * 5 ∧ cToF5 (-40) = (-40) * 5 := by
  decide

theorem temp_invalid_celsius_preserves_fahrenheit (s : TempState) (txt : String)
    (hNone : parseFloat? txt = none) :
    (s.setCelsius txt).fahrenheitText = s.fahrenheitText := by
  simp [TempState.setCelsius, hNone]
```

---

### Task 3: Flight Booker — Dependent Proof-Carrying `BookingReceipt`

![7GUIs Flight Booker in Lean 4](images/seven-guis/lean4-flight-booker.png)

**Dependent-type showcase (`SevenGuis/VerifiedModels.lean` & `SevenGuis/FlightBooker.lean`):**
`BookingReceipt s` carries a proof term `proofValid : s.ValidBooking`! It is **mathematically impossible** to construct a booking receipt for an invalid calendar date (including leap-year rules) or a return flight whose return date precedes the start date:

```lean
structure BookingReceipt (s : FlightState) where
  summary : String
  proofValid : s.ValidBooking

theorem return_before_start_cannot_book (s : FlightState) (d1 d2 : FlightDate)
    (hKind : s.kind = .returnFlight)
    (hStart : s.startDate = some d1) (hRet : s.returnDate = some d2)
    (hOrder : d2.toOrd < d1.toOrd) :
    ¬ s.ValidBooking

-- Inside the live UI update handler:
| .book =>
  if h : s.ValidBooking then
    let receipt : BookingReceipt s := bookVerified s h
    pure { s with message := receipt.summary }
  else
    pure s
```

---

### Task 4: Timer — Fluent `Builder` API + Dependent `BoundedTimer`

![7GUIs Timer in Lean 4](images/seven-guis/lean4-timer.png)

**Dependent state invariant (`FerroUI.Verified.BoundedTimer`):**
`elapsedMs ≤ durationMs` is stored directly inside the `BoundedTimer` structure type — every `tick`, `setDuration`, and `reset` transition preserves the bound by construction!

```lean
structure BoundedTimer where
  elapsedMs : Nat
  durationMs : Nat
  hBound : elapsedMs ≤ durationMs

theorem tick_monotone (t : BoundedTimer) (deltaMs : Nat) :
    t.elapsedMs ≤ (t.tick deltaMs).elapsedMs
```

---

### Task 5: CRUD — `rsx!` `for` List Rendering + Verified Prefix Filter

![7GUIs CRUD in Lean 4](images/seven-guis/lean4-crud.png)

**Kernel-verified invariants:**
```lean
theorem crud_filter_sound_and_complete (s : CrudState) (p : Person) :
    p ∈ s.filtered ↔ p ∈ s.entries ∧ p.matchesPrefix s.filterPrefix = true := by
  simp [CrudState.filtered]

theorem crud_update_preserves_length (s : CrudState) :
    (s.updateSelected).entries.length = s.entries.length
```

---

### Task 6: Circle Drawer — Interactive `Canvas` + Verified Undo/Redo Algebra & Hit-Testing

![7GUIs Circle Drawer in Lean 4](images/seven-guis/lean4-circle-drawer.png)

**Kernel-verified invariants:**
```lean
-- Exact algebraic Undo/Redo round-trip:
theorem circle_add_undo_redo_exact (s : CircleDrawerState) (x y : Int) (d : Nat) :
    ((s.addCircle x y d).undo).history.current = s.history.current ∧
    (((s.addCircle x y d).undo).redo).history = (s.addCircle x y d).history :=
  ⟨rfl, rfl⟩

-- Exact integer squared-distance hit-testing (no floating-point sqrt drift):
theorem hitTest_contains_point (circles : List Circle) (px py : Int) (c : Circle)
    (h : hitTest circles px py = some c) :
    c.containsPoint px py = true
```

---

### Task 7: Cells — Verified Total Formula Spreadsheet Engine

![7GUIs Cells in Lean 4](images/seven-guis/lean4-cells.png)

**Kernel-verified totality & cycle termination:**
Built over `FerroUI.Verified.evalWithCycleGuard`, Lean 4's totality checker guarantees that formula evaluation (`=B1 * C1`, `=sum(D1:D3)`, `=avg(D1:D3)`, `min`, `max`, `prod`, `count`) **always terminates** on every possible cell dependency graph, including self-referential and mutual cycles (`#cycle`):

```lean
theorem cells_direct_cycle_terminates (s : SheetState) (fuel : Nat) (c : CellCoord) :
    FerroUI.Verified.evalWithCycleGuard (evalCellStep s) (fun _ => CellValue.err "cycle")
      (fuel + 1) [c] c = CellValue.err "cycle"
```

---

## 5. Hello World (Trimmed Manifest Selection)

![Hello World in Lean 4](images/seven-guis/lean4-hello-world.png)

Applications with a `ferroui.json` manifest (such as `samples/CApi/lean4/hello_world/ferroui.json`) generate a tiny, fast-compiling selection under `ferroui/` containing only the classes, properties, events, enums, ABI areas (`"abi"`), and model-format-2 `"functions"` / `"generated_areas"` they use — adding only **+99 KB** stripped over a bare Lean 4 `IO.println` binary.

---

## 6. Building, Generating, and Testing

```sh
# Regenerate full Lean 4 bindings and sample selections (and check freshness)
python3 scripts/generate_lean4_bindings.py
python3 scripts/generate_lean4_bindings.py --check

# Compile & independently kernel-verify the full Lean 4 bindings (0 sorry)
cd bindings/lean4/full && lake build && lake env leanchecker --fresh FerroUI

# Run end-to-end C ABI binding tests, trimmed-library test, and performance benchmark
make -C samples/CApi test-lean4
make -C samples/CApi test-trimmed-lean4 CARGO_FLAGS="--no-default-features --features type-tables"
make -C samples/CApi bench-lean4 CARGO_FLAGS="--release --no-default-features --features type-tables,areas" PROFILE=release

# Build, verify, and run any of the 7GUIs samples
cd samples/CApi/lean4/seven_guis
lake build
./.lake/build/bin/verify_all
lake env leanchecker --fresh SevenGuis
FERROUI_LIBRARY=../../../../target/fast-release/libferroui_capi.dylib ./.lake/build/bin/cells

# Run the repository formal verification suite (includes FerroLean.Bindings.Lean4Bindings)
python3 formal/tools/verify.py --all --kernel-check --base-ref origin/main
```
