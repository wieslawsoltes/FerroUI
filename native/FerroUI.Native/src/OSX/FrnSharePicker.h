#pragma once
#import <AppKit/AppKit.h>
#include "common.h"

@class FrnView;

// The sharing service picker of a top level for the share UI of the framework (IFrnSharePicker,
// #1848, docs/porting/native-os-integration.md, section 3.6). A FerroUI addition.
@interface FrnSharePicker : NSObject <NSSharingServicePickerDelegate, NSSharingServiceDelegate>
-(nonnull instancetype) initWithView:(nonnull FrnView*)view;
-(void) beginWithSubject:(nullable NSString*)subject;
-(void) addItem:(nonnull id)item;
// Shows the picker; NO when the view has no window or there is nothing to share.
-(BOOL) showAt:(FrnRect)anchor hasAnchor:(bool)hasAnchor events:(const ComPtr<IFrnShareEvents>&)events;
@end
