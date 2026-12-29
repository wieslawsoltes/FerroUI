# FerroUI.DotNet (.NET 11)

**FerroUI.DotNet (`net11.0`)** is a high-performance cross-platform .NET UI framework for C# and XAML applications, powered underneath by **FerroUI's shared-memory Rust C ABI**, exposing **all FerroUI windowing & rendering backends** and a catalog of **every FerroUI workspace crate**.

FerroUI is the engine: it has the values, styles, trees, layout, input, animations and drawing of every element. What runs in .NET is the application, the expressions of its bindings, and managed runtime helpers.

## Architecture & Report

- Architecture, rules and requirements: [`docs/dotnet-architecture.md`](../../docs/dotnet-architecture.md); who owns the trees and the objects in them: [section 3.6](../../docs/dotnet-architecture.md#36-the-trees-are-ferrouis)
- Map of the boundary between .NET and FerroUI, with diagrams, costs, lifetimes, and links to code and proofs: [`docs/dotnet-boundary-map.md`](../../docs/dotnet-boundary-map.md)
- Performance review, what is slower and what comes next: [`docs/performance-review.md`](../../docs/performance-review.md)
- How to build an application small or fast, and the native library yourself: [`docs/dotnet-build-configuration.md`](../../docs/dotnet-build-configuration.md)
- Notes and deviations: [`docs/porting/DEVIATIONS.md`](../../docs/porting/DEVIATIONS.md#ferrouidotnet-bindingsdotnet)
- Verification, ControlCatalog & benchmark report: [`docs/dotnet-report.md`](../../docs/dotnet-report.md)

## Rules for Contributions

No hacks in C# to pass tests, nothing that bypasses the C ABI, shared memory instead of copies, and the fastest algorithm: the mandatory rules are in [`docs/dotnet-architecture.md`, section 2.1](../../docs/dotnet-architecture.md#21-mandatory-rules-for-every-change). How to add a member, a hook, a read or a value, and which check fails when a step is missing, is [the guide in section 8](../../docs/dotnet-architecture.md#8-a-guide-for-contributors). A change of a boundary changes the model in `formal/FerroLean/Bindings/DotNet`, the code and [the map](../../docs/dotnet-boundary-map.md) in one commit.

## Quick Start

Reference the `FerroUI.DotNet.*` NuGet packages:

```xml
<ItemGroup>
  <PackageReference Include="FerroUI.DotNet" Version="0.7.0-preview.1" />
  <PackageReference Include="FerroUI.DotNet.Desktop" Version="0.7.0-preview.1" />
  <PackageReference Include="FerroUI.DotNet.Themes.Fluent" Version="0.7.0-preview.1" />
  <PackageReference Include="FerroUI.DotNet.Fonts.Inter" Version="0.7.0-preview.1" />
  <PackageReference Include="FerroUI.DotNet.Controls.ColorPicker" Version="0.7.0-preview.1" />
  <!-- Optional FerroUI extensions -->
  <PackageReference Include="FerroUI.DotNet.Backends" Version="0.7.0-preview.1" />
  <PackageReference Include="FerroUI.DotNet.Themes.Extras" Version="0.7.0-preview.1" />
  <PackageReference Include="FerroUI.DotNet.Crates" Version="0.7.0-preview.1" />
</ItemGroup>
```

Applications use the `FerroUI.*` namespaces (`FerroObject`, `FerroProperty`, `Application`, `AppBuilder`, `Window`, `UserControl`, `.axaml` with `xmlns="https://github.com/ferroui"`, `FerroXamlLoader`, `Binding`, `MultiBinding`, `FluentTheme`, `SimpleTheme`, `ColorPicker`, custom `Control.Render(DrawingContext)`, `FerroUI.Headless`) and asset URIs (`ferres://`), signed with `FerroUIPublicKey.snk` (`PublicKeyToken=c6477e4176453e51`).

## Selecting FerroUI Windowing & Rendering Backends

```csharp
using FerroUI;
using FerroUI.DotNet.Backends;
using FerroUI.DotNet.Interop;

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
using FerroUI.DotNet.Crates;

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

## Custom Projection Profiles

`FerroUI.DotNet.Generator` is profile-driven (`--profile <path>`). By supplying a custom JSON profile and `--emit-projects --out <dir>`, the generator can emit a complete solution, `.csproj` files, assembly names, package IDs, root namespaces, core type prefixes, XML namespaces, asset URI schemes, and strong-name signing keys targeting any custom projection identity.

## Building, Packing & Validating Locally

```bash
# 1. Build native shared-memory C ABI bridge (Release)
cargo build --release -p ferroui-dotnet-native

# 2. Build all .NET 11 projects
dotnet build bindings/dotnet/FerroUI.DotNet.slnx -c Release

# 3. Pack the NuGet packages (python3 scripts/release/nuget_packages.py list)
./scripts/pack_dotnet_packages.sh bindings/dotnet/artifacts/nuget

# 4. Run the test suite
dotnet run --project bindings/dotnet/tests/FerroUI.DotNet.Tests/FerroUI.DotNet.Tests.csproj -c Release

# 5. Run ControlCatalog headless validation (consuming packed NuGet packages)
dotnet run --project bindings/dotnet/samples/ControlCatalog/ControlCatalog.csproj -c Release -- --validate-headless

# 6. Run .NET 11 shared-memory & runtime benchmarks
dotnet run --project bindings/dotnet/benchmarks/FerroUI.DotNet.Benchmarks/FerroUI.DotNet.Benchmarks.csproj -c Release

# 7. Count the calls and bytes of each operation against their budgets (README.md of that folder)
bindings/dotnet/benchmarks/FerroUI.DotNet.Budgets/run.sh <library> budgets
```
