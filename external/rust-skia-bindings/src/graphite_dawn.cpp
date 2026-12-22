#include "graphite_dawn.h"

#ifdef SK_DAWN

#include <atomic>
#include <limits>
#include <memory>
#include <mutex>
#include <unordered_set>
#include <vector>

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

#if !defined(__EMSCRIPTEN__)
std::mutex g_lost_devices_mutex;
std::unordered_set<void*> g_lost_devices;

void mark_device_lost(void* rawDevice) {
    if (!rawDevice) {
        return;
    }
    std::lock_guard<std::mutex> lock(g_lost_devices_mutex);
    g_lost_devices.insert(rawDevice);
}

void clear_device_lost(void* rawDevice) {
    if (!rawDevice) {
        return;
    }
    std::lock_guard<std::mutex> lock(g_lost_devices_mutex);
    g_lost_devices.erase(rawDevice);
}

bool is_device_marked_lost(void* rawDevice) {
    if (!rawDevice) {
        return true;
    }
    std::lock_guard<std::mutex> lock(g_lost_devices_mutex);
    return g_lost_devices.find(rawDevice) != g_lost_devices.end();
}

void add_skia_preferred_features(
    const wgpu::Adapter& adapter,
    std::vector<wgpu::FeatureName>& features) {
    auto addFeature = [&](wgpu::FeatureName feature) {
        if (adapter.HasFeature(feature)) {
            features.push_back(feature);
        }
    };

    addFeature(wgpu::FeatureName::BufferMapExtendedUsages);
    addFeature(wgpu::FeatureName::DawnAllowUndefinedLoadStoreOp);
    addFeature(wgpu::FeatureName::DawnLoadResolveTexture);
    addFeature(wgpu::FeatureName::DawnPartialLoadResolveTexture);
    addFeature(wgpu::FeatureName::DawnTexelCopyBufferRowAlignment);
    addFeature(wgpu::FeatureName::DualSourceBlending);
    addFeature(wgpu::FeatureName::FramebufferFetch);
    addFeature(wgpu::FeatureName::ImplicitDeviceSynchronization);
    addFeature(wgpu::FeatureName::MSAARenderToSingleSampled);
    addFeature(wgpu::FeatureName::ShaderF16);
    addFeature(wgpu::FeatureName::TextureCompressionBC);
    addFeature(wgpu::FeatureName::TextureCompressionETC2);
    addFeature(wgpu::FeatureName::TextureFormatsTier1);
    addFeature(wgpu::FeatureName::TimestampQuery);
    addFeature(wgpu::FeatureName::TransientAttachments);
    addFeature(wgpu::FeatureName::Unorm16TextureFormats);
    addFeature(wgpu::FeatureName::RenderPassRenderArea);
}

std::vector<wgpu::BackendType> resolve_backend_candidates(uint32_t backendType) {
    if (backendType != static_cast<uint32_t>(wgpu::BackendType::Undefined)) {
        return {static_cast<wgpu::BackendType>(backendType)};
    }
#if defined(_WIN32)
    return {
        wgpu::BackendType::D3D12,
        wgpu::BackendType::D3D11,
        wgpu::BackendType::Vulkan,
    };
#elif defined(__APPLE__)
    return {wgpu::BackendType::Metal};
#elif defined(__ANDROID__)
    return {
        wgpu::BackendType::Vulkan,
        wgpu::BackendType::OpenGLES,
    };
#else
    return {
        wgpu::BackendType::Vulkan,
        wgpu::BackendType::OpenGLES,
        wgpu::BackendType::OpenGL,
    };
#endif
}

int adapter_preference_rank(wgpu::AdapterType adapterType, wgpu::PowerPreference powerPref) {
    if (adapterType == wgpu::AdapterType::CPU) {
        return 0;
    }
    if (powerPref == wgpu::PowerPreference::LowPower) {
        return adapterType == wgpu::AdapterType::IntegratedGPU ? 3
            : (adapterType == wgpu::AdapterType::DiscreteGPU ? 2 : 1);
    }
    if (powerPref == wgpu::PowerPreference::HighPerformance) {
        return adapterType == wgpu::AdapterType::DiscreteGPU ? 3
            : (adapterType == wgpu::AdapterType::IntegratedGPU ? 2 : 1);
    }
    return adapterType == wgpu::AdapterType::DiscreteGPU ? 3
        : (adapterType == wgpu::AdapterType::IntegratedGPU ? 2 : 1);
}
#endif  // !defined(__EMSCRIPTEN__)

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
#if !defined(__EMSCRIPTEN__)
            clear_device_lost(object);
