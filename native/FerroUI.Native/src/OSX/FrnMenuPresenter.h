#pragma once
#import <AppKit/AppKit.h>
#include "common.h"

@class FrnView;

// What the menus of the platform that FerroUI shows over its view share (#1858): the text menu
// (FrnTextMenu.mm, #1797), the menus of MenuFlyout and ContextMenu (FrnPlatformMenu.mm) and the
// application menu (menu.mm). A FerroUI addition (docs/porting/native-os-integration.md, 3.8).

// Opens `menu` over `view` and returns when it closed. A point anchor (a rectangle of zero size)
// opens it as a context menu at the point (the menus of a pointer, a long press and the menu
// key); a rectangle opens it below its bottom-left corner (popUpMenuPositioningItem). The anchor
// is in points of the flipped view, the device-independent pixels of the top level.
void FrnPopUpMenu(NSMenu* _Nonnull menu, FrnView* _Nonnull view, FrnRect anchor);

// Sets the key equivalent of `item` for a key and modifiers of the framework: Control, Shift,
// Alt (Option) and Meta (Command); no key, or a key without a character, clears it.
void FrnSetMenuItemKeyEquivalent(NSMenuItem* _Nonnull item, FrnKey key, FrnInputModifiers modifiers);
