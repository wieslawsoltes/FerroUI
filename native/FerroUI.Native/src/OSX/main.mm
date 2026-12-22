//This file will contain actual IID structures
#define COM_GUIDS_MATERIALIZE
#include "common.h"
#include "menu.h"

static NSString* s_appTitle = @"Ferro";
static int disableSetProcessName = 0;
static bool disableAppDelegate = false;

// Copyright (c) 2011 The Chromium Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
void SetProcessName(NSString* appTitle) {
    s_appTitle = appTitle;
    
    CFStringRef process_name = (__bridge CFStringRef)appTitle;
    
    if (!process_name || CFStringGetLength(process_name) == 0) {
        //NOTREACHED() << "SetProcessName given bad name.";
        return;
    }
    
    if (![NSThread isMainThread]) {
        //NOTREACHED() << "Should only set process name from main thread.";
        return;
    }
    
    // Warning: here be dragons! This is SPI reverse-engineered from WebKit's
    // plugin host, and could break at any time (although realistically it's only
    // likely to break in a new major release).
    // When 10.7 is available, check that this still works, and update this
    // comment for 10.8.
    
    // Private CFType used in these LaunchServices calls.
    typedef CFTypeRef PrivateLSASN;
    typedef PrivateLSASN (*LSGetCurrentApplicationASNType)();
    typedef OSStatus (*LSSetApplicationInformationItemType)(int, PrivateLSASN,
                                                            CFStringRef,
                                                            CFStringRef,
                                                            CFDictionaryRef*);
    
    static LSGetCurrentApplicationASNType ls_get_current_application_asn_func =
    NULL;
    static LSSetApplicationInformationItemType
    ls_set_application_information_item_func = NULL;
    static CFStringRef ls_display_name_key = NULL;
    
    static bool did_symbol_lookup = false;
    if (!did_symbol_lookup) {
        did_symbol_lookup = true;
        CFBundleRef launch_services_bundle =
        CFBundleGetBundleWithIdentifier(CFSTR("com.apple.LaunchServices"));
        if (!launch_services_bundle) {
            //LOG(ERROR) << "Failed to look up LaunchServices bundle";
            return;
        }
        
        ls_get_current_application_asn_func =
        reinterpret_cast<LSGetCurrentApplicationASNType>(
                                                         CFBundleGetFunctionPointerForName(
                                                                                           launch_services_bundle, CFSTR("_LSGetCurrentApplicationASN")));
        if (!ls_get_current_application_asn_func){}
        //LOG(ERROR) << "Could not find _LSGetCurrentApplicationASN";
        
        ls_set_application_information_item_func =
        reinterpret_cast<LSSetApplicationInformationItemType>(
                                                              CFBundleGetFunctionPointerForName(
                                                                                                launch_services_bundle,
                                                                                                CFSTR("_LSSetApplicationInformationItem")));
        if (!ls_set_application_information_item_func){}
        //LOG(ERROR) << "Could not find _LSSetApplicationInformationItem";
        
        CFStringRef* key_pointer = reinterpret_cast<CFStringRef*>(
                                                                  CFBundleGetDataPointerForName(launch_services_bundle,
                                                                                                CFSTR("_kLSDisplayNameKey")));
        ls_display_name_key = key_pointer ? *key_pointer : NULL;
        if (!ls_display_name_key){}
        //LOG(ERROR) << "Could not find _kLSDisplayNameKey";
        
        // Internally, this call relies on the Mach ports that are started up by the
        // Carbon Process Manager.  In debug builds this usually happens due to how
        // the logging layers are started up; but in release, it isn't started in as
        // much of a defined order.  So if the symbols had to be loaded, go ahead
        // and force a call to make sure the manager has been initialized and hence
        // the ports are opened.
        ProcessSerialNumber psn;
        GetCurrentProcess(&psn);
    }
    if (!ls_get_current_application_asn_func ||
        !ls_set_application_information_item_func ||
        !ls_display_name_key) {
        return;
    }
    
    PrivateLSASN asn = ls_get_current_application_asn_func();
    // Constant used by WebKit; what exactly it means is unknown.
    const int magic_session_constant = -2;
    
    ls_set_application_information_item_func(magic_session_constant, asn,
                                             ls_display_name_key,
                                             process_name,
                                             NULL /* optional out param */);
}

