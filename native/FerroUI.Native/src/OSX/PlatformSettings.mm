#include "common.h"
#include "FrnString.h"
#include "FrnNotifications.h"
#include <memory>

@interface CocoaThemeObserver : NSObject
-(id)initWithCallback:(IFrnActionCallback *)callback;
@end

@interface CocoaLocaleObserver : NSObject
-(id)initWithCallback:(IFrnActionCallback *)callback;
-(void)localeDidChange:(NSNotification *)notification;
@end

@interface CocoaAccessibilityObserver : NSObject
-(id)initWithCallback:(IFrnActionCallback *)callback;
-(void)accessibilityOptionsDidChange:(NSNotification *)notification;
-(void)invalidate;
@end

@interface CocoaPowerObserver : NSObject
-(id)initWithCallback:(IFrnActionCallback *)callback;
-(void)powerStateDidChange:(NSNotification *)notification;
-(void)invalidate;
@end

// Keep IFrnPlatformSettings' original vtable intact. New runtimes discover the
// optional interface with QueryInterface and can still load an older native lib.
class PlatformSettings : public ComObject,
                         public virtual IFrnPlatformSettings,
                         public virtual IFrnAccessibilitySettings,
                         public virtual IFrnPowerSettings,
                         public virtual IFrnContrastSettings,
                         public virtual IFrnNotifications
{
    CocoaThemeObserver* observer = nil;
    CocoaLocaleObserver* localeObserver = nil;
    CocoaAccessibilityObserver* accessibilityObserver = nil;
    CocoaPowerObserver* powerObserver = nil;
    // The notification center, made at the first call of IFrnNotifications (#1868).
    std::unique_ptr<FrnNotificationCenter> notifications;

    FrnNotificationCenter& Notifications()
    {
        if (notifications == nullptr)
            notifications = std::make_unique<FrnNotificationCenter>();
        return *notifications;
    }

    BEGIN_INTERFACE_MAP()
    INTERFACE_MAP_ENTRY(IFrnPlatformSettings, IID_IFrnPlatformSettings)
    INTERFACE_MAP_ENTRY(IFrnAccessibilitySettings, IID_IFrnAccessibilitySettings)
    INTERFACE_MAP_ENTRY(IFrnPowerSettings, IID_IFrnPowerSettings)
    INTERFACE_MAP_ENTRY(IFrnContrastSettings, IID_IFrnContrastSettings)
    INTERFACE_MAP_ENTRY(IFrnNotifications, IID_IFrnNotifications)
    END_INTERFACE_MAP()

public:
    FORWARD_IUNKNOWN()

    virtual ~PlatformSettings()
    {
        RegisterColorsChange(nullptr);
        RegisterLanguageChange(nullptr);
        RegisterAccessibilityChange(nullptr);
        RegisterPowerChange(nullptr);
    }

    virtual FrnPlatformThemeVariant GetPlatformTheme() override
    {
        @autoreleasepool
        {
            if (@available(macOS 10.14, *))
            {
                if (NSApplication.sharedApplication.effectiveAppearance.name == NSAppearanceNameAqua
                    || NSApplication.sharedApplication.effectiveAppearance.name == NSAppearanceNameVibrantLight) {
                    return FrnPlatformThemeVariant::Light;
                } else if (NSApplication.sharedApplication.effectiveAppearance.name == NSAppearanceNameDarkAqua
                    || NSApplication.sharedApplication.effectiveAppearance.name == NSAppearanceNameVibrantDark) {
                    return FrnPlatformThemeVariant::Dark;
                } else if (NSApplication.sharedApplication.effectiveAppearance.name == NSAppearanceNameAccessibilityHighContrastAqua
                    || NSApplication.sharedApplication.effectiveAppearance.name == NSAppearanceNameAccessibilityHighContrastVibrantLight) {
                    return FrnPlatformThemeVariant::HighContrastLight;
                } else if (NSApplication.sharedApplication.effectiveAppearance.name == NSAppearanceNameAccessibilityHighContrastDarkAqua
                    || NSApplication.sharedApplication.effectiveAppearance.name == NSAppearanceNameAccessibilityHighContrastVibrantDark) {
                    return FrnPlatformThemeVariant::HighContrastDark;
                }
            }
            return FrnPlatformThemeVariant::Light;
        }
    }
    
    virtual unsigned int GetAccentColor() override
    {
        @autoreleasepool
        {
            if (@available(macOS 11.0, *))
            {
                __block NSColor* color;
                [[NSApp effectiveAppearance] performAsCurrentDrawingAppearance:^{
                    color = [[NSColor controlAccentColor] colorUsingColorSpace:NSColorSpace.sRGBColorSpace];
                }];
                return to_argb(color);
            }
            else if (@available(macOS 10.14, *))
            {
                auto previousAppearance = NSAppearance.currentAppearance;
                NSAppearance.currentAppearance = [NSApp effectiveAppearance];
                auto color = [[NSColor controlAccentColor] colorUsingColorSpace:NSColorSpace.sRGBColorSpace];
                NSAppearance.currentAppearance = previousAppearance;
                return to_argb(color);
            }
            else
            {
                return 0;
            }
        }
    }
    
    virtual void RegisterColorsChange(IFrnActionCallback *callback) override
    {
        if (@available(macOS 10.14, *))
        {
            if (observer != nil)
            {
                [[NSApplication sharedApplication] removeObserver:observer forKeyPath:@"effectiveAppearance"];
                observer = nil;
            }
            if (callback != nullptr)
            {
                observer = [[CocoaThemeObserver alloc] initWithCallback: callback];
                [[NSApplication sharedApplication] addObserver:observer forKeyPath:@"effectiveAppearance" options:NSKeyValueObservingOptionNew context:nil];
            }
        }
    }

    virtual HRESULT GetPreferredLanguage(IFrnString** ret) override
    {
        @autoreleasepool
        {
            if (ret == nullptr)
                return E_POINTER;

            auto language = [[NSLocale preferredLanguages] firstObject];
            *ret = language == nil ? nullptr : CreateFrnString(language);
            return S_OK;
        }
    }

    virtual void RegisterLanguageChange(IFrnActionCallback *callback) override
    {
        if (localeObserver != nil)
        {
            [[NSNotificationCenter defaultCenter] removeObserver:localeObserver];
            localeObserver = nil;
        }
        if (callback != nullptr)
        {
            localeObserver = [[CocoaLocaleObserver alloc] initWithCallback: callback];
            [[NSNotificationCenter defaultCenter] addObserver:localeObserver
                                                     selector:@selector(localeDidChange:)
                                                         name:NSCurrentLocaleDidChangeNotification
                                                       object:nil];
        }
    }

    virtual bool GetReduceMotion() override
    {
        return NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion;
    }

    virtual bool GetReduceTransparency() override
    {
        return NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceTransparency;
    }

    virtual void RegisterAccessibilityChange(IFrnActionCallback *callback) override
    {
        auto center = NSWorkspace.sharedWorkspace.notificationCenter;
        if (accessibilityObserver != nil)
        {
            [accessibilityObserver invalidate];
            [center removeObserver:accessibilityObserver];
            accessibilityObserver = nil;
        }
        if (callback != nullptr)
        {
            accessibilityObserver = [[CocoaAccessibilityObserver alloc] initWithCallback:callback];
            [center addObserver:accessibilityObserver
                       selector:@selector(accessibilityOptionsDidChange:)
                           name:NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification
                         object:nil];
        }
    }
    
    virtual bool GetLowPowerMode() override
    {
        if (@available(macOS 12.0, *))
        {
            return NSProcessInfo.processInfo.isLowPowerModeEnabled;
        }
        return false;
    }

    virtual void RegisterPowerChange(IFrnActionCallback *callback) override
    {
        auto center = NSNotificationCenter.defaultCenter;
        if (powerObserver != nil)
        {
            [powerObserver invalidate];
            [center removeObserver:powerObserver];
            powerObserver = nil;
        }
        if (callback != nullptr)
        {
            if (@available(macOS 12.0, *))
            {
                powerObserver = [[CocoaPowerObserver alloc] initWithCallback:callback];
                [center addObserver:powerObserver
                           selector:@selector(powerStateDidChange:)
                               name:NSProcessInfoPowerStateDidChangeNotification
                             object:nil];
            }
        }
    }

    // IFrnNotifications: the notification center (FrnNotifications.mm, #1868).
    virtual bool IsNotificationCenterAvailable() override
    {
        return Notifications().IsNotificationCenterAvailable();
    }

    virtual HRESULT RegisterNotifications(IFrnNotificationEvents* events) override
    {
        START_COM_CALL;
        if (events == nullptr)
            return E_POINTER;
        return Notifications().RegisterNotifications(events);
    }

    virtual void UnregisterNotifications() override
    {
        START_COM_CALL;
        if (notifications != nullptr)
            notifications->UnregisterNotifications();
    }

    virtual int GetNotificationAuthorization() override
    {
        return Notifications().GetNotificationAuthorization();
    }

    virtual HRESULT RequestNotificationPermission(IFrnNotificationPermissionCallback* callback) override
    {
        START_COM_CALL;
        return Notifications().RequestNotificationPermission(callback);
    }

    virtual HRESULT BeginNotification(const char* identifier, const char* title, const char* subtitle,
                                      const char* body, const char* argument, const char* tag, const char* group,
                                      int flags) override
    {
        START_COM_CALL;
        return Notifications().BeginNotification(identifier, title, subtitle, body, argument, tag, group, flags);
    }

    virtual HRESULT AddNotificationButton(const char* title, const char* argument, int flags, const char* inputId,
                                          const char* inputPlaceholder) override
    {
        START_COM_CALL;
        return Notifications().AddNotificationButton(title, argument, flags, inputId, inputPlaceholder);
    }

    virtual HRESULT AddNotificationAttachment(const char* path) override
    {
        START_COM_CALL;
        return Notifications().AddNotificationAttachment(path);
    }

    virtual HRESULT ShowNotification() override
    {
        START_COM_CALL;
        return Notifications().ShowNotification();
    }

    virtual HRESULT RemoveNotifications(const char* identifier, const char* tag, const char* group, bool all) override
    {
        START_COM_CALL;
        return Notifications().RemoveNotifications(identifier, tag, group, all);
    }

    virtual bool GetIncreaseContrast() override
    {
        return NSWorkspace.sharedWorkspace.accessibilityDisplayShouldIncreaseContrast;
    }

    // The system colours the WinUI theme takes as its high contrast colours (#560), resolved
    // under the effective appearance of the application, which "Increase contrast" changes.
    virtual unsigned int GetSystemColor(int index) override
    {
        @autoreleasepool
        {
            NSColor* (^colorOf)(void) = ^NSColor* {
                switch (index)
                {
                    case 0: return [NSColor windowBackgroundColor];
                    case 1: return [NSColor labelColor];
                    case 2: return [NSColor controlColor];
                    case 3: return [NSColor controlTextColor];
                    case 4:
                        if (@available(macOS 10.14, *))
                        {
                            return [NSColor selectedContentBackgroundColor];
                        }
                        return [NSColor alternateSelectedControlColor];
                    case 5: return [NSColor alternateSelectedControlTextColor];
                    case 6: return [NSColor linkColor];
                    case 7: return [NSColor disabledControlTextColor];
                    default: return nil;
                }
            };
            __block NSColor* color = nil;
            if (@available(macOS 11.0, *))
            {
                [[NSApp effectiveAppearance] performAsCurrentDrawingAppearance:^{
                    color = [colorOf() colorUsingColorSpace:NSColorSpace.sRGBColorSpace];
                }];
            }
            else if (@available(macOS 10.14, *))
            {
                auto previousAppearance = NSAppearance.currentAppearance;
                NSAppearance.currentAppearance = [NSApp effectiveAppearance];
                color = [colorOf() colorUsingColorSpace:NSColorSpace.sRGBColorSpace];
                NSAppearance.currentAppearance = previousAppearance;
            }
            else
            {
                color = [colorOf() colorUsingColorSpace:NSColorSpace.sRGBColorSpace];
            }
            return color == nil ? 0 : to_argb(color);
        }
    }

private:
    unsigned int to_argb(NSColor* color)
    {
        const CGFloat* components = CGColorGetComponents(color.CGColor);
        unsigned int alpha = static_cast<unsigned int>(CGColorGetAlpha(color.CGColor) * 0xFF);
        unsigned int red = static_cast<unsigned int>(components[0] * 0xFF);
        unsigned int green = static_cast<unsigned int>(components[1] * 0xFF);
        unsigned int blue = static_cast<unsigned int>(components[2] * 0xFF);
        return (alpha << 24) + (red << 16) + (green << 8) + blue;
    }
};