#endif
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

extern "C" bool C_Dawn_NativeCreateDevice(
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
    uint32_t* outMaxTextureDim2D) {
#if !defined(__EMSCRIPTEN__)
    if (!outInstance || !outDevice || !outQueue) {
        return false;
    }

    C_Dawn_SetNativeProcs();

    wgpu::InstanceDescriptor instanceDesc{};
    static const wgpu::InstanceFeatureName kTimedWaitAny = wgpu::InstanceFeatureName::TimedWaitAny;
    instanceDesc.requiredFeatureCount = 1;
    instanceDesc.requiredFeatures = &kTimedWaitAny;

    static constexpr const char* kUnsafeToggles[] = {"allow_unsafe_apis"};
    wgpu::DawnTogglesDescriptor instanceToggles{};
    if (allowUnsafeApis) {
        instanceToggles.enabledToggleCount = 1;
        instanceToggles.enabledToggles = kUnsafeToggles;
        instanceDesc.nextInChain = &instanceToggles;
    }

    dawn::native::Instance nativeInstance(&instanceDesc);
    if (!nativeInstance.Get()) {
        return false;
    }

    static constexpr const char* kDebugToggles[] = {
        "use_user_defined_labels_in_backend",
        "disable_lazy_clear_for_mapped_at_creation_buffer",
        "disable_robustness",
    };
    static constexpr const char* kReleaseToggles[] = {
        "skip_validation",
        "disable_lazy_clear_for_mapped_at_creation_buffer",
        "disable_robustness",
    };

    wgpu::DawnTogglesDescriptor adapterToggles{};
    if (enableValidation) {
        adapterToggles.enabledToggleCount = sizeof(kDebugToggles) / sizeof(kDebugToggles[0]);
        adapterToggles.enabledToggles = kDebugToggles;
    } else {
        adapterToggles.enabledToggleCount = sizeof(kReleaseToggles) / sizeof(kReleaseToggles[0]);
        adapterToggles.enabledToggles = kReleaseToggles;
    }

    const auto powerPref = static_cast<wgpu::PowerPreference>(powerPreference);
    const auto candidates = resolve_backend_candidates(backendType);

    dawn::native::Adapter matchedAdapter;
    wgpu::BackendType matchedBackend = wgpu::BackendType::Undefined;
    uint32_t matchedVendorId = 0;
    uint32_t matchedDeviceId = 0;

    for (wgpu::BackendType candidate : candidates) {
        wgpu::RequestAdapterOptions options{};
        options.backendType = candidate;
        options.powerPreference = powerPref;
        options.featureLevel =
            (candidate == wgpu::BackendType::OpenGL || candidate == wgpu::BackendType::OpenGLES)
                ? wgpu::FeatureLevel::Compatibility
                : wgpu::FeatureLevel::Core;
        options.nextInChain = &adapterToggles;

        std::vector<dawn::native::Adapter> adapters = nativeInstance.EnumerateAdapters(&options);
        int bestRank = -1;
        for (const auto& entry : adapters) {
            wgpu::Adapter wgpuAdapter(entry.Get());
            wgpu::AdapterInfo info{};
            wgpuAdapter.GetInfo(&info);
            if (info.backendType != candidate) {
                continue;
            }
            const int rank = adapter_preference_rank(info.adapterType, powerPref);
            if (rank > bestRank) {
                bestRank = rank;
                matchedAdapter = entry;
                matchedBackend = info.backendType;
                matchedVendorId = info.vendorID;
                matchedDeviceId = info.deviceID;
            }
        }
        if (matchedAdapter) {
            break;
        }
    }

    if (!matchedAdapter) {
        return false;
    }

    wgpu::Adapter wgpuAdapter(matchedAdapter.Get());
    std::vector<wgpu::FeatureName> features;
    add_skia_preferred_features(wgpuAdapter, features);

    wgpu::Limits limits{};
    wgpuAdapter.GetLimits(&limits);

    wgpu::DeviceDescriptor deviceDesc{};
    deviceDesc.requiredFeatureCount = features.size();
    deviceDesc.requiredFeatures = features.data();
    deviceDesc.requiredLimits = &limits;
    deviceDesc.nextInChain = &adapterToggles;
    deviceDesc.SetDeviceLostCallback(
        wgpu::CallbackMode::AllowSpontaneous,
        [](const wgpu::Device& dev, wgpu::DeviceLostReason reason, wgpu::StringView) {
            if (reason != wgpu::DeviceLostReason::Destroyed && dev.Get()) {
                mark_device_lost(static_cast<void*>(dev.Get()));
            }
        });
    deviceDesc.SetUncapturedErrorCallback(
        [](const wgpu::Device&, wgpu::ErrorType, wgpu::StringView) {});

    WGPUDevice rawDevice = matchedAdapter.CreateDevice(&deviceDesc);
    if (!rawDevice) {
        return false;
    }
    clear_device_lost(static_cast<void*>(rawDevice));

    WGPUQueue rawQueue = wgpuDeviceGetQueue(rawDevice);
    if (!rawQueue) {
        wgpuDeviceRelease(rawDevice);
        return false;
    }

    WGPUInstance rawInstance = nativeInstance.Get();
    wgpuInstanceAddRef(rawInstance);

    WGPUAdapter rawAdapter = matchedAdapter.Get();
    if (outAdapter) {
        wgpuAdapterAddRef(rawAdapter);
        *outAdapter = static_cast<void*>(rawAdapter);
    }

    *outInstance = static_cast<void*>(rawInstance);
    *outDevice = static_cast<void*>(rawDevice);
    *outQueue = static_cast<void*>(rawQueue);
    if (outBackendType) {
        *outBackendType = static_cast<uint32_t>(matchedBackend);
    }
    if (outVendorId) {
        *outVendorId = matchedVendorId;
    }
    if (outDeviceId) {
        *outDeviceId = matchedDeviceId;
    }
    if (outMaxTextureDim2D) {
        *outMaxTextureDim2D = limits.maxTextureDimension2D;
    }
    return true;
#else
    (void)backendType;
    (void)powerPreference;
    (void)enableValidation;
    (void)allowUnsafeApis;
    (void)outInstance;
    (void)outAdapter;
    (void)outDevice;
    (void)outQueue;
    (void)outBackendType;
    (void)outVendorId;
    (void)outDeviceId;
    (void)outMaxTextureDim2D;
    return false;
#endif
}

