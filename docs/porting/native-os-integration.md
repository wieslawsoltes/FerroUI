# Native OS integration

Plan of the native OS integration program (#1815), the work that follows the native
text services (#1803, docs/porting/native-text-services.md). FerroUI uses the platform's own
services where users expect them and keeps drawing its own content on the GPU in every backend.

## 1. What the platforms offer

| Area | Android | iOS / iPadOS | macOS | Windows | Linux | Browser |
|---|---|---|---|---|---|---|
| Autofill and passkeys | autofill framework (virtual structure), Credential Manager | `textContentType`, AuthenticationServices | content types, AuthenticationServices | `webauthn.h` | Secret portal only | `autocomplete`, WebAuthn |
| Back gesture, edge-to-edge | predictive back, insets (target 35/36) | edge swipe back | - | - | - | - |
| Text size, contrast, motion | non-linear font scale, bold, high contrast text | Dynamic Type, bold, contrast, motion | contrast, motion, scroller style | `TextScaleFactor`, scroll bars, animations | Settings portal | media queries |
| Haptics | `performHapticFeedback` | feedback generators | trackpad haptics | - | - | `vibrate` (Chromium) |
| Scrolling | stretch, fling physics | rubber band, deceleration | elastic, trackpad momentum | scroll bar setting | - | `overscroll-behavior` |
| Share (printing: docs/porting/printing.md) | Sharesheet | activity view | sharing picker | share UI | - | `navigator.share` |
| Pickers and dropdowns | date/time dialogs, PopupMenu | UIDatePicker, color and font pickers, menus | color and font panels | WinUI drawn (native look) | - | input pickers, `<select>` |
| Context menus, menu bar, shortcuts, pointer | PopupMenu, shortcuts helper | context menu interaction, key commands, iPad menu bar, pointer | NSMenu | WinUI drawn (native look) | - | - |
| Alerts | AlertDialog | alert controller, action sheets | NSAlert | WinUI ContentDialog (native look) | - | - |
| Notifications | notifications and channels | user notifications | user notifications | app notifications | Notification portal | Notifications API |

On Windows and Linux the platform controls are themselves drawn by a toolkit, so FerroUI's WinUI controls already are the native look there; the work on those platforms is the system services.

## 2. Rules

- **Default and option.** The platform's service is the default where the platform has one and
  users expect it. The framework's drawn version stays, chosen per control, page, window or
  application with an inherited attached property per area (`Autofill.IsEnabled`,
  `HapticFeedback.IsEnabled`, `ScrollViewer.OverscrollEffect`, `PlatformPicker.UseSystemPicker`,
  `PlatformMenu.UseSystemMenu`, `PlatformDialog.UseSystemDialog`, `IsTextScaleFactorEnabled`).
- **Rendering.** No FerroUI drawing moves to the CPU. Platform services show their own surfaces
  (dialogs, sheets, menus, panels) beside FerroUI's GPU-drawn content; effects FerroUI draws
  (overscroll, back previews, pull to refresh) are composition transforms or GPU drawing.
- **Contracts.** Each service is an optional feature of the platform implementation of a top level,
  created on first use, so hello world size and start-up do not change.
- **API.** .NET-shaped names (WinUI or Windows App SDK where one exists: `DataTransferManager`,
  `AppNotificationManager`, `UISettings.TextScaleFactor`,
  `IsTextScaleFactorEnabled`), idiomatic Rust types, usable in XAML without an xmlns prefix.
- **Divergence.** Every place where FerroUI now differs from the WinUI behaviour is a row in
  docs/porting/DEVIATIONS.md with the issue number.
- **Windows and Linux.** Their platform controls are drawn by a toolkit, so FerroUI's WinUI
  controls are the native look there; the work on these platforms is the system services
  (share, notifications, settings, passkeys; printing in docs/porting/printing.md).

## 3. Epics and issues, in order

### 3.1 Autofill, passwords and passkeys (#1816)

Sign-in and address forms in a FerroUI app do not get the platform's autofill today: no saved password, no one-time code from a message, no passkey, no address suggestion. Each platform has a documented path for this, including one built for self-drawn UI on Android (the virtual autofill structure). Without it, a FerroUI login form feels broken next to any platform text field.

- Default: text boxes take part in the platform's autofill wherever the platform has it; the content type of a text box (`TextInputOptions.ContentType`) tells the platform what it holds.
- Option: `Autofill.IsEnabled="False"` (inherited) on a control, a page or a window keeps a form out of autofill; a password box is never offered to anything but the platform's password service.

1. #1817 Autofill core: content types, form groups and the platform autofill contract
1. #1818 Autofill on Android: virtual autofill structure for FerroUI text boxes
1. #1819 Autofill on iOS and macOS: content types on the text input object, password AutoFill
1. #1820 Autofill in the browser: autocomplete attributes on the text input element
1. #1821 Passkeys: a platform credential service for sign-in

### 3.2 System back gesture and edge-to-edge (#1823)

Android 16 turns predictive back on by default for apps that target API 36 and ignores `onBackPressed` and `KEYCODE_BACK` there; Android 15 enforces edge-to-edge for target 35 and 36 removes the opt-out. A FerroUI app has to report back progress to the system, show the preview of where back goes, and lay itself out under the system bars. On iOS users expect the interactive swipe from the left edge to go back in a navigation stack.

- Default: FerroUI's navigation (`Frame`, `NavigationView`, the top level's `BackRequested`) follows the platform's back gesture, with the platform's preview animation, drawn by FerroUI on the GPU.
- Option: `SystemNavigationManager.IsBackGestureEnabled="False"` on a top level, or handling `BackRequested` yourself, keeps the current behaviour.

1. #1824 Back gesture core: progress events and the interactive back transition of Frame
1. #1825 Predictive back on Android: OnBackInvokedCallback, back preview and target SDK 36
1. #1826 Edge-to-edge on Android 15 and 16: system bar, cutout and gesture insets
1. #1827 Interactive edge swipe back on iOS for Frame and NavigationView

### 3.3 Text size, contrast and motion settings from the os (#1828)

Users set a larger text size, bold text, higher contrast or reduced motion in the OS, and expect every app to follow. FerroUI draws its own text, so it has to read these settings and apply them itself. Windows says it directly: DirectWrite and custom frameworks do not get text scaling for free. Apple's guidance asks custom fonts to follow Dynamic Type and Bold Text; Android 14 scales text non-linearly up to 200 %.

- Default: FerroUI follows the OS text size, bold text, contrast and motion settings, and raises change events when they change.
- Option: `IsTextScaleFactorEnabled="False"` on a control (the WinUI property), and the application can override each setting.

1. #1829 Settings core: text scale factor, bold text, contrast and IsTextScaleFactorEnabled
1. #1830 Android: font scale curve, bold text, high contrast text and animator scale
1. #1831 iOS: Dynamic Type, bold text, increase contrast, reduce motion and transparency
1. #1832 Windows, macOS and Linux: text scaling, contrast, motion and scroll bar settings
1. #1833 Browser: prefers-reduced-motion, prefers-contrast and forced-colors

### 3.4 Haptic and sound feedback (#1834)

Platform controls give small haptic confirmations: a toggle switch, a picker wheel ticking, a slider snapping, a long press, a pull to refresh reaching its threshold. iOS plays them by default for toggles, sliders and pickers; Android recommends them for the same moments and needs no permission for them. FerroUI's controls are silent, which is one of the most noticeable differences on a phone.

- Default: FerroUI controls play the platform's haptic feedback at the moments its own controls do, where the platform has haptics and the user has them on.
- Option: `HapticFeedback.IsEnabled="False"` (attached, inherited) on a control, a page or a window; apps call `HapticFeedback.Perform(...)` for their own moments.

1. #1835 Haptics core: HapticFeedback.Perform, the opt-out, and the controls that use it
1. #1836 Haptics on Android: performHapticFeedback and sound effects
1. #1837 Haptics on iOS and macOS: feedback generators and NSHapticFeedbackManager
1. #1838 Haptics in the browser: navigator.vibrate where supported

### 3.5 Platform scrolling physics and overscroll (#1839)

How a list moves under the finger is what users notice first in a self-drawn app. Android 12 stretches content at the edge (before, it glows), with documented rules for pulling, releasing and absorbing a fling; iOS and macOS rubber-band past the edge and decelerate with their own rates; Windows and macOS let the user choose overlay or always-visible scroll bars. FerroUI has one inertia curve and a rubber band in the composition interaction tracker, but no per-platform overscroll in `ScrollViewer`.

- Default: `ScrollViewer` uses the platform's fling curve and edge effect: stretch on Android 12+, glow before, rubber band on iOS and macOS, none on Windows and Linux; the pull-to-refresh visual matches the platform.
- Option: `ScrollViewer.OverscrollEffect` (attached: `Platform` default, `Stretch`, `Glow`, `RubberBand`, `None`) and `ScrollViewer.ScrollPhysics` (`Platform` default, or a fixed one).

1. #1840 Scrolling core: overscroll effects and per-platform fling physics in ScrollViewer
1. #1841 Android: stretch overscroll, glow before Android 12, and the platform fling
1. #1842 iOS and macOS: rubber band, deceleration and trackpad momentum
1. #1843 RefreshContainer: the platform's pull-to-refresh look on Android and iOS
1. #1844 Browser: overscroll-behavior and the browser's own pull-to-refresh

### 3.6 Share through the platform (#1845)

Sharing a link, text, an image or a file is a platform service everywhere: users expect the platform's share sheet with their recent contacts and apps. Android's guidance is explicit: do not show your own list of share targets. Printing moved to its own program, meta epic #1879 (docs/porting/printing.md).

- Default: `DataTransferManager.ShowShareUI` opens the platform's share sheet.
- Option: Apps that want their own share list can still build one; `DataTransferManager.IsSupported()` tells where the service exists.

1. #1846 Share core: DataTransferManager, DataPackage and the platform share contract
1. #1847 Share on Android and iOS: Sharesheet and UIActivityViewController
1. #1848 Share on Windows, macOS and the browser: ShowShareUIForWindow, NSSharingServicePicker, navigator.share

### 3.7 Native pickers and dropdowns on mobile (#1851)

On a phone users expect the system date and time pickers, the system color picker with their saved colors, and the system menu or wheel for a dropdown. These are the platform's own dialogs and menus, each a separate surface, so FerroUI keeps drawing everything else. The pickers are also correctly localized and accessible by construction.

- Default: On Android and iOS, `DatePicker`, `TimePicker`, `CalendarDatePicker`, `ColorPicker` flyouts and `ComboBox` open the platform's picker or menu; on macOS the color and font panels are an option; in the browser the input element pickers are used on phones.
- Option: `PlatformPicker.UseSystemPicker` (attached, inherited; default `true` on Android and iOS, `false` elsewhere) on a control, a page, a window or in an application style; the framework's drawn flyouts stay the fallback.

1. #1852 Pickers core: the platform picker contract and the picker controls
1. #1853 Android: DatePickerDialog, TimePickerDialog and PopupMenu for ComboBox
1. #1854 iOS: UIDatePicker, UIColorPickerViewController, UIFontPickerViewController and pop-up menus
1. #1855 macOS color and font panels, and the browser's input pickers

### 3.8 Native context menus, menu bar, keyboard shortcuts and pointer (#1856)

Beyond text, context menus and menu flyouts are drawn by FerroUI on every platform. On macOS users expect real `NSMenu` context menus; on iPad, the context menu with a preview, the menu bar of iPadOS 26 and the keyboard shortcut list held with the Command key; on Android, the shortcuts helper with Meta+/; on iPad with a trackpad, the pointer that morphs to buttons. Windows keeps FerroUI's WinUI menus, which are the native look there.

- Default: `ContextFlyout` and `ContextMenu` menus (`MenuFlyout`) open as platform menus on macOS, iOS and Android; `NativeMenu` feeds the iPad menu bar; keyboard accelerators appear in the platform's shortcut lists; buttons get iPad pointer effects.
- Option: `PlatformMenu.UseSystemMenu="False"` (attached, inherited) keeps the drawn menus; menus with custom item templates always stay drawn.

1. #1857 Menus core: a platform menu contract for MenuFlyout and ContextMenu
1. #1858 macOS: NSMenu for context menus and menu flyouts
1. #1859 iOS and iPadOS: UIContextMenuInteraction, UIKeyCommand discoverability and the iPad menu bar
1. #1860 Android: PopupMenu for context menus and the keyboard shortcuts helper
1. #1861 iPadOS pointer: UIPointerInteraction effects for FerroUI controls

### 3.9 Native alerts and action sheets (#1862)

A short confirmation (title, message, two or three buttons) looks most at home as the platform's alert: users recognize it, it is localized and accessible, and on iOS a choice tied to an action is an action sheet. FerroUI draws `ContentDialog` everywhere today.

- Default: A `ContentDialog` whose content is text only (and a `MessageBox`-style helper) shows the platform's alert on Android, iOS and macOS; `MenuFlyout` with `Placement` bottom on a phone can show an iOS action sheet.
- Option: `PlatformDialog.UseSystemDialog` (attached, inherited; default `true` on Android, iOS and macOS) and dialogs with arbitrary content always stay drawn; Windows keeps WinUI's drawn `ContentDialog`, which is the native look there.

1. #1863 Alerts core: the platform dialog contract for text-only ContentDialog
1. #1864 Alerts on Android, iOS and macOS: AlertDialog, UIAlertController and NSAlert

### 3.10 System notifications (#1865)

When the app is not in front, the only way to reach the user is the platform's notification center. FerroUI has in-app notifications (`WindowNotificationManager`, InfoBar) but no system notifications. Android's guidance moves anything the user must act on from the background to a notification; the GNOME guidance does the same for toasts.

- Default: `AppNotificationManager` (Windows App SDK names) posts system notifications on every platform that has them, with buttons and activation back into the app.
- Option: In-app notifications stay as they are; apps choose per message.

1. #1866 Notifications core: AppNotificationManager, AppNotificationBuilder and activation
1. #1867 Notifications on Android and iOS

#### iOS (#1867)

`IosNotifications` (`ferroui-ios`, `ios_notifications.rs`) is bound as `dyn INotificationImpl` with
`to_lazy`. It drives `UNUserNotificationCenter`, whose classes it finds at run time (the
UserNotifications framework is opened if no one has loaded it).

- **Show.** A request with no trigger. The title is the first line of text, the subtitle the
  attribution, the body the other lines. The thread identifier is the group, the request
  identifier the tag and group (so a notification with the same tag and group replaces it), or
  the identifier in the session of the process. The sound is the default one unless muted, and
  the alarm, incoming call and urgent scenarios are time sensitive on iOS 15 and later.
- **Buttons.** Each set of buttons is a category registered with the center the first time it is
  used. Each button is an action that brings the application to the front: destructive for
  `Critical`, a text input action for a button with an input (its text box's placeholder). The
  arguments of the notification and of its buttons, and the input ids, are in the user info.
- **Activation.** A delegate of the center presents notifications while the application is in
  front (banner, list, sound). It turns a response into `AppNotificationActivatedEventArgs`: the
  notification's arguments for a tap, the button's for a button, the typed text under the
  button's input id.
- **Cold start.** The service records in the user defaults that the application uses
  notifications. From then on `FerroAppDelegate` sets the center's delegate at the end of
  `didFinishLaunching`, so a response that launched the application is delivered and kept for
  `take_launch_activation` until `register`. An application that never used notifications does
  nothing more at launch than read that flag.
- **Permission.** `request_permission` asks for alerts, sounds and badges. `setting` maps the last
  authorization status the center reported (not determined, denied: `DisabledForApplication`,
  authorized, provisional or ephemeral: `Enabled`) and asks for it again.
- **Removal.** By identifier or tag and group, through the request identifiers. By tag alone or by
  group, through the shown notifications, which the center lists in the background. `All`
  removes every delivered and pending notification.
- **Not used.** Images (the center moves attachment files), the time stamp, the expiration and
  the priority.
- **Tests.** The text, identifiers, actions and categories, activations, settings, removals and
  the encoding of the button values in the user info.
1. #1868 Notifications on Windows, macOS, Linux and the browser

The core (#1866) is `ferroui_controls::app_notifications`. `AppNotificationBuilder` builds an
`AppNotification` (up to three lines of text, an attribution line, a logo, hero and inline image,
up to five buttons with their own arguments, styles and quick-reply inputs, up to five text boxes,
a scenario, a tag and a group); `AppNotificationManager::default()` shows and removes them,
asks for permission (`request_permission`, a future of `bool`) and raises `notification_invoked`
with an `AppNotificationActivatedEventArgs` (the encoded `argument`, the `arguments` by key and the
`user_input` of the text boxes). Arguments are encoded as the Windows App SDK encodes them
(`key=value;key=value`, with `%`, `;` and `=` escaped), so a platform stores one string per
notification and per button and gives it back on activation. Subscribe before `register`:
`register` delivers the activation that started the application and keeps it in
`launch_activated_event_args`.

Notifications belong to the application, not to a window, so the platform contract,
`platform::INotificationImpl`, is an application-wide service: a platform binds it with the
service locator (`bind::<dyn INotificationImpl>().to_lazy(...)`, created on first use), and the
application offers it as a feature (`Application::try_get::<dyn INotificationImpl>()`), as it does
`IPlatformSettings` and `IActivatableLifetime`. The platform calls the activation callback on the
UI thread and holds the activation that started the application until `take_launch_activation`.
Without a service the manager reports `is_supported() == false` and `AppNotificationSetting::Unsupported`;
in-app notifications (`WindowNotificationManager`) are unchanged. The divergences from the Windows
App SDK are rows in DEVIATIONS.md (structured content instead of toast XML, synchronous removal,
the permission request).

The manager and the builder are code-only, as in the Windows App SDK. Markup shows a system
notification with `ShowAppNotificationAction` of the behaviors library, next to the actions of the
in-app notifications; it builds the notification with `AppNotificationBuilder` and shows it through
`AppNotificationManager::default()`, and `AppNotificationScenario` and `AppNotificationButtonStyle`
are in the default XML namespace:

```xml
<Button Content="Remind me">
  <Interaction.Behaviors>
    <EventTriggerBehavior EventName="Click">
      <ShowAppNotificationAction Title="Meeting at 10:00" Text="Room 4, second floor"
                                 Arguments="meeting=42" Tag="meeting-42" Scenario="Reminder">
        <AppNotificationButtonDefinition Content="Open" Arguments="action=open" />
        <AppNotificationButtonDefinition Content="Dismiss" Arguments="action=dismiss"
                                         ButtonStyle="Critical" />
      </ShowAppNotificationAction>
    </EventTriggerBehavior>
  </Interaction.Behaviors>
</Button>
```

#### Notifications in the browser (#1868)

The browser binds `INotificationImpl` to `BrowserNotifications`
(`src/Browser/FerroUI.Browser/browser_notifications.rs`, `webapp/modules/ferroui/notifications.ts`,
`notificationData.ts`, the click handler of `ferroui-sw.ts`), made on first use where the page has
the Notifications API.

- **Showing.** Where a service worker controls the page the notification is shown by it
  (`ServiceWorkerRegistration.showNotification`, with the buttons as actions, as many as the
  browser shows); this is the only way on Android, and on iOS and iPadOS, where notifications are
  for web apps on the Home Screen. Elsewhere it is a `new Notification` (no buttons). The first
  line of the text is the title, the other lines and the attribution line the body; the logo is the
  icon and the hero or inline image the image (an address the browser can load); a scenario other
  than the default stays until the user closes it (`requireInteraction`); muted audio is
  `silent`; the time stamp is `timestamp`. The tag of the browser is made from the tag and the
  group (else the identifier), so showing a notification replaces the one it would replace on
  Windows. Text boxes are not shown: the Notifications API has no text input.
- **Permission.** `setting` follows `Notification.permission` (granted `Enabled`, denied
  `DisabledForUser`, default `NotDetermined`); `show` fails until the user allowed notifications;
  `request_permission` calls `Notification.requestPermission()` within the caller's call, so it
  must run in a click or key handler, where browsers allow the prompt.
- **Clicks.** A click focuses the page and raises `notification_invoked` with the arguments of the
  notification or of its button. The FerroUI service worker sends the clicks of its notifications
  to an open page of the application; with no page open it opens one with the arguments in the
  fragment of its address (`#ferroui-notification=`, never sent to a server), which
  `take_launch_activation` reads once and removes from the address.
- **Removal.** By identifier, tag, tag and group, group or all, from the notifications of the page
  and from those of the service worker.
#### Notifications on Linux (#1868)

`DBusNotifications` (`src/FerroUI.FreeDesktop/dbus_notifications.rs`) is bound with `to_lazy` by
the X11 and Wayland platforms and made on first use:

- **Service.** In a Flatpak or Snap sandbox the notification portal (`AddNotification`,
  `RemoveNotification`, `ActionInvoked`); outside of one the notification server of the desktop
  (`Notify`, `CloseNotification`, `ActionInvoked`, `NotificationClosed`, and KDE's
  `NotificationReplied`), where the portal would not know the application.
- **Content.** The first line of text is the summary; the other lines and the attribution are the
  body (escaped where the server takes markup). The hero or inline image is `image-path` on the
  server and, with the logo, the icon of the portal (as bytes). Alarms, calls and urgent
  notifications are critical; reminders, alarms and calls stay until closed.
- **Activation.** The body and the buttons are actions; the first button that names a text box is
  the reply (`inline-reply` on servers that have it, `im.reply-with-text` on version 2 of the
  portal), and its text arrives in `user_input`. A button with an invoke URI opens it with the
  launcher. Outside a sandbox only the notifications shown in this run are activated: the
  notification server signals running clients, and an application that is not running is started
  by the desktop through its desktop file (the `desktop-entry` of the application, where the
  desktop does it), without the activation.
- **Launch activation in a Flatpak.** With an application ID (`FLATPAK_ID`), `register` makes the
  process own that name on the session bus and serve `org.freedesktop.Application` at its path
  (`/org/example/App`), and the notifications shown afterwards are `app.` actions whose targets
  carry the activation (`app.ferroui-notification` for the body and every button, the target the
  arguments, the reply text box or the URI). The portal then calls `ActivateAction` instead of
  emitting `ActionInvoked`, and when the application is not running D-Bus activation starts it
  with the call: a process the bus started (`DBUS_STARTER_BUS_TYPE`) serves the name at once in
  `register` and waits up to five seconds, on the D-Bus library's own thread, for that call, which
  becomes `launch_activated_event_args` (and is raised through `notification_invoked`, as on
  Windows). The application's Flatpak must be D-Bus activatable (`DBusActivatable=true` in its
  desktop file, with the D-Bus service file the Flatpak tools generate from it); without that the
  notifications still activate the running application. A reply text is taken after the target or
  from the platform data, where the portal puts it.
- **Order and replacement.** Calls go out one at a time (`DBusCallQueue`); a notification with the
  tag and group of one that is shown replaces it (the same portal ID, `replaces_id` on the server).
#### Notifications on Windows (#1868)

`Win32Notifications` (`src/Windows/FerroUI.Win32/win32_notifications.rs`) is bound with
`to_lazy` by `Win32Platform::initialize` and made on first use. It shows toasts of
`Windows.UI.Notifications` for the application user model ID of the process, without the Windows
App SDK runtime:

- **Identity.** A packaged application keeps the ID and activator of its manifest. An unpackaged
  one takes its explicit ID, or `FerroUI.<executable>.<hash of the path>`, which is set for the
  process and registered for the current user (`AppUserModelId` with `DisplayName` and
  `CustomActivator`, and the executable as `LocalServer32` of the activator class, a GUID derived
  from the ID). Nothing is written before the first notification call.
- **Content.** `toast_xml` maps the structured notification to `ToastGeneric`: the lines of text,
  the attribution, the logo, hero and inline images, the text boxes and buttons (styles, tool tips,
  icons, protocol buttons for an invoke URI), the scenario, the time stamp and muted audio. Tag,
  group, suppressed display, priority, expiration and expiry on reboot are properties of the toast.
- **Activation.** `register` registers the class object of `INotificationActivationCallback`. The
  activator queues each activation and posts `WM_NOTIFICATION_ACTIVATED` to the message window,
  whose thread raises `notification_invoked`. When COM starts the application from a toast
  (`-Embedding`), `register` waits up to 5 seconds for that activation and reports it as the launch
  activation.
- **Removal.** Every toast has a tag and a group (its identifier and `FerroUI` when it has none),
  so the history removes by identifier, tag, group or all.
- **Icon.** The registration of an unpackaged application points `IconUri` at a PNG of the
  executable's first icon (256 pixels where it has that size, `SHDefExtractIconW`, its color
  bitmap read with `GetDIBits`), written to `%LOCALAPPDATA%\FerroUI\Notifications\<ID>.png`;
  the toasts and the notification center show it beside the display name. An executable without
  an icon leaves the value out (the system's generic icon). `unregister_all` deletes the file with
  the keys. The PNG writer is the module's own (stored deflate blocks: no compressor is linked).
- **The Windows App SDK runtime.** The system toast API serves both packaged and unpackaged
  applications, so the provider uses it also where the Windows App SDK runtime is present (an
  application that bootstraps it for WinUI, or a package that depends on it): the SDK's
  `AppNotificationManager` is a layer over the same toasts, and for an unpackaged application it
  registers its own activator and identity, which would compete with the ones above. A packaged
  application keeps the identity and activator of its manifest either way. Binding the SDK's
  classes would also need their interface IDs from the SDK's metadata
  (`Microsoft.Windows.AppNotifications.winmd`), which the tree does not have: the WinUI crate's
  bindings cover WinUI only.
macOS (#1868). The macOS backend binds `INotificationImpl` lazily to `MacNotifications`
(`src/FerroUI.Native/mac_os_notifications.rs`) over the notification center of the application
(`UNUserNotificationCenter`), an optional native interface of the platform settings
(`IFrnNotifications`, `FrnNotifications.mm`, patch `0018`). Nothing of it runs at start-up: the
service is made at the first use, and the native side loads UserNotifications then (it is not
linked). The notification center needs an application bundle, signed to be allowed to notify;
without a bundle the setting is `Unsupported` and `show` fails with `NotSupported`.

| Framework | macOS |
|---|---|
| first line of text, the other lines, attribution text | title, body (one line each), subtitle |
| arguments of the notification and of each button | kept in the request, given back on activation |
| a button with an `input_id` | a reply button with a text field (`UNTextInputNotificationAction`), the placeholder of its text box; the text arrives in `user_input` under the id |
| `Critical` button style | destructive action |
| group | thread of the notification center |
| tag (and group) | the identifier of the request, so a notification with the same tag and group replaces it |
| hero and inline image of the local file system | attachments (a copy; other URIs are left out) |
| `mute_audio` | no sound |
| scenario `Alarm`, `IncomingCall`, `Urgent` | time sensitive (macOS 12, with the entitlement) |
| `suppress_display` | passive (no banner, no sound) |
| `request_permission` | `requestAuthorizationWithOptions` (alert, sound, badge) |
| `setting` | the authorization status (not determined, denied, authorized), read synchronously |

`register` makes the service the delegate of the notification center: a notification of the
application is shown as a banner while it is active too, and an activation (the notification or a
button; a dismissal is not reported) raises `notification_invoked` on the UI thread. Registered in
`OnFrameworkInitializationCompleted`, before the run loop starts, it receives the activation that
launched the application, through `notification_invoked`; `take_launch_activation` is always
`None` on macOS. Not mapped: the logo override (macOS always shows the application's icon), the
time stamp, the expiration, a text box without a reply button and the `invoke_uri` of a button.
#### Android (#1867)

`AndroidNotifications` is bound as the application's `INotificationImpl` with `to_lazy`, so it is
created on first use (`org.ferroui.android.FerroNotifications`):

- **Channels.** `register` creates three channels (API 26): default, important (high importance:
  `High` priority and the `Reminder`, `Alarm`, `IncomingCall` and `Urgent` scenarios, which also
  set the category `reminder`, `alarm`, `call` or `msg`) and silent (low importance:
  `suppress_display`). `unregister_all` deletes them.
- **Content.** The first line of text is the title, the others the body (big text style); the
  attribution is the sub text; the time stamp is shown; the expiration is `setTimeoutAfter`; a
  muted notification is silent (API 31); a logo and a hero image of a `file:` or `content:` URI are
  the large icon and the big picture. The small icon is a drawable named `ferroui_notification`
  when the application has one, else the application icon.
- **Buttons.** Each button is an action; a button with an `input_id` sends the text box of that
  id as a `RemoteInput` reply. Text boxes no button sends are not shown. The system shows up to
  three actions; button styles are not shown.
- **Activation.** A notification and each button carry a `PendingIntent` to the launch activity
  (`NEW_TASK`, `CLEAR_TOP`, `SINGLE_TOP`) with the encoded arguments. `FerroActivity` hands its
  intent to `FerroNotifications.handleIntent` in `onCreate` (a cold start: the activation waits
  for `take_launch_activation`) and in `onNewIntent` (delivered to the registered callback). A
  button closes its notification; a tap on the notification closes it (auto cancel).
- **Tags.** A notification with a tag is posted with the tag and group of the framework as the
  tag of the system and id 0, so it replaces the one with the same tag and group; without a tag
  it is replaced by its id. Removals by id, tag, tag and group, or group look through the active
  notifications.
- **Permission.** `setting` is `Enabled` while notifications are on, `NotDetermined` on API 33
  before the permission was asked, else `DisabledForApplication`; `request_permission` asks for
  `POST_NOTIFICATIONS` through the activity on API 33 and answers whether notifications are on
  below. The application declares the permission (the catalog's manifest in
  `scripts/android/apk.sh` does).

Tests: `android_notifications.rs` (the content, the channels and flags, removals, the settings,
the activation with text boxes, the service).

### 3.11 Browser native element bridges (#1869)

In the browser nearly every native feature needs a real DOM element and, often, a user gesture: input pickers, `<select>`, password autofill, the share sheet, and the text editing of Chromium's EditContext. FerroUI draws to a canvas and has one hidden text input today. One shared bridge serves every area of this program instead of a separate mechanism per feature.

- Default: Features of the other epics that need a DOM element use the bridge in the browser.
- Option: Each feature keeps its own opt-out from its epic.

1. #1870 Browser element bridge: positioned DOM elements for native features within the user gesture
1. #1871 EditContext for text input in Chromium browsers

## 4. Checks

Core contracts are tested with fake platform implementations in the existing test jobs. Each
platform part is checked by hand where it runs: the Android emulator (oldest supported and current
API levels), the iOS simulator (iPhone and iPad), macOS, the Windows and Ubuntu VMs, and Chrome,
Safari and Firefox on desktop and phone. Hello world size and start-up are measured for each core
part.
