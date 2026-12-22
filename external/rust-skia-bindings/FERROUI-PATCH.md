# Graphite Metal ownership hotfix

This directory preserves the published MIT-licensed `skia-bindings` 0.153.3
crate, including its authors, version and original VCS metadata. The original
crate SHA-256 is
`eb325787c91b3f6c34a7c6f2b8a2297b20292d733ca53a08c233e5028aec49af`.
Its Skia source revision is `m153-0.101.2`.

The reviewed source change is in
`patches/graphite-metal-ownership.patch`. Graphite's Metal backend uses manual
reference counting. Its pipeline creation passed retained shader functions,
a retained vertex descriptor and a retained color attachment to owning
properties without balancing the caller's references. The fix adopts those
four references with Skia's existing `sk_cfp` helper.

`build_support/graphite_metal_lifetime.rs` applies the two exact source hunks
idempotently and rejects an unknown/partially changed dependency. macOS and iOS
Graphite/Metal builds bypass the affected upstream published binary archives and
build this source fix (or accept a custom `SKIA_BINARIES_URL` /
`SKIA_LIBRARY_SEARCH_PATH` archive only when it carries the
`graphite_metal_ownership.txt` verification marker). Other target/backend
selections retain upstream download and build behavior. This patch does not
enable ARC for Graphite: its other ownership helpers require manual reference
counting.

macOS source builds require Xcode command-line tools, Python and Ninja. Upstream
`SKIA_SOURCE_DIR` and `SKIA_NINJA_COMMAND` overrides remain available. Supplying
`SKIA_LIBRARY_SEARCH_PATH` deliberately imports a caller-managed archive; that
archive must include the same fix before claiming this profile's acceptance.

