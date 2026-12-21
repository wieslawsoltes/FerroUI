#import <AppKit/AppKit.h>
#include "FrnMenuPresenter.h"
#include "FrnView.h"
#include "KeyTransform.h"

// The opening of the text menu and the platform menus, with either feature of ferroui-native
// (FRN_TEXT_MENU, FRN_PLATFORM_MENU) only; the key equivalents below serve the application menu.
#if FRN_TEXT_MENU || FRN_PLATFORM_MENU
void FrnPopUpMenu(NSMenu* menu, FrnView* view, FrnRect anchor)
{
    if (anchor.Width > 0 || anchor.Height > 0)
    {
        // Below the rectangle, its left edge aligned (the view is flipped).
        [menu popUpMenuPositioningItem:nil
                            atLocation:NSMakePoint(anchor.X, anchor.Y + anchor.Height)
                                inView:view];
        return;
    }

    NSWindow* window = [view window];
    NSPoint location = [view convertPoint:NSMakePoint(anchor.X, anchor.Y) toView:nil];
    NSEvent* event = [NSEvent mouseEventWithType:NSEventTypeRightMouseDown
                                        location:location
                                   modifierFlags:0
                                       timestamp:[[NSProcessInfo processInfo] systemUptime]
                                    windowNumber:[window windowNumber]
                                         context:nil
                                     eventNumber:0
                                      clickCount:1
                                        pressure:1.0];
    [NSMenu popUpContextMenu:menu withEvent:event forView:view];
}
#endif

void FrnSetMenuItemKeyEquivalent(NSMenuItem* item, FrnKey key, FrnInputModifiers modifiers)
{
    if (key != FrnKeyNone)
    {
        uint16_t menuChar = MenuCharFromVirtualKey(key);
        if (menuChar != 0)
        {
            NSEventModifierFlags flags = 0;
            if (modifiers & Control)
                flags |= NSEventModifierFlagControl;
            if (modifiers & Shift)
                flags |= NSEventModifierFlagShift;
            if (modifiers & Alt)
                flags |= NSEventModifierFlagOption;
            if (modifiers & Windows)
                flags |= NSEventModifierFlagCommand;
            [item setKeyEquivalent:[NSString stringWithCharacters:&menuChar length:1]];
            [item setKeyEquivalentModifierMask:flags];
            return;
        }
    }
    [item setKeyEquivalent:@""];
    [item setKeyEquivalentModifierMask:0];
}
