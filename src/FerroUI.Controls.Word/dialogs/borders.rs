//! Lines around text, paragraphs, cells and pages, and the ground behind them.

use super::form::{
    above, column, grid, heading, nothing, row, tabs, Check, Choice, Form, Number, Picked, Swatch,
    View,
};
use super::measure::Unit;
use super::page::{page_borders, with_page_borders};
use super::preview::{filled_page, Preview};
use super::DialogButtons;
use crate::canvas::pen;
use crate::session::WordSession;
use ferroui_base::media::DrawingContext;
use ferroui_base::{Point, Rect};
use ferroui_controls_office::SceneTarget;
use ferroui_word_layout::BORDER_PICTURES;
use ferroui_word_model::edit::{Editor, SectionScope, Selection, Side};
use ferroui_word_model::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const KINDS: [(BorderKind, &str); 24] = [
    (BorderKind::Single, "Single"),
    (BorderKind::Dotted, "Dotted"),
    (BorderKind::DashSmallGap, "Dashed, small gaps"),
    (BorderKind::Dashed, "Dashed, large gaps"),
    (BorderKind::DotDash, "Dot and dash"),
    (BorderKind::DotDotDash, "Two dots and dash"),
    (BorderKind::Double, "Double"),
    (BorderKind::Triple, "Triple"),
    (BorderKind::ThinThickSmallGap, "Thin and thick, small gap"),
    (BorderKind::ThickThinSmallGap, "Thick and thin, small gap"),
    (
        BorderKind::ThinThickThinSmallGap,
        "Thin, thick and thin, small gap",
    ),
    (BorderKind::ThinThickMediumGap, "Thin and thick"),
    (BorderKind::ThickThinMediumGap, "Thick and thin"),
    (BorderKind::ThinThickThinMediumGap, "Thin, thick and thin"),
    (BorderKind::ThinThickLargeGap, "Thin and thick, large gap"),
    (BorderKind::ThickThinLargeGap, "Thick and thin, large gap"),
    (
        BorderKind::ThinThickThinLargeGap,
        "Thin, thick and thin, large gap",
    ),
    (BorderKind::Wave, "Wave"),
    (BorderKind::DoubleWave, "Double wave"),
    (BorderKind::DashDotStroked, "Slanted dashes"),
    (BorderKind::ThreeDEmboss, "Raised"),
    (BorderKind::ThreeDEngrave, "Sunken"),
    (BorderKind::Outset, "Outset"),
    (BorderKind::Inset, "Inset"),
];

/// A line, or a row of pictures around a page by its name in the file.
#[derive(Clone, Copy, PartialEq)]
enum Pattern {
    Line(BorderKind),
    Pictures(&'static str),
}

impl Pattern {
    fn of(border: &Border) -> Self {
        let pictures = border.art.as_deref();
        let known = BORDER_PICTURES
            .iter()
            .find(|(name, _)| Some(*name) == pictures);
        known.map_or(Self::Line(border.kind), |(name, _)| Self::Pictures(name))
    }

