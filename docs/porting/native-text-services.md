# Native text services

Status: implemented in 0.7.0 (epic #1803); the parts and their pull requests are listed in section 7,
and section 9 is the guide for applications.

On a phone, a double tap or a long press in a text box opens the platform's own text menu (Cut,
Copy, Paste, Select All, and what the platform adds: Look Up, Translate, Share, Autofill, the text
actions of other applications), with the platform's selection handles and magnifier. FerroUI
shows the menus of the port instead: the `ContextFlyout` of the theme, a `MenuFlyout` built for a
desktop, with keyboard shortcuts in its items, drawn by FerroUI over the text box. On a phone that
looks foreign and can cover the text being edited.

This plan makes the platform's text services the default on the phone platforms (Android, iOS)
and one Cargo feature away on the desktop (macOS, Windows: `text-menu`, section 3), keeps the
menus of the port as an option per control and for the whole application, and records each
divergence from the original in DEVIATIONS.md.

FerroUI keeps drawing the text, the selection highlight and the handles; the platform draws only
its menu (and, where it has one, the magnifier). The behaviour is that of the platform's own text
fields: a double tap selects the word, shows the two handles and a compact menu next to the
selection, placed above or below it so that the selection stays visible; a long press starts a
selection too; tapping the selection brings the menu back.

## 1. What a platform offers

| Platform | Text menu | Selection affordances | Minimum |
|---|---|---|---|
| Android | Floating action mode (`View.startActionMode(Callback2, TYPE_FLOATING)`): the system toolbar above the selection, with the standard items, `PROCESS_TEXT` activities (Translate and others) and the text assistant (`android.R.id.textAssist`) | `Magnifier` (API 28) while a handle is dragged; haptic feedback (`TEXT_HANDLE_MOVE`, `LONG_PRESS`) | API 23 for the floating mode (below the minimum of the port) |
| iOS, iPadOS | `UIEditMenuInteraction` (iOS 16): the system edit menu with the standard actions and the suggested ones; UIKit adds Look Up, Translate and Share only for its own text views, so the port adds Look Up and Share (section 9); `UIMenuController` before iOS 16 | The loupe and the handles of `UITextInteraction` on a `UITextInput` view; haptics through the menu | `UIEditMenuInteraction` from iOS 16; `UIMenuController` for iOS 13 to 15 |
| macOS | The context menu of a text view: an `NSMenu` with the standard edit items, Spelling and Grammar, Substitutions, Transformations, Speech, Services and Look Up | none beyond the menu | - |
| Windows | The context menu of an edit control: Undo, Cut, Copy, Paste, Delete, Select All, Right to left reading order, the input method items; drawn by the system (`TrackPopupMenuEx`) | none | - |
| Linux (X11, Wayland), framebuffer | No text menu service | none | the menus of the port stay |
| Browser | None a page can open: the browser's context menu and its touch selection menu belong to a user gesture on an editable element (section 9) | none for text drawn on a canvas | the menus of the port stay (#1799) |

## 2. Contract

A new optional feature of the platform implementation of a top level, beside the input method:

```rust
/// The text menu of the platform (the floating toolbar on Android, the edit menu on iOS, the
/// context menu of a text view on macOS and Windows).
pub trait ITextMenuImpl {
    /// Shows the menu for `request`; `false` when the platform cannot show it now (the caller
    /// then shows the menu of the port).
    fn show(&self, request: TextMenuRequest) -> bool;
    /// Moves an open menu to a new anchor (the selection moved or scrolled).
    fn update_anchor(&self, anchor: Rect);
    /// Closes an open menu.
    fn hide(&self);
    fn is_open(&self) -> bool;
}

pub struct TextMenuRequest {
    /// The selection or the caret, in device-independent pixels of the top level.
    pub anchor: Rect,
    /// How it was asked for: a pointer's secondary button or the menu key (a context menu at
    /// the pointer), or a touch (a toolbar beside the selection).
    pub kind: TextMenuKind,
    /// The commands the target can run now.
    pub commands: TextMenuCommands,
    /// The selected text, for the platform's own actions (Look Up, Translate, Share,
    /// PROCESS_TEXT); `None` for a password box.
    pub selected_text: Option<String>,
    pub is_read_only: bool,
    /// Runs a command on the target, on the UI thread.
    pub invoked: Rc<dyn Fn(TextMenuCommand)>,
    /// The menu closed, by the user or the platform.
    pub closed: Rc<dyn Fn()>,
}
```

