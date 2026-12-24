#ifndef SKIA_BINDINGS_GRAPHITE_DAWN_H
#define SKIA_BINDINGS_GRAPHITE_DAWN_H

#include <stddef.h>
#include <stdint.h>

#include "include/core/SkImageInfo.h"
#include "include/core/SkSurface.h"
#include "include/gpu/graphite/BackendTexture.h"
#include "include/gpu/graphite/Context.h"
#include "include/gpu/graphite/ContextOptions.h"
#include "include/gpu/graphite/TextureInfo.h"

// Opaque C FFI surface for Skia Graphite's Dawn / WebGPU backend.
//
// Deliberately avoids including `webgpu/webgpu.h`, `webgpu/webgpu_cpp.h`, or
// `dawn/native/DawnNative.h` so `bindgen` never parses Dawn's C++20 headers
// and downstream Rust crates never import unprefixed `wgpu*` symbols.

extern "C" {

// Object kind constants accepted by `C_Dawn_ReleaseObject`.
enum C_DawnObjectKind : uint32_t {
    C_DAWN_OBJECT_INSTANCE = 0,
    C_DAWN_OBJECT_ADAPTER = 1,
    C_DAWN_OBJECT_DEVICE = 2,
    C_DAWN_OBJECT_QUEUE = 3,
    C_DAWN_OBJECT_TEXTURE = 4,
    C_DAWN_OBJECT_TEXTURE_VIEW = 5,
    C_DAWN_OBJECT_SURFACE = 6,
    C_DAWN_OBJECT_BUFFER = 7,
};

// Initializes native Dawn's global proc table (`dawnProcSetProcs(&dawn::native::GetProcs())`).
// Idempotent via `std::call_once`. Returns `true` on native targets, `false` on Emscripten.
bool C_Dawn_SetNativeProcs();

// Returns an opaque pointer to `&dawn::native::GetProcs()` (`const DawnProcTable*`)
// on native targets, or `nullptr` on Emscripten.
const void* C_Dawn_GetNativeProcs();

// Creates a Graphite Dawn `Context` via `skgpu::graphite::ContextFactory::MakeDawn`.
//
// `wgpuInstance`, `wgpuDevice`, and `wgpuQueue` are raw `WGPUInstance`, `WGPUDevice`,
// and `WGPUQueue` handles. Skia retains its own references via `wgpu::ObjectBase`.
// When `yielding` is `true` on native targets, uses `DawnNativeProcessEventsFunction`;
// when `false` (or on Emscripten), creates a non-yielding context (`fTick = nullptr`).
skgpu::graphite::Context* C_Graphite_MakeDawnContext(
    void* wgpuInstance,
    void* wgpuDevice,
    void* wgpuQueue,
    bool yielding,
    const skgpu::graphite::ContextOptions* options);

// Optional custom tick callback invoked by Graphite during synchronous waits.
typedef void (*C_DawnTickCallback)(void* wgpuInstance);

// Creates a Graphite Dawn `Context` with a custom tick callback.
// Passing `tickFn == nullptr` creates a non-yielding context.
skgpu::graphite::Context* C_Graphite_MakeDawnContextWithTick(
    void* wgpuInstance,
    void* wgpuDevice,
    void* wgpuQueue,
    C_DawnTickCallback tickFn,
    const skgpu::graphite::ContextOptions* options);

// Constructs a Graphite Dawn `BackendTexture` by querying dimensions, format,
// mipmap count, sample count, and usage directly from `wgpuTexture`.
void C_BackendTextures_MakeDawn(
    skgpu::graphite::BackendTexture* uninitialized,
    void* wgpuTexture);

// Constructs a Graphite Dawn `BackendTexture` from an explicit `WGPUTexture`
// and plane metadata (for multi-planar or custom view format wrapping).
void C_BackendTextures_MakeDawnWithInfo(
    skgpu::graphite::BackendTexture* uninitialized,
    int width,
    int height,
    uint8_t sampleCount,
    bool mipmapped,
    uint32_t format,
    uint32_t viewFormat,
    uint64_t usage,
    uint32_t aspect,
    uint32_t slice,
    void* wgpuTexture);

// Constructs a Graphite Dawn `BackendTexture` wrapping a `WGPUTextureView`.
void C_BackendTextures_MakeDawnTextureView(
    skgpu::graphite::BackendTexture* uninitialized,
    int width,
    int height,
    uint8_t sampleCount,
    bool mipmapped,
    uint32_t format,
    uint32_t viewFormat,
    uint64_t usage,
    uint32_t aspect,
    uint32_t slice,
    void* wgpuTextureView);

// Constructs a Graphite Dawn `TextureInfo` descriptor.
void C_TextureInfos_MakeDawn(
    skgpu::graphite::TextureInfo* uninitialized,
    uint8_t sampleCount,
    bool mipmapped,
    uint32_t format,
    uint32_t viewFormat,
    uint64_t usage,
    uint32_t aspect,
    uint32_t slice);

// Callback invoked when `C_Context_asyncReadPixels` completes during
// `C_Context_checkAsyncWorkCompletion`.
typedef void (*C_GraphiteAsyncReadCallback)(
    void* userContext,
    bool success,
    const void* pixels,
    size_t rowBytes,
    int width,
    int height);

// Non-yielding asynchronous surface readback helper.
//
// Enqueues `Context::asyncRescaleAndReadPixels` without issuing a blocking
// `SyncToCpu::kYes` submit, making it safe for both native Dawn and
// non-yielding Emscripten/WebGPU contexts. The caller submits non-blocking work
// and polls `C_Context_checkAsyncWorkCompletion` until `callback` runs.
void C_Context_asyncReadPixels(
    skgpu::graphite::Context* self,
    SkSurface* surface,
    const SkImageInfo* dstInfo,
    int srcX,
    int srcY,
    C_GraphiteAsyncReadCallback callback,
    void* userContext);

// Polls Dawn device progress (`wgpuDeviceTick` on native; no-op on Emscripten).
void C_Dawn_DeviceTick(void* wgpuDevice);

// Processes pending Dawn instance events (`wgpuInstanceProcessEvents`).
void C_Dawn_InstanceProcessEvents(void* wgpuInstance);

// Waits on a single `WGPUFuture` id. On Emscripten, `timeoutNs` is clamped to 0
// to stay compatible with builds without Asyncify. Returns `WGPUWaitStatus`.
uint32_t C_Dawn_InstanceWaitAny(
    void* wgpuInstance,
    uint64_t futureId,
    uint64_t timeoutNs);

// Releases a raw Dawn / WebGPU object handle through Skia's isolated proc table.
void C_Dawn_ReleaseObject(uint32_t kind, void* object);

// -----------------------------------------------------------------------------
// Native Dawn runtime bridge (used on desktop and mobile targets; returns
// `false` / `nullptr` on Emscripten where the browser supplies `GPUDevice`).
// -----------------------------------------------------------------------------

// Creates a native Dawn instance, selects an adapter matching `backendType` and
// `powerPreference`, creates a `WGPUDevice` configured with Skia Graphite's
// preferred features and toggles, and returns retained opaque handles.
//
// - `backendType`: raw `WGPUBackendType` (`0` = Undefined/Auto, using OS priority:
//   D3D12 -> D3D11 -> Vulkan on Windows; Metal on macOS/iOS; Vulkan -> OpenGLES
//   -> OpenGL on Linux; Vulkan -> OpenGLES on Android).
// - `powerPreference`: raw `WGPUPowerPreference` (`0` = Undefined, `1` = LowPower,
//   `2` = HighPerformance).
// - Ownership: on `true`, `*outInstance`, `*outAdapter`, `*outDevice`, and
//   `*outQueue` each hold one caller-owned reference released via
//   `C_Dawn_ReleaseObject`.
bool C_Dawn_NativeCreateDevice(
    uint32_t backendType,
    uint32_t powerPreference,
    bool enableValidation,
    bool allowUnsafeApis,
    void** outInstance,
    void** outAdapter,
    void** outDevice,
    void** outQueue,
    uint32_t* outBackendType,
    uint32_t* outVendorId,
    uint32_t* outDeviceId,
    uint32_t* outMaxTextureDim2D);

// Returns `true` if Dawn's device-lost callback fired for `wgpuDevice` (or if
// `wgpuDevice` is null).
bool C_Dawn_NativeDeviceIsLost(void* wgpuDevice);

// Waits until all work previously submitted to `wgpuQueue` has completed on the
// GPU via `wgpuQueueOnSubmittedWorkDone(WaitAnyOnly)` + `wgpuInstanceWaitAny`.
// Does NOT touch Skia's `graphite::Context` lock or submit new recordings, so
// pipelined band threads can continue recording/inserting concurrently.
// Returns `false` on Emscripten or if handles are null.
bool C_Dawn_NativeQueueWaitIdle(void* wgpuInstance, void* wgpuQueue);

// Allocates a single-sampled, single-mip 2D `WGPUTexture` on `wgpuDevice` for
// offscreen rendering or pipelined band layers. Caller releases via
// `C_Dawn_ReleaseObject(C_DAWN_OBJECT_TEXTURE, ...)`.
void* C_Dawn_NativeCreateOffscreenTexture(
    void* wgpuDevice,
    uint32_t width,
    uint32_t height,
    uint32_t wgpuFormat,
    uint64_t wgpuUsage);

// Creates a native `WGPUSurface` from a `CAMetalLayer*` (macOS / iOS).
void* C_Dawn_NativeCreateSurfaceMetalLayer(void* wgpuInstance, void* caMetalLayer);

// Creates a native `WGPUSurface` from a Win32 `(HINSTANCE, HWND)` pair.
void* C_Dawn_NativeCreateSurfaceWin32Hwnd(void* wgpuInstance, void* hinstance, void* hwnd);

// Creates a native `WGPUSurface` from an X11 `(Display*, Window)` pair.
void* C_Dawn_NativeCreateSurfaceXlib(void* wgpuInstance, void* display, uint64_t window);

// Creates a native `WGPUSurface` from a Wayland `(wl_display*, wl_surface*)` pair.
void* C_Dawn_NativeCreateSurfaceWayland(void* wgpuInstance, void* wlDisplay, void* wlSurface);

// Creates a native `WGPUSurface` from an Android `ANativeWindow*`.
void* C_Dawn_NativeCreateSurfaceAndroid(void* wgpuInstance, void* aNativeWindow);

// Configures a native `WGPUSurface` for rendering with `wgpuDevice`.
bool C_Dawn_NativeSurfaceConfigure(
    void* wgpuSurface,
    void* wgpuDevice,
    uint32_t width,
    uint32_t height,
    uint32_t wgpuFormat,
    uint64_t wgpuUsage,
    uint32_t presentMode,
    uint32_t alphaMode);

// Acquires the current `WGPUTexture` from `wgpuSurface`. Writes the raw
// `WGPUSurfaceGetCurrentTextureStatus` to `outStatus` (when non-null) and returns
// a caller-owned `WGPUTexture` on `SuccessOptimal` or `SuccessSuboptimal`, or
// `nullptr` otherwise.
void* C_Dawn_NativeSurfaceGetCurrentTexture(void* wgpuSurface, uint32_t* outStatus);

// Presents the current texture acquired from `wgpuSurface`. Returns `true` on success.
bool C_Dawn_NativeSurfacePresent(void* wgpuSurface);

// Unconfigures `wgpuSurface`, releasing its swapchain buffers.
void C_Dawn_NativeSurfaceUnconfigure(void* wgpuSurface);

}  // extern "C"

#endif  // SKIA_BINDINGS_GRAPHITE_DAWN_H
