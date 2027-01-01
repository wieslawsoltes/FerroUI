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

#### The back gesture core (#1824)

The contract is the existing system navigation of a top level, `ISystemNavigationManagerImpl`
(an optional feature of the platform implementation, so a top level without one runs none of
this). Beside `back_requested`, a platform with an interactive back gesture reports
`back_gesture_started`, `back_gesture_progressed` and `back_gesture_cancelled` with
`BackGestureEventArgs` (progress 0 to 1, the touch position in device-independent pixels of the
top level, the edge: `Left`, `Right` or `None`); `back_requested` is the completion. The top level
tells the platform whether it follows the gesture (`set_is_back_gesture_enabled`, from the inherited
attached property `SystemNavigationManager.IsBackGestureEnabled`), and the platform names its own
transition (`back_gesture_transition`: `Slide` for iOS, `ScaleAndSlide` for Android). The methods
of the gesture have defaults, so the existing platforms compile unchanged.

The top level raises the routed events `BackGestureStarted`, `BackGestureProgressed` and
`BackGestureCancelled` and then `BackRequested`. A system back the application leaves unhandled
goes to the navigation controls of the top level, which register themselves when they are
attached (nothing runs for a top level without them). A back from input on the desktop (Alt+Left,
BrowserBack, the back mouse button) raises `BackRequested` only and navigates nothing, as in WinUI,
where the application wires it to `Frame.GoBack`; the top level carries the origin of a request
(system navigation, keyboard, pointer) internally, since WinUI's arguments have only `Handled`.

- The target is the deepest `Frame` that can go back; a `NavigationView` with `IsBackEnabled`
  and a `BackRequested` handler around it (or alone) takes the back as a click of its back
  button. The request is then handled, so the platform does not close the app.
- While a gesture runs, the frame holds the page of its newest back entry below the current page
  (created by the page factory or taken from the cache, as `GoBack` would) and moves both with the
  composition facades `Translation`, `Scale` and `CenterPoint`, which the compositor draws on the
  GPU: `Slide` moves the page with the finger and the previous page in from 30 % behind,
  `ScaleAndSlide` shrinks the page to 90 % and moves it by a twentieth of the width less 8 dp.
- Completion goes back with the page shown below (no second page is created, the page's own
  navigation transition is not played), and the leaving page slides out on top of it; a
  cancellation, a cancelled `Navigating` or a handled `BackRequested` springs back. The release
  animates with the facades' transitions (250 ms) and the frame then resets the transforms and lets
  go of the extra page; without a compositor it ends at once.
- Cost. Back navigation is in use from the first navigation control attached to a top level
  (`Frame`, `NavigationView`), the first handler of a back gesture event of a top level, or
  `AppBuilder::with_back_navigation()`, which the Android and iOS platforms call because their
  system back reaches the application only through it. Its first use states the functions the top
  level calls (the default action of a system back, the connection of the gesture, the change of
  `IsBackGestureEnabled`), connects the top levels made before it, and makes the state of a top
  level on demand; the top level names nothing else of it. An application without navigation
  controls links none of it, and its system back raises `BackRequested` alone, as before. A back
  from input (the back keys, the back mouse button) raises `BackRequested` as before in either case.