class MacOptions : public ComSingleObject<IFrnMacOptions, &IID_IFrnMacOptions>
{
public:
    FORWARD_IUNKNOWN()
    
    virtual HRESULT SetApplicationTitle(char* utf8String) override
    {
        @autoreleasepool
        {
            auto appTitle = [NSString stringWithUTF8String: utf8String];
            if (disableSetProcessName == 0)
            {
                [[NSProcessInfo processInfo] setProcessName:appTitle];
                
                SetProcessName(appTitle);
            }
            if (disableSetProcessName == 1)
            {
                auto rootMenu = [NSApp mainMenu];
                [rootMenu setTitle:appTitle];
            }
            
            return S_OK;
        }
    }
    
    virtual HRESULT SetShowInDock(int show) override
    {
        @autoreleasepool
        {
            NSApplication* app = [NSApplication sharedApplication];
            NSApplicationActivationPolicy requestedPolicy = show
                ? NSApplicationActivationPolicyRegular
                : NSApplicationActivationPolicyAccessory;
            
            if ([app activationPolicy] != requestedPolicy)
            {
                [app setActivationPolicy:requestedPolicy];
            }
            
            return S_OK;
        }
    }
    
    virtual HRESULT SetDisableSetProcessName(int disable)  override
    {
        @autoreleasepool
        {
            disableSetProcessName = disable;
            return S_OK;
        }
    }
    
    virtual HRESULT SetDisableAppDelegate(int disable) override
    {
        @autoreleasepool {
            disableAppDelegate = disable;
            return S_OK;
        }
    }
    
};

/// See "Using POSIX Threads in a Cocoa Application" section here:
/// https://developer.apple.com/library/content/documentation/Cocoa/Conceptual/Multithreading/CreatingThreads/CreatingThreads.html#//apple_ref/doc/uid/20000738-125024
@interface ThreadingInitializer : NSObject
- (void) do;
@end
@implementation ThreadingInitializer
{
    int _fds[2];
}
- (void) runOnce
{
    char buf[]={0};
    write(_fds[1], buf, 1);
}

- (void) do
{
    pipe(_fds);
    [[[NSThread alloc] initWithTarget:self selector:@selector(runOnce) object:nil] start];
    char buf[1];
    read(_fds[0], buf, 1);
    close(_fds[0]);
    close(_fds[1]);
}
@end

// Not released at exit: .NET is already shut down by then
static ComStaticPtr<IFrnGCHandleDeallocatorCallback> _deallocator;
static ComStaticPtr<IFrnDispatcher> _dispatcher;
#if FRN_PRINTING
// FrnPrinting.mm (#1888), with the `printing` feature: without it the factory does not answer
// IFrnPrinting.
extern HRESULT FrnGetPrinterNames(ComPtr<IFrnStringArray>& ppv);
extern HRESULT FrnShowPageLayout(const ComPtr<IFrnTopLevel>& topLevel, FrnPrintSettings settings,
                                 const ComPtr<IFrnPrintEvents>& events);
extern HRESULT FrnShowPrintPanel(const ComPtr<IFrnTopLevel>& topLevel, FrnPrintSettings settings,
                                 const char* printerName, const char* jobName, int pageCount,
                                 const ComPtr<IFrnPrintEvents>& events);
extern HRESULT FrnRunPrintOperation(const ComPtr<IFrnTopLevel>& topLevel, const void* pdf, int length,
                                    FrnPrintSettings settings, const char* printerName, const char* jobName,
                                    bool showPanel, const ComPtr<IFrnPrintEvents>& events);
