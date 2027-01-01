//! The formatting of paragraphs, and borders and grounds wherever they are.

use super::chars::Change;
use super::{Reader, State};
use crate::props::*;
use crate::rtf::words::{self, value_of};
use crate::Str;
use std::sync::Arc;

/// The formatting of a paragraph at a place in the file.
#[derive(Clone, Debug, Default)]
pub(super) struct Par {
    pub props: ParagraphProps,
    in_table: bool,
    nesting: usize,
    /// The sides of the page, which files for old programs give, and those of the text.
    left: Option<i32>,
    right: Option<i32>,
    start: Option<i32>,
    end: Option<i32>,
    line: i32,
    line_is_multiple: bool,
    tab: (Option<TabKind>, Option<TabLeader>),
    pub list: Option<i32>,
    pub level: Option<u8>,
    /// The number of a paragraph as files before lists had it.
    pub number: Option<Arc<OldNumber>>,
    change: Option<Change>,
    old: Option<Arc<ParagraphProps>>,
}

/// A number or a bullet that is a property of the paragraph.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(super) struct OldNumber {
    pub is_bullet: bool,
    pub level: u8,
    pub format: Option<NumberFormat>,
    pub start: i32,
    pub font: Option<i32>,
    pub before: Str,
    pub after: Str,
    pub indent: i32,
    /// There is no number, but the paragraph belongs to the list.
    pub goes_on: bool,
}

/// What the words for borders change now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum BorderPlace {
    #[default]
    None,
    Chars,
    Paragraph(Side),
    /// All sides of a paragraph.
    Box,
    Row(Side),
    Cell(Side),
    Page(Side),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    Top,
    Left,
    Bottom,
    Right,
    InsideH,
    InsideV,
    Down,
    Up,
}

impl Par {
    /// How many tables the paragraph is in.
    pub(super) fn depth(&self) -> usize {
        self.nesting.max(usize::from(self.in_table))
    }

    fn frame(&mut self) -> &mut Frame {
        Arc::make_mut(self.props.frame.get_or_insert_default())
    }

    fn borders(&mut self) -> &mut ParagraphBorders {
        Arc::make_mut(self.props.borders.get_or_insert_default())
    }

    fn shading(&mut self) -> &mut Shading {
        self.props
            .shading
            .get_or_insert_with(|| Shading::fill(Color::Auto))
    }

    fn add_tab(&mut self, position: i32, kind: Option<TabKind>) {
        let (own, leader) = std::mem::take(&mut self.tab);
        let tabs = self.props.tabs.get_or_insert_default();
        // No paragraph has as many stops, and each new one is looked for among them.
        if tabs.len() > 200 {
            return;
        }
        let tab = Tab {
            position: position.clamp(-31_680, 31_680),
            kind: kind.or(own).unwrap_or(TabKind::Start),
            leader: leader.unwrap_or(TabLeader::None),
        };
        let at = tabs.partition_point(|known| known.position < tab.position);
        match tabs
            .get_mut(at)
            .filter(|known| known.position == tab.position)
        {
            Some(known) => *known = tab,
            None => tabs.insert(at, tab),
        }
    }
}

/// Twips of an indent or a distance, as far as a page can have them.
fn distance(number: i32) -> i32 {
    number.clamp(-31_680, 31_680)
}

impl Reader {
    fn par(&mut self) -> &mut Par {
        Arc::make_mut(&mut self.state.paragraph)
    }

    /// The formatting a paragraph has where nothing is said.
    pub(super) fn usual_paragraph(&self) -> Par {
        Par {
            props: ParagraphProps {
                widow_control: Some(self.has_widow_control),
                // Files of the word processor say where these are on.
                auto_space_letters: self.states_all.then_some(false),
                auto_space_digits: self.states_all.then_some(false),
                adjust_right_indent: self.states_all.then_some(false),
                ..ParagraphProps::default()
            },
            ..Par::default()
        }
    }

