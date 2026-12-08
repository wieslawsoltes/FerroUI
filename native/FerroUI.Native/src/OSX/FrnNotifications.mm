#include <dlfcn.h>
#include "FrnNotifications.h"

// The classes of UserNotifications are looked up by name after the framework is loaded on first
// use: the library does not link it, so an application that shows no notification does not load
// it at start-up.
static bool LoadUserNotifications()
{
    static bool loaded = dlopen("/System/Library/Frameworks/UserNotifications.framework/UserNotifications",
                                RTLD_LAZY | RTLD_LOCAL) != nullptr;
    return loaded;
}

static Class UNClass(NSString* name)
{
    return LoadUserNotifications() ? NSClassFromString(name) : nil;
}

// The values of UNNotificationDefaultActionIdentifier and UNNotificationDismissActionIdentifier.
static NSString* const DefaultActionIdentifier = @"com.apple.UNNotificationDefaultActionIdentifier";
static NSString* const DismissActionIdentifier = @"com.apple.UNNotificationDismissActionIdentifier";

// The keys of the information a notification carries for its activation and its removal.
static NSString* const ArgumentKey = @"ferroui.argument";
static NSString* const TagKey = @"ferroui.tag";
static NSString* const GroupKey = @"ferroui.group";
static NSString* const ButtonPrefix = @"ferroui.button.";
static NSString* const InputPrefix = @"ferroui.input.";

static NSString* ToString(const char* text)
{
    return text != nullptr ? [NSString stringWithUTF8String:text] : nil;
}

// The notification center can be used by an application bundle only: it raises otherwise.
static bool IsBundled()
{
    NSBundle* bundle = [NSBundle mainBundle];
    return [bundle bundleIdentifier] != nil && [[bundle bundlePath] hasSuffix:@".app"];
}

@interface FrnNotificationCenterDelegate : NSObject <UNUserNotificationCenterDelegate>
-(void) setEvents:(IFrnNotificationEvents*)events;
@end

@implementation FrnNotificationCenterDelegate
{
    ComPtr<IFrnNotificationEvents> _events;
}

- (void)setEvents:(IFrnNotificationEvents*)events
{
    _events = events;
}

// A notification of the application while it is active is shown as when it is not.
- (void)userNotificationCenter:(UNUserNotificationCenter*)center
       willPresentNotification:(UNNotification*)notification
         withCompletionHandler:(void (^)(UNNotificationPresentationOptions))completionHandler
{
    if (@available(macOS 11.0, *))
        completionHandler(UNNotificationPresentationOptionBanner | UNNotificationPresentationOptionList
                          | UNNotificationPresentationOptionSound);
    else
        completionHandler(UNNotificationPresentationOptionAlert | UNNotificationPresentationOptionSound);
}

- (void)userNotificationCenter:(UNUserNotificationCenter*)center
didReceiveNotificationResponse:(UNNotificationResponse*)response
         withCompletionHandler:(void (^)(void))completionHandler
{
    NSString* action = [response actionIdentifier];
    NSDictionary* info = [[[[response notification] request] content] userInfo];
    NSString* argument = nil;
    NSString* inputId = nil;
    NSString* inputText = nil;
    if ([action isEqualToString:DefaultActionIdentifier])
    {
        argument = info[ArgumentKey];
    }
    else if (![action isEqualToString:DismissActionIdentifier])
    {
        argument = info[[ButtonPrefix stringByAppendingString:action]];
        inputId = info[[InputPrefix stringByAppendingString:action]];
        // A reply button (UNTextInputNotificationResponse).
        if (inputId != nil && [response respondsToSelector:@selector(userText)])
            inputText = [(id)response userText];
    }
    ComPtr<IFrnNotificationEvents> events = _events;
    if (argument != nil && events != nullptr)
    {
        // The framework belongs to the main thread.
        dispatch_async(dispatch_get_main_queue(), ^{
            events->Activated([argument UTF8String], [inputId UTF8String], [inputText UTF8String]);
        });
    }
    completionHandler();
}

@end

FrnNotificationCenter::FrnNotificationCenter()
{
    _categories = [NSMutableDictionary dictionary];
}

UNUserNotificationCenter* FrnNotificationCenter::Center()
{
    if (!IsBundled())
        return nil;
    Class center = UNClass(@"UNUserNotificationCenter");
    return center != nil ? [center currentNotificationCenter] : nil;
}

bool FrnNotificationCenter::IsNotificationCenterAvailable()
{
    @autoreleasepool
    {
        return Center() != nil;
    }
}

HRESULT FrnNotificationCenter::RegisterNotifications(IFrnNotificationEvents* events)
{
    @autoreleasepool
    {
        UNUserNotificationCenter* center = Center();
        if (center == nil)
            return E_NOTIMPL;
        if (_delegate == nil)
            _delegate = [[FrnNotificationCenterDelegate alloc] init];
        [_delegate setEvents:events];
        [center setDelegate:_delegate];
        return S_OK;
    }
}

