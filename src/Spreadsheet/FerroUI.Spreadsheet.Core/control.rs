//! Form controls above the cells: check boxes, lists, scroll bars and others, which show the value of
//! a cell and change it.

use crate::formula::Expression;
use crate::style::{Color, Exact, Font, FontScheme};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ControlKind {
    Button,
    DropDown,
    CheckBox,
    SpinButton,
    ListBox,
    OptionButton,
    GroupBox,
    Label,
    ScrollBar,
}

impl ControlKind {
    /// All kinds, in the order of a gallery.
    pub const ALL: [Self; 9] = [
        Self::Button,
        Self::DropDown,
        Self::CheckBox,
        Self::SpinButton,
        Self::ListBox,
        Self::OptionButton,
        Self::GroupBox,
        Self::Label,
        Self::ScrollBar,
    ];

    /// What it is called in a menu.
    pub fn label(self) -> &'static str {
        match self {
            Self::DropDown => "Combo Box",
            Self::SpinButton => "Spin Button",
            _ => self.name(),
        }
    }

    /// What a new one is called, with a number after it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Button => "Button",
            Self::DropDown => "Drop Down",
            Self::CheckBox => "Check Box",
            Self::SpinButton => "Spinner",
            Self::ListBox => "List Box",
            Self::OptionButton => "Option Button",
            Self::GroupBox => "Group Box",
            Self::Label => "Label",
            Self::ScrollBar => "Scroll Bar",
        }
    }

    /// Whether it shows a text of its own.
    pub fn has_text(self) -> bool {
        matches!(self, Self::Button | Self::CheckBox | Self::OptionButton | Self::GroupBox | Self::Label)
    }

    /// Whether a cell can have its value.
    pub fn has_link(self) -> bool {
        !matches!(self, Self::Button | Self::GroupBox | Self::Label)
    }

    /// Whether it shows items that are in cells.
    pub fn has_items(self) -> bool {
        matches!(self, Self::DropDown | Self::ListBox)
    }

    /// Whether its edges can look deep.
    pub fn has_depth(self) -> bool {
        matches!(self, Self::CheckBox | Self::OptionButton | Self::GroupBox | Self::DropDown | Self::ListBox)
    }

    /// Whether its value is a number between two others.
    pub fn has_limits(self) -> bool {
        matches!(self, Self::SpinButton | Self::ScrollBar)
    }
}

/// Whether a check box or an option button is chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CheckState {
    #[default]
    Off,
    On,
    /// Neither: its cell has `#N/A`.
    Mixed,
}

/// How many items of a list box can be chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ListSelection {
    #[default]
    Single,
    /// Each click adds an item, or takes it away.
    Multiple,
    /// As in other lists, by clicks with Ctrl and Shift.
    Extended,
}

/// A form control. What it shows is in [`Workbook::control_value`], as its cell can have another
/// value than the control had when it was used last.
///
/// [`Workbook::control_value`]: crate::Workbook::control_value
#[derive(Clone, Debug, PartialEq)]
pub struct FormControl {
    pub kind: ControlKind,
    pub text: Arc<str>,
    /// The macro that a click runs in Excel, which is not run here.
    pub macro_name: Arc<str>,
    /// The cell with the value. A list with several chosen items has none.
    pub link: Option<Arc<Expression>>,
    /// The cells with the items of a list, or with the text of a label.
    pub source: Option<Arc<Expression>>,
    pub state: CheckState,
    /// Of scroll bars and spin buttons.
    pub value: u32,
    pub minimum: u32,
    pub maximum: u32,
    pub step: u32,
    /// How far a click beside the thumb of a scroll bar goes.
    pub page: u32,
    pub is_horizontal: bool,
    /// How many items an open drop-down shows.
    pub lines: u32,
    /// The places of the chosen items, counted from 0.
    pub selected: Vec<u32>,
    pub selection: ListSelection,
    /// The first item that a list box shows.
    pub first_item: u32,
    /// Items of a list without cells for them.
    pub items: Vec<Arc<str>>,
    pub font: Font,
    /// It has edges that look deep.
    pub has_depth: bool,
}

impl FormControl {
    /// The largest number that a control can have.
    pub const LARGEST: u32 = 30_000;

    pub fn new(kind: ControlKind) -> Self {
        Self {
            kind,
            text: "".into(),
            macro_name: "".into(),
            link: None,
            source: None,
            state: CheckState::Off,
            value: 0,
            minimum: 0,
            maximum: if kind == ControlKind::SpinButton { Self::LARGEST } else { 100 },
            step: 1,
            page: 10,
            is_horizontal: false,
            lines: 8,
            selected: Vec::new(),
            selection: ListSelection::Single,
            first_item: 0,
            items: Vec::new(),
            font: Self::usual_font(kind),
            has_depth: false,
        }
    }

    fn usual_font(kind: ControlKind) -> Font {
        let font = Font { color: Color::BLACK, scheme: FontScheme::None, family: 0, ..Font::default() };
        match kind {
            ControlKind::Button => font,
            _ => Font { name: "Segoe UI".into(), size: Exact(8.0), ..font },
        }
    }

    /// A number as the control can have it.
    pub fn clamp(&self, value: f64) -> u32 {
        let (low, high) = (self.minimum.min(Self::LARGEST), self.maximum.min(Self::LARGEST));
        value.round().clamp(f64::from(low.min(high)), f64::from(high.max(low))) as u32
    }

    /// The formulas of the control.
    pub(crate) fn formulas_mut(&mut self) -> impl Iterator<Item = &mut Arc<Expression>> {
        [&mut self.link, &mut self.source].into_iter().flatten()
    }
}

/// What a control shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ControlValue {
    /// Its own text, or the one of the cell that a label shows.
    pub text: Arc<str>,
    pub state: CheckState,
    pub value: u32,
    pub items: Vec<Arc<str>>,
    /// The places of the chosen items, counted from 0.
    pub selected: Vec<u32>,
}

/// What the user does with a control.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ControlInput {
    /// A click on a check box or an option button.
    Press,
    /// Another number of a scroll bar or a spin button.
    Value(u32),
    /// The items that are chosen now, by their places.
    Items(Vec<u32>),
}