    pub(super) fn paragraph_word(&mut self, word: &str, value: Option<i32>) -> bool {
        let on = value != Some(0);
        let number = value.unwrap_or(0);
        if let Some(alignment) = alignment(word, number) {
            self.par().props.justification = Some(alignment);
            return true;
        }
        match word {
            "pard" => {
                self.state.paragraph = Arc::new(self.usual_paragraph());
                self.border = BorderPlace::None;
                self.builder().is_started = true;
            }
            "s" => {
                let style = self.style_id(super::header::PARAGRAPH, number);
                self.par().props.style = style;
            }
            "intbl" => self.par().in_table = on,
            "itap" => self.par().nesting = usize::try_from(number).unwrap_or(0).min(1000),
            "li" => {
                let par = self.par();
                (par.left, par.start) = (Some(distance(number)), None);
            }
            "ri" => {
                let par = self.par();
                (par.right, par.end) = (Some(distance(number)), None);
            }
            "lin" => self.par().start = Some(distance(number)),
            "rin" => self.par().end = Some(distance(number)),
            "fi" => self.par().props.first_line = Some(distance(number)),
            "culi" => self.par().props.indent_start_chars = nonzero(number),
            "curi" => self.par().props.indent_end_chars = nonzero(number),
            "cufi" => self.par().props.first_line_chars = nonzero(number),
            "indmirror" => self.par().props.mirror_indents = Some(on),
            "sb" => self.par().props.before = Some(distance(number).max(0)),
            "sa" => self.par().props.after = Some(distance(number).max(0)),
            "lisb" => self.par().props.before_lines = nonzero(number),
            "lisa" => self.par().props.after_lines = nonzero(number),
            "sbauto" => self.par().props.before_auto = Some(number == 1),
            "saauto" => self.par().props.after_auto = Some(number == 1),
            "contextualspace" => self.par().props.contextual_spacing = Some(on),
            "sl" => self.par().line = number.clamp(-31_680, 31_680),
            "slmult" => self.par().line_is_multiple = number == 1,
            "ltrpar" => self.par().props.right_to_left = Some(false),
            "rtlpar" => self.par().props.right_to_left = Some(true),
            "keep" => self.par().props.keep_lines = Some(on),
            "keepn" => self.par().props.keep_next = Some(on),
            "pagebb" => self.par().props.page_break_before = Some(on),
            "widctlpar" => self.par().props.widow_control = Some(on),
            "nowidctlpar" => self.par().props.widow_control = Some(false),
            "noline" => self.par().props.suppress_line_numbers = Some(true),
            "hyphpar" => self.par().props.suppress_hyphens = Some(!on),
            "outlinelevel" => {
                self.par().props.outline_level = u8::try_from(number).ok().filter(|l| *l <= 9);
            }
            "nosnaplinegrid" => self.par().props.snap_to_grid = Some(false),
            // What these turn on is on in a document that does not say.
            "wrapdefault" => {
                // It stands in every paragraph, and means something in those with a frame.
                if let Some(frame) = &mut self.par().props.frame {
                    Arc::make_mut(frame).wrap = Some(FrameWrap::Auto);
                }
            }
            "adjustright" => self.par().props.adjust_right_indent = None,
            "absnoovrlp" => self.par().props.suppress_overlap = on.then_some(true),
            "aspalpha" => self.par().props.auto_space_letters = (!on).then_some(false),
            "aspnum" => self.par().props.auto_space_digits = (!on).then_some(false),
            "nocwrap" => self.par().props.word_wrap = Some(false),
            "nooverflow" => self.par().props.overflow_punctuation = Some(false),
            "toplinepunct" => self.par().props.top_line_punctuation = Some(true),
            "faauto" => self.par().props.text_alignment = None,
            "fahang" => self.par().props.text_alignment = Some(TextAlignment::Top),
            "facenter" => self.par().props.text_alignment = Some(TextAlignment::Center),
            "faroman" => self.par().props.text_alignment = Some(TextAlignment::Baseline),
            "favar" => self.par().props.text_alignment = Some(TextAlignment::Bottom),
            "ls" => self.par().list = Some(number),
            "ilvl" => self.par().level = Some(number.clamp(0, 8) as u8),
            "tx" => self.par().add_tab(number, None),
            "tb" => self.par().add_tab(number, Some(TabKind::Bar)),
            "box" => {
                let none = || Some(Border::NONE);
                let borders = self.par().borders();
                (borders.top, borders.left) = (none(), none());
                (borders.bottom, borders.right) = (none(), none());
                self.border = BorderPlace::Box;
            }
            "brdrt" => self.paragraph_side(Side::Top),
            "brdrl" => self.paragraph_side(Side::Left),
            "brdrb" => self.paragraph_side(Side::Bottom),
            "brdrr" => self.paragraph_side(Side::Right),
            "brdrbtw" => self.paragraph_side(Side::InsideH),
            "brdrbar" => self.paragraph_side(Side::InsideV),
            "cbpat" => {
                let color = self.color(number).unwrap_or_default();
                self.par().shading().fill = color;
            }
            "cfpat" => {
                let color = self.color(number).unwrap_or_default();
                self.par().shading().color = color;
            }
            "shading" => self.par().shading().pattern = words::pattern_of(number),
            "prauth" => self.par().change.get_or_insert_default().author = number,
            "prdate" => self.par().change.get_or_insert_default().date = number,
            _ => {
                if let Some(kind) = value_of(words::TAB_KINDS, word) {
                    self.par().tab.0 = Some(kind);
                } else if let Some(leader) = value_of(words::TAB_LEADERS, word) {
                    self.par().tab.1 = Some(leader);
                } else if let Some(pattern) = word
                    .strip_prefix("bg")
                    .and_then(|name| value_of(words::PATTERNS, name))
                {
                    self.par().shading().pattern = pattern;
                } else {
                    return self.border_word(word, number) || self.frame_word(word, value);
                }
            }
        }
        true
    }

