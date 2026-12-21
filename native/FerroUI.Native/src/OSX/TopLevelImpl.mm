#import <AppKit/AppKit.h>
#import <Cocoa/Cocoa.h>
#include "automation.h"
#include "cursor.h"
#include "AutoFitContentView.h"
#include "TopLevelImpl.h"
#include "FrnTextInputMethod.h"
#include "FrnView.h"
#if FRN_ALERTS
#include "FrnAlerts.h"
#endif
#if FRN_SHARE
#include "FrnSharePicker.h"
#endif
#if FRN_SYSTEM_PICKERS
#include "FrnPickerPanels.h"
#endif
#if FRN_TEXT_MENU
#include "FrnTextMenu.h"
#endif
#if FRN_PLATFORM_MENU
#include "FrnPlatformMenu.h"
#endif
#include "common.h"
#include "clipboard.h"

TopLevelImpl::~TopLevelImpl() {
#if FRN_ALERTS
    [Alerts dismiss];
    Alerts = nil;
#endif
#if FRN_TEXT_MENU
    [TextMenu hide];
    TextMenu = nil;
#endif
#if FRN_PLATFORM_MENU
    [PlatformMenu hide];
    PlatformMenu = nil;
#endif
    View = nullptr;
}

TopLevelImpl::TopLevelImpl(IFrnTopLevelEvents *events) {
    TopLevelEvents = events;
    
    View = [[FrnView alloc] initWithParent:this];
    InputMethod = new FrnTextInputMethod(View);
}

HRESULT TopLevelImpl::GetScaling(double *ret) {
    START_COM_CALL;

    @autoreleasepool {
        if (ret == nullptr)
            return E_POINTER;

        if ([View window] == nullptr) {
            *ret = 1;
            return S_OK;
        }

        *ret = [[View window] backingScaleFactor];
        
        return S_OK;
    }
}

HRESULT TopLevelImpl::GetClientSize(FrnSize *ret) {
    START_COM_CALL;

    @autoreleasepool {
        if (ret == nullptr)
            return E_POINTER;

        NSRect frame = [View frame];
        
        ret->Width = frame.size.width;
        ret->Height = frame.size.height;

        return S_OK;
    }
}

HRESULT TopLevelImpl::GetInputMethod(IFrnTextInputMethod **retOut) {
    START_COM_CALL;

    *retOut = InputMethod;

    return S_OK;
}

HRESULT TopLevelImpl::ObtainNSViewHandle(void **ret) {
    START_COM_CALL;

    if (ret == nullptr) {
        return E_POINTER;
    }

    *ret = (__bridge void *) View;

    return S_OK;
}

HRESULT TopLevelImpl::ObtainNSViewHandleRetained(void **ret) {
    START_COM_CALL;

    if (ret == nullptr) {
        return E_POINTER;
    }

    *ret = (__bridge_retained void *) View;

    return S_OK;
}

HRESULT TopLevelImpl::SetCursor(IFrnCursor *cursor) {
    START_COM_CALL;

    @autoreleasepool {
        Cursor *frnCursor = dynamic_cast<Cursor *>(cursor);
        this->cursor = frnCursor->GetNative();
        UpdateCursor();

        if (frnCursor->IsHidden()) {
            [NSCursor hide];
        } else {
            [NSCursor unhide];
        }

        return S_OK;
    }
}

void TopLevelImpl::OnTrackingAreaEvent(NSEvent* __unsafe_unretained event) {
    // Only react to our own view's tracking area. Other views in the window (the theme frame,
    // the titlebar, native control hosts) have tracking areas of their own, and reacting to
    // those would reset the cursor to the arrow in the middle of the content.
    // The event outlives the call and the objects read from it are only compared or messaged
    // once, so none of them is retained.
    NSTrackingArea* __unsafe_unretained area = event.trackingArea;
    if (area != nil) {
        id __unsafe_unretained owner = area.owner;
        if (owner != View)
            return;
    }

    if (event.type == NSEventTypeMouseEntered) {
        UpdateCursor();
    } else {
        NSCursor* __unsafe_unretained arrow = NSCursor.arrowCursor;
        [arrow set];
    }
}

