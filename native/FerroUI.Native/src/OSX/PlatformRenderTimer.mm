#include "common.h"
#include <os/lock.h>

class PlatformRenderTimer : public ComSingleObject<IFrnPlatformRenderTimer, &IID_IFrnPlatformRenderTimer>
{
private:
    static constexpr uint64_t FallbackIntervalNanos = NSEC_PER_SEC / 60;

    os_unfair_lock _lock = OS_UNFAIR_LOCK_INIT;
    ComPtr<IFrnActionCallback> _callback;
    CVDisplayLinkRef _displayLink = nil;
    dispatch_queue_t _fallbackQueue = nil;
    dispatch_source_t _fallbackTimer = nil;
    bool _registered = false;
    bool _running = false;
    bool _fallbackRunning = false;
    bool _reconfigRegistered = false;

    bool TryCreateDisplayLinkLocked()
    {
        if (_displayLink != nil)
        {
            return true;
        }
        CVDisplayLinkRef link = nil;
        if (CVDisplayLinkCreateWithActiveCGDisplays(&link) != kCVReturnSuccess || link == nil)
        {
            return false;
        }
        if (CVDisplayLinkSetOutputCallback(link, OnTick, this) != kCVReturnSuccess)
        {
            CVDisplayLinkRelease(link);
            return false;
        }
        _displayLink = link;
        return true;
    }

    void EnsureFallbackTimerLocked()
    {
        if (_fallbackTimer != nil)
        {
            return;
        }
        _fallbackQueue = dispatch_queue_create("com.ferroui.render_timer.fallback", DISPATCH_QUEUE_SERIAL);
        _fallbackTimer = dispatch_source_create(DISPATCH_SOURCE_TYPE_TIMER, 0, 0, _fallbackQueue);
        dispatch_source_set_timer(_fallbackTimer, dispatch_time(DISPATCH_TIME_NOW, 0), FallbackIntervalNanos, NSEC_PER_MSEC);
        PlatformRenderTimer* self = this;
        dispatch_source_set_event_handler(_fallbackTimer, ^{
            START_ARP_CALL;
            self->_callback->Run();
        });
    }

    void StartFallbackLocked()
    {
        EnsureFallbackTimerLocked();
        if (!_fallbackRunning)
        {
            dispatch_resume(_fallbackTimer);
            _fallbackRunning = true;
        }
    }

    void StopFallbackLocked()
    {
        if (_fallbackTimer != nil && _fallbackRunning)
        {
            dispatch_suspend(_fallbackTimer);
            _fallbackRunning = false;
        }
    }

    static void OnDisplayReconfiguration(CGDirectDisplayID display, CGDisplayChangeSummaryFlags flags, void* userInfo)
    {
        (void)display;
        if ((flags & kCGDisplayBeginConfigurationFlag) != 0)
        {
            return;
        }
        auto* self = static_cast<PlatformRenderTimer*>(userInfo);
        os_unfair_lock_lock(&self->_lock);
        if (self->_registered && self->_displayLink == nil && self->TryCreateDisplayLinkLocked())
        {
            if (self->_running)
            {
                if (CVDisplayLinkStart(self->_displayLink) == kCVReturnSuccess)
                {
                    self->StopFallbackLocked();
                }
                else
                {
                    CVDisplayLinkRelease(self->_displayLink);
                    self->_displayLink = nil;
                }
            }
        }
        os_unfair_lock_unlock(&self->_lock);
    }

public:
    FORWARD_IUNKNOWN()

