# FerroUI.Avalonia (.NET 11)

**100% API- and binary-compatible Avalonia `12.2.1` framework shim for .NET 11 (`net11.0`)**, automatically generated from upstream Avalonia metadata and `bindings/model/ferroui-api.json`, powered underneath by **FerroUI's fastest shared-memory Rust C ABI**, exposing **all FerroUI windowing & rendering backends** and a catalog of **every FerroUI workspace crate**.

FerroUI is the engine: it has the values, styles, trees, layout, input, animations and drawing of every element. What runs in .NET is the application, the expressions of its bindings, and the original source of what exists in .NET only.

## Architecture & Report

- Architecture, rules and requirements: [`docs/avalonia-shim-architecture.md`](../../docs/avalonia-shim-architecture.md); who owns the trees and the objects in them: [section 3.6](../../docs/avalonia-shim-architecture.md#36-the-trees-are-ferrouis)
- Map of the boundary between .NET and FerroUI, with diagrams, costs, lifetimes, and links to code and proofs: [`docs/avalonia-boundary-map.md`](../../docs/avalonia-boundary-map.md)
- Performance against the official packages, what is slower and what comes next: [`docs/performance-review.md`](../../docs/performance-review.md)
- How to build an application small or fast, and the native library yourself: [`docs/avalonia-build-configuration.md`](../../docs/avalonia-build-configuration.md)
- What differs from the original: [`docs/porting/DEVIATIONS.md`](../../docs/porting/DEVIATIONS.md#ferrouiavalonia-bindingsavalonia)
- Verification, ApiCompat, ControlCatalog & benchmark report: [`docs/avalonia-shim-report.md`](../../docs/avalonia-shim-report.md)

## Rules for Contributions

No hacks in C# to pass tests, nothing that bypasses the C ABI, shared memory instead of copies, and the fastest algorithm: the mandatory rules are in [`docs/avalonia-shim-architecture.md`, section 2.1](../../docs/avalonia-shim-architecture.md#21-mandatory-rules-for-every-change). How to add a member, a hook, a read or a value, and which check fails when a step is missing, is [the guide in section 8](../../docs/avalonia-shim-architecture.md#8-a-guide-for-contributors). A change of a boundary changes the model in `formal/FerroLean/Bindings/Avalonia`, the code and [the map](../../docs/avalonia-boundary-map.md) in one commit.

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
        opts.Renderer  = FerroRenderingBackend.Auto;   // Skia, VelloCpu, VelloHybrid, VelloGpu, ProGPU, ProGPURust, Quartz, Direct2D, Vulkan, Metal, OpenGL, HeadlessStub
        opts.Theme     = FerroThemeKind.Fluent;        // Fluent, Simple, WinUI, Material, MacOS
    })
    .WithInterFont()
    .StartWithClassicDesktopLifetime(args);
```

`opts.Theme` is for an application that adds no theme to its styles. One with `<FluentTheme />` in its `Application.Styles` has that one, and no other is made. A theme works where it is: in the styles of the application, of a window, or of any control.

## Accessing the FerroUI Workspace Crates

```csharp
using FerroUI.Avalonia.Crates;

Console.WriteLine($"Crates={FerroWorkspace.TotalCrates}, Types={FerroWorkspace.TotalPublicTypes}");
var gridCrate = FerroWorkspace.FindCrate("ferroui-controls-treedatagrid");
using var handle = FerroWorkspace.CreateNativeObject("Button");
handle.SetString("Content", "Native FerroUI Crate Object");
```

## Shared Memory

What the packages use themselves, without anything to do for an application:

1. **Values of properties** lie in the object of FerroUI. .NET reads them there without a call, and writes them there unless FerroUI itself has to hear of the change. Handlers of .NET are told in .NET.
2. **Who is above and below an element**, its bounds and its state are read with calls that call nobody and need no transition of the collector.
3. **Drawings** of a `Render` override are records in a ring (`FerroSharedRing`) that crosses with one call.
4. **Events of FerroUI** come through one `[UnmanagedCallersOnly]` function and a table of slots, without a `GCHandle` for each subscription.

What an application can use directly:

1. **`FerroSharedSignals.Bind<T>(handle, property)`**: a number written from any thread with `Volatile` and `Interlocked`, without a call.
2. **`FerroSharedFrameBuffer`**: a retained tree committed with one `ferro_frame_commit_bytes`.
3. **The frame of a headless window**: `FerroNative.Capture` gives the address of its pixels, without a copy, until the next capture; `window.CaptureRenderedFrame()` copies them into a bitmap to keep.

## Building, Packing & Validating Locally

```bash
# 1. Build native shared-memory C ABI bridge (Release)
cargo build --release -p ferroui-avalonia-native

# 2. Get the source of Avalonia that the projects link (bindings/avalonia/links.props)
git submodule update --init --checkout --depth 1 third_party/Avalonia

# 3. Build all .NET 11 shim & tooling projects
dotnet build bindings/avalonia/FerroUI.Avalonia.slnx -c Release

# 4. Pack the NuGet packages (python3 scripts/release/nuget_packages.py list)
./scripts/pack_avalonia_shim.sh bindings/avalonia/artifacts/nuget

# 5. Run the own tests (77)
dotnet run --project bindings/avalonia/tests/FerroUI.Avalonia.Tests/FerroUI.Avalonia.Tests.csproj -c Release

# 6. Run Avalonia ControlCatalog headless validation (consuming packed NuGet packages)
dotnet run --project bindings/avalonia/samples/ControlCatalog/ControlCatalog.csproj -c Release -- --validate-headless

# 7. Run .NET 11 shared-memory & shim benchmarks (FerroUI CAPI gate protocol)
dotnet run --project bindings/avalonia/benchmarks/FerroUI.Avalonia.Benchmarks/FerroUI.Avalonia.Benchmarks.csproj -c Release

# 8. Count the calls and bytes of each operation against their budgets (README.md of that folder)
bindings/avalonia/benchmarks/FerroUI.Avalonia.Budgets/run.sh <library> budgets
```