extern "C" bool C_Dawn_NativeDeviceIsLost(void* wgpuDevice) {
#if !defined(__EMSCRIPTEN__)
    return is_device_marked_lost(wgpuDevice);
#else
    return wgpuDevice == nullptr;
#endif
}

extern "C" void* C_Dawn_NativeCreateOffscreenTexture(
    void* wgpuDevice,
    uint32_t width,
    uint32_t height,
    uint32_t wgpuFormat,
    uint64_t wgpuUsage) {
#if !defined(__EMSCRIPTEN__)
    if (!wgpuDevice || width == 0 || height == 0 || wgpuFormat == 0) {
        return nullptr;
    }
    wgpu::TextureDescriptor desc{};
    desc.dimension = wgpu::TextureDimension::e2D;
    desc.size = {width, height, 1};
    desc.format = static_cast<wgpu::TextureFormat>(wgpuFormat);
    desc.usage = static_cast<wgpu::TextureUsage>(wgpuUsage);
    desc.mipLevelCount = 1;
    desc.sampleCount = 1;

    wgpu::Device device(static_cast<WGPUDevice>(wgpuDevice));
    wgpu::Texture texture = device.CreateTexture(&desc);
    return static_cast<void*>(texture.MoveToCHandle());
#else
    (void)wgpuDevice;
    (void)width;
    (void)height;
    (void)wgpuFormat;
    (void)wgpuUsage;
    return nullptr;
#endif
}

