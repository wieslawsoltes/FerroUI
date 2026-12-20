# FerroUI.Avalonia (.NET 11)

**100% API- and binary-compatible Avalonia `12.2.1` framework shim for .NET 11 (`net11.0`)**, automatically generated from upstream Avalonia metadata and `bindings/model/ferroui-api.json`, powered underneath by **FerroUI's fastest shared-memory Rust C ABI**, exposing **all FerroUI windowing & rendering backends** and **all 184 FerroUI workspace crates**.

## Architecture & Report

- Detailed architecture & mandatory requirements traceability: [`docs/avalonia-shim-architecture.md`](../../docs/avalonia-shim-architecture.md)
- Map of the boundary between .NET and FerroUI, with diagrams, costs, lifetimes, and links to code and proofs: [`docs/avalonia-boundary-map.md`](../../docs/avalonia-boundary-map.md)
- Verification, ApiCompat, ControlCatalog & benchmark report: [`docs/avalonia-shim-report.md`](../../docs/avalonia-shim-report.md)

## Rules for Contributions

No hacks in C# to pass tests, nothing that bypasses the C ABI, shared memory instead of copies, and the fastest algorithm: the mandatory rules are in [`docs/avalonia-shim-architecture.md`, section 2.1](../../docs/avalonia-shim-architecture.md#21-mandatory-rules-for-every-change). A change of a boundary changes the model in `formal/FerroLean/Bindings/Avalonia`, the code and [the map](../../docs/avalonia-boundary-map.md) in one commit.

## Quick Start (Drop-In NuGet Replacement)

Replace `Avalonia.*` package references with `FerroUI.Avalonia.*`:

```xml
<ItemGroup>
  <PackageReference Include="FerroUI.Avalonia" Version="12.2.1-ferroui.1" />
  <PackageReference Include="FerroUI.Avalonia.Desktop" Version="12.2.1-ferroui.1" />
  <PackageReference Include="FerroUI.Avalonia.Themes.Fluent" Version="12.2.1-ferroui.1" />
  <PackageReference Include="FerroUI.Avalonia.Fonts.Inter" Version="12.2.1-ferroui.1" />
  <PackageReference Include="FerroUI.Avalonia.Controls.ColorPicker" Version="12.2.1-ferroui.1" />
  <!-- Optional FerroUI extensions -->
  <PackageReference Include="FerroUI.Avalonia.Backends" Version="12.2.1-ferroui.1" />
  <PackageReference Include="FerroUI.Avalonia.Themes.Extras" Version="12.2.1-ferroui.1" />
  <PackageReference Include="FerroUI.Avalonia.Crates" Version="12.2.1-ferroui.1" />
</ItemGroup>
```

Standard Avalonia code (`Application`, `AppBuilder`, `Window`, `UserControl`, `.axaml`, `AvaloniaXamlLoader`, `Binding`, `MultiBinding`, `FluentTheme`, `SimpleTheme`, `ColorPicker`, custom `Control.Render(DrawingContext)`, `Avalonia.Headless`) works **unchanged** — including pre-compiled third-party libraries built against official `Avalonia 12.2.1` (`PublicKeyToken=c8d484a7012f9a8b`).

## Selecting FerroUI Windowing & Rendering Backends

```csharp
using Avalonia;
using FerroUI.Avalonia.Backends;
using FerroUI.Avalonia.Interop;

AppBuilder.Configure<App>()
    .UseFerroUI(opts =>
    {
        opts.Windowing = FerroWindowingBackend.Auto;   // Headless, X11, Wayland, Win32, MacOSNative, Android, IOS, Browser, LinuxFramebuffer, HeadlessVnc, WinUI
        opts.Renderer  = FerroRenderingBackend.VelloCpu; // Auto, Skia, VelloCpu, VelloHybrid, VelloGpu, ProGPU, ProGPURust, Quartz, Direct2D, Vulkan, Metal, OpenGL, HeadlessStub
        opts.Theme     = FerroThemeKind.Fluent;        // Fluent, Simple, WinUI, Material, MacOS
    })
    .WithInterFont()
    .StartWithClassicDesktopLifetime(args);
```

## Accessing All 184 FerroUI Workspace Crates

```csharp
using FerroUI.Avalonia.Crates;

Console.WriteLine($"Crates={FerroWorkspace.TotalCrates}, Types={FerroWorkspace.TotalPublicTypes}");
var gridCrate = FerroWorkspace.FindCrate("ferroui-controls-treedatagrid");
using var handle = FerroWorkspace.CreateNativeObject("Button");
handle.SetString("Content", "Native FerroUI Crate Object");
```

## Shared-Memory Fast Paths

1. **Lock-free `FerroSharedSignals`** (`control.BindSharedSignal(RangeBase.ValueProperty)`): zero-P/Invoke, zero-allocation `Volatile`/`Interlocked` property updates.
2. **Batched `FerroSharedRing`** (`using (FerroSharedRing.GetOrInit().BeginBatch())`): 8-byte aligned shared-memory command ring flushed in one C ABI transition.
3. **Retained tree `FerroSharedFrameBuffer`**: single `ferro_frame_commit_bytes` retained-tree commit.
4. **Zero-copy headless framebuffer**: `window.CaptureRenderedFrame()` wraps FerroUI's native pixel buffer directly via `WriteableBitmap.Lock()`.
5. **Single `[UnmanagedCallersOnly]` `FerroDispatcher`**: flat slot-table event dispatch with zero per-subscription `GCHandle` overhead.

## Building, Packing & Validating Locally

```bash
# 1. Build native shared-memory C ABI bridge (Release)
cargo build --release -p ferroui-avalonia-native

# 2. Get the source of Avalonia that the projects link (bindings/avalonia/links.props)
git submodule update --init --checkout --depth 1 third_party/Avalonia

# 3. Build all 36 .NET 11 shim & tooling projects
dotnet build bindings/avalonia/FerroUI.Avalonia.slnx -c Release

# 4. Pack all 11 bait-and-switch NuGet packages
./scripts/pack_avalonia_shim.sh bindings/avalonia/artifacts/nuget

# 5. Run 15-category runtime & shared-memory test suite
dotnet run --project bindings/avalonia/tests/FerroUI.Avalonia.Tests/FerroUI.Avalonia.Tests.csproj -c Release

# 6. Run Avalonia ControlCatalog headless validation (consuming packed NuGet packages)
dotnet run --project bindings/avalonia/samples/ControlCatalog/ControlCatalog.csproj -c Release -- --validate-headless

# 7. Run .NET 11 shared-memory & shim benchmarks (FerroUI CAPI gate protocol)
dotnet run --project bindings/avalonia/benchmarks/FerroUI.Avalonia.Benchmarks/FerroUI.Avalonia.Benchmarks.csproj -c Release
```
