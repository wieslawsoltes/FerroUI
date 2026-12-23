# FerroUI.DotNet & FerroUI.SkiaSharp — Multi-Platform Granular Native Dependencies & NuGet Packaging Guide

> **Single Source of Truth:** [`bindings/native-platforms.json`](../bindings/native-platforms.json)
> **Build & Verify Engine:** [`scripts/native_build.py`](../scripts/native_build.py)
> **NuGet Assembler:** [`scripts/pack_nuget_suite.py`](../scripts/pack_nuget_suite.py)
> **Topological Publisher:** [`scripts/push_nuget_suite.py`](../scripts/push_nuget_suite.py)
> **Multi-Platform Release CI:** [`.github/workflows/nuget.yml`](../.github/workflows/nuget.yml)

`FerroUI.DotNet` and `FerroUI.SkiaSharp` ship prebuilt native C ABI libraries as **granular NuGet dependency packages** across every platform FerroUI supports (6 Desktop RIDs, 5 Mobile RIDs, and Browser WebAssembly) plus **slim zero-Skia renderer flavors**, so `.NET 11` consumers never need Rust, Cargo, C++, or platform SDK toolchains installed to run or publish apps.

What to choose for an application, and how to build the native library yourself: [dotnet-build-configuration.md](dotnet-build-configuration.md).

---

## 1. Supported 12-Platform Matrix & Flavors

Every platform RID, Rust target triple, GitHub runner, NuGet platform TFM, artifact layout, binary CPU header ID, and expected prebuilt `skia-bindings` GPU feature set is declared once in `bindings/native-platforms.json`:

| RID | OS Group | NuGet TFM | Rust Target | Artifact | Default Profile | Available Flavors (`FerroUI.DotNet.Native.*`) |
|---|---|---|---|---|---|---|
| `linux-x64` | Linux | `net11.0` | `x86_64-unknown-linux-gnu` | `runtimes/linux-x64/native/libferroui_*.so` | `dist` | `full`, `vello`, `headless`, `progpu` |
| `linux-arm64` | Linux | `net11.0` | `aarch64-unknown-linux-gnu` | `runtimes/linux-arm64/native/libferroui_*.so` | `dist` | `full`, `vello`, `headless`, `progpu` |
| `win-x64` | Windows | `net11.0-windows7.0` | `x86_64-pc-windows-msvc` | `runtimes/win-x64/native/ferroui_*.dll` | `dist` | `full`, `direct2d`, `vello`, `headless`, `progpu` |
| `win-arm64` | Windows | `net11.0-windows7.0` | `aarch64-pc-windows-msvc` | `runtimes/win-arm64/native/ferroui_*.dll` | `dist` | `full`, `direct2d`, `vello`, `headless`, `progpu` |
| `osx-arm64` | macOS | `net11.0-macos12.0` | `aarch64-apple-darwin` | `runtimes/osx-arm64/native/libferroui_*.dylib` | `dist` | `full`, `quartz`, `vello`, `headless`, `progpu` |
| `osx-x64` | macOS | `net11.0-macos12.0` | `x86_64-apple-darwin` | `runtimes/osx-x64/native/libferroui_*.dylib` | `dist` | `full`, `quartz`, `vello`, `headless`, `progpu` |
| `android-arm64` | Android | `net11.0-android26.0` | `aarch64-linux-android` | `runtimes/android-arm64/native/libferroui_*.so` + `buildTransitive/` `<AndroidNativeLibrary>` | `dist` | `full`, `vello`, `progpu` |
| `android-arm` | Android | `net11.0-android26.0` | `armv7-linux-androideabi` | `runtimes/android-arm/native/libferroui_*.so` + `buildTransitive/` `<AndroidNativeLibrary>` (`armeabi-v7a`) | `dist` | `full`, `vello`, `progpu` |
| `android-x64` | Android | `net11.0-android26.0` | `x86_64-linux-android` | `runtimes/android-x64/native/libferroui_*.so` + `buildTransitive/` `<AndroidNativeLibrary>` | `dist` | `full`, `vello`, `progpu` |
| `ios-arm64` | iOS | `net11.0-ios15.0` | `aarch64-apple-ios` | `runtimes/ios-arm64/native/libferroui_*.a` + `buildTransitive/` `<NativeReference>` (Apple frameworks) | `dist` | `full`, `quartz`, `vello` |
| `iossimulator-arm64` | iOS | `net11.0-ios15.0` | `aarch64-apple-ios-sim` | `runtimes/iossimulator-arm64/native/libferroui_*.a` + `buildTransitive/` `<NativeReference>` | `dist` | `full`, `quartz`, `vello` |
| `browser-wasm` | Browser | `net11.0-browser1.0` | `wasm32-unknown-emscripten` | `build/wasm/libferroui_*.a` + `buildTransitive/` `<NativeFileReference>` | `browser-unwind` | `full`, `vello` |