`TextMenuCommands` is a set of Cut, Copy, Paste, Select All, Undo, Redo and Delete; the platform
adds its own actions from `selected_text`. A platform action that replaces the selection
(`PROCESS_TEXT` with a result, an autocorrection) comes back as `TextMenuCommand::Replace(text)`.
A text box keeps the selection the menu was shown for: a replacement that arrives after the menu
closed (the result of another application's activity) replaces that range while it still holds
the same text, also when the selection was cleared meanwhile, and changes nothing otherwise.

On Android (#1808) the `PROCESS_TEXT` actions of an editable target are started for a result from
the FerroUI activity (`EXTRA_PROCESS_TEXT_READONLY` false, a request code of the backend's activity
result handling); the `EXTRA_PROCESS_TEXT` of the result comes back as `Replace` through the
request's `invoked`. Read-only targets, and views whose context is not a FerroUI activity, keep the
read-only start.

The selection affordances beside the menu are a second optional feature, `ITextMagnifierImpl`
(`show(position)`, `hide()`): the selection handle canvas shows it over the caret while a handle
is dragged and hides it on release. A dragged handle that moves to another character performs
`FeedbackAction::text_handle_move()` on the text box; a platform without such a feedback performs
none. On Android (#1794) the magnifier is `android.widget.Magnifier` on the FerroUI surface view
(API 28 and later; the feature is absent below), the feedback `TEXT_HANDLE_MOVE` (API 27 and later),
and the long press that selects a word is felt as `LONG_PRESS` (`FeedbackAction::hold()`). The
Material theme's handles are already the platform's teardrops in the primary color; the other
themes keep their own handles on Android.

`TextMenu` in ferroui-controls names no text control. Each text control class of ferroui-controls
states, when it is initialised, how a control of it shows the platform's menu for a context request
and, for a text box, how it closes the menu it keeps:

```rust
pub(crate) type ShowTextMenu = fn(&Control, &ContextRequestedEventArgs, TextMenuKind) -> Option<bool>;
pub(crate) type HideTextMenu = fn(&Control) -> bool;

TextMenu::register_text_control(show, hide);
```

The context flyout handler of every control and the top level (which keeps a focused text box
above the input pane through `TopLevel::set_input_pane_focus_rect`, also stated by the text box
class) go through these, so an application without text controls does not link them.

The platform side is reached through the optional feature of every top level, which each
application creates at start-up, so Rust keeps it whether a text control asks or not. On the
desktop it is therefore a Cargo feature, as the other optional capabilities of the backends are
(docs/binary-size.md, section 10, rule 4): `text-menu` of `ferroui-native` (the text view menu of
macOS, Rust and Objective-C, `FRN_TEXT_MENU`) and of `ferroui-win32` (the edit control menu of
Windows). It is off by default and forwarded under the same name by every crate an application
depends on for the desktop: `ferroui-desktop`, the facade `ferroui`, `ferroui-view` and
`ferroui-capi`. Without it the text controls show the menus of the port and the application links
no text menu. The phone platforms (Android, iOS) keep their menus linked: there the menu is how
text is edited. Section 3 states how an application turns it on.

A text control of another crate (the code editor, #1812) implements a small public interface of
ferroui-controls and asks `TextMenu::try_show_for_target` (its touch selection) or
`TextMenu::try_show_for_target_context_request` (its context requests); `TextMenu::hide_for`,
`is_open_for` and `update_anchor_for` close and move its menu:

```rust
pub trait ITextMenuTarget {
    fn text_menu_commands(&self) -> TextMenuCommands;
    fn text_menu_selected_text(&self) -> Option<String>;
    fn text_menu_is_read_only(&self) -> bool;
    /// The selection, or the caret, in the coordinates of the control.
    fn text_menu_anchor(&self) -> Rect;
    /// Runs the commands of the menu; holds the control weakly.
    fn text_menu_invoker(&self) -> Rc<dyn Fn(TextMenuCommand)>;
}
```

## 3. Choosing the platform's menu or the port's

The choice is made in two places: at compile time, whether the platform's menu is linked at all,
and at run time, which controls use it.

| Platform | Platform text menu | Default |
|---|---|---|
| Android, iOS | Always linked | On: every text control shows the platform's menu |
| macOS, Windows | Linked with the Cargo feature `text-menu` | Off: the menus of the port; on for every text control once the feature is named |
| Linux (X11, Wayland), framebuffer, browser | None | The menus of the port |

On a phone the platform's menu is the expected way to edit text, so it is the default there. On
the desktop the menus of the port are complete, follow the theme and cost nothing extra, so the
platform's menu is opt-in and an application without text controls, or one that prefers the
themed menus, links none of it.

### 3.1 Turning it on for a desktop application

One line in the application's `Cargo.toml`: the feature `text-menu` on the FerroUI crate the
application depends on, at the version of its other FerroUI crates.

```toml
[dependencies]
ferroui-desktop = { version = "=0.7.0", features = ["text-menu"] }
```

The same feature exists on the facade (`ferroui = { version = "=0.7.0", features = ["text-menu"] }`),
on `ferroui-view` (beside `desktop` or a Vello feature) and on `ferroui-capi`. An application that
turns the default features of `ferroui-desktop` off to choose its backend names it beside the
backend: `default-features = false, features = ["vello-gpu", "text-menu"]`.

With the feature on, every text control of the application shows the platform's menu on macOS and
Windows; the attached property below narrows that at run time. Without it the property has no
effect on the desktop and the text controls show the menus of the port, with no error.

### 3.2 Choosing per window, page or control

An inherited attached property decides:

| Name | Type | Default | Meaning |
|---|---|---|---|
| `TextMenu.UseSystemMenu` | `bool` | `true` | Show the platform's text menu where the platform has one; `false` shows the menu of the port (`ContextFlyout`, `SelectionFlyout`) as before. |

It is inherited, so one setter on a `Window`, a page or the application's style for `TextBox`
applies to every text control below it, and a single control can opt out. It needs no XML
namespace prefix in XAML:

```xml
<Window TextMenu.UseSystemMenu="False">
  <StackPanel>
    <TextBox />                                   <!-- the menu of the port -->
    <TextBox TextMenu.UseSystemMenu="True" />     <!-- the platform's menu -->
  </StackPanel>
</Window>
```

and in Rust:

```rust
use ferroui_controls::TextMenu;

TextMenu::set_use_system_menu(&window, false); // the whole window: the menus of the port
TextMenu::set_use_system_menu(&text_box, true); // this control: the platform's menu
```

The declarative builders have it as `.text_menu_use_system_menu(false)`. An application that
sets its own `ContextFlyout` on a control keeps it: a `ContextFlyout` set locally (not by the
theme) wins over the platform's menu, so existing custom menus are not replaced.

Where the platform has no text menu (Linux, the framebuffer, the browser: section 9),
or when `show` returns `false`, the menu of the port opens as before.

## 4. Where the menu opens

| Gesture | Before | Now (system menu) |
|---|---|---|
| Double tap on a word (touch) | selects the word, shows the handles and the theme's flyout | selects the word, shows the handles and the platform's toolbar above the selection |
| Long press (touch) | the context flyout | selects the word (Android, iOS) and shows the toolbar; on an empty box or the caret: Paste and Select All |
| Tap on the caret handle (touch) | the flyout | the toolbar with Paste (Android, iOS) |
| Tap on the selection (touch) | nothing | the toolbar again |
| Dragging a handle (touch) | the flyout closes, reopens on release | the toolbar hides, the magnifier follows the finger (Android 9+, iOS through the interaction), the toolbar comes back on release |
| Secondary button, menu key, Shift+F10 | the context flyout at the pointer | the platform's context menu at the pointer (macOS, Windows) |
| Scrolling, typing, focus lost | the flyout closes | the menu closes; scrolling moves it to the new anchor or hides it while the anchor is off screen |

## 5. The controls

TextBox (and PasswordBox, a TextBox with a password character: no Cut or Copy, and no selected
text for the platform), SelectableTextBlock and RichTextBlock (Copy, Select All), RichEditBox,
NumberBox, AutoSuggestBox and the editable ComboBox (through their text box), and the code editor
(FerroEdit). Each gets the system menu through the registration of its class, with the same opt-out.

## 6. The port's menus, kept

The menus of the port stay the option, and are fixed where they are wrong on a phone today. On a
phone the desktop flyout of the theme (`DefaultTextBoxContextFlyout`, with keyboard shortcuts)
can open instead of the touch one (`HorizontalTextBoxContextFlyout` through
`{OnFormFactor Mobile=...}`), and it can be drawn without an opaque background, over the text box.
The fix checks that the form factor is `Mobile` on Android and iOS, gives the touch flyout an
opaque background, no keyboard accelerator text, and a placement above the selection that does not
cover the text box, in every theme of the framework (Fluent, Simple, WinUI, macOS, Material).

## 7. Issues

The core and the parts on the core's stack (this branch): #1792, #1793, #1795, #1800, #1801, #1810
and #1802. The other parts are pull requests of their own on the same core, each closing its issue
when it lands.

1. #1792 Core: the contract, `TextMenu.UseSystemMenu`, the TextBox integration and the tests with a fake
   platform menu. Docs and DEVIATIONS.
2. #1793 Android: the floating action mode (`ActionMode.Callback2`, `TYPE_FLOATING`): the standard
   items with the system's ids and strings, the `PROCESS_TEXT` activities, the content rect from the
   anchor; the toolbar stays after Select All, as a `TextView`'s does.
3. #1794 Android: magnifier and haptics on the handles; platform-looking handles in the themes
   (its own pull request).
4. #1795 iOS: the edit menu (`UIEditMenuInteraction` from iOS 16, `UIMenuController` before),
   built by the system from the responder chain, so the items are the system's own with what it adds
   for a selection.
5. #1796 iOS: the loupe and handles of `UITextInteraction` beside FerroUI's own handles, with the
   suggested actions (its own pull request).
6. #1797 macOS: the text view context menu (`NSMenu`) with the standard items, Services and Look Up
   (its own pull request).
7. #1798 Windows: the edit control context menu (its own pull request).
8. #1799 Browser: the text menu of the input element on phone browsers (its own pull request).
9. #1800 Other controls: SelectableTextBlock and RichTextBlock (Copy, Select All), RichEditBox (and a
   platform action that replaces the selection), NumberBox, AutoSuggestBox and the editable ComboBox
   through their text box, PasswordBox; the code editor in its own pull request.
10. #1801 The port's menus on touch: on a phone (`{OnFormFactor Mobile=...}`) a one-row touch menu
    with an opaque background (`TouchMenuFlyoutPresenter`) and items without icons or shortcut text
    (`TouchMenuItem`), in the WinUI, Simple, macOS and Material themes.
11. #1802 Catalog and docs: the Text menus section of the TextBox editing page; section 9 below.
2. #1793 Android: the floating action mode (standard items, `PROCESS_TEXT`, text assist, content rect,
   invalidation on selection change).
3. #1794 Android: magnifier and haptics on the handles; platform-looking handles in the themes.
4. #1795 iOS: the edit menu (`UIEditMenuInteraction`, `UIMenuController` before iOS 16) with the
   suggested actions.
5. #1796 iOS: an investigation of the loupe and handles of `UITextInteraction` beside FerroUI's own
   handles; adopted only where it is exact, otherwise recorded.
6. #1797 macOS: the text view context menu (`NSMenu`) with the standard items, Services and Look Up.
   The native library gives every top level the optional `IFrnTextMenu` (FrnTextMenu.mm): an
   `NSMenu` opened as a context menu of the view (`popUpContextMenu:withEvent:forView:`) at the
   anchor, on the turn of the run loop after the input event, so that its tracking loop never runs
   inside the framework's handling of that event. Its items: Look Up "<selection>" (the system's
   Look Up panel, `showDefinitionForAttributedString:atPoint:`), Undo and Redo (the titles of
   `NSUndoManager`), Cut, Copy, Paste, Delete, Select All (the titles of AppKit's own menu command
   table) as the request allows, Share (`NSSharingServicePicker.standardShareMenuItem`, macOS 13 and
   later), and the Services of the selected text, which AppKit adds to a context menu: the menu is
   the `NSServicesMenuRequestor` of the view while it is open, and a service that returns text
   replaces the selection (`TextMenuCommand::Replace`). A chosen item runs its command after the
   menu closed. Not offered: Translate (no public AppKit API for a menu item), Spelling and Grammar
   (with the spell check of the TextBox), Substitutions, Transformations and Speech. All of it, the
   Rust side (`mac_os_text_menu.rs`) and the Objective-C side (`FRN_TEXT_MENU`: FrnTextMenu.mm,
   the `IFrnTextMenu` of the top level and the Services requestor of the view), is the `text-menu`
   feature of `ferroui-native`, opt-in through the feature `text-menu` of `ferroui-desktop` and the
   other crates an application depends on (section 3.1).
7. #1798 Windows: the edit control context menu.
8. #1799 Browser: the text menu of the input element on phone browsers (investigation and outcome:
   no browser menu is possible; section 9).
