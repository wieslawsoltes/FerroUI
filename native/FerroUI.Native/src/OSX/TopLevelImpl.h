//
//  TopLevelImpl.h
//  FerroUI.Native.OSX
//
//  Created by Benedikt Stebner on 16.05.24.
//

#ifndef TopLevelImpl_h
#define TopLevelImpl_h

#include "rendertarget.h"
#include "INSWindowHolder.h"
#include "FrnTextInputMethod.h"
#include "AutoFitContentView.h"
#include <list>

@class FrnAlerts;
@class FrnSharePicker;
@class FrnTextMenu;
@class FrnPlatformMenu;

// IFrnAlerts with the `alerts` feature of ferroui-native (FRN_ALERTS) only, IFrnHapticFeedback with
// its `haptics` feature (FRN_HAPTICS) only, IFrnSharePicker with its `share` feature (FRN_SHARE)
// only, IFrnPickerPanels with its `system-pickers` feature (FRN_SYSTEM_PICKERS) only, IFrnTextMenu
// with its `text-menu` feature (FRN_TEXT_MENU) only.
class TopLevelImpl : public virtual ComObject,
                     public virtual IFrnTopLevel,
#if FRN_ALERTS
                     public virtual IFrnAlerts,
#endif
#if FRN_HAPTICS
                     public virtual IFrnHapticFeedback,
#endif
#if FRN_SHARE
                     public virtual IFrnSharePicker,
#endif
#if FRN_SYSTEM_PICKERS
                     public virtual IFrnPickerPanels,
#endif
#if FRN_TEXT_MENU
                     public virtual IFrnTextMenu,
#endif
#if FRN_PLATFORM_MENU
                     public virtual IFrnPlatformMenu,
