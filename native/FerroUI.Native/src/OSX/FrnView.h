#pragma once
#import <Foundation/Foundation.h>

#import <AppKit/AppKit.h>
#include "common.h"
#include "TopLevelImpl.h"
#include "KeyTransform.h"

@class FrnAccessibilityElement;
@protocol IRenderTarget;

@interface FrnView : NSView<NSTextInputClient, NSTextContent, NSDraggingDestination, FrnTextInputMethodDelegate, CALayerDelegate>
@property (copy, nullable) NSTextContentType contentType;
-(FrnView* _Nonnull) initWithParent: (const ComPtr<TopLevelImpl>&) parent;
-(NSEvent* _Nonnull) lastMouseDownEvent;
-(FrnPoint) translateLocalPoint:(FrnPoint)pt;
-(void) onClosed;
-(void) setModifiers:(NSEventModifierFlags)modifierFlags;

-(FrnPlatformResizeReason) getResizeReason;
-(void) setResizeReason:(FrnPlatformResizeReason)reason;
-(void) setRenderTarget:(NSObject<IRenderTarget>* _Nonnull)target;
-(void) raiseAccessibilityChildrenChanged;
// Where the pointer goes to a native view below this one (#2672): `count` rectangles in points of
// the view. The view takes the pointer everywhere else.
-(void) setNativeRegion:(const FrnRect* _Nullable)rects count:(int)count;
@end