    /// The patterns with their names. Only pages have pictures around them.
    fn all(has_pictures: bool) -> Vec<(Self, String)> {
        let lines = KINDS.map(|(kind, name)| (Self::Line(kind), name.to_owned()));
        let pictures = BORDER_PICTURES.iter().filter(|_| has_pictures);
        let pictures = pictures.map(|(name, shown)| (Self::Pictures(name), (*shown).to_owned()));
        lines.into_iter().chain(pictures).collect()
    }
}

/// Draws a pattern for the list.
fn draw_pattern(
    session: &WordSession,
    pattern: &Pattern,
    context: &mut DrawingContext,
    area: Rect,
) {
    match pattern {
        Pattern::Line(kind) => draw_line(kind, context, area),
        Pattern::Pictures(name) => {
            let (size, gray) = (area.height, [0x70; 3]);
            let scene = session.painter().border_row(name, area.width, size, gray);
            let state =
                context.push_transform(ferroui_base::Matrix::create_translation(area.x, area.y));
            scene.draw(&mut SceneTarget::new(context));
            context.pop(state);
        }
    }
}

/// Draws a line of a border for the list.
fn draw_line(kind: &BorderKind, context: &mut DrawingContext, area: Rect) {
    use BorderKind::*;
    let color = 0xFF70_7070;
    let middle = (area.y + area.height / 2.0).floor() + 0.5;
    let (left, right) = (area.x, area.right());
    let straight = |context: &mut DrawingContext, offset: f64, width: f64| {
        let y = middle + offset;
        context.draw_line(
            &pen(color, width),
            Point::new(left, y),
            Point::new(right, y),
        );
    };
    let stripes: &[(f64, f64)] = match kind {
        Dotted | DashSmallGap | Dashed | DotDash | DotDotDash | DashDotStroked => {
            let dashes: &[f64] = match kind {
                Dotted => &[2.0, 2.0],
                DashSmallGap => &[6.0, 2.0],
                Dashed => &[6.0, 5.0],
                DotDash => &[2.0, 3.0, 8.0, 3.0],
                DotDotDash => &[2.0, 2.0, 2.0, 3.0, 8.0, 3.0],
                _ => &[8.0, 2.0, 3.0, 2.0],
            };
            let width = if *kind == DashDotStroked { 3.0 } else { 1.5 };
            let mut x = left;
            for (index, length) in dashes.iter().cycle().enumerate() {
                if x >= right {
                    return;
                }
                if index % 2 == 0 {
                    let end = (x + length).min(right);
                    let (from, to) = (Point::new(x, middle), Point::new(end, middle));
                    context.draw_line(&pen(color, width), from, to);
                }
                x += length;
            }
            return;
        }
        Wave | DoubleWave => {
            let lines: &[f64] = if *kind == Wave { &[0.0] } else { &[-2.0, 2.0] };
            for line in lines {
                let (mut x, mut up) = (left, true);
                while x + 3.0 <= right {
                    let rise = if up { 1.5 } else { -1.5 };
                    let from = Point::new(x, middle + line + rise);
                    let to = Point::new(x + 3.0, middle + line - rise);
                    context.draw_line(&pen(color, 1.0), from, to);
                    (x, up) = (x + 3.0, !up);
                }
            }
            return;
        }
        Double => &[(-1.5, 1.0), (1.5, 1.0)],
        Triple => &[(-3.0, 1.0), (0.0, 1.0), (3.0, 1.0)],
        ThinThickSmallGap => &[(-3.0, 1.0), (0.5, 3.0)],
        ThickThinSmallGap => &[(-0.5, 3.0), (3.0, 1.0)],
        ThinThickThinSmallGap => &[(-3.5, 1.0), (0.0, 3.0), (3.5, 1.0)],
        ThinThickMediumGap => &[(-3.0, 1.0), (1.0, 2.0)],
        ThickThinMediumGap => &[(-1.0, 2.0), (3.0, 1.0)],
        ThinThickThinMediumGap => &[(-4.0, 1.0), (0.0, 2.0), (4.0, 1.0)],
        ThinThickLargeGap => &[(-4.0, 1.0), (2.5, 2.0)],
        ThickThinLargeGap => &[(-2.5, 2.0), (4.0, 1.0)],
        ThinThickThinLargeGap => &[(-5.0, 1.0), (0.0, 2.0), (5.0, 1.0)],
        ThreeDEmboss | Outset => &[(0.0, 3.0), (2.0, 1.0)],
        ThreeDEngrave | Inset => &[(-2.0, 1.0), (0.0, 3.0)],
        _ => &[(0.0, 1.5)],
    };
    for (offset, width) in stripes {
        straight(context, *offset, *width);
    }
}

/// What the lines and the ground are for.
#[derive(Clone, Copy, PartialEq)]
enum Ground {
    Text,
    Paragraph,
    Cell,
    Table,
}

/// The settings that set several lines at once.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Preset {
    None,
    Box,
    /// All lines, with the same one inside.
    All,
    /// A frame of the chosen line with thin lines inside.
    Grid,
    Shadow,
    Custom,
}

const SIDES: [(Side, &str); 8] = [
    (Side::Top, "Top"),
    (Side::Bottom, "Bottom"),
    (Side::Left, "Left"),
    (Side::Right, "Right"),
    (Side::InsideHorizontal, "Inside horizontal"),
    (Side::InsideVertical, "Inside vertical"),
    (Side::Down, "Diagonal down"),
    (Side::Up, "Diagonal up"),
];