@implementation CocoaThemeObserver
{
    ComPtr<IFrnActionCallback> _callback;
}
- (id) initWithCallback:(IFrnActionCallback *)callback{
    self = [super init];
    if (self) {
        _callback = callback;
    }
    return self;
}

/*- (void)didChangeValueForKey:(NSString *)key {
    if([key isEqualToString:@"effectiveAppearance"]) {
        _callback->Run();
    }
    else {
        [super didChangeValueForKey:key];
    }
}*/

- (void)observeValueForKeyPath:(NSString *)keyPath
                      ofObject:(id)object
                        change:(NSDictionary *)change
                       context:(void *)context {
    if([keyPath isEqualToString:@"effectiveAppearance"]) {
        auto callback = _callback;
        callback->Run();
    } else {
        [super observeValueForKeyPath:keyPath
                             ofObject:object
                               change:change
                              context:context];
    }
}
@end

@implementation CocoaLocaleObserver
{
    ComPtr<IFrnActionCallback> _callback;
}
- (id) initWithCallback:(IFrnActionCallback *)callback {
    self = [super init];
    if (self) {
        _callback = callback;
    }
    return self;
}

- (void)localeDidChange:(NSNotification *)notification {
    auto callback = _callback;
    callback->Run();
}
@end

@implementation CocoaAccessibilityObserver
{
    ComPtr<IFrnActionCallback> _callback;
}