void FrnNotificationCenter::UnregisterNotifications()
{
    @autoreleasepool
    {
        [_delegate setEvents:nullptr];
        UNUserNotificationCenter* center = Center();
        if (center != nil && [center delegate] == _delegate)
            [center setDelegate:nil];
    }
}

int FrnNotificationCenter::GetNotificationAuthorization()
{
    @autoreleasepool
    {
        UNUserNotificationCenter* center = Center();
        if (center == nil)
            return -1;
        // The settings come on a queue of the notification center; the main thread waits
        // for them a short time.
        __block int status = UNAuthorizationStatusNotDetermined;
        dispatch_semaphore_t done = dispatch_semaphore_create(0);
        [center getNotificationSettingsWithCompletionHandler:^(UNNotificationSettings* settings) {
            status = (int)[settings authorizationStatus];
            dispatch_semaphore_signal(done);
        }];
        dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 500 * NSEC_PER_MSEC));
        return status;
    }
}

HRESULT FrnNotificationCenter::RequestNotificationPermission(IFrnNotificationPermissionCallback* callback)
{
    @autoreleasepool
    {
        if (callback == nullptr)
            return E_POINTER;
        UNUserNotificationCenter* center = Center();
        if (center == nil)
            return E_NOTIMPL;
        ComPtr<IFrnNotificationPermissionCallback> completed = callback;
        UNAuthorizationOptions options = UNAuthorizationOptionAlert | UNAuthorizationOptionSound
                                         | UNAuthorizationOptionBadge;
        [center requestAuthorizationWithOptions:options completionHandler:^(BOOL granted, NSError* error) {
            dispatch_async(dispatch_get_main_queue(), ^{
                completed->Completed(granted);
            });
        }];
        return S_OK;
    }
}

HRESULT FrnNotificationCenter::BeginNotification(const char* identifier, const char* title, const char* subtitle,
                                  const char* body, const char* argument, const char* tag,
                                  const char* group, int flags)
{
    @autoreleasepool
    {
        Class contentClass = UNClass(@"UNMutableNotificationContent");
        NSString* identifierString = ToString(identifier);
        if (Center() == nil || contentClass == nil)
            return E_NOTIMPL;
        if ([identifierString length] == 0)
            return E_INVALIDARG;
        UNMutableNotificationContent* content = [[contentClass alloc] init];
        [content setTitle:ToString(title) ?: @""];
        [content setSubtitle:ToString(subtitle) ?: @""];
        [content setBody:ToString(body) ?: @""];
        NSMutableDictionary* info = [NSMutableDictionary dictionary];
        info[ArgumentKey] = ToString(argument) ?: @"";
        if (tag != nullptr)
            info[TagKey] = ToString(tag);
        if (group != nullptr)
        {
            info[GroupKey] = ToString(group);
            [content setThreadIdentifier:ToString(group)];
        }
        [content setUserInfo:info];
        if ((flags & FrnNotificationFlagsMuted) == 0)
            [content setSound:[UNClass(@"UNNotificationSound") defaultSound]];
        if (@available(macOS 12.0, *))
        {
            if ((flags & FrnNotificationFlagsPassive) != 0)
                [content setInterruptionLevel:UNNotificationInterruptionLevelPassive];
            else if ((flags & FrnNotificationFlagsTimeSensitive) != 0)
                [content setInterruptionLevel:UNNotificationInterruptionLevelTimeSensitive];
        }
        _content = content;
        _identifier = identifierString;
        _actions = [NSMutableArray array];
        return S_OK;
    }
}

HRESULT FrnNotificationCenter::AddNotificationButton(const char* title, const char* argument, int flags,
                                      const char* inputId, const char* inputPlaceholder)
{
    @autoreleasepool
    {
        NSString* titleString = ToString(title);
        if (_content == nil || [titleString length] == 0)
            return E_INVALIDARG;
        NSString* actionId = [NSString stringWithFormat:@"%lu", (unsigned long)[_actions count]];
        UNNotificationActionOptions options = UNNotificationActionOptionForeground;
        if ((flags & FrnNotificationButtonFlagsDestructive) != 0)
            options |= UNNotificationActionOptionDestructive;
        id action = nil;
        if ((flags & FrnNotificationButtonFlagsTextInput) != 0)
        {
            Class inputClass = UNClass(@"UNTextInputNotificationAction");
            action = [inputClass actionWithIdentifier:actionId
                                                title:titleString
                                              options:options
                                 textInputButtonTitle:titleString
                                 textInputPlaceholder:ToString(inputPlaceholder) ?: @""];
        }
        else
        {
            action = [UNClass(@"UNNotificationAction") actionWithIdentifier:actionId title:titleString options:options];
        }
        if (action == nil)
            return E_FAIL;
        [_actions addObject:action];
        NSMutableDictionary* info = [[_content userInfo] mutableCopy];
        info[[ButtonPrefix stringByAppendingString:actionId]] = ToString(argument) ?: @"";
        if (inputId != nullptr)
            info[[InputPrefix stringByAppendingString:actionId]] = ToString(inputId);
        [_content setUserInfo:info];
        return S_OK;
    }
}

