//! Sorting, and text that becomes a table or comes out of one.

use super::table::cell_text;
use super::{Action, Editor, Selection};
use crate::chars;
use crate::content::*;
use crate::props::*;
use crate::{formula, DateTime, Position};
use std::cmp::Ordering;
use std::sync::Arc;

/// What divides text into cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Separator {
    Paragraph,
    Tab,
    Char(char),
}

impl Separator {
    fn unit(self) -> Option<u16> {
        match self {
            Self::Paragraph => None,
            Self::Tab => Some(chars::TAB),
            Self::Char(char) => u16::try_from(char as u32).ok(),
        }
    }
}

/// How texts are compared.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SortKind {
    #[default]
    Text,
    Number,
    Date,
}

/// One of the things to sort by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SortKey {
    /// The column of a table, or the field of a line; absent for all of a paragraph.
    pub column: Option<usize>,
    pub kind: SortKind,
    pub descending: bool,
}

/// A value to sort by. What is no number or no date comes first.
#[derive(PartialEq, PartialOrd)]
enum Value {
    None,
    Number(f64),
    Text(String, String),
}

fn value(text: &str, kind: SortKind, match_case: bool) -> Value {
    let text = text.trim();
    match kind {
        SortKind::Text if match_case => Value::Text(text.to_owned(), String::new()),
        SortKind::Text => Value::Text(text.to_lowercase(), text.to_owned()),
        SortKind::Number => formula::number_in(text).map_or(Value::None, Value::Number),
        SortKind::Date => date_in(text).map_or(Value::None, Value::Number),
    }
}

/// A date as people write it: with the month as a word, or in three numbers.
fn date_in(text: &str) -> Option<f64> {
    if let Some(date) = DateTime::parse(text) {
        return Some(date.seconds() as f64);
    }
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let mut month = None;
    let mut numbers = Vec::new();
    for part in text.split(|char: char| !char.is_alphanumeric()) {
        if let Ok(number) = part.parse::<i32>() {
            numbers.push(number);
        } else if let Some(at) = MONTHS
            .iter()
            .position(|name| part.to_lowercase().starts_with(name))
        {
            month.get_or_insert(at as i32 + 1);
        }
    }
    let (year, month, day) = match (month, &numbers[..]) {
        (Some(month), [day, year, ..]) if *day <= 31 => (*year, month, *day),
        (Some(month), [year, ..]) => (*year, month, 1),
        (None, [year, month, day, ..]) if *year > 31 => (*year, *month, *day),
        (None, [day, month, year, ..]) if *day > 12 => (*year, *month, *day),
        (None, [month, day, year, ..]) => (*year, *month, *day),
        _ => return None,
    };
    let year = match year {
        0..30 => year + 2000,
        30..100 => year + 1900,
        year => year,
    };
    Some(f64::from(year) * 372.0 + f64::from(month) * 31.0 + f64::from(day))
}

