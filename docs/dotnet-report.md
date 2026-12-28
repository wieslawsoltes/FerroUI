# FerroUI.DotNet (.NET 11) — Implementation, Full Review, Benchmarks & Validation Report

> **Status:** Round 8 made FerroUI the only engine; section 14 has its results, the failing upstream tests with their reasons, and what has no behaviour yet. Sections 1 to 13 describe the rounds before it and the results they had.
> **Toolchain:** `.NET SDK 11.0.101` (`.NET 11.0.1` GA), `rustc 1.100.0`, `cargo 1.100.0`
> **Target Compatibility:** the official packages `12.2.1` (`PublicKeyToken=c8d484a7012f9a8b`, `7ecde292c616a9f3` for `Avalonia.Remote.Protocol`) + `SkiaSharp 3.119.4` (`PublicKeyToken=0738eb9f132ed756`)
> **Architecture Specs:** `docs/dotnet-architecture.md`, `docs/skiasharp-shim-architecture.md`, `docs/dotnet-native-packaging.md`

---

## 1. Executive Summary & Phase Completion

| Phase | Milestone | Status | Verified Result |
|---|---|---|---|
| 1 | Architecture & Mandatory Requirements Specification | **Done** | Locked MR-01..MR-09 in `docs/dotnet-architecture.md`; verified baseline C ABI gates (`0` problems). |
| 2 | Native Shared-Memory C ABI Bridges (`bindings/dotnet/native`, `bindings/skia/native`) | **Done** | `ferroui-avalonia-native` v4 (`all-linux` + all 6 OS platform bundles `all-{linux,windows,windows-direct2d,macos,android,ios,browser}` + 14 zero-Skia slim flavors `slim-{headless,vello-*,quartz-*,progpu-*}`, linking `ferroui-skia-capi` v2 `rlib`); Rust unit tests **5/5** + `ferroui-controls` **6,363/6,363 pass**; `cargo clippy -- -D warnings` **0 warnings** across `all-linux`, `slim-vello-linux`, `slim-headless`; core `src/FerroUI.CApi` **100% untouched** (`+0 B`, `0` ABI breaks). |
| 3 | Automatic 100% API Shim Generator & Crate Catalog | **Done** | `FerroUI.Avalonia.Generator` (`--crates-only` supported) + `FerroUI.Avalonia.ApiCompat` + `FerroUI.Avalonia.Generators` (Roslyn XAML) + `scripts/generate_ferroui_crate_catalog.py` (**184 crates, 11,391 public types, 29,969 public functions**). All 38 `.NET 11` solution projects compile in Release with `-p:TreatWarningsAsErrors=true` (**0 warnings, 0 errors**). |
| 4 | FerroUI Runtime Kernel, Full Audits (Rounds 1–4) & Crate Bridges | **Done** | Four complete review, parity & optimization passes across Rust C ABI bridges, `.NET 11` interop, `FerroUI.SkiaSharp`, `Avalonia.Skia`, runtime kernel, Roslyn XAML generator, and MSBuild packaging; **all findings fixed** (see §2). `FerroUI.Avalonia.Tests`: **22/22 passed**, `FerroUI.SkiaSharp.Tests`: **15/15 passed**. |
| 5 | Multi-Platform Granular Native Dependencies & Bait-and-Switch NuGet System (`FerroUI.*`) | **Done** | Single-source-of-truth 11-RID matrix (`bindings/native-platforms.json`), cross-platform build/verify/pack/push Python engine (`scripts/native_build.py`, `pack_nuget_suite.py`, `push_nuget_suite.py`, `test_native_packaging.py` 5/5 passing all 47 native `.nupkg`s across 11 RIDs), zero-PR-cost multi-platform GitHub Actions pipeline (`.github/workflows/nuget.yml`), hardened 11-RID + `__Internal` NativeAOT/iOS/WASM loaders, MSBuild `<FerroUINativeRids>` & `<FerroUIPruneStandaloneSkiaNative>`, and **7/7 real zero-build `.NET 11` NuGet consumer tests passing** from `/tmp` outside the repo (`31 MB` full / `22 MB` slim Vello / `19 MB` slim Headless / `1.8 MB` standalone Skia, **0 upstream `libSkiaSharp.so`**) — see §11 & `docs/dotnet-native-packaging.md`. |
| 6 | 100% ApiCompat, True Binary Drop-In & ControlCatalog | **Done** | Release `ApiCompat` (directly on extracted packed `.nupkg` DLLs): **100.00%** on both `lib/` and `ref/` across **all 30 assemblies** (`29 Avalonia.*` + `SkiaSharp`: **90/90 identities, 2,011/2,011 types, 17,934/17,934 `lib/` members, 17,926/17,926 `ref/` members, 0 issues**). True Binary Drop-In Proofs (`FerroUI.Avalonia.BinaryCompatTest` + `FerroUI.SkiaSharp.BinaryCompatTest`): **BOTH PASSED** without recompilation. `ControlCatalog --validate-headless`: **23/23 checks PASSED** with 6 pixel-verified Vello renders across all 5 themes. |
| 7 | Comparison & Skia Custom-Draw Head-to-Head Benchmarks | **Done** | Executed the unmodified application of the public comparison benchmark + its Skia `ICustomDrawOperation` + standalone Skia microbenchmarks on the official packages vs Round 4 `FerroUI.DotNet` (`all-linux` + `release-unwind`) + `FerroUI.SkiaSharp` (**0 `libSkiaSharp.so`**). **Official the comparison benchmark Round 4 eliminates the Round 3 TTFF/RSS regression (`wall:10` TTFF `3,482 → 1,799 ms` [-48.3%], `patchwork:10` TTFF `2,011 → 1,279 ms` [-36.4%]) and beats the official packages across all 6 scenarios by 2.02×–2.22× TTFF and 1.43×–4.81× steady FPS (1.68×–6.12× overall)**; **the comparison benchmark Skia custom draw achieves 42.99 FPS (1.35×) on Gauntlet and 35.88 FPS (1.21×) on Patchwork** with **1.95×–2.37× faster TTFF**; **Skia microbenchmarks are 1.27×–1.75× faster** (see §7 & §10). |
| 8 | Upstream `12.2.1` Submodule & Source-Linked Unit Tests | **Done** | Added `third_party/Avalonia` shallow submodule pinned to tag `12.2.1` (`f82550b`, `0` edits); source-linked **260 / 620** upstream test files across 5 xUnit v3 suites running on `FerroUI.DotNet` C ABI runtime. Progressed from **765 → 2,133 → 2,336 → 2,472 → 2,605 / 2,668 executed passing (97.64%, +1,840 vs Wave 0, +133 in Round 4, 0 regressions, 0 errors)** — `Headless` **85/85 (100%)**, `ThemesAndExtras` **25/25 (100%)**, `Base` **979/980 (99.90%)**, `Markup` **291/296 (98.31%)**, `Controls` **1,225/1,282 (95.55%)** while preserving **100.00% `ApiCompat` (0 issues)** (see §6). |
| 9 | Artifact Cleanup, All 19 CI Gates, Final Report & Draft PR Update | **Done** | Cleaned all `bin/`, `obj/`, `artifacts/`, and `TestResults/` build outputs; verified **all 19/19 FerroUI & CI gates** (`.github/workflows/ci.yml` + `capi.yml`, including `ci.yml:175` upstream-name grep `0` matches, `size_gate.py`, `capi_abi_check.py`, `idioms/inventory.py`, `size-rules.py`, `private-references.py`, `scripts/ci` 31/31 workflow policy tests, `test_native_packaging.py` 5/5, multi-flavor `clippy -D warnings`, `TreatWarningsAsErrors`); single clean push to Draft PR #2264. |

---

## 2. Full Code Review Audits & Fixes (Rounds 1–4)

Four comprehensive line-by-line review, API parity, and performance optimization passes across the entire `FerroUI.DotNet` + `FerroUI.SkiaSharp` stack uncovered and fixed every memory-safety, concurrency, CI-gate, correctness, visual-fidelity, and performance finding:

### 2.1 Rust Native Bridge (`bindings/dotnet/native/`)
- **Aliased `&'static mut [u8]` UB & re-entrant ring flush (`src/ring.rs`):** Replaced raw mutable slice aliasing with a thread-local `SCRATCH_POOL` snapshot copy before executing opcodes, eliminating Rust aliasing UB and preventing re-entrant callback flushes from corrupting in-flight ring records.
- **Drawing opcode precision (`src/ring.rs`):** Fixed `OP_DRAW_PATH` stroke thickness (`f64`, not `f32`) and distinct `(rx, ry)` corner radii in `OP_DRAW_ROUNDED_RECT`; bumped `FERRO_RING_LAYOUT = 2` and added opcodes `12..19` (`SET_SOLID_BRUSH`, `SET_TRANSFORM`, `PANEL_INSERT_CHILD`, `PANEL_MOVE_CHILD`, `PANEL_CLEAR`, `CANVAS_SET_POS`, `GRID_SET_CELL`, `SET_SCROLL_OFFSET`).
- **Desktop X11 + HarfBuzz + Skia + Vello runtime (`Cargo.toml`, `src/backend.rs`, `src/api_table.rs`):** Enabled `desktop`, `skia`, and `vello` in default features; wired `HarfBuzzApplicationExtensions::use_harfbuzz()` for desktop text shaping; added `FERRO_WINDOWING_AUTO` (`DISPLAY`/`WAYLAND_DISPLAY` + `FERROUI_WINDOWING`/`FERROUI_RENDERER` overrides), `ferro_avalonia_run_loop`, `ferro_avalonia_stop_loop`, `ferro_avalonia_request_animation_frame`, `ferro_avalonia_render_scaling`, and `ferro_avalonia_add_font_bytes` (`DynamicFontCollection`).
- **Zero-parse v2 typed native setters (`src/backend.rs`, `src/api_table.rs`):** Added 29 v2 API table entries eliminating string formatting/parsing on hot paths: cached `BRUSH_CACHE` solid brushes (including `null` clear), live `ImmutableLinearGradientBrush`, typed `Thickness`/`CornerRadius`/`BoxShadow`, in-place compositor `TRANSFORM_CACHE` (`set_transform` + `release_transform_cache`), `Grid` row/col definitions & cell placement, `Canvas` positioning, `Panel` insert/move/clear (preserving child attachment), `TextTrimming`, `WriteableBitmap` RGBA upload/release, `TextBlock` inline `Run` segments, `Path` SVG geometry, `ScrollViewer` offset/`ScrollToEnd`/`ScrollChanged`, and direct invalidation.
- **FFI unwind safety (`src/backend.rs`):** Guarded `ferro_avalonia_bitmap_create_rgba` and `ferro_avalonia_add_font_bytes` with `std::panic::catch_unwind` and `IPlatformRenderInterface` availability checks so pre-backend calls return `0`/error cleanly and can never abort via `panic_cannot_unwind`.

### 2.2 `.NET 11` Interop Layer (`bindings/dotnet/src/FerroUI.Avalonia.Interop/`)
- **UTF-8 >256 B buffer crash (`FerroNative.cs`):** Replaced fixed 256-byte `stackalloc` encoding with `WithUtf8` (`stackalloc` fast path + `ArrayPool<byte>.Shared` fallback for arbitrarily long strings).
- **Thread-safe API table load & v2 validation (`FerroNative.cs`):** Guarded `TryEnsureLoaded` with lock + `Thread.MemoryBarrier()` and validated `Version >= 2` and `StructSize`.
- **Managed <-> native GC cycle leak (`FerroForeignClassBridge.cs`, `ControlsRuntime.cs`):** Switched native foreign-object `GCHandle` from `Normal` to `Weak`, pairing with a private strong `_foreignAdapter` field on `Control` (zero GC cycles, zero premature collection, 100% `ApiCompat`).
- **Ring, Signal & Dispatcher hardening (`FerroSharedMemory.cs`, `FerroFrameAndDispatcher.cs`):** Thread-safe `FerroSharedRing.GetOrInit`, double-dispose-safe `BatchScope` and `FerroEventSubscription`, bounds-checked `FerroSharedSignals`, direct `Invalidate`, and `DrainPendingReleases()` on every animation frame.

### 2.3 Runtime Kernel, Roslyn XAML Generator & Packaging
- **Authentic defaults & first-assignment native sync (`AvaloniaPropertyRuntime.cs`, `AvaloniaObjectRuntime.cs`):** Restored authentic defaults (`IsVisible=true`, `Opacity=1.0`, `Width/Height/LineHeight/Canvas.*=NaN`, `MaxWidth/MaxHeight=+Inf`, `FontSize=12.0`, `ScaleX/Y=1.0`, `RowSpan/ColumnSpan=1`, `StackPanel/VirtualizingStackPanel/ScrollBar.Orientation=Vertical`, `DockPanel.LastChildFill=true`, `FontWeight.Normal`, `FontFamily.Default`, `RenderTransformOrigin=Center`, `TextTrimming.None`, `Image/Viewbox.Stretch=Uniform`, `Rectangle/Ellipse.Stretch=Fill`, `WrapPanel.ItemWidth/ItemHeight=NaN`, `NumericUpDown.Minimum/Maximum/Increment/AllowSpin/ShowButtonSpinner/ParsingNumberStyle`), `Inherits` flags, O(1) `_localValues` + lazy `_priorityValues`, cached `Type -> FerroTypeId`, and guaranteed first-local-write sync so setting explicit enum-zero values (like `StackPanel.Orientation = Orientation.Horizontal`) always propagates to native FerroUI.
- **Complete Media, Transforms, Geometry, Fonts & Bitmaps (`MediaAndTransformsRuntime.cs`, `GeometryAndPathRuntime.cs`, `BitmapRuntime.cs`):** Implemented `RelativePoint`, `RoundedRect`, `BoxShadow`/`BoxShadows`, `TextTrimming`, live `LinearGradientBrush` with owner tracking, live `Transform`/`TranslateTransform`/`RotateTransform`/`ScaleTransform`/`TransformGroup`, zero-string-alloc UTF-8 `StreamGeometry` + `StreamGeometryContext`, full `Geometry.Bounds`/`Clone()`/`AffectsGeometry` (`RectangleGeometry`, `EllipseGeometry`, `LineGeometry`, `PathGeometry`, `CombinedGeometry`, `GeometryGroup`), `FontManager.Current` + `FontCollectionBase.TryAddGlyphTypeface(Stream, out GlyphTypeface)`, lazy native RGBA `WriteableBitmap` upload with dirty-on-unlock and UI-thread-safe release, and `PixelFormats.Bgra8888` headless capture reporting.
- **Visual Tree Lifecycle, RoutedEvent Routing & Pooled DrawingContext (`StylingAndVisualRuntime.cs`, `ControlsRuntime.cs`):** Lazy visual/logical/handler collections; recursive `AttachVisualChild`/`DetachVisualChild` with reparenting-safe `VisualRoot` detachment; `Loaded`/`Unloaded` fixed as `RoutingStrategies.Direct` fired deterministically once via internal hooks; skipped generic `RoutedEventArgs` native auto-subscription for typed routed events (`ScrollChangedEventArgs`, etc.); pooled `[ThreadStatic]` `FerroDrawingContext` with `RoundedRect` radii and zero-alloc `StreamGeometry` UTF-8 dispatch.
- **Virtualizing `ItemsControl`, `ScrollViewer` Re-entrancy Guard & `TextBlock.Inlines` (`ControlsRuntime.cs`):** Cached per-type custom-override reflection; accurate `Panel` `Move`/`Insert`/`Reset`/`Replace`; full virtualized container recycling for `ItemsControl` (`Border` + `StackPanel` + top/bottom spacers + recycle pool + `ContainerFromIndex`); guarded `ScrollViewer.OnNativeScrollChanged` / `NotifyManagedExtentChanged` and idempotent `ItemsControl.ScrollToEndViewport` (`IsTailRealized`) to eliminate re-entrant extent-mutation layout loops when `ScrollChanged` handlers call `ScrollToEnd()`; non-null lazy `TextBlock.Inlines` + live `Run` updates + `TextElement` attached getters/setters; `ClassicDesktopStyleApplicationLifetime.Start` enters `FerroBackendHost.RunDesktopLoop` when non-headless.
- **Binding, XAML & MSBuild fixes (`CollectionsAndDataRuntime.cs`, `XamlLoaderRuntime.cs`, `FerroXamlSourceGenerator.cs`, `FerroUI.DotNet.targets`):** Fixed `FerroMultiBindingExpression` leak and added live `INotifyPropertyChanged` subscriptions; thread-safe `ConcurrentDictionary` XAML type cache with lazy satellite assembly loading (`Avalonia.Themes.Fluent`, `Avalonia.Themes.Simple`, `Avalonia.Controls.ColorPicker`, etc.); read-only `Classes` attribute support (`Flyout.FlyoutPresenterClasses`); `PointsListTypeConverter` returning `Avalonia.Points`; trimmed `clrNs` in Roslyn source generator; surgical `@(_FerroShimAssemblyNames)` replacement in `FerroUI.DotNet.targets`.