void TopLevelImpl::UpdateCursor() {
    if (cursor != nil) {
        [cursor set];
    }
}

HRESULT TopLevelImpl::CreateSoftwareRenderTarget(IFrnSoftwareRenderTarget **ppv) {
    START_COM_CALL;

    if(![NSThread isMainThread])
        return COR_E_INVALIDOPERATION;

    if (View == NULL)
        return E_FAIL;

    auto target = [[IOSurfaceRenderTarget alloc] initWithOpenGlContext: nil];
    *ppv = [target createSoftwareRenderTarget];
    [View setRenderTarget: target];
    return S_OK;
}

HRESULT TopLevelImpl::CreateGlRenderTarget(IFrnGlContext* glContext, IFrnGlSurfaceRenderTarget **ppv) {
    START_COM_CALL;

    if(![NSThread isMainThread])
        return COR_E_INVALIDOPERATION;

    if (View == NULL)
        return E_FAIL;

    auto target = [[IOSurfaceRenderTarget alloc] initWithOpenGlContext: glContext];
    *ppv = [target createSurfaceRenderTarget];
    [View setRenderTarget: target];
    return S_OK;
}

HRESULT TopLevelImpl::CreateMetalRenderTarget(IFrnMetalDevice* device, IFrnMetalRenderTarget **ppv) {
    START_COM_CALL;

    if(![NSThread isMainThread])
        return COR_E_INVALIDOPERATION;

    if (View == NULL)
        return E_FAIL;

    auto target = [[MetalRenderTarget alloc] initWithDevice: device];
    [View setRenderTarget: target];
    [target getRenderTarget: ppv];
    return S_OK;
}

HRESULT TopLevelImpl::CreateNativeControlHost(IFrnNativeControlHost **retOut) {
    START_COM_CALL;

    if (View == NULL)
        return E_FAIL;
    *retOut = ::CreateNativeControlHost(View);
    return S_OK;
}

FrnView *TopLevelImpl::GetNSView() {
    return View;
}

HRESULT TopLevelImpl::Invalidate() {
    START_COM_CALL;

    @autoreleasepool {
        [View setNeedsDisplayInRect:[View frame]];

        return S_OK;
    }
}

HRESULT TopLevelImpl::PointToClient(FrnPoint point, FrnPoint *ret) {
    START_COM_CALL;

    @autoreleasepool {
        if (ret == nullptr) {
            return E_POINTER;
        }

        auto window = [View window];
        
        if(window == nullptr){
            ret = &point;
            
            return S_OK;
        }
        
        auto frame = [View frame];
        
        auto viewRect = [View convertRect:frame toView:nil];
        
        auto viewScreenRect = [window convertRectToScreen:viewRect];
        
        auto primaryDisplayHeight = NSMaxY([[[NSScreen screens] firstObject] frame]);
        
        //Window coord are bottom to top so we need to adjust by primaryScreenHeight
        auto viewScreenLocation = NSMakePoint(viewScreenRect.origin.x, primaryDisplayHeight - viewScreenRect.origin.y - frame.size.height);
        
        //Substract client point from screen position of the view
        auto localPoint = NSMakePoint(point.X - viewScreenLocation.x, point.Y - viewScreenLocation.y);
        
        point = ToFrnPoint(localPoint);

        *ret = point;

        return S_OK;
    }
}

