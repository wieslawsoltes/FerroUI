// The `share` feature of ferroui-native (FRN_SHARE): without it nothing of the picker is compiled,
// the top-level does not answer IFrnSharePicker and the platform has no share UI.
#if FRN_SHARE
#import <AppKit/AppKit.h>
#include "FrnSharePicker.h"
#include "FrnView.h"

@implementation FrnSharePicker
{
    __weak FrnView* _view;
    NSMutableArray* _items;
    NSString* _subject;
    // The picker shown, and the events of the share it belongs to (null once reported).
    NSSharingServicePicker* _picker;
    ComPtr<IFrnShareEvents> _events;
}

- (instancetype)initWithView:(FrnView*)view
{
    self = [super init];
    if (self != nil)
    {
        _view = view;
        _items = [NSMutableArray array];
    }
    return self;
}

- (void)beginWithSubject:(NSString*)subject
{
    [_items removeAllObjects];
    _subject = [subject length] > 0 ? subject : nil;
}

- (void)addItem:(id)item
{
    [_items addObject:item];
}

- (BOOL)showAt:(FrnRect)anchor hasAnchor:(bool)hasAnchor events:(const ComPtr<IFrnShareEvents>&)events
{
    FrnView* view = _view;
    if (view == nil || [view window] == nil || [_items count] == 0)
        return NO;
    // A share still open is told it was not shared.
    [self report:nil];
    NSRect rect = hasAnchor ? NSMakeRect(anchor.X, anchor.Y, anchor.Width, anchor.Height)
                            : NSMakeRect(NSMidX([view bounds]), NSMinY([view bounds]), 0, 0);
    _picker = [[NSSharingServicePicker alloc] initWithItems:[_items copy]];
    [_picker setDelegate:self];
    _events = events;
    [_items removeAllObjects];
    // The view is flipped: the bottom edge of the rectangle is its maximum Y.
    [_picker showRelativeToRect:rect ofView:view preferredEdge:NSRectEdgeMaxY];
    return YES;
}

// The share of the open picker ended: shared with `service`, or not shared.
- (void)report:(NSSharingService*)service
{
    ComPtr<IFrnShareEvents> events = _events;
    _events = nullptr;
    _picker = nil;
    if (events == nullptr)
        return;
    NSString* title = [service title];
    events->Completed(service != nil, title != nil ? [title UTF8String] : nullptr);
}

// --- NSSharingServicePickerDelegate --------------------------------------------------------

- (id<NSSharingServiceDelegate>)sharingServicePicker:(NSSharingServicePicker*)sharingServicePicker
                           delegateForSharingService:(NSSharingService*)sharingService
{
    // The mail service takes the subject of the share.
    if (_subject != nil)
        [sharingService setSubject:_subject];
    return self;
}

- (void)sharingServicePicker:(NSSharingServicePicker*)sharingServicePicker
     didChooseSharingService:(NSSharingService*)service
{
    if (sharingServicePicker != _picker)
        return;
    // A chosen service is the end of the share for the framework (WinUI's ShareCompleted), as
    // not every service reports when it is done; none means the picker was closed.
    [self report:service];
}

@end

#endif // FRN_SHARE
