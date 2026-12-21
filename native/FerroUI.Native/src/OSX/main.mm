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
        START_COM_CALL;
        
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
        START_COM_CALL;
        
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
        START_COM_CALL;
        
        @autoreleasepool
        {
            disableSetProcessName = disable;
            return S_OK;
        }
    }
    
    virtual HRESULT SetDisableAppDelegate(int disable) override
    {
        START_COM_CALL;
        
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

static ComPtr<IFrnGCHandleDeallocatorCallback> _deallocator;
static ComPtr<IFrnDispatcher> _dispatcher;
#if FRN_PRINTING
// FrnPrinting.mm (#1888), with the `printing` feature: without it the factory does not answer
// IFrnPrinting.
extern HRESULT FrnGetPrinterNames(IFrnStringArray** ppv);
extern HRESULT FrnShowPageLayout(IFrnTopLevel* topLevel, FrnPrintSettings settings, IFrnPrintEvents* events);
extern HRESULT FrnShowPrintPanel(IFrnTopLevel* topLevel, FrnPrintSettings settings, const char* printerName,
                                 const char* jobName, int pageCount, IFrnPrintEvents* events);
extern HRESULT FrnRunPrintOperation(IFrnTopLevel* topLevel, const void* pdf, int length, FrnPrintSettings settings,
                                    const char* printerName, const char* jobName, bool showPanel,
                                    IFrnPrintEvents* events);
#endif
#if FRN_PASSKEYS
// FrnPasskeys.mm (#1821), with the `passkeys` feature: without it the factory does not answer
// IFrnPasskeys.
extern HRESULT FrnStartPasskeyRequest(bool create, IFrnTopLevel* topLevel, const char* optionsJson,
                                      IFrnPasskeyEvents* events, IFrnPasskeyRequest** ppv);
extern bool FrnIsPasskeySupported();
#endif
// The factory, and the optional extensions queried from it (their vtables are their own, so the
// one of IFerroNativeFactory stays unchanged).
#if FRN_PRINTING || FRN_PASSKEYS
class FerroNative : public ComObject,
                    public virtual IFerroNativeFactory
#if FRN_PRINTING
                  , public virtual IFrnPrinting
#endif
#if FRN_PASSKEYS
                  , public virtual IFrnPasskeys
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
        _deallocator = nullptr;
        _dispatcher = nullptr;
    }
    
    virtual HRESULT Initialize(IFrnGCHandleDeallocatorCallback* deallocator,
            IFrnApplicationEvents* events,
            IFrnDispatcher* dispatcher) override
    {
        START_COM_CALL;
        
        _deallocator = deallocator;
        _dispatcher = dispatcher;
        @autoreleasepool{
            if (![NSThread isMultiThreaded]) {
                [[ThreadingInitializer new] do];
            }
        }
        InitializeFrnApp(events, disableAppDelegate);
        return S_OK;
    };
    
    virtual IFrnMacOptions* GetMacOptions()  override
    {
        return (IFrnMacOptions*)new MacOptions();
    }
    
    virtual HRESULT CreateTopLevel(IFrnTopLevelEvents* cb,
                                           IFrnTopLevel** ppv) override {
        START_COM_CALL;
        
        @autoreleasepool
        {
            if(cb == nullptr || ppv == nullptr)
                return E_POINTER;
            *ppv = CreateFrnTopLevel(cb);
            return S_OK;
        }
    }
    
    virtual HRESULT CreateWindow(IFrnWindowEvents* cb, IFrnWindow** ppv)  override
    {
        START_COM_CALL;
        
        @autoreleasepool
        {
            if(cb == nullptr || ppv == nullptr)
                return E_POINTER;
            *ppv = CreateFrnWindow(cb);
            return S_OK;
        }
    };
    
    virtual HRESULT CreatePopup(IFrnWindowEvents* cb, IFrnPopup** ppv) override
    {
        START_COM_CALL;
        
        @autoreleasepool
        {
            if(cb == nullptr || ppv == nullptr)
                return E_POINTER;
            
            *ppv = CreateFrnPopup(cb);
            return S_OK;
        }
    }
    
    virtual HRESULT CreatePlatformThreadingInterface(IFrnPlatformThreadingInterface** ppv)  override
    {
        START_COM_CALL;
        
        @autoreleasepool
        {
            *ppv = CreatePlatformThreading();
            return S_OK;
        }
    }
    
    virtual HRESULT CreateStorageProvider(IFrnStorageProvider** ppv) override
    {
        START_COM_CALL;
        
        @autoreleasepool
        {
            *ppv = ::CreateStorageProvider();
            return  S_OK;
        }
    }
    
    virtual HRESULT CreateScreens (IFrnScreenEvents* cb, IFrnScreens** ppv) override
    {
        START_COM_CALL;
        
        @autoreleasepool
        {
            *ppv = ::CreateScreens (cb);
            return S_OK;
        }
    }

    virtual HRESULT CreateClipboard(IFrnClipboard** ppv) override
    {
        START_COM_CALL;
        
        @autoreleasepool
        {
            *ppv = ::CreateClipboard(nil);
            return S_OK;
        }
    }

    virtual HRESULT CreateCursorFactory(IFrnCursorFactory** ppv) override
    {
        START_COM_CALL;
        
        @autoreleasepool
        {
            *ppv = ::CreateCursorFactory();
            return S_OK;
        }
    }
    
    virtual HRESULT ObtainGlDisplay(IFrnGlDisplay** ppv) override
    {
        START_COM_CALL;
        
        @autoreleasepool
        {
            auto rv = ::GetGlDisplay();
            if(rv == NULL)
                return E_FAIL;
            rv->AddRef();
            *ppv = rv;
            return S_OK;
        }
    }

    virtual HRESULT ObtainMetalDisplay(IFrnMetalDisplay** ppv) override
    {
        START_COM_CALL;
        @autoreleasepool
        {
            auto rv = ::GetMetalDisplay();
            if(rv == NULL)
                return E_FAIL;
            rv->AddRef();
            *ppv = rv;
            return S_OK;
        }
    }


    virtual HRESULT CreateTrayIcon (IFrnTrayIcon** ppv) override
    {
        START_COM_CALL;
        
        @autoreleasepool
        {
            *ppv = ::CreateTrayIcon();
            return S_OK;
        }
    }
    
    virtual HRESULT CreateMenu (IFrnMenuEvents* cb, IFrnMenu** ppv) override
    {
        START_COM_CALL;
        
        @autoreleasepool
        {
            *ppv = ::CreateAppMenu(cb);
            return S_OK;
        }
    }
    
    virtual HRESULT CreateMenuItem (IFrnMenuItem** ppv) override
    {
        START_COM_CALL;
        
        @autoreleasepool
        {
            *ppv = ::CreateAppMenuItem();
            return S_OK;
        }
    }
    
    virtual HRESULT CreateMenuItemSeparator (IFrnMenuItem** ppv) override
    {
        START_COM_CALL;
        
        @autoreleasepool
        {
            *ppv = ::CreateAppMenuItemSeparator();
            return S_OK;
        }
    }
        
    virtual HRESULT SetAppMenu (IFrnMenu* appMenu) override
    {
        START_COM_CALL;
        
        @autoreleasepool
        {
            ::SetAppMenu(appMenu);
            return S_OK;
        }
    }
    
    virtual HRESULT SetServicesMenu (IFrnMenu* servicesMenu) override
    {
        START_COM_CALL;
        
        @autoreleasepool
        {
            ::SetServicesMenu(servicesMenu);
            return S_OK;
        }
    }
    
    virtual HRESULT CreateApplicationCommands (IFrnApplicationCommands** ppv) override
    {
        START_COM_CALL;
        
        @autoreleasepool
        {
            *ppv = ::CreateApplicationCommands();
            return S_OK;
        }
    }
    
    virtual HRESULT CreatePlatformSettings (IFrnPlatformSettings** ppv) override
    {
        START_COM_CALL;
        
        @autoreleasepool
        {
            *ppv = ::CreatePlatformSettings();
            return S_OK;
        }
    }

    virtual HRESULT CreatePlatformBehaviorInhibition(IFrnPlatformBehaviorInhibition** ppv) override
    {
        START_COM_CALL;
        
        @autoreleasepool
        {
            *ppv = ::CreatePlatformBehaviorInhibition();
            return S_OK;
        }
    }
    
    virtual HRESULT CreatePlatformRenderTimer(IFrnPlatformRenderTimer** ppv) override
    {
        START_COM_CALL;
        
        @autoreleasepool
        {
            *ppv = ::CreatePlatformRenderTimer();
            return S_OK;
        }
    }
    
    virtual HRESULT ImportMTLSharedEvent(void* event, IFrnMTLSharedEvent** ppv) override
    {
        START_COM_CALL;
        *ppv = ::ImportMTLSharedEvent(event);
        return *ppv != nullptr ? S_OK : E_FAIL;
    }
    
    HRESULT CreateMemoryManagementHelper(IFrnNativeObjectsMemoryManagement **ppv) override {
        START_COM_CALL;
        *ppv = ::CreateMemoryManagementHelper();
        return S_OK;
    }

    virtual HRESULT SetDockMenu(IFrnMenu* dockMenu) override
    {
        START_COM_CALL;

        @autoreleasepool
        {
            auto nativeMenu = dynamic_cast<FrnAppMenu*>(dockMenu);
            ::SetDockMenu(nativeMenu != nullptr ? nativeMenu->GetNative() : nil);
            return S_OK;
        }
    }

