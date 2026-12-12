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

// IFrnAlerts with the `alerts` feature of ferroui-native (FRN_ALERTS) only, IFrnPickerPanels with
// its `system-pickers` feature (FRN_SYSTEM_PICKERS) only.
class TopLevelImpl : public virtual ComObject,
                     public virtual IFrnTopLevel,
#if FRN_ALERTS
                     public virtual IFrnAlerts,
#endif
#if FRN_SYSTEM_PICKERS
                     public virtual IFrnPickerPanels,
#endif
                     public INSViewHolder{
    
public:
    FORWARD_IUNKNOWN()
    BEGIN_INTERFACE_MAP()
    INTERFACE_MAP_ENTRY(IFrnTopLevel, IID_IFrnTopLevel)
#if FRN_ALERTS
    INTERFACE_MAP_ENTRY(IFrnAlerts, IID_IFrnAlerts)
#endif
#if FRN_SYSTEM_PICKERS
    INTERFACE_MAP_ENTRY(IFrnPickerPanels, IID_IFrnPickerPanels)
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
#if FRN_SYSTEM_PICKERS
    // IFrnPickerPanels: the color and font panels as pickers (FrnPickerPanels.mm, #1855).
    virtual HRESULT ShowColorPanel(unsigned int argb, bool showsAlpha, IFrnPickerPanelEvents* events) override;
    virtual HRESULT ShowFontPanel(const char* familyName, double size, IFrnPickerPanelEvents* events) override;
    virtual void ClosePickerPanel() override;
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
                         
    void UpdateCursor();
    virtual void SetClientSize(NSSize size);
};

#endif /* TopLevelImpl_h */