HRESULT TopLevelImpl::PointToScreen(FrnPoint point, FrnPoint *ret) {
    START_COM_CALL;

    @autoreleasepool {
        if (ret == nullptr) {
            return E_POINTER;
        }
        
        auto window = [View window];
        
        if(window == nullptr){
            ret = &point;
            
            return S_OK;
        }
        
        auto frame = [View frame];
        
        //Get rect inside current window
        auto viewRect = [View convertRect:frame toView:nil];
        
        //Get screen rect of the view
        auto viewScreenRect = [window convertRectToScreen:viewRect];
               
        auto primaryDisplayHeight = NSMaxY([[[NSScreen screens] firstObject] frame]);
        
        //Window coord are bottom to top so we need to adjust by primaryScreenHeight
        auto viewScreenLocation = NSMakePoint(viewScreenRect.origin.x, primaryDisplayHeight - viewScreenRect.origin.y - frame.size.height);

        //Add client point to screen position of the view
        auto screenPoint = ToFrnPoint(NSMakePoint(viewScreenLocation.x + point.X, viewScreenLocation.y + point.Y));
        
        *ret = screenPoint;

        return S_OK;
    }
}

HRESULT TopLevelImpl::SetTransparencyMode(FrnWindowTransparencyMode mode) {
    START_COM_CALL;

    return S_OK;
}

HRESULT TopLevelImpl::GetCurrentDisplayId (CGDirectDisplayID* ret) {
    START_COM_CALL;

    auto window = [View window];
    *ret = [window.screen av_displayId];

    return S_OK;
}

void TopLevelImpl::UpdateAppearance() {
    
}

HRESULT TopLevelImpl::BeginDragAndDropOperation(
    FrnDragDropEffects effects,
    FrnPoint point,
    IFrnClipboardDataSource* source,
    IFrnDndResultCallback* callback,
    void* sourceHandle)
{
    START_COM_CALL;

    if (View == NULL)
        return E_FAIL;

    auto nsevent = [NSApp currentEvent];
    auto nseventType = [nsevent type];

    // If current event isn't a mouse one (probably due to malfunctioning user app)
    // attempt to forge a new one
    if (!((nseventType >= NSEventTypeLeftMouseDown && nseventType <= NSEventTypeMouseExited)
            || (nseventType >= NSEventTypeOtherMouseDown && nseventType <= NSEventTypeOtherMouseDragged))) {
        // For TopLevelImpl, we don't have a Window so we use the View's window
        auto window = [View window];
        if (window != nil) {
            NSRect convertRect = [window convertRectToScreen:NSMakeRect(point.X, point.Y, 0.0, 0.0)];
            auto nspoint = NSMakePoint(convertRect.origin.x, convertRect.origin.y);
            CGPoint cgpoint = NSPointToCGPoint(nspoint);
            auto cgevent = CGEventCreateMouseEvent(NULL, kCGEventLeftMouseDown, cgpoint, kCGMouseButtonLeft);
            nsevent = [NSEvent eventWithCGEvent:cgevent];
            CFRelease(cgevent);
        }
    }

    auto itemCount = source->GetItemCount();
    auto draggingItems = [NSMutableArray<NSDraggingItem*> arrayWithCapacity:itemCount];
    auto dragItemImage = [NSImage imageNamed:NSImageNameMultipleDocuments];
    NSRect dragItemRect = {(float) point.X, (float) point.Y, [dragItemImage size].width, [dragItemImage size].height};

    for (auto i = 0; i < itemCount; ++i)
    {
        ComPtr<IFrnClipboardDataItem> item;
        if(S_OK != source->GetItem(i, item.getPPV()))
            continue;
        auto writeableItem = [[WriteableClipboardItem alloc] initWithItem:item source:source];
        auto draggingItem = [[NSDraggingItem alloc] initWithPasteboardWriter:writeableItem];
        [draggingItem setDraggingFrame:dragItemRect contents:dragItemImage];
        [draggingItems addObject:draggingItem];
    }

    int op = 0;
    int ieffects = (int) effects;
    if ((ieffects & (int) FrnDragDropEffects::Copy) != 0)
        op |= NSDragOperationCopy;
    if ((ieffects & (int) FrnDragDropEffects::Link) != 0)
        op |= NSDragOperationLink;
    if ((ieffects & (int) FrnDragDropEffects::Move) != 0)
        op |= NSDragOperationMove;

    [View beginDraggingSessionWithItems:draggingItems
                                  event:nsevent
                                 source:CreateDraggingSource((NSDragOperation) op, callback, sourceHandle)];
    return S_OK;
}