fn compare(one: &[Value], other: &[Value], keys: &[SortKey]) -> Ordering {
    for ((one, other), key) in one.iter().zip(other).zip(keys) {
        let order = one.partial_cmp(other).unwrap_or(Ordering::Equal);
        let order = if key.descending {
            order.reverse()
        } else {
            order
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    Ordering::Equal
}

impl Editor {
    /// Sorts the selected rows of a table, or the selected paragraphs. With `heading` the first
    /// one stays where it is.
    pub fn sort(&mut self, keys: &[SortKey], heading: bool, separator: Separator) -> bool {
        self.sort_with(keys, heading, separator, false)
    }

    pub fn sort_with(
        &mut self,
        keys: &[SortKey],
        heading: bool,
        separator: Separator,
        match_case: bool,
    ) -> bool {
        if keys.is_empty() || !self.can_edit_selection() {
            return false;
        }
        if self.selected_cells().is_some() {
            return self.sort_rows(keys, heading, match_case);
        }
        let paths = self.selected_paragraphs();
        let (Some(first), Some(last)) = (paths.first(), paths.last()) else {
            return false;
        };
        let (first, last) = (first.clone(), last.clone());
        if !first.is_beside(&last) && first != last {
            return false;
        }
        let story = self.selection.focus.story;
        let Some(blocks) = self
            .document
            .story(story)
            .and_then(|content| content.blocks_beside(&first))
        else {
            return false;
        };
        let from = first.index() + usize::from(heading);
        let to = last.index() + 1;
        // A break of a section keeps its place, so nothing is sorted over one.
        let fits = |block: &Arc<Block>| {
            block
                .paragraph()
                .is_some_and(|paragraph| paragraph.section.is_none())
        };
        if from + 1 >= to || !blocks[from..to].iter().all(fits) {
            return false;
        }
        let mut items: Vec<(Vec<Value>, Arc<Block>)> = blocks[from..to]
            .iter()
            .map(|block| {
                let text = block.paragraph().map(Paragraph::plain_text);
                let text = text.unwrap_or_default();
                let values = keys
                    .iter()
                    .map(|key| {
                        let part = match (key.column, separator) {
                            (Some(field), Separator::Tab) => text.split('\t').nth(field),
                            (Some(field), Separator::Char(char)) => text.split(char).nth(field),
                            _ => Some(&*text),
                        };
                        value(part.unwrap_or_default(), key.kind, match_case)
                    })
                    .collect();
                (values, block.clone())
            })
            .collect();
        items.sort_by(|(one, _), (other, _)| compare(one, other, keys));
        let new: Vec<Arc<Block>> = items.into_iter().map(|(_, block)| block).collect();
        self.change(Action::Sort, |editor| {
            let start = first.with_index(from);
            editor.replace_blocks(story, &start, to - from, new);
            let end = first.with_index(to - 1);
            let length = editor
                .paragraph_at(&Position::new(story, end.clone(), 0))
                .map_or(0, Paragraph::len);
            editor.selection = Selection::new(
                Position::new(story, first.clone(), 0),
                Position::new(story, end, length),
            );
        });
        true
    }

    fn sort_rows(&mut self, keys: &[SortKey], heading: bool, match_case: bool) -> bool {
        let Some(cells) = self.selected_cells() else {
            return false;
        };
        let Some(table) = self
            .document
            .story(cells.story)
            .and_then(|story| story.table(&cells.table))
        else {
            return false;
        };
        // One cell stands for all of the table.
        let (mut from, to) = if self.selection.cells {
            (cells.rows.0, cells.rows.1 + 1)
        } else {
            (0, table.rows.len())
        };
        if heading || table.rows[from].props.header == Some(true) {
            from += 1;
        }
        let merged = table.rows[from.min(to)..to]
            .iter()
            .flat_map(|row| &row.cells)
            .any(|cell| cell.props.vertical_merge.is_some());
        if from + 1 >= to || merged {
            return false;
        }
        let mut items: Vec<(Vec<Value>, Arc<Row>)> = (from..to)
            .map(|index| {
                let row = &table.rows[index];
                let values = keys
                    .iter()
                    .map(|key| {
                        let column = key.column.unwrap_or(0);
                        let text = row
                            .cells
                            .iter()
                            .enumerate()
                            .rfind(|(cell, _)| table.column_of(index, *cell) <= column)
                            .map(|(_, cell)| cell_text(cell));
                        value(&text.unwrap_or_default(), key.kind, match_case)
                    })
                    .collect();
                (values, row.clone())
            })
            .collect();
        items.sort_by(|(one, _), (other, _)| compare(one, other, keys));
        self.change(Action::Sort, |editor| {
            editor.update_table(cells.story, &cells.table, |table| {
                for (slot, (_, row)) in table.rows[from..to].iter_mut().zip(items) {
                    *slot = row;
                }
            });
        });
        true
    }

    /// Makes a table of the selected paragraphs. Without `columns` the line with the most parts
    /// decides.
    pub fn text_to_table(&mut self, separator: Separator, columns: Option<usize>) -> bool {
        let paths = self.selected_paragraphs();
        let (Some(first), Some(last)) = (paths.first(), paths.last()) else {
            return false;
        };
        let story = self.selection.focus.story;
        let (first, last) = (first.clone(), last.clone());
        if !self.can_edit_selection() || !(first.is_beside(&last) || first == last) {
            return false;
        }
        let Some(blocks) = self
            .document
            .story(story)
            .and_then(|content| content.blocks_beside(&first))
        else {
            return false;
        };
        let blocks = blocks[first.index()..=last.index()].to_vec();
        let mut lines: Vec<Vec<Paragraph>> = Vec::new();
        for block in &blocks {
            let Block::Paragraph(paragraph) = &**block else {
                return false;
            };
            let mut rest = paragraph.clone();
            rest.section = None;
            let mut parts = Vec::new();
            if let Some(unit) = separator.unit() {
                while let Some(at) = place_of(&rest, unit) {
                    let mut part = rest.clone();
                    let mut behind = part.split_off(at);
                    behind.remove(0..1);
                    parts.push(part);
                    rest = behind;
                }
            }
            parts.push(rest);
            lines.push(parts);
        }
        let columns = columns
            .filter(|count| *count > 0)
            .unwrap_or_else(|| lines.iter().map(Vec::len).max().unwrap_or(1))
            .min(63);
        // Lines that are longer go on in the next row.
        let mut rows: Vec<Vec<Paragraph>> = Vec::new();
        if separator == Separator::Paragraph {
            let all: Vec<Paragraph> = lines.into_iter().flatten().collect();
            for part in all.chunks(columns) {
                rows.push(part.to_vec());
            }
        } else {
            for line in lines {
                for part in line.chunks(columns) {
                    rows.push(part.to_vec());
                }
            }
        }
        let at = Position::new(story, first.clone(), 0);
        let each = (self.text_width(&at) + 216) / columns as i32;
        self.change(Action::InsertTable, |editor| {
            let style = editor.need_style("Table Grid");
            let mut table = Table::new(rows.len(), &vec![each; columns]);
            table.props = Arc::new(TableProps {
                style,
                width: Some(Measure::Auto),
                look: Some(TableLook::default()),
                ..TableProps::default()
            });
            for (row, parts) in table.rows.iter_mut().zip(rows) {
                let row = Arc::make_mut(row);
                for (cell, part) in row.cells.iter_mut().zip(parts) {
                    let cell = Arc::make_mut(cell);
                    cell.blocks = vec![Arc::new(Block::Paragraph(part))];
                }
            }
            let mut with = vec![Arc::new(Block::Table(table))];
            let section = blocks
                .last()
                .and_then(|block| block.paragraph()?.section.clone());
            let is_end = editor
                .document
                .story(story)
                .and_then(|content| content.blocks_beside(&first))
                .is_some_and(|all| last.index() + 1 == all.len());
            if is_end || section.is_some() {
                with.push(Arc::new(Block::Paragraph(Paragraph {
                    section,
                    ..Paragraph::default()
                })));
            }
            editor.replace_blocks(story, &first, blocks.len(), with);
            let all = Selection::of_table(&editor.document, story, &first);
            editor.selection = all.unwrap_or_else(|| Selection::at(at.clone()));
        });
        true
    }

    /// Makes text of the table at the caret, or of its selected rows.
    pub fn table_to_text(&mut self, separator: Separator) -> bool {
        let Some(cells) = self.selected_cells() else {
            return false;
        };
        let Some(table) = self
            .document
            .story(cells.story)
            .and_then(|story| story.table(&cells.table))
            .cloned()
        else {
            return false;
        };
        if !self.can_edit_selection() {
            return false;
        }
        let whole = !self.selection.cells || cells.is_whole_table(&table);
        let (from, to) = if whole {
            (0, table.rows.len())
        } else {
            (cells.rows.0, cells.rows.1 + 1)
        };
        let mut text: Vec<Arc<Block>> = Vec::new();
        for row in &table.rows[from..to] {
            let mut line: Option<Paragraph> = None;
            for cell in &row.cells {
                for (index, block) in cell.blocks.iter().enumerate() {
                    let Block::Paragraph(paragraph) = &**block else {
                        text.extend(line.take().map(|line| Arc::new(Block::Paragraph(line))));
                        text.push(block.clone());
                        continue;
                    };
                    match (&mut line, separator.unit(), index) {
                        (Some(line), Some(unit), 0) => {
                            let mark = line.runs.last().map(|run| run.props.clone());
                            line.text.push(unit);
                            line.push_run(1, &mark.unwrap_or_default(), Content::Text, None);
                            line.append(paragraph.clone());
                        }
                        _ => {
                            text.extend(line.take().map(|line| Arc::new(Block::Paragraph(line))));
                            line = Some(paragraph.clone());
                        }
                    }
                }
            }
            text.extend(line.map(|line| Arc::new(Block::Paragraph(line))));
        }
        self.change(Action::Table, |editor| {
            let mut with = Vec::new();
            let part = |rows: &[Arc<Row>]| {
                (!rows.is_empty()).then(|| {
                    let mut part = table.clone();
                    part.rows = rows.to_vec();
                    Arc::new(Block::Table(part))
                })
            };
            with.extend(part(&table.rows[..from]));
            let start = cells.table.with_index(cells.table.index() + with.len());
            let count = text.len();
            with.extend(text);
            with.extend(part(&table.rows[to..]));
            editor.replace_blocks(cells.story, &cells.table, 1, with);
            let end = start.with_index(start.index() + count - 1);
            let Some(content) = editor.document.story(cells.story) else {
                return;
            };
            let end = content.last_in(&end).unwrap_or(end);
            let length = content.paragraph(&end).map_or(0, Paragraph::len);
            editor.selection = Selection::new(
                Position::new(cells.story, content.nearest(&start), 0),
                Position::new(cells.story, end, length),
            );
        });
        true
    }

    // ----- Large first letters -----

    /// Takes the first letter of the paragraph at the caret out of the text and makes it
    /// large, or puts it back. `line` is the height of a line in points.
    pub fn set_drop_cap(&mut self, look: Option<&DropCapLook>, line: f32) -> bool {
        let position = self.selection.range().start;
        if position.path.table().is_some() || !self.can_edit_selection() {
            return false;
        }
        let story = position.story;
        let is_letter = |paragraph: &Paragraph| {
            paragraph
                .props
                .frame
                .as_ref()
                .is_some_and(|frame| frame.drop_cap.is_some_and(|drop| drop != DropCap::None))
        };
        let at = position.path.index();
        let Some(content) = self.document.story(story) else {
            return false;
        };
        let letter_at = |index: usize| {
            content
                .paragraph(&position.path.with_index(index))
                .filter(|paragraph| is_letter(paragraph))
        };
        let (letter, body) = if letter_at(at).is_some() {
            (Some(at), at + 1)
        } else if at > 0 && letter_at(at - 1).is_some() {
            (Some(at - 1), at)
        } else {
            (None, at)
        };
        if letter.is_none() && look.is_none() {
            return false;
        }
        let Some(paragraph) = content.paragraph(&position.path.with_index(body)) else {
            return false;
        };
        if letter.is_none() && paragraph.is_empty() {
            return false;
        }
        let mut whole = paragraph.clone();
        let size = { f32::from(text_size(self.resolver(), &whole)) / 2.0 };
        if let Some(index) = letter {
            // Put back what was taken out.
            let Some(own) = self
                .document
                .story(story)
                .and_then(|content| content.paragraph(&position.path.with_index(index)))
            else {
                return false;
            };
            let plain = whole.runs.first().map(|run| run.props.clone());
            let plain = plain.unwrap_or_default();
            let mut own = own.clone();
            for run in &mut own.runs {
                let props = Arc::make_mut(&mut run.props);
                props.size = plain.size;
                props.size_complex = plain.size_complex;
                props.position = plain.position;
            }
            own.props = whole.props.clone();
            own.append(whole);
            whole = own;
        }
        self.change(Action::ParagraphFormat, |editor| {
            let first = position.path.with_index(letter.unwrap_or(body));
            let count = body + 1 - letter.unwrap_or(body);
            let mut with = Vec::new();
            if let Some(look) = look {
                let mut cap = whole.clone();
                let end = whole.after(0);
                whole = cap.split_off(end);
                let lines = look.lines.clamp(1, 10);
                let base = ParagraphProps {
                    style: cap.props.style.clone(),
                    keep_next: Some(true),
                    frame: Some(Arc::new(Frame {
                        drop_cap: Some(look.kind),
                        lines: Some(lines),
                        wrap: Some(FrameWrap::Around),
                        vertical_anchor: Some(VerticalAnchor::Text),
                        horizontal_anchor: Some(match look.kind {
                            DropCap::Margin => HorizontalAnchor::Page,
                            _ => HorizontalAnchor::Text,
                        }),
                        horizontal_space: (look.distance > 0).then_some(look.distance),
                        ..Frame::default()
                    })),
                    before: Some(0),
                    after: Some(0),
                    line: Some((line * lines as f32 * 20.0).round() as i32),
                    line_rule: Some(LineRule::Exact),
                    text_alignment: Some(TextAlignment::Baseline),
                    ..ParagraphProps::default()
                };
                cap.props = Arc::new(base);
                // The letter is as high as from the top of the first capitals to the last
                // baseline.
                let large = size + (lines - 1) as f32 * line / 0.65;
                let half_points = (large * 2.0).round() as i32;
                for run in &mut cap.runs {
                    let props = Arc::make_mut(&mut run.props);
                    props.size = Some(half_points);
                    props.size_complex = Some(half_points);
                    if let Some(font) = &look.font {
                        let font = FontRef::Name(font.as_str().into());
                        props.font_ascii = Some(font.clone());
                        props.font_high_ansi = Some(font);
                    }
                }
                with.push(Arc::new(Block::Paragraph(cap)));
            }
            with.push(Arc::new(Block::Paragraph(whole)));
            let behind = first.with_index(first.index() + with.len() - 1);
            editor.replace_blocks(story, &first, count, with);
            editor.selection = Selection::at(Position::new(story, behind, 0));
        });
        true
    }
}

/// How a large first letter looks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DropCapLook {
    pub kind: DropCap,
    pub lines: i32,
    /// The distance of the text in twips.
    pub distance: i32,
    pub font: Option<String>,
}

/// The size of the text of a paragraph in half-points.
fn text_size(resolver: &crate::resolve::Resolver, paragraph: &Paragraph) -> u16 {
    let format = resolver.paragraph(&paragraph.props, None);
    let props = paragraph.runs.first().map(|run| run.props.clone());
    let run = resolver.run(&props.unwrap_or_default(), &format);
    run.size.unwrap_or(20).clamp(2, 3276) as u16
}

/// Where a character is that is text and not in a field.
fn place_of(paragraph: &Paragraph, unit: u16) -> Option<usize> {
    let mut depth = 0;
    for (start, run) in paragraph.spans() {
        match &run.content {
            Content::Object(object) => match &**object {
                Object::FieldBegin(_) => depth += 1,
                Object::FieldEnd => depth -= 1,
                Object::Tab { .. } if unit == chars::TAB && depth == 0 => return Some(start),
                _ => {}
            },
            Content::Text if depth == 0 => {
                let units = &paragraph.text[start..start + run.length as usize];
                if let Some(at) = units.iter().position(|own| *own == unit) {
                    return Some(start + at);
                }
            }
            _ => {}
        }
    }
    None
}