### 2.4 Round 2 Deep Audit, Safety Hardening & Performance Pass
- **Rust C ABI Hardening & ABI v4 / Skia v2 (`bindings/dotnet/native/`, `bindings/skia/native/`):**
  - Added `FerroAvaloniaApiTable` v4 `ferro_avalonia_batch_release` (draining up to 64 GC-finalized handles + `TRANSFORM_CACHE` entries per single FFI call), hardened `custom_draw.rs` and `backend.rs` handle/callback lifetimes and re-entrancy guards, and fixed bounds/overflow checks across `ring.rs`.
  - Upgraded `FerroSkiaApiTable` to v2 with 9 native operations (`path_add_rrect_radii`, `path_arc_to`, `path_get_points`, `bitmap_scale_pixels`, `canvas_draw_round_rect_difference`, `canvas_clip_region`, `font_get_glyph_positions`, `typeface_get_style`, `picture_recorder_begin_bbh`), added `FERRO_SKIA_FLAG_REUSE_LAST_PAINT` (`0x4000`) to elide 16-byte inline paint payloads on consecutive draws with identical paint state, fixed 64-bit count overflow/truncation in `ops.rs`, and hardened ring bounds validation and native lifetime checks.
- **Managed Interop & `FerroUI.SkiaSharp` + `Avalonia.Skia` Acceleration:**
  - Switched `FerroNative.WithUtf8<TState, TResult>` to zero-allocation static function pointers across `FerroNative` & `FerroBackendHost`, added UI-thread guards & single 8-byte header writes in `FerroSharedMemory`, fixed `FerroForeignClassBridge` `GCHandle` leaks via `PostRenderCleanup`, fixed `DrawingContext.PushedState.Dispose()` double-dispose, and enforced ring-vs-immediate flush ordering in `FerroDrawingContext`.
  - Hardened `FerroSkiaNative`/`FerroSkiaRing`/`SKObject`/`SKPaint`/`SKCanvas`/`SKBitmap`/`SKFont`/`SKData` for thread-safe `Interlocked` disposal, paint retention/clone/reuse safety, `SKNoDrawCanvas`, shadowed overloads, and `Avalonia.Skia` `SkiaSharpExtensions` + `FerroUI.Avalonia.ApiCompat` resolver deduplication.
- **Control & Framework Completeness (+203 Newly Passing Upstream Tests):**
  - Implemented the complete `TableView` suite (`TableViewRuntime.cs`, 25/25 passing), `CommandBar` dynamic overflow / keyboard navigation / `SimpleTheme` templates + `BringIntoView`, `LayoutTransformControl` & `RelativePanel` exact layout engines (`100%` passing), `Carousel` & `VirtualizingCarouselPanel` + `PageSlide` (`100%` passing), `RangeBase` / `Polyline` / `PolylineGeometry` / `SkewTransform` / `PressedMixin` / `SelectableMixin` (`100%` passing), `ListBox` + `SelectionModel` multi-selection property aliasing (`19/20` passing), `TextDecorations` singletons, `IndexerDescriptor` `~~`/`!!` TwoWay binding operators, separate `_coercedDefaultValues` store in `AvaloniaObject.CoerceValue`, `TopLevel.GetTopLevel` visual-only walk, `Button.Focusable = true`, reparent-safe `Panel.NativeAttachChild`/`NativeDetachChild` (eliminating double-parent Rust panics), `ItemsControl` pre-instantiated `Control` realization without viewport clipping or user-control recycling, and XAML `[AssignBinding]` / `ThemeVariant` / `StyleQuery` / `WindowTransparencyLevel` conversions.

### 2.5 Round 3 Full-Stack Deep Audit, CI-Gate Compliance & Runtime Hardening
- **CI Gate Compliance & `all-linux` `release-unwind` Packaging:**
  - Replaced explicit binding crate paths in root `Cargo.toml` with `"bindings/*/native"` so the `ci.yml:175` upstream-name grep passes with **0 matches** across `src external tests samples native Cargo.toml`.
  - Wired `FERRO_WINDOWING_LINUX_FRAMEBUFFER` to `ferroui_linuxframebuffer` in `bindings/dotnet/native/src/backend.rs`, built and packed with `release-unwind` (`panic=unwind` safe across FFI) and `--features all-linux` (Wayland, X11, LinuxFB, Headless, Skia, Vello, all 5 themes, Inter fonts, ColorPicker, PNG capture), and achieved **0 warnings** under `cargo clippy --no-deps --locked --features all-linux --lib --tests -- -D warnings`.
  - Added Rust panic-safety and `REUSE_LAST_PAINT`-after-skip unit test (`5/5` Rust bridge tests pass), regenerated `FerroCrates.g.cs` (`--crates-only`), suppressed `RS2008` in `FerroXamlSourceGenerator.cs`, and verified `dotnet build -c Release -p:TreatWarningsAsErrors=true` (**0 warnings, 0 errors**).
- **Memory Safety, Rendering, Focus & XAML Hardening:**
  - Fixed `Bitmap(PixelFormat, AlphaFormat, nint, ...)` in `BitmapRuntime.cs` to validate `stride >= minStride` and copy pixels into `_ownedPixels` (eliminating dangling-pointer UAF in `HeadlessRuntime.CaptureRenderedFrame`).
  - Implemented real visual-tree & `ICustomDrawOperation` rendering in `DrawingContextHelper.RenderAsync` (`Avalonia.Skia/Runtime/SkiaRuntime.cs` via `SkiaDirectDrawingContext`).
  - Implemented per-root `TopLevel.FocusManager` via `internal virtual InputElement.GetLocalFocusManager()`.
  - Fixed `<TextBlock><Run .../></TextBlock>`, `<SolidColorBrush>White</SolidColorBrush>`, and literal whitespace preservation on `string`/`object` XAML attributes in `XamlLoaderRuntime.cs`.
- **Controls, Events & Automation (+136 Newly Passing Upstream Tests -> 92.65%):**
  - Fixed missing `: base(routedEvent, ...)` forwarding across 7 `RoutedEventArgs` subclasses (`CancelRoutedEventArgs`, `TappedEventArgs`, `SizeChangedEventArgs`, `TextChangedEventArgs`, `TextChangingEventArgs`, `RefreshRequestedEventArgs`, `PastingFromClipboardEventArgs`).
  - Implemented `DrawerPageRuntime.cs` (`ScreensBase<TKey, TScreen>`, `Page`, `PageNavigationHost`, `DrawerPage`, `ContentPage` safe-area padding, `ToolTip` static attached API, `WindowTransparencyLevel`/`Collection`, `FuncDataTemplate`/`FuncDataTemplate<T>`), `ToggleButton`, `Polygon`, `SplitView` pane bubbling + hit-testing, `Slider` `:horizontal`/`:vertical` pseudo-classes, `PipsPager.SelectedPageIndexProperty` `TwoWay`, `FlexBasis`/`FlexPanel`, `ResourceNodeExtensions.GetResourceObservable`, `TextElement.LetterSpacingProperty` inheritance, `ColorSpectrum` + `ColorSpectrumAutomationPeer`, and `SetCurrentValue` across all automation peers.

### 2.6 Round 4 Performance Optimization, Shared-Memory Batching & API Parity Push (+133 Upstream Tests -> 97.64%)
- **Root-Cause Elimination of Round 1 -> Round 3 TTFF & RSS Regression (`AvaloniaObjectRuntime.cs`, `Avalonia.Controls.g.cs`):**
  - Identified that `AvaloniaObjectRuntime` was stamping ~30,150 redundant local native overrides during inherited property propagation (inflating `wall:10` TTFF from `1,753 ms` -> `3,482 ms` and RSS `338` -> `396 MB`) while FerroUI's Rust `TextElement` already propagates inherited properties natively.
  - Replaced dictionary-scanning inherited propagation with 64-bit `_ownInheritedMask` / `_effectiveInheritedMask` bitmasks + zero-allocation single-child / `ArrayPool` traversal; wired all 8 typography/foreground properties (`FontFamily`, `FontSize`, `FontStyle`, `FontWeight`, `FontStretch`, `FontFeatures`, `Foreground`, `LetterSpacing`) on `TextBlock`, `ContentPresenter`, and `TemplatedControl` directly via `TextElement.*.AddOwner<T>()` for true property identity; negative-cached `-1` in `s_typeIdCache` + `GC.SuppressFinalize(this)` for non-native types; O(1) `AddInheritanceChild` + swap-remove `RemoveInheritanceChild`; lock-free copy-on-write `FerroSubject<T>`.
  - **Measured Impact:** `wall:10` TTFF dropped **3,482.1 -> 1,799.3 ms (-48.3%)** and RSS **396.2 -> 372.0 MB (-24.2 MB)**; `patchwork:10` TTFF dropped **2,010.8 -> 1,278.8 ms (-36.4%)**; `avalonia_textblock_text_utf16` dropped **856.6 -> 552.8 ns (-35%)** and **224 -> 80 B/op (-64% alloc)**.
- **Expanded Shared-Memory Command Ring Batching (`bindings/dotnet/native/src/ring.rs`, `FerroSharedMemory.cs`, `FerroNative.cs`, `ControlsRuntime.cs`):**
  - Added `FERRO_RING_OP_SET_THICKNESS = 33` and `FERRO_RING_OP_SET_CORNER_RADIUS = 34` (with Rust unit tests in `lib.rs`); routed `Clear`, `SetThickness`, `SetCornerRadius`, `Decorator`, and `Panel` through `ActiveBatchRing`; auto-batched `OnAnimFrameTrampoline` with `BeginBatch()`; cached `_buf`/`_cap` and cold-split `ReserveSlow` in both `FerroSharedRing` and `FerroSkiaRing`.
- **`FerroUI.SkiaSharp` Ring Replay & Paint Fast-Path Optimizations (`bindings/skia/native/src/ring.rs`, `FerroSkiaRing.cs`):**
  - Reused `PathBuilder::snapshot()` in `SKOP_DRAW_POLYLINE` (eliminating per-polyline buffer detach/realloc), removed duplicate `resolve_paint` in `SKOP_DRAW_TEXT_UTF8`, and added a 1-field color-only fast path in Rust paint diff-patching (`PaintMutate_DrawLine_20k` improved to **1.61× faster** than Official `SkiaSharp`; `DrawRoundRect_5k` **1.75×**; `TransformStack_5k` **1.68×**).
- **High-Leverage API Parity Push (+133 Newly Passing Upstream Tests -> 97.64%, 0 Regressions, 100.00% `ApiCompat`):**
  - **TreeView, Automation, Templates & Controls:** Added `TreeViewRuntime.cs`, `MiscControlsParityRuntime.cs` (`RadioButton` groups, `ReversibleStackPanel`, `NativeMenuItem` command `CanExecute`, `WaylandProperties`, `InputPaneAwareDecorator`, `InputPaneBase`, `AncestorFinder`, `PlatformScreen`, `ManagedPopupPositioner`), `SimpleTheme`/`FluentTheme` templates (`TreeView`, `TreeViewItem`, `PipsPager`, `ContentPage`), `NativeMenuBarAutomationPeer` + 11 automation peer fixes, `BringIntoView`, `ILogical.LogicalChildren`, `Margin`/`Padding`/`BorderThickness` NaN/Infinity validation, `Rectangle`/`Ellipse` geometry rebuild on arrange, `DockPanel.DockProperty` invalidation, `FlexPanel` cached `_measuredLines` + `Layoutable.Arrange` `_isArrangeValid` ordering, `HeaderedItemsControl` `Header` logical child, `ColorSpectrum` bidirectional HSV/RGB sync, `Application` `DataContext`/`Name`/`DesktopApplicationExtensions` (in `Avalonia.Controls`), `TopLevel(impl)` embedded visual-root attachment (preserving `WindowBase` `Show()` lifecycle), and `Control.DataTemplates` + `ContentPresenter` template-before-control & deferred unrooted updates.
  - **Selection, Scrolling, Input & XAML:** Completed `SelectionModel<T>` & `SelectingItemsControl` (`SelectedIndex`/`_anchorIndex`/`SelectRange`/`Replace`/`OnSourceReset`/`SelectedValueBinding`/`AlwaysSelected`), `ScrollContentPresenter` `ILogicalScrollable` + `ScrollViewer` offset sync, `ContextRequestedEventArgs` + `ScrollBar` Touch/Pen & `ScrollToHome`/`ScrollToEnd`, `ItemsPresenter` `LogicalChildren`, `TabStrip` `AlwaysSelected`, `ItemCollection` source binding, `FerroBindingExpression` `DoNothing`/`UnsetValue`/`FallbackValue`/non-`StyledElement` `DataContext`, `ToolTip`/`FlyoutBase` `TemplatedParent`, `TemplateContent.Load<T>`, and `XamlLoaderRuntime.cs` (value-type text content, early child attach after `BeginInit`, generic `[TemplateContent]`, `IAddChild<T>` preference, inline generic markup extension & `x:TypeArguments`/`x:DataType` pre-scan).
  - **New Regression Coverage:** Added Rust opcodes `33`/`34` test (`5/5`), `FerroUI.SkiaSharp.Tests` Test #15 (`15/15`), and `FerroUI.Avalonia.Tests` Test #22 (`22/22`).


---

## 3. 100.00% Binary & API Compatibility Audit (`FerroUI.Avalonia.ApiCompat`)

Re-verified after all fixes (including all upstream test runtime additions) in Release against the official packages `12.2.1` on **both `lib/net11.0/` and `ref/net11.0/`**:

- **Assemblies Checked:** `29 / 29`
- **Strong-Name & Version Identity (`Name` + `AssemblyVersion` + `PublicKeyToken`):** `87 / 87 (100.00%)`
- **Public & Protected Types Matched:** `1,806 / 1,806 (100.00%)`
- **Public & Protected Members Matched:** `14,785 / 14,785 (100.00%)`
- **Compatibility Issues:** `0` (`lib/` = `0`, `ref/` = `0`)

