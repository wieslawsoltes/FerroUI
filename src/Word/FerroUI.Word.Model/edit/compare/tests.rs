use super::*;
use crate::edit::{ChangeFilter, ChangeKind, Editor, Selection};
use crate::{docx, Justification, Path, Position};
use std::fmt::Write;

/// What is in blocks: the text with its looks.
fn content(blocks: &[Arc<Block>]) -> String {
    let mut text = String::new();
    for block in blocks {
        match &**block {
            Block::Paragraph(paragraph) => {
                let center = paragraph.props.justification == Some(Justification::Center);
                text.push_str(if center { "^" } else { "" });
                let mut bold = false;
                for (start, run) in paragraph.spans() {
                    if bold != (run.props.bold == Some(true)) {
                        bold = !bold;
                        text.push('*');
                    }
                    let units = &paragraph.text[start..start + run.length as usize];
                    text.push_str(&String::from_utf16_lossy(units));
                }
                text.push_str(if bold { "*\n" } else { "\n" });
            }
            Block::Table(table) => {
                for row in &table.rows {
                    text.push('[');
                    for cell in &row.cells {
                        text.push('|');
                        text.push_str(&content(&cell.blocks));
                    }
                    text.push_str("]\n");
                }
            }
            Block::Other(_) => text.push_str("?\n"),
        }
    }
    text
}

fn settled(document: &Document, accept: bool) -> String {
    let mut editor = Editor::new(document.clone());
    editor.settle_all(accept, &ChangeFilter::default());
    content(&editor.document().body().blocks)
}

fn document(blocks: Vec<Arc<Block>>) -> Document {
    let mut document = Document::default();
    let kind = StoryKind::Body;
    document.set_story(StoryId::BODY, Arc::new(Story { kind, blocks }));
    document
}

fn paragraph(text: &str) -> Arc<Block> {
    let mut paragraph = Paragraph::default();
    let bold = Arc::new(RunProps {
        bold: Some(true),
        ..RunProps::default()
    });
    let text = match text.strip_prefix('^') {
        Some(rest) => {
            Arc::make_mut(&mut paragraph.props).justification = Some(Justification::Center);
            rest
        }
        None => text,
    };
    for (index, part) in text.split('*').enumerate() {
        let props = if index % 2 == 1 {
            bold.clone()
        } else {
            Arc::default()
        };
        paragraph.push_text(part, &props);
    }
    Arc::new(Block::Paragraph(paragraph))
}

fn table(rows: &[&[&str]]) -> Arc<Block> {
    let cell = |text: &&str| {
        Arc::new(Cell {
            blocks: text.split('\n').map(paragraph).collect(),
            ..Cell::default()
        })
    };
    let row = |cells: &&[&str]| {
        Arc::new(Row {
            cells: cells.iter().map(cell).collect(),
            ..Row::default()
        })
    };
    Arc::new(Block::Table(Table {
        rows: rows.iter().map(row).collect(),
        ..Table::default()
    }))
}

fn paragraphs(text: &str) -> Document {
    document(text.split('\n').map(paragraph).collect())
}

fn options() -> CompareSettings {
    CompareSettings {
        author: Author {
            name: "Ann".into(),
            date: None,
        },
        ..CompareSettings::default()
    }
}

/// The text with its changes: `{+new+}`, `{-old-}`, `{<from<}`, `{>to>}` and `~` for looks.
fn marked(document: &Document) -> String {
    let mut text = String::new();
    let sign = |kind: RevisionKind| match kind {
        RevisionKind::Inserted => '+',
        RevisionKind::Deleted => '-',
        RevisionKind::MovedFrom => '<',
        RevisionKind::MovedTo => '>',
    };
    document.body().visit_paragraphs(&mut |paragraph| {
        let mut add = |part: &str, kind: Option<RevisionKind>, looks: bool| {
            let looks = if looks { "~" } else { "" };
            let _ = match kind.map(sign) {
                Some(sign) => write!(text, "{{{sign}{part}{sign}}}"),
                None => write!(text, "{looks}{part}{looks}"),
            };
        };
        for (start, run) in paragraph.spans() {
            let units = &paragraph.text[start..start + run.length as usize];
            let kind = Wrap::revisions(run.wrap.as_ref())
                .next()
                .map(|revision| revision.kind);
            let looks = run.props.change.is_some();
            add(&String::from_utf16_lossy(units), kind, looks);
        }
        let kind = paragraph
            .mark_revisions
            .first()
            .map(|revision| revision.kind);
        add("¶", kind, paragraph.props.change.is_some());
    });
    text
}