// The alerts of the `alerts` feature (FRN_ALERTS).
#if FRN_ALERTS
static NSString* AlertString(const char* text)
{
    NSString* string = text != nullptr ? [NSString stringWithUTF8String:text] : nil;
    return string;
}

HRESULT TopLevelImpl::BeginAlert(const char* title, const char* message) {
    START_COM_CALL;

    @autoreleasepool {
        if (View == nullptr)
            return E_FAIL;
        if (Alerts == nil)
            Alerts = [[FrnAlerts alloc] initWithView:View];
        [Alerts beginWithTitle:AlertString(title) message:AlertString(message)];
        return S_OK;
    }
}

HRESULT TopLevelImpl::AddAlertButton(const char* text, int flags) {
    START_COM_CALL;

    @autoreleasepool {
        NSString* title = AlertString(text);
        if (Alerts == nil || title == nil)
            return E_INVALIDARG;
        return [Alerts addButton:title flags:flags] ? S_OK : E_FAIL;
    }
}

HRESULT TopLevelImpl::ShowAlert(IFrnAlertEvents* events) {
    START_COM_CALL;

    @autoreleasepool {
        if (events == nullptr)
            return E_POINTER;
        if (Alerts == nil)
            return E_FAIL;
        return [Alerts showWithEvents:events] ? S_OK : E_FAIL;
    }
}

void TopLevelImpl::DismissAlert() {
    START_COM_CALL;

    @autoreleasepool {
        [Alerts dismiss];
    }
}
#endif // FRN_ALERTS

// The haptic feedback of the trackpad of the `haptics` feature (FRN_HAPTICS).
#if FRN_HAPTICS
HRESULT TopLevelImpl::PerformHapticFeedback(FrnHapticFeedbackPattern pattern) {
    START_COM_CALL;

    @autoreleasepool {
        NSHapticFeedbackPattern nsPattern;
        switch (pattern)
        {
            case FrnHapticFeedbackPatternGeneric:
                nsPattern = NSHapticFeedbackPatternGeneric;
                break;
            case FrnHapticFeedbackPatternAlignment:
                nsPattern = NSHapticFeedbackPatternAlignment;
                break;
            case FrnHapticFeedbackPatternLevelChange:
                nsPattern = NSHapticFeedbackPatternLevelChange;
                break;
            default:
                return E_INVALIDARG;
        }
        // The system plays it only on a Force Touch trackpad the user is touching.
        [[NSHapticFeedbackManager defaultPerformer] performFeedbackPattern:nsPattern
                                                           performanceTime:NSHapticFeedbackPerformanceTimeDefault];
        return S_OK;
    }
}
#endif // FRN_HAPTICS

// The sharing service picker of the `share` feature (FRN_SHARE).
#if FRN_SHARE
HRESULT TopLevelImpl::BeginShare(const char* subject) {
    START_COM_CALL;

    @autoreleasepool {
        if (View == nullptr)
            return E_FAIL;
        if (SharePicker == nil)
            SharePicker = [[FrnSharePicker alloc] initWithView:View];
        [SharePicker beginWithSubject:subject != nullptr ? [NSString stringWithUTF8String:subject] : nil];
        return S_OK;
    }
}

HRESULT TopLevelImpl::AddShareText(const char* text) {
    START_COM_CALL;

    @autoreleasepool {
        NSString* string = text != nullptr ? [NSString stringWithUTF8String:text] : nil;
        if (SharePicker == nil || string == nil)
            return E_INVALIDARG;
        [SharePicker addItem:string];
        return S_OK;
    }
}

HRESULT TopLevelImpl::AddShareUrl(const char* url) {
    START_COM_CALL;

    @autoreleasepool {
        NSString* string = url != nullptr ? [NSString stringWithUTF8String:url] : nil;
        NSURL* value = string != nil ? [NSURL URLWithString:string] : nil;
        if (SharePicker == nil || value == nil)
            return E_INVALIDARG;
        [SharePicker addItem:value];
        return S_OK;
    }
}