    // The display link and fallback timer call back with this object as their
    // context: stop and drain both before releasing `_callback` so no tick can
    // read a freed object.
    virtual ~PlatformRenderTimer()
    {
        if (_reconfigRegistered)
        {
            CGDisplayRemoveReconfigurationCallback(OnDisplayReconfiguration, this);
            _reconfigRegistered = false;
        }

        CVDisplayLinkRef link = nil;
        dispatch_queue_t queue = nil;
        dispatch_source_t timer = nil;
        bool wasSuspended = false;

        os_unfair_lock_lock(&_lock);
        _running = false;
        link = _displayLink;
        _displayLink = nil;
        timer = _fallbackTimer;
        _fallbackTimer = nil;
        queue = _fallbackQueue;
        _fallbackQueue = nil;
        wasSuspended = (timer != nil && !_fallbackRunning);
        _fallbackRunning = false;
        os_unfair_lock_unlock(&_lock);

        if (link != nil)
        {
            CVDisplayLinkStop(link);
            CVDisplayLinkRelease(link);
        }
        if (timer != nil)
        {
            dispatch_source_cancel(timer);
            if (wasSuspended)
            {
                dispatch_resume(timer);
            }
            if (queue != nil)
            {
                dispatch_sync(queue, ^{});
            }
        }
        _callback = nullptr;
    }

    virtual int RegisterTick(IFrnActionCallback* callback) override
    {
        START_COM_CALL;

        @autoreleasepool
        {
            os_unfair_lock_lock(&_lock);
            if (_registered)
            {
                os_unfair_lock_unlock(&_lock);
                return E_UNEXPECTED;
            }

            _callback = callback;
            _registered = true;
            // When every display is asleep, CVDisplayLinkCreateWithActiveCGDisplays returns -6661
            // (kCVReturnInvalidArgument). Fall back to a 60 Hz dispatch timer and promote to a
            // display link once a display wakes (#2369).
            if (!TryCreateDisplayLinkLocked())
            {
                EnsureFallbackTimerLocked();
            }
            bool shouldRegisterReconfig = !_reconfigRegistered;
            _reconfigRegistered = true;
            os_unfair_lock_unlock(&_lock);

            if (shouldRegisterReconfig)
            {
                if (CGDisplayRegisterReconfigurationCallback(OnDisplayReconfiguration, this) != kCGErrorSuccess)
                {
                    os_unfair_lock_lock(&_lock);
                    _reconfigRegistered = false;
                    os_unfair_lock_unlock(&_lock);
                }
            }
        }
        return S_OK;
    }

    virtual void Start() override
    {
        START_COM_CALL;

        @autoreleasepool
        {
            os_unfair_lock_lock(&_lock);
            _running = true;
            if (_displayLink == nil)
            {
                TryCreateDisplayLinkLocked();
            }
            if (_displayLink != nil)
            {
                if (CVDisplayLinkIsRunning(_displayLink) || CVDisplayLinkStart(_displayLink) == kCVReturnSuccess)
                {
                    StopFallbackLocked();
                    os_unfair_lock_unlock(&_lock);
                    return;
                }
                CVDisplayLinkRelease(_displayLink);
                _displayLink = nil;
            }
            if (_registered)
            {
                StartFallbackLocked();
            }
            os_unfair_lock_unlock(&_lock);
        }
    }

    virtual void Stop() override
    {
        START_COM_CALL;

        @autoreleasepool
        {
            CVDisplayLinkRef linkToStop = nil;
            os_unfair_lock_lock(&_lock);
            _running = false;
            StopFallbackLocked();
            if (_displayLink != nil && CVDisplayLinkIsRunning(_displayLink))
            {
                linkToStop = _displayLink;
                CVDisplayLinkRetain(linkToStop);
            }
            os_unfair_lock_unlock(&_lock);

            if (linkToStop != nil)
            {
                CVDisplayLinkStop(linkToStop);
                CVDisplayLinkRelease(linkToStop);
            }
        }
    }

    virtual bool RunsInBackground() override
    {
        START_COM_CALL;

        @autoreleasepool
        {
            return true;
        }
    }

    static CVReturn OnTick(CVDisplayLinkRef displayLink, const CVTimeStamp *inNow, const CVTimeStamp *inOutputTime, CVOptionFlags flagsIn, CVOptionFlags *flagsOut, void *displayLinkContext)
    {
        START_ARP_CALL;
        PlatformRenderTimer *object = (PlatformRenderTimer *)displayLinkContext;
        object->_callback->Run();
        return kCVReturnSuccess;
    }
};

extern IFrnPlatformRenderTimer* CreatePlatformRenderTimer()
{
    return new PlatformRenderTimer();
}