/// The size in points of the pictures for the thinnest line.
const PICTURE: u16 = 7;

/// The lines and the fields that change them.
pub(super) struct Lines {
    preset: Choice<Preset>,
    kind: Choice<Pattern>,
    color: Swatch,
    width: Choice<u16>,
    checks: Vec<(Side, Check)>,
    /// The lines that are there, and whether they were changed.
    now: RefCell<[(Option<Border>, bool); 8]>,
    last: Cell<Option<Preset>>,
    /// What the checks showed at last, to see which of them was used.
    shown: RefCell<Vec<Option<bool>>>,
    last_pen: RefCell<Border>,
}

impl Lines {
    pub fn new(
        form: &Rc<Form>,
        sides: &[Side],
        presets: &[(Preset, &str)],
        now: [Option<Border>; 8],
        has_pictures: bool,
    ) -> Self {
        let first = now.iter().flatten().find(|border| border.is_visible());
        let usual = Border::single(4, Color::Auto);
        let first = first.unwrap_or(&usual);
        let session = form.session.clone();
        let draw = move |pattern: &Pattern, context: &mut DrawingContext, area: Rect| {
            draw_pattern(&session, pattern, context, area);
        };
        let patterns = Pattern::all(has_pictures);
        let kind = form.picture_choice(patterns, Some(&Pattern::of(first)), draw);
        let color = form.color(Some(first.color), Some([0, 0, 0]), None);
        let widths: [(u16, &str); 9] = [
            (2, "\u{BC} pt"),
            (4, "\u{BD} pt"),
            (6, "\u{BE} pt"),
            (8, "1 pt"),
            (12, "1\u{BD} pt"),
            (18, "2\u{BC} pt"),
            (24, "3 pt"),
            (36, "4\u{BD} pt"),
            (48, "6 pt"),
        ];
        let now_size = match first.art {
            Some(_) => first.size.saturating_sub(PICTURE) * 2,
            None => first.size,
        };
        let size = widths
            .iter()
            .map(|(size, _)| *size)
            .min_by_key(|size| size.abs_diff(now_size));
        let width = form.choice(&widths, size.as_ref());
        let is_on = |side: &Side| {
            let index = SIDES.iter().position(|(known, _)| known == side)?;
            Some(now[index].as_ref().is_some_and(Border::is_visible))
        };
        let checks: Vec<(Side, Check)> = SIDES
            .iter()
            .filter(|(side, _)| sides.contains(side))
            .map(|(side, name)| (*side, form.check(name, is_on(side))))
            .collect();
        let has_lines = checks.iter().any(|(_, check)| check.is_on());
        let preset = form.choice(
            presets,
            Some(&if has_lines {
                Preset::Custom
            } else {
                Preset::None
            }),
        );
        let this = Self {
            last: Cell::new(preset.get()),
            shown: RefCell::new(checks.iter().map(|(_, check)| check.get()).collect()),
            last_pen: RefCell::new(first.clone()),
            preset,
            kind,
            color,
            width,
            checks,
            now: RefCell::new(now.map(|border| (border, false))),
        };
        *this.last_pen.borrow_mut() = this.pen();
        this
    }

    /// The line that the fields describe.
    fn pen(&self) -> Border {
        let size = self.width.get().unwrap_or(4);
        let color = self.color.color().unwrap_or(Color::Auto);
        match self.kind.get() {
            Some(Pattern::Pictures(name)) => Border {
                kind: BorderKind::Single,
                art: Some(name.into()),
                size: PICTURE + size / 2,
                color,
                ..Border::NONE
            },
            Some(Pattern::Line(kind)) => Border {
                kind,
                ..Border::single(size, color)
            },
            None => Border::single(size, color),
        }
    }

    fn set(&self, side: Side, border: Option<Border>) {
        let index = SIDES.iter().position(|(known, _)| *known == side);
        self.now.borrow_mut()[index.unwrap_or(0)] = (border, true);
    }

