#include "graphite_dawn.h"

#ifdef SK_DAWN

#include <atomic>
#include <memory>
#include <mutex>

#include "include/core/SkImage.h"
#include "include/core/SkRect.h"
#include "include/core/SkSize.h"
#include "include/gpu/GpuTypes.h"
#include "include/gpu/graphite/GraphiteTypes.h"
#include "include/gpu/graphite/dawn/DawnBackendContext.h"
#include "include/gpu/graphite/dawn/DawnGraphiteTypes.h"

#if !defined(__EMSCRIPTEN__)
#include "dawn/dawn_proc.h"
#include "dawn/native/DawnNative.h"
#endif

namespace {

std::atomic<C_DawnTickCallback> g_custom_tick_callback{nullptr};

void custom_dawn_tick_trampoline(const wgpu::Instance& instance) {
    C_DawnTickCallback cb = g_custom_tick_callback.load(std::memory_order_acquire);
    if (cb) {
        cb(static_cast<void*>(instance.Get()));
    }
#if !defined(__EMSCRIPTEN__)
    else if (instance) {
        instance.ProcessEvents();
    }
#endif
}

skgpu::graphite::DawnTextureInfo make_dawn_texture_info(
    uint8_t sampleCount,
    bool mipmapped,
    uint32_t format,
    uint32_t viewFormat,
    uint64_t usage,
    uint32_t aspect,
    uint32_t slice) {
    const auto wgpuFormat = static_cast<wgpu::TextureFormat>(format);
    const auto wgpuViewFormat = viewFormat != 0
        ? static_cast<wgpu::TextureFormat>(viewFormat)
        : wgpuFormat;
    return skgpu::graphite::DawnTextureInfo(
        skgpu::graphite::ToSampleCount(sampleCount),
        mipmapped ? skgpu::Mipmapped::kYes : skgpu::Mipmapped::kNo,
        wgpuFormat,
        wgpuViewFormat,
        static_cast<wgpu::TextureUsage>(usage),
        static_cast<wgpu::TextureAspect>(aspect),
        slice);
}

struct AsyncReadState {
    C_GraphiteAsyncReadCallback callback = nullptr;
    void* userContext = nullptr;
    int width = 0;
    int height = 0;
};

void async_read_trampoline(
    SkImage::ReadPixelsContext context,
    std::unique_ptr<const SkImage::AsyncReadResult> result) {
    std::unique_ptr<AsyncReadState> state(static_cast<AsyncReadState*>(context));
    if (!state || !state->callback) {
        return;
    }
    if (!result || result->count() < 1) {
        state->callback(state->userContext, false, nullptr, 0, 0, 0);
        return;
    }
    state->callback(
        state->userContext,
        true,
        result->data(0),
        result->rowBytes(0),
        state->width,
        state->height);
}

}  // namespace

extern "C" bool C_Dawn_SetNativeProcs() {
#if !defined(__EMSCRIPTEN__)
    static std::once_flag once;
    std::call_once(once, []() {
        dawnProcSetProcs(&dawn::native::GetProcs());
    });
    return true;
#else
    return false;
#endif
}

extern "C" const void* C_Dawn_GetNativeProcs() {
#if !defined(__EMSCRIPTEN__)
    return static_cast<const void*>(&dawn::native::GetProcs());
#else
    return nullptr;
#endif
}

