// The `alerts` feature of ferroui-native (FRN_ALERTS): without it nothing of the alerts is compiled
// and the top-level does not answer IFrnAlerts.
#if FRN_ALERTS
#import <AppKit/AppKit.h>
#include "FrnAlerts.h"
#include "FrnView.h"

@implementation FrnAlerts
{
    __weak FrnView* _view;
    // The alert being built.
    NSAlert* _building;
    // The alert shown as a sheet, its window and its number (a new alert and dismiss change it).
    NSAlert* _shown;
    NSWindow* _sheetParent;
    NSUInteger _generation;
}

- (instancetype)initWithView:(FrnView*)view
{
    self = [super init];
    if (self != nil)
        _view = view;
    return self;
}

- (void)beginWithTitle:(NSString*)title message:(NSString*)message
{
    NSAlert* alert = [[NSAlert alloc] init];
    [alert setAlertStyle:NSAlertStyleWarning];
    [alert setMessageText:title != nil ? title : @""];
    [alert setInformativeText:message != nil ? message : @""];
    _building = alert;
}

- (BOOL)addButton:(NSString*)text flags:(int)flags
{
    if (_building == nil)
        return NO;
    NSButton* button = [_building addButtonWithTitle:text];
    // AppKit makes the first button the default and a button titled Cancel the one of Escape:
    // the flags say which they are.
    [button setKeyEquivalent:(flags & FrnAlertButtonFlagsDefault) != 0 ? @"\r"
                            : (flags & FrnAlertButtonFlagsCancel) != 0 ? @"\033"
                            : @""];
    [button setEnabled:(flags & FrnAlertButtonFlagsEnabled) != 0];
    if (@available(macOS 11.0, *))
        [button setHasDestructiveAction:(flags & FrnAlertButtonFlagsDestructive) != 0];
    return YES;
}

- (BOOL)showWithEvents:(const ComPtr<IFrnAlertEvents>&)events
{
    FrnView* view = _view;
    NSWindow* window = [view window];
    NSAlert* alert = _building;
    if (window == nil || alert == nil || [[alert buttons] count] == 0)
        return NO;
    [self dismiss];
    _building = nil;
    _shown = alert;
    _sheetParent = window;
    NSUInteger generation = ++_generation;
    ComPtr<IFrnAlertEvents> callback = events;
    __weak FrnAlerts* weakSelf = self;
    [alert beginSheetModalForWindow:window completionHandler:^(NSModalResponse response) {
        FrnAlerts* strongSelf = weakSelf;
        if (strongSelf == nil || strongSelf->_generation != generation)
            return;
        strongSelf->_shown = nil;
        strongSelf->_sheetParent = nil;
        NSInteger index = response - NSAlertFirstButtonReturn;
        bool isButton = index >= 0 && index < (NSInteger)[[alert buttons] count];
        callback->Closed(isButton ? (int)index : -1);
    }];
    return YES;
}

- (void)dismiss
{
    _generation++;
    NSAlert* alert = _shown;
    NSWindow* parent = _sheetParent;
    _shown = nil;
    _sheetParent = nil;
    if (alert != nil && parent != nil && [alert window] != nil)
        [parent endSheet:[alert window] returnCode:NSModalResponseCancel];
}

@end

#endif // FRN_ALERTS