    /// Changes the lines as the fields say.
    pub fn settle(&self) {
        let pen = self.pen();
        let preset = self.preset.get();
        let has_new_pen = *self.last_pen.borrow() != pen;
        if preset != self.last.get() || (has_new_pen && preset != Some(Preset::Custom)) {
            for (side, _) in &self.checks {
                let is_outer = Side::OUTSIDE.contains(side);
                let is_inner = Side::INSIDE.contains(side);
                let border = match preset {
                    Some(Preset::Box) => is_outer.then(|| pen.clone()),
                    Some(Preset::Shadow) => is_outer.then(|| Border {
                        shadow: true,
                        ..pen.clone()
                    }),
                    Some(Preset::All) => (is_outer || is_inner).then(|| pen.clone()),
                    Some(Preset::Grid) if is_inner => Some(Border::single(4, pen.color)),
                    Some(Preset::Grid) => is_outer.then(|| pen.clone()),
                    Some(Preset::None) => None,
                    _ => continue,
                };
                self.set(*side, border);
            }
        } else {
            // A side was clicked: it gets the line, or loses its own.
            let shown = self.shown.borrow().clone();
            for ((side, check), old) in self.checks.iter().zip(shown) {
                if check.get() != old {
                    self.set(*side, check.is_on().then(|| pen.clone()));
                    self.preset.set(Some(&Preset::Custom));
                }
            }
        }
        for (side, check) in &self.checks {
            let index = SIDES.iter().position(|(known, _)| known == side);
            let border = &self.now.borrow()[index.unwrap_or(0)];
            let is_on = border.0.as_ref().is_some_and(Border::is_visible);
            if check.get() != Some(is_on) && (border.1 || is_on) {
                check.set(is_on);
            }
        }
        self.last.set(self.preset.get());
        *self.shown.borrow_mut() = self.checks.iter().map(|(_, check)| check.get()).collect();
        *self.last_pen.borrow_mut() = pen;
    }

    pub fn changed(&self) -> Vec<(Side, Option<Border>)> {
        let now = self.now.borrow();
        SIDES
            .iter()
            .zip(now.iter())
            .filter(|(_, (_, changed))| *changed)
            .map(|((side, _), (border, _))| (*side, border.clone()))
            .collect()
    }

    pub fn view(&self) -> View {
        let checks = self.checks.iter().map(|(_, check)| check.view());
        column([
            grid(
                "*,*",
                [
                    above("Setting", self.preset.view()),
                    above("Style", self.kind.view()),
                    above("Width", self.width.view()),
                    above("Color", self.color.view()),
                ],
            ),
            heading("Lines"),
            grid("*,*", checks),
        ])
    }
}

/// The names of the patterns of a ground.
fn patterns() -> Vec<(ShadingPattern, String)> {
    use ShadingPattern::*;
    ShadingPattern::ALL
        .iter()
        .filter(|pattern| **pattern != Nil)
        .map(|pattern| {
            let name = match pattern {
                Clear => "Clear".into(),
                Solid => "Solid (100%)".into(),
                HorzStripe => "Dark horizontal".into(),
                VertStripe => "Dark vertical".into(),
                ReverseDiagStripe => "Dark diagonal down".into(),
                DiagStripe => "Dark diagonal up".into(),
                HorzCross => "Dark grid".into(),
                DiagCross => "Dark trellis".into(),
                ThinHorzStripe => "Light horizontal".into(),
                ThinVertStripe => "Light vertical".into(),
                ThinReverseDiagStripe => "Light diagonal down".into(),
                ThinDiagStripe => "Light diagonal up".into(),
                ThinHorzCross => "Light grid".into(),
                ThinDiagCross => "Light trellis".into(),
                other => format!("{}%", f64::from(other.density()) / 10.0),
            };
            (*pattern, name)
        })
        .collect()
}

/// The fields of a ground.
struct Fill {
    fill: Swatch,
    pattern: Choice<ShadingPattern>,
    color: Swatch,
}

impl Fill {
    fn new(form: &Rc<Form>, now: Option<Shading>) -> Self {
        let none = Shading::fill(Color::Auto);
        let now = now.unwrap_or(none);
        let names = patterns();
        let names: Vec<(ShadingPattern, &str)> = names
            .iter()
            .map(|(pattern, name)| (*pattern, name.as_str()))
            .collect();
        Self {
            fill: form.color(Some(now.fill), None, Some("No Color")),
            pattern: form.choice(&names, Some(&now.pattern)),
            color: form.color(Some(now.color), Some([0, 0, 0]), None),
        }
    }