#endif
#if FRN_PASSKEYS
// FrnPasskeys.mm (#1821), with the `passkeys` feature: without it the factory does not answer
// IFrnPasskeys.
extern HRESULT FrnStartPasskeyRequest(bool create, const ComPtr<IFrnTopLevel>& topLevel, const char* optionsJson,
                                      const ComPtr<IFrnPasskeyEvents>& events, ComPtr<IFrnPasskeyRequest>& ppv);
extern bool FrnIsPasskeySupported();
#endif
// The factory, and the optional extensions queried from it (their vtables are their own, so the
// one of IFerroNativeFactory stays unchanged).
#if FRN_PRINTING || FRN_PASSKEYS
class FerroNative : public ComObject,
                    public virtual MicroComImpl<IFerroNativeFactory>
#if FRN_PRINTING
                  , public virtual MicroComImpl<IFrnPrinting>
#endif
#if FRN_PASSKEYS
                  , public virtual MicroComImpl<IFrnPasskeys>
#endif
#else
class FerroNative : public ComSingleObject<IFerroNativeFactory, &IID_IFerroNativeFactory>
#endif
{
    
public:
    FORWARD_IUNKNOWN()
#if FRN_PRINTING || FRN_PASSKEYS
    BEGIN_INTERFACE_MAP()
    INTERFACE_MAP_ENTRY(IFerroNativeFactory, IID_IFerroNativeFactory)
#if FRN_PRINTING
    INTERFACE_MAP_ENTRY(IFrnPrinting, IID_IFrnPrinting)
#endif
#if FRN_PASSKEYS
    INTERFACE_MAP_ENTRY(IFrnPasskeys, IID_IFrnPasskeys)
#endif
    END_INTERFACE_MAP()
#endif
    
    virtual ~FerroNative() override
    {
        ReleaseFrnAppEvents();
        _deallocator.reset();
        _dispatcher.reset();
    }
    
    virtual HRESULT Initialize(const ComPtr<IFrnGCHandleDeallocatorCallback>& deallocator,
            const ComPtr<IFrnApplicationEvents>& events,
            const ComPtr<IFrnDispatcher>& dispatcher) override
    {
        _deallocator.set(deallocator);
        _dispatcher.set(dispatcher);
        @autoreleasepool{
            if (![NSThread isMultiThreaded]) {
                [[ThreadingInitializer new] do];
            }
        }
        InitializeFrnApp(events, disableAppDelegate);
        return S_OK;
    };
    
    virtual ComPtr<IFrnMacOptions> GetMacOptions() override
    {
        return comnew<MacOptions>();
    }
    
    virtual HRESULT CreateTopLevel(const ComPtr<IFrnTopLevelEvents>& cb, ComPtr<IFrnTopLevel>& ppv) override
    {
        if(cb == nullptr)
            return E_POINTER;
        ppv = CreateFrnTopLevel(cb);
        return S_OK;
    }
    
    virtual HRESULT CreateWindow(const ComPtr<IFrnWindowEvents>& cb, ComPtr<IFrnWindow>& ppv) override
    {
        if(cb == nullptr)
            return E_POINTER;
        ppv = CreateFrnWindow(cb);
        return S_OK;
    };
    
    virtual HRESULT CreatePopup(const ComPtr<IFrnWindowEvents>& cb, ComPtr<IFrnPopup>& ppv) override
    {
        if(cb == nullptr)
            return E_POINTER;
        ppv = CreateFrnPopup(cb);
        return S_OK;
    }
    
    virtual HRESULT CreatePlatformThreadingInterface(ComPtr<IFrnPlatformThreadingInterface>& ppv) override
    {
        ppv = CreatePlatformThreading();
        return S_OK;
    }
    
    virtual HRESULT CreateStorageProvider(ComPtr<IFrnStorageProvider>& ppv) override
    {
        ppv = ::CreateStorageProvider();
        return S_OK;
    }
    
    virtual HRESULT CreateScreens(const ComPtr<IFrnScreenEvents>& cb, ComPtr<IFrnScreens>& ppv) override
    {
        ppv = ::CreateScreens(cb);
        return S_OK;
    }

    virtual HRESULT CreateClipboard(ComPtr<IFrnClipboard>& ppv) override
    {
        ppv = ::CreateClipboard(nil);
        return S_OK;
    }

    virtual HRESULT CreateCursorFactory(ComPtr<IFrnCursorFactory>& ppv) override
    {
        ppv = ::CreateCursorFactory();
        return S_OK;
    }
    
    virtual HRESULT ObtainGlDisplay(ComPtr<IFrnGlDisplay>& ppv) override
    {
        ppv = ::GetGlDisplay();
        return ppv ? S_OK : E_FAIL;
    }

    virtual HRESULT ObtainMetalDisplay(ComPtr<IFrnMetalDisplay>& ppv) override
    {
        ppv = ::GetMetalDisplay();
        return ppv ? S_OK : E_FAIL;
    }

    virtual HRESULT CreateTrayIcon(ComPtr<IFrnTrayIcon>& ppv) override
    {
        ppv = ::CreateTrayIcon();
        return S_OK;
    }
    
    virtual HRESULT CreateMenu(const ComPtr<IFrnMenuEvents>& cb, ComPtr<IFrnMenu>& ppv) override
    {
        ppv = ::CreateAppMenu(cb);
        return S_OK;
    }
    
    virtual HRESULT CreateMenuItem(ComPtr<IFrnMenuItem>& ppv) override
    {
        ppv = ::CreateAppMenuItem();
        return S_OK;
    }
    
    virtual HRESULT CreateMenuItemSeparator(ComPtr<IFrnMenuItem>& ppv) override
    {
        ppv = ::CreateAppMenuItemSeparator();
        return S_OK;
    }
        
    virtual HRESULT SetAppMenu(const ComPtr<IFrnMenu>& appMenu) override
    {
        ::SetAppMenu(appMenu);
        return S_OK;
    }
    
    virtual HRESULT SetServicesMenu(const ComPtr<IFrnMenu>& servicesMenu) override
    {
        ::SetServicesMenu(servicesMenu);
        return S_OK;
    }
    
    virtual HRESULT CreateApplicationCommands(ComPtr<IFrnApplicationCommands>& ppv) override
    {
        ppv = ::CreateApplicationCommands();
        return S_OK;
    }
    
    virtual HRESULT CreatePlatformSettings(ComPtr<IFrnPlatformSettings>& ppv) override
    {
        ppv = ::CreatePlatformSettings();
        return S_OK;
    }

    virtual HRESULT CreatePlatformBehaviorInhibition(ComPtr<IFrnPlatformBehaviorInhibition>& ppv) override
    {
        ppv = ::CreatePlatformBehaviorInhibition();
        return S_OK;
    }
    
    virtual HRESULT CreatePlatformRenderTimer(ComPtr<IFrnPlatformRenderTimer>& ppv) override
    {
        ppv = ::CreatePlatformRenderTimer();
        return S_OK;
    }
    
    virtual HRESULT ImportMTLSharedEvent(void* event, ComPtr<IFrnMTLSharedEvent>& ppv) override
    {
        ppv = ::ImportMTLSharedEvent(event);
        return ppv ? S_OK : E_FAIL;
    }
    
    virtual HRESULT CreateMemoryManagementHelper(ComPtr<IFrnNativeObjectsMemoryManagement>& ppv) override
    {
        ppv = ::CreateMemoryManagementHelper();
        return S_OK;
    }

    virtual HRESULT SetDockMenu(const ComPtr<IFrnMenu>& dockMenu) override
    {
        auto nativeMenu = dockMenu.dynamicCast<FrnAppMenu>();
        ::SetDockMenu(nativeMenu ? nativeMenu->GetNative() : nil);
        return S_OK;
    }

#if FRN_PRINTING
    // IFrnPrinting: the print panel, the page layout and the print operation (FrnPrinting.mm).
    virtual HRESULT GetPrinterNames(ComPtr<IFrnStringArray>& ppv) override
    {
        return FrnGetPrinterNames(ppv);
    }

    virtual HRESULT ShowPageLayout(const ComPtr<IFrnTopLevel>& topLevel, FrnPrintSettings settings,
                                   const ComPtr<IFrnPrintEvents>& events) override
    {
        return FrnShowPageLayout(topLevel, settings, events);
    }

    virtual HRESULT ShowPrintPanel(const ComPtr<IFrnTopLevel>& topLevel, FrnPrintSettings settings,
                                   const char* printerName, const char* jobName, int pageCount,
                                   const ComPtr<IFrnPrintEvents>& events) override
    {
        return FrnShowPrintPanel(topLevel, settings, printerName, jobName, pageCount, events);
    }

    virtual HRESULT RunPrintOperation(const ComPtr<IFrnTopLevel>& topLevel, const void* pdf, int length,
                                      FrnPrintSettings settings, const char* printerName, const char* jobName,
                                      bool showPanel, const ComPtr<IFrnPrintEvents>& events) override
    {
        return FrnRunPrintOperation(topLevel, pdf, length, settings, printerName, jobName, showPanel, events);
    }
#endif

#if FRN_PASSKEYS
    // IFrnPasskeys: passkeys through AuthenticationServices (FrnPasskeys.mm).
    virtual bool IsPasskeySupported() override
    {
        return FrnIsPasskeySupported();
    }

    virtual HRESULT CreatePasskey(const ComPtr<IFrnTopLevel>& topLevel, const char* optionsJson,
                                  const ComPtr<IFrnPasskeyEvents>& events, ComPtr<IFrnPasskeyRequest>& ppv) override
    {
        return FrnStartPasskeyRequest(true, topLevel, optionsJson, events, ppv);
    }

    virtual HRESULT GetPasskey(const ComPtr<IFrnTopLevel>& topLevel, const char* optionsJson,
                               const ComPtr<IFrnPasskeyEvents>& events, ComPtr<IFrnPasskeyRequest>& ppv) override
    {
        return FrnStartPasskeyRequest(false, topLevel, optionsJson, events, ppv);
    }
#endif

};

