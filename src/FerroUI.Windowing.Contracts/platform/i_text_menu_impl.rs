//! The text menu of the platform: the floating text toolbar of Android, the edit menu of iOS, the
//! context menu of a text view on macOS and of an edit control on Windows (docs/porting/
//! native-text-services.md, #1792). An optional feature of the platform implementation of a top
//! level; a platform without it keeps the text menus of the framework.

use ferroui_geometry::{Point, Rect};
use std::rc::Rc;

/// The commands of a text menu that the text control runs.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TextMenuCommand {
    Cut,
    Copy,
    Paste,
    SelectAll,
    Undo,
    Redo,
    /// Deletes the selection.
    Delete,
    /// Replaces the selection with the text: the result of an action of the platform (a text
    /// action of another application, a correction).
    Replace(String),
}

/// The commands a text control can run now, as a set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TextMenuCommands(u8);

impl TextMenuCommands {
    pub const NONE: Self = Self(0);
    pub const CUT: Self = Self(1);
    pub const COPY: Self = Self(1 << 1);
    pub const PASTE: Self = Self(1 << 2);
    pub const SELECT_ALL: Self = Self(1 << 3);
    pub const UNDO: Self = Self(1 << 4);
    pub const REDO: Self = Self(1 << 5);
    pub const DELETE: Self = Self(1 << 6);

    /// Whether every command of `other` is in the set.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The set with `other` added when `condition` holds.
    pub const fn with(self, other: Self, condition: bool) -> Self {
        if condition { Self(self.0 | other.0) } else { self }
    }
}

impl std::ops::BitOr for TextMenuCommands {
    type Output = Self;
    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// How a text menu was asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextMenuKind {
    /// By touch (a double tap, a long press, a tap on the selection or the caret handle): a
    /// compact menu beside the anchor, above or below it so that the selection stays visible.
    #[default]
    Touch,
    /// By a pointer's secondary button, the menu key or Shift+F10: a context menu at the anchor's
    /// top-left corner.
    Context,
}

/// What a text control asks the text menu of the platform to show.
#[derive(Clone)]
pub struct TextMenuRequest {
    /// The selection or the caret (or the pointer, for a context menu), in device-independent
    /// pixels of the top level.
    pub anchor: Rect,
    pub kind: TextMenuKind,
    /// The commands the control can run now.
    pub commands: TextMenuCommands,
    /// The selected text, for the actions of the platform on it (Look Up, Translate, Share, the
    /// text actions of other applications); `None` for a password box or an empty selection.
    pub selected_text: Option<String>,
    pub is_read_only: bool,
    /// Runs a command on the control, on the UI thread.
    pub invoked: Rc<dyn Fn(TextMenuCommand)>,
    /// The menu closed, by the user, the platform or `hide`; on the UI thread.
    pub closed: Rc<dyn Fn()>,
}

impl std::fmt::Debug for TextMenuRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextMenuRequest")
            .field("anchor", &self.anchor)
            .field("kind", &self.kind)
            .field("commands", &self.commands)
            .field("has_selected_text", &self.selected_text.is_some())
            .field("is_read_only", &self.is_read_only)
            .finish()
    }
}

/// The text menu of the platform, an optional feature of the platform implementation of a top
/// level. One menu is open at a time: a new `show` replaces the open one.
pub trait ITextMenuImpl {
    /// Shows the menu; `false` when the platform cannot show it now, and the control then shows
    /// its own menu.
    fn show(&self, request: TextMenuRequest) -> bool;
    /// Moves the open menu to a new anchor (the selection moved or was scrolled).
    fn update_anchor(&self, anchor: Rect);
    /// Closes the open menu; its `closed` runs.
    fn hide(&self);
    fn is_open(&self) -> bool;
}

/// The magnifier of the platform over the text while a selection or caret handle is dragged
/// (`android.widget.Magnifier`, #1794). An optional feature of the platform implementation of a
/// top level; without it no magnifier is shown.
pub trait ITextMagnifierImpl {
    /// Shows the magnifier centred on `position` (the text at the dragged handle, in
    /// device-independent pixels of the top level), or moves the shown one there.
    fn show(&self, position: Point);
    /// Hides the magnifier (the drag ended).
    fn hide(&self);
}