9. #1800 Other controls: SelectableTextBlock, RichTextBlock, RichEditBox, NumberBox, AutoSuggestBox, the
   editable ComboBox, PasswordBox and the code editor.
13. #1812 The code editor (FerroEdit): its context requests and its touch selection through
    `ITextMenuTarget`, its own menu the fallback.
10. #1801 The port's menus on touch: opaque, no accelerator text, placement above the selection, in
    every theme.
11. #1802 Catalog and docs: a page to try both menus; the text input docs.
12. #1810 The soft keyboard: the main view of a top level is padded for the part of it the input
    pane covers (`TopLevel.AutoInputPanePadding`, inherited by the main view, on by default; off
    while an `InputPaneAwareDecorator` makes room itself), and the focused text box
    (whole when single-line, the caret line when multi-line) is then scrolled into view above the keyboard.
    The padding is turned on by the platform's input pane when it is created (`InputPaneBase`, or
    `TopLevel::enable_input_pane_padding` for another implementation), so a desktop application
    without an input pane does not link it. The property is registered on its first use
    (`on_first_use` of the `ferro_properties!` block of `TopLevel`); with the tables of types,
    markup and the run-time type system find it before that (docs/porting/xaml.md, 9.5.23).

## 8. Checks

- Unit tests of the core with a fake `ITextMenuImpl` (requests, commands, anchors, closing,
  opting out, a local `ContextFlyout` winning, password boxes).
