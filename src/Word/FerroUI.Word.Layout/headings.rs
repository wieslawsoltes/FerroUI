//! The headings of a document on its pages, and the marks in front of the lines of an outline.

use crate::flow::FragmentKind;
use crate::locate::{Locator, Patch};
use crate::node::{heading_level, Node};
use crate::paint::Sheet;
use crate::Layout;
use ferroui_drawingml::drawing::Scene;
use ferroui_geometry::Rect;
use ferroui_word_model::{Paragraph, StoryKind};

/// A heading on a page, and in an outline any paragraph.
#[derive(Clone, Debug, PartialEq)]
pub struct HeadingPlace {
    /// The index of the block of the body.
    pub block: usize,
    /// 1 for the highest heading, and nothing for other text.
    pub level: Option<u8>,
    /// Something is under the heading.
    pub has_text: bool,
    /// What is right under it is hidden.
    pub is_folded: bool,
    /// Only the first line of the paragraph is shown.
    pub is_cut: bool,
    /// The first line of the paragraph, as wide as its text with the number in front of it.
    pub line: Patch,
    /// The line the letters stand on, from the top of the first line.
    pub baseline: f64,
}

/// From the text of an outline to the middle of the mark in front of it.
const MARK_DISTANCE: f64 = 13.0;
/// The half of the size of a mark.
const MARK_REACH: f64 = 5.0;

impl HeadingPlace {
    /// The mark in front of a line of an outline.
    pub fn mark(&self) -> Patch {
        let line = self.line.rect;
        // The mark stands in front of the middle of the letters.
        let up = (self.baseline * 0.32).clamp(4.0, 10.0);
        let (x, y) = (line.x - MARK_DISTANCE, line.y + self.baseline - up);
        let size = 2.0 * MARK_REACH;
        Patch {
            rect: Rect::new(x - MARK_REACH, y - MARK_REACH, size, size),
            matrix: self.line.matrix,
        }
    }
}

impl Locator<'_> {
    /// The headings that begin on a page, and in an outline all its paragraphs.
    pub fn headings(&self, page: usize) -> Vec<HeadingPlace> {
        let layout = self.layout;
        let Some(at) = layout.pages.get(page) else {
            return Vec::new();
        };
        let context = &layout.context;
        let is_outline = context.options.outline.is_some();
        let blocks = &context.document.body().blocks;
        let level_at = |block: usize| match layout.outline.nodes.get(block)? {
            Node::Paragraph(node) => Some(heading_level(&node.format).unwrap_or(10)),
            _ => Some(10),
        };
        let mut places = Vec::new();
        for part in &at.page.parts {
            if part.kind != StoryKind::Body {
                continue;
            }
            for fragment in &part.content.blocks {
                let FragmentKind::Paragraph(paragraph) = &fragment.kind else {
                    continue;
                };
                let level = heading_level(&paragraph.node.format);
                let first = paragraph.boxes().first().filter(|_| paragraph.starts());
                let Some(first) = first.filter(|_| level.is_some() || is_outline) else {
                    continue;
                };
                let block = fragment.block.saturating_add_signed(at.moved);
                let below = level_at(block + 1);
                let has_text = level.is_some() && below.is_some_and(|below| Some(below) > level);
                let source = blocks.get(block).and_then(|block| block.paragraph());
                let is_folded = match is_outline {
                    true => !layout.is_shown(block + 1),
                    false => source.is_some_and(Paragraph::is_folded),
                };
                let end = first.line.range().end;
                let left = paragraph.left + first.left + first.line.offset;
                // The number is in front of the text.
                let start = match paragraph.node.label {
                    Some(_) => (paragraph.left + paragraph.lines.label).min(left),
                    None => left,
                };
                places.push(HeadingPlace {
                    block,
                    level,
                    has_text,
                    is_folded: has_text && is_folded,
                    is_cut: paragraph.node.has_one_line(context)
                        && self.shape(page, &paragraph.node).text.len() > end,
                    line: Patch {
                        rect: Rect::new(
                            start,
                            paragraph.origin + first.top,
                            left - start + first.line.width,
                            first.height,
                        ),
                        matrix: part.matrix(),
                    },
                    baseline: first.baseline,
                });
            }
        }
        places
    }
}

impl Layout {
    /// The marks in front of the paragraphs of an outline: a plus where text is under a heading,
    /// a minus where nothing is, and a dot for other text.
    pub(crate) fn outline_marks(&self, sheet: &Sheet<'_>, scene: &mut Scene, index: usize) {
        if self.context.options.outline.is_none() {
            return;
        }
        let color = sheet.options.mark_color;
        let pen = |width: f64| sheet.ink.pen(color, width, None, false);
        for place in self.locator(sheet.painter).headings(index) {
            let rect = place.mark().bounds();
            let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
            if place.level.is_none() {
                sheet.ink.ring(scene, (x, y), 2.0, None, color);
            } else {
                sheet.ink.ring(scene, (x, y), MARK_REACH, Some(1.0), color);
                sheet.ink.line(scene, (x - 2.5, y), (x + 2.5, y), pen(1.0));
                if place.has_text {
                    sheet.ink.line(scene, (x, y - 2.5), (x, y + 2.5), pen(1.0));
                }
            }
            let line = place.line.bounds();
            let bottom = line.y + place.baseline + 3.0;
            if place.is_folded {
                let dots = sheet.ink.pen(color, 1.0, Some(&[1.0, 2.0]), false);
                let to = (line.x + line.width.max(24.0), bottom);
                sheet.ink.line(scene, (line.x, bottom), to, dots);
            } else if place.is_cut {
                for dot in 0..3 {
                    let x = line.right() + 4.0 + 4.0 * f64::from(dot);
                    sheet.ink.ring(scene, (x, bottom - 4.0), 0.8, None, color);
                }
            }
        }
    }

    /// Whether a block of the body is shown: no folded heading is above it, and the outline has
    /// its level.
    pub fn is_shown(&self, block: usize) -> bool {
        match self.outline.nodes.get(block) {
            Some(Node::Paragraph(node)) => !node.hidden,
            Some(Node::Table(_)) => true,
            Some(Node::Hidden(_)) | None => false,
        }
    }
}
