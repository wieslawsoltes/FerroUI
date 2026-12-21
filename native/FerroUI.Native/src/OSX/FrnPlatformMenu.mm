// The `platform-menu` feature of ferroui-native (FRN_PLATFORM_MENU): without it nothing of this file is compiled.
#if FRN_PLATFORM_MENU
#import <AppKit/AppKit.h>
#include "FrnPlatformMenu.h"
#include "FrnMenuPresenter.h"
#include "FrnView.h"

@implementation FrnPlatformMenu
{
    __weak FrnView* _view;
    // The model being built or shown: the menu and its items by id.
    NSMenu* _root;
    NSMutableDictionary<NSNumber*, NSMenuItem*>* _items;
    // The menu about to open or open: its number (a new model and hide change it), its events
    // (null once it closed) and its anchor.
    NSUInteger _generation;
    ComPtr<IFrnPlatformMenuEvents> _events;
    FrnRect _anchor;
    // While the menu tracks: the menu, and the item chosen in it, sent after Closed.
    NSMenu* _tracking;
    int _chosen;
    bool _hasChosen;
    // The events of the menu that last closed: an item chosen after its tracking ended.
    ComPtr<IFrnPlatformMenuEvents> _lastEvents;
}

- (instancetype)initWithView:(FrnView*)view
{
    self = [super init];
    if (self != nil)
    {
        _view = view;
        _items = [NSMutableDictionary dictionary];
    }
    return self;
}

- (BOOL)begin
{
    FrnView* view = _view;
    if (view == nil || [view window] == nil)
        return NO;
    [self hide];
    _root = [[NSMenu alloc] initWithTitle:@""];
    [_root setAutoenablesItems:NO];
    [_root setAllowsContextMenuPlugIns:NO];
    [_items removeAllObjects];
    return YES;
}

// The menu the entries of `parent` go into: the model, or the sub-menu of an item (made by its
// first entry).
- (NSMenu*)menuOf:(int)parent
{
    if (parent < 0)
        return _root;
    NSMenuItem* item = _items[@(parent)];
    if (item == nil)
        return nil;
    if ([item submenu] == nil)
    {
        NSMenu* submenu = [[NSMenu alloc] initWithTitle:[item title]];
        [submenu setAutoenablesItems:NO];
        [item setSubmenu:submenu];
        // An item with a sub-menu opens it; it runs nothing of its own.
        [item setAction:nil];
    }
    return [item submenu];
}

- (BOOL)addItem:(int)itemId
         parent:(int)parent
          title:(NSString*)title
          flags:(int)flags
            key:(FrnKey)key
      modifiers:(FrnInputModifiers)modifiers
{
    NSMenu* menu = [self menuOf:parent];
    if (menu == nil || _items[@(itemId)] != nil)
        return NO;
    NSMenuItem* item = [[NSMenuItem alloc] initWithTitle:title action:@selector(itemChosen:) keyEquivalent:@""];
    [item setTarget:self];
    [item setTag:itemId];
    [item setEnabled:(flags & FrnPlatformMenuItemFlagsEnabled) != 0];
    // A radio item shows a bullet when it is checked, a check box item a check mark, as the
    // application menu (menu.mm).
    if ((flags & FrnPlatformMenuItemFlagsRadio) != 0)
        [item setOnStateImage:[NSImage imageNamed:@"NSMenuItemBullet"]];
    bool checkable = (flags & (FrnPlatformMenuItemFlagsCheckBox | FrnPlatformMenuItemFlagsRadio)) != 0;
    bool checked = checkable && (flags & FrnPlatformMenuItemFlagsChecked) != 0;
    [item setState:checked ? NSControlStateValueOn : NSControlStateValueOff];
    FrnSetMenuItemKeyEquivalent(item, key, modifiers);
    [menu addItem:item];
    _items[@(itemId)] = item;
    return YES;
}

- (BOOL)addSeparator:(int)parent
{
    NSMenu* menu = [self menuOf:parent];
    if (menu == nil)
        return NO;
    [menu addItem:[NSMenuItem separatorItem]];
    return YES;
}

- (BOOL)setImage:(NSImage*)image forItem:(int)itemId
{
    NSMenuItem* item = _items[@(itemId)];
    if (item == nil)
        return NO;
    [item setImage:image];
    return YES;
}

- (BOOL)showAt:(FrnRect)anchor events:(const ComPtr<IFrnPlatformMenuEvents>&)events
{
    FrnView* view = _view;
    if (view == nil || [view window] == nil || _root == nil)
        return NO;
    _generation++;
    NSUInteger generation = _generation;
    _events = events;
    _anchor = anchor;
    // The menu runs a tracking loop until it closes: it opens after the input event that asked
    // for it, outside the framework's handling of that event.
    __weak FrnPlatformMenu* weakSelf = self;
    dispatch_async(dispatch_get_main_queue(), ^{
        [weakSelf popUp:generation];
    });
    return YES;
}

- (void)hide
{
    _generation++;
    _events = nullptr;
    _lastEvents = nullptr;
    if (_tracking != nil)
        [_tracking cancelTrackingWithoutAnimation];
}

- (void)popUp:(NSUInteger)generation
{
    if (generation != _generation || _events == nullptr)
        return;
    FrnView* view = _view;
    NSMenu* menu = _root;
    if (view == nil || [view window] == nil || menu == nil)
    {
        [self closed:generation];
        return;
    }
    _tracking = menu;
    _hasChosen = false;
    FrnPopUpMenu(menu, view, _anchor);
    _tracking = nil;
    [self closed:generation];
}

- (void)closed:(NSUInteger)generation
{
    // Hidden or replaced while it was open: not reported.
    if (generation != _generation || _events == nullptr)
        return;
    ComPtr<IFrnPlatformMenuEvents> events = _events;
    _events = nullptr;
    _lastEvents = events;
    bool hasChosen = _hasChosen;
    int chosen = _chosen;
    _hasChosen = false;
    events->Closed();
    if (hasChosen)
        events->ItemInvoked(chosen);
}

// An item was chosen: while the menu tracks, it is sent after Closed; an action AppKit sends
// once the tracking ended goes to the menu that closed.
- (void)itemChosen:(NSMenuItem*)sender
{
    int itemId = (int)[sender tag];
    if (_tracking != nil && _events != nullptr)
    {
        _chosen = itemId;
        _hasChosen = true;
        return;
    }
    ComPtr<IFrnPlatformMenuEvents> events = _lastEvents;
    _lastEvents = nullptr;
    if (events != nullptr)
        events->ItemInvoked(itemId);
}

- (BOOL)validateMenuItem:(NSMenuItem*)menuItem
{
    return [menuItem isEnabled];
}

@end

#endif // FRN_PLATFORM_MENU