- Android on the emulator and iOS on the simulator, locally (never with a VM running); macOS
  locally; Windows in the VM. Pictures of each platform's menu over the catalog page.
- CI: the core tests run in the existing Linux workspace job; the platform crates keep their
  existing jobs; no new workflow. Draft stacked pull requests, checks only at the top of the stack.

## 9. Using the text menus (the guide)

**How the menu is chosen.** When a text control is asked for its menu (a double tap, a long press,
a tap on the selection or the caret handle, a secondary click, the menu key or Shift+F10), it shows,
in this order:

1. the `ContextFlyout` set on the control itself (in markup or code, not by the theme): an
   application's own menu always wins;
2. the platform's text menu, when `TextMenu.UseSystemMenu` is `true` (the default), the top level
   has one (`ITextMenuImpl`: always on Android and iOS, with the feature `text-menu` on macOS and
   Windows) and it accepts the request;
3. the menu of the port: the theme's `ContextFlyout` (a desktop menu, or on a phone the one-row
   touch menu) and the `SelectionFlyout`.

**Turning it on.** On Android and iOS the platform's menu is on by default; nothing is to be done.
On macOS and Windows it is opt-in, one line in the application's `Cargo.toml` on the FerroUI crate
it depends on (`ferroui-desktop`, `ferroui`, `ferroui-view` or `ferroui-capi`; section 3.1):