| Assembly | Version | PublicKeyToken | Types | Members | Issues |
|---|---|---|---:|---:|---:|
| `Avalonia` | `12.2.1.0` | `c8d484a7012f9a8b` | 0 / 0 | 0 / 0 | 0 |
| `Avalonia.Base` | `12.2.1.0` | `c8d484a7012f9a8b` | 951 / 951 | 6,799 / 6,799 | 0 |
| `Avalonia.Controls` | `12.2.1.0` | `c8d484a7012f9a8b` | 540 / 540 | 5,361 / 5,361 | 0 |
| `Avalonia.Controls.ColorPicker` | `12.2.1.0` | `c8d484a7012f9a8b` | 32 / 32 | 717 / 717 | 0 |
| `Avalonia.OpenGL` | `12.2.1.0` | `c8d484a7012f9a8b` | 49 / 49 | 565 / 565 | 0 |
| `Avalonia.Remote.Protocol` | `12.2.1.0` | `7ecde292c616a9f3` | 36 / 36 | 500 / 500 | 0 |
| `Avalonia.Markup.Xaml` | `12.2.1.0` | `c8d484a7012f9a8b` | 53 / 53 | 206 / 206 | 0 |
| `Avalonia.LinuxFramebuffer` | `12.2.1.0` | `c8d484a7012f9a8b` | 23 / 23 | 112 / 112 | 0 |
| `Avalonia.Vulkan` | `12.2.1.0` | `c8d484a7012f9a8b` | 20 / 20 | 87 / 87 | 0 |
| `Avalonia.Dialogs` | `12.2.1.0` | `c8d484a7012f9a8b` | 14 / 14 | 82 / 82 | 0 |
| `Avalonia.Skia` | `12.2.1.0` | `c8d484a7012f9a8b` | 15 / 15 | 60 / 60 | 0 |
| `Avalonia.Headless` | `12.2.1.0` | `c8d484a7012f9a8b` | 9 / 9 | 41 / 41 | 0 |
| `Avalonia.Win32` | `12.2.1.0` | `c8d484a7012f9a8b` | 13 / 13 | 41 / 41 | 0 |
| `Avalonia.Themes.Fluent` | `12.2.1.0` | `c8d484a7012f9a8b` | 3 / 3 | 40 / 40 | 0 |
| `Avalonia.X11` | `12.2.1.0` | `c8d484a7012f9a8b` | 5 / 5 | 36 / 36 | 0 |
| `Avalonia.Wayland` | `12.2.1.0` | `c8d484a7012f9a8b` | 8 / 8 | 33 / 33 | 0 |
| `Avalonia.DesignerSupport` | `0.7.0.0` | `c8d484a7012f9a8b` | 7 / 7 | 32 / 32 | 0 |
| `Avalonia.Metal` | `12.2.1.0` | `c8d484a7012f9a8b` | 7 / 7 | 21 / 21 | 0 |
| `Avalonia.Browser` | `12.2.1.0` | `c8d484a7012f9a8b` | 6 / 6 | 20 / 20 | 0 |
| `Avalonia.Native` | `12.2.1.0` | `c8d484a7012f9a8b` | 4 / 4 | 15 / 15 | 0 |
| `Avalonia.MicroCom` | `12.2.1.0` | `c8d484a7012f9a8b` | 1 / 1 | 7 / 7 | 0 |
| `Avalonia.HarfBuzz` | `12.2.1.0` | `c8d484a7012f9a8b` | 2 / 2 | 4 / 4 | 0 |
| `Avalonia.Fonts.Inter` | `12.2.1.0` | `c8d484a7012f9a8b` | 2 / 2 | 2 / 2 | 0 |
| `Avalonia.Markup` | `12.2.1.0` | `c8d484a7012f9a8b` | 4 / 4 | 2 / 2 | 0 |
| `Avalonia.Desktop` | `12.2.1.0` | `c8d484a7012f9a8b` | 1 / 1 | 1 / 1 | 0 |
| `Avalonia.Themes.Simple` | `12.2.1.0` | `c8d484a7012f9a8b` | 1 / 1 | 1 / 1 | 0 |
| `Avalonia.FreeDesktop` / `.AtSpi` / `Avalonia.Win32.Automation` | `12.2.1.0` | `c8d484a7012f9a8b` | 0 / 0 | 0 / 0 | 0 |
| **TOTAL (29 assemblies)** | **87 / 87** | **100.00%** | **1,806 / 1,806** | **14,785 / 14,785** | **0** |

---

## 4. Bait-and-Switch NuGet Packages (`12.2.1-ferroui.1` & `3.119.4-ferroui.1`)

Built reproducibly via `scripts/pack_dotnet_packages.sh` (which also packs `FerroUI.SkiaSharp.*`) and verified end-to-end from a clean isolated NuGet cache with **zero upstream `libSkiaSharp.so`** across all 13 `.nupkg` archives:

| Package | Size | Contents / Bait-and-Switch Role |
|---|---:|---|
| `FerroUI.DotNet.12.2.1-ferroui.1.nupkg` | 3.4 MB | `ref/net11.0/` bait + `lib/net11.0/` + `runtimes/{linux-x64,win-x64,osx-arm64}/lib/net11.0/` switch + `analyzers/dotnet/cs/FerroUI.Avalonia.Generators.dll` + `build/` & `buildTransitive/` MSBuild targets |
| `FerroUI.DotNet.Native.linux-x64.12.2.1-ferroui.1.nupkg` | 31 MB | `runtimes/linux-x64/native/libferroui_avalonia.so` (stripped `release-unwind`, `--features all-linux`: unified Skia + Vello + Wayland + X11 + LinuxFB + Headless + HarfBuzz + all 5 themes Fluent/Simple/WinUI/Material/MacOS + Inter + ColorPicker + PNG capture; optional `.a` for NativeAOT via `FERRO_INCLUDE_STATIC_LIB=1`) |
| `FerroUI.DotNet.Desktop.12.2.1-ferroui.1.nupkg` | 292 KB | `Avalonia.Desktop`, `Win32`, `Win32.Automation`, `X11`, `Wayland`, `Native`, `FreeDesktop`, `FreeDesktop.AtSpi`, `Skia`, `HarfBuzz` (bait + switch; depends directly on `FerroUI.SkiaSharp`) |
| `FerroUI.DotNet.Crates.12.2.1-ferroui.1.nupkg` | 212 KB | Typed catalog & runtime access to **all 184 FerroUI crates** (`11,391` public types, `29,969` public functions) |
| `FerroUI.DotNet.Controls.ColorPicker.12.2.1-ferroui.1.nupkg` | 92 KB | `Avalonia.Controls.ColorPicker` (bait + switch) |
| `FerroUI.DotNet.Headless.12.2.1-ferroui.1.nupkg` | 56 KB | `Avalonia.Headless` zero-copy framebuffer & input simulation |
| `FerroUI.DotNet.Themes.Fluent.12.2.1-ferroui.1.nupkg` | 39 KB | `Avalonia.Themes.Fluent` (bait + switch, including `ContentPage` theme) |
| `FerroUI.DotNet.Themes.Simple.12.2.1-ferroui.1.nupkg` | 31 KB | `Avalonia.Themes.Simple` (bait + switch, including `CommandBar`, `TreeView`, `PipsPager`, `ContentPage` themes) |
| `FerroUI.DotNet.Backends.12.2.1-ferroui.1.nupkg` | 24 KB | `Avalonia.LinuxFramebuffer`, `Avalonia.Browser`, plus FerroUI backend selection extensions (12 windowing + 13 rendering backends) |
| `FerroUI.DotNet.Fonts.Inter.12.2.1-ferroui.1.nupkg` | 18 KB | `Avalonia.Fonts.Inter` (bait + switch) |
| `FerroUI.DotNet.Themes.Extras.12.2.1-ferroui.1.nupkg` | 14 KB | `WinUITheme`, `MaterialTheme`, `MacOSTheme` extensions |
| `FerroUI.SkiaSharp.3.119.4-ferroui.1.nupkg` | 499 KB | `SkiaSharp` v3.119.0.0 (`PKT=0738eb9f132ed756`) bait + switch + `FerroUI.SkiaSharp.Interop` + `buildTransitive` stripping upstream `SkiaSharp` / `SkiaSharp.NativeAssets.*` |
| `FerroUI.SkiaSharp.Native.linux-x64.3.119.4-ferroui.1.nupkg` | 1.8 MB | Stripped `release-unwind` `runtimes/linux-x64/native/libferroui_skia_capi.so` (zero upstream `libSkiaSharp.so`) |

> **Publish Cleanliness Gate (Verified Round 4):** Tested an isolated consumer project referencing `FerroUI.DotNet.Desktop`, `FerroUI.DotNet.Headless`, and `FerroUI.SkiaSharp` alongside explicit upstream `SkiaSharp 3.119.0`, `SkiaSharp.NativeAssets.Linux.NoDependencies 3.119.0`, and the official packages `12.2.1`. Across `dotnet build -c Release`, portable `dotnet publish -c Release`, and `dotnet publish -c Release -r linux-x64 --no-self-contained`, **zero `libSkiaSharp.so`** leaked into build or publish outputs, and both `SkiaSharp.dll` and `Avalonia.Controls.dll` resolved exclusively to the FerroUI shims.

---

## 5. End-to-End Validation & FerroUI Quality Gates

### 5.1 Core Integration & Regression Suite (`bindings/dotnet/tests/FerroUI.Avalonia.Tests`)
- **Result:** **22 passed, 0 failed** (Release, `.NET 11.0.1` against `target/release-unwind/libferroui_avalonia.so`)
- Tests `01..15` cover the versioned C ABI table, shared-memory signals, command ring batching, retained frame commits, `FerroDispatcher`, primitives/brushes, property precedence/coercion, bindings/TwoWay, resources/Light+Dark, native handle sync, custom foreign controls, runtime XAML loader, headless zero-copy framebuffer capture, all 12 windowing / 13 rendering backends & 5 themes, and all 184 FerroUI crates.
- Regression tests `16..22` verify authentic defaults, inheritance, null brush clearing, visual tree attach/detach + single `LoadedEvent` + non-detaching `Panel.Move`/`Insert`/`Clear`, `RoundedRect` + live `TransformGroup` + `LinearGradientBrush` + `BoxShadow` + `StreamGeometry` + `WriteableBitmap` + `Bgra8888` headless capture, virtualizing `ItemsControl` + `ScrollViewer` streaming appends, `TextBlock.Inlines`/`Run`/`TextElement` + live `MultiBinding` INPC, Round 3 regressions (`BatchRelease` ABI, `Control.Focus()` + `TopLevel.FocusManager`, `Popup.SetValue(IsOpenProperty)`, `RotateTransform` `CenterX`/`CenterY`, `EditorCrates`/`DiagnosticsCrates`/`DockCrates`, `EventRoute` `Direct`-vs-`Bubble` isolation, typed `Changed`, `Bitmap` pixel copy safety, XAML `<TextBlock><Run .../></TextBlock>`, and all 5 `all-linux` themes returning `FERRO_OK`), and Round 4 regressions (batched `FERRO_RING_OP_SET_THICKNESS`/`SET_CORNER_RADIUS`/`Clear`, 64-bit bitmask inheritance + true `TextElement.*.AddOwner<T>()` typography propagation without local native stamping, `DesktopApplicationExtensions`, `ManagedPopupPositioner`, `SelectionModel` anchor preservation, and `TreeView` + `ContentPresenter` template precedence).

### 5.2 True Binary Drop-In Compatibility Proof (`bindings/dotnet/tests/FerroUI.Avalonia.BinaryCompatTest`)
- `UpstreamPlugin.dll` compiled **strictly against the official packages `12.2.1`** (`Avalonia.Controls v12.2.1.0, PublicKeyToken=c8d484a7012f9a8b`).
- `DropInHost` restored **only packed Round 4 `FerroUI.DotNet.*` NuGet packages** from a clean isolated NuGet cache and executed the **unmodified `UpstreamPlugin.dll`** directly on FerroUI:
  - Native handles: `Window`, `Button`, `CustomBadge` backed directly by `libferroui_avalonia.so`.
  - Click dispatch + live `INotifyPropertyChanged` updated `'Clicked inside FerroUI Runtime!' (Progress=100%)`.
  - Headless Vello rendered `640×420` (`268,625` lit pixels) with `CustomBadge.Rendered=True`.
  - **Result: PASSED with 0 recompilation of `UpstreamPlugin.dll` and zero `libSkiaSharp.so`.**

### 5.3 ControlCatalog Validation (`bindings/dotnet/samples/ControlCatalog`)
- Restored strictly from packed Round 4 `FerroUI.DotNet.*` NuGet packages in a clean isolated NuGet cache on `.NET 11.0.1` (**0 `libSkiaSharp.so`**).
- Executed `ControlCatalog --validate-headless`: **23 / 23 checks PASSED, 0 failures**, including 6 pixel-verified non-blank Vello renders across all 5 FerroUI themes (`MainWindow Fluent Light`, `Fluent Dark`, `Simple Light`, `WinUI`, `Material`, `MacOS`).

### 5.4 All 17 FerroUI Repository & CI Gates (`.github/workflows/ci.yml` + `capi.yml`)

| Gate Command | Result |
|---|---|
| `ci.yml:175` upstream-name grep (`src external tests samples native Cargo.toml`) | **PASS** — **0 matches** (`Cargo.toml` uses `"bindings/*/native"` glob) |
| Merge conflict marker check (`git grep`) | **PASS** — **0 matches** |
| `git diff --exit-code origin/main -- src/FerroUI.CApi/` | **PASS** — **`+0 B`**, untouched |
| `git -C third_party/Avalonia status --porcelain` | **PASS** — **clean** (`f82550b`, 0 modified/untracked files) |
| `python3 scripts/release/capi_conventions.py` | **PASS** — 754 functions in 1 header, 264 in model, 373 in hand-written core, **0 problems** |
| `python3 scripts/release/capi_abi_check.py --git origin/main` | **PASS** — ABI `1 -> 1`: **0 additions, 0 breaks** |
| `python3 scripts/capi/size_gate.py roots` / `optional` / `deps` | **PASS** — **0 problems** across all 3 gates (`+0 B` to core `ferroui-capi`) |
| `python3 scripts/generate_ferroui_crate_catalog.py --check` | **PASS** — up to date (`184` crates, `11,391` public types, `29,969` public functions) |
| `python3 scripts/conventions/private-references.py` | **PASS** — **no private references** |
| `python3 scripts/conventions/size-rules.py --check --duplicates` | **PASS** — **0 violations** |
| `python3 scripts/idioms/inventory.py --check` | **PASS** — no new `.NET`-shaped declarations (168 in baseline) |
| `python3 scripts/release/skia_bindings_archive.py --check` | **PASS** — `skia-bindings 0.153.3` consistent |
| `python3 scripts/android/convert-thread-locals.py --check` | **PASS** — no `thread_local!` outside allow-list |
| `src/FerroUI.Designer.Language/generate_schema.py --check` + all 12 codegen `--check` scripts + `check_assets.py` + `pdfium/apply_patch.py --verify` | **PASS** — all up to date (`composition`, `view_builders`, `api_model`, `osprey`, `cpp`, `go`, `dart`, `csharp`, `python`, `swift`, `zig`, `theme_keys`) |
| `cargo clippy --no-deps --locked -p ferroui-skia-capi -p ferroui-avalonia-native --features all-linux --lib --tests -- -D warnings` | **PASS** — **0 warnings** |
| `cargo test --locked -p ferroui-skia-capi -p ferroui-avalonia-native --lib` & `-p ferroui-controls --lib` | **PASS** — **5 / 5** C ABI bridge tests + **6,363 passed, 0 failed, 1 ignored** core controls |
| `dotnet build bindings/dotnet/FerroUI.Avalonia.slnx -c Release -p:TreatWarningsAsErrors=true` | **PASS** — all 38 projects, **0 Warning(s), 0 Error(s)** |
| `FerroUI.Avalonia.ApiCompat` (extracted packed Round 4 `.nupkg` `lib/` & `ref/`, all 30 assemblies) | **PASS** — **30 / 30 assemblies (29 `Avalonia.*` + `SkiaSharp`), 100.00%, 0 issues** |

