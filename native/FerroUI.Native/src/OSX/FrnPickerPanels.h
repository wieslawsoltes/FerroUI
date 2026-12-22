#pragma once
#import <AppKit/AppKit.h>
#include "common.h"

// The shared color and font panels as the color and font pickers of the framework
// (IFrnPickerPanels, #1855, docs/porting/native-os-integration.md, section 3.7). The panels are
// shared by the application, so one object serves every top level; the picker that opened a
// panel last is the one told its value when the user closes it. A FerroUI addition.
@interface FrnPickerPanels : NSObject
+(nonnull FrnPickerPanels*) shared;
-(void) showColor:(nonnull NSColor*)color showsAlpha:(bool)showsAlpha events:(const ComPtr<IFrnPickerPanelEvents>&)events;
-(void) showFontFamily:(nullable NSString*)familyName size:(double)size events:(const ComPtr<IFrnPickerPanelEvents>&)events;
// Closes the panel of the picker without its event.
-(void) close;
@end