    /// The ground that was chosen. The inner one is absent when there is none any more.
    fn changed(&self) -> Option<Option<Shading>> {
        let is_changed = self.fill.changed().is_some()
            || self.pattern.changed().is_some()
            || self.color.changed().is_some();
        is_changed.then(|| {
            let shading = Shading {
                pattern: self.pattern.get().unwrap_or(ShadingPattern::Clear),
                color: self.color.color().unwrap_or(Color::Auto),
                fill: match self.fill.get() {
                    Some(Picked::Color(color)) => color,
                    _ => Color::Auto,
                },
            };
            let is_none = shading.pattern == ShadingPattern::Clear && shading.fill == Color::Auto;
            (!is_none).then_some(shading)
        })
    }

    fn view(&self) -> View {
        column([
            above("Fill", self.fill.view()),
            heading("Pattern"),
            grid(
                "*,*",
                [
                    above("Style", self.pattern.view()),
                    above("Color", self.color.view()),
                ],
            ),
        ])
    }
}

/// The lines and the ground that the selection has for a target.
fn known(editor: &mut Editor, ground: Ground) -> ([Option<Border>; 8], Option<Shading>) {
    let format = editor.format();
    match ground {
        Ground::Text => {
            let border = format.run.border.filter(Border::is_visible);
            let all = || border.clone();
            (
                [all(), all(), all(), all(), None, None, None, None],
                format.run.shading,
            )
        }
        Ground::Paragraph => {
            let borders = format.paragraph.borders.unwrap_or_default();
            let borders = (*borders).clone();
            (
                [
                    borders.top,
                    borders.bottom,
                    borders.left,
                    borders.right,
                    borders.between,
                    None,
                    None,
                    None,
                ],
                format.paragraph.shading,
            )
        }
        Ground::Cell | Ground::Table => {
            let cells = editor.selected_cells();
            let table = cells.as_ref().and_then(|cells| {
                let story = editor.document().story(cells.story)?;
                story.table(&cells.table).cloned()
            });
            let (Some(table), Some(cells)) = (table, cells) else {
                return Default::default();
            };
            let mut lines = TableBorders::default();
            let style = table.props.style.as_deref().map(|id| {
                editor.document().styles.chain(id).into_iter().rev().fold(
                    TableProps::default(),
                    |mut all, style| {
                        all.apply_over(&style.props.table);
                        all
                    },
                )
            });
            if let Some(borders) = style.as_ref().and_then(|style| style.borders.as_ref()) {
                lines.apply(borders);
            }
            if let Some(borders) = &table.props.borders {
                lines.apply(borders);
            }
            let mut shading = None;
            if ground == Ground::Cell {
                let first = cells.cells(&table).first().copied();
                let cell = first.map(|(row, cell)| &table.rows[row].cells[cell].props);
                if let Some(cell) = cell {
                    // A cell inside of the table has the inner lines around it.
                    if !cells.is_whole_table(&table) {
                        let last = table.rows.len() - 1;
                        let edges = table.grid_edges().len() - 1;
                        let inner = (lines.inside_h.clone(), lines.inside_v.clone());
                        if cells.rows.0 > 0 {
                            lines.top = inner.0.clone();
                        }
                        if cells.rows.1 < last {
                            lines.bottom = inner.0;
                        }
                        if cells.columns.0 > 0 {
                            lines.left = inner.1.clone();
                        }
                        if cells.columns.1 < edges {
                            lines.right = inner.1;
                        }
                    }
                    if let Some(borders) = &cell.borders {
                        lines.apply(borders);
                    }
                    shading = cell.shading;
                }
            }
            (
                [
                    lines.top,
                    lines.bottom,
                    lines.left,
                    lines.right,
                    lines.inside_h,
                    lines.inside_v,
                    lines.down,
                    lines.up,
                ],
                shading,
            )
        }
    }
}

/// Selects the whole table of the selection, when that is what is changed.
fn with_ground(editor: &mut Editor, ground: Ground, change: impl FnOnce(&mut Editor)) {
    let old = editor.selection().clone();
    if ground == Ground::Table {
        if let Some(cells) = editor.selected_cells() {
            let all = Selection::of_table(editor.document(), cells.story, &cells.table);
            if let Some(all) = all {
                editor.select(all);
            }
        }
    }
    change(editor);
    if ground == Ground::Table {
        editor.select(old);
    }
}

