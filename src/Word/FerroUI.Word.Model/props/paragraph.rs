use super::common::*;
use crate::Str;
use std::sync::Arc;

named! {
    pub enum TabKind {
        Clear = "clear",
        Start = "left" | "start",
        Center = "center",
        End = "right" | "end",
        Decimal = "decimal",
        Bar = "bar",
        Number = "num",
    }
}

named! {
    pub enum TabLeader {
        None = "none",
        Dot = "dot",
        Hyphen = "hyphen",
        Underscore = "underscore",
        Heavy = "heavy",
        MiddleDot = "middleDot",
    }
}

/// A tab stop. One of the kind `Clear` takes away a stop of the styles below.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Tab {
    /// Twips from the edge of the text.
    pub position: i32,
    pub kind: TabKind,
    pub leader: TabLeader,
}

named! {
    pub enum LineRule {
        /// 240ths of a line.
        Auto = "auto",
        /// Twips.
        Exact = "exact",
        /// Twips.
        AtLeast = "atLeast",
    }
}

/// The level of the list a paragraph is in. List 0 means none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ListRef {
    pub list: Option<i32>,
    pub level: Option<u8>,
}

/// The borders of a paragraph.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ParagraphBorders {
    pub top: Option<Border>,
    pub left: Option<Border>,
    pub bottom: Option<Border>,
    pub right: Option<Border>,
    pub between: Option<Border>,
    pub bar: Option<Border>,
}

named! {
    pub enum HorizontalAnchor { Text = "text", Margin = "margin", Page = "page", }
}
named! {
    pub enum VerticalAnchor { Text = "text", Margin = "margin", Page = "page", }
}
named! {
    pub enum AnchorAlign {
        Left = "left",
        Center = "center",
        Right = "right",
        Inside = "inside",
        Outside = "outside",
        Inline = "inline",
        Top = "top",
        Bottom = "bottom",
    }
}
named! {
    pub enum FrameWrap {
        Auto = "auto",
        NotBeside = "notBeside",
        Around = "around",
        Tight = "tight",
        Through = "through",
        None = "none",
    }
}
named! {
    pub enum DropCap { None = "none", Drop = "drop", Margin = "margin", }
}

/// A paragraph taken out of the text: a frame or a large first letter.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Frame {
    pub drop_cap: Option<DropCap>,
    /// The height of the letter in lines.
    pub lines: Option<i32>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub height_rule: Option<LineRule>,
    pub horizontal_space: Option<i32>,
    pub vertical_space: Option<i32>,
    pub wrap: Option<FrameWrap>,
    pub horizontal_anchor: Option<HorizontalAnchor>,
    pub vertical_anchor: Option<VerticalAnchor>,
    pub x: Option<i32>,
    pub x_align: Option<AnchorAlign>,
    pub y: Option<i32>,
    pub y_align: Option<AnchorAlign>,
    pub anchor_lock: bool,
}

named! {
    /// Where characters of different height are aligned on a line.
    pub enum TextAlignment {
        Auto = "auto",
        Top = "top",
        Center = "center",
        Baseline = "baseline",
        Bottom = "bottom",
    }
}

properties! {
    /// The properties of paragraphs.
    pub struct ParagraphProps {
        style: Str,
        keep_next: bool,
        keep_lines: bool,
        page_break_before: bool,
        frame: Arc<Frame>,
        widow_control: bool,
        list: ListRef,
        suppress_line_numbers: bool,
        borders: Arc<ParagraphBorders>,
        shading: Shading,
        /// In the order of their positions.
        tabs: Vec<Tab>,
        suppress_hyphens: bool,
        kinsoku: bool,
        word_wrap: bool,
        overflow_punctuation: bool,
        top_line_punctuation: bool,
        auto_space_letters: bool,
        auto_space_digits: bool,
        right_to_left: bool,
        adjust_right_indent: bool,
        snap_to_grid: bool,
        /// Twips above the paragraph.
        before: i32,
        /// Hundredths of a line.
        before_lines: i32,
        before_auto: bool,
        after: i32,
        after_lines: i32,
        after_auto: bool,
        line: i32,
        line_rule: LineRule,
        /// Twips from the edge at which lines start.
        indent_start: i32,
        /// Hundredths of a character.
        indent_start_chars: i32,
        indent_end: i32,
        indent_end_chars: i32,
        /// Negative for a first line that begins before the others.
        first_line: i32,
        first_line_chars: i32,
        contextual_spacing: bool,
        mirror_indents: bool,
        suppress_overlap: bool,
        justification: Justification,
        text_direction: TextDirection,
        text_alignment: TextAlignment,
        textbox_tight_wrap: Str,
        /// 0 to 8 for headings, 9 for body text.
        outline_level: u8,
        /// What is under the heading is not shown when the document is opened.
        collapsed: bool,
        div_id: Str,
        conditional_style: Str,
        change: Arc<PropertyChange<ParagraphProps>>,
    }
}

impl ParagraphProps {
    /// Lays properties over these as [`apply`](Self::apply) does, and the tabs and the list one by
    /// one: a style adds tabs to those of the style it is based on.
    pub fn apply_over(&mut self, over: &Self) {
        let tabs = self.tabs.take();
        let list = self.list;
        let borders = self.borders.clone();
        self.apply(over);
        self.tabs = merge_tabs(tabs, over.tabs.as_deref());
        if let (Some(below), Some(list)) = (list, &mut self.list) {
            list.list = list.list.or(below.list);
            list.level = list.level.or(below.level);
        }
        if let (Some(below), Some(borders)) = (borders, &mut self.borders) {
            if !Arc::ptr_eq(&below, borders) {
                let over = borders.clone();
                let borders = Arc::make_mut(borders);
                borders.top = over.top.clone().or_else(|| below.top.clone());
                borders.left = over.left.clone().or_else(|| below.left.clone());
                borders.bottom = over.bottom.clone().or_else(|| below.bottom.clone());
                borders.right = over.right.clone().or_else(|| below.right.clone());
                borders.between = over.between.clone().or_else(|| below.between.clone());
                borders.bar = over.bar.clone().or_else(|| below.bar.clone());
            }
        }
    }
}

fn merge_tabs(below: Option<Vec<Tab>>, over: Option<&[Tab]>) -> Option<Vec<Tab>> {
    let Some(over) = over else { return below };
    let mut tabs = below.unwrap_or_default();
    for tab in over {
        tabs.retain(|known| known.position != tab.position);
        tabs.push(*tab);
    }
    tabs.sort_by_key(|tab| tab.position);
    Some(tabs)
}
