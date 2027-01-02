//! Envelopes and sheets of labels.

use super::{Action, Editor, Selection};
use crate::content::*;
use crate::props::*;
use crate::{Document, Path, Position, StoryId, Str};
use std::sync::Arc;

/// A sheet of labels. The lengths are twips.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LabelSheet {
    pub name: &'static str,
    /// The width and the height of the paper.
    pub paper: (i32, i32),
    /// The place of the first label.
    pub left: i32,
    pub top: i32,
    /// The width and the height of a label.
    pub size: (i32, i32),
    /// From the start of a label to the start of the next one.
    pub step: (i32, i32),
    pub columns: usize,
    pub rows: usize,
}

const LETTER: (i32, i32) = (12_240, 15_840);
const A4: (i32, i32) = (11_906, 16_838);

/// A sheet with lengths in parts of a unit that has so many twips.
const fn sheet(
    name: &'static str,
    paper: (i32, i32),
    unit: f64,
    first: (f64, f64),
    size: (f64, f64),
    step: (f64, f64),
    count: (usize, usize),
) -> LabelSheet {
    const fn twips(length: f64, unit: f64) -> i32 {
        (length * unit + 0.5) as i32
    }
    LabelSheet {
        name,
        paper,
        left: twips(first.0, unit),
        top: twips(first.1, unit),
        size: (twips(size.0, unit), twips(size.1, unit)),
        step: (twips(step.0, unit), twips(step.1, unit)),
        columns: count.0,
        rows: count.1,
    }
}

const fn inches(
    name: &'static str,
    first: (f64, f64),
    size: (f64, f64),
    step: (f64, f64),
    count: (usize, usize),
) -> LabelSheet {
    sheet(name, LETTER, 1440.0, first, size, step, count)
}

const fn millimeters(
    name: &'static str,
    first: (f64, f64),
    size: (f64, f64),
    step: (f64, f64),
    count: (usize, usize),
) -> LabelSheet {
    sheet(name, A4, 1440.0 / 25.4, first, size, step, count)
}

/// The sheets that are sold most, by the number that is on the package.
#[rustfmt::skip]
pub const LABEL_SHEETS: [LabelSheet; 16] = [
    inches("5160 Address", (0.1875, 0.5), (2.625, 1.0), (2.75, 1.0), (3, 10)),
    inches("5161 Address", (0.156, 0.5), (4.0, 1.0), (4.1875, 1.0), (2, 10)),
    inches("5162 Address", (0.156, 0.833), (4.0, 1.333), (4.1875, 1.333), (2, 7)),
    inches("5163 Shipping", (0.156, 0.5), (4.0, 2.0), (4.1875, 2.0), (2, 5)),
    inches("5164 Shipping", (0.156, 0.5), (4.0, 3.333), (4.1875, 3.333), (2, 3)),
    inches("5167 Return Address", (0.281, 0.5), (1.75, 0.5), (2.0625, 0.5), (4, 20)),
    inches("5366 File Folder", (0.531, 0.5), (3.4375, 0.6667), (4.0, 0.6667), (2, 15)),
    inches("5371 Business Cards", (0.75, 0.5), (3.5, 2.0), (3.5, 2.0), (2, 5)),
    millimeters("L7159 Address", (7.25, 13.1), (63.5, 33.9), (66.04, 33.9), (3, 8)),
    millimeters("L7160 Address", (7.25, 15.15), (63.5, 38.1), (66.04, 38.1), (3, 7)),
    millimeters("L7161 Address", (7.25, 8.8), (63.5, 46.6), (66.04, 46.6), (3, 6)),
    millimeters("L7162 Address", (4.65, 13.0), (99.1, 33.9), (101.6, 33.9), (2, 8)),
    millimeters("L7163 Address", (4.65, 15.15), (99.1, 38.1), (101.6, 38.1), (2, 7)),
    millimeters("L7164 Shipping", (7.25, 4.5), (63.5, 72.0), (66.04, 72.0), (3, 4)),
    millimeters("L7165 Shipping", (4.65, 13.0), (99.1, 67.7), (101.6, 67.7), (2, 4)),
    millimeters("L7651 Return Address", (4.75, 10.7), (38.1, 21.2), (40.6, 21.2), (5, 13)),
];

/// An envelope with its longer side at the top. The lengths are twips.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnvelopeSize {
    pub name: &'static str,
    pub width: i32,
    pub height: i32,
    /// The number of the paper for printers.
    pub code: Option<i32>,
}