fn apply(
    editor: &mut Editor,
    ground: Ground,
    lines: &[(Side, Option<Border>)],
    fill: &Option<Option<Shading>>,
) {
    if ground == Ground::Text {
        let mut run = RunProps::default();
        if let Some((_, border)) = lines.first() {
            run.border = Some(border.clone().unwrap_or(Border::NONE));
        }
        run.shading = fill.map(|shading| shading.unwrap_or(Shading::fill(Color::Auto)));
        editor.format_text(&run);
        return;
    }
    with_ground(editor, ground, |editor| {
        for (side, border) in lines {
            editor.set_borders(&[*side], border.clone());
        }
        let Some(shading) = *fill else { return };
        if ground == Ground::Paragraph {
            editor.format_paragraphs(&ParagraphProps {
                shading: Some(shading.unwrap_or(Shading::fill(Color::Auto))),
                ..ParagraphProps::default()
            });
        } else {
            editor.change_cells(|cell| cell.shading = shading);
        }
    });
}

/// Text or a table for the preview.
fn sample(preview: &Preview, form: &Form, ground: Ground) -> Document {
    let words = "Sample text sample text sample text sample text sample text.";
    let lines: &[(&str, bool)] = match ground {
        Ground::Text => &[("Before sample text after", false)],
        Ground::Paragraph => &[(words, false), (words, false)],
        _ => &[("", false)],
    };
    let mut editor = preview.editor(&form.session, lines);
    editor.change_page(SectionScope::Document, &mut |section| {
        let margins = section.page_margins();
        section.margins = Some(PageMargins {
            top: 450,
            left: 450,
            right: 450,
            ..margins
        });
    });
    if matches!(ground, Ground::Cell | Ground::Table) {
        editor.insert_table(2, 2);
        for cell in 0..4 {
            editor.insert_text("Text");
            if cell < 3 {
                editor.next_cell(true);
            }
        }
        editor.change_rows(|row| {
            row.height = Some(560);
            row.height_rule = Some(LineRule::AtLeast);
        });
        if let Some(cells) = editor.selected_cells() {
            if let Some(all) = Selection::of_table(editor.document(), cells.story, &cells.table) {
                editor.select(all);
            }
        }
        editor.set_borders(&Side::ALL, None);
    }
    editor.document().clone()
}

fn select_sample(editor: &mut Editor, ground: Ground) {
    let document = editor.document();
    let (start, end) = (
        document.start_of(StoryId::BODY),
        document.end_of(StoryId::BODY),
    );
    match ground {
        Ground::Text => {
            let (from, to) = (start.with_offset(7), start.with_offset(18));
            editor.select(Selection::new(from, to));
        }
        Ground::Paragraph => editor.select(Selection::new(start, end)),
        _ => {
            if let Some(all) = Selection::of_table(document, StoryId::BODY, &start.path.common()) {
                editor.select(all);
            }
        }
    }
}

trait Common {
    fn common(&self) -> Path;
}

impl Common for Path {
    /// The table a place in a cell belongs to, or the place itself.
    fn common(&self) -> Path {
        self.table()
            .map_or_else(|| self.clone(), |(table, ..)| table)
    }
}