extern "C" skgpu::graphite::Context* C_Graphite_MakeDawnContext(
    void* wgpuInstance,
    void* wgpuDevice,
    void* wgpuQueue,
    bool yielding,
    const skgpu::graphite::ContextOptions* options) {
    if (!wgpuInstance || !wgpuDevice || !wgpuQueue) {
        return nullptr;
    }

#if !defined(__EMSCRIPTEN__)
    C_Dawn_SetNativeProcs();
#endif

    skgpu::graphite::DawnBackendContext backendContext;
    backendContext.fInstance = wgpu::Instance(static_cast<WGPUInstance>(wgpuInstance));
    backendContext.fDevice = wgpu::Device(static_cast<WGPUDevice>(wgpuDevice));
    backendContext.fQueue = wgpu::Queue(static_cast<WGPUQueue>(wgpuQueue));
#if defined(__EMSCRIPTEN__)
    (void)yielding;
    backendContext.fTick = nullptr;
#else
    backendContext.fTick = yielding
        ? skgpu::graphite::DawnNativeProcessEventsFunction
        : nullptr;
#endif

    skgpu::graphite::ContextOptions defaultOptions;
    const auto& effectiveOptions = options ? *options : defaultOptions;
    return skgpu::graphite::ContextFactory::MakeDawn(backendContext, effectiveOptions).release();
}

extern "C" skgpu::graphite::Context* C_Graphite_MakeDawnContextWithTick(
    void* wgpuInstance,
    void* wgpuDevice,
    void* wgpuQueue,
    C_DawnTickCallback tickFn,
    const skgpu::graphite::ContextOptions* options) {
    if (!wgpuInstance || !wgpuDevice || !wgpuQueue) {
        return nullptr;
    }

#if !defined(__EMSCRIPTEN__)
    C_Dawn_SetNativeProcs();
#endif

    skgpu::graphite::DawnBackendContext backendContext;
    backendContext.fInstance = wgpu::Instance(static_cast<WGPUInstance>(wgpuInstance));
    backendContext.fDevice = wgpu::Device(static_cast<WGPUDevice>(wgpuDevice));
    backendContext.fQueue = wgpu::Queue(static_cast<WGPUQueue>(wgpuQueue));
    if (tickFn) {
        g_custom_tick_callback.store(tickFn, std::memory_order_release);
        backendContext.fTick = &custom_dawn_tick_trampoline;
    } else {
        backendContext.fTick = nullptr;
    }

    skgpu::graphite::ContextOptions defaultOptions;
    const auto& effectiveOptions = options ? *options : defaultOptions;
    return skgpu::graphite::ContextFactory::MakeDawn(backendContext, effectiveOptions).release();
}

extern "C" void C_BackendTextures_MakeDawn(
    skgpu::graphite::BackendTexture* uninitialized,
    void* wgpuTexture) {
    new (uninitialized) skgpu::graphite::BackendTexture(
        skgpu::graphite::BackendTextures::MakeDawn(static_cast<WGPUTexture>(wgpuTexture)));
}

extern "C" void C_BackendTextures_MakeDawnWithInfo(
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
    void* wgpuTexture) {
    const auto dawnInfo = make_dawn_texture_info(
        sampleCount, mipmapped, format, viewFormat, usage, aspect, slice);
    new (uninitialized) skgpu::graphite::BackendTexture(
        skgpu::graphite::BackendTextures::MakeDawn(
            SkISize::Make(width, height),
            dawnInfo,
            static_cast<WGPUTexture>(wgpuTexture)));
}

extern "C" void C_BackendTextures_MakeDawnTextureView(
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
    void* wgpuTextureView) {
    const auto dawnInfo = make_dawn_texture_info(
        sampleCount, mipmapped, format, viewFormat, usage, aspect, slice);
    new (uninitialized) skgpu::graphite::BackendTexture(
        skgpu::graphite::BackendTextures::MakeDawn(
            SkISize::Make(width, height),
            dawnInfo,
            static_cast<WGPUTextureView>(wgpuTextureView)));
}

extern "C" void C_TextureInfos_MakeDawn(
    skgpu::graphite::TextureInfo* uninitialized,
    uint8_t sampleCount,
    bool mipmapped,
    uint32_t format,
    uint32_t viewFormat,
    uint64_t usage,
    uint32_t aspect,
    uint32_t slice) {
    const auto dawnInfo = make_dawn_texture_info(
        sampleCount, mipmapped, format, viewFormat, usage, aspect, slice);
    new (uninitialized) skgpu::graphite::TextureInfo(
        skgpu::graphite::TextureInfos::MakeDawn(dawnInfo));
}