    fn paragraph_side(&mut self, side: Side) {
        self.border = BorderPlace::Paragraph(side);
        self.edit_border(|border| *border = Border::NONE);
    }

    fn border_word(&mut self, word: &str, number: i32) -> bool {
        if let Some(kind) = value_of(words::BORDERS, word) {
            if word == "brdrtbl" && matches!(self.border, BorderPlace::Cell(_)) {
                self.drop_cell_border();
            } else {
                self.edit_border(|border| {
                    // The word for a shadow comes before or behind the one for the line.
                    border.kind = kind;
                    if border.size == 0 && border.is_visible() {
                        border.size = if word == "brdrhair" { 2 } else { 4 };
                    }
                });
            }
            return true;
        }
        match word {
            // Twentieths of a point become eighths of one.
            "brdrw" => {
                let size = (number.clamp(0, 1638) * 2 + 2) / 5;
                self.edit_border(|border| border.size = size as u16);
            }
            "brdrcf" => {
                let color = self.color(number).unwrap_or_default();
                self.edit_border(|border| border.color = color);
            }
            "brsp" => {
                let space = (number.clamp(0, 31_680) / 20) as u16;
                self.edit_border(|border| border.space = space);
            }
            "brdrsh" => self.edit_border(|border| {
                border.shadow = true;
                if !border.is_visible() {
                    (border.kind, border.size) = (BorderKind::Single, border.size.max(4));
                }
            }),
            "brdrframe" => self.edit_border(|border| border.frame = true),
            "brdrart" => {
                let name = words::border_art(number);
                self.edit_border(|border| {
                    border.art = name.map(Str::from);
                    border.kind = BorderKind::Single;
                });
            }
            _ => return false,
        }
        true
    }

    /// Changes the border the words are about.
    pub(super) fn edit_border(&mut self, change: impl Fn(&mut Border)) {
        let edit = |slot: &mut Option<Border>| change(slot.get_or_insert(Border::NONE));
        match self.border {
            BorderPlace::None => {}
            BorderPlace::Chars => {
                let chars = Arc::make_mut(&mut self.state.chars);
                edit(&mut chars.props.border);
            }
            BorderPlace::Box => {
                let borders = self.par().borders();
                edit(&mut borders.top);
                edit(&mut borders.left);
                edit(&mut borders.bottom);
                edit(&mut borders.right);
            }
            BorderPlace::Paragraph(side) => {
                let borders = self.par().borders();
                edit(match side {
                    Side::Top => &mut borders.top,
                    Side::Left => &mut borders.left,
                    Side::Bottom => &mut borders.bottom,
                    Side::Right => &mut borders.right,
                    Side::InsideV => &mut borders.bar,
                    _ => &mut borders.between,
                });
            }
            BorderPlace::Row(side) => {
                let row = Arc::make_mut(&mut self.row);
                let borders = Arc::make_mut(row.table.borders.get_or_insert_default());
                edit(table_side(borders, side));
            }
            BorderPlace::Cell(side) => {
                let row = Arc::make_mut(&mut self.row);
                let borders = Arc::make_mut(row.next.props.borders.get_or_insert_default());
                edit(table_side(borders, side));
            }
            BorderPlace::Page(side) => {
                let borders = self.page_borders();
                edit(match side {
                    Side::Top => &mut borders.top,
                    Side::Left => &mut borders.left,
                    Side::Bottom => &mut borders.bottom,
                    _ => &mut borders.right,
                });
            }
        }
    }