Left for the platform issues: Android registers its `OnBackAnimationCallback` (#1825; it also
needs to know when nothing can go back, so the system shows back to home), iOS adds the edge pan
recognizer (#1827).

iOS (#1827). The view's system navigation (`IosSystemNavigationManager`) adds a
`UIScreenEdgePanGestureRecognizer` for the left and right edges when the top level first follows
the back gesture, and turns it off with `IsBackGestureEnabled="False"`. Its delegate's
`gestureRecognizerShouldBegin:` raises `BackGestureStarted` synchronously, so the swipe begins
only from the leading edge (left, or right in a right-to-left layout) and only when the start was
handled (a `Frame` that can go back, or the application). Otherwise the recognizer fails and the
touches stay with the content, so the edge is not taken from a page with nothing to go back to. The
progress is the translation toward the far edge over the width of the view; the release goes back
past half the width or when flung toward the far edge faster than 300 points per second (a
FerroUI choice; UIKit publishes no threshold), and springs back otherwise. The transition is
`Slide`. A recognized swipe cancels the touches it took from the content
(`cancelsTouchesInView`). `use_ios` puts back navigation in use from the start
(`AppBuilder::with_back_navigation`), so the swipe reaches an application that handles the back
gesture events without a navigation control.

#### Predictive back on Android (#1825)

The activity registers a back callback with the `OnBackInvokedDispatcher` of its window only while
the application takes a back, so otherwise the system plays its own back to home (or the
cross-activity animation). The top level tells the platform after each layout pass (a navigation
lays it out) whether it takes one: it has a `BackRequested` handler, or a navigation control that
follows the back of the platform can go back (`ISystemNavigationManagerImpl::needs_can_go_back`
and `set_can_go_back`, defaulted members that cost nothing on the other platforms). The rule
(`back_callback_kind`):

| API level | Started, application takes a back | Callback |
|---|---|---|
| below 33 | (any) | none; the back arrives through `onBackPressed` as before |
| 33 | yes | `OnBackInvokedCallback`: the completion only |
| 34 and later | yes, `IsBackGestureEnabled` `true` | `OnBackAnimationCallback`: `onBackStarted`, `onBackProgressed` and `onBackCancelled` become `BackGestureStarted`, `BackGestureProgressed` and `BackGestureCancelled` (the touch in device-independent pixels of the window, `EDGE_LEFT`, `EDGE_RIGHT`, `EDGE_NONE` for a button), `onBackInvoked` becomes `BackRequested` |
| 34 and later | yes, `IsBackGestureEnabled` `false` | `OnBackInvokedCallback` |
| any | no, or the activity is stopped | none: the system takes the back |

The transition is `ScaleAndSlide`. A back the application leaves unhandled although the callback
was registered still does the default action of the activity. The manifest that
`scripts/android/apk.sh` writes sets `android:enableOnBackInvokedCallback="true"`, which is the
default at target SDK 36, where `onBackPressed` is no longer called. Tests: the registration rule
(`i_android_navigation_service.rs`), the gesture and the reports (`android_system_navigation_manager.rs`),
the report after each layout (`frame_back_gesture_tests.rs`). As the callback is registered only
while the application takes a back, `use_android` puts back navigation in use from the start
(`AppBuilder::with_back_navigation`), so a `BackRequested` handler without a navigation control
still gets the system back.

### 3.3 Text size, contrast and motion settings from the os (#1828)

Users set a larger text size, bold text, higher contrast or reduced motion in the OS, and expect every app to follow. FerroUI draws its own text, so it has to read these settings and apply them itself. Windows says it directly: DirectWrite and custom frameworks do not get text scaling for free. Apple's guidance asks custom fonts to follow Dynamic Type and Bold Text; Android 14 scales text non-linearly up to 200 %.

- Default: FerroUI follows the OS text size, bold text, contrast and motion settings, and raises change events when they change.
- Option: `IsTextScaleFactorEnabled="False"` on a control (the WinUI property), and the application can override each setting.

1. #1829 Settings core: text scale factor, bold text, contrast and IsTextScaleFactorEnabled
1. #1830 Android: font scale curve, bold text, high contrast text and animator scale
1. #1831 iOS: Dynamic Type, bold text, increase contrast, reduce motion and transparency
1. #1832 Windows, macOS and Linux: text scaling, contrast, motion and scroll bar settings
1. #1833 Browser: prefers-reduced-motion, prefers-contrast and forced-colors

The core (#1829) is in place:

- **Contract.** `IPlatformAccessibilitySettings`, a trait of its own beside `IPlatformSettings`
  (whose vtable, created at start-up by every application, stays as it was: docs/binary-size.md,
  section 10, rule 10). A platform that reports the settings registers its settings object as this
  service too, and a consumer reaches it with `IPlatformAccessibilitySettings::current()`; a
  platform that registers none reports the defaults. It has `get_accessibility_values()`, one
  query that answers
  `PlatformAccessibilityValues` (the text scale factor, WinUI's `UISettings.TextScaleFactor`, 1;
  bold text; the contrast the platform reports, `PlatformContrast`: normal, more, forced colors;
  and the scroll bar setting below), and `text_scale(font_size)` (the size text is drawn with, a
  function so that Android's non-linear curve and iOS's curves per text style are exact; by
  default WinUI's curve `scaled_font_size`). A change of any of these values raises the existing
  `accessibility_settings_changed`, as motion and transparency do; each consumer reads the values
  again and acts only when what it follows changed. `contrast()` of `dyn IPlatformSettings` adds
  forced colors where a platform reports only a high contrast theme in its colour values. Reduced
  motion is the existing `animations_enabled`.
- **Controls.** `IsTextScaleFactorEnabled` (inherited, `true`) on `TextElement`, `TextBlock`,
  `RichTextBlock`, `Control` (`TemplatedControl`, so `TextBox` and the icons), `ContentPresenter`
  and `FontIconSource`. Where it is `true`, text is drawn at `text_scale(FontSize)` and, with bold
  text, one weight heavier. As in WinUI the glyph of `FontIcon` and `SymbolIcon` keeps its size.
  The property is registered on the first use of one of its accessors, and with the other
  properties of its classes where the build looks properties up by name
  (`TypeInfo::LOOKUP_BY_NAME`: the feature `type-tables` of `ferroui-base`, which the run-time
  XAML loader, hot reload, the designer, the tools, the behaviors and the declarative View API
  enable, or `compiler-metadata`, the markup compiler). Compiled markup and the declarative
  builders name its accessor, so `IsTextScaleFactorEnabled="False"` works everywhere without an
  xmlns prefix; a build without either feature finds it by name once it was used, as a type is
  found once it was used (docs/binary-size.md, section 4.34).
- **Enabling.** The iOS and Android platforms turn text scaling on for every application, as
  users of a phone expect; a desktop or browser application turns it on with one call,
  `with_text_scaling()` of the builder extension of its platform (`AppBuilderDesktopExtensions` of
  `ferroui-desktop`, which the `ferroui` prelude re-exports, or `BrowserAppBuilder` of
  `ferroui-browser`). The call does two things: it registers the accessibility settings of the
  platform (`IPlatformAccessibilitySettings`) once the platform is set up, which is
  `with_accessibility_settings()` of the same extension, a step only a crate that knows the
  backend can name, and it turns on the part of the controls
  (`AppBuilder::with_controls_text_scaling`, which knows no platform). An application that follows
  only the contrast and the scroll bar style of the system calls `with_accessibility_settings()`
  alone. Enabling states the two
  functions the common paths call (the subscription of a top level and the scaling of a size and
  a weight), and the top levels and the text elements reach text scaling only through them, so an
  application that does not call it links none of it, the platform's part included: hello world
  does not grow (docs/binary-size.md, section 10, rule 10). No Cargo feature is involved.
- **Changes.** With text scaling on, each top level reads the settings when it is made and, on
  `accessibility_settings_changed`, lays its text out again when the text scale factor or bold
  text changed; nothing re-creates the tree.
- **Cost.** At the normal size without bold text a text path loads one process-wide flag and does
  nothing else; no platform call, property read or allocation is added.
- **Override.** An application overrides a setting by registering its own
  `IPlatformAccessibilitySettings` (wrapping the platform's) before its windows are made.
- **Property changes.** A change of `IsTextScaleFactorEnabled` lays the text out again through
  class handlers of the text classes, so the change handlers of the text classes, which every
  application links, do not name the property. The first top level of a thread that follows the
  settings adds them for that thread: properties and their class handlers belong to a thread.
- **Later.** The platform readers (#1830 to #1833); `RichEditBox` documents keep the sizes of their
  character formats; contrast `More` is reported but no theme reacts to it yet.

Scroll bars (#1832, in the core). `PlatformAccessibilityValues::auto_hide_scroll_bars` (WinUI's
`UISettings.AutoHideScrollBars`, `true` by default), whose change raises
`accessibility_settings_changed` (WinUI's `AutoHideScrollBarsChanged`), reports whether the user wants scroll bars that hide while they are not used ("Always show
scrollbars" on Windows, "Show scroll bars" on macOS). While the platform asks for scroll bars that
are always shown, a `ScrollBar` that may hide stays expanded (`IsExpanded`) as with
`AllowAutoHide="False"`, which every theme draws as the full scroll bar, as WinUI's `ScrollViewer`
keeps its indicators expanded. The setting is read when the first scroll bar of the UI thread is
attached and kept in one thread-local flag, and the same first read subscribes to the change
event; a scroll bar that is attached keeps the root of its tree (the top level or the popup root)
in a short thread-local list, and a change expands or collapses the scroll bars of those trees
again. A scroll bar reads the flag when it is attached, on pointer enter and exit and at the end of
a thumb drag; nothing else is added. All of it lives with `ScrollBar`, and the top levels do not
name it, so an application without scroll bars links none of it. The platform parts report the
setting in `get_accessibility_values` of their `IPlatformAccessibilitySettings` and raise
`accessibility_settings_changed` when it changes; a platform that does not keeps the default, and
scroll bars hide as before. On the desktop and in the browser an application follows the setting
with `with_accessibility_settings()` of the builder extension of its platform (or
`with_text_scaling()`, which includes it), which registers those settings; Android and iOS register
theirs for every application.

#### Browser settings (#1833)

`BrowserPlatformSettings` reads the media queries of the page (`dom.ts`, `getDarkMode`):

- **Contrast.** `forced-colors: active` is `PlatformContrast::ForcedColors` and the high contrast
  of the theme (its high contrast dictionary), with the CSS system colours of the page (#560);
  `prefers-contrast: more` without forced colours is `PlatformContrast::More` and keeps the
  colours. Before, more contrast also chose the high contrast of the theme.
- **Motion.** `prefers-reduced-motion: reduce` turns `animations_enabled` off; it is read for each
  animation, so a change applies to the next one.
- **Changes.** The page listens to the change events of the four queries: a change of the colour
  scheme or of forced colours raises `color_values_changed`; a change of the contrast or of
  reduced motion raises `accessibility_settings_changed`.
- **Text size.** A browser has no text scale setting for a page (its zoom changes the device pixel
  ratio, which the view follows already); `text_scale_factor` stays 1.
- **Registration.** The `IPlatformAccessibilitySettings` of `BrowserPlatformSettings` (the
  contrast it reports) is registered by `with_accessibility_settings()` of `BrowserAppBuilder`
  (which `with_text_scaling()` includes) once the platform is set up; nothing else names it, so an
  application that makes neither call links none of it and the page reports the default values. Forced colours reach the theme through the
  colour values, and reduced motion is reported, either way.

Linux (#1832), through the settings portal the backend already reads (`DBusPlatformSettings`,
namespace `org.freedesktop.appearance`):

- **Motion.** `reduced-motion` (1 is reduced) is `animations_enabled`, read at start and on
  `SettingChanged`.
- **Contrast.** `contrast` (1 is higher contrast) was already the contrast preference of the colour
  values (#560); `contrast()` reports it as forced colours. A change of either now also raises
  `accessibility_settings_changed`, as does a first read that differs from the defaults.
- **Accent colour.** `accent-color`, as before.
- **Text size and scroll bars.** Not in the portal namespace. GNOME folds `text-scaling-factor`
  into `Xft.dpi`, which the X11 backend can take as its scaling; reading it again could scale text
  twice. The scroll bar setting stays the default (scroll bars hide).
- **Cost.** One more read in the task that reads the colour values at start; no new connection.
Windows (#1832):

- **Text size.** `UISettings.TextScaleFactor` (`IUISettings2`, 1 to 2.25), the `text_scale_factor`
  of `get_accessibility_values`, read on first use and kept; `TextScaleFactorChanged` is
  registered then. Text follows WinUI's curve, the default of
  `text_scale`, in an application that turns text scaling on (`with_text_scaling()` of the desktop builder extension;
  WinUI always follows it, FerroUI leaves the choice to a desktop application for binary size).
- **Scroll bars.** `UISettings.AutoHideScrollBars` (`IUISettings5`) is the core's
  `auto_hide_scroll_bars` of `get_accessibility_values`, read on first use and kept; its change
  raises `accessibility_settings_changed`. With "Always show scrollbars" the scroll bars stay expanded (the
  core's scroll bar setting above). Before Windows 10 version 1903 there is no `IUISettings5`:
  scroll bars hide.
- **Events.** The system raises the `UISettings` events on a thread of its own; their handlers post
  the change to the dispatcher of the UI thread, which reads the setting again and raises
  `accessibility_settings_changed` only when it changed. The message window of the platform has
  nothing for them.
- **Motion and contrast.** `AnimationsEnabled` is read for each animation as before, and
  `SPI_SETCLIENTAREAANIMATION` now raises `accessibility_settings_changed`. High contrast is the
  contrast theme reading of #560, reported by `contrast()` as forced colors.
- **Cost.** Nothing at start-up: with text scaling on, the factor is read when the first window
  is made (one `UISettings` activation, which also registers the events); the scroll bar setting
  is read when the first scroll bar is attached. An application without text scaling and without
  scroll bars reads neither and registers no event.
- **Registration.** The text size and the scroll bar setting are the
  `IPlatformAccessibilitySettings` of `Win32PlatformSettings`, which
  `ferroui_win32::register_accessibility_settings` registers once the platform is set up;
  `with_accessibility_settings()` of the builder extension of `ferroui-desktop` (in the `ferroui`
  prelude) calls it, `with_text_scaling()` includes that call, and nothing else names the
  accessibility settings or the `UISettings` events, so an application that makes neither call
  links none of it and reports the default values.
  Motion and the contrast theme are reported either way.

macOS (#1832). macOS has no system text size for applications (no Dynamic Type) and no bold
text setting, so the text scale factor stays 1. Motion and transparency stay members of the
platform settings (`NativePlatformSettings`); the contrast and the scroller style are the
`IPlatformAccessibilitySettings` of `MacAccessibilitySettings` (`mac_os_accessibility_settings.rs`),
over the platform settings, whose members it forwards:

| Setting | macOS | FerroUI |
|---|---|---|
| Reduce motion | `accessibilityDisplayShouldReduceMotion` (`IFrnAccessibilitySettings`) | `animations_enabled` `false` |
| Reduce transparency | `accessibilityDisplayShouldReduceTransparency` (`IFrnAccessibilitySettings`) | `transparency_enabled` `false` |
| Increase contrast | `NSWorkspace.accessibilityDisplayShouldIncreaseContrast` | `contrast` `More`; the colour values keep the high contrast preference and system colours of #560 |
| A high contrast appearance of the application | `NSAppearanceNameAccessibilityHighContrast*` | `contrast` `ForcedColors` |
| Show scroll bars | `NSScroller.preferredScrollerStyle`: overlay or legacy | `auto_hide_scroll_bars` `true` for overlay, `false` for legacy |

The first four change with `NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification`, which
the native accessibility observer of the platform settings follows, so each raises
`accessibility_settings_changed` (and `color_values_changed` when the colours change). The
scroller style changes with `NSPreferredScrollerStyleDidChangeNotification`, which macOS also posts
when "Automatically based on mouse or trackpad" switches with the devices connected:
`MacAccessibilitySettings` observes it and raises its own `accessibility_settings_changed`.

The contrast and the scroller style are read from AppKit through the Objective-C runtime, so the
native library, which every application links whole, carries nothing for them.
`ferroui_native::register_accessibility_settings` registers the service once the platform is set
up; `with_accessibility_settings()` of the builder extension of `ferroui-desktop` (in the
`ferroui` prelude) calls it, and `with_text_scaling()` includes that call. Nothing else names it,
so an application that makes neither call links none of it and reports the default values (forced colours from a high contrast appearance still reach the
theme through the colour values).

iOS (#1831). `PlatformSettings` of `ferroui-ios` reads the preferred content size category of the
application and scales text on the curve of the iOS text styles: the sizes of caption 2, caption 1,
footnote, subheadline, callout, body, title 3, title 2, title 1 and large title at the default
category (11 to 34 points) and at the user's (`UIFontMetrics.scaledValue(for:compatibleWith:)`),
joined by straight lines, so FerroUI's 14-pixel body text scales between footnote and
subheadline and large text as the titles do. `text_scale_factor` (of `get_accessibility_values`)
is the scale of the body style.
At the default category (`Large`) no curve is made and text keeps its size. The curve is read
when first asked for and again on `UIContentSizeCategory.didChangeNotification`, which raises
`accessibility_settings_changed` when it changed. Bold text (`isBoldTextEnabled`, its notification
raises `accessibility_settings_changed` when it changed), reduce motion (`animations_enabled`), reduce transparency
(`transparency_enabled`) and increase contrast (the contrast `More`; iOS has no forced colours) are
read from UIAccessibility when asked; their notifications raise `accessibility_settings_changed`.
`use_ios()` turns text scaling on (`AppBuilder::with_controls_text_scaling`), so every iOS application
follows Dynamic Type and Bold Text.

Android (#1830). `AndroidPlatformSettings` reads the font scale and the font weight adjustment of
the configuration, the high contrast text and whether animators play, at start and again when the
configuration changes (the existing receiver) or the high contrast text or the animator duration
scale changes (a `HighContrastTextStateChangeListener` from API 36, content observers of the
settings below and for the animator scale). The values of `get_accessibility_values` and the
members:

| Value or member | Android |
|---|---|
| `text_scale_factor` | `Configuration.fontScale` (0.85 to 2 in the system settings) |
| `text_scale(size)` | below API 34 the size times the font scale; from API 34 `TypedValue.applyDimension(COMPLEX_UNIT_SP, size, metrics) / density`, the non-linear curve, one JNI call per size, kept until the font scale changes (at most 256 sizes) |
| `bold_text_enabled` | `Configuration.fontWeightAdjustment` positive (API 31) |
| `contrast` | `More` while the high contrast text is on (`AccessibilityManager.isHighContrastTextEnabled` from API 36, the secure setting below); Android has no forced colours |
| `animations_enabled` | `ValueAnimator.areAnimatorsEnabled()`: false with "remove animations" (an animator duration scale of 0) |

A font scale, weight, contrast or animator change raises `accessibility_settings_changed`. `use_android()` turns text scaling on
(`AppBuilder::with_controls_text_scaling`), so every Android application follows the font scale and the
font weight adjustment. Tests: `android_platform_settings.rs` (the linear and the non-linear
curve, the cache and its bound, the events).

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
#### Haptics in the browser (#1838)

The browser top level answers `IPlatformFeedback` with `BrowserPlatformFeedback`
(`src/Browser/FerroUI.Browser/browser_platform_feedback.rs`, `webapp/modules/ferroui/feedback.ts`),
made when a control plays a feedback; it keeps nothing.

- **Moments.** Only the strong moments vibrate, each with one short pattern: `LongPress` (the
  hold) 25 ms, `Confirm` 15 ms, `Reject` 20, 60 and 20 ms, `ThresholdReached` 12 ms, for a haptic
  or automatic feedback type. Clicks, toggles, selection ticks, alignment and text handle moves
  vibrate never: they repeat while a finger moves, and a vibration motor is too coarse for them.
- **Support.** `navigator.vibrate`, feature-detected: Chromium on Android vibrates; Safari has no
  `vibrate` and desktop Firefox removed it, so the feedback performs nothing and answers `false`.
  The browser accepts a vibration only after the user has interacted with the page; where the
  page tells (`navigator.userActivation.hasBeenActive`), nothing is asked before.
- **Option.** `HapticFeedback.IsEnabled="False"` turns it off as on every platform.
- **Feature.** `BrowserPlatformFeedback`, its helper and the feature arm of the top level are the
  `haptics` feature of `ferroui-browser`, off by default: an application turns it on through
  `ferroui/haptics`. Without it the controls play no haptic feedback in the browser.

macOS (#1837). The top level of the macOS backend answers `IPlatformFeedback` with
`MacPlatformFeedback` (`src/FerroUI.Native/mac_os_platform_feedback.rs`), made at the first
request, which plays the patterns of the default performer of `NSHapticFeedbackManager` through
the optional native interface `IFrnHapticFeedback` of the top level (`TopLevelImpl.mm`, patch
`0011`): `SelectionChanged` and `Alignment` play `alignment`, `LevelChanged` plays `levelChange`,
at the default performance time. macOS has no click sound, and the kinds of a phone (`Click`,
`LongPress`, `ToggleOn`, `ToggleOff`, `Confirm`, `Reject`, `ThresholdReached`,
`TextHandleMove`) perform nothing and answer `false`. The system plays a pattern only on a Force
Touch trackpad that the user is touching. All of it, the Rust part (`MacPlatformFeedback` and the
feature arm of the top level) and the Objective-C part (`FRN_HAPTICS`: `IFrnHapticFeedback` and
`PerformHapticFeedback` of the top level), is the `haptics` feature of `ferroui-native`, off by
default: an application turns it on through `ferroui-desktop/haptics` (or `ferroui/haptics`).
Without it the controls of a macOS application play no haptic feedback.

iOS (#1837). `IosPlatformFeedback` keeps one UIKit generator per kind, created the first time the
kind plays (nothing at start-up), from the view on iOS 17.5 and later
(`feedbackGeneratorForView:`) and from the application before:

| Kind | Generator |
|---|---|
| `SelectionChanged`, `LevelChanged`, `TextHandleMove` | `UISelectionFeedbackGenerator.selectionChanged` |
| `Click`, `ToggleOn`, `ToggleOff` | `UIImpactFeedbackGenerator` light |
| `LongPress` (`Hold`), `ThresholdReached` | `UIImpactFeedbackGenerator` medium |
| `Alignment` | `UIImpactFeedbackGenerator` rigid |
| `Confirm`, `Reject` | `UINotificationFeedbackGenerator` success, error |

`touchesBegan:withEvent:` of the view calls `prepare()` on the generators that exist, so the
feedback of the interaction that begins plays without the start-up latency of the Taptic Engine.
The sound of a click (`FeedbackType` `Sound` or `Auto`) stays the system click sound. The user's
System Haptics setting is honoured by UIKit; the simulator plays no haptics.
Android (#1836). `AndroidPlatformFeedback` maps each kind to the `HapticFeedbackConstants` constant
that fits it on the API level of the device and performs it with one
`View.performHapticFeedback(int)` call on the view of the top level (no `VIBRATE` permission; the
platform plays nothing where the user turned touch feedback off). The constants added in API 30
(`CONFIRM`, `REJECT`) and API 34 (`TOGGLE_ON`, `TOGGLE_OFF`, `GESTURE_THRESHOLD_ACTIVATE`,
`SEGMENT_TICK`, `SEGMENT_FREQUENT_TICK`) fall back to an older one that feels alike:

| Kind | API 34 and later | API 30 to 33 | API 26 to 29 |
|---|---|---|---|
| `Click` | `CONTEXT_CLICK` | `CONTEXT_CLICK` | `CONTEXT_CLICK` |
| `LongPress` | `LONG_PRESS` | `LONG_PRESS` | `LONG_PRESS` |
| `SelectionChanged` | `SEGMENT_FREQUENT_TICK` | `CLOCK_TICK` | `CLOCK_TICK` |
| `ToggleOn` | `TOGGLE_ON` | `CONTEXT_CLICK` | `CONTEXT_CLICK` |
| `ToggleOff` | `TOGGLE_OFF` | `CLOCK_TICK` | `CLOCK_TICK` |
| `Confirm` | `CONFIRM` | `CONFIRM` | `VIRTUAL_KEY` |
| `Reject` | `REJECT` | `REJECT` | `LONG_PRESS` |
| `ThresholdReached` | `GESTURE_THRESHOLD_ACTIVATE` | `LONG_PRESS` | `LONG_PRESS` |
| `Alignment`, `LevelChanged` | `SEGMENT_TICK` | `CONTEXT_CLICK` | `CONTEXT_CLICK` |
| `TextHandleMove` | `TEXT_HANDLE_MOVE` | `TEXT_HANDLE_MOVE` | `TEXT_HANDLE_MOVE` from 27, none on 26 |

The sound of a click (`FeedbackType` `Auto` or `Sound`) is `View.playSoundEffect(SoundEffectConstants.CLICK)`,
which follows the touch sounds setting as the buttons of the platform do; the other kinds have no
sound. The answer of `perform` is the answer of `performHapticFeedback`. Tests: the mapping table
for every kind and API level in `android_platform_feedback.rs`.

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

#### Share core (#1846)

`DataTransferManager::for_top_level(top_level)` is the manager of a top level, created on first use and kept on the top level. `show_share_ui(ShareUIOptions)` raises `DataRequested`, whose handlers fill the `DataPackage` of the `DataRequest` (title, description, text, web and application links, a bitmap, storage items of the storage API, values of any clipboard format) or fail it with `fail_with_display_text`; a handler that needs time takes a `DataRequestDeferral`. The package then goes to `IShareImpl::show_share_ui`, an optional feature of the platform implementation of the top level, with the options (the anchor in device-independent pixels of the top level, `ShareUIOptions::selection_rect`, from `DataTransferManager::selection_rect_of(element)`, and the theme). The result is a future: shared (with the target where the platform tells), cancelled, or an error (`NotSupported`, `NoData`, `Failed`, `Platform`).

- Without a deferral the platform is asked within the call to `show_share_ui`, inside the user's gesture; the browser part (#1848) relies on it, and a deferral there loses the gesture.
- `DataPackage` keeps its values in a `DataTransferItem` under the clipboard's formats, so the platform parts reuse the clipboard conversions, and `to_data_transfer` puts the same package on the clipboard. `encoded_bitmap` reads and encodes the bitmap once (PNG) for the platforms that share an image as bytes or a file.
- Nothing runs at start-up: the manager is created by `for_top_level`, the platform feature is looked up when the share UI is asked for, and `DataRequested` is not raised where there is no share UI. `DataTransferManager` is in the default XML namespace.
- Differences from WinUI: docs/porting/DEVIATIONS.md, section Input (#1846).
- Linking: each platform part is the `share` feature of its backend crate. A feature arm of the top
  level that makes the share UI names all of its code, so without the feature an application links
  none of it, and `is_supported` is `false`. On by default on Android and iOS, as users of a phone
  expect the share sheet; opt-in on the desktop and in the browser (`ferroui-desktop/share`,
  `ferroui-browser/share`), as the native text menu of the desktop, so that hello world does not
  grow (docs/binary-size.md, section 10, rule 10).

#### Share in the browser (#1848)

The browser top level answers `IShareImpl` with `BrowserShare`
(`src/Browser/FerroUI.Browser/browser_share.rs`, `webapp/modules/ferroui/share.ts`), made when
the application shares; it keeps nothing.

- **Data.** `navigator.share` gets the package's title, its text (or else its description), its
  web link (or else its application link, or else the web link of its content source) and as
  files its bitmap (encoded as PNG, `image.png`) and its storage items that are files of the page
  (read with `getFile` first). Files the browser cannot share (`navigator.canShare({ files })`)
  are left out; a share left with nothing fails.
- **Gesture.** The browser shares only in a secure context and within the transient activation
  of a user gesture. `DataTransferManager::show_share_ui` asks the platform within its call, so a
  share started in a click or key handler is asked within that event; the activation is read
  through the element bridge (`BrowserElementBridge::has_user_activation`: the page's
  `navigator.userActivation`, or the pointer or key event being dispatched where the page cannot
  tell). Without it the browser is not asked and the share fails with `ShareError::Platform`; a
  `DataRequestDeferral` loses the gesture.
- **Result.** A fulfilled promise is `Shared` (the browser does not tell the target), an
  `AbortError` (the user closed the sheet) `Cancelled`, anything else `ShareError::Platform`.
- **Support.** `is_supported` is `navigator.share` in a secure context: Chrome and Edge on
  Android, Windows and ChromeOS, Safari on iOS, iPadOS and macOS; not desktop Firefox.
- **Linking.** The Rust part is the `share` feature of `ferroui-browser` (or `ferroui/share`), off
  by default, so a module that does not share carries none of it; without it `is_supported` is
  `false`. The script helper stays in `ferroui.js`.

#### Share on Windows and Linux (#1848)

- **Windows.** Each window answers `IShareImpl` (`win32_share.rs`), made when it is asked for:
  `IDataTransferManagerInterop::GetForWindow` and `ShowShareUIForWindow`. The package is turned into
  values of the Windows Runtime on the UI thread first (title, description, application name, text,
  web and application links, the bitmap as a PNG stream, files as `StorageFile`), so `DataRequested`,
  on whatever thread the system raises it, only fills the system's package. A title is always given,
  since the share UI of Windows shows nothing without one. `ShareCompleted` resolves to shared with
  the target's application user model ID; `ShareCanceled` (Windows 10 version 2004 and later), or
  before it the destruction of the package, to cancelled. The desktop interop takes no anchor and no
  theme, so `ShareUIOptions` is not used; folders are not shared. `is_supported` is `true` where
  `DataTransferManager` and its interop interface are present. It is the `share` feature of
  `ferroui-win32`, off by default; an application that shares turns it on through
  `ferroui-desktop/share`.
- **Linux.** There is no share portal: the X11 and Wayland top levels have no `IShareImpl`, so
  `DataTransferManager::is_supported` is `false` and `show_share_ui` fails with `NotSupported`
  without raising `DataRequested`. An application offers its own targets there (the Email portal is
  reached through the launcher).

#### macOS (#1848)

The top level of the macOS backend answers `IShareImpl` with `MacShare`
(`src/FerroUI.Native/mac_os_share.rs`), made at the first share. It shows the sharing service
picker (`NSSharingServicePicker`, `showRelativeToRect:ofView:preferredEdge:`) at
`ShareUIOptions::selection_rect`, or at the top of the view without one, through the optional
native interface `IFrnSharePicker` of the top level (`FrnSharePicker.mm`, patch `0017`). The items
are the text of the package as a string, its web and application links as URLs, its storage items
of the local file system as file URLs and its bitmap as an image (`encoded_bitmap`, PNG); a package
with none of them fails with `NoData`. The title of the package is the subject of the services
that take one (mail). The share resolves `Shared` with the title of the service when the user
chooses one (the end of the share for the framework, as not every service reports when it is
done), `Cancelled` when the picker closes without one; a new share cancels an open one. The picker
follows the appearance of the window; the theme of the options is not used. All of it, the Rust part
and the Objective-C part (`FRN_SHARE`: the picker class, the interface of the top level and its
methods), is the `share` feature of `ferroui-native`, off by default: an application that shares
turns it on through `ferroui-desktop/share` (or `ferroui/share`).

#### iOS (#1847)

`IosShare` (`ferroui-ios`, `ios_share.rs`) is created the first time the share UI is asked for. It
shows a `UIActivityViewController` with the activity items of the package: the text (a string), the
web link and the application link (URLs), the bitmap as a `UIImage` of `encoded_bitmap` (so the
targets get a picture, with no temporary file), and the storage items as their URLs (the files and
folders of the iOS storage provider, or their `file:` paths). The sheet is presented from the top of
the presented controllers of the view's window; on the iPad it is a popover whose source rectangle
is `ShareUIOptions::selection_rect`, or the middle of the view without one. `ShareUITheme` sets
the controller's interface style. `completionWithItemsHandler` resolves the share: `Shared` with
the activity type as the target, `Cancelled`, or `ShareError::Platform` with the error's
description; a sheet released without calling it is a cancellation. A package without any of these
items is `NoData`. The `share` feature of `ferroui-ios` (on by default) compiles it. Tests: the
items of a package and the result mapping.

#### Android (#1847)

`AndroidShare`, created by the top level of an activity on first use, shows the Sharesheet:
`ACTION_SEND` (one stream or none) or `ACTION_SEND_MULTIPLE` through `Intent.createChooser`
(`org.ferroui.android.FerroShare`).

| DataPackage | Intent |
|---|---|
| text, web link, application link | `EXTRA_TEXT`, one per line (a link the text holds is not repeated) |
| `Properties.Title` | `EXTRA_SUBJECT` and `EXTRA_TITLE` (the title of the preview) |
| bitmap | a PNG file in the share folder of the cache, as a content URI of `FerroShareProvider` |
| storage items | `file:` items copied to the share folder and handed over as content URIs; `content:` items as they are; folders left out |

Streams get `FLAG_GRANT_READ_URI_PERMISSION` and a `ClipData` with their URIs, which gives the
Sharesheet its preview. The type is the type of the streams (`text/plain` for text only, the
common major type, else `*/*`). The chooser reports the chosen target through its
`IntentSender` (`ShareResult::Shared` with `package/activity`); when the chooser closes without
one, the share is `Cancelled`. A new share cancels the running one and removes the files of the
earlier shares; the files of the last share stay until the next one, since a target may read them
after the Sharesheet closed. `FerroShareProvider` (read only, not exported, files directly in the
share folder only) is declared by the manifest of `scripts/android/apk.sh`; an application with
its own manifest declares it the same way. The theme of `ShareUIOptions` is not applied: the
Sharesheet follows the system. The `share` feature of `ferroui-android` (on by default) compiles
the Rust part. Tests: `android_share.rs`.

### 3.7 Native pickers and dropdowns on mobile (#1851)

On a phone users expect the system date and time pickers, the system color picker with their saved colors, and the system menu or wheel for a dropdown. These are the platform's own dialogs and menus, each a separate surface, so FerroUI keeps drawing everything else. The pickers are also correctly localized and accessible by construction.

- Default: On Android and iOS, `DatePicker`, `TimePicker`, `CalendarDatePicker`, `ColorPicker` flyouts and `ComboBox` open the platform's picker or menu; on macOS the color and font panels are an option; in the browser the input element pickers are used on phones.
- Option: `PlatformPicker.UseSystemPicker` (attached, inherited; default `true` on Android and iOS, `false` elsewhere) on a control, a page, a window or in an application style; the framework's drawn flyouts stay the fallback.

1. #1852 Pickers core: the platform picker contract and the picker controls
1. #1853 Android: DatePickerDialog, TimePickerDialog and PopupMenu for ComboBox
1. #1854 iOS: UIDatePicker, UIColorPickerViewController, UIFontPickerViewController and pop-up menus
1. #1855 macOS color and font panels, and the browser's input pickers

#### The core (#1852)

- **Contract.** `IPlatformPickerImpl` (`ferroui_base::platform`), an optional feature of the
  platform implementation of a top level: `is_supported(kind)` and `is_default(kind)` for the kinds
  of `PlatformPickerKind` (`Date`, `Time`, `Color`, `Font`, `Item`), then `pick_date`,
  `pick_time`, `pick_color`, `pick_font` and `pick_item`, `dismiss` and `is_open`. A request
  carries the anchor (the control, in device-independent pixels of the top level), the current
  value and its constraints: the date range, the first day of the week, the calendar identifier
  and the culture (`DatePickRequest`); the 12- or 24-hour clock and the minute increment
  (`TimePickRequest`); whether alpha can change (`ColorPickRequest`); the family and size
  (`FontPickRequest`); the items with their enabled state, the selected index and a title
  (`ItemPickRequest`). A `pick_*` returns whether the picker is shown; `false` drops the request
  and the control opens its drawn flyout. The `completed` of a shown picker runs once, on the UI
  thread, with the value or `None` when dismissed.
- **Choice.** `PlatformPicker.UseSystemPicker` (`Option<bool>`, attached, inherited). `None`, the
  default, lets the platform decide through `is_default`: Android and iOS say `true`, macOS says
  `false` for its color and font panels. `PlatformPicker::get_system_picker(element, kind)` gives
  an application the pickers for its own use, as the font picker, which no control uses.
- **Controls.** `DatePicker` and `TimePicker` (the flyout button), `CalendarDatePicker` (the
  drop-down button and Alt+Down), `ComboBox` when not editable (click, F4, Alt+Up or Down, Enter
  and Space), a `DropDownButton` or `SplitButton` whose `MenuFlyout` holds radio items of one group
  (the picked item is checked and clicked), and a `ColorView` in the `Flyout` of a
  `DropDownButton` or `SplitButton` or the flyout of a `ColorPicker`. The check sits in
  `DropDownButton::open_flyout` and `SplitButton::open_flyout`, so plain `Button`, `Flyout`,
  `MenuFlyout` (used by `TextBox` spell-check context menus), and applications without drop-down
  or split buttons link no picker code; a drawn picker class makes itself known with
  `PlatformPicker::register_flyout_content` from its class initialisation.
- **Stays drawn.** A `DatePicker` that hides the day, month or year; a `TimePicker` with seconds;
  a `CalendarDatePicker` with blackout dates; an editable `ComboBox` or one whose items only a
  template can present; a `MenuFlyout` with other items; and any control with
  `UseSystemPicker="False"`. Setting `IsDropDownOpen` in code opens the drawn popup.
- **Events.** `ComboBox.DropDownOpened` and `DropDownClosed`, and `CalendarDatePicker.CalendarOpened`
  and `CalendarClosed`, are raised for the picker of the platform as for the drawn popup.
- **Linking.** Each platform part is the `system-pickers` feature of its backend crate. A feature
  arm of the top level that makes the pickers names all of their code, so without the feature an
  application links none of it, and the controls show their drawn flyouts. On by default on
  Android and iOS, where the system pickers are the default; opt-in on macOS (where the panels are
  an option anyway) and in the browser (`ferroui-desktop/system-pickers`,
  `ferroui-browser/system-pickers`), as the native text menu of the desktop, so that hello world
  does not grow (docs/binary-size.md, section 10, rule 10).
- **Tests.** `src/FerroUI.Controls/platform_picker_tests.rs`, against a fake platform.

#### The browser's input pickers (#1855)

The browser top level answers `IPlatformPickerImpl` with `BrowserPlatformPicker`
(`src/Browser/FerroUI.Browser/browser_platform_picker.rs`, `webapp/modules/ferroui/pickers.ts`),
made when a control first asks for a picker.

- **Elements.** A date, a time and a color are picked with the picker of an
  `<input type=date|time|color>`, an item with a `<select>`: on a phone the system's own picker
  (the wheels of iOS, the dialogs of Android), on a desktop the browser's. The element is an
  element of the element bridge held over the anchor of the request
  (`BrowserElementBridge::acquire_at`, added to the bridge for features that know a rectangle
  rather than a control, with `BrowserElement::move_to`).
- **Values.** The date as `yyyy-mm-dd` with `min` and `max` from the date range; the time as
  `hh:mm` with `step` from the minute increment (the 12- or 24-hour display is the browser's);
  the color as `#rrggbb`, the alpha of the request kept; the enabled items as the options of the
  `<select>` (their index as the value, the title as its `aria-label`), the selected one chosen.
- **Gesture.** `showPicker()` runs within the pointer or key event that opened the control; where
  the browser has no `showPicker()` for the element (or the event gave no activation) the element
  is armed and the picker opens with the next press over the control.
- **End.** The `change` of the element completes the request with its value; a press elsewhere in
  the view, `dismiss`, a newer picker or a `cancel` of the element complete it with `None`. A
  picker closed without a change ends with the next press in the view.
- **Default.** `is_default` is `true` where the primary pointer is coarse (`(pointer: coarse)`, a
  phone or a tablet), asked once, and `false` on desktops; `PlatformPicker.UseSystemPicker`
  chooses otherwise. There is no font picker in a browser (`is_supported(Font)` is `false`).
- **Linking.** The Rust part is the `system-pickers` feature of `ferroui-browser` (or
  `ferroui/system-pickers`), off by default, so a module without it carries none of the pickers
  and the controls show their drawn flyouts. The script helper stays in `ferroui.js`.

#### macOS (#1855)

The top level of the macOS backend answers `IPlatformPickerImpl` with `MacPlatformPickers`
(`src/FerroUI.Native/mac_os_platform_pickers.rs`), made at the first request, for `Color` and
`Font` only, and `is_default` is `false` for both: the macOS theme draws pickers that look like
the system's, so a control opens the shared `NSColorPanel` only with
`PlatformPicker.UseSystemPicker="True"`, and an application opens the font panel with
`PlatformPicker::get_system_picker(element, PlatformPickerKind::Font)`. Through the optional
native interface `IFrnPickerPanels` of the top level (`FrnPickerPanels.mm`, patch `0015`):

- **Color.** The panel shows the color of the request (sRGB) and its alpha slider when alpha can
  change; it reports continuous changes to its target. When the user closes it, `completed` gets
  the last color, or `None` when nothing was changed.
- **Font.** The font manager selects the family and size of the request (the system font when the
  family is unknown, the system size when none is given) and opens the font panel, which sends
  `changeFont:` to the target of the font manager. When the user closes it, `completed` gets the
  family and the size of the last font (points are device-independent pixels on macOS), or `None`.
- **One at a time.** The panels belong to the application: a picker that opens a panel dismisses
  the one before (it gets its last value), and `dismiss` closes the panel and completes with
  `None`. The panels position themselves; the anchor is not used.
- **Linking.** All of it, the Rust part and the Objective-C part (`FRN_SYSTEM_PICKERS`: the panels
  class, the interface of the top level and its methods), is the `system-pickers` feature of
  `ferroui-native`, off by default: an application that uses the panels turns it on through
  `ferroui-desktop/system-pickers` (or `ferroui/system-pickers`). Without it the top level has no
  pickers and `get_system_picker` gives `None`.

#### iOS (#1854)

`IosPlatformPicker` (`ferroui-ios`, `ios_platform_picker.rs`) is created the first time a control
asks the top level for its pickers, and is the default for every kind:

| Kind | Picker | Presentation | Result |
|---|---|---|---|
| `Date` | `UIDatePicker`, `.date`, `.inline` | popover at the control, also on the iPhone | a tap on a day picks it and closes |
| `Time` | `UIDatePicker`, `.time`, `.wheels` | popover, also on the iPhone | the time shown when it closes |
| `Color` | `UIColorPickerViewController` (`supportsAlpha` from the request) | popover on the iPad, sheet on the iPhone | the color shown when it closes |
| `Font` | `UIFontPickerViewController` | popover on the iPad, sheet on the iPhone | a tap on a family picks it (with the requested size) |
| `Item` | `UIPickerView` wheel | popover, also on the iPhone | the item shown when it closes |

The pickers are presented from the top of the presented controllers of the view's window, with
the control's rectangle as the popover's source rectangle. The date picker works in GMT with the
`NSCalendar` of the request's calendar identifier and first day of the week and the locale of its
culture, and honours the range; the time wheels use the locale with the requested hour cycle
(`@hours=h23` or `h12`) and the largest minute interval not above the increment that divides an
hour. A picker closed without a change reports `None`. An item that cannot be picked sends the wheel
back to the last one that could. UIKit has no public way to show a pop-up `UIMenu` except from a
tap on its own button, so lists use the wheel; the request's title is not shown. The
`system-pickers` feature of `ferroui-ios` (on by default) compiles it. Tests: the conversions
(dates, times, colors, intervals, calendars, locales, rows) in `ios_platform_picker.rs`.

#### Android (#1853)

`AndroidPlatformPickers`, created by the top level on first use, shows the pickers of the system
through `org.ferroui.android.FerroPickers`:

| Kind | Android | Notes |
|---|---|---|
| `Date` | `DatePickerDialog` | the range with `DatePicker.setMinDate` and `setMaxDate` (an empty range shows its minimum), a date outside it opens at the nearest end, the first day of the week of the request; only `GregorianCalendar` (other calendars keep the drawn flyout) |
| `Time` | `TimePickerDialog` | the 12- or 24-hour clock of the control; the dialog shows every minute, so a picked time snaps down to `MinuteIncrement` |
| `Item` | `ListPopupWindow` | anchored to a transparent view placed over the control inside the FerroUI view (a `FrameLayout`), as wide as the control, scrolled to the selected item, disabled items not pickable, long lists scroll |
| `Color`, `Font` | none | the drawn pickers |

The dialogs and the list follow the theme variant of the frame (`set_frame_theme_variant`), else
the night mode of the system. A new picker closes the open one as dismissed; the result of an
earlier picker is never read. The `system-pickers` feature of `ferroui-android` (on by default)
compiles the Rust part. Tests: `android_platform_pickers.rs`.

### 3.8 Native context menus, menu bar, keyboard shortcuts and pointer (#1856)

Beyond text, context menus and menu flyouts are drawn by FerroUI on every platform. On macOS users expect real `NSMenu` context menus; on iPad, the context menu with a preview, the menu bar of iPadOS 26 and the keyboard shortcut list held with the Command key; on Android, the shortcuts helper with Meta+/; on iPad with a trackpad, the pointer that morphs to buttons. Windows keeps FerroUI's WinUI menus, which are the native look there.

- Default: `ContextFlyout` and `ContextMenu` menus (`MenuFlyout`) open as platform menus on macOS, iOS and Android; `NativeMenu` feeds the iPad menu bar; keyboard accelerators appear in the platform's shortcut lists; buttons get iPad pointer effects.
- Option: `PlatformMenu.UseSystemMenu="False"` (attached, inherited) keeps the drawn menus; menus with custom item templates always stay drawn.

1. #1857 Menus core: a platform menu contract for MenuFlyout and ContextMenu
1. #1858 macOS: NSMenu for context menus and menu flyouts
1. #1859 iOS and iPadOS: UIContextMenuInteraction, UIKeyCommand discoverability and the iPad menu bar
1. #1860 Android: PopupMenu for context menus and the keyboard shortcuts helper
1. #1861 iPadOS pointer: UIPointerInteraction effects for FerroUI controls

#### Menus core (#1857)

The contract the platforms implement, in ferroui-base (`ferroui_base::platform`), and the menus
that use it, in ferroui-controls.

- **Choice.** `PlatformMenu.UseSystemMenu` (attached, inherited, default `true`) on a control, a
  page or a window, or on a `MenuFlyout` or `ContextMenu` itself (where it wins over the inherited
  value). `false` keeps the drawn menus.
- **Contract.** `IPlatformMenuImpl` is an optional feature of the platform implementation of a top
  level (`try_get_feature`): `show(PlatformMenuRequest) -> bool`, `hide`, `is_open`; one menu is
  open at a time. A request has the anchor in device-independent pixels of the top level (a point
  for a pointer, a long press or a placement point, the target's bounds otherwise), the kind
  (`PlatformMenuKind::Pointer` or `Touch`, a long press or a touch pointer), the entries, and the
  `invoked(id)` and `closed` callbacks, both on the UI thread.
- **Model.** `PlatformMenuEntry` is an item or a separator. A `PlatformMenuItem` has an id unique
  in the request, the text without its access key marker, the access key, the icon, the toggle type
  (`None`, `CheckBox`, `Radio`) and checked state, whether it is enabled (its `IsEnabled` and its
  command's `CanExecute`; an item with a sub-menu needs no command), the keyboard accelerator
  (`MenuItem.InputGesture`) and its text in the format of the platform, and the entries of its
  sub-menu. Hidden items are left out.
- **Icons.** `IPlatformMenuIcon` has the size (16 by 16), whether it is a template (a `PathIcon`,
  `SymbolIcon` or `FontIcon`: only the alpha counts and the platform tints it) and
  `request_image(scale, done)`. The icon is drawn only when the platform asks: it is hosted for one
  frame in the overlay layer of the target's top level, outside the window, and the compositor
  takes a snapshot of it (`Compositor::create_composition_visual_snapshot`), on the GPU of the
  backend; the pixels (RGBA, premultiplied) are read back once per scale and kept for the request.
  An icon shown elsewhere at that moment, or a top level without a compositor, gives no image.
- **Hooks.** `MenuFlyout` overrides `show_at_core`, `show_at_rect_core` and `hide_core`, so a
  context flyout, `ShowAt`, `ShowAt` with a rectangle and `IsOpen` all ask the platform first.
  The flyout prepares its target and its presenter in the logical tree of the target (the items get
  their data context, styles and commands), raises `Opening`, builds the model from its items (items
  added in `Opening` are in it) and shows the menu; `IsOpen`, `Opened`, `Closing` and `Closed`
  follow the menu, the popup stays closed. `ContextMenu` asks in `open_core` (a context request and
  `Open`), and its `Close` closes the platform's menu. A context request at the pointer, a long
  press or a placement rectangle gives the anchor and the kind (`ContextRequestScope`).
- **Drawn menus.** A menu is drawn when the choice is `false`, the top level has no menu service,
  the platform refuses, `Opening` is cancelled, or the menu has an `ItemTemplate`, its own
  `ItemContainerTheme` or `FlyoutPresenterTheme`, an item that is not a plain `MenuItem` (a
  subclass, a data item, another control) or a `Separator`, a header that is not text, a
  `HeaderTemplate`, a local `Template` or an icon that is not a control. A flyout drawn after the
  platform declined does not raise `Opening` again.
- **Running items.** `invoked(id)` runs the item as the drawn menu does: a check box item toggles, a
  radio item is checked and the others of its group (the same `GroupName`, or the same sub-menu
  without one) are unchecked, then `Click` is raised and the command runs.
- **Shared with the text menu.** `menu_request.rs` holds the service lookup of the top level, the
  conversion of anchors to the top level and the anchor of a context request for `TextMenu` and
  `PlatformMenu`.
- **Cost.** No statics or registrations run at start-up beyond the type table; without the feature
  a showing costs one property read and one feature query; the model and icons are built only for
  a menu the platform shows.
- **Platform parts.** macOS `NSMenu` (#1858), iOS and iPadOS context menus (#1859) and Android
  `PopupMenu` (#1860) implement the contract; a backend snapshot without GPU readback returns no
  image rather than drawing on the CPU.

macOS (#1858). The top level of the macOS backend answers `IPlatformMenuImpl` with
`MacPlatformMenu` (`src/FerroUI.Native/mac_os_platform_menu.rs`), made at the first request. It
builds the model in the native menu of the top level (`IFrnPlatformMenu`, `FrnPlatformMenu.mm`,
patch `0014`): one `NSMenuItem` per item, depth first, with its sub-menu, its key equivalent
(`MenuItem.InputGesture`: Meta is Command, Alt is Option), its state (a check mark for a check
box item, a bullet for a radio item, as the application menu), whether it is enabled, and its
icon; separators at the start or the end of a menu, or doubled, are left out. The access key is
not shown, as in every menu of macOS. A point anchor (a pointer, a long press, the menu key or
Shift+F10 at the focused element) opens the menu as a context menu there
(`popUpContextMenu:withEvent:forView:`), a rectangle below its bottom-left corner
(`popUpMenuPositioningItem:atLocation:inView:`), both on the next turn of the run loop. An icon is
drawn by the framework on the GPU at the scale of the window and given to the menu as an
`NSImage` (a template for the glyph icons, which the menu tints for light, dark and the selected
row); a menu with icons opens once they are drawn, which is one frame for an icon drawn the first
time. A chosen item is reported after the menu closed; a new menu, `hide` and the disposal of the
top level drop the events of the old one. The opening and the key equivalents are shared with the
text menu (#1797) and the application menu (`FrnMenuPresenter.mm`). As the text menu of the desktop
(`text-menu`, `FRN_TEXT_MENU`), all of it, the Rust part (`MacPlatformMenu` and the feature arm of
the top level) and the Objective-C part (`FRN_PLATFORM_MENU`: `FrnPlatformMenu.mm`, the
`IFrnPlatformMenu` of the top level and the opening of `FrnMenuPresenter.mm`), is the
`platform-menu` feature of `ferroui-native`, off by default: an application turns it on through
`ferroui-desktop/platform-menu` (or `ferroui`, `ferroui-view`, `ferroui-capi`). Without it the
menus are drawn by the framework, as before. Android and iOS always link their platform menus.
#### iOS and iPadOS (#1859)

- **Context menus.** The view has a `UIContextMenuInteraction` (`IosPlatformMenu`,
  `ios_platform_menu.rs`). When UIKit asks for a menu at a location, the view raises a context
  request on the element under it, and the menu the element's `ContextFlyout` or `ContextMenu`
  shows through `IPlatformMenuImpl::show` becomes the interaction's menu: `UIAction`s for the items
  (checked state, disabled attribute), `UIMenu`s for sub-menus, inline menus for the groups between
  separators. A long press is first seen by the framework's hold (300 ms): its menu waits 350 ms
  for the interaction, which adopts it, and otherwise opens as the edit menu. The close the
  framework sends when the interaction cancels the press is ignored for 750 ms.
- **Preview.** The lifted preview is a `UITargetedPreview` of the view whose visible path is the
  rounded bounds of the control with the context menu, so UIKit lifts the pixels the GPU drew.
  Nothing is drawn or read back by FerroUI.
- **Other menus.** A menu shown by the keyboard, `ShowAt` or a `MenuFlyout` opens as the edit menu
  (`UIEditMenuInteraction`, iOS 16 and later) at its anchor; before iOS 16 the framework draws it.
- **Menu bar.** The `NativeMenu` of a top level (`NativeMenu.Menu`) is exported on the iPad
  (`ITopLevelNativeMenuExporter`, `IsNativeMenuExported` is `true` on the iPad and the Mac):
  `FerroAppDelegate` builds its menus before the Window menu in `buildMenuWithBuilder:`, with a
  `UIKeyCommand` for an item with a gesture (listed by the shortcuts overlay of the Command key)
  and a `UICommand` otherwise; both run the item (`Click` and its command) through the
  `ferroMenuCommand:` action. Setting the menu rebuilds the main menu. A gesture that a system menu
  uses, or that an earlier item has, is left out, since UIKit ends the application for a second key
  command with the same keys.
- **Icons.** The icon of an item is asked of the framework (`IPlatformMenuIcon::request_image`,
  drawn on the GPU and read back once) at the scale of the view when the menu is shown, and
  becomes a `UIImage` (made with Core Graphics from the premultiplied RGBA pixels; a template image
  for a glyph, a path or a symbol, which UIKit tints). Icons known when the menu is built are in it;
  one that arrives later is set on the open menu (`updateVisibleMenuWithBlock:` of the context
  menu, finding the action by its identifier, `reloadVisibleMenu` of the edit menu). Sub-menus
  built with their icon show it; the icon of a sub-menu that arrives after it opened is not added.
- **Key commands.** The view answers `keyCommands` with a `UIKeyCommand` for each labelled
  shortcut of the focused element's scope: the key bindings of the focused element and its
  ancestors whose command can run (labelled with the automation name, header or content of the
  element that has them) and the hot keys of the top level (`HotKey`, labelled by their element).
  Only gestures with Command, Control or Option are taken, each once, and not those of the system
  menus or of the menu bar. The shortcuts overlay of the Command key lists them. A key command
  gives its keys back to the framework as a key press (`ferroKeyCommand:`, down then up), so the
  focused element and the key bindings handle them as the press UIKit took.
- **Tests.** The state of the open menu (capture, adoption, the delay, the grace, replacement),
  the key inputs and modifier flags, the reserved shortcuts, titles and groups, the icons of
  sub-menus, the identifiers of actions, and the choice of the key commands of the scope.
#### Android (#1860)

`AndroidPlatformMenu`, created by the top level on first use, shows a menu of the framework as a
`PopupMenu` anchored to a transparent view placed over the anchor of the request inside the FerroUI
view (a point for a pointer or a long press, the target's bounds otherwise), in the light or dark
theme of the frame (`org.ferroui.android.FerroMenu`):

- Sub-menus are sub-menus of the popup; a separator between items starts a new group, and the
  groups are separated by dividers (`setGroupDividerEnabled`, API 28; separators at the ends or
  next to each other are dropped).
- Check box items are checkable; a group whose items are all radio items is an exclusive group;
  disabled items are disabled.
- An accelerator whose key has a character (letters, digits, `=`, `-`, `,`, `.`, `/`, space) is
  the alphabetic shortcut of the item with its modifiers (API 26), which the menu shows with a
  hardware keyboard; function keys and arrows are not shown.
- Icons are asked of the framework at the density of the display after the menu is shown and set
  when their pixels arrive (`setForceShowIcon`, API 29); template icons are tinted with the text
  colour of the theme.
- A chosen item runs `invoked`; the dismissal runs `closed` once. A new menu closes the open one.

The keyboard shortcuts helper of the system (Meta+/, `requestShowKeyboardShortcuts`, which
`FerroActivity::request_show_keyboard_shortcuts` also calls) lists a group named after the
activity with the hot keys of the top level: the `HotKey` of each enabled, visible element and the
`HotKey` or `InputGesture` of each enabled menu item, each gesture once, labelled with the
automation name or the text of the header or content. Tests: `android_platform_menu.rs`.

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

#2667 adds what a messenger needs:

- **Sounds.** `set_audio_uri` (`SetAudioUri`) plays a sound of the application: a file of the
  bundle or another one on iOS and macOS, a file on Linux, a sound of the package or the system on
  Windows. The sound of Android belongs to the channel, and a browser has none to choose.
- **Buttons in the background.** `AppNotificationButton::set_activation_type(Background)`: the
  click reaches `notification_invoked`, and the application stays where it is ("Mark as read", a
  reply). iOS and Android let an application that is not in front run until the handlers return;
  `AppNotificationActivatedEventArgs::get_deferral` extends that until the work is done
  (`AppNotificationDeferral::complete`), within the seconds the platform allows.
- **Headers.** `add_header(AppNotificationHeader::new(id, title))` puts the notifications of one
  header together: under its title in the notification center of Windows and in the summary of
  Android, as a thread on iOS and macOS. Elsewhere, and for the removals, the group is what counts.
- **Conversations.** `set_conversation(AppNotificationConversation)` says which conversation the
  notification is of, who wrote (`AppNotificationPerson`: id, name, picture) and the last messages
  (`AppNotificationMessage`). Android shows it as messages among the conversations, iOS and macOS
  as a communication notification with the round picture of the sender. Everywhere else the texts
  and the images of the notification are shown, so the application gives both.
- **Channels.** `AppNotificationManager::create_channel(&AppNotificationChannel)` and
  `delete_channel` make kinds of notifications the user sets apart in the settings of Android, with
  an importance, a sound, a vibration and the dot on the icon; `set_channel_id` posts to one. The
  other platforms have no channels and ignore both.

The manager and the builder are code-only, as in the Windows App SDK. Markup shows a system
notification with `ShowAppNotificationAction` of the behaviors library, next to the actions of the
in-app notifications; it builds the notification with `AppNotificationBuilder` and shows it through
`AppNotificationManager`, and `AppNotificationScenario`, `AppNotificationButtonStyle` and
`AppNotificationActivationType` are in the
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
                                         ActivationType="Background" ButtonStyle="Critical" />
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
  channels. The channels of the application (`create_channel`, #2667) are made and deleted by the
  application alone: a notification that names one is posted to it, and `show` fails with `Failed`
  for one that was not made. The channel decides on the sound and the banner; a muted notification
  makes no sound there either (its group leaves the alert to a summary).
- **Content.** The first text is the title, the other texts and the status of the progress bar the
  body (big text style); the attribution text is the sub text; the time stamp is shown; the
  expiration is `setTimeoutAfter` (an Android notification is always removed on reboot); the
  progress bar is the progress of the notification. A logo and a hero image (else the inline
  image) of a `file:` or `content:` URI are the large icon and the big picture. The small icon is a
  drawable named `ferroui_notification` when the application has one, else the application icon.
  A notification with a scenario or inputs stays when it is tapped; another is removed (auto
  cancel). A logo with the circle crop is cut by the helper.
- **Conversations (#2667).** A notification of a conversation has the messaging style with the
  messages, their times and their senders with the pictures (from Android 9 on; the names before),
  and the category `msg`. From Android 11 on the conversation becomes a long-lived dynamic
  shortcut (`org.ferroui.conversation.<id>`, `pushDynamicShortcut`), which the system wants for the
  conversations of its shade: its name is the title, else the last sender, and a tap on it is a tap
  on the last notification. The system drops the shortcut with the lowest rank when there are too
  many, and a jump list that is saved replaces them until the next notification. The picture of the
  last message is shown for a `content:` URI, which the system reads itself; for a `file:` URI the
  notification is a big picture.
- **Groups (#2667).** The group, else the id of the header, is the group of the system. From the
  second shown notification of a group on, the helper posts a summary without a sound, by which the
  system shows them as one: its title is the one of the header, else the application's name, and a
  tap on it has the arguments of the header, or brings the application to the front without one. It
  goes with the last notification of the group.
- **Buttons.** Each button is an action, and the system shows the first three; a button with an
  `input_id` sends the text box of that ID as a `RemoteInput` reply, and a button with an invoke
  URI opens the URI (`ACTION_VIEW`) without activating the application. Text boxes that no button
  sends, combo boxes, button styles, icons and tool tips, and the sound of a notification are not
  shown. A button of the `Background` activation type (#2667) goes to
  `org.ferroui.android.NotificationReceiver`: no activity is shown, the system starts the process
  when it does not run, and it lets it run until the activation and its deferrals are done (ten
  seconds at most). The manifest of the application declares the receiver, as `scripts/android/apk.sh`
  does; without the declaration such a button starts the activity:

  ```xml
  <receiver android:name="org.ferroui.android.NotificationReceiver" android:exported="false" />
  ```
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
  default one, or the file of `set_audio_uri` (#2667: one of the bundle by its name; another
  `file:` is copied into the `Library/Sounds` folder of the container, where the system looks for
  sounds), and none when the notification is muted or its display is suppressed. On iOS 15 and later
  the `Alarm`, `IncomingCall` and `Urgent` scenarios and the `High` priority are time sensitive
  only when the application has the time-sensitive entitlement
  (`com.apple.developer.usernotifications.time-sensitive`); without it the system ignores the
  level. A suppressed display is passive.
- **Images.** The hero image and the inline image of a `file:` URI, of at most 10 MB, are the
  attachments, in that order. The framework moves an attached file into its own store, so it is
  given a copy under a name of its own in the temporary directory of the application and the
  application's file stays; a copy the framework does not take (an image it refuses, a request it
  does not schedule) is removed. Other URIs are left out.
- **Conversations (#2667).** On iOS 15 and later a notification of a conversation is a
  communication notification (`app_notification_conversation.rs`): an `INSendMessageIntent` with the
  sender of the last message, the picture and, for a group, the title and the picture of the group
  is donated and applied to the content. The system wants `INSendMessageIntent` among the
  `NSUserActivityTypes` of the information property list, without which the service does not open the
  Intents framework, and the entitlement `com.apple.developer.usernotifications.communication`.
  Without them, and for a notification of no conversation, a logo is attached when there is no other
  image.
- **Buttons.** Each set of actions is a category registered with the center the first time it is
  used. Each button is an action, destructive for `Critical`, that brings the application to the
  front unless its activation type is `Background` (#2667). A button whose `input_id` names a text box is a text input action (the placeholder of
  the text box, else its title); when no button names a text box, the first button sends the first
  one, as #1276 does. A button with an invoke URI opens the URI (`openURL:`) without activating the
  application. The arguments of the notification and of its buttons, the IDs of the text boxes the
  buttons send, the invoke URIs and the tag are in the user info.
- **Activation.** One delegate of the center, kept by the module, presents the notifications while
  the application is in front (banner, list, sound; a suppressed one in the list only). It turns a
  response into `AppNotificationActivatedEventArgs` on the UI thread: the notification's arguments
  for a tap, the button's for a button, and the typed text under the ID of the button's text box.
  The center's completion handler is called when the handlers returned and the deferrals they took
  are complete (#2667), until which the system lets the application run.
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
- **Not shown.** Combo boxes, sound events, the channel, the time stamp (the center shows when the
  notification arrived), the expiration, the expiry on reboot, and the icons, tool tips and
  `Success` style of the buttons.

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
  of its ID in the session of the process; the default sound, or the file of `set_audio_uri`, unless
  the notification is muted or its display suppressed (#2667: a file of the bundle; another one in
  a sandboxed application only, whose container has the `Library/Sounds` folder). On macOS 12 and later the `Alarm`, `IncomingCall` and `Urgent` scenarios
  and the `High` priority are time sensitive only when the application has the time-sensitive
  entitlement (`com.apple.developer.usernotifications.time-sensitive`); without it the system
  ignores the level. A suppressed display is passive.
- **Images.** The hero image and the inline image of a `file:` URI, of at most 10 MB, are the
  attachments, in that order. The framework moves an attached file into its own store, so it is
  given a copy under a name of its own in the temporary directory of the application and the
  application's file stays; a copy the framework does not take (an image it refuses, a request it
  does not schedule) is removed. Other URIs are left out.
- **Conversations (#2667).** As on iOS, on macOS 12 and later, with the same two declarations.
- **Buttons.** As on iOS: the actions of a category for each set of actions, which bring the
  application to the front unless they activate it in the background, destructive for `Critical`; a
  text input action for the text box a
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
  `AppNotificationManager::register` reads. The completion handler waits for the deferrals, as on
  iOS.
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
- **Not shown.** Combo boxes, sound events, the channel, the logo override beside another image (the
  center shows the application's icon), the time stamp, the expiration, the expiry on reboot, and the icons, tool tips and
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
  later) are properties of the toast. A button with an invoke URI is a protocol button, and one of
  the `Background` activation type a background button (#2667), for which Windows does not let the
  application take the foreground. The header groups the notifications in the notification center.
  The sound of `set_audio_uri` is written for `ms-winsoundevent:`, `ms-appx:` and `ms-appdata:`, the
  sounds Windows plays; a conversation shows its texts and images.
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
  on version 2 of the portal). The file of `set_audio_uri` is `sound-file`, the desktop entry of the
  process `desktop-entry`, by which the server knows the application's name, icon and settings, and
  a notification of a conversation has the category `im.received` (`im.message` on version 2 of the
  portal) (#2667).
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
  and `blob:` (an image of another URI is left out). A logo with the circle crop is cut to a circle
  by the page before the notification is shown, when its address lets the page read it (#2667):
  browsers show an icon as it is.
- **Tags.** The tag of the browser is made from the tag and the group of the application
  (`ferroui:<group>:<tag>`, with `%` and `:` escaped, so that a group and a tag cannot run into each
  other), so a notification replaces the one with its tag and group, also one an earlier page
  showed through the service worker. One that is not silent alerts the user again when it replaces
  another (`renotify`, #2667). What waits for the browser (the service worker's notifications, a
  round icon) happens in the order of the calls, so a removal finds what was shown before it. A
  notification without a tag has a tag of its id in the page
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
  message the page reports): one it controls, else one below its scope, the page in front first
  (#2667; the origin may have pages of other applications). The page comes to the front unless the
  button activates in the background; with no page open it opens one at its scope with the arguments in the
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
  bar, sounds, the channel, the header and the conversation, the priority, the expiration, the expiry on reboot, the alternate texts of the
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
