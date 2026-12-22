#import <AppKit/AppKit.h>
#import <Metal/Metal.h>
#import <QuartzCore/QuartzCore.h>
#include <atomic>
#include "common.h"
#include "rendertarget.h"
#import "crapium.h"


class API_AVAILABLE(macos(12.0)) FrnMTLSharedEvent : public ComSingleObject<IFrnMTLSharedEvent, &IID_IFrnMTLSharedEvent>
{
    id<MTLSharedEvent> _event;
public:
    
    FrnMTLSharedEvent(id<MTLSharedEvent> ev) : _event(ev)
    {
        
    }
    
    FORWARD_IUNKNOWN()
    
    id<MTLSharedEvent> GetEvent()
    {
        return _event;
    }
    
    void *GetNativeHandle() override {
        return (__bridge void*)_event;
    }
    
    bool Wait(uint64_t value, uint64_t timeoutMS) override {
        return MtlSharedEventWaitUntilSignaledValueHack(_event, value, timeoutMS);
    }
    
    void SetSignaledValue(uint64_t value) override {
        _event.signaledValue = value;
    }
    
    uint64_t GetSignaledValue() override {
        return _event.signaledValue;
    }
};


class FrnMetalTexture : public ComSingleObject<IFrnMetalTexture, &IID_IFrnMetalTexture>
{
    id<MTLTexture> _texture;
public:
    FORWARD_IUNKNOWN()
    FrnMetalTexture(id<MTLTexture> texture) : _texture(texture)
    {
        
    }
    void *GetNativeHandle() override
    {
        return (__bridge void*)_texture;
    }
    
    int GetWidth() override
    {
        return (int)_texture.width;
    }
    
    int GetHeight() override
    {
        return (int)_texture.height;
    }
    
    int GetSampleCount() override
    {
        return (int)_texture.sampleCount;
    }
    
};

class FrnMetalDevice : public ComSingleObject<IFrnMetalDevice, &IID_IFrnMetalDevice>
{
public:
    id<MTLDevice> device;
    id<MTLCommandQueue> queue;
    FORWARD_IUNKNOWN()

    void *GetDevice() override {
        return (__bridge void*) device;
    }

    void *GetQueue() override {
        return (__bridge void*) queue;
    }
    
    HRESULT ImportIOSurface(void *handle, FrnPixelFormat pixelFormat, ComPtr<IFrnMetalTexture>& ppv) override {
        auto surf = (IOSurfaceRef)handle;
        auto width = IOSurfaceGetWidth(surf);
        auto height = IOSurfaceGetHeight(surf);

        auto desc = [MTLTextureDescriptor new];
        if(pixelFormat == kFrnRgba8888)
            desc.pixelFormat = MTLPixelFormatRGBA8Unorm;
        else if(pixelFormat == kFrnBgra8888)
            desc.pixelFormat = MTLPixelFormatBGRA8Unorm;
        else
            return E_INVALIDARG;
        desc.textureType = MTLTextureType2D;
        desc.width = width;
        desc.height = height;
        desc.depth = 1;
        desc.mipmapLevelCount = 1;
        desc.sampleCount = 1;
        desc.usage = MTLTextureUsageShaderRead | MTLTextureUsageRenderTarget;

        auto texture = [device newTextureWithDescriptor:desc iosurface:surf plane:0];
        if(texture == nullptr)
            return E_FAIL;
        ppv = comnew<FrnMetalTexture>(texture);
        return S_OK;
    }
    
    HRESULT ImportSharedEvent(void *mtlSharedEventInstance, ComPtr<IFrnMTLSharedEvent>& ppv) override {
        if (@available(macOS 12.0, *)) {
            auto external = (__bridge id<MTLSharedEvent>)mtlSharedEventInstance;
            auto handle = external.newSharedEventHandle;
            auto imported = [device newSharedEventWithHandle: handle];
            ppv = comnew<FrnMTLSharedEvent>(imported);
            return S_OK;
        } 
        else
        {
            return E_NOTIMPL;
        }
    }
    
    
    HRESULT SignalOrWait(const ComPtr<IFrnMTLSharedEvent>& ev, uint64_t value, bool wait)
    {
        if (@available(macOS 12.0, *))
        {
            auto e = ev.dynamicCast<FrnMTLSharedEvent>();
            if(e == nullptr)
                return E_FAIL;
            auto buf = [queue commandBuffer];
            if(wait)
                [buf encodeWaitForEvent:e->GetEvent() value:value];
            else
                [buf encodeSignalEvent:e->GetEvent() value:value];
            [buf commit];
            return S_OK;
        }
        else
            return E_FAIL;
    }
    