### Granular Native Flavors

| Flavor | Package Pattern | Linked Renderer(s) | Skia Linked? | Ideal Use Case |
|---|---|---|---|---|
| **`full`** *(default)* | `FerroUI.DotNet.Native.<rid>` | Skia + Vello + OS windowing + all 5 themes + unified `ferroui-skia-capi` | Yes | General apps, full `Avalonia.Skia` & `FerroUI.SkiaSharp` interop |
| **`standard`** | `FerroUI.DotNet.Native.Standard.<rid>` | Skia + OS windowing + Fluent/Simple + unified `ferroui-skia-capi`; every control | Yes | Applications with the Fluent or the Simple theme; without the themes WinUI, Material and macOS and without Vello and Quartz. The release workflow does not build it yet |
| **`vello`** | `FerroUI.DotNet.Native.Vello.<rid>` | Pure-Rust Vello (CPU/Hybrid/GPU) + OS windowing + Fluent/Simple | **No (0 Skia)** | Lightweight desktop/mobile/browser apps without C++ Skia |
| **`headless`** | `FerroUI.DotNet.Native.Headless.<rid>` | Pure-Rust Vello CPU + Headless windowing + PNG capture | **No (0 Skia)** | Fast CI unit testing, server-side rendering, headless containers |
| **`direct2d`** | `FerroUI.DotNet.Native.Direct2D.<rid>` | Windows Direct2D + Win32 native D3D11 (`win-x64`, `win-arm64`) | **No (0 Skia)** | Native Windows renderer without ANGLE/Skia |
| **`quartz`** | `FerroUI.DotNet.Native.Quartz.<rid>` | Apple CoreGraphics/Quartz + Metal (`osx-*`, `ios*`) | **No (0 Skia)** | Native macOS/iOS renderer without Skia |
| **`progpu`** | `FerroUI.DotNet.Native.ProGpu.<rid>` | FerroUI ProGPU + OS windowing | **No (0 Skia)** | Hardware-accelerated ProGPU apps |

The feature sets `linked-<system>` are for the static library a program is linked with (`PublishAot`): everything of the full flavor but the
feature `all-types`, which keeps every class and every unit of the themes. A class is there when the program calls its entry
(`ferro_type_<class>`, [c-abi.md](c-abi.md), section 16). The packages do not have a library of this set yet.

---

## 2. Package Dependency Architecture