// C ABI entry point: the caller takes ownership of the returned reference
extern "C" __attribute__((visibility("default"))) IFerroNativeFactory* CreateFerroNative()
{
    return comnew<FerroNative>().getRetainedReference();
};

extern void FreeFrnGCHandle(void* handle)
{
    if(_deallocator)
        _deallocator->FreeGCHandle(handle);
}

extern void PostDispatcherCallback(const ComPtr<IFrnActionCallback>& cb)
{
    _dispatcher->Post(cb);
}

NSSize ToNSSize (FrnSize s)
{
    NSSize result;
    result.width = s.Width;
    result.height = s.Height;
    
    return result;
}

FrnSize FromNSSize (NSSize s)
{
    FrnSize result;
    result.Width = s.width;
    result.Height = s.height;
    
    return result;
}

NSPoint ToNSPoint (FrnPoint p)
{
    NSPoint result;
    result.x = p.X;
    result.y = p.Y;
    
    return result;
}

NSRect ToNSRect (FrnRect r)
{
    return NSRect
    {
        NSPoint { r.X, r.Y },
        NSSize { r.Width, r.Height }
    };
}

FrnPoint ToFrnPoint (NSPoint p)
{
    FrnPoint result;
    result.X = p.x;
    result.Y = p.y;
    
    return result;
}

FrnPoint ConvertPointY (FrnPoint p)
{
    auto primaryDisplayHeight = NSMaxY([[[NSScreen screens] firstObject] frame]);
    
    p.Y = primaryDisplayHeight - p.Y;
    
    return p;
}

