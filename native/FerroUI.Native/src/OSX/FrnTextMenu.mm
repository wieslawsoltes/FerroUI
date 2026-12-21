// The `text-menu` feature of ferroui-native (FRN_TEXT_MENU): without it nothing of the menu is
// compiled, the top-level does not answer IFrnTextMenu and the text controls show the menus of the
// framework.
#if FRN_TEXT_MENU
#import <AppKit/AppKit.h>
#include "FrnTextMenu.h"
#include "FrnView.h"

// The title of a standard item of the menus of AppKit's text views, in the language of the
// application: AppKit's own table of menu commands, with the English title where it has none.
static NSString* MenuCommandTitle(NSString* key)
{
    NSBundle* appKit = [NSBundle bundleForClass:[NSApplication class]];
    return [appKit localizedStringForKey:key value:key table:@"MenuCommands"];
}

// Look Up "<selection>", as a text view titles it: the first line, at most 20 composed characters,
// with an ellipsis when it is cut.
static NSString* LookUpTitle(NSString* text)
{
    NSString* trimmed = [text stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]];
    NSRange lineEnd = [trimmed rangeOfCharacterFromSet:[NSCharacterSet newlineCharacterSet]];
    NSString* line = lineEnd.location == NSNotFound ? trimmed : [trimmed substringToIndex:lineEnd.location];
    bool truncated = line.length != trimmed.length;
    const NSUInteger maxLength = 20;
    if (line.length > maxLength)
    {
        line = [line substringToIndex:[line rangeOfComposedCharacterSequenceAtIndex:maxLength].location];
        truncated = true;
    }
    NSString* format = truncated ? MenuCommandTitle(@"Look Up “%@…”")
                                 : MenuCommandTitle(@"Look Up “%@”");
    return [NSString stringWithFormat:format, line];
}

static bool IsText(NSPasteboardType type)
{
    return [type isEqualToString:NSPasteboardTypeString] || [type isEqualToString:@"NSStringPboardType"];
}

@implementation FrnTextMenu
{
    __weak FrnView* _view;
    // The menu about to open or open: its number (a new menu and HideTextMenu change it), its
    // events (null once it closed) and what it shows.
    NSUInteger _generation;
    ComPtr<IFrnTextMenuEvents> _events;
    FrnRect _anchor;
    int _commands;
    NSString* _selectedText;
    bool _editable;
    // While the menu tracks: the menu and the command chosen in it, sent after Closed.
    NSMenu* _menu;
    FrnTextMenuCommand _chosen;
    // The events of the last menu: a command chosen after its tracking ended, and the text a
    // service returns.
    ComPtr<IFrnTextMenuEvents> _lastEvents;
    // The selected text the Services read, and whether they may replace it: from the opening of
    // the menu until the turn of the run loop after its close.
    NSString* _servicesText;
    bool _servicesEditable;
    // The picker of the Share item of the last menu.
    NSSharingServicePicker* _sharePicker;
}

- (instancetype)initWithView:(FrnView*)view
{
    self = [super init];
    if (self != nil)
    {
        _view = view;
        _chosen = FrnTextMenuCommandNone;
    }
    return self;
}

- (BOOL)showAt:(FrnRect)anchor
      commands:(int)commands
  selectedText:(NSString*)selectedText
      editable:(bool)editable
        events:(const ComPtr<IFrnTextMenuEvents>&)events
{
    FrnView* view = _view;
    if (view == nil || [view window] == nil)
        return NO;

    // A menu about to open or open is replaced; the caller reported its close.
    [self hide];
    NSUInteger generation = _generation;
    _events = events;
    _lastEvents = events;
    _anchor = anchor;
    _commands = commands;
    _selectedText = selectedText;
    _editable = editable;
    _servicesText = selectedText;
    _servicesEditable = editable;

    // The context menu runs a tracking loop until it closes: it opens after the input event that
    // asked for it, outside the framework's handling of that event.
    __weak FrnTextMenu* weakSelf = self;
    dispatch_async(dispatch_get_main_queue(), ^{
        [weakSelf popUp:generation];
    });
    return YES;
}