```toml
ferroui-desktop = { version = "=0.7.0", features = ["text-menu"] }
```

Without the feature the text controls on the desktop show the menu of the port, with no error and
no change to the markup; with it every text control shows the platform's menu unless
`TextMenu.UseSystemMenu` says otherwise.

**What each platform shows.**

| Platform | Menu | Items |
|---|---|---|
| Android | the floating text toolbar above the selection | Cut, Copy, Paste, Select All, and the `PROCESS_TEXT` actions of other applications (Translate and others) |
| iOS, iPadOS | the edit menu above or below the selection | the system's items in its language: Cut, Copy, Paste, Select All, Look Up, Translate, Share |
| macOS (with `text-menu`) | the context menu of a text view at the pointer | the edit items, Spelling, Substitutions, Transformations, Speech, Services and Look Up |
| Windows (with `text-menu`) | the context menu of an edit control at the pointer | Undo, Cut, Copy, Paste, Delete, Select All |
| Linux, the framebuffer, the browser on a desktop; macOS and Windows without `text-menu` | the menu of the port | the theme's menu |

A read-only control offers Copy and Select All; a password box offers neither Cut nor Copy and
never gives its text to the platform; a selectable text block and a rich text block offer Copy and
Select All. FerroUI keeps drawing the text, the selection and the handles; the platform draws only
its menu.

**Keeping the port's menus.** `TextMenu.UseSystemMenu` is an inherited attached property, usable in
XAML without a prefix; it turns the platform's menu off per window, page or control at run time,
on a phone and on a desktop built with `text-menu`:

```xml
<!-- One control. -->
<TextBox TextMenu.UseSystemMenu="False" />
<!-- Everything in a page or a window. -->
<Window TextMenu.UseSystemMenu="False" />
<!-- Every text box of the application, in its styles. -->
<Style Selector="TextBox">
  <Setter Property="TextMenu.UseSystemMenu" Value="False" />
</Style>
```

or in code, `TextMenu::set_use_system_menu(&control, false)`. A custom menu is a `ContextFlyout`
set on the control; it replaces both the platform's menu and the theme's.

**Trying it.** The Text menus section of the TextBox editing page of the ControlCatalog has a text
box with each menu, a read-only box, a password box, and selectable text with each menu. The
desktop catalog (`samples/ControlCatalog.Desktop`) is built with `text-menu`, as are WinUIGallery,
EditorDemo and WinUIThemeGallery.

## 9. The browser (#1799)

A FerroUI view in a browser draws its text on a canvas. Text input goes through a hidden element
of the view (`dom.ts`): an `<input type=text>` for TextBox and the other single-line clients, a
`<textarea>` for a client of the exact-edit connection (RichEditBox). Both lie under the canvas
(`z-index: -1`, transparent text and background); the host takes every pointer
(`touch-action: none`, `pointerdown` prevented, `oncontextmenu` returning false); and the input
method mirrors the text and the selection of the focused control into the element
(`setSurroundingText`, `setTextInputState`).

Outcome: no browser lets a page show the browser's own text menu for text the page draws itself,
and none of the approaches below is exact. The browser top level has no `ITextMenuImpl`; in every
browser the text controls show the menus of the port (`TextMenu.UseSystemMenu` has no effect
there), with the touch fixes of #1801. Paste from those menus already goes through the browser's
own paste confirmation where a browser has one (item 5).

1. **Opening the browser's menu from script.** The HTML Standard defines the `contextmenu` event,
   which the browser fires before it shows its menu and which a page can cancel; it defines no
   method that shows the menu (the `contextmenu` attribute and `<menu type=context>` were removed
   from the standard, and no current browser implements them). On a phone the selection menu
   (the floating quick menu of Chrome on Android, the edit menu of UIKit in Safari on iOS) opens
   from the browser's own gesture handling on an editable element, never from script.