extern "C" void* C_Dawn_NativeCreateSurfaceMetalLayer(void* wgpuInstance, void* caMetalLayer) {
#if !defined(__EMSCRIPTEN__)
    if (!wgpuInstance || !caMetalLayer) {
        return nullptr;
    }
    wgpu::SurfaceSourceMetalLayer source;
    source.layer = caMetalLayer;
    wgpu::SurfaceDescriptor desc{};
    desc.nextInChain = &source;
    wgpu::Instance instance(static_cast<WGPUInstance>(wgpuInstance));
    wgpu::Surface surface = instance.CreateSurface(&desc);
    return static_cast<void*>(surface.MoveToCHandle());
#else
    (void)wgpuInstance;
    (void)caMetalLayer;
    return nullptr;
#endif
}

extern "C" void* C_Dawn_NativeCreateSurfaceWin32Hwnd(
    void* wgpuInstance,
    void* hinstance,
    void* hwnd) {
#if !defined(__EMSCRIPTEN__)
    if (!wgpuInstance || !hwnd) {
        return nullptr;
    }
    wgpu::SurfaceSourceWindowsHWND source;
    source.hinstance = hinstance;
    source.hwnd = hwnd;
    wgpu::SurfaceDescriptor desc{};
    desc.nextInChain = &source;
    wgpu::Instance instance(static_cast<WGPUInstance>(wgpuInstance));
    wgpu::Surface surface = instance.CreateSurface(&desc);
    return static_cast<void*>(surface.MoveToCHandle());
#else
    (void)wgpuInstance;
    (void)hinstance;
    (void)hwnd;
    return nullptr;
#endif
}

extern "C" void* C_Dawn_NativeCreateSurfaceXlib(
    void* wgpuInstance,
    void* display,
    uint64_t window) {
#if !defined(__EMSCRIPTEN__)
    if (!wgpuInstance || !display || window == 0) {
        return nullptr;
    }
    wgpu::SurfaceSourceXlibWindow source;
    source.display = display;
    source.window = window;
    wgpu::SurfaceDescriptor desc{};
    desc.nextInChain = &source;
    wgpu::Instance instance(static_cast<WGPUInstance>(wgpuInstance));
    wgpu::Surface surface = instance.CreateSurface(&desc);
    return static_cast<void*>(surface.MoveToCHandle());
#else
    (void)wgpuInstance;
    (void)display;
    (void)window;
    return nullptr;
#endif
}

extern "C" void* C_Dawn_NativeCreateSurfaceWayland(
    void* wgpuInstance,
    void* wlDisplay,
    void* wlSurface) {
#if !defined(__EMSCRIPTEN__)
    if (!wgpuInstance || !wlDisplay || !wlSurface) {
        return nullptr;
    }
    wgpu::SurfaceSourceWaylandSurface source;
    source.display = wlDisplay;
    source.surface = wlSurface;
    wgpu::SurfaceDescriptor desc{};
    desc.nextInChain = &source;
    wgpu::Instance instance(static_cast<WGPUInstance>(wgpuInstance));
    wgpu::Surface surface = instance.CreateSurface(&desc);
    return static_cast<void*>(surface.MoveToCHandle());
#else
    (void)wgpuInstance;
    (void)wlDisplay;
    (void)wlSurface;
    return nullptr;
#endif
}

extern "C" void* C_Dawn_NativeCreateSurfaceAndroid(void* wgpuInstance, void* aNativeWindow) {
#if !defined(__EMSCRIPTEN__)
    if (!wgpuInstance || !aNativeWindow) {
        return nullptr;
    }
    wgpu::SurfaceSourceAndroidNativeWindow source;
    source.window = aNativeWindow;
    wgpu::SurfaceDescriptor desc{};
    desc.nextInChain = &source;
    wgpu::Instance instance(static_cast<WGPUInstance>(wgpuInstance));
    wgpu::Surface surface = instance.CreateSurface(&desc);
    return static_cast<void*>(surface.MoveToCHandle());
#else
    (void)wgpuInstance;
    (void)aNativeWindow;
    return nullptr;
#endif
}