fn compare(old: &str, new: &str) -> String {
    let (old, new) = (paragraphs(old), paragraphs(new));
    marked(&Document::compare(&old, &new, &options()))
}

#[test]
fn words_are_compared() {
    let result = compare(
        "The quick brown fox jumps.",
        "The slow brown fox jumps over.",
    );
    assert_eq!(result, "The {-quick-}{+slow+} brown fox jumps{+ over+}.¶");
    // A word more has the space behind it.
    let result = compare("One big fox runs.", "One big red fox runs.");
    assert_eq!(result, "One big {+red +}fox runs.¶");
    // A word that is in both by chance does not stand alone.
    let result = compare(
        "He bought the very old house.",
        "Nobody saw the new garden.",
    );
    assert_eq!(result.matches("{-").count(), 1, "{result}");
    let result = compare("It costs 12.50 today.", "It costs 12.75 today.");
    assert_eq!(result, "It costs {-12.50-}{+12.75+} today.¶");
}

#[test]
fn paragraphs_are_new_and_gone_as_a_whole() {
    let result = compare(
        "First one.\nThird one.",
        "First one.\nSecond one.\nThird one.",
    );
    assert_eq!(result, "First one.¶{+Second one.+}{+¶+}Third one.¶");
    let result = compare("First one.\nThird one.", "First one.");
    assert_eq!(result, "First one.{-¶-}{-Third one.-}¶");
    // A paragraph that is divided has a new end.
    let result = compare("One part. Other part.", "One part.\n Other part.");
    assert_eq!(result, "One part.{+¶+} Other part.¶");
}

#[test]
fn looks_are_compared() {
    let result = compare("Some *strong* words.", "^Some strong words.");
    assert_eq!(result, "Some ~strong~ words.~¶~");
    let (old, new) = (paragraphs("A *b* c"), paragraphs("A b *c*"));
    let quiet = CompareSettings {
        formatting: false,
        ..options()
    };
    assert_eq!(marked(&Document::compare(&old, &new, &quiet)), "A b c¶");
}

#[test]
fn what_does_not_count_is_not_marked() {
    let (old, new) = (paragraphs("Some  text here"), paragraphs("some text Here"));
    let changes = |options: &CompareSettings| {
        Document::compare(&old, &new, options)
            .changes(StoryId::BODY)
            .len()
    };
    let without = CompareSettings {
        case: false,
        ..options()
    };
    assert_eq!(changes(&without), 2);
    let without = CompareSettings {
        spaces: false,
        ..without
    };
    assert_eq!(changes(&without), 0);
    let letters = CompareSettings {
        by_characters: true,
        ..options()
    };
    let result = Document::compare(&paragraphs("colour"), &paragraphs("color"), &letters);
    assert_eq!(marked(&result), "colo{-u-}r¶");
}

#[test]
fn a_paragraph_at_another_place_is_moved() {
    let (one, two) = (
        "This is the first long one.",
        "And this is another of them.",
    );
    let old = format!("{one}\n{two}\nMiddle words stay here.\nThe end is near now.");
    let new = format!("{two}\nMiddle words stay here.\n{one}\nThe end is near now.");
    let result = Document::compare(&paragraphs(&old), &paragraphs(&new), &options());
    assert_eq!(
        marked(&result),
        format!(
            "{{<{one}<}}{{<¶<}}{two}¶Middle words stay here.¶{{>{one}>}}{{>¶>}}The end is near now.¶"
        )
    );
    let kinds: Vec<ChangeKind> = result
        .changes(StoryId::BODY)
        .iter()
        .map(|change| change.kind)
        .collect();
    assert_eq!(kinds, [ChangeKind::MovedFrom, ChangeKind::MovedTo]);
    assert_eq!(settled(&result, true), new + "\n");
    assert_eq!(settled(&result, false), old + "\n");
}

