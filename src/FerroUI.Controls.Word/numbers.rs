//! What a ribbon shows beside the commands: the tabs for what is selected, and the numbers in its
//! fields.

use crate::canvas::WordCanvas;
use crate::session::WordView;
use crate::word_editor::WordEditor;
use ferroui_openxml::units::EMU_PER_INCH;
use ferroui_word_model::edit::{Action, Editor, Format, SectionScope};
use ferroui_word_model::{Drawing, LineRule, ParagraphProps, Position, Table};

/// Something that has tools of its own, which an application shows while it is selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WordContext {
    /// The document is shown as an outline.
    Outline,
    /// A header or a footer with the caret.
    Header,
    Table,
    Picture,
    /// A shape, a text box, a line or a drawing with several of them.
    Shape,
    Chart,
    Diagram,
    Equation,
}

/// A number of what is selected, for a field of a tool bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WordNumber {
    ObjectWidth,
    ObjectHeight,
    IndentLeft,
    IndentRight,
    SpaceBefore,
    SpaceAfter,
    RowHeight,
    ColumnWidth,
    /// From the top of the page to the header.
    HeaderDistance,
    FooterDistance,
    /// The letter of a merge that is shown, from 1.
    MergeRecord,
}

const TWIPS_PER_INCH: f64 = 1_440.0;
const TWIPS_PER_POINT: f64 = 20.0;
const PIXELS_PER_INCH: f64 = 96.0;

impl WordNumber {
    pub const ALL: [Self; 11] = [
        Self::ObjectWidth,
        Self::ObjectHeight,
        Self::IndentLeft,
        Self::IndentRight,
        Self::SpaceBefore,
        Self::SpaceAfter,
        Self::RowHeight,
        Self::ColumnWidth,
        Self::HeaderDistance,
        Self::FooterDistance,
        Self::MergeRecord,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::ObjectWidth | Self::ColumnWidth => "Width",
            Self::ObjectHeight | Self::RowHeight => "Height",
            Self::IndentLeft => "Indent Left",
            Self::IndentRight => "Indent Right",
            Self::SpaceBefore => "Spacing Before",
            Self::SpaceAfter => "Spacing After",
            Self::HeaderDistance => "Header from Top",
            Self::FooterDistance => "Footer from Bottom",
            Self::MergeRecord => "Record",
        }
    }

    /// The icon for it, one of [`icon_text`](ferroui_controls_office::icon_text).
    pub fn icon(self) -> &'static str {
        match self {
            Self::ObjectWidth | Self::ColumnWidth => "PageWidth",
            Self::ObjectHeight | Self::RowHeight => "OnePage",
            Self::IndentLeft => "IncreaseIndent",
            Self::IndentRight => "DecreaseIndent",
            Self::SpaceBefore | Self::SpaceAfter => "LineSpacing",
            Self::HeaderDistance => "Header",
            Self::FooterDistance => "Footer",
            Self::MergeRecord => "Recipients",
        }
    }

    fn is_in_points(self) -> bool {
        matches!(self, Self::SpaceBefore | Self::SpaceAfter)
    }

    /// The unit the number is shown in: points for the distances of paragraphs, else inches or
    /// centimeters.
    pub fn unit(self, is_metric: bool) -> &'static str {
        match (self.is_in_points(), is_metric) {
            _ if self == Self::MergeRecord => "",
            (true, _) => "pt",
            (false, true) => "cm",
            (false, false) => "\u{2033}",
        }
    }

    /// What one click on the arrows of the field changes.
    pub fn step(self, is_metric: bool) -> f64 {
        match self.is_in_points() {
            _ if self == Self::MergeRecord => 1.0,
            true => 6.0,
            false if is_metric => 0.25,
            false => 0.1,
        }
    }

    /// The least and the most in the unit.
    pub fn range(self, is_metric: bool) -> (f64, f64) {
        let scale = if is_metric { 2.54 } else { 1.0 };
        match self {
            Self::SpaceBefore | Self::SpaceAfter => (0.0, 1_584.0),
            Self::MergeRecord => (1.0, 1_048_576.0),
            Self::IndentLeft | Self::IndentRight => (-11.0 * scale, 22.0 * scale),
            _ => (0.0, 22.0 * scale),
        }
    }

    /// How many twips there are in the unit.
    fn twips(self, is_metric: bool) -> f64 {
        match (self.is_in_points(), is_metric) {
            (true, _) => TWIPS_PER_POINT,
            (false, true) => TWIPS_PER_INCH / 2.54,
            (false, false) => TWIPS_PER_INCH,
        }
    }
}