const fn envelope(name: &'static str, width: i32, height: i32, code: Option<i32>) -> EnvelopeSize {
    EnvelopeSize {
        name,
        width,
        height,
        code,
    }
}

#[rustfmt::skip]
pub const ENVELOPES: [EnvelopeSize; 9] = [
    envelope("Size 10 (4 1/8 x 9 1/2 in)", 13_680, 5_940, Some(20)),
    envelope("Size 9 (3 7/8 x 8 7/8 in)", 12_780, 5_580, Some(19)),
    envelope("Size 6 3/4 (3 5/8 x 6 1/2 in)", 9_360, 5_220, Some(38)),
    envelope("Monarch (3 7/8 x 7 1/2 in)", 10_800, 5_580, Some(37)),
    envelope("A2 (4 3/8 x 5 3/4 in)", 8_280, 6_300, None),
    envelope("DL (110 x 220 mm)", 12_472, 6_236, Some(27)),
    envelope("C6 (114 x 162 mm)", 9_184, 6_463, Some(31)),
    envelope("C5 (162 x 229 mm)", 12_983, 9_184, Some(28)),
    envelope("C4 (229 x 324 mm)", 18_369, 12_983, Some(30)),
];

/// What is on an envelope.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Envelope {
    pub size: EnvelopeSize,
    /// The lines of the address of the reader.
    pub address: String,
    /// The lines of the address of the writer.
    pub sender: String,
}

const ADDRESS_STYLE: &str = "envelope address";
const SENDER_STYLE: &str = "envelope return";

fn plain(text: &str, props: &Arc<ParagraphProps>) -> Paragraph {
    let mut paragraph = Paragraph {
        props: props.clone(),
        ..Paragraph::default()
    };
    paragraph.push_units(text, &Arc::default(), Content::Text, None);
    paragraph
}

fn block(paragraph: Paragraph) -> Arc<Block> {
    Arc::new(Block::Paragraph(paragraph))
}

impl LabelSheet {
    /// The sheet as a table with a cell for each label. `text` has the lines of the first label,
    /// or of all.
    fn table(&self, text: &str, fills: bool) -> Table {
        let gap = self.step.0 - self.size.0;
        let mut grid = Vec::new();
        for column in 0..self.columns {
            if column > 0 && gap > 0 {
                grid.push(gap);
            }
            grid.push(self.size.0);
        }
        let mut table = Table::new(self.rows, &grid);
        let side = |width: i32| Some(Measure::Twips(width));
        table.props = Arc::new(TableProps {
            layout: Some(TableLayout::Fixed),
            width: side(grid.iter().sum()),
            cell_margins: Some(CellMargins {
                left: Some(15),
                right: Some(15),
                ..CellMargins::default()
            }),
            indent: side(0),
            ..TableProps::default()
        });
        let inner = Arc::new(ParagraphProps {
            before: Some(0),
            after: Some(0),
            line: Some(240),
            line_rule: Some(LineRule::Auto),
            indent_start: Some((self.size.0 / 24).min(144)),
            indent_end: Some((self.size.0 / 24).min(144)),
            ..ParagraphProps::default()
        });
        for (index, row) in table.rows.iter_mut().enumerate() {
            let row = Arc::make_mut(row);
            row.props = Arc::new(RowProps {
                height: Some(self.step.1),
                height_rule: Some(LineRule::Exact),
                cant_split: Some(true),
                ..RowProps::default()
            });
            for (place, cell) in row.cells.iter_mut().enumerate() {
                let is_label = gap <= 0 || place % 2 == 0;
                let cell = Arc::make_mut(cell);
                Arc::make_mut(&mut cell.props).vertical_align = Some(VerticalAlign::Center);
                let has_text = is_label && (fills || (index, place) == (0, 0));
                let lines = if has_text { text } else { "" };
                cell.blocks = lines
                    .split('\n')
                    .map(|line| block(plain(line.trim_end(), &inner)))
                    .collect();
            }
        }
        table
    }

    /// A document with the sheet, and the text on its first label or on all of them.
    pub fn document(&self, text: &str, fills: bool) -> Document {
        let mut document = Document::blank();
        let end = Arc::new(ParagraphProps {
            before: Some(0),
            after: Some(0),
            line: Some(20),
            line_rule: Some(LineRule::Exact),
            ..ParagraphProps::default()
        });
        let mut last = plain("", &end);
        let mark = Arc::make_mut(&mut last.mark);
        mark.set_size(2);
        mark.vanish = Some(true);
        let blocks = vec![Arc::new(Block::Table(self.table(text, fills))), block(last)];
        document.set_story(
            StoryId::BODY,
            Arc::new(Story {
                kind: StoryKind::Body,
                blocks,
            }),
        );
        let section = Arc::make_mut(&mut document.section);
        section.page_size = Some(PageSize {
            width: self.paper.0,
            height: self.paper.1,
            landscape: false,
            code: None,
        });
        section.margins = Some(PageMargins {
            top: self.top,
            right: 0,
            bottom: 0,
            left: self.left,
            header: 0,
            footer: 0,
            gutter: 0,
        });
        document
    }
}

