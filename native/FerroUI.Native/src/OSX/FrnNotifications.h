#pragma once
#import <AppKit/AppKit.h>
#import <UserNotifications/UserNotifications.h>
#include "common.h"

@class FrnNotificationCenterDelegate;

// The notification center of the application (IFrnNotifications, #1868,
// docs/porting/native-os-integration.md, section 3.10), behind the platform settings, which make
// it at the first call. UserNotifications is loaded then, not linked. A FerroUI addition.
class FrnNotificationCenter
{
    FrnNotificationCenterDelegate* _delegate = nil;
    // The notification being built, its actions and the categories of the actions shown so far
    // (a category per set of buttons: the notification center keeps them all).
    UNMutableNotificationContent* _content = nil;
    NSString* _identifier = nil;
    NSMutableArray* _actions = nil;
    NSMutableDictionary* _categories = nil;

    UNUserNotificationCenter* Center();

public:
    FrnNotificationCenter();

    bool IsNotificationCenterAvailable();
    HRESULT RegisterNotifications(IFrnNotificationEvents* events);
    void UnregisterNotifications();
    int GetNotificationAuthorization();
    HRESULT RequestNotificationPermission(IFrnNotificationPermissionCallback* callback);
    HRESULT BeginNotification(const char* identifier, const char* title, const char* subtitle, const char* body,
                              const char* argument, const char* tag, const char* group, int flags);
    HRESULT AddNotificationButton(const char* title, const char* argument, int flags, const char* inputId,
                                  const char* inputPlaceholder);
    HRESULT AddNotificationAttachment(const char* path);
    HRESULT ShowNotification();
    HRESULT RemoveNotifications(const char* identifier, const char* tag, const char* group, bool all);
};