extern "C" void C_Context_asyncReadPixels(
    skgpu::graphite::Context* self,
    SkSurface* surface,
    const SkImageInfo* dstInfo,
    int srcX,
    int srcY,
    C_GraphiteAsyncReadCallback callback,
    void* userContext) {
    if (!callback) {
        return;
    }
    if (!self || !surface || !dstInfo) {
        callback(userContext, false, nullptr, 0, 0, 0);
        return;
    }

    auto state = std::make_unique<AsyncReadState>();
    state->callback = callback;
    state->userContext = userContext;
    state->width = dstInfo->width();
    state->height = dstInfo->height();

    const SkIRect srcRect = SkIRect::MakeXYWH(srcX, srcY, dstInfo->width(), dstInfo->height());
    self->asyncRescaleAndReadPixels(
        surface,
        *dstInfo,
        srcRect,
        SkImage::RescaleGamma::kSrc,
        SkImage::RescaleMode::kNearest,
        &async_read_trampoline,
        state.release());
}

extern "C" void C_Dawn_DeviceTick(void* wgpuDevice) {
#if !defined(__EMSCRIPTEN__)
    if (wgpuDevice) {
        wgpuDeviceTick(static_cast<WGPUDevice>(wgpuDevice));
    }
#else
    (void)wgpuDevice;
#endif
}

extern "C" void C_Dawn_InstanceProcessEvents(void* wgpuInstance) {
    if (wgpuInstance) {
        wgpuInstanceProcessEvents(static_cast<WGPUInstance>(wgpuInstance));
    }
}

extern "C" uint32_t C_Dawn_InstanceWaitAny(
    void* wgpuInstance,
    uint64_t futureId,
    uint64_t timeoutNs) {
    if (!wgpuInstance) {
        return static_cast<uint32_t>(WGPUWaitStatus_Error);
    }
    WGPUFutureWaitInfo waitInfo = {};
    waitInfo.future.id = futureId;
    waitInfo.completed = WGPU_FALSE;
#if defined(__EMSCRIPTEN__)
    const uint64_t effectiveTimeout = 0;
    (void)timeoutNs;
#else
    const uint64_t effectiveTimeout = timeoutNs;
#endif
    return static_cast<uint32_t>(wgpuInstanceWaitAny(
        static_cast<WGPUInstance>(wgpuInstance),
        1,
        &waitInfo,
        effectiveTimeout));
}

extern "C" void C_Dawn_ReleaseObject(uint32_t kind, void* object) {
    if (!object) {
        return;
    }
    switch (kind) {
        case C_DAWN_OBJECT_INSTANCE:
            wgpuInstanceRelease(static_cast<WGPUInstance>(object));
            break;
        case C_DAWN_OBJECT_ADAPTER:
            wgpuAdapterRelease(static_cast<WGPUAdapter>(object));
            break;
        case C_DAWN_OBJECT_DEVICE:
            wgpuDeviceRelease(static_cast<WGPUDevice>(object));
            break;
        case C_DAWN_OBJECT_QUEUE:
            wgpuQueueRelease(static_cast<WGPUQueue>(object));
            break;
        case C_DAWN_OBJECT_TEXTURE:
            wgpuTextureRelease(static_cast<WGPUTexture>(object));
            break;
        case C_DAWN_OBJECT_TEXTURE_VIEW:
            wgpuTextureViewRelease(static_cast<WGPUTextureView>(object));
            break;
        case C_DAWN_OBJECT_SURFACE:
            wgpuSurfaceRelease(static_cast<WGPUSurface>(object));
            break;
        case C_DAWN_OBJECT_BUFFER:
            wgpuBufferRelease(static_cast<WGPUBuffer>(object));
            break;
        default:
            break;
    }
}

#endif  // SK_DAWN