#if FRN_PRINTING
    // IFrnPrinting: the print panel, the page layout and the print operation (FrnPrinting.mm).
    virtual HRESULT GetPrinterNames(IFrnStringArray** ppv) override
    {
        START_COM_CALL;
        return FrnGetPrinterNames(ppv);
    }

    virtual HRESULT ShowPageLayout(IFrnTopLevel* topLevel, FrnPrintSettings settings, IFrnPrintEvents* events) override
    {
        START_COM_CALL;
        return FrnShowPageLayout(topLevel, settings, events);
    }

    virtual HRESULT ShowPrintPanel(IFrnTopLevel* topLevel, FrnPrintSettings settings, const char* printerName,
                                   const char* jobName, int pageCount, IFrnPrintEvents* events) override
    {
        START_COM_CALL;
        return FrnShowPrintPanel(topLevel, settings, printerName, jobName, pageCount, events);
    }

    virtual HRESULT RunPrintOperation(IFrnTopLevel* topLevel, const void* pdf, int length, FrnPrintSettings settings,
                                      const char* printerName, const char* jobName, bool showPanel,
                                      IFrnPrintEvents* events) override
    {
        START_COM_CALL;
        return FrnRunPrintOperation(topLevel, pdf, length, settings, printerName, jobName, showPanel, events);
    }
#endif

#if FRN_PASSKEYS
    // IFrnPasskeys: passkeys through AuthenticationServices (FrnPasskeys.mm).
    virtual bool IsPasskeySupported() override
    {
        return FrnIsPasskeySupported();
    }

    virtual HRESULT CreatePasskey(IFrnTopLevel* topLevel, const char* optionsJson, IFrnPasskeyEvents* events,
                                  IFrnPasskeyRequest** ppv) override
    {
        START_COM_CALL;
        return FrnStartPasskeyRequest(true, topLevel, optionsJson, events, ppv);
    }

    virtual HRESULT GetPasskey(IFrnTopLevel* topLevel, const char* optionsJson, IFrnPasskeyEvents* events,
                               IFrnPasskeyRequest** ppv) override
    {
        START_COM_CALL;
        return FrnStartPasskeyRequest(false, topLevel, optionsJson, events, ppv);
    }
#endif

};

extern "C" __attribute__((visibility("default"))) IFerroNativeFactory* CreateFerroNative()
{
    return new FerroNative();
};

extern void FreeFrnGCHandle(void* handle)
{
    if(_deallocator != nil)
        _deallocator->FreeGCHandle(handle);
}

extern void PostDispatcherCallback(IFrnActionCallback* cb)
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