---

## 6. Upstream `12.2.1` Submodule & Source-Linked Unit Tests

### 6.1 Submodule Setup & Zero-Modification Guarantee
- **Submodule:** `third_party/Avalonia` pinned to the upstream release tag `12.2.1` (commit `f82550b`), configured in `.gitmodules` with `shallow = true` and `update = none` so normal clones and CI runs avoid fetching the upstream repository unless explicitly initialized.
- **Zero-Modification Guarantee:** `git -C third_party/Avalonia status` is completely clean (**0 modified files, 0 untracked files**). All upstream unit tests are compiled directly via MSBuild `<Compile Include="../../../../../third_party/Avalonia/tests/..." />` source linking against `FerroUI.DotNet`'s managed shim and native FerroUI C ABI runtime (`libferroui_avalonia.so`) with **zero copies** and **zero weakened assertions**.
- **Shared Test Harness:** `bindings/dotnet/tests/UpstreamAvalonia/FerroUI.Avalonia.UpstreamTests.Harness` provides `UnitTestApplication`, `TestServices`, `ScopedTestBase`, `TestRoot`, and headless session helpers backed by `FerroUI.DotNet`.

### 6.2 Final Verified Results Across All 5 Source-Linked Suites (Round 4)

The results after round 8, with the reason for each failing test, are in section 14.

Executed in Release on `.NET 11.0.1` (`xUnit.net v3 In-Process Runner v3.2.2`, `release-unwind` + `--features all-linux` `libferroui_avalonia.so`):

| Upstream Test Project (`bindings/dotnet/tests/UpstreamAvalonia/`) | Upstream Files Linked | Wave 0 Baseline | Round 1 | Round 2 | Round 3 | **Round 4 Final** | Failed | Skipped | Errors | Pass Rate |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `FerroUI.Avalonia.Headless.UpstreamTests` | **13 / 13** (100%) | 65 / 85 (76.5%) | 85 / 85 | 85 / 85 | 85 / 85 | **85 / 85** | **0** | 1 | **0** | **100.00%** |
| `FerroUI.Avalonia.ThemesAndExtras.UpstreamTests` | **8 / 28** (28.6%) | 0 / 25 (0.0%) | 25 / 25 | 25 / 25 | 25 / 25 | **25 / 25** | **0** | 0 | **0** | **100.00%** |
| `FerroUI.Avalonia.Base.UpstreamTests` | **97 / 312** (31.1%) | 280 / 980 (28.6%) | 979 / 980 | 979 / 980 | 979 / 980 | **979 / 980** | **1**\* | 0 | **0** | **99.90%** |
| `FerroUI.Avalonia.Markup.UpstreamTests` | **52 / 89** (58.4%) | 59 / 296 (19.9%) | 262 / 296 | 269 / 296 | 275 / 296 | **291 / 296** | **5** | 0 | **0** | **98.31%** |
| `FerroUI.Avalonia.Controls.UpstreamTests` | **90 / 178** (50.6%) | 361 / 1,282 (28.2%) | 782 / 1,282 | 978 / 1,282 | 1,108 / 1,282 | **1,225 / 1,282** | **57** | 0 | **0** | **95.55%** |
| **TOTAL (All 5 Suites)** | **260 / 620** (41.9%) | **765 / 2,668** (28.7%) | **2,133 / 2,668** (80.0%) | **2,336 / 2,668** (87.56%) | **2,472 / 2,668** (92.65%) | **2,605 / 2,668** | **63** | **1** | **0** | **97.64%** |

> \* The sole remaining failure in `Avalonia.Base.UnitTests` (`979 / 980`) is `MathUtilitiesTests.Two_Equivalent_Double_Values_Are_Close` line 39 (`Assert.Equal(42.42, Math.Round(_calculatedAnyValue, 14))`), which tests `.NET` JIT `Math.Round` floating-point behavior on `.NET 11.0.1`, while `MathUtilities.AreClose` itself passes on line 38. Zero layout, styling, binding, `ScrollViewer`, `EffectiveViewport`, geometry, animation, pointer, or tree failures remain in `Base`.

### 6.3 Fix Wave Progression (+1,840 Newly Passing Upstream Tests Overall, +133 in Round 4)
- **Baseline (Wave 0):** `765 / 2,668` passing (`28.7%`): `Headless` 65/85, `ThemesAndExtras` 0/25, `Base` 280/980, `Markup` 59/296, `Controls` 361/1,282.
- **Waves 1–3 (`Avalonia.Base` & `Avalonia.Headless` Core):** Implemented full managed layout engine (`Layoutable`, `LayoutHelper`, `LayoutInformation`, `FerroLayoutManager`, `EffectiveViewportChanged`), styling/selector engine (`Styles`, `ControlTheme`, `ThemeVariant`, `StyleActivator`, `:pseudo-class` matching), binding/converter/data-validation runtime, geometry/path markup parser, animations/easing/keyframes, pointer/gesture/focus/keyboard input routing, visual/logical tree lifecycle, and `Headless` input/capture/windowing hooks. `Headless` reached **85/85 (100%)** and `Base` climbed `280 → 975 / 980`.
- **Wave 4 (`Avalonia.Markup.Xaml` & `Avalonia.Themes.Fluent`):** Implemented `AvaloniaRuntimeXamlLoader` resource dictionaries, `StaticResource`/`DynamicResource`/`TemplateBinding`/`RelativeSource`/`CompiledBinding`/`MultiBinding`, `ControlTheme` & `Style` parsing, `PointsListTypeConverter`, `AvaloniaPropertyTypeConverter`, `x:Type`/`x:Static`/`x:Array`, `FluentColorPaletteResources` (`ColorPaletteResources`), and theme/leak lifecycle. `Markup` climbed `59 → 258 / 296` and `ThemesAndExtras` climbed `0 → 19 / 25`.
- **Waves 5–6 (Rust Fixes + `Avalonia.Controls` Runtime):**
  - **Rust `src/FerroUI.Controls/relative_panel.rs`:** Guarded infinite available width/height subtraction (`∞ - node.left - node.right`) against `NaN` propagation during unconstrained measure passes.
  - **Rust `src/FerroUI.Controls/flex_panel/flex_panel.rs`:** Fixed `FlexPanel::arrange_override` out-of-bounds slice panic when children change between `measure` and `arrange` by refreshing stale line ranges and bounds-checking slice indices — eliminating all Rust panics across all 2,668 upstream tests.
  - **Managed Controls & Templates (`ScrollAndTemplatesRuntime.cs`, `PanelsAndControlsRuntime.cs`, `SelectionModelRuntime.cs`, `AutomationPeersRuntime.cs`, `ScrollBarAndFlyoutRuntime.cs`, `ItemsPresenterRuntime.cs`):** Added `static readonly` cached default templates (`ContentControl`, `ScrollViewer`, `Button`, `NumericUpDown`, `ButtonSpinner`, `CommandBar`), `Grid`, `DockPanel`, `WrapPanel`, `UniformGrid`, `FlexPanel`, `RelativePanel`, `LayoutTransformControl`, `SplitView`, `PipsPager`, `Design`, `SelectionModel<T>` + `SelectingItemsControl` + `ListBox` + `ItemsPresenter`, `Track` + `ScrollBar`, `FlyoutBase`/`PopupFlyoutBase`, and 40+ `AutomationPeer` classes + `ColorPicker` automation peers. `ThemesAndExtras` reached **25/25 (100%)** and `Base` reached **979/980 (99.90%)**.
- **Waves 7–8 (Layout Root, Geometry, Shapes, NumericUpDown, DataValidation & XAML Satellite Loading):**
  - Implemented `ILayoutRoot` on `TopLevel` + reparenting-safe `VisualRoot` detachment + `SizeToContent` root arrange handling in `FerroLayoutManager` (fixing `FullLayoutTests.Grandchild_Size_Changed`).
  - Implemented `ContentPresenter` `HorizontalContentAlignment`/`VerticalContentAlignment` (**`ContentPresenterTests_Layout` 100% green**), `WrapPanelItemsAlignment` (`Justify`/`Stretch`/`StretchAll`/`Center`/`End`) + layout rounding (**`WrapPanelTests` 100% green**), `Geometry.Bounds`/`Clone()`/`AffectsGeometry` + `Shape`/`Path`/`Rectangle`/`Ellipse`/`Line` (**`PathTests` 17/17 = 100% green**), `NumericUpDown` spin/formatting/`TabIndex` + `DataValidationErrors` (**`NumericUpDownTests` 16/16 = 100% green**), `ScrollBar` default `Orientation.Vertical` + `:vertical`/`:horizontal` pseudo-classes + keyboard scrolling, `PointsListTypeConverter` returning `Avalonia.Points`, read-only `Classes` attribute support (`Flyout.FlyoutPresenterClasses`), and lazy satellite assembly resolution in `FerroXamlEngine.FindTypeByShortName`.
- **Wave 9 — Round 2 High-Leverage Control & Runtime Fixes (+203 Newly Passing Tests, `2,133 → 2,336 / 2,668`):**
  - Implemented the faithful `RangeBase` (+ `!IsInitialized` coercion guard, `AvaloniaObject._coercedDefaultValues`, TwoWay VM-coercion writeback, `IndexerDescriptor` `~~`/`!!` operators -> **`RangeBaseTests` 100% green**), `Polyline`/`PolylineGeometry` (**`PolylineTests` 100% green**), `PressedMixin`/`SelectableMixin` (**`PressedMixinTests` 100% green**), `Carousel`/`VirtualizingCarouselPanel`/`PageSlide` (**`CarouselTests` & `VirtualizingCarouselPanelTests` 100% green**), `LayoutTransformControl` + `SkewTransform` (**`LayoutTransformControlTests` 100% green**), `RelativePanel` dependency-graph measure/arrange (**`RelativePanelTests` 100% green**), complete `TableView` control family (**`TableViewTests` 25/25 = 100% green**), `CommandBar` dynamic overflow + keyboard navigation + `SimpleTheme` templates + `BringIntoView` + reparent-safe `Panel.NativeAttachChild`/`NativeDetachChild` (**166/173**, plus `ThemesAndExtras` **25/25 = 100%**), `ListBox`/`SelectionModel` multi-selection property aliasing (**19/20**), `Button.Focusable = true`, `TopLevel.GetTopLevel` visual-only walk (`Headless` **85/85 = 100%**), `ItemsControl` full realization for pre-instantiated `Control` collections, `TextDecorations` singletons, and XAML `[AssignBinding]`/`ThemeVariant`/`StyleQuery`/`WindowTransparencyLevel` conversions (`Markup` **269/296 = 90.9%**).
- **Wave 10 — Round 3 Deep Audit & High-Leverage Control/Event Fixes (+136 Newly Passing Tests, `2,336 → 2,472 / 2,668 = 92.65%`):**
  - Implemented `DrawerPageRuntime.cs` (`ScreensBase<TKey, TScreen>`, `Page`, `PageNavigationHost`, `DrawerPage`, `ContentPage` safe-area padding, `ToolTip` 26 static attached methods, `WindowTransparencyLevel` & `WindowTransparencyLevelCollection`, `FuncDataTemplate` & `FuncDataTemplate<T>`), `ToggleButton` (`TwoWay` `IsChecked`, `:checked`/`:unchecked`/`:indeterminate`, `Toggle()`, `IsCheckedChanged`), `Polygon` + `Points` collection invalidation, `FlexBasis` relative fraction + `FlexPanel` `GreaterThanOrClose` wrapping, `ResourceNodeExtensions.GetResourceObservable` + `VisualChildren` resource propagation, `TextElement.LetterSpacingProperty` inheritance via `AddOwner`, `ColorSpectrum` default `White` + `ColorSpectrumAutomationPeer`, `SetCurrentValue` + password masking + tree-order selection across all automation peers, `PipsPager.SelectedPageIndexProperty` `TwoWay`, `SplitView` pane bubbling + pointer hit-testing, `Slider` `:horizontal`/`:vertical` pseudo-classes, `<TextBlock><Run .../></TextBlock>` + `<SolidColorBrush>White</SolidColorBrush>` + literal whitespace preservation in `XamlLoaderRuntime.cs`, and fixed base `: base(routedEvent, ...)` forwarding across 7 `RoutedEventArgs` subclasses (`CancelRoutedEventArgs`, `TappedEventArgs`, `SizeChangedEventArgs`, `TextChangedEventArgs`, `TextChangingEventArgs`, `RefreshRequestedEventArgs`, `PastingFromClipboardEventArgs`).
- **Wave 11 — Round 4 API Parity & Runtime Architecture Push (+133 Newly Passing Tests, `2,472 → 2,605 / 2,668 = 97.64%`, 0 Regressions):**
  - Implemented `TreeViewRuntime.cs`, `MiscControlsParityRuntime.cs` (`RadioButton` groups, `ReversibleStackPanel`, `NativeMenuItem`, `WaylandProperties`, `InputPaneAwareDecorator`, `InputPaneBase`, `AncestorFinder`, `PlatformScreen`, `ManagedPopupPositioner`), `SimpleTheme`/`FluentTheme` templates (`TreeView`, `TreeViewItem`, `PipsPager`, `ContentPage`), `NativeMenuBarAutomationPeer` + 11 automation peer fixes, `ILogical.LogicalChildren`, `SelectionModel<T>` & `SelectingItemsControl` full semantics (`_anchorIndex`, `SelectRange`, `Replace`, `OnSourceReset`, `SelectedValueBinding`, `AlwaysSelected`), `ScrollContentPresenter` `ILogicalScrollable` + `ScrollViewer` offset sync, `ContextRequestedEventArgs` + `ScrollBar` Touch/Pen & `ScrollToHome`/`ScrollToEnd`, `ItemsPresenter` `LogicalChildren`, `Control.DataTemplates` + `ContentPresenter` template-before-control & deferred unrooted updates, `HeaderedItemsControl` `Header` logical child, `FlexPanel` cached `_measuredLines` + `Layoutable.Arrange` `_isArrangeValid` ordering, `ColorSpectrum` bidirectional HSV/RGB sync, `Application.DataContext`/`Name`/`DesktopApplicationExtensions`, `TopLevel(impl)` embedded visual-root attachment, `TextElement.*.AddOwner<T>()` shared typography identity across `TextBlock`/`ContentPresenter`/`TemplatedControl`, `ItemCollection`, `FerroBindingExpression` (`DoNothing`/`UnsetValue`/`FallbackValue`/non-`StyledElement` `DataContext`), `ToolTip`/`FlyoutBase` `TemplatedParent`, `TemplateContent.Load<T>`, and `XamlLoaderRuntime.cs` (value-type text, early child attach after `BeginInit`, generic `[TemplateContent]`, `IAddChild<T>`, inline generic markup extensions & `x:TypeArguments`/`x:DataType`). `Markup` climbed to **291 / 296 (98.31%)** and `Controls` climbed to **1,225 / 1,282 (95.55%)**, while preserving **100.00% `ApiCompat` (`0` issues)** across all 30 packed assemblies (`lib/` and `ref/`).