    fn drop_cell_border(&mut self) {
        let BorderPlace::Cell(side) = self.border else {
            return;
        };
        let row = Arc::make_mut(&mut self.row);
        if let Some(borders) = &mut row.next.props.borders {
            *table_side(Arc::make_mut(borders), side) = None;
        }
    }

    fn frame_word(&mut self, word: &str, value: Option<i32>) -> bool {
        let number = value.unwrap_or(0);
        let far = |number: i32| Some(number.clamp(-31_680, 31_680));
        if let Some((is_vertical, align)) = frame_align(word) {
            let frame = self.par().frame();
            if is_vertical {
                frame.y_align = Some(align);
            } else {
                frame.x_align = Some(align);
            }
            return true;
        }
        match word {
            "absw" => self.par().frame().width = far(number),
            "absh" => {
                let frame = self.par().frame();
                if number != 0 {
                    frame.height = far(number.saturating_abs());
                    frame.height_rule = Some(if number < 0 {
                        LineRule::Exact
                    } else {
                        LineRule::AtLeast
                    });
                }
            }
            "posx" | "posnegx" => self.par().frame().x = far(number),
            "posy" | "posnegy" => self.par().frame().y = far(number),
            "phmrg" => self.par().frame().horizontal_anchor = Some(HorizontalAnchor::Margin),
            "phpg" => self.par().frame().horizontal_anchor = Some(HorizontalAnchor::Page),
            "phcol" => self.par().frame().horizontal_anchor = Some(HorizontalAnchor::Text),
            "pvmrg" => self.par().frame().vertical_anchor = Some(VerticalAnchor::Margin),
            "pvpg" => self.par().frame().vertical_anchor = Some(VerticalAnchor::Page),
            "pvpara" => self.par().frame().vertical_anchor = Some(VerticalAnchor::Text),
            "dxfrtext" => {
                let frame = self.par().frame();
                frame.horizontal_space = frame.horizontal_space.or(far(number));
                frame.vertical_space = frame.vertical_space.or(far(number));
            }
            "frmtxlrtb" => self.par().props.text_direction = None,
            "frmtxtbrl" => self.par().props.text_direction = Some(TextDirection::TbRl),
            "frmtxbtlr" => self.par().props.text_direction = Some(TextDirection::BtLr),
            "frmtxlrtbv" => self.par().props.text_direction = Some(TextDirection::LrTbV),
            "frmtxtbrlv" => self.par().props.text_direction = Some(TextDirection::TbRlV),
            "dfrmtxtx" => self.par().frame().horizontal_space = far(number),
            "dfrmtxty" => self.par().frame().vertical_space = far(number),
            "nowrap" => self.par().frame().wrap = Some(FrameWrap::NotBeside),
            "overlay" => self.par().frame().wrap = Some(FrameWrap::None),
            "wraparound" => self.par().frame().wrap = Some(FrameWrap::Around),
            "wraptight" => self.par().frame().wrap = Some(FrameWrap::Tight),
            "wrapthrough" => self.par().frame().wrap = Some(FrameWrap::Through),
            "abslock" => self.par().frame().anchor_lock = number != 0,
            "dropcapli" => self.par().frame().lines = Some(number.clamp(1, 10)),
            "dropcapt" => {
                self.par().frame().drop_cap = match number {
                    1 => Some(DropCap::Drop),
                    2 => Some(DropCap::Margin),
                    _ => None,
                };
            }
            _ => return false,
        }
        true
    }

    /// Takes what a group of old properties says.
    pub(super) fn set_old_paragraph(&mut self, inner: &State) {
        let old = Arc::new(self.paragraph_props(&inner.paragraph));
        self.par().old = Some(old);
    }

    /// Makes the number of a paragraph the one a group describes.
    pub(super) fn set_number(&mut self, number: OldNumber) {
        self.par().number = Some(Arc::new(number));
    }