When it applies the fix, the build script also passes `graphite_metal_ownership=fixed` to the
crates that depend on the binding (`links = "skia"`): `ferroui-skia` reads it as
`DEP_SKIA_GRAPHITE_METAL_OWNERSHIP`, warns at build time and logs at run time when it is missing,
and answers `ferroui_skia::graphite_metal_ownership_fixed()` with it (#622). An application built
from the published crates takes the fix with a `[patch.crates-io]` of its own (`docs/apps.md`,
"The Graphite Metal ownership fix"). Both macOS (`darwin`) and iOS (`ios` device, simulator, and
Catalyst) Graphite/Metal builds apply this fix and write `graphite_metal_ownership.txt` into the
output directory (included when exporting prebuilt archives).

## How the published crates use it

`skia-bindings` is rust-skia's crate name, so this copy is never published to crates.io: it stays
excluded from the FerroUI workspace and `publish = false`. The published FerroUI crates depend on
`skia-bindings` and `skia-safe` 0.153.3 from crates.io, exactly as written in their manifests
(`ferroui-skia` requires `skia-bindings = "=0.153.3"`), and take the fix only where the
application's root manifest replaces the binding:

```toml
[patch.crates-io]
skia-bindings = { path = "third_party/skia-bindings" }
```

The binding for that patch is the one of the FerroUI release the application uses. Each release
publishes it as a file of its GitHub release, `skia-bindings-0.153.3-ferroui-<version>.tar.gz`, with
its SHA-256, made by `scripts/release/skia_bindings_archive.py` from this folder at the commit of the
release. The application unpacks it into `third_party/` (it unpacks as `skia-bindings/`); an
application with FerroUI as a submodule gets the patch from `sync-workspace.py` instead. The steps
are in `docs/apps.md`, "The Graphite Metal ownership fix". `skia_bindings_archive.py --check`, which
CI runs, keeps the version of this copy, of `ferroui-skia`'s requirement and of `Cargo.lock` equal.

Cargo applies a `[patch]` only in the workspace that declares it, so nothing a published crate
states can apply it for the application. The changes are offered upstream from `upstream/` so that
a released `skia-bindings` can take the place of this copy.

Measured failures, attribution and native reruns are recorded in
`docs/media/MACOS-VERIFICATION.md` in the repository. Retest the resize/reset
soak before removing this patch or changing the pinned Skia revision.

## Graphite Vulkan backend textures and portable Graphite shims

`src/graphite.cpp` adds two groups of C shims compiled directly against Skia's own headers
(signaled to dependent crates via `cargo:graphite_shims=1` -> `DEP_SKIA_GRAPHITE_SHIMS=1`):

1. **Portable Graphite context/precompile/executor shims** (all Graphite backends: Metal, Vulkan,
   and Dawn; ABI-safe across clang, gcc, and Windows MSVC):
   - `C_Context_hasUnfinishedGpuWork` (`skgpu::graphite::Context::hasUnfinishedGpuWork`)
   - `C_SkExecutor_MakeMultiListFIFOThreadPool` / `C_SkExecutor_delete`
   - `C_Context_makePrecompileContext` / `C_PrecompileContext_precompile` / `C_PrecompileContext_delete`
   - `C_Graphite_SetPipelineCachingCallback` (bridges `ContextOptions::fPipelineCachingCallback`
     without exposing `std::string` or `sk_sp<SkData>` across the FFI boundary)
2. **Graphite Vulkan backend textures** (under `SK_VULKAN` only):
   - `C_BackendTextures_MakeVulkan` wraps `skgpu::graphite::BackendTextures::MakeVulkan`, so that
     FerroUI can draw with Graphite on a `VkImage` that `ferroui-vulkan` owns (a window image, a
     layer image; #1365). skia-safe 0.153.3 has no constructor of a Graphite backend texture for
     Vulkan. `build.rs` accepts a prebuilt `graphite` + `vulkan` binary archive only when its
     generated `bindings.rs` exports `C_BackendTextures_MakeVulkan`, and otherwise rebuilds from
     the patched Skia source so upstream unpatched archives cannot break linking. `ferroui-skia`
     calls it only with its feature `graphite-vulkan`, which is off by default: every other build
     is unchanged. Whether patched bindings ship in the published crates follows the owner's
     decision on #622.

## Graphite Dawn (WebGPU) backend

The opt-in `dawn` feature (requiring `graphite`) enables Skia Graphite's Dawn / WebGPU backend
(`skia_use_dawn = true`) across native platforms and Emscripten (`--use-port=emdawnwebgpu`) while
leaving default builds (without `dawn`) completely unchanged (#2414):

- **Opaque C FFI shims** live in dedicated files `src/graphite_dawn.h` (pure opaque `void*` C
  declarations parsed by `bindgen` so `bindgen` never parses `webgpu_cpp.h` or `dawn_native.h`)
  and `src/graphite_dawn.cpp` (`C_Dawn_SetNativeProcs`, `C_Dawn_GetNativeProcs`,
  `C_Graphite_MakeDawnContext`, `C_Graphite_MakeDawnContextWithTick`, `C_BackendTextures_MakeDawn`,
  `C_BackendTextures_MakeDawnWithInfo`, `C_BackendTextures_MakeDawnTextureView`,
  `C_TextureInfos_MakeDawn`, `C_Context_asyncReadPixels`, `C_Dawn_DeviceTick`,
  `C_Dawn_InstanceProcessEvents`, `C_Dawn_InstanceWaitAny`, `C_Dawn_ReleaseObject`, plus the
  shared native Dawn runtime bridge: `C_Dawn_NativeCreateDevice`, `C_Dawn_NativeDeviceIsLost`,
  `C_Dawn_NativeQueueWaitIdle`, `C_Dawn_NativeCreateOffscreenTexture`, `C_Dawn_NativeCreateSurface{MetalLayer,Win32Hwnd,Xlib,Wayland,Android}`,
  `C_Dawn_NativeSurface{Configure,GetCurrentTexture,Present,Unconfigure}`).
- **Pinned Skia & Dawn patches** under `patches/` are applied idempotently by
  `build_support/graphite_dawn.rs` only when `skia_use_dawn=true`:
  - `patches/dawn-windows-md.patch`: Windows `/MD` CRT consistency (`dawn_msvc_crt_static`),
    removes `/WHOLEARCHIVE:dawn_combined.lib` and static `libcpmt.lib` under `/MD`, and disables
    built DXC (`-DDAWN_USE_BUILT_DXC=OFF`).
  - `patches/dawn-ios-frameworks.patch`: splits `Cocoa.framework` and `IOKit.framework` to macOS
    only, maps `ios` in `cmake_utils.py`, and wires iOS SDK / simulator flags and macOS deployment
    target into `build_dawn.py`.
  - `patches/dawn-linux-wayland-gl.patch`: enables Linux Wayland, X11, OpenGLES, and optional
    Desktop GL toggles, enables Android Vulkan + OpenGLES defaults, and makes `swiftshader` and
    `glslang` optional when disabled.
  - `patches/dawn-emscripten-port.patch`: guards native `libdawn_combined.a` under `if (!is_wasm)`,
    exports `--use-port=${dawn_emscripten_port}` (`emdawnwebgpu`), and updates legacy
    `-sUSE_WEBGPU` `#if defined(__EMSCRIPTEN__)` sites in `src/gpu/graphite/dawn/*.cpp` while
    preserving non-yielding WASM safety without Asyncify.
  - `patches/dawn-symbol-prefix.patch`: prefixes Dawn's generated C proc definitions in
    `generator/templates/dawn_proc.cpp` as `skdawn_wgpu*` and emits `static inline` forwarding
    wrappers in `generator/templates/api.h`, so `libdawn_combined` exports zero unprefixed `wgpu*`
    C symbols and can safely co-link with `ferroui-progpu` (`wgpu-native`) in the same binary.
- **External dependency sync & symbol verification**: `scripts/release/sync_dawn_deps.py` clones
  Dawn `f91da75afe31d4d6f47a6da307e1fbabd1b1691a` and its 10 required transitive externals
  (with `swiftshader` and `glslang` opt-in) and provides `--verify-symbols` to enforce zero
  unprefixed `wgpu*` symbol leaks via `llvm-nm`.
- When built with `dawn`, `build.rs` emits `cargo:graphite_dawn=1` (read by dependent crates as
  `DEP_SKIA_GRAPHITE_DAWN=1`) and links `dawn_combined` plus platform graphics frameworks on
  native targets.