#[test]
fn tables_are_compared_by_rows_and_cells() {
    let old = document(vec![
        paragraph("Before"),
        table(&[&["Name", "Count"], &["Apples", "12"], &["Pears", "7"]]),
        paragraph("Behind"),
    ]);
    let new = document(vec![
        paragraph("Before"),
        table(&[
            &["Name", "Count"],
            &["Apples", "13"],
            &["Plums", "4"],
            &["Pears", "7"],
        ]),
        paragraph("Behind"),
    ]);
    let result = Document::compare(&old, &new, &options());
    let Block::Table(table) = &*result.body().blocks[1] else {
        panic!("no table");
    };
    let inserted: Vec<bool> = table
        .rows
        .iter()
        .map(|row| row.props.inserted.is_some())
        .collect();
    assert_eq!(inserted, [false, false, true, false]);
    assert!(marked(&result).contains("Apples¶{-12-}{+13+}¶"));
    for (accept, document) in [(true, &new), (false, &old)] {
        assert_eq!(settled(&result, accept), content(&document.body().blocks));
    }
}

/// Numbers that are the same each time.
struct Numbers(u32);

impl Numbers {
    fn below(&mut self, end: usize) -> usize {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) as usize % end
    }

    fn words(&mut self) -> String {
        const WORDS: [&str; 12] = [
            "the", "a", "fox", "*dog*", "runs", "house", "12.5", "red", ",", "of", "*big*", "on",
        ];
        let count = self.below(9);
        let words = (0..count).map(|_| WORDS[self.below(WORDS.len())]);
        let text = words.collect::<Vec<_>>().join(" ");
        if self.below(5) == 0 {
            format!("^{text}")
        } else {
            text
        }
    }

    fn block(&mut self, depth: usize) -> Arc<Block> {
        if depth < 2 && self.below(6) == 0 {
            let columns = 1 + self.below(3);
            let rows = 1 + self.below(3);
            let cell = |numbers: &mut Self| {
                let count = 1 + numbers.below(2);
                let mut blocks: Vec<_> = (0..count).map(|_| numbers.block(depth + 1)).collect();
                blocks.push(paragraph(&numbers.words()));
                Arc::new(Cell {
                    blocks,
                    ..Cell::default()
                })
            };
            let row = |numbers: &mut Self| {
                Arc::new(Row {
                    cells: (0..columns).map(|_| cell(numbers)).collect(),
                    ..Row::default()
                })
            };
            let rows = (0..rows).map(|_| row(self)).collect();
            return Arc::new(Block::Table(Table {
                rows,
                ..Table::default()
            }));
        }
        paragraph(&self.words())
    }

    fn change(&mut self, blocks: &mut Vec<Arc<Block>>, depth: usize) {
        for _ in 0..1 + self.below(4) {
            let count = blocks.len() - 1;
            let index = self.below(count.max(1));
            match self.below(6) {
                0 => blocks.insert(index, self.block(depth)),
                1 if count > 0 => {
                    blocks.remove(index);
                }
                2 if count > 1 => {
                    let block = blocks.remove(index);
                    blocks.insert(self.below(count - 1), block);
                }
                _ => match Arc::make_mut(&mut blocks[index]) {
                    Block::Paragraph(paragraph) => {
                        let at = self.below(paragraph.len() + 1);
                        let Block::Paragraph(other) =
                            (*super::tests::paragraph(&self.words())).clone()
                        else {
                            continue;
                        };
                        paragraph.insert(at, &other);
                        let start = self.below(paragraph.len() + 1);
                        let end = (start + self.below(8)).min(paragraph.len());
                        paragraph.remove(start..end);
                        paragraph.normalize();
                    }
                    Block::Table(table) => {
                        let row = self.below(table.rows.len());
                        if self.below(4) == 0 && table.rows.len() > 1 {
                            table.rows.remove(row);
                            continue;
                        }
                        let row = Arc::make_mut(&mut table.rows[row]);
                        let cell = self.below(row.cells.len());
                        let cell = Arc::make_mut(&mut row.cells[cell]);
                        self.change(&mut cell.blocks, depth + 1);
                    }
                    Block::Other(_) => {}
                },
            }
        }
    }
}

