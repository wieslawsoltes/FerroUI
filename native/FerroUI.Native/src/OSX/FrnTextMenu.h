#pragma once
#import <AppKit/AppKit.h>
#include "common.h"

@class FrnView;

// The context menu of a text view for a text control of a top level (IFrnTextMenu, #1797,
// docs/porting/native-text-services.md): an NSMenu with Look Up, the standard edit items, Share
// and the Services for the selected text, shown as a context menu of the view. The text control
// stays in the framework: the items run its commands through IFrnTextMenuEvents, and the object
// is the Services requestor of its selected text (NSServicesMenuRequestor) while the menu is open.
// A FerroUI addition.
@interface FrnTextMenu : NSObject <NSServicesMenuRequestor>
-(nonnull instancetype) initWithView:(nonnull FrnView*)view;
// Opens the menu on the next turn of the run loop; NO when the view has no window.
-(BOOL) showAt:(FrnRect)anchor
      commands:(int)commands
  selectedText:(nullable NSString*)selectedText
      editable:(bool)editable
        events:(const ComPtr<IFrnTextMenuEvents>&)events;
-(void) moveTo:(FrnRect)anchor;
-(void) hide;
// The answer of the view to validRequestorForSendType:returnType: while the menu is open: this
// object for the text of the selection, nil otherwise.
-(nullable id) validRequestorForSendType:(nullable NSPasteboardType)sendType
                              returnType:(nullable NSPasteboardType)returnType;
@end