/// Opens the dialog with the lines and the ground of the selection, or with those of the page.
pub(super) fn open(form: &Rc<Form>, for_page: bool) -> bool {
    let session = form.session.clone();
    let (in_cells, has_text, in_table) = session.read(|editor| {
        let selection = editor.selection();
        (
            selection.cell_range(editor.document()).is_some(),
            !selection.is_caret(),
            editor.selected_cells().is_some(),
        )
    });
    let in_one = has_text
        && !in_cells
        && session.read(|editor| {
            let range = editor.selection().range();
            let length = editor.document().paragraph(&range.start);
            range.start.path == range.end.path
                && length.is_some_and(|paragraph| {
                    usize::try_from(range.end.offset - range.start.offset)
                        .is_ok_and(|selected| selected < paragraph.text.len())
                })
        });
    let ground = if in_cells || (in_table && !has_text) {
        Ground::Cell
    } else if in_one {
        Ground::Text
    } else {
        Ground::Paragraph
    };
    let mut grounds = Vec::new();
    if has_text && !in_cells {
        grounds.push((Ground::Text, "Text"));
    }
    if !in_cells {
        grounds.push((Ground::Paragraph, "Paragraph"));
    }
    if in_table {
        grounds.extend([(Ground::Cell, "Cell"), (Ground::Table, "Table")]);
    }
    let to = form.choice(&grounds, Some(&ground));
    let in_cells = matches!(ground, Ground::Cell | Ground::Table);
    let (now, shading) = session.ask(|editor| known(editor, ground));
    let sides: &[Side] = match ground {
        Ground::Text => &Side::OUTSIDE,
        Ground::Paragraph => &[
            Side::Top,
            Side::Bottom,
            Side::Left,
            Side::Right,
            Side::InsideHorizontal,
        ],
        _ => &SIDES.map(|(side, _)| side),
    };
    let presets: &[(Preset, &str)] = if in_cells {
        &[
            (Preset::None, "None"),
            (Preset::Box, "Box"),
            (Preset::All, "All"),
            (Preset::Grid, "Grid"),
            (Preset::Custom, "Custom"),
        ]
    } else {
        &[
            (Preset::None, "None"),
            (Preset::Box, "Box"),
            (Preset::Shadow, "Shadow"),
            (Preset::Custom, "Custom"),
        ]
    };
    let lines = Rc::new(Lines::new(form, sides, presets, now, false));
    let fill = Rc::new(Fill::new(form, shading));
    let preview = Preview::sized(&session, 220.0, 130.0);
    let around = Rc::new(PageLines::new(form));
    let page_preview = Preview::sized(&session, 220.0, 260.0);
    let has_sides = ground != Ground::Text;
    for (_, check) in &lines.checks {
        check.enable(has_sides);
    }
    let pages = tabs(vec![
        ("Borders", lines.view()),
        ("Page Border", around.view()),
        ("Shading", fill.view()),
    ]);
    pages.set_selected_index(i32::from(for_page));
    let text_side = column([
        heading("Preview"),
        preview.clone().upcast(),
        above("Apply to", to.view()),
    ]);
    let page_side = column([
        heading("Preview"),
        page_preview.clone().upcast(),
        above("Apply to", around.scope.view()),
    ]);
    let both = grid("*", [text_side.clone(), page_side.clone()]);
    let switch = {
        let pages = pages.downgrade();
        move || {
            let on_page = pages
                .upgrade()
                .is_some_and(|pages| pages.selected_index() == 1);
            text_side.set_is_visible(!on_page);
            page_side.set_is_visible(on_page);
        }
    };
    let switch = Rc::new(switch);
    let show = switch.clone();
    pages.selection_changed(move |_, _| show());
    let view = grid("370,230", [pages.upcast(), both]);

    let sample = sample(&preview, form, ground);
    let (own, own_fill, own_page) = (lines.clone(), fill.clone(), around.clone());
    let (weak, before) = (Rc::downgrade(form), lines.now.borrow().clone());
    form.on_change(move || {
        let Some(form) = weak.upgrade() else { return };
        switch();
        own.settle();
        let mut editor = Editor::new(sample.clone());
        select_sample(&mut editor, ground);
        let old: Vec<(Side, Option<Border>)> = SIDES
            .iter()
            .zip(&before)
            .filter(|(_, (border, _))| border.is_some())
            .map(|((side, _), (border, _))| (*side, border.clone()))
            .collect();
        apply(&mut editor, ground, &old, &Some(shading));
        apply(&mut editor, ground, &own.changed(), &own_fill.changed());
        preview.show(editor.document());

        own_page.settle();
        let mut editor = Editor::new(form.session.read(|editor| editor.document().empty_like()));
        filled_page(&mut editor);
        let base = form.session.read(Editor::section_format);
        editor.change_page(SectionScope::Document, &mut |section| {
            section.page_size = Some(base.size());
            section.margins = Some(base.page_margins());
            with_page_borders(section, &own_page.borders());
        });
        page_preview.show_page(editor.document());
    });
    form.show(
        "Borders and Shading",
        view,
        DialogButtons::default(),
        move || {
            let (changed, filled) = (lines.changed(), fill.changed());
            let ground = to.get().unwrap_or(ground);
            session.edit(|editor| {
                editor.change(
                    ferroui_word_model::edit::Action::ParagraphFormat,
                    |editor| {
                        if !changed.is_empty() || filled.is_some() {
                            apply(editor, ground, &changed, &filled);
                        }
                        if around.is_changed() {
                            let borders = around.borders();
                            let scope = around.scope.get().unwrap_or(SectionScope::Document);
                            editor.change_page(scope, &mut |section| {
                                with_page_borders(section, &borders);
                            });
                        }
                    },
                );
            });
            true
        },
    )
}