impl Envelope {
    fn section(&self) -> SectionProps {
        SectionProps {
            page_size: Some(PageSize {
                width: self.size.width,
                height: self.size.height,
                landscape: true,
                code: self.size.code,
            }),
            margins: Some(PageMargins {
                top: 360,
                right: 720,
                bottom: 360,
                left: 576,
                header: 360,
                footer: 360,
                gutter: 0,
            }),
            ..SectionProps::default()
        }
    }

    /// The paragraphs with the addresses. That of the reader is in a frame, which comes first.
    fn paragraphs(&self, address: Option<Str>, sender: Option<Str>) -> Vec<Paragraph> {
        let width = self.size.width * 11 / 20;
        let frame = Frame {
            width: Some(width),
            height: Some(self.size.height / 3),
            height_rule: Some(LineRule::Exact),
            horizontal_space: Some(180),
            wrap: Some(FrameWrap::Auto),
            horizontal_anchor: Some(HorizontalAnchor::Page),
            vertical_anchor: Some(VerticalAnchor::Page),
            x: Some(self.size.width * 2 / 5),
            y: Some(self.size.height / 2),
            ..Frame::default()
        };
        let address = Arc::new(ParagraphProps {
            style: address,
            frame: Some(Arc::new(frame)),
            ..ParagraphProps::default()
        });
        let sender = Arc::new(ParagraphProps {
            style: sender,
            ..ParagraphProps::default()
        });
        let lines = |text: &str, props: &Arc<ParagraphProps>| -> Vec<Paragraph> {
            let lines = text.trim_end().split('\n');
            lines.map(|line| plain(line.trim_end(), props)).collect()
        };
        let mut all = lines(&self.address, &address);
        all.extend(lines(&self.sender, &sender));
        all
    }

    /// A document with the envelope alone.
    pub fn document(&self) -> Document {
        let mut editor = Editor::new(Document::blank());
        let address = editor.need_style(ADDRESS_STYLE);
        let sender = editor.need_style(SENDER_STYLE);
        let mut document = editor.into_document();
        let paragraphs = self.paragraphs(address, sender);
        document.set_story(
            StoryId::BODY,
            Arc::new(Story {
                kind: StoryKind::Body,
                blocks: paragraphs.into_iter().map(block).collect(),
            }),
        );
        document.section = Arc::new(self.section());
        document
    }
}

impl Editor {
    /// Puts an envelope before the first page, in the place of one that is there.
    pub fn add_envelope(&mut self, envelope: &Envelope) -> bool {
        if self.read_only || self.protection() != crate::ProtectionKind::None {
            return false;
        }
        self.change(Action::Section, |editor| {
            editor.untracked += 1;
            let address = editor.need_style(ADDRESS_STYLE);
            let sender = editor.need_style(SENDER_STYLE);
            let blocks = &editor.document.body().blocks;
            let is_address = |block: &Arc<Block>| {
                let style = block.paragraph().and_then(|own| own.props.style.as_ref());
                style.is_some() && style == address.as_ref()
            };
            let has_one = blocks.first().is_some_and(is_address);
            let count = if has_one {
                let end = blocks
                    .iter()
                    .position(|block| block.paragraph().is_some_and(|own| own.section.is_some()));
                end.map_or(0, |end| end + 1)
            } else {
                0
            };
            let mut paragraphs = envelope.paragraphs(address, sender);
            if let Some(last) = paragraphs.last_mut() {
                last.section = Some(Arc::new(envelope.section()));
            }
            let blocks = paragraphs.into_iter().map(block).collect();
            editor.replace_blocks(StoryId::BODY, &Path::top(0), count, blocks);
            if count == 0 {
                editor.change_sections(1..2, &mut |props| {
                    props.start = Some(SectionStart::NextPage);
                    let numbers = props.page_numbers.get_or_insert_with(Default::default);
                    numbers.start.get_or_insert(1);
                });
            }
            editor.untracked -= 1;
            editor.selection = Selection::at(Position::new(StoryId::BODY, Path::top(0), 0));
        });
        true
    }
}