- (void)moveTo:(FrnRect)anchor
{
    if (_events != nullptr)
        _anchor = anchor;
}

- (void)hide
{
    _generation++;
    _events = nullptr;
    _servicesText = nil;
    if (_menu != nil)
        [_menu cancelTrackingWithoutAnimation];
}

- (void)popUp:(NSUInteger)generation
{
    if (generation != _generation || _events == nullptr)
        return;
    FrnView* view = _view;
    NSWindow* window = [view window];
    if (view == nil || window == nil)
    {
        [self closed:generation];
        return;
    }

    NSMenu* menu = [self buildMenu];
    // The view is flipped: the anchor, in device-independent pixels of the top level, is in
    // points of the view.
    NSPoint location = [view convertPoint:NSMakePoint(_anchor.X, _anchor.Y) toView:nil];
    NSEvent* event = [NSEvent mouseEventWithType:NSEventTypeRightMouseDown
                                        location:location
                                   modifierFlags:0
                                       timestamp:[[NSProcessInfo processInfo] systemUptime]
                                    windowNumber:[window windowNumber]
                                         context:nil
                                     eventNumber:0
                                      clickCount:1
                                        pressure:1.0];
    _menu = menu;
    _chosen = FrnTextMenuCommandNone;
    // As a context menu of the view, AppKit adds the Services of the selected text to it (the
    // requestor is this object, through the view's validRequestorForSendType:returnType:).
    [NSMenu popUpContextMenu:menu withEvent:event forView:view];
    _menu = nil;
    [self closed:generation];
}

- (void)closed:(NSUInteger)generation
{
    // A service chosen in the menu reads the selection when its item runs; after that the view
    // is no longer a requestor for it.
    __weak FrnTextMenu* weakSelf = self;
    dispatch_async(dispatch_get_main_queue(), ^{
        FrnTextMenu* strongSelf = weakSelf;
        if (strongSelf != nil && strongSelf->_generation == generation)
            strongSelf->_servicesText = nil;
    });

    // Hidden or replaced while it was open: not reported.
    if (generation != _generation || _events == nullptr)
        return;
    ComPtr<IFrnTextMenuEvents> events = _events;
    _events = nullptr;
    FrnTextMenuCommand chosen = _chosen;
    _chosen = FrnTextMenuCommandNone;
    events->Closed();
    if (chosen != FrnTextMenuCommandNone)
        events->CommandInvoked(chosen);
}

- (void)addSeparatorTo:(NSMenu*)menu
{
    if ([menu numberOfItems] > 0 && ![[menu itemAtIndex:[menu numberOfItems] - 1] isSeparatorItem])
        [menu addItem:[NSMenuItem separatorItem]];
}

- (void)addItem:(NSString*)title action:(SEL)action command:(FrnTextMenuCommand)command to:(NSMenu*)menu
{
    if (command != FrnTextMenuCommandNone && (_commands & (1 << command)) == 0)
        return;
    NSMenuItem* item = [[NSMenuItem alloc] initWithTitle:title action:action keyEquivalent:@""];
    [item setTarget:self];
    [menu addItem:item];
}