```mermaid
flowchart TD
    subgraph Managed["Managed .NET 11 Bait-and-Switch Packages"]
        AvCore["FerroUI.DotNet<br/>(Pure managed core, ZERO native deps)"]
        AvDesk["FerroUI.DotNet.Desktop<br/>(Desktop backends + FerroUI.SkiaSharp)"]
        AvHead["FerroUI.DotNet.Headless"]
        AvMob["FerroUI.DotNet.LinuxFramebuffer<br/>FerroUI.DotNet.Android / iOS / Browser"]
        SkiaPkg["FerroUI.SkiaSharp<br/>(Dual v3 3.119.4 & v4 4.159.0 + Graphite drop-in)"]
    end

    subgraph Umbrella["Tier 3: Smart TFM-Aware Umbrella & runtime.json"]
        AvNative["FerroUI.DotNet.Native<br/>(net11.0 -> Desktop; TFM-scoped OS groups)"]
        AvRuntime["FerroUI.DotNet.Native.Runtime<br/>(Pure runtime.json RID resolver)"]
        SkiaNative["FerroUI.SkiaSharp.Native<br/>(C ABI v3, shared by v3 & v4 managed packages)"]
        SkiaRuntime["FerroUI.SkiaSharp.Native.Runtime<br/>(Pure runtime.json RID resolver)"]
    end

    subgraph Groups["Tier 2: OS-Group & Flavor Meta-Packages"]
        AvDeskNat["FerroUI.DotNet.Native.Desktop"]
        AvOS["FerroUI.DotNet.Native.{Linux,Windows,macOS,Android,iOS,Browser}"]
        AvSlim["FerroUI.DotNet.Native.{Vello,Headless,Direct2D,Quartz,ProGpu}"]
        SkiaOS["FerroUI.SkiaSharp.Native.{Desktop,Linux,Windows,macOS,Android,iOS,Browser}"]
    end

    subgraph Leaves["Tier 1: Granular Per-RID Native Leaf Packages (across all 12 RIDs)"]
        AvRid["FerroUI.DotNet.Native.&lt;rid&gt;<br/>FerroUI.DotNet.Native.&lt;Flavor&gt;.&lt;rid&gt;"]
        SkiaRid["FerroUI.SkiaSharp.Native.&lt;rid&gt;"]
    end

    AvDesk --> AvCore
    AvDesk --> AvNative
    AvDesk --> SkiaPkg
    AvHead --> AvCore
    AvHead --> AvNative
    AvMob --> AvCore
    AvMob --> AvOS
    SkiaPkg --> SkiaNative

    AvNative --> AvDeskNat
    AvNative --> AvOS
    AvDeskNat --> AvOS
    AvOS --> AvRid
    AvRuntime -. "runtime.json (-r &lt;rid&gt;)" .-> AvRid
    AvSlim --> AvRid

    SkiaNative --> SkiaOS
    SkiaOS --> SkiaRid
    SkiaRuntime -. "runtime.json (-r &lt;rid&gt;)" .-> SkiaRid
```

A full 12-RID build produces **49 core native packages** (`12` DotNet full + `12` SkiaSharp full + `6` Headless + `1` Headless umbrella + `6` DotNet OS groups + `6` SkiaSharp OS groups + `2` Desktop + `2` Runtime + `2` Umbrella, plus the slim flavor packages that are enabled) plus **15 managed packages** (including both `FerroUI.SkiaSharp 3.119.4-ferroui.1` and `FerroUI.SkiaSharp 4.159.0-ferroui.1` sharing `FerroUI.SkiaSharp.Native.*` C ABI v3), all published in strict bottom-up topological dependency order via `scripts/push_nuget_suite.py`.

---

## 3. Consumer Usage Recipes (Zero Rust Toolchain Required)

### 3.1 Zero-Config Desktop Application (Recommended Default)
Works immediately with portable `dotnet run` or `dotnet publish -r <rid>` on Linux, Windows, and macOS (x64 & arm64):
```xml
<ItemGroup>
  <PackageReference Include="FerroUI.DotNet.Desktop" Version="12.2.1-ferroui.1" />
  <PackageReference Include="FerroUI.DotNet.Themes.Fluent" Version="12.2.1-ferroui.1" />
</ItemGroup>
```

### 3.2 Granular Single-RID Packaging (Minimal Download Footprint)
`FerroUI.DotNet` carries **zero** native dependencies so you can pin a single target RID:
```xml
<ItemGroup>
  <PackageReference Include="FerroUI.DotNet" Version="12.2.1-ferroui.1" />
  <PackageReference Include="FerroUI.DotNet.Native.linux-x64" Version="12.2.1-ferroui.1" />
</ItemGroup>
```

