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
| iOS, iPadOS | `UIEditMenuInteraction` (iOS 16): the system edit menu with the standard actions and the suggested ones (Look Up, Translate, Share); `UIMenuController` before iOS 16 | The loupe and the handles of `UITextInteraction` on a `UITextInput` view; haptics through the menu | `UIEditMenuInteraction` from iOS 16; `UIMenuController` for iOS 13 to 15 |
| macOS | The context menu of a text view: an `NSMenu` with the standard edit items, Spelling and Grammar, Substitutions, Transformations, Speech, Services and Look Up | none beyond the menu | - |
| Windows | The context menu of an edit control: Undo, Cut, Copy, Paste, Delete, Select All, Right to left reading order, the input method items; drawn by the system (`TrackPopupMenuEx`) | none | - |
| Linux (X11, Wayland), framebuffer | No text menu service | none | the menus of the port stay |
| Browser | The browser's context menu cannot be opened by a page; on a phone browser, the selection menu belongs to the focused input element | the browser's own, on the input element | investigated in its issue |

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

`TextMenu` in ferroui-controls names no text control. Each text control class states, when it is
initialised, how a control of it shows the platform's menu for a context request and, for a text
box, how it closes the menu it keeps:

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

Where the platform has no text menu (Linux, the framebuffer, the browser until its issue lands),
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
12. #1810 The soft keyboard: the main view of a top level is padded for the part of it the input
    pane covers (`TopLevel.AutoInputPanePadding`, inherited by the main view, on by default; off
    while an `InputPaneAwareDecorator` makes room itself), and the focused text box
    (whole when single-line, the caret line when multi-line) is then scrolled into view above the keyboard.
    The padding is turned on by the platform's input pane when it is created (`InputPaneBase`, or
    `TopLevel::enable_input_pane_padding` for another implementation), so a desktop application
    without an input pane does not link it.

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