    HRESULT SubmitWait(const ComPtr<IFrnMTLSharedEvent>& ev, uint64_t value) override {
        return SignalOrWait(ev, value, true);
    }
    
    HRESULT SubmitSignal(const ComPtr<IFrnMTLSharedEvent>& ev, uint64_t value) override {
        return SignalOrWait(ev, value, false);
    }
    
    bool GetIOKitRegistryId(uint64_t *value) override { 
        if (@available(macOS 10.13, *)) {
            *value = [device registryID];
            return true;
        } else {
            return false;
        }
    }
    
    FrnMetalDevice(id <MTLDevice> device, id <MTLCommandQueue> queue) : device(device), queue(queue) {
    }

};


class FrnMetalRenderTarget;

class FrnMetalRenderSession : public ComSingleObject<IFrnMetalRenderingSession, &IID_IFrnMetalRenderingSession>
{
    id<CAMetalDrawable> _drawable;
    id<MTLCommandQueue> _queue;
    id<MTLTexture> _texture;
    CAMetalLayer* _layer;
    ComPtr<FrnMetalRenderTarget> _target;
    FrnPixelSize _size;
    double _scaling;
    bool _presentWithTransaction;
public:
    FORWARD_IUNKNOWN()

    FrnMetalRenderSession(
        const ComPtr<FrnMetalDevice>& device,
        CAMetalLayer* layer,
        ComPtr<FrnMetalRenderTarget> target,
        id <CAMetalDrawable> drawable,
        const FrnPixelSize &size,
        double scaling,
        bool presentWithTransaction)
            : _drawable(drawable), _queue(device->queue), _texture([drawable texture]),
              _layer(layer), _target(target), _size(size), _scaling(scaling),
              _presentWithTransaction(presentWithTransaction) {
    }

    HRESULT GetPixelSize(FrnPixelSize *ret) override {
        *ret = _size;
        return 0;
    }

    double GetScaling() override {
        return _scaling;
    }

    void *GetTexture() override {
        return (__bridge void*) _texture;
    }

    ~FrnMetalRenderSession();
};

class FrnMetalRenderTarget : public ComSingleObject<IFrnMetalRenderTarget, &IID_IFrnMetalRenderTarget>
{
    CAMetalLayer* _layer;
    double _scaling = 1;
    FrnPixelSize _size = {1,1};
    ComPtr<FrnMetalDevice> _device;
    std::atomic<bool> _inLiveResize{false};
    std::atomic<bool> _pendingSizeChanged{false};
    std::atomic<bool> _pendingMainThreadTransaction{false};
    std::atomic<bool> _hasOffThreadRender{false};
    // Main-thread generation counter guarding deferred presentsWithTransaction teardown.
    uint64_t _transactionGeneration = 0;
public:
    double PendingScaling = 1;
    FrnPixelSize PendingSize = {1,1};
    // The frames begun on the main thread: read and written by that thread alone.
    uint64_t MainThreadFrames = 0;
    FORWARD_IUNKNOWN()
    FrnMetalRenderTarget(CAMetalLayer* layer, const ComPtr<FrnMetalDevice>& device)
    {
        _layer = layer;
        _device = device;
    }

    void SetPendingMetrics(FrnPixelSize size, double scaling) {
        PendingSize = size;
        PendingScaling = scaling;
        if (size.Width != _size.Width || size.Height != _size.Height || scaling != _scaling) {
            _pendingSizeChanged.store(true, std::memory_order_release);
        }
        if ([NSThread isMainThread] && scaling > 0) {
            [CATransaction begin];
            [CATransaction setDisableActions:YES];
            _layer.contentsScale = scaling;
            [CATransaction commit];
        }
    }

    void SetInLiveResize(bool inLiveResize) {
        if (inLiveResize) {
            _inLiveResize.store(true, std::memory_order_release);
            _transactionGeneration++;
            _pendingMainThreadTransaction.store(true, std::memory_order_release);
            [CATransaction begin];
            [CATransaction setDisableActions:YES];
            _layer.presentsWithTransaction = YES;
            [CATransaction commit];
        } else {
            // A final AppKit paint can supersede this generation before the
            // main queue turns. End live resize now so that paint can schedule
            // its own completion. Keep background frames gated until then.
            _pendingMainThreadTransaction.store(true, std::memory_order_release);
            _inLiveResize.store(false, std::memory_order_release);
            ++_transactionGeneration;
            EndMainThreadTransaction();
        }
    }