### 3.3 Pure `runtime.json` RID-Scoped Restore & Publish
Downloads **only** the native `.nupkg` matching `-r <rid>` during `dotnet restore -r <rid>` / `dotnet publish -r <rid>`:
```xml
<ItemGroup>
  <PackageReference Include="FerroUI.DotNet" Version="12.2.1-ferroui.1" />
  <PackageReference Include="FerroUI.DotNet.Native.Runtime" Version="12.2.1-ferroui.1" />
</ItemGroup>
```

### 3.4 Slim Zero-Skia Headless CI Testing (`-39%` Package Size)
Runs headless UI tests with pure-Rust Vello and **zero Skia** linked:
```xml
<ItemGroup>
  <PackageReference Include="FerroUI.DotNet.Headless" Version="12.2.1-ferroui.1" />
  <PackageReference Include="FerroUI.DotNet.Native" Version="12.2.1-ferroui.1" ExcludeAssets="all" />
  <PackageReference Include="FerroUI.DotNet.Native.Headless.linux-x64" Version="12.2.1-ferroui.1" />
</ItemGroup>
```

### 3.5 Slim Zero-Skia Vello Desktop (`-29%` Package Size)
```xml
<ItemGroup>
  <PackageReference Include="FerroUI.DotNet" Version="12.2.1-ferroui.1" />
  <PackageReference Include="FerroUI.DotNet.Native.Vello.linux-x64" Version="12.2.1-ferroui.1" />
</ItemGroup>
```

### 3.6 Standalone `FerroUI.SkiaSharp` (Zero FerroUI.DotNet, Zero Upstream `libSkiaSharp`)
```xml
<ItemGroup>
  <PackageReference Include="FerroUI.SkiaSharp" Version="3.119.4-ferroui.1" />
</ItemGroup>
```

### 3.7 Mobile & Browser Workloads
- **Android (`net11.0-android26.0`):** `<PackageReference Include="FerroUI.DotNet.Android" Version="12.2.1-ferroui.1" />` (auto-wires `<AndroidNativeLibrary>` for `arm64-v8a`, `armeabi-v7a`, & `x86_64`)
- **iOS (`net11.0-ios15.0`):** `<PackageReference Include="FerroUI.DotNet.iOS" Version="12.2.1-ferroui.1" />` (auto-wires `<NativeReference>` static `.a` + Apple frameworks; loader resolves `__Internal`)
- **Browser (`net11.0-browser1.0`):** `<PackageReference Include="FerroUI.DotNet.Browser" Version="12.2.1-ferroui.1" />` (auto-wires `<NativeFileReference>` Emscripten `.a`; loader resolves `__Internal`)
- **Linux Framebuffer (`net11.0`):** `<PackageReference Include="FerroUI.DotNet.LinuxFramebuffer" Version="12.2.1-ferroui.1" />`

### 3.8 MSBuild Deployment Controls & NativeAOT
- **Filter portable native RIDs (`FerroUINativeRids`):**
  ```xml
  <PropertyGroup>
    <FerroUINativeRids>linux-x64;osx-arm64</FerroUINativeRids>
  </PropertyGroup>
  ```
- **Single-`.so` Unified Skia Deduplication (`FerroUIPruneStandaloneSkiaNative`):**
  When using `FerroUI.DotNet.Desktop` + `FerroUI.SkiaSharp`, `libferroui_avalonia` already embeds the unified `ferroui-skia-capi` C++ runtime. Set `<FerroUIPruneStandaloneSkiaNative>true</FerroUIPruneStandaloneSkiaNative>` to prune redundant `libferroui_skia_capi` from build/publish outputs while keeping both FerroUI.DotNet and `SkiaSharp` working through the single unified native library.