// The items of a text view's context menu for the request: Look Up, Undo and Redo, the edit
// items, Select All and Share. AppKit adds the Services.
- (NSMenu*)buildMenu
{
    NSMenu* menu = [[NSMenu alloc] initWithTitle:@""];
    [menu setAutoenablesItems:NO];
    [menu setAllowsContextMenuPlugIns:YES];

    NSString* text = _selectedText;
    bool hasText = [[text stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]] length] > 0;
    if (hasText)
    {
        [self addItem:LookUpTitle(text) action:@selector(lookUpSelection:) command:FrnTextMenuCommandNone to:menu];
        [self addSeparatorTo:menu];
    }

    // The titles of NSUndoManager, in the language of the application.
    NSUndoManager* undoManager = [[NSUndoManager alloc] init];
    [self addItem:[undoManager undoMenuTitleForUndoActionName:@""] action:@selector(undo:) command:FrnTextMenuCommandUndo to:menu];
    [self addItem:[undoManager redoMenuTitleForUndoActionName:@""] action:@selector(redo:) command:FrnTextMenuCommandRedo to:menu];
    [self addSeparatorTo:menu];

    [self addItem:MenuCommandTitle(@"Cut") action:@selector(cut:) command:FrnTextMenuCommandCut to:menu];
    [self addItem:MenuCommandTitle(@"Copy") action:@selector(copy:) command:FrnTextMenuCommandCopy to:menu];
    [self addItem:MenuCommandTitle(@"Paste") action:@selector(paste:) command:FrnTextMenuCommandPaste to:menu];
    [self addItem:MenuCommandTitle(@"Delete") action:@selector(delete:) command:FrnTextMenuCommandDelete to:menu];
    [self addSeparatorTo:menu];
    [self addItem:MenuCommandTitle(@"Select All") action:@selector(selectAll:) command:FrnTextMenuCommandSelectAll to:menu];

    if (hasText)
    {
        if (@available(macOS 13.0, *))
        {
            [self addSeparatorTo:menu];
            // The picker of the item stays with the menu while it is open.
            _sharePicker = [[NSSharingServicePicker alloc] initWithItems:@[ text ]];
            [menu addItem:[_sharePicker standardShareMenuItem]];
        }
    }

    while ([menu numberOfItems] > 0 && [[menu itemAtIndex:[menu numberOfItems] - 1] isSeparatorItem])
        [menu removeItemAtIndex:[menu numberOfItems] - 1];
    return menu;
}

// A standard item was chosen: while the menu tracks, it is sent after Closed.
- (void)choose:(FrnTextMenuCommand)command
{
    if (_menu != nil)
    {
        _chosen = command;
        return;
    }
    if (_lastEvents != nullptr)
        _lastEvents->CommandInvoked(command);
}

- (void)cut:(id)sender { [self choose:FrnTextMenuCommandCut]; }
- (void)copy:(id)sender { [self choose:FrnTextMenuCommandCopy]; }
- (void)paste:(id)sender { [self choose:FrnTextMenuCommandPaste]; }
- (void)selectAll:(id)sender { [self choose:FrnTextMenuCommandSelectAll]; }
- (void)undo:(id)sender { [self choose:FrnTextMenuCommandUndo]; }
- (void)redo:(id)sender { [self choose:FrnTextMenuCommandRedo]; }
- (void)delete:(id)sender { [self choose:FrnTextMenuCommandDelete]; }

// The definition of the selected text in the system's Look Up panel, at the anchor (on the
// baseline below it).
- (void)lookUpSelection:(id)sender
{
    FrnView* view = _view;
    NSString* text = _selectedText;
    if (view == nil || [text length] == 0)
        return;
    NSPoint point = NSMakePoint(_anchor.X, _anchor.Y + _anchor.Height);
    [view showDefinitionForAttributedString:[[NSAttributedString alloc] initWithString:text] atPoint:point];
}

// --- NSServicesMenuRequestor: the selected text of the open menu -----------------------------

- (id)validRequestorForSendType:(NSPasteboardType)sendType returnType:(NSPasteboardType)returnType
{
    if ([_servicesText length] == 0)
        return nil;
    bool sends = sendType == nil || IsText(sendType);
    bool returns = returnType == nil || (_servicesEditable && IsText(returnType));
    return sends && returns ? self : nil;
}

- (BOOL)writeSelectionToPasteboard:(NSPasteboard*)pboard types:(NSArray<NSPasteboardType>*)types
{
    NSString* text = _servicesText;
    if ([text length] == 0)
        return NO;
    bool wantsText = false;
    for (NSPasteboardType type in types)
        wantsText = wantsText || IsText(type);
    if (!wantsText)
        return NO;
    [pboard clearContents];
    return [pboard setString:text forType:NSPasteboardTypeString];
}

- (BOOL)readSelectionFromPasteboard:(NSPasteboard*)pboard
{
    if (!_servicesEditable || _lastEvents == nullptr)
        return NO;
    NSString* text = [pboard stringForType:NSPasteboardTypeString];
    if (text == nil)
        return NO;
    _lastEvents->ReplaceSelection([text UTF8String]);
    return YES;
}

@end

#endif // FRN_TEXT_MENU