    void EndMainThreadTransaction() {
        if (_inLiveResize.load(std::memory_order_acquire)) {
            return;
        }
        uint64_t gen = _transactionGeneration;
        ComPtr<FrnMetalRenderTarget> selfRef = comself(this);
        // Restore asynchronous presentation only after AppKit's enclosing CATransaction commits.
        dispatch_async(dispatch_get_main_queue(), ^{
            if (!selfRef->_inLiveResize.load(std::memory_order_acquire) && selfRef->_transactionGeneration == gen) {
                [CATransaction begin];
                [CATransaction setDisableActions:YES];
                selfRef->_layer.presentsWithTransaction = NO;
                [CATransaction commit];
                selfRef->_pendingMainThreadTransaction.store(false, std::memory_order_release);
            }
        });
    }

    bool IsReadyForCurrentThread() const {
        if ([NSThread isMainThread]) {
            return true;
        }
        return !_inLiveResize.load(std::memory_order_acquire)
            && !_pendingSizeChanged.load(std::memory_order_acquire)
            && !_pendingMainThreadTransaction.load(std::memory_order_acquire);
    }

    HRESULT BeginDrawing(ComPtr<IFrnMetalRenderingSession>& ret) override {
        bool onMainThread = [NSThread isMainThread];
        if(onMainThread)
        {
            // Drain prior asynchronous off-thread GPU work before changing drawableSize.
            if (_hasOffThreadRender.exchange(false, std::memory_order_acq_rel)) {
                auto buffer = [_device->queue commandBuffer];
                [buffer commit];
                [buffer waitUntilCompleted];
            }
            _size = PendingSize;
            _scaling = PendingScaling;
            _pendingSizeChanged.store(false, std::memory_order_release);
            _transactionGeneration++;
            _pendingMainThreadTransaction.store(true, std::memory_order_release);
            CGSize layerSize = {(CGFloat)_size.Width, (CGFloat)_size.Height};

            [CATransaction begin];
            [CATransaction setDisableActions:YES];
            [_layer setDrawableSize: layerSize];
            if (_scaling > 0) {
                [_layer setContentsScale: _scaling];
            }
            _layer.presentsWithTransaction = YES;
            [CATransaction commit];
        }
        else
        {
            _hasOffThreadRender.store(true, std::memory_order_release);
        }
        auto drawable = [_layer nextDrawable];
        if(drawable == nil)
        {
            if(onMainThread)
                EndMainThreadTransaction();
            ret = nullptr;
            return E_FAIL;
        }
        if(onMainThread)
            MainThreadFrames++;
        ret = comnew<FrnMetalRenderSession>(_device, _layer, comself(this), drawable, _size, _scaling, onMainThread);
        return 0;
    }
};

#ifdef FRN_START
// Who hears how many seconds ago the first frame of the process came to the screen; null once it was asked for.
static std::atomic<void (*)(double)> FirstFrameHandler{nullptr};

extern "C" void SetFerroNativeFirstFrameHandler(void (*handler)(double secondsAgo))
{
    FirstFrameHandler.store(handler);
}

static void TellFirstFrame(id<CAMetalDrawable> drawable)
{
    if (drawable == nil || FirstFrameHandler.load(std::memory_order_relaxed) == nullptr)
        return;
    auto handler = FirstFrameHandler.exchange(nullptr);
    if (handler == nullptr)
        return;
    if (@available(macOS 10.15.4, *)) {
        [drawable addPresentedHandler:^(id<MTLDrawable> shown) {
            // 0: it was not shown, as where the window is covered.
            double at = shown.presentedTime;
            handler(at > 0 ? CACurrentMediaTime() - at : 0);
        }];
    }
}
#endif

FrnMetalRenderSession::~FrnMetalRenderSession()
{
    START_ARP_CALL;
#ifdef FRN_START
    TellFirstFrame(_drawable);
#endif
    auto buffer = [_queue commandBuffer];
    if(_presentWithTransaction)
    {
        [buffer commit];
        [buffer waitUntilScheduled];
        [_drawable present];
        // Keep presentsWithTransaction = YES until AppKit commits the enclosing CATransaction.
        if (_target) {
            _target->EndMainThreadTransaction();
        }
    }
    else
    {
        [buffer presentDrawable: _drawable];
        [buffer commit];
    }
}