fn context_of(drawing: &Drawing) -> WordContext {
    let Some(content) = drawing.graphic_content() else {
        // The older form of drawings has shapes, and pictures as a part of them.
        let is_picture = drawing.picture_resource().is_some();
        return if is_picture {
            WordContext::Picture
        } else {
            WordContext::Shape
        };
    };
    match &*content.local {
        "pic" => WordContext::Picture,
        "chart" | "chartSpace" => WordContext::Chart,
        "relIds" => WordContext::Diagram,
        _ => WordContext::Shape,
    }
}

impl WordCanvas {
    /// The things with tools of their own that are selected or have the caret.
    pub fn contexts(&self) -> Vec<WordContext> {
        let mut contexts = Vec::new();
        if self.view() == WordView::Outline {
            contexts.push(WordContext::Outline);
        }
        if self.is_in_edge() {
            contexts.push(WordContext::Header);
        }
        let found = self.read(|editor| {
            let is_in_table = editor.selected_cells().is_some();
            let object = editor.selected_object();
            let object = object.and_then(|at| editor.document().drawing_at(&at).map(context_of));
            (is_in_table, object)
        });
        let (is_in_table, object) = found.unwrap_or_default();
        if is_in_table {
            contexts.push(WordContext::Table);
        }
        contexts.extend(object);
        if self.is_in_equation() || self.has_selected_equation() {
            contexts.push(WordContext::Equation);
        }
        contexts
    }

    /// The selected table, and its rows on the pages that are seen.
    fn row_height(&self) -> Option<f64> {
        let session = self.session()?;
        let cells = session.read(Editor::selected_cells)?;
        let stated = session.read(|editor| {
            let table = editor.document().story(cells.story)?.table(&cells.table)?;
            let row: &Table = table;
            row.rows.get(cells.rows.0)?.props.height
        });
        if let Some(height) = stated.filter(|height| *height > 0) {
            return Some(f64::from(height));
        }
        let page = self.focus_page();
        let rows = session.locate(|_, locator| locator.rows(page, cells.story, &cells.table));
        let row = rows.iter().find(|(row, _)| *row == cells.rows.0)?;
        Some(row.1.rect.height * TWIPS_PER_INCH / PIXELS_PER_INCH)
    }
}

/// The drawing that is selected.
fn object(editor: &Editor) -> Option<(Position, Drawing)> {
    let at = editor.selected_object()?;
    let drawing = editor.document().drawing_at(&at)?.clone();
    Some((at, drawing))
}

impl WordEditor {
    /// The number of what is selected in the [unit](WordNumber::unit) of it; `None` when it has
    /// none, or several. `format` is that of the selection ([`WordCanvas::format`]).
    pub fn number(&self, number: WordNumber, format: &Format) -> Option<f64> {
        let session = self.session()?;
        let paragraph = &format.paragraph;
        let emu = |length: i64| length as f64 * TWIPS_PER_INCH / EMU_PER_INCH as f64;
        let twips = match number {
            WordNumber::MergeRecord => {
                let is_shown = session.is_letter_shown();
                return is_shown.then(|| session.letter().0 as f64 + 1.0);
            }
            WordNumber::ObjectWidth => session.read(|editor| Some(emu(object(editor)?.1.width)))?,
            WordNumber::ObjectHeight => {
                session.read(|editor| Some(emu(object(editor)?.1.height)))?
            }
            WordNumber::IndentLeft => f64::from(paragraph.indent_start?),
            WordNumber::IndentRight => f64::from(paragraph.indent_end?),
            WordNumber::SpaceBefore => f64::from(paragraph.before?),
            WordNumber::SpaceAfter => f64::from(paragraph.after?),
            WordNumber::RowHeight => self.canvas().row_height()?,
            WordNumber::ColumnWidth => session.read(|editor| {
                let cells = editor.selected_cells()?;
                let table = editor.document().story(cells.story)?.table(&cells.table)?;
                let edges = table.grid_edges();
                let (from, to) = cells.columns;
                let count = (to - from).max(1) as f64;
                Some(f64::from(edges.get(to)? - edges.get(from)?) / count)
            })?,
            WordNumber::HeaderDistance | WordNumber::FooterDistance => {
                let margins = session.read(Editor::section_format).margins?;
                f64::from(if number == WordNumber::HeaderDistance {
                    margins.header
                } else {
                    margins.footer
                })
            }
        };
        Some(twips / number.twips(self.is_metric()))
    }