- **NativeAOT Static Linking:** When publishing with `<PublishAot>true</PublishAot>` and a staged `.a`/`.lib` archive is present, `FerroUI.DotNet.Deploy.targets` and `FerroUI.SkiaSharp.targets` automatically wire `<DirectPInvoke>` + `<NativeLibrary>`, and both `FerroNative` and `FerroSkiaNative` probe `NativeLibrary.GetMainProgramHandle()` (`__Internal`) before filesystem paths.

---

## 4. Verified Native Payload Sizes (`linux-x64`, `release-unwind`) & E2E Consumer Matrix

Measured on real stripped `linux-x64` (`release-unwind`) native binaries and packed `.nupkg` archives:

| Package | Flavor / Features | Raw Stripped `.so` | Compressed `.nupkg` | Size vs `full` |
|---|---|---:|---:|---:|
| `FerroUI.DotNet.Native.linux-x64` | `full` (`all-linux`: Skia + Vello + X11/Wayland/LinuxFB/Headless + 5 themes + unified Skia C ABI) | `92.66 MB` | **`31 MB`** | Baseline |
| `FerroUI.DotNet.Native.Vello.linux-x64` | `vello` (`slim-vello-linux`: zero Skia, X11/Wayland/LinuxFB + Vello) | `64.05 MB` | **`22 MB`** | **-29% `.nupkg` (-30.9% raw)** |
| `FerroUI.DotNet.Native.Headless.linux-x64` | `headless` (`slim-headless`: zero Skia, headless Vello CPU + PNG) | `55.56 MB` | **`19 MB`** | **-39% `.nupkg` (-40.0% raw)** |
| `FerroUI.SkiaSharp.Native.linux-x64` | `full` (`ferroui-skia-capi` standalone) | `3.97 MB` | **`1.8 MB`** | vs ~11 MB upstream `libSkiaSharp.so` |
| Native meta-packages (`Native`, `Desktop`, `Linux`, `Runtime`, `Vello`, `Headless`) | Dependency / `runtime.json` graph only | — | **`2.1–2.5 KB`** | Metadata only |

The packages are built with `dist` now: whole-program optimization, one unit, no unwinding, themes and other cold crates for size. On macOS arm64 the flavor `standard` had 36,221,048 bytes before the optimization of the whole program worked ([binary-size.md](binary-size.md), section 3.8); its size with it is not measured yet. The numbers of the table are older and for Linux; with `dist` no flavor has been measured there. `browser-wasm` keeps `browser-unwind`: the link of a module for .NET needs exceptions.

### 7 / 7 Real Zero-Build `.NET 11` Consumer Integration Tests (Executed from `/tmp`, Outside Repo)

All 7 end-to-end consumer projects were built and executed from `/tmp/ferroui_e2e_consumers` with isolated `NUGET_PACKAGES` caches and zero ambient `FERROUI_*` environment variables (making workspace `target/` physically unreachable):