2. **Mirroring the selection into the hidden element.** The input method does this already; it
   does not open a menu.
   - Chrome on Android (Blink): a selection carries whether its touch handles show
     (`SetSelectionOptions::ShouldShowHandle`, `frame_selection.cc`). Only the selections made by a
     gesture set it: a long press, a double tap, a tap that places the caret, a dragged handle.
     `setSelectionRange` (`TextControlElement::SetSelectionRange`) leaves it unset, so the handles
     hide and the quick menu, which belongs to the handles, does not open. A mirrored selection
     even hides a quick menu the browser had opened.
   - Safari on iOS (WebKit): UIKit draws the selection, the handles and the edit menu of the
     focused element above the web content. WebKit shows them after a selection change by script
     only once the user has tapped the focused element itself (its layout test
     `editing/selection/ios/change-selection-after-tapping-focused-element.html`); the taps of a
     FerroUI view land on its host. WebKit hides that interface for a focused element only when
     the element is nearly transparent by `opacity` (an accumulated opacity below 0.01), fully
     clipped, or smaller than 4 square pixels (`WKContentViewInteraction.mm`,
     `SelectionIsTransparentOrFullyClipped` and `FocusedElementIsTooSmall`); `color: transparent`
     and `z-index` do not count. Whether UIKit draws a selection at the hidden element when FerroUI
     mirrors one is a device check (below).
   - In both, a browser menu would act on the hidden element, not on the control: Copy and Cut
     would take the element's text (the single-line `<input>` holds the text with its line breaks
     replaced by spaces, a password box holds its mask, and both elements block `copy` and `cut`),
     and the menu would be placed at the element's own layout of that text (16 pixels in the
     browser's default family), not where FerroUI draws it.
