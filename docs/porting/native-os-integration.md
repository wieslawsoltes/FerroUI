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

#### Autofill core (#1817)

The contract the platforms implement, in ferroui-base (`ferroui_base::platform`), and the
controls that feed it, in ferroui-controls.

- **Content types.** `TextInputContentType` (the value of `TextInputOptions.ContentType`) gains
  the autofill kinds the platforms share: `UserName`, `NewPassword`, `OneTimeCode`,
  `TelephoneNumber`, `GivenName`, `MiddleName`, `FamilyName`, `StreetAddress`, `AddressLine1`,
  `AddressLine2`, `AddressCity`, `AddressState`, `PostalCode`, `CountryName`, beside the existing
  `Email`, `Name` (the full name) and `Password`. No payment cards in this epic. Each kind is typed
  with the keyboard of `keyboard_content_type()` (`NewPassword` a password keyboard,
  `OneTimeCode` and `TelephoneNumber` digits, the parts of a name a name keyboard, the rest the
  normal one); the input method backends map that value, so a new kind has the keyboard and the
  privacy of its keyboard kind everywhere. `is_password()` is true for `Password` and
  `NewPassword`. The platform parts map the kinds themselves: Android autofill hints, the
  `textContentType` of iOS and macOS, the browser's `autocomplete` tokens.
- **Choice.** `Autofill.IsEnabled` (attached, inherited, default `true`) on a control, a page or
  a window keeps its text boxes out; a read-only text box never takes part. `Autofill.Group`
  (attached, inherited) names a form: one setter on the panel of a form groups its text boxes;
  the text boxes outside any group form the group of their top level.