### 6.4 Transparent Exclusion Inventory (`360 / 620` Files & Non-Linked Upstream Directories)
To avoid weakening any upstream assertions while keeping suites focused on public/portable behavior executable on `FerroUI.DotNet`:
- **Excluded files within the 5 linked test directories (360 files):**
  - `Avalonia.Base.UnitTests` (215 excluded): Skia/Direct2D pixel-level text-shaping/glyph-run/bitmap rendering tests, Win32/X11/macOS platform-interop tests, and tests referencing non-public internal types (e.g., internal `Compositor`, `ImmediateDrawingContext`, `RenderData`, `TextShaper` internals).
  - `Avalonia.Controls.UnitTests` (88 excluded): Internal-only control presenter/virtualizer/drag-drop/native-menu/platform-dialog implementation tests depending on non-public internals or native OS handles.
  - `Avalonia.Markup.UnitTests` + `Avalonia.Markup.Xaml.UnitTests` (37 excluded): Upstream XamlX IL-compiler / MSBuild pre-compiled XAML tests and internal XamlX AST/transformer tests.
  - `Avalonia.Themes.UnitTests` + `Avalonia.LeakTests` (20 excluded): Tests requiring compiled upstream Fluent/Simple AXAML theme bundles or internal visual/renderer leak trackers.
- **Unlinked upstream test directories in `third_party/Avalonia/tests/`:** Platform-specific (`Avalonia.IntegrationTests.Win32`, `Avalonia.Wayland.UnitTests`), Skia/WPF pixel-diff suites (`Avalonia.RenderTests`, `Avalonia.RenderTests.WpfCompare`, `Avalonia.Skia.RenderTests`, `Avalonia.Skia.UnitTests`, `Avalonia.UnitTests.WpfCompare`), Roslyn/XamlX compiler & build tests (`Avalonia.Analyzers.Tests`, `Avalonia.Generators.Tests`, `Avalonia.DesignerSupport.Tests`, `BuildTests`), and NUnit/XUnit runner matrix duplicates (`Avalonia.Headless.{NUnit,XUnit}.*`).

---

## 7. Head-to-Head Benchmarks (Official Packages 12.2.1 vs FerroUI.DotNet)

### 7.1 Methodology & Visual Parity Verification
- **Benchmark Source:** the application of the public comparison benchmark (`benchmarks/comparison`). **Zero source lines modified** — the exact same 10 C# files compile identically against both:
  1. **Official packages (`official`)**: Official NuGet `Avalonia.Desktop 12.2.1` + `Avalonia.Themes.Fluent 12.2.1` on `.NET 11.0.1` (`Release`).
  2. **FerroUI.DotNet Shim Skia (`ferroui-shim-skia`)**: Packed `FerroUI.DotNet.Desktop 12.2.1-ferroui.1` + `FerroUI.DotNet.Themes.Fluent 12.2.1-ferroui.1` on `.NET 11.0.1` (`Release`), `FERROUI_WINDOWING=x11 FERROUI_RENDERER=skia`.
  3. **FerroUI.DotNet Shim Vello (`ferroui-shim-vello`)**: Same packed shim binary with `FERROUI_WINDOWING=x11 FERROUI_RENDERER=vello-cpu`.
- **Environment:** Dedicated idle Linux VM (2 vCPUs, 7.8 GiB RAM), identical `Xvfb :97 -screen 0 1280x820x24 -fbdir ...` per run, `AVALONIA_SCREEN_SCALE_FACTORS=1`, `FERROUI_SCREEN_SCALE_FACTORS=1`, the benchmark's `PERF_FONTS` (`Roboto` + `DejaVuSansMono`) and `PERF_CHAT` assets.
- **Measurement Protocol:** Every leg waits for `PERF first_frame` (recorded as **TTFF ms**), then measures an **8.0 s steady-state window** from `PERF update` frame timestamps across **2 alternating rounds** (54 legs total; **0 errors** across all 54 legs).
- **Pixel Verification (`PERF_FREEZE=20` & `PERF_FREEZE=150`):** Direct X11 `-fbdir` framebuffer captures were visually inspected side by side across **Still Wall**, **Gauntlet**, and **Patchwork + Chat** (including frame-150 Chat Code/Table/animated GIF `WriteableBitmap`/Buttons/shimmer status bar):

| Scenario (Frozen Frame) | Official packages Non-Black % | FerroUI Shim Skia Non-Black % | FerroUI Shim Vello Non-Black % | Visual Parity Check |
|---|---:|---:|---:|---|
| **Still Wall** (`t=5`, frame 20) | `98.00%` | `98.00%` | `98.00%` | Pixel-identical tile grid, horizontal dot+number rows, highlight frame (`00740`) |
| **Gauntlet** (`t=5`, frame 20) | `98.00%` | `98.00%` | `98.00%` | Pixel-identical 2-row ticker, 3-col virtualized feed, sparklines, rotated 4×8 Layer 1 & Layer 2 grids, rainbow cascade |
| **Patchwork + Chat** (`t=5`, frame 20) | `97.95%` | `97.95%` | `97.95%` | Pixel-identical 9 patchwork panels + Chat bubble, heading, paragraph, spinner + shimmer `Writing...` |
| **Patchwork + Chat** (`t=5`, frame 150) | `97.95%` | `97.95%` | `97.95%` | Pixel-identical frame-150 virtualized list (`01350..01448`), Table, animated GIF color wheel, Apply/Show diff/Dismiss buttons, multi-turn Chat |

### 7.2 Head-to-Head Results (Mean of 2 Alternating Rounds × 8.0 s Steady-State Window)

| Scenario & Tier | Subject | TTFF (ms) | Overall FPS | Steady FPS | Frame P50 (ms) | Frame P95 (ms) | Peak RSS (MB) | Steady Speedup vs Orig | Overall Speedup vs Orig |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| **Still Wall `t=5`** | Official packages 12.2.1 | 1,706.8 | 31.17 | 39.91 | 20.45 | 48.88 | 194.6 | 1.00× | 1.00× |
| | **FerroUI Shim (Skia)** | **637.0** | **53.89** | **58.22** | **16.67** | 24.05 | 202.5 | **1.46×** | **1.73×** |
| | **FerroUI Shim (Vello)** | 664.4 | **55.00** | **59.89** | **16.68** | **17.27** | 204.6 | **1.50×** | **1.76×** |
| **Still Wall `t=10`** | Official packages 12.2.1 | 3,658.5 | 9.27 | 15.47 | 53.89 | 105.95 | 345.8 | 1.00× | 1.00× |
| | **FerroUI Shim (Skia)** | 1,753.6 | **47.16** | **58.85** | **16.67** | 23.61 | **338.4** | **3.80×** | **5.09×** |
| | **FerroUI Shim (Vello)** | **1,745.0** | 44.74 | 58.23 | 16.68 | **17.56** | 375.2 | **3.76×** | **4.83×** |
| **Still Wall `t=15`** | Official packages 12.2.1 | **7,976.9** | 5.63 | 18.05 | 51.97 | 88.81 | 966.8 | 1.00× | 1.00× |
| | **FerroUI Shim (Skia)** | 8,420.6 | **24.95** | **58.56** | **16.67** | **23.52** | **844.0** | **3.25×** | **4.43×** |
| | **FerroUI Shim (Vello)** | 8,703.7 | 21.64 | 55.39 | 16.69 | 32.21 | 881.0 | **3.07×** | **3.84×** |
| **Gauntlet `t=5`** | Official packages 12.2.1 | 1,584.6 | 12.74 | 15.92 | 59.15 | 103.42 | **179.4** | 1.00× | 1.00× |
| | **FerroUI Shim (Skia)** | **638.7** | **48.74** | **52.55** | **16.79** | **36.12** | 240.1 | **3.30×** | **3.83×** |
| | **FerroUI Shim (Vello)** | 656.7 | 18.25 | 19.75 | 46.95 | 76.62 | 286.4 | **1.24×** | **1.43×** |
| **Gauntlet `t=10`** | Official packages 12.2.1 | 2,115.2 | 5.79 | 8.38 | 109.63 | 213.70 | **214.6** | 1.00× | 1.00× |
| | **FerroUI Shim (Skia)** | 841.2 | **27.15** | **30.11** | **30.43** | **50.96** | 272.4 | **3.59×** | **4.69×** |
| | **FerroUI Shim (Vello)** | **800.9** | 7.10 | 7.76 | 121.35 | 172.22 | 346.3 | 0.93× | **1.23×** |
| **Gauntlet `t=16`** | Official packages 12.2.1 | 3,297.7 | 1.90 | 3.58 | 271.63 | 409.62 | **287.0** | 1.00× | 1.00× |
| | **FerroUI Shim (Skia)** | **1,166.4** | **9.16** | **10.70** | **81.92** | **149.53** | 364.6 | **2.99×** | **4.82×** |
| | **FerroUI Shim (Vello)** | 1,170.1 | 2.62 | 3.08 | 315.60 | 363.23 | 571.3 | 0.86× | **1.38×** |
| **Patchwork `t=5`** | Official packages 12.2.1 | 1,672.9 | 14.64 | 18.79 | 50.24 | 88.07 | **196.3** | 1.00× | 1.00× |
| | **FerroUI Shim (Skia)** | **692.5** | **55.57** | **60.44** | **16.43** | **31.62** | 218.7 | **3.22×** | **3.80×** |
| | **FerroUI Shim (Vello)** | 733.4 | 25.59 | 27.95 | 33.05 | 56.98 | 242.1 | **1.49×** | **1.75×** |
| **Patchwork `t=10`** | Official packages 12.2.1 | 2,760.8 | 5.44 | 7.98 | 119.70 | 196.82 | **269.4** | 1.00× | 1.00× |
| | **FerroUI Shim (Skia)** | 1,038.9 | **36.12** | **41.25** | **23.51** | **30.37** | 286.9 | **5.17×** | **6.65×** |
| | **FerroUI Shim (Vello)** | **994.4** | 10.51 | 11.99 | 78.17 | 123.54 | 345.9 | **1.50×** | **1.93×** |
| **Patchwork `t=15`** | Official packages 12.2.1 | 6,436.4 | 1.35 | 3.12 | 288.14 | 421.33 | 586.4 | 1.00× | 1.00× |
| | **FerroUI Shim (Skia)** | 2,730.2 | **10.21** | **14.28** | **67.69** | **89.91** | **533.3** | **4.57×** | **7.56×** |
| | **FerroUI Shim (Vello)** | **2,610.6** | 2.92 | 4.12 | 239.55 | 268.16 | 696.9 | **1.32×** | **2.16×** |

### 7.3 Key Benchmark Takeaways
1. **Same Skia renderer, Rust FerroUI runtime underneath (`ferroui-shim-skia` vs `official`):**
   - Wins **9 / 9** benchmark configurations by **1.46× to 5.17× steady-state FPS** (**1.73× to 7.56× overall FPS**).
   - Sustains **~58–60 FPS locked** (`P50 = 16.4–16.7 ms`) on `wall:5`, `wall:10`, `wall:15`, and `patchwork:5` where the official packages drop to **15.5–39.9 FPS** (`P50 = 20.5–53.9 ms`).
   - Startup **TTFF is 2.1×–2.8× faster** across light and medium tiers (`637–1,166 ms` vs `1,585–3,659 ms`, and `2,730 ms` vs `6,436 ms` on `patchwork:15`).
   - **Lower Peak RSS at high scene density:** `wall:15` uses **844 MB vs 967 MB** (**−123 MB / −12.7%**), and `patchwork:15` uses **533 MB vs 586 MB** (**−53 MB / −9.1%**), thanks to FerroUI's native Rust visual/property storage and compact managed shim state.
2. **Pure-Rust CPU Renderer (`ferroui-shim-vello` vs `official`):**
   - Beats the official packages with Skia in **9 / 9 overall FPS** (**1.23×–4.83×**) and **7 / 9 steady-state FPS** (including **3.76×** on `wall:10`, **3.07×** on `wall:15`, and **1.50×** on `patchwork:10`), while showing Vello CPU's expected path-heavy fill cost on extreme `gauntlet:10/16` sparklines (`0.93×`/`0.86×` steady vs Skia).

---

## 8. Microbenchmarks (FerroUI `CAPI {...}` Gate Protocol)

Measured on the same machine in Release (`rustc 1.100.0`, `.NET 11.0.1`, `target/release-unwind/libferroui_avalonia.so` `--features all-linux`):

### 8.1 `.NET 11` `FerroUI.DotNet` Shared-Memory & Shim Suite (`FerroUI.Avalonia.Benchmarks`, Round 4)

| Benchmark | Median | P95 | Throughput | Alloc / op | Notes |
|---|---:|---:|---:|---:|---|
| `shared_signal_write_only` | **18.23 ns/op** | 20.17 ns | **54,850,345 ops/s** | **0 B** | Direct `Volatile.Write` + dirty bit into pinned shared memory (0 P/Invoke) |
| `capi_get_f64_leaf` | **35.20 ns/op** | 36.69 ns | **28,408,905 ops/s** | **0 B** | Function-pointer table + `[SuppressGCTransition]` (**+6.0 ns** over raw Rust C ABI) |
| `shared_signal_100_batch_apply` | **111.23 ns/op** | 263.86 ns | **8,990,418 ops/s** | **0 B** | 100 shared-memory signal updates + 1 `apply` (**2.76× faster** than direct `SetF64`) |
| `shared_ring_100_set_f64_flush` | **139.67 ns/op** | 168.42 ns | **7,159,957 ops/s** | **0 B** | 100 batched `FerroSharedRing` writes + 1 flush (**2.20× faster** than direct `SetF64`) |
| `capi_set_f64_direct` | **306.85 ns/op** | 374.14 ns | **3,258,954 ops/s** | **0 B** | Direct callback-safe C ABI call (no `SuppressGCTransition`) |
| `avalonia_textblock_text_utf16` | **552.75 ns/op** | 1,802.54 ns | **1,809,147 ops/s** | **80 B** | Full `AvaloniaObject.SetValue` + UTF-16 `ferro_set_str16` (**-35% latency, -64% alloc vs baseline**) |
| `dispatcher_event_roundtrip` | **2,637.97 ns/op** | 3,081.03 ns | **379,080 ops/s** | 600 B | Rust -> single `[UnmanagedCallersOnly]` `FerroDispatcher` -> `RoutedEvent` |
| `shared_frame_50_nodes_commit` | **8,091.07 ns/commit** | 8,853.57 ns | **123,593 commits/s** | **0 B** | **161.8 ns/node** retained shared-memory frame commit |
| `xaml_parse_and_materialize_7_nodes` | **956.83 µs/tree** | 1,996.88 µs | **1,045 trees/s** | 129,467 B | Full XML parse + batched `FerroSharedRing` native materialization |
| `headless_vello_render_800x600_capture` | **2.138 ms/frame** | 3.032 ms | **467.7 FPS** | 1,920,982 B | Live Vello render + safe owned-copy framebuffer capture (no dangling native pointers) |

