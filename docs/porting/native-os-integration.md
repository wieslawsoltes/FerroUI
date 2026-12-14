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

Edge-to-edge on Android (#1826). The insets manager was checked against the edge-to-edge guidance
of Android 15 and 16 (edge-to-edge enforced at target 35, the opt-out removed at 36):

- The safe area is `systemBars() | displayCutout()` (the caption bar of a desktop window
  included; before, the status and navigation bars and the cutout), in both navigation modes; the
  input pane is the `ime()` insets above the navigation bar, as before.
- `IInsetsManager::system_gesture_insets` (a defaulted member, zero on the other platforms) is
  `systemGestures() | mandatorySystemGestures()` in device-independent pixels of the top level
  (API 29; what the bars already take is left out of a window that is not edge to edge): the back
  gesture zones at the sides with gesture navigation, the navigation bar with three buttons. It
  changes with the navigation mode and the orientation and raises `safe_area_changed` with the
  safe area. Controls with an edge swipe can start their drag outside these zones.
- `AndroidInsetsManager::uses_gesture_navigation` tells the modes apart: a navigation bar with no
  `tappableElement()` part is gesture navigation.
- The light or dark appearance of the status and navigation bars follows the frame theme variant
  (as before) and, while the application sets none, the night mode of the system at once.

Tests: `android_insets_manager.rs` (the gesture zones in both modes, edge to edge or not, the
navigation mode, the bars that follow the night mode).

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

Core (#1835). `HapticFeedback::perform(element, HapticFeedbackType)` plays one of `Click`,
`LongPress`, `SelectionChanged`, `ToggleOn`, `ToggleOff`, `Confirm`, `Reject`, `ThresholdReached`,
`Alignment`, `LevelChanged` and `TextHandleMove` through the existing platform feedback contract:
each kind is a `FeedbackAction` of `IPlatformFeedback` (an optional feature of the platform
implementation of the top level), performed as `FeedbackType::Haptic`; a platform without a
feedback for a kind performs nothing and answers `false`. `HapticFeedback.IsEnabled` (attached,
inherited, `true`) turns it off for a control, a page or a window, together with the haptic part of
`PlatformFeedback.FeedbackType`. The controls ask for the feedback only at the moment it plays, so
nothing is looked up before and nothing at all where the platform has no feedback:

| Control | Moment | Kind |
|---|---|---|
| `ToggleSwitch` | turned on or off by a click or a drag of the knob | `ToggleOn`, `ToggleOff` |
| `CheckBox`, `RadioButton` | touched into another state | `Click` |
| `Slider` | the thumb stops at another tick or step value (only while it snaps) | `SelectionChanged` |
| date and time pickers (`DateTimePickerPanel`, the looping selector) | the wheel moves to another item, scrolled or tapped | `SelectionChanged` |
| any control whose hold opens a menu or a flyout | the hold feedback (`PerformFeedback(Hold)`) | `LongPress` |
| `RefreshVisualizer` (`RefreshContainer`) | the pull passes the refresh threshold | `ThresholdReached` |
| `GridSplitter` | the drag reaches a limit of its definitions, or moves by a `DragIncrement` greater than one | `Alignment` |
| `DrawerPage` (its `SplitView` pane) | a swipe snaps the pane open or closed | `Alignment` |

The click of `ToggleSwitch`, `CheckBox` and `RadioButton` is their sound (`FeedbackType` `Sound`
by default) so the haptic is not played twice. The platform parts map the kinds: Android to
`HapticFeedbackConstants` (#1836), iOS to the selection, impact and notification generators and
macOS to the `NSHapticFeedbackManager` patterns, `SelectionChanged` and `Alignment` to `alignment`
(#1837), the browser to `navigator.vibrate` (#1838). The drag reorder of a list view plays its
threshold and selection changes once reordering is ported (`CanReorderItems` is accepted and not
yet implemented).

`HapticFeedback` is linked with its first use. The class (`HapticFeedback.IsEnabled` and the
`perform_feedback` that follows it) is initialised by the first use of its property: a control
that plays a haptic (`HapticFeedback::perform`), `get_is_enabled` or `set_is_enabled`, or markup
that sets `IsEnabled`. The initialisation states that `perform_feedback`, which the common path of
`PlatformFeedbackExtensions::perform_feedback` calls from then on (docs/binary-size.md, section 10,
rule 10); until then that path is upstream's and names nothing of `HapticFeedback`, so a window
application without such controls links none of it. The long press a hold adds to an element
without a feedback type of its own plays once `HapticFeedback` is in use.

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

#### iPadOS pointer (#1861)

On an iPad the view has a `UIPointerInteraction` (`ios_pointer_interaction.rs`, created with the
view; none on other devices). Its delegate hit-tests the framework at the pointer and walks up from
the element under it: a `Button` (so toggle buttons, check boxes, radio buttons, toggle switches
and the parts of split and drop-down buttons) or an element whose cursor is `Hand` (a hyperlink)
gives a region of its bounds and a shape style of its rounded rectangle (its `CornerRadius`, 8
points when it has none, at most half its height); an element whose cursor is `IBeam` (a text box,
selectable text) gives a vertical beam 1.25 times its font size long; anything else keeps the
system pointer. The cursor types come from the iOS cursor factory, which keeps the standard type of
a cursor. The styles have no preview of a view: the framework keeps drawing the hover state on the
GPU. `UIToolTipInteraction` is not used, as tooltips do not show on iPadOS.

### 3.9 Native alerts and action sheets (#1862)

A short confirmation (title, message, two or three buttons) looks most at home as the platform's alert: users recognize it, it is localized and accessible, and on iOS a choice tied to an action is an action sheet. FerroUI draws `ContentDialog` everywhere today.

- Default: A `ContentDialog` whose content is text only (and a `MessageBox`-style helper) shows the platform's alert on Android, iOS and macOS; `MenuFlyout` with `Placement` bottom on a phone can show an iOS action sheet.
- Option: `PlatformDialog.UseSystemDialog` (attached, inherited; default `true` on Android, iOS and macOS) and dialogs with arbitrary content always stay drawn; Windows keeps WinUI's drawn `ContentDialog`, which is the native look there.

1. #1863 Alerts core: the platform dialog contract for text-only ContentDialog
1. #1864 Alerts on Android, iOS and macOS: AlertDialog, UIAlertController and NSAlert

#### The platform dialog contract (#1863)

- **Contract.** `IPlatformDialogImpl` (`src/FerroUI.Controls/platform/i_platform_dialog_impl.rs`) is an optional feature of the platform implementation of a top level, looked up with `try_get_feature` only when a dialog is shown. `show_alert(PlatformAlertRequest)` takes the title, the message, the primary, secondary and close button texts, the enabled states, the default button and the destructive button, and gives a `PlatformDialogOperation<ContentDialogResult>`: a future that the platform completes through its `PlatformDialogCompletion` (dropping the completion gives `None`). `show_action_sheet(PlatformActionSheetRequest)` takes items (text, destructive, enabled), a cancel item and an anchor in the top level, and gives the index of the chosen item. `dismiss` closes the open dialog, `is_open` tells whether one is open (one at a time per top level), and `use_system_dialog_by_default` gives the platform's choice.
- **Choice.** `PlatformDialog.UseSystemDialog` (attached, inherited, `Option<bool>`): `None` by default, which is the platform's choice (`true` on Android, iOS and macOS); `false` keeps dialogs drawn. A dialog is outside the tree until it is shown, so its own value wins, then the inherited value at the element it is shown for. `PlatformDialog.DestructiveButton` marks the button whose action destroys data.
- **ContentDialog.** `ShowAsync` asks the platform only for a text-only dialog: no content or a string or a plain `TextBlock`, a string title or none, no content or title template, no template set on the dialog itself, not `FullSizeDesired`, at least one button. The close button is the platform's cancel button; Apple's guidance keeps Cancel from being the default, which the platform parts apply.
- **Divergence.** The alert closes when a button is pressed: `Cancel` in the click events and in `Closing` cannot keep it open (deferrals still hold the result back); a cancelled click skips its command and ends with `None` (docs/porting/DEVIATIONS.md, Platform dialogs).
- **Cost.** No statics or registrations at start-up beyond the type table entry of `PlatformDialog`; a top level without the feature answers `None` and the dialog is drawn as before.

#### macOS (#1864)

The top level of the macOS backend answers `IPlatformDialogImpl` with `MacPlatformDialogs`
(`src/FerroUI.Native/mac_os_platform_dialog.rs`), made at the first dialog. The alert is an
`NSAlert` with the application's icon, the title as its message text and the message as its
informative text, begun as a sheet on the window of the top level
(`beginSheetModalForWindow:completionHandler:`) through the optional native interface `IFrnAlerts`
(`FrnAlerts.mm`, patch `0016`). The buttons follow the layout of the alerts of macOS, right to
left: the default button (Return), the close button (Escape, the cancel button), then the other
one. A `DefaultButton` of `Close` makes no button the default, as `None` does, after Apple's
guidance that Cancel is not the default; a disabled button is never the default. The button of
`PlatformDialog.DestructiveButton` gets `hasDestructiveAction` (macOS 11 and later). A button
without a text is not shown. A new alert or `dismiss` ends the sheet of the open one without a
choice; a top level without a window gets the drawn dialog. macOS has no action sheet:
`show_action_sheet` answers `None`. All of it, the Rust part (`MacPlatformDialogs` and the feature
arm of the top level) and the Objective-C part (`FRN_ALERTS`: `FrnAlerts.mm` and the `IFrnAlerts`
of the top level), is the `alerts` feature of `ferroui-native`, off by default: an application that
shows its text-only dialogs as alerts of the platform turns it on through `ferroui-desktop/alerts`
(or `ferroui/alerts`). Without it the dialogs are drawn by the framework.

#### iOS (#1864)

`IosPlatformDialog` (`ferroui-ios`, `ios_platform_dialog.rs`) is created the first time a dialog
asks the top level for it. An alert is a `UIAlertController` with the `.alert` style: the title and
the message, then an action per button in the dialog's order (primary, secondary, close). The close
button is the `.cancel` action, the destructive button has the `.destructive` style, and the default
button is the `preferredAction` unless it is the close button. A disabled button is a disabled
action, and a button without text is left out. An action sheet is the `.actionSheet` style with its
items (destructive and enabled as asked) and the cancel item; on the iPad it is a popover whose
source is the element's rectangle, and a tap outside is its cancel. Each action completes the
operation with its result. `dismiss`, and a new dialog, close the open one with no choice (`None`).
Controllers are presented from the top of the presented controllers of the view's window. Tests:
the button and item mapping. The Rust part (`IosPlatformDialog` and the feature arm of the top
level) is the `alerts` feature of `ferroui-ios`, on by default: an application built without it
links none of it, and its dialogs are drawn by the framework.

#### Android (#1864)

`AndroidPlatformDialog`, created by the top level on first use, shows the alert as an
`AlertDialog` (`org.ferroui.android.FerroAlert`) in the light or dark theme of the frame:

| ContentDialog | AlertDialog |
|---|---|
| primary button | positive button (`Primary`) |
| secondary button | neutral button (`Secondary`) |
| close button | negative button, the cancel button (`None`) |
| back key, a tap outside, `dismiss` | `None` |
| a button that is not enabled | the button disabled |
| `PlatformDialog.DestructiveButton` | the button in the error colour of the theme (API 26) |
| `DefaultButton` | the button focused, so Enter on a keyboard presses it; never the close button |

A button without a text is not shown; the dialog reads Secondary, Close, Primary from left to
right. Android has no action sheet: `show_action_sheet` answers `None` and the sheet stays drawn.
Tests: `android_platform_dialog.rs`. The Rust part (the module and the feature arm of the top
level) is the `alerts` feature of `ferroui-android`, on by default: an application built with
`default-features = false` and without it links none of it, and its dialogs are drawn by the
framework.

### 3.10 System notifications (#1865)

When the app is not in front, the only way to reach the user is the platform's notification center. FerroUI has in-app notifications (`WindowNotificationManager`, InfoBar) but no system notifications. Android's guidance moves anything the user must act on from the background to a notification; the GNOME guidance does the same for toasts.

- Default: `AppNotificationManager` (Windows App SDK names) posts system notifications on every platform that has them, with buttons and activation back into the app.
- Option: In-app notifications stay as they are; apps choose per message.

1. #1866 Notifications core: AppNotificationManager, AppNotificationBuilder and activation
1. #1867 Notifications on Android and iOS
1. #1868 Notifications on Windows, macOS, Linux and the browser

The core (#1866) extends the system notifications of `ferroui_base::platform::notifications`
(#1276): there is one `AppNotificationManager`, `AppNotificationBuilder` and `AppNotification`, and
the platforms implement its contract, `IAppNotificationManagerImpl`, registered by their
`use_platform_app_notifications()`. The stack adds to them:

- **The content.** An inline image (`set_inline_image`), the priority (`AppNotificationPriority`),
  the expiration, the expiry on reboot and the suppressed display of `AppNotification`, and the
  invoke URI, icon, tool tip and style (`AppNotificationButtonStyle`) of `AppNotificationButton`;
  the toast XML (`payload`) writes them. The images have alternate texts
  (`set_app_logo_override_with_alternate_text`, `set_hero_image_with_alternate_text`,
  `set_inline_image_with_alternate_text`, the overloads of the Windows App SDK that take one),
  which the XML writes as `alt`; the XML leaves out the control characters XML does not allow.
  `add_encoded_arguments` takes the arguments in the encoded form (`key=value;key=value`), as
  markup gives them.
- **The manager.** `setting()` (`AppNotificationSetting`, with `NotDetermined` for a platform that
  has not asked yet), `request_permission()` (a future of `bool`; `register` asks too, as before),
  `unregister_all()`, and the activation that started the application: `register` takes it from the
  platform (`IAppNotificationManagerImpl::take_launch_activation`), raises `notification_invoked`
  with it and keeps it in `launch_activated_event_args`. Subscribe before `register`.
  `register_with(display_name, icon_uri)` is the `Register(String, Uri)` of the Windows App SDK:
  an application without an identity of its own on the platform (an unpackaged Windows
  application) calls it in place of `register`, and the platform registers it with the name and
  the icon. The other platforms take the name and icon from the bundle, package or manifest, and
  do what `register` does: `Ok(())`, or `NotSupported` where notifications are not supported.
- **The contract.** `IAppNotificationManagerImpl` gains `setting`, `request_permission`,
  `register_with`, `unregister_all` and `take_launch_activation`, each with a default, so a
  platform implements what it has.

The manager and the builder are code-only, as in the Windows App SDK. Markup shows a system
notification with `ShowAppNotificationAction` of the behaviors library, next to the actions of the
in-app notifications; it builds the notification with `AppNotificationBuilder` and shows it through
`AppNotificationManager`, and `AppNotificationScenario` and `AppNotificationButtonStyle` are in the
default XML namespace (registered by the behaviors library, so an application without it links none
of their markup):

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

#### Android (#1867)

`AndroidAppNotificationManager` of `ferroui-android` is the service of #1276, registered only by
`use_platform_app_notifications()`; the stack extends it (`org.ferroui.android.NotificationHelper`):

- **Channels.** `register` creates three channels: the default one
  (`org.ferroui.android.notifications`) and the silent one
  (`org.ferroui.android.notifications.silent`, low importance: a muted notification and one whose
  display is suppressed) of #1276, whose IDs keep the settings of the users, and the important one
  (`org.ferroui.android.notifications.important`, high importance: the `High` priority and the
  `Reminder`, `Alarm`, `IncomingCall` and `Urgent` scenarios, which also set the category
  `reminder`, `alarm`, `call` or `msg`). Each channel is named after the application (its label),
  as the channels of #1276 are. `unregister_all` removes the notifications and deletes the
  channels.
- **Content.** The first text is the title, the other texts and the status of the progress bar the
  body (big text style); the attribution text is the sub text; the time stamp is shown; the
  expiration is `setTimeoutAfter` (an Android notification is always removed on reboot); the
  progress bar is the progress of the notification. A logo and a hero image (else the inline
  image) of a `file:` or `content:` URI are the large icon and the big picture. The small icon is a
  drawable named `ferroui_notification` when the application has one, else the application icon.
  A notification with a scenario or inputs stays when it is tapped; another is removed (auto
  cancel).
- **Buttons.** Each button is an action, and the system shows the first three; a button with an
  `input_id` sends the text box of that ID as a `RemoteInput` reply, and a button with an invoke
  URI opens the URI (`ACTION_VIEW`) without activating the application. Text boxes that no button
  sends, combo boxes, button styles, icons and tool tips, and sound events are not shown.
- **Activation.** A notification and each button carry a `PendingIntent` to the launch activity
  (`NEW_TASK`, `CLEAR_TOP`, `SINGLE_TOP`) with the encoded arguments. `FerroActivity` hands every
  intent to `NotificationHelper.handleIntent`, next to `ShortcutHelper.received`: while the service
  is registered, the activation raises `AppNotificationManager::raise_notification_invoked` on the
  UI thread, with the text of the reply as the user input; the activation that started the
  application waits for `take_launch_activation`, which `AppNotificationManager::register` reads.
  An application that registers in its start-up (`Application.onCreate`, before its activity is
  created) is given that activation as a click when the activity is created, and
  `launch_activated_event_args` stays `None`. A button removes its notification.
- **Tags.** A notification is posted with its group and tag as the tag of the system; one with a
  tag has the ID 0, so it replaces the one with the same tag and group, and one without is
  replaced by its ID. The removals by ID, tag, tag and group, or group look through the active
  notifications, so they also reach the notifications of an earlier run, and return nothing.
- **Permission.** `register` asks for `POST_NOTIFICATIONS` on API 33, as #1276 does. `show` fails
  with `Disabled` while the application may not post and with `Failed` when the system refuses the
  notification. `setting` is `Enabled` while the application may post, `NotDetermined` on API 33
  before the permission was asked for, else `DisabledForApplication`; `request_permission` asks
  for `POST_NOTIFICATIONS` through the activity on API 33, resolves with the answer, and resolves
  at once below. The application declares the permission (the catalog's manifest in
  `scripts/android/apk.sh` does).

Tests: `android_app_notification_manager.rs` (the content, the channels and flags, the progress
bar, the images, the removals, the settings, the activation with text boxes, the launch
activation, the errors of `show`).

#### iOS (#1867)

`IosAppNotificationManager` of `ferroui-ios` (`app_notification_manager.rs`) is the service of
#1276, registered only by `use_platform_app_notifications()`; the stack extends it. It drives
`UNUserNotificationCenter`, whose classes it finds at run time (the UserNotifications framework is
opened on first use; the crate does not link it).

- **Show.** A request with no trigger. The title is the first text, the subtitle the attribution
  text, the body the other texts and the status of the progress bar, and the thread identifier the
  group. A notification with a tag has a request identifier of its tag and group, so a
  notification with the same tag and group replaces it; one without a tag has an identifier of its
  ID in the session of the process, as the IDs start again in every process. The sound is the
  default one unless the notification is muted or its display is suppressed. On iOS 15 and later
  the `Alarm`, `IncomingCall` and `Urgent` scenarios and the `High` priority are time sensitive
  only when the application has the time-sensitive entitlement
  (`com.apple.developer.usernotifications.time-sensitive`); without it the system ignores the
  level. A suppressed display is passive.
- **Images.** The hero image and the inline image of a `file:` URI, of at most 10 MB, are the
  attachments, in that order. The framework moves an attached file into its own store, so it is
  given a copy under a name of its own in the temporary directory of the application and the
  application's file stays; a copy the framework does not take (an image it refuses, a request it
  does not schedule) is removed. Other URIs are left out.
- **Buttons.** Each set of actions is a category registered with the center the first time it is
  used. Each button is an action that brings the application to the front, destructive for
  `Critical`. A button whose `input_id` names a text box is a text input action (the placeholder of
  the text box, else its title); when no button names a text box, the first button sends the first
  one, as #1276 does. A button with an invoke URI opens the URI (`openURL:`) without activating the
  application. The arguments of the notification and of its buttons, the IDs of the text boxes the
  buttons send, the invoke URIs and the tag are in the user info.
- **Activation.** One delegate of the center, kept by the module, presents the notifications while
  the application is in front (banner, list, sound; a suppressed one in the list only). It turns a
  response into `AppNotificationActivatedEventArgs` on the UI thread: the notification's arguments
  for a tap, the button's for a button, and the typed text under the ID of the button's text box.
  While the service is registered, the activation raises
  `AppNotificationManager::raise_notification_invoked`; the one before the first `register` of the
  process waits for `take_launch_activation`, which `AppNotificationManager::register` reads.
- **Cold start.** `register` records in the user defaults that the application registered. From
  then on `FerroAppDelegate` sets the center's delegate at the end of `didFinishLaunching`, after
  the setup of the application, when the setup created the service: UIKit delivers the response
  that launched the application to the delegate the center has then. The delegate belongs to the
  module, not to the service, so it exists before `register`. An application that registers in its
  setup is given that activation as a click, and `launch_activated_event_args` stays `None`. At
  launch an application without the service reads a value of its thread, and one that never
  registered reads the flag; neither opens the framework.
- **Permission.** `register` sets the delegate and asks for alerts, sounds and badges, as #1276
  does. `request_permission` asks the same and resolves with the answer. `setting` maps the last
  authorization status the center reported (not determined; denied: `DisabledForApplication`;
  authorized, provisional or ephemeral: `Enabled`) and asks for it again. `show` fails with
  `NotSupported` for an application without a bundle, and never with `Disabled`: iOS reports a
  refusal only asynchronously, to the completion handler of the request after `show` returned,
  and `setting` and `request_permission` report it. `unregister_all` also clears the flag and the
  categories.
- **Removal.** By ID, and by tag and group, through the request identifiers. By tag alone or by
  group, through the notifications the center shows, which it lists in the background, so they
  also reach those of an earlier run. `remove_all` removes every delivered and pending
  notification. The removals return nothing.
- **Not shown.** Combo boxes, sound events, the time stamp, the expiration, the expiry on reboot,
  and the icons, tool tips and `Success` style of the buttons.

Tests: `app_notification_manager.rs` (the text, the identifiers, the actions and categories, the
text boxes the buttons send, the user info, the responses and invoke URIs, the images and their
copies, the settings, the removals, the interruption levels and the sound), on the development
machine.

#### macOS (#1868)

`MacOSAppNotificationManager` of `ferroui-native` (`app_notification_manager.rs`) is the service of
#1276, registered only by `use_platform_app_notifications()` of `ferroui-desktop`; the stack
extends it with the design of the iOS service. It drives `UNUserNotificationCenter` through the
Objective-C runtime and finds its classes at run time: the UserNotifications framework is opened
on first use, and the crate does not link it.

- **Show.** As on iOS: a request with no trigger; the first text is the title, the attribution
  text the subtitle, the other texts and the status of the progress bar the body, the group the
  thread identifier; a request identifier of the tag and group for a notification with a tag, else
  of its ID in the session of the process; the default sound unless the notification is muted or
  its display suppressed. On macOS 12 and later the `Alarm`, `IncomingCall` and `Urgent` scenarios
  and the `High` priority are time sensitive only when the application has the time-sensitive
  entitlement (`com.apple.developer.usernotifications.time-sensitive`); without it the system
  ignores the level. A suppressed display is passive.
- **Images.** The hero image and the inline image of a `file:` URI, of at most 10 MB, are the
  attachments, in that order. The framework moves an attached file into its own store, so it is
  given a copy under a name of its own in the temporary directory of the application and the
  application's file stays; a copy the framework does not take (an image it refuses, a request it
  does not schedule) is removed. Other URIs are left out.
- **Buttons.** As on iOS: the actions of a category for each set of actions, all bringing the
  application to the front, destructive for `Critical`; a text input action for the text box a
  button's `input_id` names (the first button the first text box when no button names one); a
  button with an invoke URI opens the URI (`NSWorkspace`) without activating the application. The
  arguments, the IDs of the text boxes the buttons send, the invoke URIs and the tag are in the user
  info.
- **Activation.** One delegate of the center, kept by the module, presents the notifications while
  the application is in front (banner, list, sound, and a suppressed one in the list only; before
  macOS 11 the alert, and no presentation for a suppressed one) and turns a response into
  `AppNotificationActivatedEventArgs` on the UI thread. While the service is registered, the
  activation raises `AppNotificationManager::raise_notification_invoked`; the one before the first
  `register` of the process waits for `take_launch_activation`, which
  `AppNotificationManager::register` reads.
- **Launch.** macOS delivers the response that launched the application to the delegate the
  center has when the launch ends. `register` records in the user defaults that the application
  registered; from then on the service sets the delegate when it is created, and
  `use_platform_app_notifications()` creates it in the setup of the application, before the run
  loop starts (`[NSApp run]` finishes the launch). An application that registers in
  `OnFrameworkInitializationCompleted` is given that activation as a click, and
  `launch_activated_event_args` stays `None`; one that registers later is given it by `register`,
  which keeps it in `launch_activated_event_args`. An application that never registered reads the
  flag at start-up and does not open the framework.
- **Permission.** `register` sets the delegate and asks for alerts, sounds and badges, as #1276
  does. `request_permission` asks the same and resolves with the answer. `setting` maps the last
  authorization status the center reported (not determined; denied: `DisabledForApplication`;
  authorized, provisional or ephemeral: `Enabled`) and asks for it again. `show` never fails with
  `Disabled`: macOS reports a refusal only asynchronously, to the completion handler of the
  request after `show` returned, and `setting` and `request_permission` report it.
  `unregister_all` also clears the flag and the categories.
- **Bundle.** The center serves an application bundle only (it raises an exception otherwise):
  without an `.app` bundle, also for an executable that embeds an information property list,
  `is_supported` is `false`, `setting` is `Unsupported` and `show` fails with `NotSupported`.
- **Removal.** As on iOS: by ID, and by tag and group, through the request identifiers; by tag
  alone or by group, through the notifications the center shows, so they also reach those of an
  earlier run. The removals return nothing.
- **Not shown.** Combo boxes, sound events, the logo override (the center shows the application's
  icon), the time stamp, the expiration, the expiry on reboot, and the icons, tool tips and
  `Success` style of the buttons.

Tests: `app_notification_manager.rs` (the text, the identifiers, the actions and categories, the
text boxes the buttons send, the user info, the responses and invoke URIs, the activations before
`register`, the images and their copies, the presentation, the settings, the bundle, the removals,
the interruption levels and the sound), on every system; the service without an application
bundle, on macOS.

#### Windows (#1868)

`Win32AppNotificationManager` of `ferroui-win32` (`app_notification_manager.rs`) is the service of
#1276, registered only by `use_platform_app_notifications()` of `ferroui-desktop`; the stack
extends it. It shows toasts of `Windows.UI.Notifications` for the application user model ID of the
application, without the Windows App SDK runtime.

- **Identity.** A packaged application has the ID of its package. An unpackaged one has the ID it
  set with `SetCurrentProcessExplicitAppUserModelID` and registered (a Start menu shortcut, or the
  `AppUserModelId` key of the registry), as #1276 asks, or the one `register_with` gives it.
  Without an identity `is_supported` is `false`, and nothing is written to the registry or to the
  disk unless the application calls `register_with`.
- **`register_with`.** An unpackaged application calls `AppNotificationManager::register_with`
  (`Register(String, Uri)`) in every run, in place of `register`, before its first window is
  shown. A packaged application keeps the identity of its package, and nothing is written. An
  unpackaged one keeps the ID the process set, or is given `FerroUI.<executable>.<hash of the
  path>`, which is set for the process; the call then writes for the current user the values
  `DisplayName` (the name, or the executable's), `IconUri` and `CustomActivator` of
  `Software\Classes\AppUserModelId\<ID>`, replacing those it finds, and the key
  `Software\Classes\CLSID\{activator}` whose `LocalServer32` is the executable. The activator is
  a GUID derived from the ID. `IconUri` is the file of the icon (a `file:` URI or a path; another
  URI fails with `Failed`); without one, a PNG of the executable's first icon (256 pixels where it
  has that size, `SHDefExtractIconW`, its color bitmap read with `GetDIBits`) written to
  `%LOCALAPPDATA%\FerroUI\Notifications\<ID>.png`, and no value for an executable without an
  icon. The PNG writer is the module's own (stored deflate blocks: no compressor is linked).
- **`unregister_all`.** Removes the notifications of the application and exactly what
  `register_with` wrote: for the ID of the identity and the ID `register_with` makes for the
  executable (also in a run that did not call it), when the `CustomActivator` of the ID is the
  activator derived from it, the three values, the key of the ID when nothing else is left in it,
  the key of the activator and the PNG (and its folders when they are empty). A registration the
  application made itself has an activator of its own and is left.
- **Content.** The XML of `payload()`, with the alternate texts of the images. The tag (one made
  from the ID for a notification without one), the group, the suppressed display, the priority
  (Windows 10 version 1709 and later), the expiration and the expiry on reboot (version 1903 and
  later) are properties of the toast. A button with an invoke URI is a protocol button.
- **Activation.** When the identity has an activator, `register` registers its class object
  (`INotificationActivationCallback`): the `ToastActivatorCLSID` the manifest of a package
  declares for the application, or the `CustomActivator` of the registry for an unpackaged one
  (the one `register_with` wrote, or the application's own). The activator queues each activation,
  with the text typed into the inputs by their IDs, and the UI thread raises
  `AppNotificationManager::raise_notification_invoked`. When COM starts the application from a
  toast (`-Embedding`, or the `-ToastActivated` a package declares by convention), `register`
  waits up to 5 seconds, dispatching the calls of COM, for that activation and keeps it for
  `take_launch_activation`. Without an activator, #1276's `Activated` event of the toast reports a
  click while the application runs, without the values of the inputs.
- **Setting.** `setting` maps the `Setting` of the toast notifier; `request_permission` asks
  nothing (Windows does not ask) and resolves with whether it is `Enabled`.
- **Removal.** By ID through the tags and groups of the notifications shown in this run; by tag
  (without a group and in the groups it was shown in), by tag and group, and by group through the
  history of the notification center, so they also reach those of an earlier run. The removals
  return nothing.
- **The Windows App SDK runtime.** The system toast API serves both packaged and unpackaged
  applications, so the service uses it also where the Windows App SDK runtime is present (an
  application that bootstraps it for WinUI, or a package that depends on it): the SDK's
  `AppNotificationManager` is a layer over the same toasts, and for an unpackaged application it
  registers its own activator and identity, which would compete with the ones above. Binding the
  SDK's classes would also need their interface IDs from the SDK's metadata
  (`Microsoft.Windows.AppNotifications.winmd`), which the tree does not have: the WinUI crate's
  bindings cover WinUI only.

Tests: `app_notification_manager.rs` (the IDs and the activator, the registration and what
`unregister_all` removes, the icon file and the PNG writer, the manifest of a package, the
removals, the settings, the launch and the input, the times, the interface IDs), on every system;
the XML in the XML document of the system, on Windows.

#### Linux (#1868)

`DBusAppNotificationManager` of `ferroui-freedesktop` (`dbus_app_notification_manager.rs`) is the
service of #1276, registered only by `use_platform_app_notifications()` of `ferroui-desktop`; the
stack extends it.

- **Service.** Outside a sandbox the notification server of the desktop
  (`org.freedesktop.Notifications`: `Notify`, `CloseNotification`, `GetCapabilities`,
  `ActionInvoked`, `NotificationClosed`, and KDE's `NotificationReplied`), as in #1276. In a
  Flatpak or Snap sandbox, where the server would not know the application, the notification portal
  (`org.freedesktop.portal.Notification`: `AddNotification`, `RemoveNotification`, `ActionInvoked`,
  and its `version`).
- **Content.** As in #1276: the first text is the summary; the other texts, the attribution and the
  status of the progress bar are the body; the sound event is `sound-name`, the progress bar
  `value`. The body is escaped where the server reads markup (`body-markup`). The image is the first
  of a `file:` URI among the hero image, the inline image and the logo override (`image-path`); the
  logo override is also the icon of the application, and the portal is given the icon (the logo,
  else the image) as bytes, of at most 4 MiB. Alarms, calls and urgent notifications are critical
  (`urgent` on the portal), and so is the `High` priority (`high`); a suppressed display is of low
  urgency without a sound (`low`); reminders, alarms and calls are resident, and a notification
  with a scenario or inputs stays until it is closed. A muted notification plays no sound (`silent`
  on version 2 of the portal).
- **Activation.** The body and the buttons are actions. The first button whose input id names a
  text box is the reply: `inline-reply`, with the placeholder of the text box, on servers that have
  it, `im.reply-with-text` on version 2 of the portal, and a plain button elsewhere; its text
  arrives in `user_input`. Every action of the portal carries its activation in its target. A
  button with an invoke URI opens it with the launcher and activates nothing. While the service is
  registered, an activation raises `AppNotificationManager::raise_notification_invoked` on the UI
  thread. Outside a sandbox the activations are those of the notifications shown in this run: the
  server signals the running process only, so the notification of an application that is no longer
  running activates nothing.
- **Launch activation in a Flatpak.** With an application ID (`FLATPAK_ID`), `register` makes the
  process own that name on the session bus and serve `org.freedesktop.Application` at its path
  (`/org/example/App`). Only `register` does it, which the application calls anyway, and
  `unregister_all` releases the name and the object again; an application that never registers
  does not take the name. The notifications shown afterwards are `app.ferroui-notification`
  actions whose targets carry the activation (the arguments, the text box of the reply or the URI).
  The portal then calls `ActivateAction` instead of emitting `ActionInvoked`, also for the
  notifications of an earlier run, and when the application is not running D-Bus activation starts
  it with the call: a process the bus started (`DBUS_STARTER_BUS_TYPE`) takes the name at once in
  `register` and waits up to five seconds, on the D-Bus library's own thread, for that call, which
  `take_launch_activation` gives to `AppNotificationManager::register` (raised through
  `notification_invoked` and kept in `launch_activated_event_args`, as on Windows). An `Activate`
  or `Open` call ends the wait without an activation, so an ordinary start by D-Bus activation does
  not wait. The application's Flatpak is D-Bus activatable (`DBusActivatable=true` in its desktop
  file, with the D-Bus service file the Flatpak tools generate from it); without that the
  notifications still activate the running application. A reply text is taken after the target or
  from the platform data, where the portal puts it.
- **Order and replacement.** Calls go out one at a time (`DBusCallQueue`): a removal never
  overtakes the notification it removes. A notification with the id, or the tag and group, of one
  that is shown replaces it: `replaces_id` on the server; on the portal the same identifier (of the
  tag and group, so also of an earlier run, or of the id in the session of the process). One that is
  replaced before its call went out is never shown.
- **Setting and removal.** Neither service says whether the user turned the notifications off, and
  neither asks: `setting` is `Enabled` with a session bus and `Unsupported` without one, and
  `request_permission` resolves at once, as the defaults of the contract do. The removals reach the
  notifications shown in this run and return nothing; `unregister_all` removes them too.
- **Not shown.** Combo boxes, the text boxes no button sends (and the one a button sends where
  there are no replies), the styles, icons and tool tips of the buttons, the time stamp, the
  expiration, the expiry on reboot, and on the portal the sound event.

Tests: `dbus_app_notification_manager_tests.rs` (the content, the actions, the hints and the
markup, the replacement and the removals, the activations and the inline reply through a double of
the server; the identifiers, the payload of both versions, the activations and the replies through
a double of the portal; the application of a Flatpak, its actions, the launch activation, the end of
the wait and `unregister_all`), on every Unix system.

#### Browser (#1868)

`BrowserAppNotificationManager` of `ferroui-browser` (`browser_app_notification_manager.rs`) is the
service of #1276, registered only by `use_platform_app_notifications()` of `BrowserAppBuilder`; the
stack extends it. The page side is `NotificationHelper` of the script module
(`webapp/modules/ferroui/notifications.ts`, with the data of `notificationData.ts`), reached through
`interop::notification_helper`, and the click handler of the FerroUI service worker
(`ferroui-sw.ts`). The clicks come back to a closure the service gives the page on its first
`show` or `register`, so an application that does neither links and runs none of it.

- **Show.** Where a service worker controls the page, the service worker's registration shows the
  notification (`ServiceWorkerRegistration.showNotification`), with the buttons as its actions, as
  many as the browser shows; this is the only way on Android, and on iOS and iPadOS, where
  notifications are for web applications on the Home Screen. Elsewhere it is a `new Notification`,
  without buttons, as in #1276, and where the browser refuses the constructor (Chrome on Android)
  the registration of the page shows it.
- **Content.** As in #1276: the first text is the title; the other texts and the attribution text
  the body; a scenario other than the default, or inputs, keep the notification until the user
  closes it (`requireInteraction`); a muted notification is `silent`; the time stamp is
  `timestamp`. The stack adds: the hero image, else the inline image, is the image; a suppressed
  display is `silent`; the icon of a button is the icon of its action; an image may also have a
  relative URI, which the page resolves against its address, besides `http:`, `https:`, `data:`
  and `blob:` (an image of another URI is left out).
- **Tags.** The tag of the browser is made from the tag and the group of the application
  (`ferroui:<group>:<tag>`, with `%` and `:` escaped, so that a group and a tag cannot run into each
  other), so a notification replaces the one with its tag and group, also one an earlier page
  showed through the service worker. A notification without a tag has a tag of its id in the page
  that shows it (`ferroui#<page>#<id>`), as the ids start again in every page: it never replaces a
  notification of an earlier page.
- **Permission.** `setting` is `Notification.permission` (granted: `Enabled`; denied:
  `DisabledForUser`; default: `NotDetermined`), and `Unsupported` without the Notifications API.
  `register` asks the user when the user was not asked yet, as #1276 does. `request_permission`
  calls `Notification.requestPermission()` within the call (older Safari answers through the
  callback), so that it runs within the caller's user gesture, the only time browsers show the
  prompt: call it from a click or key handler. `show` fails with `NotSupported` without the API and
  with `Disabled` until the user allowed notifications, as in #1276, and with `Failed` when the page
  refuses the notification.
- **Clicks.** From the first `show` or `register` of the service, a click focuses the page and
  raises `AppNotificationManager::raise_notification_invoked` with the arguments of the
  notification or of its button, on the UI thread (the main thread of the page). Unlike the
  wording of the contract, the browser reports clicks from the first show without `register`, and
  `unregister` does not stop them, as #1276 did. A button
  with an invoke URI opens the URI (`clients.openWindow`) and activates nothing. The FerroUI
  service worker sends the clicks of its notifications to an open page of the application (a
  message the page reports); with no page open it opens one at its scope with the arguments in the
  fragment of the address (`#ferroui-notification=`, never sent to a server), which
  `take_launch_activation` reads once and removes from the address (`history.replaceState`), so
  `AppNotificationManager::register` raises it and keeps it in `launch_activated_event_args`. A
  service worker of the application's own reports nothing unless it handles `notificationclick`
  as `ferroui-sw.ts` does.
- **Removal.** By id (the notifications of this page), tag, tag and group, group or all, from the
  notifications of the page and from those of the service worker's registration, so a removal by
  tag or group also reaches the notifications of an earlier page. The removals return nothing.
  `unregister_all` removes every notification: a page cannot take its permission back.
- **Not shown.** Text boxes and combo boxes (the Notifications API has no inputs), the progress
  bar, sound events, the priority, the expiration, the expiry on reboot, the alternate texts of the
  images, and the styles and tool tips of the buttons.

Tests: `browser_app_notification_manager_tests.rs` (the content, the images, the setting, the
errors of `show`, the request of `register`, the removals, the clicks from the first show or
`register`, the launch activation and `unregister_all`, through a double of the page), on every
system;
`webapp/tests/notifications.test.mjs` (the tags, the removals, the clicks and the fragment), with
node.

### 3.11 Browser native element bridges (#1869)

In the browser nearly every native feature needs a real DOM element and, often, a user gesture: input pickers, `<select>`, password autofill, the share sheet, and the text editing of Chromium's EditContext. FerroUI draws to a canvas and has one hidden text input today. One shared bridge serves every area of this program instead of a separate mechanism per feature.

- Default: Features of the other epics that need a DOM element use the bridge in the browser.
- Option: Each feature keeps its own opt-out from its epic.

1. #1870 Browser element bridge: positioned DOM elements for native features within the user gesture
1. #1871 EditContext for text input in Chromium browsers

The bridge (#1870) is `BrowserElementBridge` of the browser crate (`browser_element_bridge.rs`,
`webapp/modules/ferroui/elementBridge.ts`). A feature asks for the bridge of the view of a control
(`BrowserElementBridge::for_visual`), takes an element for the control (`acquire` with
`BrowserElementOptions`: an `input` of a type, a `select` with options or a `button`, attributes and a
value) and makes requests on it (`BrowserElement::request` with `BrowserElementAction::ShowPicker`,
`Click`, `Focus` or `Arm`). The element lies in an overlay layer above the canvas, transparent, over the
rectangle of its control in CSS pixels; it takes pointer events only while a request is armed and is
named after the automation peer of the control. A request made while the framework dispatches a
pointer or key event runs in that event, so the transient activation is still valid; without one the
element is armed and the browser runs the element's own action on the next press. The handler of a
request gets `Input`, `Changed` and `Pressed` on the UI thread and ends with one `Completed`
(`Committed`, `Cancelled`, `Dismissed`, `Superseded` or `Released`); an element is released with its
lease, when its control is detached and when the view is disposed. Features that need only the
activation (`navigator.share`, a clipboard write) ask `has_user_activation` and make their call in the
same dispatch. Nothing of the bridge exists before a feature asks for it.

#### EditContext (#1871)

In a browser with `EditContext` (Chrome and Edge 121 and later) the text input of a text box goes
through a context attached to the view element instead of the hidden input element
(`src/Browser/FerroUI.Browser/webapp/modules/ferroui/editContext.ts`, the page of
`browser_text_input_method.rs`, `interop/edit_context_helper.rs`).

- **Which clients.** A client that is neither masked nor a client of the exact-edit connection. A
  password keeps its password input and the masking rules of that element (it switches back and
  forth with its mask); `RichEditBox` keeps its textarea and its protocol. Other browsers, and an
  application that sets `BrowserPlatformOptions::use_edit_context` to `false`, keep the hidden
  input element.
- **Assistive technology.** While the view mirrors its automation tree (the "Enable
  accessibility" button, `BrowserPlatformOptions::accessibility`, or
  `FerroView::set_accessibility_enabled`) every client goes through the hidden input element: a
  screen reader reads and follows the caret of that focused text field, named after the text peer
  and pointing at its multiline mirror (`accessibility.ts`). An element with a context holds no
  text of the page, so it would be announced as an empty, unnamed application. Turning the mirror
  on or off moves a focused client to the other route: its composition ends and the element it
  goes through now gets its text and its keyboard hints.
- **Mirror.** The text and the selection of the client are mirrored into the context as into the
  input element (line breaks as spaces, UTF-16 offsets); while a composition runs the context
  keeps its text and the latest mirror is applied when it ends. The keyboard hints
  (`inputmode`, `enterkeyhint`, `autocapitalize`) are attributes of the view element while the
  context is attached.
- **Bounds.** The caret (`set_cursor_rect`) is the selection bounds of the context and the bounds
  of each character the input method asks for (`characterboundsupdate`), converted to client
  pixels through the box of the view (canvas offset, border and padding, ancestor transforms); the
  control bounds are the view element. The input method window and the virtual keyboard follow
  the caret.
- **Events.** `compositionstart`, the `textupdate`s of a composition and `compositionend` are the
  preedit and the commit of the client. Outside a composition a `textupdate` at the selection is
  inserted text, an empty one next to the caret a deletion (`Backspace` or `Delete` through the key
  route), and any other the replacement of a range (an autocorrection, through the checked
  replacement of the input element). The context then goes back to the text the framework
  published. The events go through the exports of the input element, so the text input method
  treats both paths alike; the handlers of the input element ignore the input and composition
  events of the view element while it has a context.
- **Focus and paste.** The view element itself has the focus of the page while a text box is
  edited, so Tab leaves the view in one step and a focus that leaves the view is not taken back,
  as with the input element. A paste read through the paste event (browsers without the
  asynchronous Clipboard API) is the paste of its key while the view element keeps the focus and
  its context: Chromium dispatches the paste of an element with a context at the selection of the
  document (the body), not at the element.
- **Cost.** The context is made when a text box first takes the text input; hello world never
  makes one.

## 4. Checks

Core contracts are tested with fake platform implementations in the existing test jobs. Each
platform part is checked by hand where it runs: the Android emulator (oldest supported and current
API levels), the iOS simulator (iPhone and iPad), macOS, the Windows and Ubuntu VMs, and Chrome,
Safari and Firefox on desktop and phone. Hello world size and start-up are measured for each core
part.

## 5. Scrolling physics and overscroll: the core (#1840)

`ScrollViewer` takes the fling and the edge of the platform. Two inherited attached properties
choose them, on a scroll viewer, a page, a window or in an application style:

- `ScrollViewer.ScrollPhysics`: `Platform` (default), `Standard`, `Android`, `Apple`. The physics
  is a `ScrollPhysics` (fling velocity, offset and step, end of the fling, the whole distance for
  the snap points, resistance past an edge, edge absorption, the return of an overscroll):
  - `StandardScrollPhysics`: FerroUI's inertia (15 % of the velocity kept each second, end under
    5 pixels per second), each frame the integral of the velocity between its ends as on main
    (#2038); past an edge, the rubber band of the
    composition `InteractionTracker` (approaching 120 pixels) and a critically damped return.
  - `AndroidScrollPhysics`: the spline of `OverScroller` (`SPLINE_POSITION`, deceleration rate
    `ln 0.78 / ln 0.9`, inflexion 0.35, the physical coefficient at 160 dpi) with the friction of
    `ViewConfiguration.getScrollFriction` (0.015); a pull moves the edge linearly up to the
    viewport; a fling at the edge starts the overscroll at 13 times its velocity
    (`EdgeEffect.onAbsorb`); the release spring of `EdgeEffect.updateSpring` (24.657, 0.98,
    linear for the last 8 pixels at 200 pixels per second).
  - `AppleScrollPhysics`: deceleration 0.998 (`normal`) or 0.99 (`fast`) per millisecond; the
    rubber band `(1 - 1 / (x 0.55 / d + 1)) d` against the viewport; a fling at the edge carries
    its velocity into the band; a critically damped return.
- `ScrollViewer.OverscrollEffect`: `Platform` (default), `Stretch`, `Glow`, `RubberBand`, `None`.
  The stretch scales the content about the edge by 1 plus `EdgeEffect.dampStretchVector` (at most
  3.2 %), the rubber band moves it, both as the manipulation transform of the content (a
  composition transform, with the zoom); the glow is a composition shape visual over the content
  (the cap of a circle in the accent colour, with the opacity and height of `EdgeEffect.onPull`).

`Platform` is the scrolling of the system, `PlatformScrolling::current()`. No system makes it a
setting (no preference of iOS, macOS or Android changes how scroll views decelerate and end), so
it is a constant of the target system in one table beside the scroll physics
(`PlatformScrolling::TARGET`, by `cfg(target_os)`), not a member of `IPlatformSettings`, whose
every member each backend links. A backend registers a `PlatformScrolling` with the service
locator only for what it learns at run time. By default `Standard` and `None` (Windows, Linux, the
browser and, until #1842, macOS). The platform parts add their rows: #1841 (Android: stretch, glow
before Android 12), #1842 (iOS and macOS: rubber band, trackpad momentum), #1844 (browser).
Tests that need the desktop behaviour on any host enter `PlatformScrolling::enter_scope` with
`PlatformScrolling::STANDARD`.

Cost: nothing changes while the content is within its edges. The presenter reads the attached
properties only when a touch gesture could not be taken whole by the offsets, the recognizer only
for a drag that starts at an edge and once per fling. The overscroll state is created by the first
pull past an edge and dropped when the content is back, and animation frames are requested only
while an overscroll returns. Tests: `scroll_physics_tests.rs` (each curve against the published
values) and `scroll_content_presenter_tests_overscroll.rs`.

## 6. Pull to refresh: the platform's indicator (#1843)

The `RefreshVisualizer` of the Material and WinUI theme sets shows the indicator of the platform,
chosen with `{OnPlatform}` in its content (`Controls/RefreshVisualizer.xaml` of both themes); the
visualizer turns, fades and scales that content with the pull and spins it while refreshing, as
before, as composition animations on the GPU:

- Android: the circular indicator of `SwipeRefreshLayout` (Material progress indicator): an arc of
  three quarters of a turn on a raised disc of 40 dp (Material: the primary colour on
  `SurfaceContainerHigh`; WinUI: the accent on `SolidBackgroundFillColorTertiary`).
- iOS: the spinner of `UIRefreshControl`: eight spokes whose opacity falls around the circle
  (Material: `OnSurfaceVariant`; WinUI: `TextFillColorSecondary`).
- Windows, macOS, Linux and the browser: the refresh glyph of WinUI, as before (#1844 gives the
  browser its own pull to refresh).

The visualizer gives the haptic of the platform when a pull crosses the threshold past which
releasing refreshes (`RefreshVisualizerState::Interacting`, or `Idle` from a pull at zero, to
`Pending`): the haptics core's `HapticFeedback::perform` with `HapticFeedbackType::ThresholdReached`
(`FeedbackAction::threshold_reached()`, section 3.4, #1835), once per crossing, and nothing while
the pull stays past the threshold. `HapticFeedback.IsEnabled="False"` turns it off. The platform
backends map the action: Android `HapticFeedbackConstants.GESTURE_THRESHOLD_ACTIVATE` (`CONFIRM`
before Android 14), iOS a light `UIImpactFeedbackGenerator`; those mappings are in the platform
parts of the haptics epic (#1836, #1837). Where the platform has no feedback the call does nothing.

Cost: three small subtrees in the content of a visualizer, two of them hidden; nothing outside a
`RefreshContainer`. Tests: `refresh_visualizer_tests.rs` (the state machine, and the threshold
haptic crossing and recrossing the execution ratio, none with haptics turned off). Checks: the Android
emulator and the iOS simulator, the catalog's pull to refresh page with the Material and WinUI
themes, side by side with a platform list.
### 5.1 The browser (#1844)

- **The page.** The element of a view has `overscroll-behavior: none` beside its `touch-action:
  none`: a scroll that reaches the edge of the view never moves on to the page, so the browser's
  pull-to-refresh, its bounce of the page and the swipe navigation of a trackpad never start from
  the view. A page that embeds a view keeps its own behaviour elsewhere.
- **The platform.** A browser build has no target system to choose a row of the target table
  by, so the backend registers the scrolling of the platform of the user agent with the service
  locator (`PlatformScrolling`, from `BrowserPlatformSettings::scrolling`;
  `Caniuse.userAgentPlatform`: `userAgentData.platform` where the browser has it, else the user
  agent; an iPad reports a Mac and is told apart by its touch points), asked once, when scrolling
  first needs it:

  | User agent | Physics | Effect |
  |---|---|---|
  | Android | `Android` | `Stretch` |
  | iOS, iPadOS | `Apple` | `RubberBand` |
  | macOS | `Apple` | `RubberBand` |
  | Windows, Linux, ChromeOS, other | `Standard` | `None` |

  Chrome draws the stretch on Android 12 and later; its reduced user agent reports Android 10 on
  every version, so the glow of older versions is not chosen in the browser.

macOS (#1842). macOS shares the row of iOS in the target table (`PlatformScrolling::APPLE`):
`Apple` physics and the `RubberBand` effect, which AppKit gives the scroll views of every app and
no setting of the system changes (System Settings has the direction and the speed of scrolling,
which arrive in the deltas of the wheel events, not the deceleration or the elastic edges). So a
desktop app on macOS has them whichever backend it uses, and the native backend reports nothing.
A trackpad (or a Magic Mouse) scrolls with wheel events whose phases the view
sends (`NSEvent.phase` and `momentumPhase`, through the optional `IFrnTopLevelScrollPhaseEvents`
of the top-level events, patch `0013`); the top level turns them into the gesture of the wheel
event (`PointerWheelEventArgs::gesture`, a `PointerWheelGesture` of `ferroui-base`:
`mac_os_scroll_phase.rs`):

| AppKit | `PointerWheelPhase` | What the scroll viewer does |
|---|---|---|
| `phase` began, changed (stationary) | `Began`, `Changed` | scrolls by the delta; past an edge the contact pulls the rubber band, and moving back takes it back first |
| `phase` ended, cancelled | `Ended`, `Cancelled` | the mouse device raises `ScrollGestureEnded`, which releases the band (it springs back) |
| `momentumPhase` began, changed | `MomentumBegan`, `MomentumChanged` | scrolls by the delta of the system's momentum, with no inertia of FerroUI's own; the frame that reaches an edge carries its velocity into the band |
| `momentumPhase` ended | `MomentumEnded` | `ScrollGestureEnded` |
| none (a mouse wheel) | no gesture | scrolls by the wheel and stops at the edge, as before |

The contact and the momentum are two gestures with their own identifiers; the velocity of an
event is its delta over the time since the previous event of the gesture (a frame for the first,
at most 100 ms). An event that ends a phase and scrolls by nothing raises only
`ScrollGestureEnded`, never a wheel event of zero. Logical scrolling and scroll viewers without an
edge effect stop at the edge as before. Tests: `mac_os_scroll_phase.rs`, `top_level_impl.rs`
(`scroll_phase_events_carry_the_gesture_of_the_trackpad`) and
`scroll_content_presenter_tests_overscroll.rs` (the trackpad tests). The overlay or legacy scroll
bars follow `NSScroller.preferredScrollerStyle` (#1832).

The phases are the `trackpad-scroll` feature of `ferroui-native` (with
`ferroui-base/trackpad-scroll`: the gesture of the wheel events and `ScrollGestureEnded` in the
mouse device; the Objective-C part is `FRN_TRACKPAD_SCROLL`), off by default and turned on through
`ferroui-desktop/trackpad-scroll` or `ferroui/trackpad-scroll` (the ControlCatalog turns it on).
Every wheel event reaches the top level, and the top-level events object of every window would
answer the extension, so without a feature every application would link the phases, the gesture
tracking and the gesture path of the mouse device, used or not. Without it a trackpad scrolls as a
mouse wheel and stops at the edge, as on main; the rubber band of a touch drag and the physics of
flings do not depend on it.

iOS (#1842). The row of iOS in the target table (`PlatformScrolling::APPLE`) is
`ScrollPhysicsKind::Apple` and `OverscrollEffect::RubberBand`, constants of UIKit that no setting
of the system changes, so a `ScrollViewer` with the defaults flings with UIKit's normal
deceleration rate (0.998 per millisecond) and rubber-bands past its edges against the viewport,
with no code of its own in the platform. The inertia of the scroll wheel of an iPad (a trackpad or
a mouse, through the pan gesture recognizer of scroll events) follows the same rate for the time of
each frame of its display link, so it glides as far at 120 Hz as at 60 Hz. Paging snaps are the
snap points of the scroll viewer (`fling_distance` of the physics).
Android (#1841). The row of Android in the target table (`PlatformScrolling::ANDROID`) is the
fling of `OverScroller` and the stretch. What only the device knows the backend registers with the
service locator (`AndroidPlatformSettings::scrolling`, read when a scroll viewer asks, not at
start-up): `Android` physics, `Stretch` from API 31 (Android 12) and `Glow` before, so `Platform`
scroll viewers move and end like the lists of the system. These are facts of the device, not
settings a user changes. The view configuration gives the rest: the scaled touch slop is the
start distance of a scroll gesture (half the tap size, as before), and
`getScaledMinimumFlingVelocity` and `getScaledMaximumFlingVelocity`, divided by the density, are
`PlatformScrolling::fling_velocity_range`, which the scroll gesture recognizer clamps a released
fling to (other systems keep the 50 to 8000 of the velocity tracker).
`ViewConfiguration.getScrollFriction` is the fixed 0.015 of `AndroidScrollPhysics`, so it is not
read. Tests: `android_platform_settings.rs` (the effect by API level, the fling range in
device-independent pixels). The catalog page "Scroll physics" (section "Window & Platform",
`samples/ControlCatalog/Pages/scroll_physics_page.rs`) shows a list of the platform beside a
FerroUI list of the same 200 items, with the physics, the effect and the fling range the platform
reports: on Android the list of the platform is an `android.widget.ListView` in the system theme
that matches the catalog's (`samples/ControlCatalog.Android/platform_list_android.rs`, through the
`PlatformListSample` native control host); elsewhere the page says the list is shown on Android.