3. **Putting the hidden element under the finger.** A touch gesture belongs to the element the
   touch starts on. For the browser to own a long press, the hidden element would have to lie over
   the text box, above the canvas and taking pointers, before the touch starts. The browser would
   then place the caret, select words and draw its handles from its own layout of the hidden text
   (another font, no wrapping, none of the text box's scrolling, inlines or bidirectional layout),
   and FerroUI would lose the pointer over every text box (its handles, selection by dragging, the
   scrolling of a scroll viewer that holds the text box). The desktop form of this (moving the
   element under the mouse on a secondary press, so that the browser's context menu targets it)
   has the same problems with the text and with Copy, and the `contextmenu` event comes at a
   different time per operating system (after the press on macOS and Linux, after the release on
   Windows). Not exact; not adopted.
4. **EditContext.** The EditContext API (a W3C working draft) is available in the browsers based on
   Chromium from version 121 (MDN's compatibility data), not in Safari or Firefox. It replaces the
   hidden element as the target of text input; it does not give a canvas a text menu. The draft
   states that the user agent cannot handle caret navigation and selection for a canvas, and that
   the clipboard input types are among those EditContext does not handle (the page handles them in
   `beforeinput`); neither MDN nor Chrome's introduction of the API mentions a context menu or
   touch handles for an element with an EditContext. Without a selection of the browser there is
   nothing for its quick menu to belong to, and adopting it would replace the input bridge for one
   engine. Not adopted for the menu.
5. **The Async Clipboard API for Paste.** The menus of the port already paste through
   `navigator.clipboard.read` (`readText` where `read` is missing; `input.ts`), and that is where
   the browser's own interface appears: Safari on iOS (13.1 and later) shows its own Paste callout
   for a read during a user gesture when the clipboard was not written by the same origin, and
   gives the page the clipboard only when the user taps it (WebKit, "Async Clipboard API"); Firefox
   on Android (125 and later) shows a Paste prompt the same way; Chrome on Android asks for the
   `clipboard-read` permission. Nothing to add.

Device checks for the main session (none of this has run in a browser):

- Chrome on Android, or Chrome's device emulation with touch: in a TextBox of the ControlCatalog,
  a double tap and a long press select with FerroUI's handles and open the port's touch flyout; no
  quick menu or handles of the browser appear, and a long press opens no browser context menu.
- Safari on iOS (the simulator): the same; and while a word is selected and its handles are
  dragged, no blue selection, handles or edit menu of UIKit appear at the hidden input (near the
  caret, in 16-pixel text). If they do, record it: an `opacity` below 0.01 on the hidden elements
  is what makes WebKit hide them, and that has to be checked against the keyboard, autocorrection
  and composition before it is adopted.
- Paste from the port's menu: in Safari on iOS, with text copied in another application, Safari's
  Paste callout appears and the text is pasted after a tap on it (the read runs within the gesture
  of the menu item); in Chrome on Android the permission prompt appears and the text is pasted.

Sources: the HTML Standard (the `contextmenu` event); MDN, "EditContext API" and its browser
compatibility data; the W3C EditContext API draft; Chrome for Developers, "Introducing a new way to
build custom web editing experiences using the EditContext API"; WebKit, "Async Clipboard API";
MDN's compatibility data for `Clipboard.read` and `Clipboard.readText`; the Chromium sources
`third_party/blink/renderer/core/editing/frame_selection.cc`, `set_selection_options.h` and
`core/html/forms/text_control_element.cc`; the WebKit sources
`Source/WebKit/UIProcess/ios/WKContentViewInteraction.mm`,
`Source/WebKit/WebProcess/WebPage/Cocoa/WebPageCocoa.mm` and `Source/WebCore/rendering/RenderLayer.cpp`.
## 9. Windows: the edit control context menu (#1798)

`Win32TextMenu` (`src/Windows/FerroUI.Win32/win32_text_menu.rs`) is the `ITextMenuImpl` of a
Win32 window and of a popup, which is one. It is opt-in on Windows, as on macOS: in an
application built with the feature `text-menu` (section 3.1), a context request in a text box (the
secondary button, the menu key, Shift+F10) opens the context menu of a Windows edit control, and
`TextMenu.UseSystemMenu="False"` (or a local `ContextFlyout`) keeps the menu of the theme, the
command bar flyout of the WinUI theme included. The menu is the `text-menu` feature of
`ferroui-win32`, turned on through the feature `text-menu` of `ferroui-desktop` and the other crates
an application depends on (section 3.1): the plain data and the
decisions are compiled and tested on every host, the menu and the window's feature only with it.

- The menu is a popup menu of the system (`CreatePopupMenu`, `TrackPopupMenuEx` with
  `TPM_RETURNCMD` and `TPM_NONOTIFY`) with the items and the order of an edit control's: Undo, a
  separator, Cut, Copy, Paste, Delete, a separator, Select All. Every item is shown; the ones the
  control cannot run now are greyed, as an edit control greys them. Redo is not an item of an
  edit control's menu and stays a keyboard command (Ctrl+Y).
- The titles are the system's: the edit control's menu is the menu resource 1 of `user32.dll`,
  loaded in the language of the user interface, and each title is read by the command an edit
  control gives its item (`WM_UNDO` or `EM_UNDO`, `WM_CUT`, `WM_COPY`, `WM_PASTE`, `WM_CLEAR`,
  `EM_SETSEL`). The resource is not documented; when one of the six titles is missing, all of them
  come from the string resources of the application's theme (`StringTextFlyoutUndoText`,
  `StringTextFlyoutCutText`, `StringTextFlyoutCopyText`, `StringTextFlyoutPasteText`,
  `StringTextFlyoutDeleteText`, `StringTextFlyoutSelectAllText`), which an application can
  translate, and from English where the theme has none.
- The menu opens at the pointer, or for the keyboard below the caret (the request's anchor, in
  client pixels of the window converted to the screen), with the anchor as the rectangle the
  system keeps the menu off when it moves it to fit the screen (`TPMPARAMS.rcExclude`,
  `TPM_VERTICAL`), aligned as the system aligns drop-down menus (`SM_MENUDROPALIGNMENT`).
- The system's menu loop is modal, so `show` records the request and opens the menu from the
  dispatcher once the context request has returned; the chosen item runs through the request's
  `invoked`, then `closed` runs. A newer request or `hide` while the menu is open ends the loop
  (`EndMenu`) and closes the request without running a choice. An open menu does not move:
  `update_anchor` moves only a menu that has not opened yet.
- Left out, as recorded: the items an edit control adds for right-to-left reading order, the
  Unicode control characters and the input method (Open IME, Reconversion), which need features
  the text box does not have; the swap chain top level (`SwapChainTopLevelImpl`) of an embedding
  host has no text menu of the platform and keeps the menus of the theme.
- Divergence: a WinUI application's `TextBox` shows WinUI's `TextCommandBarFlyout`, drawn by the
  framework, not the edit control's menu. The port follows the rule of this plan (the platform's
  own service first), so a FerroUI text box with the WinUI theme shows the system's edit control
  menu on Windows unless the application sets `TextMenu.UseSystemMenu="False"`.
## 9. iOS: Look Up, Share and Translate (#1807), the loupe and handles (#1796)

### 9.1 Look Up and Share

UIKit puts Look Up, Translate and Share into the edit menu of its own text views (`UITextView`,
`UITextField`) through actions that are private to UIKit; for a FerroUI text box the suggested
actions it passes to `editMenuInteraction:menuForConfiguration:suggestedActions:` hold only the
standard edit actions the FerroUI responders answer. For a selection (`selected_text` is `Some`,
so never for a password box), the delegate returns the suggested actions followed by:

| Item | What it does |
|---|---|
| Look Up | presents `UIReferenceLibraryViewController` with the selected text: a sheet on a phone, a popover at the selection on an iPad |
| Share | presents `UIActivityViewController` with the selected text; on an iPad as a popover anchored at the selection |

An item is added only when the suggested actions have no non-empty menu of UIKit for it
(`UIMenuLookup`, `UIMenuShare`), so the items are never doubled if UIKit offers them for the
FerroUI responder in a later version. Without a selection the delegate returns `nil`, the
system's own menu, as before. The titles are UIKit's: `NSBundle` of `UIApplication`'s class,
keys `Look Up` and `Share…` of UIKit's string table, so they are in the language UIKit uses for
Cut and Copy beside them; the English title where the table has no such key. UIKit has no public
API that returns these titles.

On iOS 13 to 15 (`UIMenuController`) the menu has two `UIMenuItem`s with the same titles and the
selectors `ferroLookUp:` and `ferroShare:`, implemented by the view and by the text input
responder; `canPerformAction:withSender:` shows them only for a selection.

### 9.2 Translate: not offered

There is no public API that a UIKit view without a Swift layer can call to show the system's
translation:

- The Translation framework's presentation (`translationPresentation(isPresented:text:)`, iOS
  17.4) is a SwiftUI view modifier, and its programmatic `TranslationSession` (iOS 18) is a Swift
  type; neither is exposed to the Objective-C runtime that the iOS platform crate calls, and the
  crate has no Swift build step. A Swift shim with a `UIHostingController` would be needed.