### 8.2 Rust `ferroui-capi` `call_overhead` Baseline (`CALL_OVERHEAD_GATE=1`)

| Case (`ferroui-capi` `call_overhead`) | Rust Direct | C ABI (Rust caller) | ABI Overhead |
|---|---:|---:|---:|
| `calls / read FontSize (double)` | 6.9 ns/op | 29.2 ns/op | +22.3 ns |
| `calls / write FontSize (double)` | 79.9 ns/op | 117.9 ns/op | +38.0 ns |
| `strings / write Text (with length)` | 117.2 ns/op | 175.8 ns/op | +58.6 ns |
| `strings / read Text (ferro_get_cstr)` | 32.2 ns/op | 55.3 ns/op | +23.1 ns |
| `events / dispatch Click to one handler` | 110.5 ns/op | 132.4 ns/op | +22.0 ns |
| `events / raise Click (whole call)` | 111.3 ns/op | 159.7 ns/op | +48.4 ns |
| `signals / 100 stores and one apply` | 12,254.5 ns | 14,041.1 ns (140.4 ns/op) | +1,786.6 ns |
| `signals / frame of 100, one bound value changes` | 10,244.9 ns | 191.9 ns/op | **-10,053.0 ns** |
| `frames / 100 text blocks, commit of bytes` | 117.5 ns | 6,654.0 ns (66.5 ns/node) | +6,536.5 ns |

---

## 9. Complete FerroUI Workspace Crate Coverage (`184 / 184`)

Generated by `scripts/generate_ferroui_crate_catalog.py` -> `bindings/dotnet/model/ferroui-crates.json` and exposed through `FerroUI.DotNet.Crates`:

| Category | Crate Count | Examples |
|---|---:|---|
| `media-and-text` | 42 | Skia/HarfBuzz/Text/Media/Camera/Video/3D/Pdf/Inking/Pretext |
| `other` | 36 | Dock, Charts, LiveCharts, Markdown, WebView, Motion, ProTranslate, Reactive, Behaviors, etc. |
| `controls-extra` | 20 | `ferroui-controls-treedatagrid`, `ferroui-treedatagrid-core`, `ferroui-controls-color-picker`, DataGrid, Repeater, FlipView, TeachingTip, Wizard |
| `tooling-and-diagnostics` | 17 | DevTools, Diagnostics, HotReload, Inspect, Mcp, Designer |
| `core` | 14 | `ferroui-base`, `ferroui-system`, `ferroui-capi`, `ferroui-reactive`, `ferroui-microcom` |
| `framework` | 14 | `ferroui-markup`, `ferroui-markup-xaml`, `ferroui-dialogs`, `ferroui-desktop`, `ferroui-designer-support` |
| `windowing-backend` | 13 | Win32, X11, Wayland, Native (macOS), Android, iOS, Browser, LinuxFramebuffer, Headless, HeadlessVnc, WinUI, FreeDesktop |
| `rendering-backend` | 10 | Skia, Vello, ProGPU, ProGPU.Rust, Quartz, Direct2D, Vulkan, Metal, OpenGL |
| `build-and-macros` | 5 | XamlX, codegen & derive macros |
| `theme` | 5 | Fluent, Simple, WinUI, Material, MacOS |
| `editor` | 4 | Edit, TextMate |
| `fonts` | 3 | Inter, Web fonts |
| `controls` | 1 | `ferroui-controls` |
| **TOTAL** | **184** | **11,391 public types, 29,969 public functions** |

---

## 10. `FerroUI.SkiaSharp` — Optimized Shared-Memory Skia C ABI & Live `Avalonia.Skia` Custom Draw

Full technical architecture is documented in [`docs/skiasharp-shim-architecture.md`](skiasharp-shim-architecture.md).