- (id)initWithCallback:(IFrnActionCallback *)callback {
    self = [super init];
    if (self) {
        _callback = callback;
    }
    return self;
}

- (void)invalidate {
    _callback = nullptr;
}

- (void)invokeCallback {
    // A subscriber can dispose the settings during the call. Keep the COM
    // callback alive even when unregistration clears the observer's field.
    auto callback = _callback;
    if (callback != nullptr) {
        callback->Run();
    }
}

- (void)accessibilityOptionsDidChange:(NSNotification *)notification {
    // Rust platform settings and their subscribers belong to the UI thread.
    // Capture the observer, not a Rust Rc, when a notification arrives elsewhere.
    if ([NSThread isMainThread]) {
        [self invokeCallback];
    } else {
        dispatch_async(dispatch_get_main_queue(), ^{
            [self invokeCallback];
        });
    }
}
@end

@implementation CocoaPowerObserver
{
    ComPtr<IFrnActionCallback> _callback;
}

- (id)initWithCallback:(IFrnActionCallback *)callback {
    self = [super init];
    if (self) {
        _callback = callback;
    }
    return self;
}

- (void)invalidate {
    _callback = nullptr;
}

- (void)invokeCallback {
    // Keep the COM callback alive even when a subscriber unregisters during the call.
    auto callback = _callback;
    if (callback != nullptr) {
        callback->Run();
    }
}

// The power state notification is posted on any thread: the callback runs on the main thread.
- (void)powerStateDidChange:(NSNotification *)notification {
    if ([NSThread isMainThread]) {
        [self invokeCallback];
    } else {
        dispatch_async(dispatch_get_main_queue(), ^{
            [self invokeCallback];
        });
    }
}
@end

extern IFrnPlatformSettings* CreatePlatformSettings()
{
    return new PlatformSettings();
}