| # | Consumer Scenario | Verified Assertions | Result |
|---:|---|---|---|
| 1 | Zero-Config Desktop (`FerroUI.DotNet.Desktop` + `Headless` + `Themes.Fluent`) | Loaded packaged `runtimes/linux-x64/native/libferroui_avalonia.so`; `caps=0x7FF4C3F`; captured `320×180` window + `SKSurface` PNG (`2,129 B`) via unified Skia | **PASS** |
| 2 | Granular Single-RID (`FerroUI.DotNet` + `Native.linux-x64` only) | Zero extra native deps; loaded `runtimes/linux-x64/native/libferroui_avalonia.so` (ABI v4); `InitBackend(Headless, VelloCpu, Fluent) == 0` | **PASS** |
| 3 | Pure `runtime.json` RID Publish (`FerroUI.DotNet` + `Native.Runtime`, `publish -r linux-x64`) | NuGet auto-resolved `Native.linux-x64` via `runtime.json`; placed `publish/libferroui_avalonia.so`; ran cleanly (`caps=0x7FF4C3F`) | **PASS** |
| 4 | Slim Zero-Skia Headless (`Headless` + `Native` excluded + `Native.Headless.linux-x64`) | `caps=0x1A3002F` (**0 Skia, 0 Skia C ABI, 0 X11/Wayland**); rendered `240×120` window with **`28,800` non-blank Vello pixels** | **PASS** |
| 5 | Slim Zero-Skia Vello Desktop (`FerroUI.DotNet` + `Native.Vello.linux-x64`) | `caps=0x1A34C2F` (**0 Skia**; X11 + Wayland + LinuxFB + Vello active); initialized cleanly | **PASS** |
| 6 | Standalone `FerroUI.SkiaSharp` (zero FerroUI.DotNet) | Loaded packaged `libferroui_skia_capi.so`; encoded `1,000 B` PNG; **0 `libSkiaSharp.so`** | **PASS** |
| 7 | Upstream Conflict Bait-and-Switch + `FerroUIPruneStandaloneSkiaNative=true` + `FerroUINativeRids` | With explicit upstream packages `12.2.1` + `SkiaSharp 3.119.0` + `SkiaSharp.NativeAssets.Linux.NoDependencies`: **0 `libSkiaSharp.so`** in default publish; **0 `libSkiaSharp.so` AND 0 `libferroui_skia_capi.so`** with `FerroUIPruneStandaloneSkiaNative=true` (both FerroUI.DotNet & `SKSurface` run on unified `libferroui_avalonia.so`); `FerroUINativeRids=win-x64` cleanly pruned `linux-x64` `.so` | **PASS** |

---

## 5. Maintainer Build, Verify, Pack & Publish Workflows

### Local Build & Pack (Host RID + Optional Flavors)
```bash
# 1. Build & verify host native binaries (including prebuilt skia-bindings feature check)
python3 scripts/native_build.py build \
  --rid linux-x64 --crate both --flavor full,vello,headless \
  --check-skia-features --out ./stage

python3 scripts/native_build.py verify --stage ./stage --require-rids linux-x64

# 2. Assemble all granular native, meta, runtime.json & managed bait-and-switch NuGets
python3 scripts/pack_nuget_suite.py \
  --native-stage ./stage --out ./nupkgs --config Release --require-rids linux-x64

# 3. Verify SHA-256 digests and bottom-up DAG push order (dry-run)
python3 scripts/push_nuget_suite.py --dir ./nupkgs --dry-run

# Or use the backwards-compatible wrapper scripts:
FERRO_NATIVE_RIDS=linux-x64 FERRO_NATIVE_FLAVORS=full,vello,headless \
  bash scripts/pack_dotnet_packages.sh ./nupkgs
```

### Multi-Platform GitHub Actions Release (`.github/workflows/nuget.yml`)
- **Zero PR CI Cost:** Triggered exclusively on `workflow_dispatch` (configurable `rids`, `flavors`, `profile`, `publish`) and release tags (`dotnet-v*`).
- **Pipeline:**
  1. `build-native-desktop` (parallel 6-RID matrix across `ubuntu-latest`, `ubuntu-24.04-arm`, `windows-latest`, `windows-11-arm`, `macos-15`, `macos-15-intel`) + `build-native-mobile-browser` (parallel 5-RID matrix for Android NDK, iOS device/simulator, Emscripten WASM).
  2. `pack-nuget`: downloads all staged native artifacts, verifies every binary header/CPU architecture/SHA-256/ABI export (`native_build.py verify`), builds `.NET 11` managed assemblies, and packs the complete multi-platform NuGet suite + `SHA256SUMS.txt` + `nuget-release-manifest.json`.
  3. `smoke-test-nuget`: matrix on clean runners (`linux-x64`, `linux-arm64`, `win-x64`, `osx-arm64`) **without any Rust toolchain** proving zero-build `.NET 11` NuGet consumption.
  4. `publish-nuget`: gated behind GitHub `nuget` environment approval, executing `scripts/push_nuget_suite.py --source https://api.nuget.org/v3/index.json --skip-duplicate`.