    /// The properties of a paragraph as the document has them.
    pub(super) fn paragraph_props(&self, par: &Par) -> ParagraphProps {
        let mut props = par.props.clone();
        let is_mirrored = props.right_to_left == Some(true);
        let (left, right) = if is_mirrored {
            (par.right, par.left)
        } else {
            (par.left, par.right)
        };
        props.indent_start = par.start.or(left);
        props.indent_end = par.end.or(right);
        if is_mirrored {
            // Left and right are the sides of the page here, and start and end in a document.
            props.justification = props.justification.map(|own| match own {
                Justification::Start => Justification::End,
                Justification::End => Justification::Start,
                other => other,
            });
        }
        if par.line != 0 {
            let (line, rule) = match par.line {
                line if par.line_is_multiple => (line.abs(), LineRule::Auto),
                line if line < 0 => (-line, LineRule::Exact),
                line => (line, LineRule::AtLeast),
            };
            props.line = Some(line);
            props.line_rule = Some(rule);
        }
        if let Some(shading) = props.shading {
            let shows = shading.pattern.density() > 0 || shading.fill != Color::Auto;
            props.shading = shows.then_some(shading);
        }
        if let Some(frame) = &props.frame {
            // The distance from the text alone makes no frame.
            let is_placed = frame.width.is_some()
                || frame.height.is_some()
                || frame.x.is_some()
                || frame.y.is_some()
                || frame.x_align.is_some()
                || frame.y_align.is_some()
                || frame.drop_cap.is_some()
                || frame.horizontal_anchor.is_some()
                || frame.vertical_anchor.is_some();
            if !is_placed {
                props.frame = None;
            }
        }
        let known = |list: &i32| *list == 0 || self.lists.contains_key(list);
        props.list = par.list.filter(known).map(|list| ListRef {
            list: Some(list),
            level: Some(par.level.unwrap_or(0)),
        });
        if let (Some(change), Some(old)) = (par.change, &par.old) {
            props.change = Some(Arc::new(PropertyChange {
                author: self.author(change),
                old: old.clone(),
            }));
        }
        props
    }

    /// The properties of the paragraph that ends now.
    pub(super) fn current_paragraph(&mut self) -> Arc<ParagraphProps> {
        let par = self.state.paragraph.clone();
        let known = self
            .last_paragraph
            .as_ref()
            .filter(|(known, _)| Arc::ptr_eq(known, &par))
            .map(|(_, props)| props.clone());
        if let Some(props) = known.filter(|_| par.number.is_none()) {
            return props;
        }
        let mut props = self.paragraph_props(&par);
        if let Some(number) = par.number.as_ref().filter(|_| props.list.is_none()) {
            props.list = self.old_list(number);
        } else {
            self.old_list_ends();
        }
        let props = self.paragraphs.get(props);
        self.last_paragraph = Some((par, props.clone()));
        props
    }
}

pub(super) fn table_side(borders: &mut TableBorders, side: Side) -> &mut Option<Border> {
    match side {
        Side::Top => &mut borders.top,
        Side::Left => &mut borders.left,
        Side::Bottom => &mut borders.bottom,
        Side::Right => &mut borders.right,
        Side::InsideH => &mut borders.inside_h,
        Side::InsideV => &mut borders.inside_v,
        Side::Down => &mut borders.down,
        Side::Up => &mut borders.up,
    }
}

fn nonzero(number: i32) -> Option<i32> {
    Some(number).filter(|number| *number != 0)
}

fn alignment(word: &str, number: i32) -> Option<Justification> {
    if word == "qk" {
        return Some(match number {
            0..5 => Justification::LowKashida,
            5..15 => Justification::MediumKashida,
            _ => Justification::HighKashida,
        });
    }
    value_of(words::ALIGNMENTS, word)
}

/// How a frame or a table with text around it is aligned: whether up and down, and where.
pub(super) fn frame_align(word: &str) -> Option<(bool, AnchorAlign)> {
    Some(match word {
        "posxl" => (false, AnchorAlign::Left),
        "posxc" => (false, AnchorAlign::Center),
        "posxr" => (false, AnchorAlign::Right),
        "posxi" => (false, AnchorAlign::Inside),
        "posxo" => (false, AnchorAlign::Outside),
        "posyt" => (true, AnchorAlign::Top),
        "posyc" => (true, AnchorAlign::Center),
        "posyb" => (true, AnchorAlign::Bottom),
        "posyin" => (true, AnchorAlign::Inside),
        "posyout" => (true, AnchorAlign::Outside),
        "posyil" => (true, AnchorAlign::Inline),
        _ => return None,
    })
}