    /// Gives what is selected a number. A picture keeps its form when it is made to do so.
    pub fn set_number(&self, number: WordNumber, value: f64) -> bool {
        let Some(session) = self.session().filter(|_| !self.is_read_only()) else {
            return false;
        };
        let (least, most) = number.range(self.is_metric());
        if number == WordNumber::MergeRecord {
            let letter = value.clamp(least, most) as usize - 1;
            let last = session.letter().1.saturating_sub(1);
            return session.is_letter_shown() && session.show_letter(Some(letter.min(last)));
        }
        let twips = value.clamp(least, most) * number.twips(self.is_metric());
        let whole = twips.round() as i32;
        let paragraph =
            |props: ParagraphProps| session.edit(|editor| editor.format_paragraphs(&props));
        match number {
            WordNumber::ObjectWidth | WordNumber::ObjectHeight => session.edit(|editor| {
                let Some((at, drawing)) = object(editor) else {
                    return false;
                };
                let new = (twips * EMU_PER_INCH as f64 / TWIPS_PER_INCH)
                    .round()
                    .max(1.0);
                let (width, height) = (drawing.width.max(1) as f64, drawing.height.max(1) as f64);
                let is_width = number == WordNumber::ObjectWidth;
                let (width, height) = match (is_width, drawing.keeps_ratio()) {
                    (true, true) => (new, height * new / width),
                    (true, false) => (new, height),
                    (false, true) => (width * new / height, new),
                    (false, false) => (width, new),
                };
                editor.change_drawing(&at, |drawing| {
                    drawing.set_size(width.round() as i64, height.round() as i64);
                })
            }),
            WordNumber::IndentLeft => paragraph(ParagraphProps {
                indent_start: Some(whole),
                ..ParagraphProps::default()
            }),
            WordNumber::IndentRight => paragraph(ParagraphProps {
                indent_end: Some(whole),
                ..ParagraphProps::default()
            }),
            WordNumber::SpaceBefore => paragraph(ParagraphProps {
                before: Some(whole),
                before_auto: Some(false),
                ..ParagraphProps::default()
            }),
            WordNumber::SpaceAfter => paragraph(ParagraphProps {
                after: Some(whole),
                after_auto: Some(false),
                ..ParagraphProps::default()
            }),
            WordNumber::RowHeight => session.edit(|editor| {
                editor.change_rows(|row| {
                    row.height = Some(whole);
                    row.height_rule = Some(LineRule::AtLeast);
                })
            }),
            WordNumber::ColumnWidth => session.edit(|editor| editor.set_column_width(whole)),
            WordNumber::HeaderDistance | WordNumber::FooterDistance => session.edit(|editor| {
                editor.change(Action::Section, |editor| {
                    editor.change_page(SectionScope::Selected, &mut |section| {
                        if let Some(margins) = &mut section.margins {
                            if number == WordNumber::HeaderDistance {
                                margins.header = whole;
                            } else {
                                margins.footer = whole;
                            }
                        }
                    })
                })
            }),
            WordNumber::MergeRecord => false,
        }
    }
}