extern "C" bool FrnMetalRenderTargetIsReadyForCurrentThread(IFrnMetalRenderTarget* target)
{
    auto* metalTarget = dynamic_cast<FrnMetalRenderTarget*>(target);
    return metalTarget != nullptr ? metalTarget->IsReadyForCurrentThread() : true;
}

@implementation MetalRenderTarget
{
    ComPtr<FrnMetalDevice> _device;
    CAMetalLayer* _layer;
    ComPtr<FrnMetalRenderTarget> _target;
}
- (MetalRenderTarget *)initWithDevice:(const ComPtr<IFrnMetalDevice>&)device {
    _device = device.dynamicCast<FrnMetalDevice>();
    if(!_device)
        return nil;
    _layer = [CAMetalLayer new];
    // Skia's untagged SDR render targets contain sRGB values. Leaving the
    // layer untagged makes WindowServer interpret them in the monitor's
    // device profile, so native presentation differs from offscreen pixels.
    CGColorSpaceRef colorSpace = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    _layer.colorspace = colorSpace;
    CGColorSpaceRelease(colorSpace);
    _layer.opaque = false;
    _layer.device = _device->device;
    _layer.contentsGravity = kCAGravityTopLeft;
    _layer.actions = @{
        @"bounds": [NSNull null],
        @"position": [NSNull null],
        @"contents": [NSNull null],
        @"contentsScale": [NSNull null],
        @"drawableSize": [NSNull null],
    };
    _target = comnew<FrnMetalRenderTarget>(_layer, _device);
    return self;
}


-(ComPtr<IFrnMetalRenderTarget>) createRenderTarget
{
    return _target;
}

- (void)resize:(FrnPixelSize)size withScale:(float)scale {
    _target->SetPendingMetrics(size, scale);
}

- (void)setInLiveResize:(bool)inLiveResize {
    _target->SetInLiveResize(inLiveResize);
}

- (void)setNeedsDisplay {
    [_layer setNeedsDisplay];
}

- (uint64_t)mainThreadFrames {
    return _target->MainThreadFrames;
}

- (CALayer *)layer {
    return _layer;
}
@end


class FrnMetalDisplay : public ComSingleObject<IFrnMetalDisplay, &IID_IFrnMetalDisplay>
{
public:
    FORWARD_IUNKNOWN()
    HRESULT CreateDevice(ComPtr<IFrnMetalDevice>& ret) override {
        return MakeDevice(ret);
    }

    static HRESULT MakeDevice(ComPtr<IFrnMetalDevice>& ret) {
        auto device = MTLCreateSystemDefaultDevice();
        if(device == nil) {
            ret = nullptr;
            return E_FAIL;
        }
        // A renderer may keep one command buffer for each render pass of a frame until it
        // submits the frame, and a queue with the default capacity of 64 blocks the thread that
        // asks for the 65th: the capacity is the one WebGPU implementations give their queues.
        auto queue = [device newCommandQueueWithMaxCommandBufferCount:4096];
        ret = comnew<FrnMetalDevice>(device, queue);
        return S_OK;
    }
};

#ifdef FRN_START
// A device without the factory of the application, which belongs to the main thread: for the thread
// that makes the device ahead of the first window. The caller owns the reference; null: there is none.
extern "C" IFrnMetalDevice* CreateFerroNativeMetalDevice()
{
    START_ARP_CALL;
    ComPtr<IFrnMetalDevice> device;
    return FrnMetalDisplay::MakeDevice(device) == S_OK ? device.getRetainedReference() : nullptr;
}
#endif

static ComStaticPtr<FrnMetalDisplay> _display(comnew<FrnMetalDisplay>());

extern ComPtr<IFrnMetalDisplay> GetMetalDisplay()
{
    return _display.get();
}


extern ComPtr<IFrnMTLSharedEvent> ImportMTLSharedEvent(void* object)
{
    if (@available(macOS 12.0, *)) {
    if(object == nullptr)
        return nullptr;
    auto evId = (__bridge id<MTLSharedEvent>)object;
    
    if(evId == nil)
        return nullptr;
    
    
    return comnew<FrnMTLSharedEvent>(evId);
    } 
    else
    {
        return nullptr;
    }
}