- **Contract.** `IAutofillImpl` is an optional feature of the platform implementation of a top
  level (`try_get_feature`), asked for when a text box first gets the focus; without it nothing
  else runs and no state is kept. A session (`AutofillSession`: an id, the group, a `fields`
  query and a `fill` callback) begins with the first focused field of a form;
  `focus_changed(session, field)` and `value_changed(session, field)` follow the focus and the
  text (not the platform's own fills); `commit(session)` and `cancel(session)` end it. A field
  (`AutofillField`) has an id stable for the session, its content type, whether it is a password,
  its value and its bounds in device-independent pixels of the top level. `fields` lists every
  field of the form in the order of the visual tree, for a platform that describes the whole form
  (Android's virtual structure); `fill(id, value)` replaces a field's text as one undoable edit.
- **Passwords.** A text box with a `PasswordChar` (so every `PasswordBox`) or a password content
  type is a password field. Its value is `None` unless the implementation says it hands values
  only to the password service of the platform (`is_password_service()`); the `Debug` form of a
  field never shows a password. A masked text box keeps a `NewPassword` content type in the
  options its input method gets, so the platform can offer a strong password.
- **Commit.** A form is committed when its window closes, when a button with `IsDefault` in its
  group runs (before its `Click`), or when the application calls `Autofill::commit(group)`;
  `Autofill::cancel(group)` abandons it. The next focus in the form begins a new session.
- **Cost.** No statics or registrations run at start-up beyond the type table; a focus in a top
  level without the feature costs one feature query; text changes check one thread-local list,
  empty without a session.

#### Autofill in the browser (#1820)

The browser top level implements `IAutofillImpl` with a form mirror on the element bridge
(`src/Browser/FerroUI.Browser/browser_autofill.rs`, `webapp/modules/ferroui/autofill.ts`).
Browsers fill and save only real inputs of a form and show their suggestions for the focused one.

- **Form.** A session gets a `<form>` of the view when one of its fields first has the focus:
  an element of no size, `novalidate`, whose submit event is always cancelled, so nothing
  navigates and no value leaves the page.
- **Mirrors.** Each field with a token gets an `input` of the element bridge over its text box,
  transparent and inert, in the form through its `form` attribute, with `autocomplete` and `name`
  set to the token and `type=password` for a password (`email` and `tel` for those tokens). The
  mirrors are observed (`BrowserElementAction::Observe`, added to the bridge for this: it runs
  nothing, takes no presses and outlives presses on the view); a value the browser fills in
  replaces the text of the field through the session's `fill`, once for its `input` and `change`.
- **Tokens.** `UserName` `username`, `Password` `current-password`, `NewPassword`
  `new-password`, `OneTimeCode` `one-time-code`, `Email` `email`, `TelephoneNumber` `tel`, `Name`
  `name`, the parts of a name `given-name`, `additional-name`, `family-name`, `StreetAddress`
  `street-address`, `AddressLine1` and `AddressLine2` `address-line1` and `address-line2`,
  `AddressCity` `address-level2`, `AddressState` `address-level1`, `PostalCode` `postal-code`,
  `CountryName` `country-name`. A masked field without a kind is a `current-password`; a PIN and
  a field without a kind have no token and stay out of the form.
- **Focus.** The focused field is the hidden input element of the view, the one the user types
  into: while the field has the focus that element joins the form with the field's token (kept by
  `applyMaskedInput` when the mask changes), so the browser offers its suggestions (the password
  manager's list, the one-time code from a message, an address), and the mirror of that field is
  disabled so the form has one input per field. A plain `input` event of the element (a fill;
  typing sends an `InputEvent`) goes to the field instead of the input handler. The masking rules
  of the element are unchanged.
- **Commit.** The commit of a session writes the values of its fields into the mirrors, submits
  the form and removes the form and its mirrors in the same call: the moment the browser offers
  to save. Values, passwords included, are in the page only during that call
  (`is_password_service()` is `true`: the browser's password manager is the password service of
  the page). A submit the browser starts itself (an implicit submission) commits the form's group
  through `Autofill::commit`; a cancel removes the form without a submit.
- **Passkeys.** While a conditional passkey request of the view waits
  (`CredentialManager::get_passkey_conditional`, "Passkeys in the browser" below), the sign-in
  fields (`username`, `email`, `current-password`) carry the token `webauthn` as well
  (`username webauthn`), on their mirrors and on the hidden input element while it stands for
  one; their `name` stays the field name. The browser then lists the passkeys of the page in their
  suggestions (https://web.dev/articles/passkey-form-autofill). The tokens change in place when
  the request begins and ends; a form mirrored later takes the token of the moment.
- **Cost.** Nothing exists before a text box that takes part gets the focus; the bridge and the
  form are made with the first focused field that has a token.
- **Feature.** The Rust part (`BrowserAutofill`, the feature arm of the top level and the two
  exports of `autofill_helper.rs`) is the `autofill` feature of `ferroui-browser`, off by default:
  an application with sign-in or address forms turns it on through `ferroui/autofill`. Without it
  the text boxes take part in no autofill in the browser.

#### Autofill on iOS and macOS (#1819)

Both platforms fill through the text input object of the focused field, so their
`IAutofillImpl` follows the focus and does not describe the form. Both report
`is_password_service()`: the values reach nothing but the text input object, which hands a
password to the password AutoFill of the system only.

- **Content types.** The focused field of a form states what it holds: `UserName` is
  `username`, `Password` `password`, `NewPassword` `newPassword`, `OneTimeCode` `oneTimeCode`,
  `Email` `emailAddress`, `TelephoneNumber` `telephoneNumber`, `Url` `URL`, `Name` `name`,
  `GivenName`, `MiddleName` and `FamilyName` the parts of a name, `StreetAddress`
  `fullStreetAddress`, `AddressLine1` and `AddressLine2` `streetAddressLine1` and `2`,
  `AddressCity`, `AddressState`, `PostalCode` and `CountryName` the same names. A masked text
  box is `password` unless its content type is `OneTimeCode` (a code) or a digits kind (a PIN is
  not the password of an account); the other kinds (`Normal`, `Alpha`, `Digits`, `Pin`,
  `Number`, `Social`, `Search`) state none. Outside a form (no focused field of a session:
  `Autofill.IsEnabled="False"`, a read-only box, a text control that is not a `TextBox`) the
  text input object answers as before.
- **iOS.** The text input responder answers `textContentType` from the focused field, before the
  input scope of an exact-edit client; `isSecureTextEntry` is true for the password kinds (their
  keyboard kind is `Password`), so `NewPassword` gets the strong password of the QuickType bar.
  `passwordRules` stays what UIKit sets: the core has no rule string yet. A value picked in the
  QuickType bar arrives as `insertText:` or `replaceRange:withText:`, one text input event and so
  one edit of the text box, which the core reports as a typed change; iOS fills the field that
  has the keyboard. The feature (`IosAutofill`) is created when a text box first takes part. On
  a commit of the form whose field has the keyboard, the view takes the first responder back from
  the text input responder, as when the text box loses the focus: the editing of a submitted form
  ends, which the heuristics of iOS that offer to save a password look for.
- **macOS.** The text input method of the top level is its `IAutofillImpl`. The view
  (`NSTextInputClient`, `NSTextContent`) gets the `contentType` of the focused field for any
  client, not only an exact-edit one: `username`, `password` and `oneTimeCode` from macOS 11,
  `newPassword` and the kinds of a name, an address, a URL and a telephone number from macOS 14,
  each behind an availability check (before macOS 14 a new password is a `password`). The
  password kinds stay secure entries (Roman keyboard layouts only). The native library carries the
  change as patch `0010` of `native/FerroUI.Native/patches/`.
- **Features.** On iOS the Rust part (`IosAutofill`, the feature arm of the top level and the
  content type of the focused field) is the `autofill` feature of `ferroui-ios`, on by default.
  On macOS all of it, the Rust part (the feature arm, the `IAutofillImpl` of the input method,
  the autofill content types) and the Objective-C part (`FRN_AUTOFILL`: the content types of the
  password AutoFill and the contacts in `FrnView.mm`), is the `autofill` feature of
  `ferroui-native`, off by default: an application with sign-in or address forms turns it on
  through `ferroui-desktop/autofill` (or `ferroui/autofill`). Without the feature the text boxes
  take part in no autofill on that platform.
- **Associated domains, for app developers.** iOS and macOS match saved passwords to an app
  through its associated domains, and offer to save a new password for an app with one. The app
  declares the entitlement `com.apple.developer.associated-domains` with one
  `webcredentials:<domain>` entry per site (for example `webcredentials:example.com`) in the
  entitlements it is signed with; the provisioning profile must allow it. Each site serves
  `https://<domain>/.well-known/apple-app-site-association` (JSON, no redirect) with
  `{"webcredentials": {"apps": ["<team id>.<bundle id>"]}}`. While developing, the entry
  `webcredentials:<domain>?mode=developer` reaches the site directly instead of through Apple's
  cache, on a simulator and on a device with associated domains development turned on in its
  developer settings. Without an associated domain the QuickType bar and the AutoFill menu still
  offer the passwords the user picks from the Passwords list, but none for the site of the app.
#### Autofill on Android (#1818)

The Android top level implements `IAutofillImpl` with the autofill framework of the system, for
views that draw their own content (`src/Android/FerroUI.Android/platform/android_autofill.rs`,
`org.ferroui.android.FerroAutofill`).

- **Structure.** `FerroView.onProvideAutofillVirtualStructure` describes the active form (the
  session that last had the focus) as one virtual child per field: its virtual id,
  `AUTOFILL_TYPE_TEXT`, the class `android.widget.EditText`, its bounds in pixels (the
  device-independent bounds of the field scaled by the display density), `setDataIsSensitive`,
  and its text, except for a password or a PIN. The virtual ids are unique in the view across the
  open forms, so two forms never share one.
- **Hints.** The content type gives the autofill hint, as `View.AUTOFILL_HINT_*` and
  `HintConstants` spell it: `UserName` `username`, `Password` `password`, `NewPassword`
  `newPassword`, `OneTimeCode` `smsOTPCode`, `Email` `emailAddress`, `TelephoneNumber` `phone`,
  `Name` `name`, the parts of a name `personGivenName`, `personMiddleName`, `personFamilyName`,
  `StreetAddress` and `AddressLine1` `streetAddress`, `AddressLine2` `extendedAddress`,
  `AddressCity` `addressLocality`, `AddressState` `addressRegion`, `PostalCode` `postalCode`,
  `CountryName` `addressCountry`. A masked field without a kind is a `password`; a PIN has no
  hint. The `inputType` of a password or a PIN is the password variation of its class.
- **Notifications.** The focus of a field is `AutofillManager.notifyViewEntered(view, id,
  bounds)` with its bounds on the screen, its loss `notifyViewExited`; typed text is
  `notifyValueChanged` (a password too: the autofill framework is the password service of
  Android, `is_password_service()` is `true`); the commit and the cancel of a form are
  `commit()` and `cancel()`. `FerroView.autofill(SparseArray<AutofillValue>)` fills the fields
  through the session's `fill` callback.
- **Web domain.** `AndroidPlatformOptions::autofill_web_domain` (default `None`) is the
  `setWebDomain` of the view's structure, for an application whose site shares its passwords
  through Digital Asset Links.
- **Cost.** The service exists from the first focus of a text box that takes part, on Android
  8.0 (API 26) and later; below that the top level has no autofill feature. The Java side is
  created then too and only then marks the view `IMPORTANT_FOR_AUTOFILL_YES`. The two natives are
  registered with those of `FerroView`, so no class is added to the start-up.
- **Feature.** The Rust part (the module, the feature arm of the top level and the two natives)
  is the `autofill` feature of `ferroui-android`, on by default: an application built with
  `default-features = false` and without it links none of it, and its text boxes take part in no
  autofill.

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

## Passkeys: the core (#1821)

`ferroui_controls::CredentialManager` creates passkeys and signs in with them through the
credential service of the platform; the platform shows its own UI over the window and FerroUI draws
none:

- `CredentialManager::is_supported(&top_level)`, `create_passkey(&top_level, PasskeyCreationOptions)`
  and `get_passkey(&top_level, PasskeyRequestOptions)`, futures of `PasskeyRegistration` and
  `PasskeyAssertion` or a `CredentialError` (`NotSupported`, `Cancelled`, `NoCredentials`,
  `AlreadyRegistered`, `InvalidOptions`, `Platform`). The top level is the anchor of the
  platform's UI (the presentation anchor of AuthenticationServices, the window of `webauthn.h`).
  Each call asks the platform within the call, so that a call from a click keeps the user's
  gesture (the browser and Android need it).
- The options and the results are the JSON shapes of WebAuthn Level 3
  (`PublicKeyCredentialCreationOptionsJSON`, `PublicKeyCredentialRequestOptionsJSON`,
  `RegistrationResponseJSON`, `AuthenticationResponseJSON`), with base64url binary members: what a
  relying party's server sends and verifies. `from_json` takes the server's options as they are;
  `PasskeyCreationOptions::new` and `PasskeyRequestOptions::new` write the common ones (a
  discoverable passkey, ES256 then RS256, user verification preferred). The core checks the
  required members of the options and the shape of the results; the platform parses the rest.
- Conditional mediation: `CredentialManager::is_conditional_mediation_available(&top_level)` and
  `get_passkey_conditional(&top_level, PasskeyRequestOptions)`, which signs in with a passkey the
  user picks from the autofill suggestions of a sign-in field (a text box with the content type
  `UserName`, `Email` or `Password` in a form that takes part in autofill). Started when the
  sign-in form is shown, without a gesture; it waits until the user picks a passkey. At most one
  waits per top level: a new one, `create_passkey` or `get_passkey` ends it with `Cancelled`, and
  dropping its future ends it. The contract's defaults are `false` and `NotSupported`, so a
  platform without it needs nothing (implemented in the browser; AuthenticationServices'
  `performAutoFillAssistedRequests` and the `PendingGetCredentialRequest` of Android's Credential
  Manager are where the Apple and Android parts would go).
- The contract: `ferroui_base::platform::ICredentialImpl`, an optional feature of the platform
  implementation of a top level (`is_supported`, `create_passkey`, `get_passkey`, and with
  defaults `is_conditional_mediation_available` and `get_passkey_conditional`), created on first
  use, so hello world size and start-up do not change. A top level without it, or whose system has
  no passkey service, answers `NotSupported` (Linux has none).

The platform implementations are follow-ups in the platform crates: Android
(`androidx.credentials.CredentialManager`, `CreatePublicKeyCredentialRequest` and
`GetPublicKeyCredentialOption` with the JSON as is), iOS and macOS
(`ASAuthorizationPlatformPublicKeyCredentialProvider`, `ASAuthorizationController` with the window
as the presentation anchor), Windows (`WebAuthNAuthenticatorMakeCredential` and
`WebAuthNAuthenticatorGetAssertion` of `webauthn.h`), and the browser
(`navigator.credentials.create` and `get` with `PublicKeyCredential.parseCreationOptionsFromJSON`
and `parseRequestOptionsFromJSON`, and `toJSON` of the result), followed by a sign-in page in the
catalog against a local test relying party.

Tests: `i_credential_impl.rs` (the JSON the builders write, escaping, the required members, the
shape of results) and `credential_manager.rs` (a fake service on a mock top level: the options
reach it, a malformed answer is an error, invalid options never reach it, no service or an
unsupported one is `NotSupported`).

### Passkeys in the browser (#1821)

`ferroui_browser::BrowserCredentialImpl` is the `ICredentialImpl` of the browser top level,
created when `CredentialManager` asks for it. `is_supported` is `true` with WebAuthn
(`PublicKeyCredential`, `navigator.credentials`) in a secure context. `create_passkey` and
`get_passkey` hand the WebAuthn JSON to `Passkeys` of the script module
(`webapp/modules/ferroui/passkeys.ts`), which calls `navigator.credentials.create` or `get` with
`publicKey` options before it returns: a call from a click runs inside the user's activation, which
the browser requires. The options go through `PublicKeyCredential.parseCreationOptionsFromJSON` and
`parseRequestOptionsFromJSON` where the browser has them; elsewhere the page converts the
base64url members itself (`challenge`, `user.id`, the ids of `excludeCredentials` and
`allowCredentials`). The result is the credential's `toJSON()`, or the same
`RegistrationResponseJSON` / `AuthenticationResponseJSON` written by the page (with the transports,
the authenticator data, the public key and its algorithm of a registration, and the user handle of
an assertion). Rejections map by the name of their `DOMException`: `NotAllowedError` and
`AbortError` are `Cancelled` (the browser does not tell a dismissed prompt from a missing passkey),
`InvalidStateError` of a creation is `AlreadyRegistered`, `NotSupportedError` is `NotSupported`,
`SecurityError` (the relying party is not the page's), `TypeError` and `SyntaxError` are
`InvalidOptions`, the rest `Platform`.

Conditional mediation (`get_passkey_conditional`, passkeys offered in the autofill list of a
sign-in field) is built on the form mirror of the browser autofill (#1820, merged into this branch
for it):

- `Passkeys.getConditional` calls `navigator.credentials.get({ mediation: "conditional",
  publicKey, signal })` once `PublicKeyCredential.isConditionalMediationAvailable()` resolves to
  `true` (`NotSupportedError`, so `NotSupported`, otherwise). It needs no user activation.
- The browser lists passkeys only for an input whose `autocomplete` ends in `webauthn`: while the
  request waits, the sign-in fields of the autofill forms of the view carry that token (`username
  webauthn`, `email webauthn`, `current-password webauthn`), on their mirrors and on the hidden
  input element that stands for the focused field ("Autofill in the browser" above). The fields
  must take part in autofill (`Autofill.IsEnabled`, the default) and have the content type
  `UserName`, `Email` or `Password`.
- One request waits per view (`ConditionalMediation` in `browser_credential_impl.rs`, the service
  is one per view). Its `AbortController` is aborted, so the future resolves to `Cancelled`, when
  a new conditional request begins (the token stays), before `create_passkey` and `get_passkey`
  call the browser in the same call (the browser takes one request at a time, and the modal call
  keeps the user's activation), when the future is dropped before it settles, and when the view
  is disposed. When none waits any more the fields drop the token.
- `is_conditional_mediation_available` is `PublicKeyCredential.isConditionalMediationAvailable()`
  in a secure context, `false` where the browser lacks it.

A sign-in page starts the conditional request when it is shown and keeps a "sign in with a
passkey" button for the modal `get_passkey`; after a modal call that did not sign in, it starts
the conditional request again.

`BrowserCredentialImpl` and the feature arm of the top level are the `passkeys` feature of
`ferroui-browser`, off by default: an application that signs in with passkeys turns it on through
`ferroui/passkeys`. The passkeys in the autofill suggestions need the `autofill` feature too, which
makes the form mirror. Without `passkeys` `CredentialManager` answers `NotSupported` in the
browser.

Tests: `browser_credential_impl.rs` (the error mapping, the host without a page, the conditional
request: the token while it waits, a settle, a drop, a new request, a modal call and the
disposal), `browser_autofill_tests.rs` (the `webauthn` tokens, a form mirrored while a request
waits, the tokens changed in place, a sign-up form), `credential_manager.rs` (conditional mediation
through the service, the defaults of the contract), `webapp/tests/passkeys.test.mjs` (base64url,
the conversion of the options, the JSON of a credential without `toJSON`, the call before the
promise returns, the browser's JSON helpers, rejections, the secure context, the conditional call
with its signal, an abort before and after the browser is asked, no conditional mediation) and
`webapp/tests/autofill.test.mjs` (the `name` of a `webauthn` token, the mask keeps it). Checked
by hand in Chrome against a local test relying party (`localhost` is a secure context): create,
sign in with an allow list and a discoverable passkey, cancel, and an excluded credential; and the
conditional request: the passkey listed in the suggestions of the focused user name field, a
sign-in from there, a modal sign-in while it waits.

### Passkeys on Windows (#1821)

`Win32Credentials` (`src/Windows/FerroUI.Win32/win32_credentials.rs`) is the `ICredentialImpl` of a
Win32 window, made when the feature is asked for. It calls `WebAuthNAuthenticatorMakeCredential`
and `WebAuthNAuthenticatorGetAssertion` of `webauthn.h` with the window as the owner of the system's
dialog (Windows Hello, a security key, or a phone through hybrid transport). `webauthn.dll`
(Windows 10 1903 and later) is loaded from the system directory on the first passkey call, so
start-up does not load it; without it `is_supported` is `false`.

- **Options.** The WebAuthn JSON (or a `{"publicKey": ...}` wrapper) is read by a small reader in
  the module, so no JSON library is linked into Windows applications: the relying party, the user
  (an id of 1 to 64 bytes), the challenge (at least 16 bytes), `pubKeyCredParams` (ES256 and RS256
  when empty), `timeout`, the allow and exclude lists with their transports,
  `authenticatorSelection` (attachment, `residentKey` or `requireResidentKey`, user verification)
  and `attestation`. The request options must name `rpId`: an application has no origin to take it
  from. Options Windows cannot take fail with `InvalidOptions` before any dialog.
- **Client data.** The module writes `clientDataJSON` (`type`, the challenge, the origin
  `https://<rp id>`, `crossOrigin: false`) and hands its bytes to Windows, which hashes them with
  SHA-256. The relying party's server accepts that origin for the application.
- **Results.** `RegistrationResponseJSON` (`id`, `rawId`, `clientDataJSON`, `attestationObject`,
  `authenticatorData`, `transports`, `authenticatorAttachment` from the transport used) and
  `AuthenticationResponseJSON` (`clientDataJSON`, `authenticatorData`, `signature`, `userHandle`
  when the credential has one), base64url without padding.
- **Threads.** Both calls block until the user closes the dialog, so each runs on a thread of its
  own; the future completes on the UI thread. Dropping the future cancels the dialog with the
  cancellation id of the call (`WebAuthNCancelCurrentOperation`). The option structures are filled
  at the version the API of the system takes (`WebAuthNGetApiVersionNumber`: creation options 3 and
  assertion options 4 on API 1 and 2, 4 and 5 from API 3 with `bPreferResidentKey`).
- **Errors.** `NTE_USER_CANCELLED` and `ERROR_CANCELLED` are `Cancelled`, `NTE_EXISTS`
  `AlreadyRegistered`, `NTE_NOT_FOUND` `NoCredentials`, `NTE_NOT_SUPPORTED` `NotSupported`,
  `NTE_INVALID_PARAMETER` and `E_INVALIDARG` `InvalidOptions`; anything else is `Platform` with the
  name `WebAuthNGetErrorName` gives.

Tests (any host): the JSON reader, base64url, the reading of the builders' and of a server's
options, the options Windows cannot take, the client data, the option versions, the response JSON
and the errors. The Windows VM with Windows Hello checks a registration and a sign-in against a
local test relying party, cancelling the dialog, and an excluded credential.

`Win32Credentials` and the feature arm of the window are the `passkeys` feature of
`ferroui-win32`, off by default: an application that signs in with passkeys turns it on through
`ferroui-desktop/passkeys` (or `ferroui/passkeys`). Without it `CredentialManager` answers
`NotSupported` on Windows.
### Passkeys on iOS and macOS (#1821)

The `ICredentialImpl` of an iOS top level (`ferroui_ios::ios_credentials::IosCredentials`) and of a
macOS top level (`IFrnPasskeys` of the native library, `FrnPasskeys.mm`, behind
`mac_os_credentials.rs` of `ferroui-native`) use AuthenticationServices: an
`ASAuthorizationPlatformPublicKeyCredentialProvider` for the relying party (`rp.id` of the creation
options, `rpId` of the request options, which Apple requires), a registration request
(`challenge`, `user.name`, `user.id`, `user.displayName`, `authenticatorSelection.userVerification`,
`attestation`, and `excludeCredentials` on iOS 17.4 and macOS 14.4 where the request has
`excludedCredentials`) or an assertion request (`challenge`, `allowCredentials`,
`userVerification`), performed by an `ASAuthorizationController` whose presentation anchor is the
window of the top level. The system shows its own sheet; FerroUI draws nothing. Both are created
for each request of the feature, so an application that never asks links and starts nothing.

- **Results.** The credential is written as WebAuthn JSON with base64url members:
  `RegistrationResponseJSON` with `clientDataJSON`, `attestationObject` and `transports`
  (`hybrid`, `internal`); `AuthenticationResponseJSON` with `clientDataJSON`, `authenticatorData`,
  `signature` and `userHandle`; `authenticatorAttachment` where the system reports it (iOS 16.6,
  macOS 13.5). `authenticatorData`, `publicKey` and `publicKeyAlgorithm` of a registration are
  not written separately: AuthenticationServices gives only the attestation object, which holds
  them and which servers read.
- **Errors.** `ASAuthorizationErrorCanceled` is `Cancelled`, `NotHandled` is `NoCredentials`,
  `MatchedExcludedCredential` (iOS 18, macOS 15) is `AlreadyRegistered`; the others, among them
  the failure of an application without the associated domain, are `Platform` with the system's
  message. Options without the members Apple needs are `InvalidOptions`. Dropping the future
  cancels the controller (`cancel`, iOS 16 and macOS 13).
- **Application setup.** The application needs the associated domain `webcredentials:<rp id>` in
  its entitlements and the relying party an `apple-app-site-association` file listing the
  application; a macOS application must be signed with that entitlement.

The JSON is read and written in Rust on iOS (`webauthn_json.rs`, host-tested) and with
`NSJSONSerialization` in the native library on macOS, whose crate has no Objective-C bindings.

On iOS the Rust part (`IosCredentials` and the feature arm of the top level) is the `passkeys`
feature of `ferroui-ios`, on by default: an application built without it links none of it, and
`CredentialManager` answers `NotSupported` there.
On macOS all of it, the Rust part (`MacCredentials` and the feature arm of the top level) and the
Objective-C part (`FRN_PASSKEYS`: `FrnPasskeys.mm` and the `IFrnPasskeys` extension of the factory),
is the `passkeys` feature of `ferroui-native`, off by default: an application that signs in with
passkeys turns it on through `ferroui-desktop/passkeys` (or `ferroui/passkeys`). Without it
`CredentialManager` answers `NotSupported` on macOS. The native library carries the change as patch
`0020` of `native/FerroUI.Native/patches/`.
## Passkeys on Android (#1821)

`AndroidCredentials` (`src/Android/FerroUI.Android/platform/android_credentials.rs`, with
`CredentialHelper` of the Java layer) is the `ICredentialImpl` of a top level whose context is an
activity, created when `CredentialManager` asks for it:

- The credential manager of the system, `android.credentials.CredentialManager` (API 34 and later):
  `createCredential` with a `CreateCredentialRequest` and `getCredential` with a
  `GetCredentialRequest` of one `CredentialOption`, both of the public key credential type. The
  WebAuthn JSON goes to the providers as it is, in the bundle keys of that type
  (`androidx.credentials.BUNDLE_KEY_REQUEST_JSON` and its subtype), with the user of the creation
  options as the display information of the account chooser; the providers' registration and
  authentication response JSON come back as they are, and the credential id and the user handle
  are read from them.
- The system shows its own UI over the activity; the outcome arrives on the main thread
  (`NativeCallback`). Dropping the future before the outcome cancels the request
  (`CancellationSignal`), which closes the UI.
- Errors: a dismissed prompt and WebAuthn `NotAllowedError` are `Cancelled`, no matching passkey is
  `NoCredentials`, `InvalidStateError` (a credential of the exclude list exists) is
  `AlreadyRegistered`, `SecurityError` (the relying party is not associated with the application
  through Digital Asset Links) and the other DOM errors of malformed options are `InvalidOptions`,
  anything else `Platform` with the type and the message.
- Before API 34 the system has no credential manager. The Jetpack library that reaches back to older
  versions is an AndroidX dependency, which the Java layer does not take, so `is_supported` is
  `false` there and `CredentialManager` answers `NotSupported` (a `DEVIATIONS.md` row).
- The application's relying party needs a Digital Asset Links file that names the application's
  package and signing certificate, as for any Android passkey.
- The Rust part (the module and the feature arm of the top level) is the `passkeys` feature of
  `ferroui-android`, on by default: an application built with `default-features = false` and
  without it links none of it, and `CredentialManager` answers `NotSupported` there.

Tests: `android_credentials.rs` (the exception types and the provider DOM errors to
`CredentialError`, the results delivered by the callback). The emulator check (API 34 or later with
a Google account and a screen lock) creates a passkey and signs in with it against the local test
relying party, and cancels both prompts.