/// The lines around a page with the fields that only they have.
struct PageLines {
    lines: Lines,
    start: PageBorders,
    spaces: [Number; 4],
    from: Choice<BorderOffset>,
    display: Choice<BorderDisplay>,
    in_front: Check,
    scope: Choice<SectionScope>,
}

impl PageLines {
    fn new(form: &Rc<Form>) -> Self {
        let section = form.session.read(Editor::section_format);
        let sections = form
            .session
            .read(|editor| editor.document().sections().len());
        let start = page_borders(&section);
        let now = [
            start.top.clone(),
            start.bottom.clone(),
            start.left.clone(),
            start.right.clone(),
            None,
            None,
            None,
            None,
        ];
        let lines = Lines::new(
            form,
            &Side::OUTSIDE,
            &[
                (Preset::None, "None"),
                (Preset::Box, "Box"),
                (Preset::Shadow, "Shadow"),
                (Preset::Custom, "Custom"),
            ],
            now,
            true,
        );
        let space = |border: &Option<Border>| {
            let space = border.as_ref().map_or(24, |border| border.space);
            form.number(
                Unit::points(1.0, 1.0, 0.0, 31.0),
                Some(f64::from(space)),
                None,
            )
        };
        let spaces = [
            space(&start.top),
            space(&start.bottom),
            space(&start.left),
            space(&start.right),
        ];
        let from = form.choice(
            &[
                (BorderOffset::Page, "Edge of page"),
                (BorderOffset::Text, "Text"),
            ],
            Some(&start.offset_from),
        );
        let display = form.choice(
            &[
                (BorderDisplay::AllPages, "All pages"),
                (BorderDisplay::FirstPage, "First page only"),
                (BorderDisplay::NotFirstPage, "All except first page"),
            ],
            Some(&start.display),
        );
        let in_front = form.check("Always display in front", Some(start.in_front));
        let scope = if sections > 1 {
            form.choice(
                &[
                    (SectionScope::Document, "Whole document"),
                    (SectionScope::Selected, "This section"),
                ],
                Some(&SectionScope::Selected),
            )
        } else {
            form.choice(
                &[(SectionScope::Document, "Whole document")],
                Some(&SectionScope::Document),
            )
        };
        Self {
            lines,
            start,
            spaces,
            from,
            display,
            in_front,
            scope,
        }
    }

    fn view(&self) -> View {
        let [top, bottom, left, right] = &self.spaces;
        column([
            self.lines.view(),
            heading("Distance"),
            grid(
                "*,*",
                [
                    above("Top", top.view()),
                    above("Bottom", bottom.view()),
                    above("Left", left.view()),
                    above("Right", right.view()),
                ],
            ),
            grid(
                "*,*",
                [
                    above("Measure from", self.from.view()),
                    above("Show on", self.display.view()),
                ],
            ),
            row([self.in_front.view(), nothing()]),
        ])
    }

    fn settle(&self) {
        self.lines.settle();
    }

    fn is_changed(&self) -> bool {
        self.borders() != self.start
    }

    fn borders(&self) -> PageBorders {
        let now = self.lines.now.borrow();
        let side = |index: usize| {
            now[index].0.clone().map(|border| Border {
                space: self.spaces[index].whole().unwrap_or(24) as u16,
                ..border
            })
        };
        PageBorders {
            top: side(0),
            bottom: side(1),
            left: side(2),
            right: side(3),
            offset_from: self.from.get().unwrap_or(BorderOffset::Page),
            display: self.display.get().unwrap_or(BorderDisplay::AllPages),
            in_front: self.in_front.is_on(),
        }
    }
}
