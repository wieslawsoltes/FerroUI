#pragma once
#import <AppKit/AppKit.h>
#include "common.h"

@class FrnView;

// The NSAlert of a text-only ContentDialog of the framework, as a sheet on the window of a top
// level (IFrnAlerts, #1864, docs/porting/native-os-integration.md, section 3.9). A FerroUI
// addition.
@interface FrnAlerts : NSObject
-(nonnull instancetype) initWithView:(nonnull FrnView*)view;
-(void) beginWithTitle:(nullable NSString*)title message:(nullable NSString*)message;
-(BOOL) addButton:(nonnull NSString*)text flags:(int)flags;
// Begins the sheet; NO when the view has no window or no alert was begun.
-(BOOL) showWithEvents:(const ComPtr<IFrnAlertEvents>&)events;
-(void) dismiss;
@end
