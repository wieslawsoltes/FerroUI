//! What is on a ribbon: its tabs, their groups, and what is in them.

use crate::Host;

/// How large an item is when there is room for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    /// An icon above its text, as high as the group.
    Large,
    /// An icon beside its text.
    Medium,
    /// Only an icon.
    Small,
}

/// Something in a group.
pub enum Item<H: Host> {
    Command(H::Command, Size),
    /// A command with a box before it that is checked.
    Check(H::Command),
    /// A button that opens a menu, a gallery or a palette.
    Flyout(H::Flyout, Size),
    /// A command, and beside it what it can do otherwise.
    Split(H::Command, H::Flyout, Size),
    /// Gives the color that was chosen last, and beside it the others.
    Color(H::Flyout, Size),
    /// A gallery in the ribbon itself.
    Gallery(H::Flyout),
    Number(H::Number),
    Switch(H::Switch),
    Font,
    FontSize,
    /// Items in one line.
    Row(&'static [Item<H>]),
    /// Small buttons that are joined.
    Joined(&'static [Item<H>]),
}

pub struct Group<H: Host> {
    pub name: &'static str,
    /// The icon of the button that the group becomes when there is no room.
    pub icon: &'static str,
    /// How long a group keeps its size when there is less room: the lowest gets smaller first.
    pub rank: i32,
    /// Two lines of small items, in place of columns of three.
    pub has_lines: bool,
    /// What the small button in the corner opens.
    pub more: Option<H::Command>,
    pub items: &'static [Item<H>],
}

/// A group whose items are in columns.
pub const fn group<H: Host>(
    name: &'static str,
    icon: &'static str,
    rank: i32,
    items: &'static [Item<H>],
) -> Group<H> {
    Group {
        name,
        icon,
        rank,
        has_lines: false,
        more: None,
        items,
    }
}

/// A group with two lines of small items.
pub const fn lines<H: Host>(
    name: &'static str,
    icon: &'static str,
    rank: i32,
    items: &'static [Item<H>],
) -> Group<H> {
    let mut group = group(name, icon, rank, items);
    group.has_lines = true;
    group
}

impl<H: Host> Group<H> {
    /// The group with a small button in its corner.
    pub const fn more(mut self, more: H::Command) -> Self {
        self.more = Some(more);
        self
    }
}

pub struct Tab<H: Host> {
    pub id: &'static str,
    pub name: &'static str,
    pub key_tip: &'static str,
    /// What must be selected for the tab to be there.
    pub context: Option<H::Context>,
    pub groups: &'static [Group<H>],
}

/// A tab that is always there.
pub const fn tab<H: Host>(
    id: &'static str,
    name: &'static str,
    key_tip: &'static str,
    groups: &'static [Group<H>],
) -> Tab<H> {
    Tab {
        id,
        name,
        key_tip,
        context: None,
        groups,
    }
}

impl<H: Host> Tab<H> {
    /// The tab as one that is there only while something is selected.
    pub const fn of(mut self, context: H::Context) -> Self {
        self.context = Some(context);
        self
    }
}

/// A whole ribbon.
pub struct Table<H: Host> {
    /// The contexts, in the order of their tabs.
    pub contexts: &'static [H::Context],
    pub tabs: &'static [Tab<H>],
    /// The commands in the title of the window.
    pub quick: &'static [H::Command],
}