HRESULT TopLevelImpl::AddShareFile(const char* path) {
    START_COM_CALL;

    @autoreleasepool {
        NSString* string = path != nullptr ? [NSString stringWithUTF8String:path] : nil;
        if (SharePicker == nil || [string length] == 0)
            return E_INVALIDARG;
        [SharePicker addItem:[NSURL fileURLWithPath:string]];
        return S_OK;
    }
}

HRESULT TopLevelImpl::AddShareImage(void* data, int length) {
    START_COM_CALL;

    @autoreleasepool {
        if (SharePicker == nil || data == nullptr || length <= 0)
            return E_INVALIDARG;
        NSImage* image = [[NSImage alloc] initWithData:[NSData dataWithBytes:data length:(NSUInteger)length]];
        if (image == nil)
            return E_INVALIDARG;
        [SharePicker addItem:image];
        return S_OK;
    }
}

HRESULT TopLevelImpl::ShowSharePicker(FrnRect anchor, bool hasAnchor, IFrnShareEvents* events) {
    START_COM_CALL;

    @autoreleasepool {
        if (events == nullptr)
            return E_POINTER;
        if (SharePicker == nil)
            return E_FAIL;
        return [SharePicker showAt:anchor hasAnchor:hasAnchor events:events] ? S_OK : E_FAIL;
    }
}
#endif // FRN_SHARE

// The color and font panels of the `system-pickers` feature (FRN_SYSTEM_PICKERS).
#if FRN_SYSTEM_PICKERS
HRESULT TopLevelImpl::ShowColorPanel(unsigned int argb, bool showsAlpha, IFrnPickerPanelEvents* events) {
    START_COM_CALL;

    @autoreleasepool {
        if (events == nullptr)
            return E_POINTER;
        NSColor* color = [NSColor colorWithSRGBRed:((argb >> 16) & 0xFF) / 255.0
                                             green:((argb >> 8) & 0xFF) / 255.0
                                              blue:(argb & 0xFF) / 255.0
                                             alpha:((argb >> 24) & 0xFF) / 255.0];
        [[FrnPickerPanels shared] showColor:color showsAlpha:showsAlpha events:events];
        return S_OK;
    }
}

HRESULT TopLevelImpl::ShowFontPanel(const char* familyName, double size, IFrnPickerPanelEvents* events) {
    START_COM_CALL;

    @autoreleasepool {
        if (events == nullptr)
            return E_POINTER;
        NSString* family = familyName != nullptr ? [NSString stringWithUTF8String:familyName] : nil;
        [[FrnPickerPanels shared] showFontFamily:family size:size events:events];
        return S_OK;
    }
}

void TopLevelImpl::ClosePickerPanel() {
    START_COM_CALL;

    @autoreleasepool {
        [[FrnPickerPanels shared] close];
    }
}
#endif // FRN_SYSTEM_PICKERS

#if FRN_TEXT_MENU
HRESULT TopLevelImpl::ShowTextMenu(FrnRect anchor, int commands, const char* selectedText, bool editable,
                                   IFrnTextMenuEvents* events) {
    START_COM_CALL;

    @autoreleasepool {
        if (events == nullptr)
            return E_POINTER;
        if (View == nullptr)
            return E_FAIL;
        if (TextMenu == nil)
            TextMenu = [[FrnTextMenu alloc] initWithView:View];
        NSString* text = selectedText != nullptr ? [NSString stringWithUTF8String:selectedText] : nil;
        bool shown = [TextMenu showAt:anchor commands:commands selectedText:text editable:editable events:events];
        return shown ? S_OK : E_FAIL;
    }
}

void TopLevelImpl::MoveTextMenu(FrnRect anchor) {
    START_COM_CALL;
    [TextMenu moveTo:anchor];
}

void TopLevelImpl::HideTextMenu() {
    START_COM_CALL;
    [TextMenu hide];
}
#endif // FRN_TEXT_MENU