- UIKit's own Translate item uses an action private to UIKit; calling it is not public API.

Translate therefore stays out of the menu. An application with its own Swift code can add it on
its side; the port does not.

Writing Tools for a custom text engine (`UIWritingToolsCoordinator`, iOS 18.2) is public, but it
needs the text control to give the coordinator its text storage, ranges and preview geometry;
that is a separate piece of work and not part of the menu.

### 9.3 The loupe and handles of UITextInteraction: not adopted

`UITextInteraction(for: .editable)` was examined against the FerroUI responder
(`FerroTextInputResponder`); it is not exact, so FerroUI's own handles stay:

- The interaction is added to a view, and the only UIKit view of a top level is the FerroUI view
  that covers all of it. Its gesture recognizers (tap to place the caret, double tap, long press,
  the loupe pan) would take touches meant for other controls and double FerroUI's own touch
  selection (double tap, long press, handle drags) in the text box. The interaction owns them and
  has no public way to limit them to the text box's bounds (only `gesturesForFailureRequirements`
  to order other recognizers after them).
- It draws the caret, the selection highlight and the handles from the geometry of `UITextInput`,
  which the responder does not answer exactly: `selectionRectsForRange:` returns no rectangles,
  `caretRectForPosition:` and `firstRectForRange:` return the caret's rectangle for any position
  or range, `closestPositionToPoint:withinRange:` returns the start and `characterRangeAtPoint:`
  an empty range, and `closestPositionToPoint:` hit-tests the text layout with the view's point
  untranslated (no offset or scroll of the text presenter). Making these exact needs the input
  method client to give rectangles for any range, a change of the core contract.
- FerroUI draws its caret, highlight and handles on the GPU; UIKit's would be drawn over them. Only
  from iOS 17 can they be hidden (`UITextSelectionDisplayInteraction`), so iOS 13 to 16 would show
  both.
- From iOS 16 the interaction brings its own edit menu, beside the `UIEditMenuInteraction` of
  section 9.1.

The loupe alone is reachable without `UITextInteraction`: `UITextLoupeSession` (iOS 17, public)
begins at a point in a view (`beginLoupeSessionAtPoint:fromSelectionWidgetView:inView:`), follows
the finger and the caret (`moveToPoint:withCaretRect:trackingCaret:`) and ends
(`invalidate`). It needs the start, the moves and the end of a handle drag from the text control,
the same hook as the Android magnifier (#1794), which is in ferroui-controls and not in the
platform crate. It is left to that hook: once the hook exists, the iOS side is the three calls
above on iOS 17 and later, checked on the simulator for whether the loupe shows the Metal layer's
content. Before iOS 17 there is no public loupe.

## 9. Autofill of text boxes

Text boxes also take part in the autofill of the platform (saved passwords, one-time codes,
contacts and addresses), part of the native OS integration program (#1816, #1817; the design is
in docs/porting/native-os-integration.md, section 3.1). `TextInputOptions.ContentType` says what
a text box holds (`UserName`, `Password`, `NewPassword`, `OneTimeCode`, `Email`, the parts of a
name and of an address); `Autofill.Group` (inherited) makes the text boxes of a panel one form;
`Autofill.IsEnabled="False"` (inherited) keeps a control, a page or a window out. A password box
gives its text to nothing but the password service of the platform.

```xml
<StackPanel Autofill.Group="signin">
  <TextBox TextInputOptions.ContentType="UserName" />
  <PasswordBox TextInputOptions.ContentType="Password" />
  <Button Content="Sign in" IsDefault="True" />
</StackPanel>
```

Running the default button commits the form, so the platform can offer to save the password.