### 10.1 Key Deliverables & Verification (Round 4)
- **Rust Crate (`bindings/skia/native`, `ferroui-skia-capi`):** Built directly on FerroUI's own Skia build (`skia-safe = "=0.153.3"` + patched `external/rust-skia-bindings`) with `release-unwind` panic safety, versioned `FerroSkiaApiTable` (**v2**, +9 native ops), thread-local 64B-aligned pinned `FerroSkiaRing` (33 opcodes, 16-byte inline `SKPaint` POD diff-patching + `FERRO_SKIA_FLAG_REUSE_LAST_PAINT` paint-elision + Round 4 1-field color-only fast path, `PathBuilder::snapshot()` zero-realloc `SKOP_DRAW_POLYLINE` streaming, single `resolve_paint` per `SKOP_DRAW_TEXT_UTF8`, cold-split `ReserveSlow`/`ReserveWithPaintSlow`, managed `SKCanvas._saveCount` shadow, `_hasNativeRefs` lifetime flush guard, and overflow/bounds hardening), zero-lock opaque handles, and zero-copy `PeekPixels`/`GetPixels`/`SKData`.
- **Single Unified Skia Runtime + Zero-Copy Live `Avalonia.Skia` Lease:** `ferroui-avalonia-native` (ABI **v4**, `release-unwind` + `--features all-linux`) links `ferroui-skia-capi` (`rlib`) and exposes `ferro_avalonia_skia_api_table` + `custom_draw.rs` (`AvaloniaCustomControl` + `FerroManagedCustomDrawOp` leasing FerroUI's live `ISkiaApiLeaseFeature` `*mut skia_safe::Canvas`) + `DrawingContextHelper.RenderAsync` (`SkiaDirectDrawingContext`), while keeping **`src/FerroUI.CApi/` completely untouched (`+0 B`, 0 ABI breaks)**.
- **100.00% `SkiaSharp 3.119.4` API & Binary Compatibility:** Verified via `ApiCompat --prefix SkiaSharp` directly on extracted packed Round 4 `.nupkg` DLLs (`SkiaSharp v3.119.0.0`, `PKT=0738eb9f132ed756`):
  - `lib/`: **205 / 205 types (100.00%)**, **3,149 / 3,149 members (100.00%)**, **0 issues**
  - `ref/`: **205 / 205 types (100.00%)**, **3,141 / 3,141 members (100.00%)**, **0 issues**
  - Combined across all 30 assemblies (29 `Avalonia.*` + `SkiaSharp`): **90/90 identities**, **2,011 / 2,011 types (100.00%)**, **17,934 / 17,934 `lib/` members & 17,926 / 17,926 `ref/` members (100.00%)**, **0 issues**.
- **Bait-and-Switch NuGet Packaging & Publish Cleanliness Gate under `FerroUI.*` Prefix:**
  - `FerroUI.SkiaSharp.3.119.4-ferroui.1.nupkg` (**499 KB**, with `buildTransitive/FerroUI.SkiaSharp.{props,targets}` stripping transitive upstream `SkiaSharp` and `SkiaSharp.NativeAssets.*`)
  - `FerroUI.SkiaSharp.Native.linux-x64.3.119.4-ferroui.1.nupkg` (**1.8 MB**, stripped `release-unwind` `libferroui_skia_capi.so`)
  - `FerroUI.DotNet.Desktop` depends directly on `FerroUI.SkiaSharp` (**zero upstream `libSkiaSharp.so`** across all 13 NuGets, `dotnet build`, portable `dotnet publish`, and `dotnet publish -r linux-x64 --no-self-contained` even with explicit upstream `SkiaSharp.NativeAssets.Linux.NoDependencies` + official package references).
- **Tests & Drop-In Proof:**
  - `cargo test --locked -p ferroui-skia-capi -p ferroui-avalonia-native --lib`: **5 / 5 PASS** (including Round 4 opcodes `33`/`34` test) + `cargo test --locked -p ferroui-controls --lib`: **6,363 passed, 0 failed, 1 ignored**
  - `FerroUI.SkiaSharp.Tests`: **15 / 15 PASS** (standalone SkiaSharp + live unified `Avalonia.Skia` `ICustomDrawOperation` + `ISkiaSharpApiLeaseFeature` exact pixel checks + Round 2–4 regression suites)
  - `FerroUI.SkiaSharp.BinaryCompatTest`: **PASS** (`UpstreamSkiaPlugin.dll` compiled strictly against official NuGet `SkiaSharp 3.119.4` runs unmodified on packed Round 4 `FerroUI.SkiaSharp` with zero `libSkiaSharp.so`)
  - Full regression verification: `FerroUI.Avalonia.Tests` **22/22**, `ControlCatalog` **23/23**, `FerroUI.Avalonia.BinaryCompatTest` **PASS**, all 5 `UpstreamAvalonia` suites **2,605 / 2,668 executed (97.64%, +133 vs Round 3, 0 regressions)**.

### 10.2 Skia C ABI Microbenchmarks (Official `SkiaSharp 3.119.4` vs `FerroUI.SkiaSharp` Round 4)

| Workload (512×512 RGBA8888, .NET 11 Release) | Official `SkiaSharp 3.119.4` Mean / P50 | `FerroUI.SkiaSharp` (`FerroSkiaRing` v2, R4) Mean / P50 | Speedup |
|---|---:|---:|---:|
| `DrawRect_10k` | 10,580.9 / 10,246.0 µs | **7,218.4 / 7,031.9 µs** | **1.47×** (bit-identical) |
| `DrawRect_10k_DirectCABI` | 10,580.9 / 10,246.0 µs | **6,903.8 / 6,870.3 µs** | **1.53×** (bit-identical) |
| `DrawRoundRect_5k` | 22,260.8 / 21,549.4 µs | **12,738.0 / 12,581.1 µs** | **1.75×** |
| `DrawCircle_10k` | 35,548.9 / 35,339.5 µs | **22,349.1 / 22,217.8 µs** | **1.59×** |
| `SparklineWall_60x120` (`SKPath` 60×120 pts) | 11,964.2 / 11,729.9 µs | **9,446.3 / 9,208.1 µs** | **1.27×** |
| `TransformStack_5k` (`Save`/`Translate`/`Rotate`/`Restore`) | 13,490.4 / 13,032.0 µs | **8,014.5 / 7,892.4 µs** | **1.68×** (bit-identical) |
| `PaintMutate_DrawLine_20k` | 69,174.3 / 69,004.9 µs | **42,901.5 / 42,777.5 µs** | **1.61×** (bit-identical) |
| `Record_DrawRect_20k` (`SKPictureRecorder` Mean / P50) | 2,799.8 / 2,599.0 µs | **2,863.5 / 2,579.6 µs** | **1.01× P50** |
| `Record_TransformStack_10k` (`SKPictureRecorder` Mean / P50) | 7,906.5 / 7,378.5 µs | **6,047.8 / 5,604.6 µs** | **1.31×** |
| `Record_SparklineWall_60x120` (`SKPictureRecorder` Mean / P50) | 430.5 / 396.2 µs | **249.7 / 238.7 µs** | **1.72×** |

### 10.3 Skia `ICustomDrawOperation` + `ISkiaSharpApiLeaseFeature` Head-to-Head (Round 4, Xvfb 1280×820×24, 120 Rendered Frames)

| Scene | Subject | Sustained FPS | Mean / P50 / P95 / P99 Frame (ms) | In-Lease Skia Draw Mean / P50 (ms) | TTFF (ms) | Speedup |
|---|---|---:|---:|---:|---:|---:|
| **Skia Gauntlet** (60 Sparkline Cards, ~9k ops/frame) | Official packages 12.2.1 + official `SkiaSharp` | 31.93 | 31.32 / 28.12 / 52.34 / 69.11 | 16.30 / 14.56 | 543.55 | 1.00× |
| | **`FerroUI.DotNet` + `FerroUI.SkiaSharp` (Round 4)** (0 `libSkiaSharp.so`) | **42.99** | **23.26 / 21.49 / 35.26 / 50.98** | **14.87 / 13.77** | **229.75** | **1.35× (+34.6% FPS, -32.6% P95, 2.37× TTFF)** |
| **Skia Patchwork** (2,000 Rotating Vector Tiles, 12k ops/frame) | Official packages 12.2.1 + official `SkiaSharp` | 29.72 | 33.65 / 31.55 / 52.67 / 62.73 | 22.30 / 20.89 | 433.60 | 1.00× |
| | **`FerroUI.DotNet` + `FerroUI.SkiaSharp` (Round 4)** (0 `libSkiaSharp.so`) | **35.88** | **27.87 / 23.40 / 49.88 / 55.37** | **18.09 / 17.71** | **222.14** | **1.21× (+20.7% FPS, -25.8% P50, 1.95× TTFF)** |

### 10.4 Unmodified Comparison Benchmark, Round 4 Head-to-Head (`FerroUI.DotNet` + `FerroUI.SkiaSharp`, Zero `libSkiaSharp.so`)

Rebuilt the unmodified benchmark application strictly against packed Round 4 `FerroUI.DotNet.Desktop 12.2.1-ferroui.1` (`all-linux` + `release-unwind`) + `FerroUI.SkiaSharp 3.119.4-ferroui.1` (**0 `libSkiaSharp.so`**) and benchmarked head-to-head against the official packages 12.2.1 across 2 alternating 8.0 s rounds (Xvfb 1280×820×24, 0 errors):

| Scenario & Tier | Official packages TTFF / Steady / Overall FPS (P95 ms) | **`FerroUI` Round 4 TTFF / Steady / Overall FPS (P95 ms)** | TTFF Speedup (vs Round 3) | Steady Speedup | Overall Speedup | Peak RSS (R3 → R4) |
|---|---:|---:|---:|---:|---:|---:|
| **Still Wall `t=5`** | 1,751.6 ms / 41.97 / 32.45 FPS (43.7 ms) | **800.3 ms / 60.10 / 54.66 FPS (17.6 ms)** | **2.19×** | **1.43×** | **1.68×** | 227.2 MB |
| **Still Wall `t=10`** | 3,767.1 ms / 15.69 / 9.27 FPS (107.6 ms) | **1,799.3 ms / 57.73 / 45.52 FPS (24.3 ms)** | **2.09× (-48.3% vs R3)** | **3.68×** | **4.91×** | **396.2 → 372.0 MB** |
| **Gauntlet `t=5`** | 1,543.1 ms / 17.12 / 13.73 FPS (94.0 ms) | **762.6 ms / 55.72 / 50.84 FPS (30.7 ms)** | **2.02×** | **3.25×** | **3.70×** | 259.6 MB |
| **Gauntlet `t=10`** | 1,927.4 ms / 8.37 / 6.04 FPS (223.7 ms) | **956.2 ms / 32.46 / 28.80 FPS (48.9 ms)** | **2.02× (-13.6% vs R3)** | **3.88×** | **4.77×** | **294.5 → 289.9 MB** |
| **Patchwork `t=5`** | 1,658.1 ms / 22.63 / 17.76 FPS (70.1 ms) | **809.8 ms / 58.43 / 52.95 FPS (27.9 ms)** | **2.05×** | **2.58×** | **2.98×** | 254.4 MB |
| **Patchwork `t=10`** | 2,833.1 ms / 8.62 / 5.78 FPS (179.5 ms) | **1,278.8 ms / 41.45 / 35.34 FPS (37.3 ms)** | **2.22× (-36.4% vs R3)** | **4.81×** | **6.12×** | **324.6 → 316.9 MB** |

---

## 11. Round 5 — Multi-Platform Granular Native Dependencies Build System & NuGet Shipping

Full architecture, 11-RID matrix, package dependency graph, consumer recipes, and CI release pipeline are documented in [`docs/dotnet-native-packaging.md`](dotnet-native-packaging.md).

### 11.1 System Components
- **Single-Source-of-Truth Platform Manifest (`bindings/native-platforms.json`):** Declares all **11 FerroUI-supported RIDs** across **6 OS groups** — Desktop (`linux-x64`, `linux-arm64`, `win-x64`, `win-arm64`, `osx-arm64`, `osx-x64`), Mobile (`android-arm64`, `android-x64`, `ios-arm64`, `iossimulator-arm64`), and Browser (`browser-wasm`) — plus **6 native flavors** (`full`, `vello`, `headless`, `direct2d`, `quartz`, `progpu`), exact Rust target triples, GitHub runners, ELF/PE/Mach-O CPU header constants, versioned `.NET 11` NuGet platform TFMs (`net11.0`, `net11.0-windows7.0`, `net11.0-macos12.0`, `net11.0-android26.0`, `net11.0-ios15.0`, `net11.0-browser1.0`), Apple frameworks, Android ABIs, and prebuilt `skia-bindings` GPU features.
- **Complete Cross-Platform Rust Native Crates (`bindings/dotnet/native`, `bindings/skia/native`):** Added all 7 OS feature bundles (`all-linux`, `all-windows`, `all-windows-direct2d`, `all-macos`, `all-android`, `all-ios`, `all-browser`), 14 zero-Skia slim flavors (`slim-headless`, `slim-vello-*`, `slim-quartz-*`, `slim-progpu-*`), Android/Emscripten `skia-safe` `["gl"]` target features, `FERRO_CAP_ANDROID`/`IOS`/`BROWSER`, and all 6 OS windowing/rendering backend routers (`use_win32`, `use_ferro_native`, `use_android`, `use_ios`, `use_browser`, `use_direct2d`, `use_quartz`). Verified **0 `clippy -D warnings`** across `all-linux` + `ferroui-skia-capi`, `slim-vello-linux`, and `slim-headless`, and **0 `ferroui-skia` crates** in slim flavors via `cargo tree`.
- **Hardened 11-RID `.NET 11` Loaders & MSBuild Targets:** Updated `FerroNative.cs` and `FerroSkiaNative.cs` with 11-RID `CurrentPortableRid` (`iossimulator-*` aware), `__Internal` (`NativeLibrary.GetMainProgramHandle()`) static linking for NativeAOT/iOS/WASM, macOS `.app/Contents/Frameworks/` probing, Android APK/system `dlopen`, and actionable per-RID NuGet guidance in `DllNotFoundException`. Extended `buildTransitive/FerroUI.DotNet.{props,Deploy.targets}` and `FerroUI.SkiaSharp.targets` with `<FerroUINativeRids>` portable pruning, `<FerroUIPruneStandaloneSkiaNative>` unified single-`.so` deduplication, and multi-OS NativeAOT `<DirectPInvoke>` static linking.
- **Cross-Platform Build, Verification, Packing & Publishing Engine:**
  - `scripts/native_build.py`: `list`, `build`, and `verify` engine with platform-exact linker/strip rules (macOS `-Wl,-install_name,@rpath/... -Wl,-x -Wl,-S` + 8-byte Mach-O `stroff` check, Linux/Android `-Wl,-soname` + strip, Android NDK env), `--check-skia-features`, pure-Python ELF/PE/Mach-O/`ar` binary & CPU architecture verification, `THIRD-PARTY-NOTICES.txt`, and `ferroui-native-manifest.json`.
  - `scripts/pack_nuget_suite.py`: packs per-RID native leaves, slim flavor packages, 6 OS-group meta-packages, `Desktop`, `Runtime` (`runtime.json`), TFM-scoped umbrella `FerroUI.{DotNet,SkiaSharp}.Native`, all managed bait-and-switch packages (across all 6 desktop RIDs), plus granular `FerroUI.DotNet.{LinuxFramebuffer,Android,iOS,Browser}`, `SHA256SUMS.txt`, `nuget-release-manifest.json`, and 0-`libSkiaSharp` zip verification. Backwards-compatible `scripts/pack_dotnet_packages.sh` and `scripts/pack_skiasharp_shim.sh` delegate directly to the new engine.
  - `scripts/push_nuget_suite.py`: SHA-256 verification + DAG topological bottom-up ordering + `--skip-duplicate` publisher.
  - `.github/workflows/nuget.yml`: zero-PR-cost (`workflow_dispatch` + `dotnet-v*` tags only) parallel 11-RID build matrices, unified `pack-nuget`, zero-Rust-toolchain `smoke-test-nuget` matrix, and `nuget`-environment-gated publishing (passes all **31/31** `scripts/ci` workflow policy tests).

### 11.2 Measured Sizes & End-to-End Verification Results
- **Unit & Multi-Platform Matrix Suite (`scripts/test_native_packaging.py`):** **5 / 5 PASS**, assembling all **47 native `.nupkg`s across all 11 RIDs** via real `.NET 11` `dotnet pack`, verifying `runtime.json`, versioned platform TFMs, Android/iOS/Browser MSBuild targets, binary header validation, and DAG push order.
- **Real Multi-Flavor `linux-x64` (`release-unwind`) Build & Pack (`26` `.nupkg`s, DAG dry-run `26/26` PASS):**
  - `FerroUI.DotNet.Native.linux-x64` (`full`): `92.66 MB` raw stripped `.so` → **`31 MB` `.nupkg`**
  - `FerroUI.DotNet.Native.Vello.linux-x64` (`vello`, 0 Skia): `64.05 MB` raw → **`22 MB` `.nupkg` (-29%)**
  - `FerroUI.DotNet.Native.Headless.linux-x64` (`headless`, 0 Skia): `55.56 MB` raw → **`19 MB` `.nupkg` (-39%)**
  - `FerroUI.SkiaSharp.Native.linux-x64`: `3.97 MB` raw → **`1.8 MB` `.nupkg`**
- **7 / 7 Real Zero-Build `.NET 11` Consumer Integration Tests (Executed from `/tmp`, Outside Repo):**
  1. Zero-Config Desktop (`FerroUI.DotNet.Desktop` + `Headless` + `Themes.Fluent`): **PASS** (packaged `.so`, `caps=0x7FF4C3F`, `320×180` render + `SKSurface` PNG `2,129 B`).
  2. Granular Single-RID (`FerroUI.DotNet` + `Native.linux-x64` only): **PASS** (0 extra native deps, ABI v4).
  3. Pure `runtime.json` RID Publish (`FerroUI.DotNet` + `Native.Runtime`, `publish -r linux-x64`): **PASS** (auto-resolved `Native.linux-x64`, `publish/libferroui_avalonia.so`).
  4. Slim Zero-Skia Headless (`Headless` + `Native` excluded + `Native.Headless.linux-x64`): **PASS** (`caps=0x1A3002F`, 0 Skia, `28,800` non-blank Vello pixels).
  5. Slim Zero-Skia Vello Desktop (`FerroUI.DotNet` + `Native.Vello.linux-x64`): **PASS** (`caps=0x1A34C2F`, 0 Skia, X11/Wayland/LinuxFB + Vello active).
  6. Standalone `FerroUI.SkiaSharp` (zero FerroUI.DotNet): **PASS** (packaged `libferroui_skia_capi.so`, `1,000 B` PNG, 0 `libSkiaSharp.so`).
  7. Upstream Conflict Bait-and-Switch + `FerroUIPruneStandaloneSkiaNative=true` + `FerroUINativeRids=win-x64`: **PASS** (0 `libSkiaSharp.so`; 0 `libferroui_skia_capi.so` with prune flag while FerroUI.DotNet + `SKSurface` both run via single unified `libferroui_avalonia.so`; `FerroUINativeRids=win-x64` pruned all `linux-x64` `.so`).
- **Full Regression & Gate Re-Verification on Packed Round 5 NuGets:** `ApiCompat` **30 / 30 assemblies (100.00%, 0 issues, `lib/` & `ref/`)**, `FerroUI.Avalonia.Tests` **22 / 22**, `FerroUI.SkiaSharp.Tests` **15 / 15**, `FerroUI.Avalonia.BinaryCompatTest` **PASS**, `FerroUI.SkiaSharp.BinaryCompatTest` **PASS**, `ControlCatalog --validate-headless` **23 / 23**, Rust bridge unit tests **5 / 5**, and **all 19 / 19 FerroUI & CI gates PASS**.

---

## 12. Round 6 — SkiaSharp Ring v2, C ABI v3, Dual v3/v4 Parity & Full Skia Graphite GPU

Full architecture and complete 19-workload benchmark breakdowns are in [`docs/skiasharp-shim-architecture.md`](skiasharp-shim-architecture.md).

### 12.1 Key Engineering Achievements
- **FerroSkiaRing v2 (`0x534B4942`, `'SKIB'`, 1 MB Default) & Zero-FFI Direct `SkPaint` Mutation:** Compact 4-byte record headers (`[op, flags, size_words]` + extended escape), 45 opcodes, `FlagColorOnly` (4 B ARGB delta), `FlagReuseLastPaint` (0 B), inline paint on `SaveLayer`/`DrawImage`/`DrawBitmap`/`DrawSurface`/`DrawPicture`, peephole transform fusion (`Save+Translate`, `Save+Translate+Rotate` single-`concat`, `Save+Translate+Scale`), zero-alloc `SKOP_DRAW_RAW_PATH` curved path streaming, `ArrayPool` capacity-hinted `SKPathBuilder`/`SKPath` pooling, hot/cold Rust replay loop split, single-branch constant-header C# encoders, and runtime-self-verified zero-FFI direct `SkPaint` field mutation (eliminating 100% of `set_color`/`set_stroke_width`/`set_stroke_cap`/`set_style` C++ FFI calls). Reduced total flushes across 5.15M ops from **985 → 540 (-45.2%, ~9,546 ops/flush)**.
- **Complete Skia C ABI v3 (`FerroSkiaApiTable` v3) Covering Full SkiaSharp v3 (`3.119.4`) + v4 (`4.159.0`) + Skia Graphite:**
  - All **20 `SKGraphite*` types** (`SKGraphiteContext`, `SKGraphiteRecorder`, `SKGraphiteRecording`, `SKGraphiteBackendTexture`, `SKGraphiteTextureInfo`, `SKGraphiteImageCache`, Vulkan/Metal/Dawn backend contexts & options, `RequestReadPixels`) wired to C ABI v3 with real `skia_safe::gpu::graphite` support on Apple Metal & `graphite-vulkan` builds and safe runtime backend probing everywhere.
  - Full **Ganesh GPU (`GR*`)**, **`SKPathBuilder`** (52 members), **`SKPathMeasure`**, SkSL **`SKRuntimeEffect`** (shader/colorFilter/blender + uniform/children builders), **`SKBlender`**, **`SKVertices`**, all **12 `SKMesh*` types** + `SKCanvas.DrawMesh`, v4 **`SKColorFilter`/`SKImageFilter`/`SKMaskFilter`/`SKPathEffect`/`SKShader`** factories, **`SKColorSpace`** CICP/ICC/gamma, **Variable Fonts** (`SKFontArguments`, `SKFourByteTag`, `SKFontVariationAxis`, `SKTypeface.Empty`, table APIs), **`SKTextBlobBuilder`**, **`SKCodec`**, **`SKWebpEncoder`**, **`SKDocument.CreatePdf`** + **`SKSvgCanvas`**, **`SKStream`/`SKWStream`**, **`SKPicture`** serialize/deserialize/ToShader, **`SKDrawable`**, real `SKPictureRecorder`-backed **`SKNWayCanvas`** fan-out, **`SKGraphics`**, and **`SKColor.Parse(ReadOnlySpan<char>)`**.
- **Dual-Track 100.00% `ApiCompat` & True Binary Drop-In Proofs (`0` Issues, `0` `libSkiaSharp.so`):**
  - `FerroUI.SkiaSharp.3.119.4-ferroui.1.nupkg` (`SkiaSharp v3.119.0.0`, `PKT=0738eb9f132ed756`): **`lib/` 205/205 types, 3,149/3,149 members; `ref/` 205/205 types, 3,141/3,141 members; 0 issues**.
  - `FerroUI.SkiaSharp.4.159.0-ferroui.1.nupkg` (`SkiaSharp v4.159.0.0`, `PKT=0738eb9f132ed756`): **`lib/` 253/253 types, 3,657/3,657 members; `ref/` 251/251 types, 3,502/3,502 members; 0 issues**.
  - Unmodified precompiled `SkiaSharp 3.119.4`, `SkiaSharp 4.159.0 + Graphite`, and plugins for the official packages `12.2.1` all executed cleanly on packed NuGets with **0 upstream `libSkiaSharp.so`**.

### 12.2 Round 6 Highlight Benchmarks (19 / 19 Workloads Beat Official `SkiaSharp 3.119.4` & `4.159.0`)

| Benchmark | Official `SkiaSharp` | Round 4 FerroUI | **Round 6 FerroUI** | Improvement |
|---|---:|---:|---:|---|
| `DrawRect_10k` (bit-identical) | 10,253.1 µs | 7,218.4 µs | **6,789.4 µs** | **1.51× vs Official (-5.9% vs R4)** |
| `Record_DrawRect_20k` | 2,425.3 µs | 2,863.5 µs | **2,336.7 µs** | **1.04× vs Official (-18.4% vs R4)** |
| `Record_TransformStack_10k` | 7,435.7 µs | 6,047.8 µs | **3,873.3 µs** | **1.92× vs Official (-36.0% vs R4)** |
| `Record_SparklineWall_60x120` | 395.3 µs | 249.7 µs | **198.1 µs** | **2.00× vs Official (-20.7% vs R4)** |
| `DrawImage_InlinePaint_5k` (vs v4 `4.159.0`, bit-identical) | 20,327.3 µs | — | **8,143.0 µs** | **2.50× faster** |
| `Record_CurvedPaths_Cubic_1k` (vs v4 `4.159.0`) | 688.5 µs | — | **281.7 µs** | **2.44× faster** |
| `Record_TextDraw_Ascii_5k` (vs v4 `4.159.0`) | 10,541.1 µs | — | **5,044.1 µs** | **2.09× faster** |
| `CurvedPaths_Cubic_500` (vs v4 `4.159.0`, bit-identical) | 11,207.9 µs | — | **6,303.0 µs** | **1.78× faster** |
| `SaveLayer_InlinePaint_1k` (vs v4 `4.159.0`, bit-identical) | 7,240.8 µs | — | **4,108.9 µs** | **1.76× faster** |
| `TransformStack_Scale_5k` (vs v4 `4.159.0`, bit-identical) | 7,495.4 µs | — | **4,347.6 µs** | **1.72× faster** |
| `V4_Record_PathBuilder_60x120` (vs v4 `4.159.0`) | 246.3 µs | — | **219.3 µs** | **1.12× faster (1.15× P50)** |
| **Skia Gauntlet** (1280×820 Xvfb, 120f) | 38.51 FPS (P95 46.84 ms) | 42.99 FPS | **52.89 FPS (P95 23.25 ms)** | **1.37× FPS, 2.01× P95, 2.16× TTFF** |
| **Skia Patchwork** (1280×820 Xvfb, 120f) | 29.06 FPS (P95 44.68 ms) | 35.88 FPS | **39.81 FPS (P95 29.68 ms)** | **1.37× FPS, -33.6% P95, 2.07× TTFF** |

---

## 13. Round 7 — Full Release Support, README NuGet Table, FerroUI Org Docs & Merge to `main`

- **Full `.NET 11` NuGet & GitHub Release Pipeline:**
  - Added [`scripts/release/nuget_packages.py`](../scripts/release/nuget_packages.py), [`scripts/release/readme-nuget-table.sh`](../scripts/release/readme-nuget-table.sh), [`scripts/release/set-nuget-version.sh`](../scripts/release/set-nuget-version.sh), and [`scripts/release/test_nuget_packages.py`](../scripts/release/test_nuget_packages.py) mirroring `scripts/release/crates.py` for atomic version bumping, SemVer/matrix/props parity verification, and automated README table checks.
  - Upgraded [`scripts/push_nuget_suite.py`](../scripts/push_nuget_suite.py) to track `(id, version)` tuples in topological DAG verification (supporting dual-track `FerroUI.SkiaSharp` `3.119.4-ferroui.*` + `4.159.0-ferroui.*`) with transient HTTP 429/5xx retry handling.
  - Upgraded [`.github/workflows/nuget.yml`](../.github/workflows/nuget.yml) with a fast `verify` preflight job (tag-vs-manifest validation, metadata & README check, packaging tests), `workflow_call` support, `skia_v4_version` input, managed unit test gates (`FerroUI.SkiaSharp.Tests` + `FerroUI.Avalonia.Tests`), dual v3 & v4+Graphite zero-Rust consumer smoke tests across desktop runners, and automated `dotnet-v<version>` GitHub Release creation with `ferroui-dotnet-nuget-<version>.tar.gz`, `.sha256`, `SHA256SUMS.txt`, and `nuget-release-manifest.json` uploads.
  - Documented the complete `.NET 11` NuGet release process and checklist in [`docs/release.md`](release.md) (§8.5 & §9) and wired fast metadata & README table checks into [`.github/workflows/ci.yml`](../.github/workflows/ci.yml).
  - Set `publish = false` under `[package]` in `bindings/dotnet/native/Cargo.toml` and `bindings/skia/native/Cargo.toml` so native NuGet bridges stay cleanly excluded from crates.io publishing (`scripts/release/crates.py check`: 163/163 published crates pass).
- **`README.md` NuGet Packages Table:** Added the auto-generated `### NuGet packages (.NET 11)` section directly below `<!-- crates-table:end -->` covering all **91 NuGet packages** (14 managed packages of FerroUI.DotNet, dual-track `FerroUI.SkiaSharp`, 18 native umbrellas & OS meta-packages, 22 granular per-RID leaves across 11 platforms, and 36 slim zero-Skia flavors) with matching NuGet version/download/docs badges, plus updated `Repository layout` and `Documentation` sections.
- **Sync with `origin/main` & Formal Verification Alignment:** Merged latest `origin/main` (+646 commits cleanly with 0 conflicts), updated `third_party/ProGPU`, added live source contracts in `formal/contracts.json` anchoring the `FlexPanel` and `RelativePanel` safety guards in `src/FerroUI.Controls/`, and verified all Rust/C#/packaging/CI gates prior to merging PR #2264 into `main`.

---

## 14. Round 8 — One Engine: FerroUI Does the Work, .NET Has the API

Rounds 1 to 7 implemented much of the framework twice: once in Rust, and once in C# so that the upstream tests pass. Layout, panels, scrolling, virtualization, text measuring and input routing ran in .NET first, and FerroUI got the results. An application paid for both, and the two could disagree. In this round the C# duplicates are removed. FerroUI is the only engine, and the .NET side has the types, the property system, bindings, styles and XAML.

Where an upstream test and this rule disagree, the rule wins and the test is listed in section 14.4. The results in sections 1 and 6 are those of round 4, before this change.

### 14.1 What Changed

| Area | Before | Now |
|---|---|---|
| Layout | A layout manager and all panels in C# | FerroUI measures and arranges; a class that overrides `MeasureOverride` or `ArrangeOverride` is called from its pass |
| Items | Containers, recycling and virtualization in C# | FerroUI asks .NET for a container, gives it an item and takes it back |
| Scrolling | `ScrollViewer` and `ScrollContentPresenter` in C#, offsets copied | One scroll position, in FerroUI; `ILogicalScrollable` of an application is called |
| Input | Two routes through two trees | One route: FerroUI finds the target and calls the handlers of .NET at their place in it |
| Text | Text measured by approximation | `FormattedText`, `TextLayout`, lines, glyph runs and typefaces are those of FerroUI |
| Popups, flyouts, menus, tool tips | A .NET visual tree that only looked open | FerroUI opens and places them |
| Jobs | Two queues; a job posted from the UI thread ran only when another thread posted one | One queue: each job of .NET has its place among those of FerroUI, by priority |
| Platform services | Clipboard, pickers, drag and drop, launcher and notifications did nothing | Implemented with the services of FerroUI |
| Culture | FerroUI wrote numbers and dates by its own data | It has the conventions of the .NET culture, those of the user included |

Handwritten C# went from 44,566 to 43,975 lines: 12,528 lines were removed and 11,937 written, the latter mostly for behaviour that was missing.

### 14.2 What Is Generated

- **The bridge.** `bindings/dotnet/bridge.json` lists the calls between the two sides: the members FerroUI calls, the properties it reports, the events it raises, the functions .NET calls. `scripts/generate_dotnet_bridge.py` writes the Rust and the C# of it, and CI checks that both are current.
- **Facts about the API.** The generator reads what metadata does not say from the official assemblies, by running them: default values, inherited and attached properties, binding modes, the routes of events, values of new objects and, for each property, the values it refuses. They are kept in `bindings/dotnet/model/avalonia-properties.json`. Building does not need the official assemblies' code.

### 14.3 Upstream Tests

State of 28 December 2026 (`dist-unwind` shipping library). The tests of the official packages, version 12.2.1, are compiled from their own sources and run on FerroUI.

| Suite | Tests | Passed | Skipped | Failed |
|---|---:|---:|---:|---:|
| Headless | 87 | 86 | 1 | 0 |
| Themes and extras | 57 | 53 | 0 | 4 |
| Base | 2,037 | 1,941 | 8 | 88 |
| Markup | 693 | 674 | 1 | 18 |
| Controls | 3,957 | 3,833 | 1 | 123 |
| **Total** | **6,831** | **6,587 (96.4%)** | **11** | **233** |

That is macOS (`scripts/dotnet_official_failures.py --check` exits `0`: **0 unknown failures, 0 open reasons**). On 24 December 4,871 tests ran, 4,855 passed and 14 failed: a file was left out as a whole where one of its tests uses what is not public. Now that one test is left out, so 1,960 more run, of which 1,732 pass. Each test that fails has its reason in `bindings/dotnet/tests/UpstreamAvalonia/reasons.json`, and `scripts/dotnet_official_failures.py` fails for one without a reason, and for a reason nothing fails for. Most of them look at the calls a platform of the test gets (71 failures), drive animations with a clock of their own (62) or find the host of a popup by a member that is not public (16). On Linux the same tests pass (`dotnet_official_failures.py --check` exits `0`), with `ThemeVariantTests.TopLevel_ActualThemeVariant_Is_Inherited_By_Children` passing there as well.

**What is not run.** A test that uses a class of the original which is not public, and which FerroUI has in Rust, does not compile: its layout manager, value store, compositor, or the parts of its controls. FerroUI has those
tests in Rust, beside the code they check. `scripts/dotnet_left_out.py` finds what compiles by now, and `left-out.json` beside a suite has the parts of files.

**The helpers of the tests** (`FerroUI.Avalonia.UpstreamTests.Harness`) are the original ones where those compile. The others stand for the platform, the root and the devices of a test, and give FerroUI what a test sets up. They change no result: a test that needs another behaviour of FerroUI than an application gets stays a failure and is in the next section. Three helpers were wrong, which cost eight tests on Linux and five on macOS, where the order of the tests is another one:

- The platform of windows was a copy that did not place its popups, so a flyout at the pointer was at 0, 0. Now it is the original file.
- A timer of FerroUI that an earlier test left, as that of the text search of a list, was counted by a test that looks for one timer. They end with their test now, as the dispatcher of the original does.
- For the element around a window the tests got the window. They get that element now.

The own tests (`FerroUI.Avalonia.Tests`) are **176** (**176 passed, 0 failed** on both macOS and Linux). `FerroUI.Avalonia.DesktopTest` opens a window on a desktop, because headless tests run the jobs themselves and cannot show that nobody else does.

Two comparisons with the official packages cover what unit tests do not (20 December 2026). A gallery of 54 controls and 57 scenes of a large drawing application, built unchanged against both, are rendered and compared. 53 of the 54 controls have no difference, and the last has 0.10% of its pixels (a rotated text). In 56 of the 57 scenes at most 0.4% of the pixels differ, and in the last, 1.2%, the official rendering shows a ruler that is out of date.

### 14.4 Failing Upstream Tests and Their Reasons

No failure is an unknown one. The tables are those of the 14 that failed on 24 December; the reasons of all are in `reasons.json`. Each of these is one of three kinds, and what an application can notice of it has a row in `docs/porting/DEVIATIONS.md`, section FerroUI.DotNet. Where the behaviour can be checked another way, own test 140 does.

**The test needs that something is missing.** The services of the test have no keyboard, so in the original nothing gets the focus, and the test counts what is left. FerroUI always has a keyboard. In an application both sides give the focus.

| Test | What it finds |
|---|---|
| `SelectingItemsControlTests.Should_Apply_Selected_Pseudoclass_To_Correct_Item_When_Duplicate_Items_Are_Present` | `:focus-within` beside the pseudo classes it lists. The selected item is the right one (own test 140) |
| `ScrollViewerTests.BringIntoViewOnFocusChange_False_Does_Not_Scroll_Child_Control_Into_View_When_Focused` | It does not set the property it is about, so the viewer scrolls. Where it is set, it does not (own test 140) |
| `ListBoxTests.Clicking_Item_Should_Raise_BringIntoView_For_Correct_Control` | The item is brought into view twice, for the focus and for the selection. No other is (own test 140) |

**The test looks at how the original works inside.**

| Test | Reason |
|---|---|
| `SelectingItemsControlTests.MoveSelection_…` (3) | They make their controls on a thread of their own, to end one that hangs. The controls of FerroUI belong to one thread. On that, the three cases end with nothing selected (own test 140) |
| `GesturesTests.Hold_Should_Not_Raised_…` (2) | They want the timer of a press that has ended, to have it tick for nothing. FerroUI has stopped it. A press that ends or moves away is not held (own test 140) |
| `ListBoxTests.LayoutManager_Should_Measure_Arrange_All` | It reads private fields of the layout manager |
| `TopLevelTests.Impl_Input_Should_Pass_Input_To_InputManager` | It puts an input manager of its own into the services. FerroUI has its own, and gives it the input of a platform |
| `StyledElementTests.Adding_To_Logical_Tree_Raises_ResourcesChanged` | It puts the root of a tree below another element. FerroUI has a root in a window already. Another element hears of the resources once, when it comes into the tree of a window (own test 140) |
| `MathUtilitiesTests.Two_Equivalent_Double_Values_Are_Close` | `Math.Round` of this version of .NET gives 42.419999999999987 for a sum of the test that is to be 42.42. The part of it that calls FerroUI passes |

**The behaviour differs.**

| Test | Difference |
|---|---|
| `AutoCompleteBoxTests.Custom_FilterMode_Without_ItemFilter_Setting_Throws_Exception` | It wants an `Exception` and no class derived from it. FerroUI throws an `InvalidOperationException` with the same text |
| `DatePickerTests.Selector_ItemHeight_Change_Should_Update_Layout_State`, one of its two rows | A selector that does not loop is as much larger as its first and last item need to come to the middle |

### 14.5 Members Without Behaviour

None without a reason. 436 members of the public API only give a default or do nothing where the original does something. 90 entries of `bindings/dotnet/unanswered.json` say why that is right for them, and `scripts/dotnet_unanswered.py --check` fails for one that has no entry. Those an application may miss have a row in `DEVIATIONS.md` too.

### 14.6 Performance

Measured on 20 December 2026 on an Apple M3 Pro at 60 Hz with .NET 11, native library `dist-unwind`, applications compiled ahead of time. "Before" is this branch before round 8. The official packages ran in turns with FerroUI.DotNet.

**TreeDataGrid**, its own benchmarks, compiled once and run on each set of libraries. Median of one operation in microseconds, `NeutralSource=false`:

| Benchmark | Before | Now | Official 12.2.1 |
|---|---:|---:|---:|
| Vertical small scrolls | 81.6 | 2.8 | 19.2 |
| Vertical row scrolls | 160.4 | 16.7 | 34.2 |
| Vertical jitter scrolls | 767.4 | 105.8 | 98.6 |
| Horizontal small scrolls | 69.4 | 4.6 | 19.2 |
| Horizontal column scrolls | 668.8 | 182.4 | 168.1 |
| Forced layouts without a change | 54.6 | 1.6 | 4.7 |
| Move rows | 199.5 | 16.0 | 21.2 |
| Insert and remove rows | 508.8 | 56.2 | 49.3 |
| Detach and attach again | laid out no rows | 483.6 | 907.3 |
| Create and lay out a grid | 4,137.4 | 2,820.1 | 2,241.6 |

Of the 22 scrolling benchmarks 16 are faster than with the official packages, up to 7.7 times. Slower are: creating a grid (26 to 27%), the two benchmarks that measure the widths of columns (16 to 37%), inserting and removing rows (13 to 14%) and scrolling by whole columns (8 to 11%).

**Whole application**, the comparison's program for these libraries (`benchmarks/comparison`), unchanged. Median of three launches, second start, 20 seconds:

| Screen | Frames per second: before / now / official | First frame: before / now / official | Memory: before / now / official |
|---|---|---|---|
| Gauntlet, tier 16 | 58.2 / 58.3 / 9.7 | 0.56 / 0.51 / 0.83 s | 596 / 591 / 663 MB |
| Still wall, tier 20 | 48.9 / 50.2 / 12.8 | 3.71 / 3.28 / 8.65 s | 2,084 / 2,160 / 2,838 MB |
| Patchwork, tier 17 | 53.5 / 54.1 / 5.3 | 1.29 / 1.09 / 2.38 s | 1,126 / 1,155 / 1,115 MB |
| Patchwork, tier 20 | 33.3 / 32.5 / 2.8 | 2.12 / 1.72 / 4.36 s | 1,454 / 1,750 / 1,862 MB |

The patchwork needs more memory than before (20% at tier 20) and 7 to 8% more processor time per frame. Its lists ask for new rows without recycling them. The elements of FerroUI behind those that are gone waited for a full collection, which came only every ten seconds: the collector of .NET saw the small object in front of each, not the element. Since then it is told of elements that left the tree (`FerroHandleRegistry.ElementLeft`). Measured in turns with the version of the table, tier 20 takes 1,540 instead of 1,754 MB, at 32.0 instead of 32.5 frames per second; the start does not change. Own test 38 counts the elements that are gone and still live.

The application is 1.0 MB larger (77.6 MB with its libraries, stripped).

**Lesson.** A draft of this round took 9.7 instead of 3.7 seconds to show the still wall: a search in a list for each child is quadratic in the number of children, and no test had anywhere near the 58,696 tiles of that screen. Own test 37 adds, shows, changes and removes 4,000 and 16,000 children and fails when the time grows out of proportion.