#[test]
fn both_versions_are_in_the_result() {
    for seed in 0..1_500 {
        let mut numbers = Numbers(seed);
        let count = numbers.below(9);
        let mut blocks: Vec<_> = (0..count).map(|_| numbers.block(0)).collect();
        blocks.push(paragraph(&numbers.words()));
        let old = document(blocks.clone());
        numbers.change(&mut blocks, 0);
        let new = document(blocks);
        let result = Document::compare(&old, &new, &options());
        for (accept, version) in [(true, &new), (false, &old)] {
            let wanted = content(&version.body().blocks);
            let found = settled(&result, accept);
            assert_eq!(
                found,
                wanted,
                "seed {seed}, accept {accept}\n{}\nold:\n{}\nnew:\n{}",
                marked(&result),
                content(&old.body().blocks),
                content(&new.body().blocks)
            );
        }
        if seed % 50 == 0 {
            let data = docx::write(&result, docx::SaveOptions::default()).unwrap();
            let read = docx::read(data).unwrap();
            assert_eq!(marked(&read), marked(&result), "seed {seed}");
        }
    }
}

#[test]
fn what_is_the_same_stays_as_it_is() {
    let new = paragraphs("One\nTwo *and* three\nFour");
    let result = Document::compare(&new.clone(), &new, &options());
    assert!(Arc::ptr_eq(
        result.story(StoryId::BODY).unwrap(),
        new.story(StoryId::BODY).unwrap()
    ));
    assert!(result.changes(StoryId::BODY).is_empty());
}

#[test]
fn the_changes_of_two_people_are_combined() {
    let base = paragraphs("The quick fox runs.\nIt is late.\nThe end.");
    let edited = |name: &str, edit: &dyn Fn(&mut Editor)| {
        let mut editor = Editor::new(base.clone());
        editor.author = name.into();
        editor.set_tracking(true);
        edit(&mut editor);
        editor.document().clone()
    };
    let select = |editor: &mut Editor, block: usize, span: std::ops::Range<usize>| {
        let at = |offset| Position::new(StoryId::BODY, Path::top(block), offset);
        editor.select(Selection::new(at(span.start), at(span.end)));
    };
    let ann = edited("Ann", &|editor| {
        select(editor, 0, 4..9);
        editor.insert_text("slow");
        select(editor, 2, 4..7);
        editor.add_comment("Which one?");
    });
    let ben = edited("Ben", &|editor| {
        select(editor, 0, 10..13);
        editor.insert_text("dog");
        select(editor, 1, 0..11);
        editor.cut_selection();
        select(editor, 2, 4..7);
        editor.add_comment("Is it?");
    });
    let result = Document::combine(&ann, &ben, &options());
    assert_eq!(result.reviewers().len(), 2);
    assert_eq!(result.comments.len(), 2);
    assert_eq!(
        marked(&result).replace("{-quick-}{+slow+}", "{+slow+}{-quick-}"),
        "The {+slow+}{-quick-} {-fox-}{+dog+} runs.¶{-It is late.-}¶The end\u{5}\u{5}.¶"
    );
    assert_eq!(
        settled(&result, true),
        "The slow dog runs.\n\nThe end\u{5}\u{5}.\n"
    );
    let mut marks = Vec::new();
    result.body().visit_paragraphs(&mut |paragraph| {
        marks.extend(
            paragraph
                .points
                .iter()
                .map(|point| (point.offset, point.kind.clone())),
        );
    });
    assert_eq!(marks.len(), 4, "{marks:?}");
    assert!(marks
        .iter()
        .all(|(offset, kind)| *offset == if kind.is_start() { 4 } else { 7 }));
}
