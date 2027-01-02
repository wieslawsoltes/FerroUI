//! The paragraphs of a page with the areas of their lines, for programs that want to know which
//! text is where.

use crate::flow::FragmentKind;
use crate::lines::LineBox;
use crate::locate::{Locator, Patch, Spot};
use crate::objects::FloatContent;
use ferroui_geometry::{Matrix, Rect};
use ferroui_word_model::{Object, Path, StoryId, StoryKind};
use std::sync::Arc;

/// A paragraph, or some of its lines, on a page.
#[derive(Clone, Debug)]
pub struct ParagraphPlace {
    /// What of the page the paragraph is in. That is the header for the text of a box in it.
    pub kind: StoryKind,
    pub story: StoryId,
    pub path: Path,
    /// The number or the sign of a list in front of the first line.
    pub label: Option<Patch>,
    /// The lines that have text, each one as wide as that.
    pub lines: Vec<Patch>,
    /// The paragraph is in a row that a table repeats at the top of the page.
    pub is_repeated: bool,
}

impl Locator<'_> {
    /// All paragraphs that a page shows: those of the text, of tables, of boxes, of notes and of
    /// the header and the footer.
    pub fn paragraphs(&self, page: usize) -> Vec<ParagraphPlace> {
        let mut places = Vec::new();
        if let Some(at) = self.layout.pages.get(page) {
            for part in &at.page.parts {
                let spot = self.spot(page, part);
                self.add_paragraphs(page, &spot, part.kind, false, &mut places);
            }
        }
        places
    }

    fn add_paragraphs(
        &self,
        page: usize,
        spot: &Spot,
        kind: StoryKind,
        is_repeated: bool,
        places: &mut Vec<ParagraphPlace>,
    ) {
        let add_boxes =
            |spot: &Spot, object: &Arc<Object>, rect: Rect, places: &mut Vec<ParagraphPlace>| {
                let matrix = Matrix::create_translation(rect.x, rect.y) * spot.matrix;
                for (text, _) in self.boxes(page, object, (rect.width, rect.height), matrix) {
                    self.add_paragraphs(page, &text, kind, is_repeated, places);
                }
            };
        for fragment in &spot.content.blocks {
            match &fragment.kind {
                FragmentKind::Table(table) => {
                    for (index, cell) in table.cells.iter().enumerate() {
                        let mut rows = table.rows.iter();
                        let is_copy = rows.any(|row| row.row == cell.row && row.repeated);
                        let inner = spot.cell(fragment.block, table, index);
                        self.add_paragraphs(page, &inner, kind, is_repeated || is_copy, places);
                    }
                }
                FragmentKind::Paragraph(paragraph) => {
                    let shape = self.shape(page, &paragraph.node);
                    let patch = |left: f64, line: &LineBox, width: f64| Patch {
                        rect: Rect::new(
                            paragraph.left + left,
                            paragraph.origin + line.top,
                            width,
                            line.height,
                        ),
                        matrix: spot.matrix,
                    };
                    let lines = paragraph.boxes();
                    let first = lines.first().filter(|_| paragraph.starts());
                    let label = first.zip(shape.label.as_ref()).map(|(line, label)| {
                        let width = match label.picture {
                            Some(_) => label.look.size,
                            None => label.line.width,
                        };
                        patch(paragraph.lines.label, line, width)
                    });
                    let text = |line: &LineBox| {
                        let range = line.line.range();
                        let spans = shape.text.selection(&line.line, range.start, range.end);
                        let edges = spans.iter().fold(None, |edges, (left, width)| {
                            let (from, to) = edges.unwrap_or((*left, *left));
                            Some((left.min(from), (left + width).max(to)))
                        });
                        let (from, to) = edges?;
                        Some(patch(line.left + from, line, to - from))
                    };
                    places.push(ParagraphPlace {
                        kind,
                        story: spot.story,
                        path: spot.base.path(fragment.block),
                        label,
                        lines: lines.iter().filter_map(text).collect(),
                        is_repeated,
                    });
                    self.inline_drawings(page, paragraph, &mut |_, object, rect| {
                        add_boxes(spot, object, rect, places);
                    });
                }
            }
        }
        for float in &spot.content.floats {
            match &float.content {
                FloatContent::Blocks(content) => {
                    let inner = spot.float(float, content);
                    self.add_paragraphs(page, &inner, kind, is_repeated, places);
                }
                FloatContent::Drawing(object) => {
                    let (spot, rect) = spot.beside(float);
                    add_boxes(&spot, object, rect, places);
                }
            }
        }
    }
}