extern "C" bool C_Dawn_NativeSurfaceConfigure(
    void* wgpuSurface,
    void* wgpuDevice,
    uint32_t width,
    uint32_t height,
    uint32_t wgpuFormat,
    uint64_t wgpuUsage,
    uint32_t presentMode,
    uint32_t alphaMode) {
#if !defined(__EMSCRIPTEN__)
    if (!wgpuSurface || !wgpuDevice || width == 0 || height == 0 || wgpuFormat == 0) {
        return false;
    }
    wgpu::SurfaceConfiguration config{};
    config.device = wgpu::Device(static_cast<WGPUDevice>(wgpuDevice));
    config.format = static_cast<wgpu::TextureFormat>(wgpuFormat);
    config.usage = static_cast<wgpu::TextureUsage>(wgpuUsage);
    config.width = width;
    config.height = height;
    config.presentMode = static_cast<wgpu::PresentMode>(presentMode);
    config.alphaMode = static_cast<wgpu::CompositeAlphaMode>(alphaMode);

    wgpu::Surface surface(static_cast<WGPUSurface>(wgpuSurface));
    surface.Configure(&config);
    return true;
#else
    (void)wgpuSurface;
    (void)wgpuDevice;
    (void)width;
    (void)height;
    (void)wgpuFormat;
    (void)wgpuUsage;
    (void)presentMode;
    (void)alphaMode;
    return false;
#endif
}

extern "C" void* C_Dawn_NativeSurfaceGetCurrentTexture(void* wgpuSurface, uint32_t* outStatus) {
#if !defined(__EMSCRIPTEN__)
    if (!wgpuSurface) {
        if (outStatus) {
            *outStatus = static_cast<uint32_t>(wgpu::SurfaceGetCurrentTextureStatus::Error);
        }
        return nullptr;
    }
    wgpu::Surface surface(static_cast<WGPUSurface>(wgpuSurface));
    wgpu::SurfaceTexture surfaceTexture{};
    surface.GetCurrentTexture(&surfaceTexture);
    if (outStatus) {
        *outStatus = static_cast<uint32_t>(surfaceTexture.status);
    }
    if (surfaceTexture.status == wgpu::SurfaceGetCurrentTextureStatus::SuccessOptimal ||
        surfaceTexture.status == wgpu::SurfaceGetCurrentTextureStatus::SuccessSuboptimal) {
        return static_cast<void*>(surfaceTexture.texture.MoveToCHandle());
    }
    return nullptr;
#else
    (void)wgpuSurface;
    if (outStatus) {
        *outStatus = 6;  // WGPUSurfaceGetCurrentTextureStatus_Error
    }
    return nullptr;
#endif
}

extern "C" bool C_Dawn_NativeSurfacePresent(void* wgpuSurface) {
#if !defined(__EMSCRIPTEN__)
    if (!wgpuSurface) {
        return false;
    }
    wgpu::Surface surface(static_cast<WGPUSurface>(wgpuSurface));
    return surface.Present() == wgpu::Status::Success;
#else
    (void)wgpuSurface;
    return false;
#endif
}

extern "C" void C_Dawn_NativeSurfaceUnconfigure(void* wgpuSurface) {
#if !defined(__EMSCRIPTEN__)
    if (!wgpuSurface) {
        return;
    }
    wgpu::Surface surface(static_cast<WGPUSurface>(wgpuSurface));
    surface.Unconfigure();
#else
    (void)wgpuSurface;
#endif
}

extern "C" bool C_Dawn_NativeQueueWaitIdle(void* wgpuInstance, void* wgpuQueue) {
#if !defined(__EMSCRIPTEN__)
    if (!wgpuInstance || !wgpuQueue) {
        return false;
    }
    wgpu::Instance instance(static_cast<WGPUInstance>(wgpuInstance));
    wgpu::Queue queue(static_cast<WGPUQueue>(wgpuQueue));
    wgpu::Future future = queue.OnSubmittedWorkDone(
        wgpu::CallbackMode::WaitAnyOnly,
        [](wgpu::QueueWorkDoneStatus, wgpu::StringView) {});
    wgpu::FutureWaitInfo waitInfo{};
    waitInfo.future = future;
    const wgpu::WaitStatus status =
        instance.WaitAny(1, &waitInfo, std::numeric_limits<uint64_t>::max());
    return status == wgpu::WaitStatus::Success && waitInfo.completed;
#else
    (void)wgpuInstance;
    (void)wgpuQueue;
    return false;
#endif
}

#endif  // SK_DAWN
