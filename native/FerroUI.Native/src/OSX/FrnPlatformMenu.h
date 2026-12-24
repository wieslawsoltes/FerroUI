#pragma once
#import <AppKit/AppKit.h>
#include "common.h"

@class FrnView;

// The NSMenu of a MenuFlyout or a ContextMenu of the framework for a top level (IFrnPlatformMenu,
// #1858, docs/porting/native-os-integration.md, section 3.8): the framework builds the model of
// the menu (items with their key equivalents, check and radio states and icons, separators and
// sub-menus), the object shows it over the view and reports the chosen item through
// IFrnPlatformMenuEvents. A FerroUI addition.
@interface FrnPlatformMenu : NSObject <NSMenuItemValidation>
-(nonnull instancetype) initWithView:(nonnull FrnView*)view;
// Drops the menu about to open or open and starts a new model; NO when the view has no window.
-(BOOL) begin;
-(BOOL) addItem:(int)itemId
         parent:(int)parent
          title:(nonnull NSString*)title
          flags:(int)flags
            key:(FrnKey)key
      modifiers:(FrnInputModifiers)modifiers;
-(BOOL) addSeparator:(int)parent;
-(BOOL) setImage:(nonnull NSImage*)image forItem:(int)itemId;
// Opens the model on the next turn of the run loop; NO when the view has no window.
-(BOOL) showAt:(FrnRect)anchor events:(const ComPtr<IFrnPlatformMenuEvents>&)events;
-(void) hide;
@end