#endif
                     public INSViewHolder{
    
public:
    FORWARD_IUNKNOWN()
    BEGIN_INTERFACE_MAP()
    INTERFACE_MAP_ENTRY(IFrnTopLevel, IID_IFrnTopLevel)
#if FRN_ALERTS
    INTERFACE_MAP_ENTRY(IFrnAlerts, IID_IFrnAlerts)
#endif
#if FRN_HAPTICS
    INTERFACE_MAP_ENTRY(IFrnHapticFeedback, IID_IFrnHapticFeedback)
#endif
#if FRN_SHARE
    INTERFACE_MAP_ENTRY(IFrnSharePicker, IID_IFrnSharePicker)
#endif
#if FRN_SYSTEM_PICKERS
    INTERFACE_MAP_ENTRY(IFrnPickerPanels, IID_IFrnPickerPanels)
#endif
#if FRN_TEXT_MENU
    INTERFACE_MAP_ENTRY(IFrnTextMenu, IID_IFrnTextMenu)
#endif
#if FRN_PLATFORM_MENU
    INTERFACE_MAP_ENTRY(IFrnPlatformMenu, IID_IFrnPlatformMenu)
#endif
    END_INTERFACE_MAP()
    
    virtual ~TopLevelImpl();
    
    TopLevelImpl(IFrnTopLevelEvents* events);
                         
    virtual FrnView *GetNSView() override;
                         
    virtual HRESULT SetCursor(IFrnCursor* cursor) override;
                         
    virtual HRESULT GetScaling(double*ret) override;
                         
    virtual HRESULT GetClientSize(FrnSize *ret) override;
                           
    virtual HRESULT GetInputMethod(IFrnTextInputMethod **ppv) override;
                           
    virtual HRESULT ObtainNSViewHandle(void** retOut) override;
                                                  
    virtual HRESULT ObtainNSViewHandleRetained(void** retOut) override;
                           
    virtual HRESULT CreateSoftwareRenderTarget(IFrnSoftwareRenderTarget** ret) override;
                                                  
    virtual HRESULT CreateMetalRenderTarget(IFrnMetalDevice* device, IFrnMetalRenderTarget** ret) override;
                           
    virtual HRESULT CreateGlRenderTarget(IFrnGlContext* context, IFrnGlSurfaceRenderTarget** ret) override;

    virtual HRESULT CreateNativeControlHost(IFrnNativeControlHost **retOut) override;
                         
    virtual HRESULT Invalidate() override;
                         
    virtual HRESULT PointToClient(FrnPoint point, FrnPoint *ret) override;

    virtual HRESULT PointToScreen(FrnPoint point, FrnPoint *ret) override;
     
    virtual HRESULT SetTransparencyMode(FrnWindowTransparencyMode mode) override;

    virtual HRESULT GetCurrentDisplayId (CGDirectDisplayID* ret) override;

    virtual HRESULT BeginDragAndDropOperation(
        FrnDragDropEffects effects,
        FrnPoint point,
        IFrnClipboardDataSource* source,
        IFrnDndResultCallback* callback,
        void* sourceHandle) override;

#if FRN_ALERTS
    // IFrnAlerts: an NSAlert as a sheet on the window (FrnAlerts.mm, #1864).
    virtual HRESULT BeginAlert(const char* title, const char* message) override;
    virtual HRESULT AddAlertButton(const char* text, int flags) override;
    virtual HRESULT ShowAlert(IFrnAlertEvents* events) override;
    virtual void DismissAlert() override;
#endif
#if FRN_HAPTICS
    // IFrnHapticFeedback: the haptic feedback of the Force Touch trackpad (#1837).
    virtual HRESULT PerformHapticFeedback(FrnHapticFeedbackPattern pattern) override;
#endif
#if FRN_SHARE
    // IFrnSharePicker: the sharing service picker (FrnSharePicker.mm, #1848).
    virtual HRESULT BeginShare(const char* subject) override;
    virtual HRESULT AddShareText(const char* text) override;
    virtual HRESULT AddShareUrl(const char* url) override;
    virtual HRESULT AddShareFile(const char* path) override;
    virtual HRESULT AddShareImage(void* data, int length) override;
    virtual HRESULT ShowSharePicker(FrnRect anchor, bool hasAnchor, IFrnShareEvents* events) override;
#endif
#if FRN_SYSTEM_PICKERS
    // IFrnPickerPanels: the color and font panels as pickers (FrnPickerPanels.mm, #1855).
    virtual HRESULT ShowColorPanel(unsigned int argb, bool showsAlpha, IFrnPickerPanelEvents* events) override;
    virtual HRESULT ShowFontPanel(const char* familyName, double size, IFrnPickerPanelEvents* events) override;
    virtual void ClosePickerPanel() override;
#endif
#if FRN_TEXT_MENU
    // IFrnTextMenu: the context menu of a text view (FrnTextMenu.mm, #1797).
    virtual HRESULT ShowTextMenu(FrnRect anchor, int commands, const char* selectedText, bool editable,
                                 IFrnTextMenuEvents* events) override;
    virtual void MoveTextMenu(FrnRect anchor) override;
    virtual void HideTextMenu() override;
#endif
#if FRN_PLATFORM_MENU
    // IFrnPlatformMenu: the NSMenu of a MenuFlyout or a ContextMenu (FrnPlatformMenu.mm, #1858).
    virtual HRESULT BeginPlatformMenu() override;
    virtual HRESULT AddPlatformMenuItem(int parent, int id, const char* title, int flags, FrnKey key,
                                        FrnInputModifiers modifiers) override;
    virtual HRESULT AddPlatformMenuSeparator(int parent) override;
    virtual HRESULT SetPlatformMenuItemImage(int id, int pixelWidth, int pixelHeight, double width, double height,
                                             bool isTemplate, void* pixels, int length) override;
    virtual HRESULT ShowPlatformMenu(FrnRect anchor, IFrnPlatformMenuEvents* events) override;
    virtual void HidePlatformMenu() override;
#endif

protected:
    NSCursor *cursor;
    virtual void UpdateAppearance();
                           
public:
    NSObject<IRenderTarget> *currentRenderTarget;
    ComPtr<FrnTextInputMethod> InputMethod;
    ComPtr<IFrnTopLevelEvents> TopLevelEvents;
    FrnView *View;
#if FRN_ALERTS
    // The alerts of the top level, made by the first BeginAlert.
    FrnAlerts *Alerts;
#endif
#if FRN_SHARE
    // The sharing service picker, made by the first BeginShare.
    FrnSharePicker *SharePicker;
#endif
#if FRN_TEXT_MENU
    // The context menu of a text view, made by the first ShowTextMenu.
    FrnTextMenu *TextMenu;
#endif
#if FRN_PLATFORM_MENU
    // IFrnPlatformMenu: the NSMenu of a MenuFlyout or a ContextMenu (FrnPlatformMenu.mm, #1858).
    virtual HRESULT BeginPlatformMenu() override;
    virtual HRESULT AddPlatformMenuItem(int parent, int id, const char* title, int flags, FrnKey key,
                                        FrnInputModifiers modifiers) override;
    virtual HRESULT AddPlatformMenuSeparator(int parent) override;
    virtual HRESULT SetPlatformMenuItemImage(int id, int pixelWidth, int pixelHeight, double width, double height,
                                             bool isTemplate, void* pixels, int length) override;
    virtual HRESULT ShowPlatformMenu(FrnRect anchor, IFrnPlatformMenuEvents* events) override;
    virtual void HidePlatformMenu() override;
#endif

protected:
    NSCursor *cursor;
    virtual void UpdateAppearance();
                           
public:
    NSObject<IRenderTarget> *currentRenderTarget;
    ComPtr<FrnTextInputMethod> InputMethod;
    ComPtr<IFrnTopLevelEvents> TopLevelEvents;
    FrnView *View;
#if FRN_ALERTS
    // The alerts of the top level, made by the first BeginAlert.
    FrnAlerts *Alerts;
#endif
#if FRN_TEXT_MENU
    // The context menu of a text view, made by the first ShowTextMenu.
    FrnTextMenu *TextMenu;
#endif
#if FRN_PLATFORM_MENU
    // The menu of a MenuFlyout or a ContextMenu, made by the first BeginPlatformMenu.
    FrnPlatformMenu *PlatformMenu;
#endif
                         
    void UpdateCursor();
    virtual void SetClientSize(NSSize size);
};

#endif /* TopLevelImpl_h */
