#include "common.h"
#include "cursor.h"

class CursorFactory : public ComSingleObject<IFrnCursorFactory, &IID_IFrnCursorFactory>
{
public:
    FORWARD_IUNKNOWN()
    
    virtual HRESULT GetCursor (FrnStandardCursorType cursorType, ComPtr<IFrnCursor>& retOut) override
    {
        // Made when it is asked for: the first window needs one of them, not all.
        NSCursor* cursor;
        switch (cursorType)
        {
            case CursorArrow:
            case CursorAppStarting:
            case CursorWait:
            case CursorNone:
                cursor = [NSCursor arrowCursor];
                break;
            case CursorTopLeftCorner:
            case CursorTopRightCorner:
            case CursorBottomLeftCorner:
            case CursorBottomRightCorner:
            case CursorCross:
            case CursorSizeAll:
                cursor = [NSCursor crosshairCursor];
                break;
            case CursorSizeNorthSouth: cursor = [NSCursor resizeUpDownCursor]; break;
            case CursorSizeWestEast: cursor = [NSCursor resizeLeftRightCursor]; break;
            case CursorTopSide:
            case CursorUpArrow:
                cursor = [NSCursor resizeUpCursor];
                break;
            case CursorBottomSize: cursor = [NSCursor resizeDownCursor]; break;
            case CursorDragCopy: cursor = [NSCursor dragCopyCursor]; break;
            case CursorDragMove: cursor = [NSCursor openHandCursor]; break;
            case CursorDragLink: cursor = [NSCursor dragLinkCursor]; break;
            case CursorHand: cursor = [NSCursor pointingHandCursor]; break;
            case CursorHelp: cursor = [NSCursor contextualMenuCursor]; break;
            case CursorIbeam: cursor = [NSCursor IBeamCursor]; break;
            case CursorLeftSide: cursor = [NSCursor resizeLeftCursor]; break;
            case CursorRightSide: cursor = [NSCursor resizeRightCursor]; break;
            case CursorNo: cursor = [NSCursor operationNotAllowedCursor]; break;
            default:
                retOut = ComPtr<IFrnCursor>();
                return S_OK;
        }
        retOut = comnew<Cursor>(cursor, cursorType == CursorNone);
        return S_OK;
    }
    
    virtual HRESULT CreateCustomCursor (void* bitmapData, size_t length, FrnPixelSize hotPixel, ComPtr<IFrnCursor>& retOut) override
    {
        @autoreleasepool
        {
            if(bitmapData == nullptr)
            {
                return E_POINTER;
            }
            
            NSData *imageData = [NSData dataWithBytes:bitmapData length:length];
            NSImage *image = [[NSImage alloc] initWithData:imageData];
            
            
            NSPoint hotSpot;
            hotSpot.x = hotPixel.Width;
            hotSpot.y = hotPixel.Height;
            
            retOut = comnew<Cursor>([[NSCursor new] initWithImage: image hotSpot: hotSpot]);
            
            return S_OK;
        }
    }
};

extern ComPtr<IFrnCursorFactory> CreateCursorFactory()
{
    return comnew<CursorFactory>();
}