HRESULT FrnNotificationCenter::AddNotificationAttachment(const char* path)
{
    @autoreleasepool
    {
        NSString* pathString = ToString(path);
        if (_content == nil || [pathString length] == 0)
            return E_INVALIDARG;
        // The notification center moves the file of an attachment into its store: it gets a
        // copy.
        NSString* copy = [NSTemporaryDirectory() stringByAppendingPathComponent:
            [[[NSUUID UUID] UUIDString] stringByAppendingPathExtension:[pathString pathExtension]]];
        NSError* error = nil;
        if (![[NSFileManager defaultManager] copyItemAtPath:pathString toPath:copy error:&error])
            return E_FAIL;
        id attachment = [UNClass(@"UNNotificationAttachment") attachmentWithIdentifier:@""
                                                                                  URL:[NSURL fileURLWithPath:copy]
                                                                              options:nil
                                                                                error:&error];
        if (attachment == nil)
            return E_FAIL;
        [_content setAttachments:[[_content attachments] arrayByAddingObject:attachment]];
        return S_OK;
    }
}

HRESULT FrnNotificationCenter::ShowNotification()
{
    @autoreleasepool
    {
        UNUserNotificationCenter* center = Center();
        UNMutableNotificationContent* content = _content;
        NSString* identifier = _identifier;
        NSArray* actions = _actions;
        _content = nil;
        _identifier = nil;
        _actions = nil;
        if (center == nil || content == nil)
            return E_FAIL;
        if ([actions count] > 0)
        {
            // One category per set of buttons, kept with the others.
            NSString* key = [[actions valueForKey:@"title"] componentsJoinedByString:@"\x1f"];
            NSString* categoryId = [NSString stringWithFormat:@"ferroui.category.%lu.%lu",
                                    (unsigned long)[actions count], (unsigned long)[key hash]];
            if (_categories[categoryId] == nil)
            {
                _categories[categoryId] = [UNClass(@"UNNotificationCategory") categoryWithIdentifier:categoryId
                                                                                             actions:actions
                                                                                   intentIdentifiers:@[]
                                                                                             options:0];
                [center setNotificationCategories:[NSSet setWithArray:[_categories allValues]]];
            }
            [content setCategoryIdentifier:categoryId];
        }
        id request = [UNClass(@"UNNotificationRequest") requestWithIdentifier:identifier
                                                                      content:content
                                                                      trigger:nil];
        [center addNotificationRequest:request withCompletionHandler:nil];
        return S_OK;
    }
}

HRESULT FrnNotificationCenter::RemoveNotifications(const char* identifier, const char* tag, const char* group, bool all)
{
    @autoreleasepool
    {
        UNUserNotificationCenter* center = Center();
        if (center == nil)
            return E_NOTIMPL;
        if (all)
        {
            [center removeAllDeliveredNotifications];
            [center removeAllPendingNotificationRequests];
            return S_OK;
        }
        NSString* identifierString = ToString(identifier);
        if (identifierString != nil)
        {
            [center removeDeliveredNotificationsWithIdentifiers:@[ identifierString ]];
            [center removePendingNotificationRequestsWithIdentifiers:@[ identifierString ]];
            return S_OK;
        }
        NSString* tagString = ToString(tag);
        NSString* groupString = ToString(group);
        if (tagString == nil && groupString == nil)
            return E_INVALIDARG;
        BOOL (^matches)(UNNotificationContent*) = ^BOOL(UNNotificationContent* content) {
            NSDictionary* info = [content userInfo];
            return (tagString == nil || [info[TagKey] isEqual:tagString])
                && (groupString == nil || [info[GroupKey] isEqual:groupString]);
        };
        [center getDeliveredNotificationsWithCompletionHandler:^(NSArray<UNNotification*>* notifications) {
            NSMutableArray* identifiers = [NSMutableArray array];
            for (UNNotification* notification in notifications)
                if (matches([[notification request] content]))
                    [identifiers addObject:[[notification request] identifier]];
            if ([identifiers count] > 0)
                [center removeDeliveredNotificationsWithIdentifiers:identifiers];
        }];
        [center getPendingNotificationRequestsWithCompletionHandler:^(NSArray<UNNotificationRequest*>* requests) {
            NSMutableArray* identifiers = [NSMutableArray array];
            for (UNNotificationRequest* request in requests)
                if (matches([request content]))
                    [identifiers addObject:[request identifier]];
            if ([identifiers count] > 0)
                [center removePendingNotificationRequestsWithIdentifiers:identifiers];
        }];
        return S_OK;
    }
}