// The menus of MenuFlyout and ContextMenu of the `platform-menu` feature (FRN_PLATFORM_MENU).
#if FRN_PLATFORM_MENU
HRESULT TopLevelImpl::BeginPlatformMenu() {
    START_COM_CALL;

    @autoreleasepool {
        if (View == nullptr)
            return E_FAIL;
        if (PlatformMenu == nil)
            PlatformMenu = [[FrnPlatformMenu alloc] initWithView:View];
        return [PlatformMenu begin] ? S_OK : E_FAIL;
    }
}

HRESULT TopLevelImpl::AddPlatformMenuItem(int parent, int id, const char* title, int flags, FrnKey key,
                                          FrnInputModifiers modifiers) {
    START_COM_CALL;

    @autoreleasepool {
        if (PlatformMenu == nil)
            return E_FAIL;
        NSString* text = title != nullptr ? [NSString stringWithUTF8String:title] : @"";
        if (text == nil)
            text = @"";
        bool added = [PlatformMenu addItem:id parent:parent title:text flags:flags key:key modifiers:modifiers];
        return added ? S_OK : E_INVALIDARG;
    }
}

HRESULT TopLevelImpl::AddPlatformMenuSeparator(int parent) {
    START_COM_CALL;

    @autoreleasepool {
        if (PlatformMenu == nil)
            return E_FAIL;
        return [PlatformMenu addSeparator:parent] ? S_OK : E_INVALIDARG;
    }
}

HRESULT TopLevelImpl::SetPlatformMenuItemImage(int id, int pixelWidth, int pixelHeight, double width, double height,
                                               bool isTemplate, void* pixels, int length) {
    START_COM_CALL;

    @autoreleasepool {
        if (PlatformMenu == nil)
            return E_FAIL;
        if (pixels == nullptr || pixelWidth <= 0 || pixelHeight <= 0 || length < pixelWidth * pixelHeight * 4)
            return E_INVALIDARG;
        // 8-bit RGBA with premultiplied alpha (the bitmap format 0), in sRGB.
        NSBitmapImageRep* rep = [[NSBitmapImageRep alloc] initWithBitmapDataPlanes:nullptr
                                                                        pixelsWide:pixelWidth
                                                                        pixelsHigh:pixelHeight
                                                                     bitsPerSample:8
                                                                   samplesPerPixel:4
                                                                          hasAlpha:YES
                                                                          isPlanar:NO
                                                                    colorSpaceName:NSDeviceRGBColorSpace
                                                                      bitmapFormat:0
                                                                       bytesPerRow:pixelWidth * 4
                                                                      bitsPerPixel:32];
        if (rep == nil)
            return E_FAIL;
        memcpy([rep bitmapData], pixels, (size_t)pixelWidth * pixelHeight * 4);
        rep = [rep bitmapImageRepByRetaggingWithColorSpace:[NSColorSpace sRGBColorSpace]];
        NSSize size = NSMakeSize(width, height);
        [rep setSize:size];
        NSImage* image = [[NSImage alloc] initWithSize:size];
        [image addRepresentation:rep];
        [image setTemplate:isTemplate];
        return [PlatformMenu setImage:image forItem:id] ? S_OK : E_INVALIDARG;
    }
}

HRESULT TopLevelImpl::ShowPlatformMenu(FrnRect anchor, IFrnPlatformMenuEvents* events) {
    START_COM_CALL;

    @autoreleasepool {
        if (events == nullptr)
            return E_POINTER;
        if (PlatformMenu == nil)
            return E_FAIL;
        return [PlatformMenu showAt:anchor events:events] ? S_OK : E_FAIL;
    }
}

void TopLevelImpl::HidePlatformMenu() {
    START_COM_CALL;
    [PlatformMenu hide];
}
#endif // FRN_PLATFORM_MENU

void TopLevelImpl::SetClientSize(NSSize size){
    [View setFrameSize:size];
}

extern IFrnTopLevel* CreateFrnTopLevel(IFrnTopLevelEvents* events)
{
    @autoreleasepool
    {
        IFrnTopLevel* ptr = (IFrnTopLevel*)new TopLevelImpl(events);
        return ptr;
    }
}
