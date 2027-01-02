use super::*;
use crate::{builtin_style, chars, table_style_names, AbstractList, DocumentProperty};

mod asian;
mod checks;
mod data;
mod files;
mod form;
mod ink;
mod members;
mod merging;
mod references;

fn editor(text: &[&str]) -> Editor {
    let mut document = Document::blank();
    let blocks = text
        .iter()
        .map(|line| Arc::new(Block::Paragraph(Paragraph::new(line))))
        .collect();
    document.set_story(
        StoryId::BODY,
        Arc::new(Story {
            kind: StoryKind::Body,
            blocks,
        }),
    );
    let mut editor = Editor::new(document);
    editor.author = "Ada".into();
    editor
}

fn at(block: usize, offset: usize) -> Position {
    Position::new(StoryId::BODY, Path::top(block), offset)
}

fn range(from: (usize, usize), to: (usize, usize)) -> Selection {
    Selection::new(at(from.0, from.1), at(to.0, to.1))
}

fn text(editor: &Editor) -> String {
    editor.document().body().plain_text()
}

fn top(editor: &Editor, block: usize) -> &Paragraph {
    editor.document().body().blocks[block].paragraph().unwrap()
}

fn table(editor: &Editor, block: usize) -> &Table {
    editor.document().body().blocks[block].table().unwrap()
}

fn cells(editor: &Editor, block: usize) -> Vec<Vec<String>> {
    table(editor, block)
        .rows
        .iter()
        .map(|row| {
            row.cells
                .iter()
                .map(|cell| table::cell_text(cell))
                .collect()
        })
        .collect()
}

/// A table whose cells say where they are, and an empty paragraph behind it.
fn with_table(rows: usize, columns: usize) -> Editor {
    let mut editor = editor(&[""]);
    assert!(editor.insert_table(rows, columns));
    for row in 0..rows {
        for column in 0..columns {
            editor.set_caret(Position::new(
                StoryId::BODY,
                Path::top(0).inside(row, column, 0),
                0,
            ));
            editor.insert_text(&format!("{row}{column}"));
        }
    }
    editor.clear_history();
    editor
}

fn select_cells(editor: &mut Editor, from: (usize, usize), to: (usize, usize)) {
    let selection =
        Selection::of_cells(editor.document(), StoryId::BODY, &Path::top(0), from, to).unwrap();
    editor.select(selection);
}

#[test]
fn typed_letters_are_one_step_until_the_caret_moves() {
    let mut editor = editor(&["Hello world"]);
    editor.set_caret(at(0, 5));
    for letter in [",", " ", "b", "i", "g"] {
        assert!(editor.insert_text(letter));
    }
    assert_eq!(text(&editor), "Hello, big world\n");
    assert_eq!(editor.undo_actions().count(), 1);
    editor.set_caret(at(0, 0));
    editor.insert_text("x");
    assert_eq!(editor.undo_actions().count(), 2);
    assert!(editor.undo() && editor.undo());
    assert!(!editor.undo());
    assert_eq!(text(&editor), "Hello world\n");
    assert_eq!(editor.selection().focus, at(0, 5));
    assert!(editor.redo());
    assert_eq!(text(&editor), "Hello, big world\n");
    assert_eq!(editor.selection().focus, at(0, 10));
}

#[test]
fn a_saved_document_is_unchanged_until_it_is_edited() {
    let mut editor = editor(&["a"]);
    assert!(!editor.is_changed());
    editor.insert_text("b");
    assert!(editor.is_changed());
    editor.mark_saved();
    assert!(!editor.is_changed());
    editor.insert_text("c");
    editor.undo();
    assert!(!editor.is_changed());
    editor.undo();
    assert!(editor.is_changed());
}

#[test]
fn deleting_over_paragraphs_joins_them() {
    let mut editor = editor(&["one", "two", "three"]);
    editor.update_for_test(0, |props| props.keep_next = Some(true));
    editor.select(range((0, 2), (2, 3)));
    assert!(editor.delete_forward(None));
    assert_eq!(text(&editor), "onee\n");
    assert_eq!(top(&editor, 0).props.keep_next, Some(true));
    assert_eq!(editor.selection().focus, at(0, 2));
    editor.undo();
    assert_eq!(text(&editor), "one\ntwo\nthree\n");
    // With nothing left of the first paragraph the second one keeps its looks.
    editor.select(range((0, 0), (1, 0)));
    editor.delete_forward(None);
    assert_eq!(text(&editor), "two\nthree\n");
    assert_eq!(top(&editor, 0).props.keep_next, None);
}

#[test]
fn the_keys_for_deleting_take_characters_and_marks() {
    let mut editor = editor(&["a\u{1F469}\u{200D}\u{1F680}e\u{301}", "b"]);
    editor.set_caret(at(0, 8));
    editor.delete_backward(None);
    assert_eq!(text(&editor), "a\u{1F469}\u{200D}\u{1F680}e\nb\n");
    editor.delete_backward(None);
    editor.delete_backward(None);
    assert_eq!(text(&editor), "a\nb\n");
    editor.delete_forward(None);
    assert_eq!(text(&editor), "ab\n");
    editor.delete_forward(None);
    assert_eq!(text(&editor), "a\n");
    assert!(!editor.delete_forward(None));
}

#[test]
fn enter_goes_on_with_the_next_style() {
    let mut editor = editor(&["Title"]);
    assert!(editor.set_style_by_name("heading 1"));
    assert_eq!(top(&editor, 0).props.style.as_deref(), Some("Heading1"));
    editor.set_caret(at(0, 5));
    editor.new_paragraph();
    assert_eq!(top(&editor, 1).props.style, None);
    editor.undo();
    editor.set_caret(at(0, 2));
    editor.new_paragraph();
    assert_eq!(top(&editor, 1).props.style.as_deref(), Some("Heading1"));
    assert_eq!(text(&editor), "Ti\ntle\n");
}

#[test]
fn toggles_go_by_what_the_styles_say() {
    let mut editor = editor(&["Some words here"]);
    editor.select(range((0, 5), (0, 10)));
    editor.toggle(Toggle::Bold);
    assert!(editor.has(Toggle::Bold));
    assert_eq!(top(&editor, 0).runs.len(), 3);
    editor.select(range((0, 0), (0, 15)));
    assert!(!editor.has(Toggle::Bold));
    assert_eq!(editor.format().run.bold, None);
    editor.toggle(Toggle::Bold);
    assert_eq!(top(&editor, 0).runs.len(), 1);
    editor.toggle(Toggle::Bold);
    assert_eq!(top(&editor, 0).runs[0].props.bold, None);
    // A bold style needs the property to be off.
    editor.set_style_by_name("Strong");
    assert!(editor.has(Toggle::Bold));
    editor.toggle(Toggle::Bold);
    assert_eq!(top(&editor, 0).runs[0].props.bold, Some(false));
    editor.toggle(Toggle::Bold);
    assert_eq!(top(&editor, 0).runs[0].props.bold, None);
}

#[test]
fn the_format_chosen_at_the_caret_is_for_the_next_text() {
    let mut editor = editor(&["ab"]);
    editor.set_caret(at(0, 1));
    editor.toggle(Toggle::Italic);
    assert!(editor.has(Toggle::Italic));
    editor.insert_text("x");
    editor.insert_text("y");
    assert_eq!(text(&editor), "axyb\n");
    let lengths: Vec<u32> = top(&editor, 0).runs.iter().map(|run| run.length).collect();
    assert_eq!(lengths, [1, 2, 1]);
    assert_eq!(top(&editor, 0).runs[1].props.italic, Some(true));
}

#[test]
fn a_new_style_takes_the_formatting_of_most_of_the_text_away() {
    let mut editor = editor(&["mostly large and one word"]);
    editor.select(range((0, 0), (0, 25)));
    let mut over = RunProps::default();
    over.set_size(40);
    editor.format_text(&over);
    editor.select(range((0, 17), (0, 20)));
    editor.toggle(Toggle::Italic);
    editor.set_caret(at(0, 3));
    editor.set_style_by_name("heading 2");
    let runs = &top(&editor, 0).runs;
    assert!(runs.iter().all(|run| run.props.size.is_none()));
    assert_eq!(
        runs.iter()
            .filter(|run| run.props.italic == Some(true))
            .count(),
        1
    );
}

#[test]
fn lists_start_go_on_and_end() {
    let mut editor = editor(&["one", "two", "three"]);
    let numbers = AbstractList::numbers(NumberFormat::Decimal, "%1.");
    editor.select(range((0, 0), (1, 1)));
    assert!(editor.toggle_list(&numbers));
    let list = top(&editor, 0).props.list;
    assert!(list.is_some() && list == top(&editor, 1).props.list);
    // The list beside goes on.
    editor.set_caret(at(2, 0));
    editor.toggle_list(&numbers);
    assert_eq!(top(&editor, 2).props.list, list);
    editor.change_indent(true);
    assert_eq!(top(&editor, 2).props.list.unwrap().level, Some(1));
    // Enter twice at the end leaves the level, then the list.
    editor.set_caret(at(2, 5));
    editor.new_paragraph();
    editor.new_paragraph();
    assert_eq!(editor.document().body().blocks.len(), 4);
    assert_eq!(top(&editor, 3).props.list.unwrap().level, Some(0));
    editor.new_paragraph();
    assert_eq!(top(&editor, 3).props.list, None);
    // The key that deletes backwards takes the number first.
    editor.set_caret(at(1, 0));
    editor.delete_backward(None);
    assert_eq!(top(&editor, 1).props.list, None);
    assert_eq!(text(&editor), "one\ntwo\nthree\n\n");
    editor.undo();
    editor.restart_list(5);
    assert_ne!(top(&editor, 1).props.list, list);
    editor.continue_list();
    assert_eq!(top(&editor, 1).props.list, list);
    editor.select(range((0, 0), (2, 1)));
    editor.toggle_list(&numbers);
    assert!((0..3).all(|block| top(&editor, block).props.list.is_none()));
}

#[test]
fn tracked_changes_keep_the_deleted_text() {
    let mut editor = editor(&["one two", "three"]);
    editor.track(true);
    editor.set_caret(at(0, 4));
    editor.insert_text("new ");
    assert_eq!(text(&editor), "one new two\nthree\n");
    let inserted = Wrap::revisions(top(&editor, 0).runs[1].wrap.as_ref()).next();
    assert_eq!(inserted.unwrap().kind, RevisionKind::Inserted);
    // Over the insertion and text that was there: the first goes, the second is marked.
    editor.select(range((0, 6), (1, 2)));
    editor.delete_forward(None);
    assert_eq!(text(&editor), "one netwo\nthree\n");
    assert_eq!(top(&editor, 0).mark_revisions.len(), 1);
    let kinds: Vec<_> = top(&editor, 0)
        .runs
        .iter()
        .map(|run| {
            Wrap::revisions(run.wrap.as_ref())
                .next()
                .map(|revision| revision.kind)
        })
        .collect();
    assert_eq!(
        kinds,
        [
            None,
            Some(RevisionKind::Inserted),
            Some(RevisionKind::Deleted)
        ]
    );
    assert_eq!(editor.selection().focus, at(1, 2));
    editor.undo();
    editor.undo();
    assert_eq!(text(&editor), "one two\nthree\n");
}

#[test]
fn points_follow_the_text() {
    let mut paragraph = Paragraph::new("0123456789");
    let start = |id| PointKind::BookmarkStart {
        id,
        name: "b".into(),
        columns: None,
    };
    for (offset, kind) in [
        (2, start(1)),
        (4, PointKind::BookmarkEnd { id: 1 }),
        (6, start(2)),
        (9, PointKind::BookmarkEnd { id: 2 }),
    ] {
        paragraph.add_point(offset, kind);
    }
    let mut document = Document::blank();
    document.set_story(
        StoryId::BODY,
        Arc::new(Story {
            kind: StoryKind::Body,
            blocks: vec![Arc::new(Block::Paragraph(paragraph))],
        }),
    );
    let mut editor = Editor::new(document);
    // The first bookmark goes with its text, the start of the second one stays.
    editor.select(range((0, 1), (0, 7)));
    editor.delete_forward(None);
    let points = &top(&editor, 0).points;
    assert_eq!(points.len(), 2);
    assert_eq!((points[0].offset, points[1].offset), (1, 3));
    // Text typed at its end stays outside.
    editor.set_caret(at(0, 3));
    editor.insert_text("x");
    assert_eq!(top(&editor, 0).points[1].offset, 3);
    editor.set_caret(at(0, 1));
    editor.new_paragraph();
    assert_eq!(top(&editor, 1).points.len(), 2);
}

#[test]
fn fields_are_deleted_as_a_whole() {
    let mut editor = editor(&["ab"]);
    let piece = fields::field_piece(" PAGE ", "7", &Arc::default(), None);
    editor.change(Action::InsertField, |editor| {
        editor.put_piece(&at(0, 1), &piece)
    });
    assert_eq!(text(&editor), "a7b\n");
    let story = editor.document().body().clone();
    let found = story.fields(StoryId::BODY);
    assert_eq!(found.len(), 1);
    assert_eq!(&*story.parsed_code(&found[0]).name, "PAGE");
    assert_eq!(story.fields_at(&at(0, 10)).len(), 1);
    // From inside of the result over its end.
    editor.select(range((0, 9), (0, 12)));
    editor.delete_forward(None);
    assert_eq!(text(&editor), "a\n");
    assert_eq!(top(&editor, 0).len(), 1);
}

#[test]
fn a_table_grows_and_shrinks_by_rows_and_columns() {
    let mut editor = with_table(2, 3);
    assert_eq!(cells(&editor, 0), [["00", "01", "02"], ["10", "11", "12"]]);
    select_cells(&mut editor, (0, 1), (0, 1));
    editor.insert_columns(true);
    assert_eq!(cells(&editor, 0)[1], ["10", "11", "", "12"]);
    assert_eq!(table(&editor, 0).grid.len(), 4);
    editor.insert_rows(false);
    assert_eq!(cells(&editor, 0).len(), 3);
    assert_eq!(cells(&editor, 0)[0], ["", "", "", ""]);
    editor.undo();
    editor.undo();
    select_cells(&mut editor, (0, 0), (1, 1));
    editor.delete_columns();
    assert_eq!(cells(&editor, 0), [["02"], ["12"]]);
    editor.undo();
    select_cells(&mut editor, (1, 0), (1, 2));
    editor.delete_backward(None);
    assert_eq!(cells(&editor, 0), [["00", "01", "02"]]);
    editor.undo();
    select_cells(&mut editor, (1, 0), (1, 2));
    editor.delete_forward(None);
    assert_eq!(cells(&editor, 0)[1], ["", "", ""]);
    editor.delete_table();
    assert_eq!(text(&editor), "\n");
}

#[test]
fn cells_merge_and_divide() {
    let mut editor = with_table(3, 3);
    select_cells(&mut editor, (0, 0), (1, 1));
    assert!(editor.merge_cells());
    let merged = table(&editor, 0);
    assert_eq!(merged.rows[0].cells[0].props.grid_span, Some(2));
    assert_eq!(
        merged.rows[0].cells[0].props.vertical_merge,
        Some(CellMerge::Restart)
    );
    assert!(merged.rows[1].cells[0].props.continues_merge());
    assert_eq!(cells(&editor, 0)[0], ["00\n01\n10\n11", "02"]);
    // A row below goes through the merged cell, one behind it does not.
    select_cells(&mut editor, (0, 1), (0, 1));
    editor.insert_rows(true);
    assert!(table(&editor, 0).rows[1].cells[0].props.continues_merge());
    editor.undo();
    select_cells(&mut editor, (0, 0), (0, 0));
    editor.split_cells(2, 2, false);
    let all = table(&editor, 0);
    assert!(all.rows.iter().flat_map(|row| &row.cells).all(|cell| cell
        .props
        .vertical_merge
        .is_none()
        && cell.props.span() == 1));
    editor.undo();
    editor.undo();
    select_cells(&mut editor, (0, 1), (0, 1));
    editor.split_cells(1, 2, false);
    let all = table(&editor, 0);
    assert_eq!(all.rows.len(), 4);
    assert!(all.rows[1].cells[0].props.continues_merge());
    assert!(all.rows[1].cells[1].props.vertical_merge.is_none());
}

#[test]
fn borders_go_around_and_between_cells() {
    let mut editor = with_table(2, 2);
    select_cells(&mut editor, (0, 0), (0, 1));
    let line = Border::single(12, Color::BLACK);
    editor.set_borders(&Side::OUTSIDE, Some(line.clone()));
    let own = |row: usize, cell: usize| {
        table(&editor, 0).rows[row].cells[cell]
            .props
            .borders
            .clone()
            .unwrap_or_default()
    };
    assert_eq!(own(0, 0).left.as_ref(), Some(&line));
    assert_eq!(own(0, 0).right, None);
    assert_eq!(own(0, 1).right.as_ref(), Some(&line));
    assert_eq!(own(1, 0).top, None);
    let all = Selection::of_table(editor.document(), StoryId::BODY, &Path::top(0)).unwrap();
    editor.select(all);
    editor.set_borders(&Side::ALL, None);
    let borders = table(&editor, 0).props.borders.clone().unwrap();
    assert!(!borders.top.as_ref().unwrap().is_visible());
    assert!(!borders.inside_v.as_ref().unwrap().is_visible());
}

#[test]
fn the_tab_key_goes_through_cells_and_adds_a_row() {
    let mut editor = with_table(1, 2);
    select_cells(&mut editor, (0, 0), (0, 0));
    editor.next_cell(true);
    assert_eq!(editor.selection().focus.path, Path::top(0).inside(0, 1, 0));
    editor.next_cell(true);
    assert_eq!(table(&editor, 0).rows.len(), 2);
    assert_eq!(editor.selection().focus.path, Path::top(0).inside(1, 0, 0));
    editor.next_cell(false);
    assert_eq!(editor.selection().focus.path, Path::top(0).inside(0, 1, 0));
}

#[test]
fn an_edge_between_columns_moves() {
    let mut editor = with_table(2, 2);
    let width = table(&editor, 0).grid[0];
    assert!(editor.move_edge(
        StoryId::BODY,
        &Path::top(0),
        width,
        width + 500,
        None,
        false
    ));
    assert_eq!(table(&editor, 0).grid, [width + 500, width - 500]);
    // In one row only the grid gets another column.
    editor.move_edge(
        StoryId::BODY,
        &Path::top(0),
        width + 500,
        width,
        Some((1, 1)),
        false,
    );
    assert_eq!(table(&editor, 0).grid, [width, 500, width - 500]);
    assert_eq!(table(&editor, 0).rows[0].cells[0].props.grid_span, Some(2));
}

#[test]
fn a_selection_over_a_table_takes_whole_rows() {
    let mut editor = with_table(2, 2);
    editor.set_caret(Position::new(StoryId::BODY, Path::top(0), 0));
    let inside = Position::new(StoryId::BODY, Path::top(0).inside(1, 1, 0), 1);
    editor.select(Selection::new(inside, at(1, 0)));
    editor.delete_forward(None);
    assert_eq!(cells(&editor, 0), [["00", "01"]]);
    assert_eq!(text(&editor), "00\t01\n\n");
}

#[test]
fn locked_controls_and_protection_keep_the_text() {
    let mut editor = editor(&["locked"]);
    let control = Wrap::new(
        None,
        WrapKind::Control(Control {
            lock: Some(ControlLock::Content),
            ..Control::default()
        }),
    );
    editor.change(Action::Other, |editor| {
        editor.update_paragraph(StoryId::BODY, &Path::top(0), |paragraph| {
            paragraph.change_runs(2..4, &mut |run| run.wrap = Some(control.clone()));
        });
    });
    editor.set_caret(at(0, 3));
    assert!(!editor.insert_text("x"));
    editor.set_caret(at(0, 1));
    assert!(editor.insert_text("x"));
    editor.select(range((0, 0), (0, 7)));
    assert!(!editor.delete_forward(None));
    editor.read_only = true;
    editor.set_caret(at(0, 1));
    assert!(!editor.insert_text("x"));
}

#[test]
fn breaks_and_case() {
    let mut editor = editor(&["the first. the second"]);
    editor.select(range((0, 0), (0, 21)));
    editor.change_case(Case::Sentence);
    assert_eq!(text(&editor), "The first. The second\n");
    editor.change_case(Case::Title);
    assert_eq!(text(&editor), "The First. The Second\n");
    assert_eq!(editor.next_case(), Case::Upper);
    editor.change_case(Case::Toggle);
    assert_eq!(text(&editor), "tHE fIRST. tHE sECOND\n");
    editor.set_caret(at(0, 10));
    editor.insert_break(chars::PAGE_BREAK);
    assert_eq!(text(&editor), "tHE fIRST.\u{C}\n tHE sECOND\n");
}

#[test]
fn all_named_styles_exist() {
    for name in crate::STYLE_NAMES {
        let style = builtin_style(name).unwrap_or_else(|| panic!("{name}"));
        assert!(
            style.name.eq_ignore_ascii_case(name) || name.starts_with("Table"),
            "{name}"
        );
    }
    let names = table_style_names();
    assert_eq!(names.len(), 7 + 2 * 7 * 7);
    for name in names {
        assert!(builtin_style(&name).is_some(), "{name}");
    }
}

impl Editor {
    fn update_for_test(&mut self, block: usize, change: impl FnOnce(&mut ParagraphProps)) {
        self.change(Action::Other, |editor| {
            editor.update_paragraph(StoryId::BODY, &Path::top(block), |paragraph| {
                change(Arc::make_mut(&mut paragraph.props));
            });
        });
        self.clear_history();
    }

    fn track(&mut self, on: bool) {
        Arc::make_mut(&mut self.document.settings).set_flag("trackRevisions", on);
        self.clear_history();
    }
}

#[test]
fn copied_text_is_put_into_the_text() {
    let mut editor = editor(&["one two", "three", "four"]);
    editor.select(range((0, 4), (1, 3)));
    let fragment = editor.copy().unwrap();
    assert_eq!(fragment.text(), "two\nthr");
    editor.set_caret(at(2, 2));
    assert!(editor.paste(&fragment, PasteMode::UseDestination));
    assert_eq!(text(&editor), "one two\nthree\nfotwo\nthrur\n");
    assert_eq!(editor.selection().focus, at(3, 3));
    editor.undo();
    // With its mark a paragraph goes before the one of the caret.
    editor.select(range((1, 0), (2, 0)));
    let fragment = editor.copy().unwrap();
    assert!(fragment.is_whole());
    editor.set_caret(at(0, 0));
    editor.paste(&fragment, PasteMode::UseDestination);
    assert_eq!(text(&editor), "three\none two\nthree\nfour\n");
    assert_eq!(editor.selection().focus, at(1, 0));
    editor.undo();
    editor.select(range((0, 0), (0, 3)));
    let cut = editor.cut_selection().unwrap();
    assert_eq!(text(&editor), " two\nthree\nfour\n");
    editor.set_caret(at(0, 4));
    editor.paste(&cut, PasteMode::TextOnly);
    assert_eq!(text(&editor), " twoone\nthree\nfour\n");
}

#[test]
fn text_moves_to_another_place() {
    let mut editor = editor(&["one two", "three"]);
    editor.select(range((0, 0), (0, 4)));
    assert!(editor.move_text(&at(1, 5), false));
    assert_eq!(text(&editor), "two\nthreeone \n");
    assert_eq!(*editor.selection(), range((1, 5), (1, 9)));
    editor.undo();
    editor.select(range((1, 0), (1, 2)));
    assert!(editor.move_text(&at(0, 3), true));
    assert_eq!(text(&editor), "oneth two\nthree\n");
    assert!(!editor.move_text(&at(0, 4), false));
    // In one paragraph to a later place.
    editor.select(range((0, 0), (0, 3)));
    editor.move_text(&at(0, 9), false);
    assert_eq!(text(&editor), "th twoone\nthree\n");
    assert_eq!(*editor.selection(), range((0, 6), (0, 9)));
}

#[test]
fn content_of_other_documents_brings_its_styles_lists_and_parts() {
    let mut other = editor(&["heading", "item", "note"]);
    other.set_style_by_name("heading 1");
    other.set_caret(at(1, 0));
    other.toggle_list(&AbstractList::usual_bullets());
    let mut style = crate::Style::new(crate::StyleKind::Paragraph, "Own", "My own");
    style.custom = true;
    Arc::make_mut(&mut style.props.run).bold = Some(true);
    other.put_style(style);
    other.set_caret(at(2, 0));
    other.set_style("Own");
    let all = Selection::new(
        other.document().start_of(StoryId::BODY),
        other.document().end_of(StoryId::BODY),
    );
    other.select(all);
    let fragment = other.copy().unwrap();
    let small = Fragment::new(fragment.to_document(), false);
    for fragment in [fragment, small] {
        let mut editor = editor(&["here "]);
        editor.set_caret(at(0, 5));
        editor.paste(&fragment, PasteMode::UseDestination);
        assert_eq!(text(&editor), "here heading\nitem\nnote\n");
        let list = top(&editor, 1).props.list.unwrap().list.unwrap();
        assert!(editor.document().numbering.list(list).is_some());
        assert_eq!(top(&editor, 2).props.style.as_deref(), Some("Own"));
        assert!(editor.document().styles.by_name("My own").is_some());
        // As it looked there: the heading keeps its size though the paragraph is plain here.
        let mut editor = self::editor(&["x"]);
        editor.set_caret(at(0, 1));
        editor.paste(&fragment, PasteMode::KeepSource);
        assert!(editor.undo());
        editor.paste(&fragment, PasteMode::Merge);
        assert!(top(&editor, 2).runs[0].props.is_empty());
    }
}

#[test]
fn cells_are_pasted_over_cells_and_rows_between_rows() {
    let mut editor = with_table(2, 2);
    select_cells(&mut editor, (0, 0), (0, 1));
    let row = editor.copy().unwrap();
    assert_eq!(row.text(), "00\t01\n");
    let caret = Position::new(StoryId::BODY, Path::top(0).inside(1, 0, 0), 0);
    editor.set_caret(caret.clone());
    editor.paste(&row, PasteMode::UseDestination);
    assert_eq!(
        cells(&editor, 0),
        [["00", "01"], ["00", "01"], ["10", "11"]]
    );
    editor.undo();
    select_cells(&mut editor, (0, 0), (1, 0));
    let column = editor.copy().unwrap();
    select_cells(&mut editor, (0, 1), (0, 1));
    editor.paste(&column, PasteMode::UseDestination);
    assert_eq!(cells(&editor, 0), [["00", "00"], ["10", "10"]]);
    // Outside of a table they make one.
    editor.set_caret(at(1, 0));
    editor.paste(&column, PasteMode::UseDestination);
    assert_eq!(cells(&editor, 1), [["00"], ["10"]]);
}

fn found(editor: &mut Editor, search: &Search) -> Vec<String> {
    let ranges = editor.matches(search, StoryId::BODY).unwrap();
    ranges
        .iter()
        .map(|range| editor.document().text_of(range))
        .collect()
}

#[test]
fn text_is_found_whatever_its_formatting() {
    let mut editor = editor(&["The theme of the day", "Other"]);
    editor.select(range((0, 1), (0, 6)));
    editor.toggle(Toggle::Bold);
    let mut search = Search::new("the");
    assert_eq!(found(&mut editor, &search), ["The", "the", "the", "the"]);
    search.whole_words = true;
    assert_eq!(found(&mut editor, &search), ["The", "the"]);
    search.match_case = true;
    assert_eq!(found(&mut editor, &search), ["the"]);
    search = Search::new("the");
    search.suffix = true;
    assert_eq!(found(&mut editor, &search), ["The", "the"]);
    assert_eq!(
        found(&mut editor, &Search::new("day^pother")),
        ["day\nOther"]
    );
    search = Search::default();
    search.run.bold = Some(true);
    assert_eq!(found(&mut editor, &search), ["he th"]);
    search.text = "h".into();
    assert_eq!(found(&mut editor, &search), ["h", "h"]);
    // Going through them, around the end.
    editor.set_caret(at(0, 15));
    let search = Search::new("the");
    let next = editor.find(&search, true).unwrap().unwrap();
    assert_eq!((next.range.start, next.wrapped), (at(1, 1), false));
    let next = editor.find(&search, true).unwrap().unwrap();
    assert_eq!((next.range.start, next.wrapped), (at(0, 0), true));
    let next = editor.find(&search, false).unwrap().unwrap();
    assert_eq!((next.range.start, next.wrapped), (at(1, 1), true));
}

#[test]
fn replacing_keeps_formatting_and_capitals() {
    let mut editor = editor(&["Colour and COLOUR, colour", "last"]);
    editor.select(range((0, 11), (0, 17)));
    editor.toggle(Toggle::Italic);
    let with = Replacement {
        text: "hue".into(),
        ..Replacement::default()
    };
    let count = editor.replace_all(&Search::new("colour"), &with, None);
    assert_eq!(count, Ok(3));
    assert_eq!(text(&editor), "Hue and HUE, hue\nlast\n");
    assert_eq!(top(&editor, 0).runs[1].props.italic, Some(true));
    assert_eq!(top(&editor, 0).runs[1].length, 3);
    editor.undo();
    // Patterns with groups, and the marks of paragraphs.
    let mut search = Search::new("(<*>) and (<*>)");
    search.wildcards = true;
    let swap = Replacement {
        text: "\\2 ^& \\1".into(),
        ..Replacement::default()
    };
    editor.replace_all(&search, &swap, None).unwrap();
    assert_eq!(
        text(&editor),
        "COLOUR Colour and COLOUR Colour, colour\nlast\n"
    );
    editor.undo();
    let with = Replacement {
        text: ";^p".into(),
        ..Replacement::default()
    };
    editor.replace_all(&Search::new(","), &with, None).unwrap();
    assert_eq!(text(&editor), "Colour and COLOUR;\n colour\nlast\n");
    let with = Replacement::default();
    editor.replace_all(&Search::new("^p"), &with, None).unwrap();
    assert_eq!(text(&editor), "Colour and COLOUR; colourlast\n");
    // Formatting alone.
    let mut with = Replacement::default();
    with.run.bold = Some(true);
    editor
        .replace_all(&Search::new("and"), &with, None)
        .unwrap();
    assert!(editor.document().body().plain_text().contains("and"));
    assert!(top(&editor, 0)
        .runs
        .iter()
        .any(|run| run.length == 3 && run.props.bold == Some(true)));
}

#[test]
fn replacing_step_by_step() {
    let mut editor = editor(&["a b a b a"]);
    let (search, with) = (
        Search::new("a"),
        Replacement {
            text: "aa".into(),
            ..Replacement::default()
        },
    );
    editor.find(&search, true).unwrap();
    editor.find(&search, true).unwrap();
    assert_eq!(*editor.selection(), range((0, 4), (0, 5)));
    let next = editor.replace(&search, &with, true).unwrap().unwrap();
    assert_eq!(text(&editor), "a b aa b a\n");
    assert_eq!(next.range.start, at(0, 9));
    editor.track(true);
    editor.replace(&search, &with, true).unwrap();
    assert_eq!(text(&editor), "a b aa b aaa\n");
    assert_eq!(top(&editor, 0).runs.len(), 3);
}

#[test]
fn words_are_found_by_sound_and_form() {
    let mut editor = editor(&["He ran there; they're running home."]);
    let mut search = Search::new("their");
    search.sounds_like = true;
    assert_eq!(found(&mut editor, &search), ["there", "they're"]);
    let mut search = Search::new("run");
    search.word_forms = true;
    assert_eq!(found(&mut editor, &search), ["ran", "running"]);
    let mut search = Search::new("there they");
    search.ignore_punctuation = true;
    assert_eq!(found(&mut editor, &search), ["there; they"]);
}

fn reread(editor: &Editor) -> Document {
    let bytes =
        crate::docx::write_bytes(editor.document(), crate::docx::SaveOptions::default()).unwrap();
    crate::docx::read_bytes(bytes).unwrap()
}

#[test]
fn changes_are_accepted_and_rejected() {
    let changed = |accept: bool| {
        let mut editor = editor(&["one two three", "second", "third"]);
        editor.track(true);
        editor.set_caret(at(0, 4));
        editor.insert_text("new ");
        editor.select(range((0, 8), (0, 12)));
        editor.delete_forward(None);
        editor.select(range((1, 0), (1, 3)));
        editor.toggle(Toggle::Bold);
        editor.select(range((1, 4), (2, 2)));
        editor.delete_forward(None);
        editor.set_caret(at(2, 5));
        editor.new_paragraph();
        editor.insert_text("end");
        let kinds: Vec<ChangeKind> = editor
            .document()
            .changes(StoryId::BODY)
            .iter()
            .map(|change| change.kind)
            .collect();
        use ChangeKind::*;
        assert_eq!(kinds, [Inserted, Deleted, Format, Deleted, Inserted]);
        assert_eq!(editor.document().reviewers(), ["Ada"]);
        assert!(editor.settle_all(accept, &ChangeFilter::default()));
        assert!(editor.document().changes(StoryId::BODY).is_empty());
        editor
    };
    let accepted = changed(true);
    assert_eq!(text(&accepted), "one new three\nsecoird\nend\n");
    assert_eq!(top(&accepted, 1).runs[0].props.bold, Some(true));
    let rejected = changed(false);
    assert_eq!(text(&rejected), "one two three\nsecond\nthird\n");
    assert_eq!(top(&rejected, 1).runs.len(), 1);
}

#[test]
fn one_change_at_a_time() {
    let mut editor = editor(&["abc", "def"]);
    editor.track(true);
    editor.set_caret(at(0, 1));
    editor.insert_text("X");
    editor.set_caret(at(1, 1));
    editor.insert_text("Y");
    editor.set_caret(at(0, 0));
    let change = editor.go_to_change(true).unwrap();
    assert_eq!(change.range, TextRange::new(at(0, 1), at(0, 2)));
    assert!(editor.settle_selected(false));
    assert_eq!(text(&editor), "abc\ndYef\n");
    editor.go_to_change(true).unwrap();
    assert!(editor.settle_selected(true));
    assert_eq!(text(&editor), "abc\ndYef\n");
    assert!(editor.go_to_change(true).is_none());
    assert!(!editor.settle_selected(true));
}

#[test]
fn tracked_rows_go_or_stay() {
    for accept in [true, false] {
        let mut editor = with_table(2, 2);
        editor.track(true);
        select_cells(&mut editor, (0, 0), (0, 1));
        editor.insert_rows(true);
        assert_eq!(table(&editor, 0).rows.len(), 3);
        select_cells(&mut editor, (2, 0), (2, 1));
        editor.delete_rows();
        assert_eq!(table(&editor, 0).rows.len(), 3);
        assert!(editor.settle_all(accept, &ChangeFilter::default()));
        let left = cells(&editor, 0);
        if accept {
            assert_eq!(left, [["00", "01"], ["", ""]]);
        } else {
            assert_eq!(left, [["00", "01"], ["10", "11"]]);
        }
    }
}

#[test]
fn comments_make_threads() {
    let mut editor = editor(&["about some words"]);
    editor.initials = "A".into();
    editor.set_caret(at(0, 7));
    let first = editor.add_comment("Really?\nYes").unwrap();
    let (_, place) = editor.place_of_comment(first).unwrap();
    assert_eq!(editor.document().text_of(&place), "some");
    let answer = editor.reply(first, "No").unwrap();
    assert_eq!(
        editor.document().comment(answer).unwrap().parent,
        Some(first)
    );
    editor.set_comment_done(answer, true);
    let again = reread(&editor);
    assert_eq!(again.comments.len(), 2);
    assert!(again.comments.iter().all(|comment| comment.done));
    assert_eq!(again.comments[1].parent, Some(again.comments[0].id));
    let story = again.story(again.comments[0].story).unwrap();
    assert_eq!(story.plain_text(), "Really?\nYes\n");
    assert_eq!(again.commented(StoryId::BODY).len(), 2);
    editor.set_caret(at(0, 0));
    assert_eq!(editor.go_to_comment(true), Some(first));
    assert!(editor.delete_comment(first));
    assert!(editor.document().comments.is_empty());
    assert_eq!(top(&editor, 0).len(), 16);
    assert!(top(&editor, 0).points.is_empty());
    editor.undo();
    assert_eq!(editor.document().comments.len(), 2);
}

/// A page for every block of the body.
struct Pages;

impl crate::DateNames for Pages {
    fn month(&self, language: Option<&str>, _: u8, _: bool, beside_day: bool) -> String {
        match (language, beside_day) {
            (Some("pl-PL"), true) => "maja",
            (Some("pl-PL"), false) => "maj",
            _ => "May",
        }
        .into()
    }
}

impl FieldSource for Pages {
    fn page(&self, position: &Position) -> Option<(i32, NumberFormat)> {
        Some((position.path.block as i32 + 1, NumberFormat::Decimal))
    }

    fn page_count(&self) -> Option<i32> {
        Some(9)
    }

    fn now(&self) -> Option<crate::DateTime> {
        crate::DateTime::parse("2024-05-06T07:08:09")
    }
}

#[test]
fn a_table_of_contents_is_made_and_updated() {
    let mut editor = editor(&["start", "First", "text", "Second", "more"]);
    for (block, style) in [(1, "heading 1"), (3, "heading 2")] {
        editor.set_caret(at(block, 0));
        editor.set_style_by_name(style);
    }
    editor.set_caret(at(0, 2));
    assert!(editor.insert_contents(&ContentsOptions::default(), &Pages));
    assert_eq!(
        text(&editor),
        "Contents\nFirst\t4\nSecond\t6\n\nstart\nFirst\ntext\nSecond\nmore\n"
    );
    assert_eq!(editor.selection().focus, at(4, 2));
    assert_eq!(top(&editor, 1).props.style.as_deref(), Some("TOC1"));
    assert_eq!(top(&editor, 2).props.style.as_deref(), Some("TOC2"));
    assert_eq!(top(&editor, 3).props.style, None);
    assert!((0..4).all(|block| top(&editor, block).wrap.is_some()));
    assert!(top(&editor, 4).wrap.is_none());
    let link = editor.document().link_at(&at(2, 2)).unwrap().1;
    let target = editor.document().bookmark(link.anchor.as_deref().unwrap());
    assert_eq!(target.unwrap().range.start, at(7, 0));
    // The page numbers alone, then a new heading.
    assert!(editor.update_fields(None, FieldUpdate::PageNumbers, &Pages));
    assert!(text(&editor).starts_with("Contents\nFirst\t6\nSecond\t8\n\nstart"));
    assert!(!editor.update_fields(None, FieldUpdate::PageNumbers, &Pages));
    editor.set_caret(at(8, 0));
    editor.set_style_by_name("heading 3");
    editor.update_fields(None, FieldUpdate::All, &Pages);
    assert!(text(&editor).starts_with("Contents\nFirst\t6\nSecond\t8\nmore\t9\n\nstart"));
    assert_eq!(top(&editor, 4).props.style, None);
    let again = reread(&editor);
    assert_eq!(again.body().plain_text(), text(&editor));
    assert_eq!(again.body().fields(StoryId::BODY).len(), 4);
}

#[test]
fn an_index_stands_in_columns_of_its_own() {
    let mut editor = editor(&["fish and reed", "fish", "end"]);
    for (block, entry) in [
        (0, "Fish"),
        (0, "Reed"),
        (1, "Fish"),
        (1, "Fish:big"),
        (1, "Fish:old"),
    ] {
        editor.set_caret(at(block, 0));
        editor.mark_index_entry(Some(entry), None);
    }
    editor.set_caret(at(2, 3));
    editor.insert_text("\n");
    let options = IndexOptions {
        right_aligned: true,
        leader: TabLeader::Hyphen,
        ..IndexOptions::default()
    };
    let before = editor.document().sections().len();
    assert!(editor.insert_index(&options, &Pages));
    let entries = "\nFish\t1, 2\nbig\t2\nold\t2\nReed\t1\n\n\n";
    assert!(text(&editor).ends_with(entries), "{:?}", text(&editor));
    let counts = |editor: &Editor| -> Vec<(u16, Option<SectionStart>)> {
        let count = |section: &SectionProps| section.columns.as_ref().map_or(1, |all| all.count);
        let sections = editor.document().sections();
        let all = sections.iter().map(|(_, own)| (count(own), own.start));
        all.collect()
    };
    let (one, next) = (Some(SectionStart::Continuous), counts(&editor));
    assert_eq!((before, next.len()), (1, 3));
    assert_eq!(next[1..], [(2, one), (1, one)]);
    let tab = |editor: &Editor| top(editor, 4).props.tabs.as_ref().unwrap()[0];
    let first = tab(&editor);
    // Two columns of half the width without half an inch between them.
    assert_eq!((first.position, first.leader), (4_320, TabLeader::Hyphen));
    // Another update keeps the columns and the leader.
    editor.update_fields(None, FieldUpdate::All, &Pages);
    assert_eq!(counts(&editor), next);
    assert_eq!(tab(&editor), first);
    assert!(text(&editor).ends_with(entries));
    let known = Editor::new(reread(&editor));
    assert_eq!(counts(&known), next);
    while editor.undo() {}
    assert_eq!(editor.document().sections().len(), 1);

    // All in one line, and no columns.
    editor.set_caret(at(1, 0));
    editor.mark_index_entry(Some("Fish:big"), None);
    editor.mark_index_entry(Some("Fish:old"), None);
    editor.set_caret(at(2, 3));
    let options = IndexOptions {
        run_in: true,
        columns: 1,
        ..IndexOptions::default()
    };
    assert!(editor.insert_index(&options, &Pages));
    assert!(
        text(&editor).ends_with("endFish: big, 2; old, 2\n\n"),
        "{:?}",
        text(&editor)
    );
    assert_eq!(editor.document().sections().len(), 1);
}

#[test]
fn captions_are_numbered_and_referred_to() {
    let mut editor = editor(&["one", "two", "see "]);
    editor.set_caret(at(1, 0));
    let figure = |text: &str| Caption {
        text: text.into(),
        ..Caption::default()
    };
    editor.insert_caption(&figure(": second"));
    editor.set_caret(at(0, 0));
    editor.insert_caption(&figure(": first"));
    assert_eq!(
        text(&editor),
        "one\nFigure\u{A0}1: first\ntwo\nFigure\u{A0}1: second\nsee \n"
    );
    let targets = editor.targets(TargetKind::Caption);
    assert_eq!(targets.len(), 2);
    editor.set_caret(at(4, 4));
    editor.insert_reference(&targets[1], Shown::LabelAndNumber, true);
    assert!(text(&editor).ends_with("see Figure\u{A0}1\n"));
    editor.insert_text("!");
    assert!(text(&editor).ends_with("see Figure\u{A0}1!\n"));
    editor.update_fields(None, FieldUpdate::All, &NoSource);
    assert!(text(&editor).ends_with("Figure\u{A0}2: second\nsee Figure\u{A0}2!\n"));
    editor.insert_reference(&targets[0], Shown::CaptionText, false);
    assert!(text(&editor).ends_with("!first\n"));
    editor.insert_reference(&targets[0], Shown::Page, false);
    editor.update_fields(None, FieldUpdate::All, &Pages);
    assert!(text(&editor).ends_with("!first2\n"));
    // A number without the label counts as a figure too.
    editor.set_caret(at(0, 0));
    editor.insert_caption(&Caption {
        hides_label: true,
        is_above: true,
        ..figure(" zero")
    });
    assert_eq!(top(&editor, 0).plain_text(), "1 zero");
    assert!(editor.undo());
    // A list of the figures.
    let options = ContentsOptions {
        caption: Some("Figure".into()),
        title: None,
        ..ContentsOptions::default()
    };
    editor.set_caret(at(0, 0));
    editor.insert_contents(&options, &Pages);
    assert!(text(&editor).starts_with("Figure\u{A0}1: first\t3\nFigure\u{A0}2: second\t5\n\none"));
}

#[test]
fn fields_show_dates_numbers_and_conditions() {
    let mut editor = with_table(3, 2);
    let set = |editor: &mut Editor, row: usize, text: &str| {
        let caret = Position::new(StoryId::BODY, Path::top(0).inside(row, 1, 0), 0);
        editor.set_caret(caret);
        editor.delete_forward(None);
        editor.delete_forward(None);
        if text.starts_with('=') {
            editor.insert_field(text, "");
        } else {
            editor.insert_text(text);
        }
    };
    set(&mut editor, 0, "$1,200.50");
    set(&mut editor, 1, "3");
    set(&mut editor, 2, "=SUM(ABOVE) \\# \"#,##0.00\"");
    editor.update_fields(None, FieldUpdate::All, &Pages);
    assert_eq!(cells(&editor, 0)[2][1], "1,203.50");
    let mut shown = |code: &str| {
        editor.set_caret(at(1, 0));
        editor.insert_field(code, "");
        editor.update_fields(None, FieldUpdate::All, &Pages);
        let shown = top(&editor, 1).plain_text();
        editor.undo();
        editor.undo();
        shown
    };
    assert_eq!(shown("DATE \\@ \"d MMMM yyyy\""), "6 May 2024");
    assert_eq!(shown("NUMPAGES \\* ROMAN"), "IX");
    assert_eq!(shown("IF 2 > 1 \"yes\" \"no\""), "yes");
    assert_eq!(shown("IF \"abc\" = \"x*\" \"yes\" \"no\""), "no");
    assert_eq!(shown("= 2 ^ 3 + 1/3"), "8.33");
    assert_eq!(shown("USERNAME \\* Upper"), "ADA");
    assert_eq!(shown("REF nowhere"), "Error! Reference source not found.");
    assert_eq!(shown("NUMWORDS"), "6");
}

#[test]
fn dates_are_in_the_language_of_their_text() {
    let mut editor = editor(&["", ""]);
    let polish = RunProps {
        language: Some("pl-PL".into()),
        ..RunProps::default()
    };
    for (block, picture) in [(0, "d MMMM yyyy"), (1, "MMMM yyyy")] {
        editor.set_caret(at(block, 0));
        editor.format_text(&polish);
        editor.insert_field(&format!("DATE \\@ \"{picture}\""), "");
    }
    editor.update_fields(None, FieldUpdate::All, &Pages);
    assert_eq!(text(&editor), "6 maja 2024\nmaj 2024\n");
}

#[test]
fn links_are_made_changed_and_removed() {
    let mut editor = editor(&["visit the site now"]);
    editor.select(range((0, 10), (0, 14)));
    let link = Hyperlink::to("https://example.com/#top");
    assert!(editor.set_link(&link, None));
    let (place, found) = editor.document().link_at(&at(0, 12)).unwrap();
    assert_eq!(place, TextRange::new(at(0, 10), at(0, 14)));
    assert_eq!(found.target.as_deref(), Some("https://example.com/"));
    assert_eq!(
        top(&editor, 0).runs[1].props.style.as_deref(),
        Some("Hyperlink")
    );
    editor.set_caret(at(0, 12));
    editor.set_link(&Hyperlink::to("mailto:a@example.com"), Some("page"));
    assert_eq!(text(&editor), "visit the page now\n");
    assert_eq!(
        editor
            .document()
            .link_at(&at(0, 12))
            .unwrap()
            .1
            .target
            .as_deref(),
        Some("mailto:a@example.com")
    );
    let again = reread(&editor);
    assert!(again.link_at(&at(0, 12)).is_some());
    editor.set_caret(at(0, 12));
    assert!(editor.remove_link());
    assert_eq!(top(&editor, 0).runs.len(), 1);
    editor.set_caret(at(0, 0));
    editor.set_link(&Hyperlink::to("mailto:b@example.com?x"), None);
    assert_eq!(text(&editor), "b@example.comvisit the page now\n");
}

#[test]
fn notes_have_their_text_and_change_their_kind() {
    let mut editor = editor(&["some text"]);
    editor.set_caret(at(0, 4));
    let story = editor.insert_note(false, None).unwrap();
    editor.insert_text("A note");
    assert_eq!(
        editor.document().story(story).unwrap().plain_text(),
        " A note\n"
    );
    assert!(editor.follow_note());
    assert_eq!(editor.selection().focus, at(0, 5));
    assert!(editor.follow_note());
    assert_eq!(editor.selection().focus.story, story);
    assert_eq!(editor.targets(TargetKind::Footnote)[0].text, "A note");
    let again = reread(&editor);
    assert_eq!(
        again
            .footnotes
            .iter()
            .filter(|note| note.separator.is_none())
            .count(),
        1
    );
    assert_eq!(again.footnotes.len(), 3);
    assert!(editor.convert_notes(true, true));
    assert!(editor
        .document()
        .footnotes
        .iter()
        .all(|note| note.separator.is_some()));
    let again = reread(&editor);
    let note = again
        .endnotes
        .iter()
        .find(|note| note.separator.is_none())
        .unwrap();
    assert_eq!(again.story(note.story).unwrap().plain_text(), " A note\n");
    assert_eq!(again.story(note.story).unwrap().kind, StoryKind::Endnote);
}

#[test]
fn an_index_lists_marked_words() {
    let mut editor = editor(&["Zebra and ant", "ant", ""]);
    editor.set_caret(at(0, 2));
    editor.mark_index_entry(None, None);
    editor.set_caret(at(1, 1));
    editor.mark_index_entry(Some("Insects:ant"), None);
    editor.set_caret(at(0, 0));
    editor.mark_index_entry(Some("Insects:ant"), None);
    assert_eq!(text(&editor), "Zebra and ant\nant\n\n");
    editor.set_caret(at(2, 0));
    editor.insert_field("INDEX \\h \"A\" \\c \"2\"", "");
    editor.update_fields(None, FieldUpdate::All, &Pages);
    assert_eq!(
        text(&editor),
        // The empty paragraphs hold the breaks around the columns.
        "Zebra and ant\nant\n\nI\nInsects\nant, 1, 2\nZ\nZebra, 1\n\n\n"
    );
}

#[test]
fn sections_divide_the_text_and_keep_their_headers() {
    let mut editor = editor(&["one", "two", "three"]);
    let header = editor.open_header(0, false, PageKind::Default).unwrap();
    editor.set_caret(editor.document().start_of(header));
    editor.insert_text("Head");
    assert_eq!(top(&editor, 0).props.style, None, "the body is as it was");
    editor.set_caret(at(1, 1));
    assert!(editor.insert_section_break(SectionStart::NextPage));
    assert_eq!(text(&editor), "one\nt\nwo\nthree\n");
    assert_eq!(editor.selection().focus, at(2, 0));
    assert_eq!(editor.document().sections().len(), 2);
    assert_eq!(
        editor.document().header_of(1, false, PageKind::Default),
        Some(header)
    );
    let wide = editor.section_format().turned(true);
    assert!(editor.format_sections(&wide, SectionScope::Selected));
    let sections = editor.document().sections();
    assert_eq!(sections[0].1.size().width, 12_240);
    assert_eq!(sections[1].1.size().width, 15_840);
    assert!(editor.link_header(1, false, PageKind::Default, false));
    let own = editor
        .document()
        .header_of(1, false, PageKind::Default)
        .unwrap();
    assert_ne!(own, header);
    assert_eq!(editor.document().story(own).unwrap().plain_text(), "Head\n");
    assert!(editor.link_header(1, false, PageKind::Default, true));
    let again = reread(&editor);
    assert_eq!(again.sections().len(), 2);
    assert!(again.header_of(1, false, PageKind::Default).is_some());
    // The text before a deleted break gets the page of what follows; the header stays.
    editor.select(range((1, 0), (2, 0)));
    editor.delete_forward(None);
    assert_eq!(text(&editor), "one\nwo\nthree\n");
    let sections = editor.document().sections();
    assert_eq!(sections.len(), 1);
    assert_eq!(sections[0].1.size().width, 15_840);
    assert_eq!(
        editor.document().header_of(0, false, PageKind::Default),
        Some(header)
    );
    editor.undo();
    assert_eq!(editor.document().sections().len(), 2);
}

#[test]
fn page_numbers_and_watermarks_go_into_the_headers() {
    let mut editor = editor(&["one"]);
    let place = PageNumberPlace::Footer(Justification::Center);
    assert!(editor.insert_page_number(place, Some(["Page ", " of "])));
    let footer = editor
        .document()
        .header_of(0, true, PageKind::Default)
        .unwrap();
    assert_eq!(
        editor.document().story(footer).unwrap().plain_text(),
        "Page 1 of 1\n\n"
    );
    editor.insert_page_number(place, None);
    assert_eq!(
        editor.document().story(footer).unwrap().plain_text(),
        "1\n\n"
    );
    assert!(editor.set_watermark(Some(&Watermark::default())));
    assert_eq!(editor.watermark().as_deref(), Some("DRAFT"));
    let again = reread(&editor);
    assert_eq!(Editor::new(again).watermark().as_deref(), Some("DRAFT"));
    editor.set_watermark(None);
    assert_eq!(editor.watermark(), None);
    let picture = PictureWatermark {
        resource: editor.add_picture("image/png", &b"not a real one"[..]),
        name: "Hill".into(),
        width: 5_943_600 * 2,
        height: 914_400,
        scale: None,
        pale: true,
    };
    assert!(editor.set_picture_watermark(&picture));
    // It is as wide as the text.
    let known = Editor::new(reread(&editor)).picture_watermark().unwrap();
    assert_eq!((known.width, known.height), (5_943_600, 457_200));
    assert!(known.pale && known.name == "Hill");
    assert_eq!(editor.watermark(), None);
    editor.set_watermark(None);
    assert_eq!(editor.picture_watermark(), None);
    editor.set_background(Some([1, 2, 255]));
    assert!(reread(&editor).background.is_some());
}

#[test]
fn pages_have_gradients_patterns_and_pictures_behind_the_text() {
    use {GradientDirection as Direction, GradientOrder as Order};
    let mut editor = editor(&["One"]);
    assert_eq!(editor.document().page_fill(), None);
    let mut fills = vec![PageFill::Color([1, 2, 255])];
    for direction in [
        Direction::Horizontal,
        Direction::Vertical,
        Direction::DiagonalUp,
        Direction::DiagonalDown,
        Direction::Corner,
    ] {
        for order in [
            Order::Forward,
            Order::Backward,
            Order::Inward,
            Order::Outward,
        ] {
            fills.push(PageFill::Gradient(PageGradient {
                colors: vec![(0.0, [255, 0, 0]), (1.0, [0, 0, 255])],
                direction,
                order,
            }));
        }
    }
    for order in [Order::Forward, Order::Backward] {
        fills.push(PageFill::Gradient(PageGradient {
            colors: vec![(0.0, [1, 2, 3]), (0.5, [4, 5, 6]), (1.0, [7, 8, 9])],
            direction: Direction::Center,
            order,
        }));
    }
    fills.push(PageFill::Pattern(PagePattern {
        name: "Steps".into(),
        rows: [0xC0, 0x60, 0x30, 0x18, 0x0C, 0x06, 0x03, 0x81],
        front: [9, 9, 9],
        back: [200, 210, 220],
    }));
    let picture = editor.add_picture("image/png", &b"not a real one"[..]);
    fills.extend([true, false].map(|is_tiled| {
        PageFill::Picture(PagePicture {
            resource: picture,
            name: "Stones".into(),
            is_tiled,
        })
    }));
    for fill in &fills {
        assert!(editor.set_page_fill(Some(fill)));
        let again = reread(&editor).page_fill().expect("the fill is known");
        match (&again, fill) {
            // The number of the data is that of the file.
            (PageFill::Picture(one), PageFill::Picture(other)) => {
                assert_eq!((&one.name, one.is_tiled), (&other.name, other.is_tiled));
            }
            _ => assert_eq!(&again, fill),
        }
        assert!(editor.document().settings.flag("displayBackgroundShape"));
    }
    assert!(editor.undo());
    assert_eq!(
        editor.document().page_fill(),
        fills.iter().nth_back(1).cloned()
    );
    assert!(editor.set_page_fill(None));
    assert!(reread(&editor).background.is_none());
}

#[test]
fn paragraphs_become_a_repeating_section() {
    let mut editor = editor(&["One", "Two"]);
    editor.set_caret(at(0, 1));
    assert!(!editor.is_in_item());
    assert!(editor.insert_control(ControlKind::RepeatingSection(None)));
    assert!(editor.is_in_item());
    assert!(editor.repeat_item());
    assert_eq!(text(&editor), "One\nOne\nTwo\n");
    let again = reread(&editor);
    let kinds: Vec<_> = again
        .controls(StoryId::BODY)
        .into_iter()
        .map(|placed| matches!(placed.control.kind, ControlKind::RepeatingItem))
        .collect();
    assert_eq!(kinds, [false, true, true]);
}

#[test]
fn controls_hold_text_choices_and_ticks() {
    let mut editor = editor(&["name: ", "choice: ", "done: "]);
    editor.set_caret(at(0, 6));
    assert!(editor.insert_control(ControlKind::Text { multi_line: false }));
    assert_eq!(
        text(&editor).lines().next(),
        Some("name: Click or tap here to enter text.")
    );
    assert!(editor.control().unwrap().control.shows_placeholder);
    editor.insert_text("Ada");
    assert_eq!(text(&editor).lines().next(), Some("name: Ada"));
    editor.insert_text("!");
    assert_eq!(text(&editor).lines().next(), Some("name: Ada!"));
    let placed = editor.control().unwrap();
    assert!(!placed.control.shows_placeholder);
    assert_eq!(placed.range, TextRange::new(at(0, 6), at(0, 10)));
    editor.select_range(placed.range);
    editor.delete_forward(None);
    assert!(editor.control().unwrap().control.shows_placeholder);
    assert_eq!(editor.document().controls(StoryId::BODY).len(), 1);

    editor.set_caret(at(1, 8));
    editor.insert_control(ControlKind::DropDown(ControlList {
        items: vec![("One".into(), "1".into()), ("Two".into(), "2".into())],
        last_value: None,
    }));
    let placed = editor.control().unwrap();
    assert!(editor.choose_item(&placed, 1));
    assert_eq!(text(&editor).lines().nth(1), Some("choice: Two"));

    editor.set_caret(at(2, 6));
    editor.insert_control(ControlKind::CheckBox(ControlCheck::default()));
    let placed = editor.control().unwrap();
    assert!(editor.toggle_check(&placed));
    assert_eq!(text(&editor).lines().nth(2), Some("done: \u{2612}"));

    let again = reread(&editor);
    let controls = again.controls(StoryId::BODY);
    assert_eq!(controls.len(), 3);
    assert!(matches!(&controls[2].control.kind, ControlKind::CheckBox(check) if check.checked));
    let placed = editor.control().unwrap();
    assert!(editor.remove_control(&placed));
    assert_eq!(editor.document().controls(StoryId::BODY).len(), 2);
    assert_eq!(text(&editor).lines().nth(2), Some("done: \u{2612}"));
    // Around whole paragraphs.
    editor.select(range((0, 0), (1, 11)));
    editor.insert_control(ControlKind::RichText);
    editor.set_caret(at(1, 2));
    let placed = editor.control().unwrap();
    assert!(placed.is_block);
    assert_eq!(placed.range, TextRange::new(at(0, 0), at(1, 11)));
    assert_eq!(reread(&editor).controls(StoryId::BODY).len(), 3);
}

const PIXEL: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52,
];

#[test]
fn objects_are_put_in_changed_and_moved() {
    let mut editor = editor(&["one", "two"]);
    let resource = editor.add_picture("image/png", PIXEL);
    let picture = Picture {
        resource,
        svg: None,
        width: 2 * 9_144_000,
        height: 9_144_000,
        name: "Picture 1".into(),
        description: "A dot".into(),
    };
    editor.set_caret(at(0, 1));
    assert!(editor.insert_picture(picture));
    let place = editor.selected_object().unwrap();
    assert_eq!(place, at(0, 1));
    let drawing = editor.document().drawing_at(&place).unwrap();
    assert_eq!((drawing.width, drawing.height), (5_943_600, 2_971_800));
    assert_eq!(drawing.picture_resource(), Some(resource));
    assert!(drawing.anchor.is_none());
    editor.set_object_wrap(&place, Some((TextWrap::Square(WrapSide::Both), false)));
    let place = editor.selected_object().unwrap();
    let to = at(1, 2);
    let moved = editor.move_object(
        &place,
        Some(&to),
        (HorizontalBase::Column, Place::Offset(1000)),
        (VerticalBase::Paragraph, Place::Offset(-500)),
    );
    assert_eq!(moved, Some(at(1, 0)));
    editor.change_drawing(&at(1, 0), |drawing| {
        drawing.set_rotation(90 * 60_000);
        drawing.set_crop([50_000, 0, 0, 0]);
    });
    editor.describe_object(&at(1, 0), "A <dot>");
    let again = reread(&editor);
    let drawing = again.drawing_at(&at(1, 0)).unwrap();
    let anchor = drawing.anchor.as_ref().unwrap();
    // The middle stays where it was, and the box that is placed lies across.
    let half = (5_943_600 - 2_971_800) / 2;
    assert_eq!(
        anchor.horizontal,
        (HorizontalBase::Column, Place::Offset(1000 + half))
    );
    assert_eq!(
        anchor.vertical,
        (VerticalBase::Paragraph, Place::Offset(-500 - half))
    );
    assert_eq!(anchor.wrap, TextWrap::Square(WrapSide::Both));
    assert_eq!(drawing.rotation(), 90 * 60_000);
    assert_eq!(drawing.width, 2_971_800);
    assert_eq!(&*drawing.description, "A <dot>");
    assert_eq!(
        again
            .resource_data(drawing.picture_resource().unwrap())
            .unwrap()
            .0[..],
        *PIXEL
    );

    editor.set_caret(at(0, 0));
    let anchor = Anchor::default();
    assert!(editor.insert_shape("rect", (914_400, 914_400), &anchor, true));
    assert_eq!(editor.story().kind, StoryKind::TextBox);
    editor.insert_text("In a box");
    editor.set_caret(at(0, 0));
    assert!(editor.insert_shape("ellipse", (914_400, 914_400), &anchor, false));
    let ellipse = editor.selected_object().unwrap();
    let order = |editor: &Editor, place: &Position| {
        let drawing = editor.document().drawing_at(place).unwrap();
        drawing.anchor.as_ref().unwrap().order
    };
    let text_box = at(0, 1);
    assert!(order(&editor, &ellipse) > order(&editor, &text_box));
    editor.order_object(&ellipse, ObjectOrder::Backward);
    assert!(order(&editor, &ellipse) < order(&editor, &text_box));
    assert!(editor.open_shape_text(&ellipse));
    editor.insert_text("round");
    let again = reread(&editor);
    let stories: Vec<String> = again
        .drawings(StoryId::BODY)
        .iter()
        .filter_map(|(_, object)| match &**object {
            Object::Drawing(drawing) => drawing.stories.first().copied(),
            _ => None,
        })
        .map(|story| again.story(story).unwrap().plain_text())
        .collect();
    assert_eq!(stories, ["round\n", "In a box\n"]);
}

#[test]
fn text_is_sorted_and_becomes_a_table() {
    let mut editor = editor(&["name\tage", "Bob\t12", "ada\t7", "Cy\t101"]);
    editor.select(range((0, 0), (3, 2)));
    let by_age = SortKey {
        column: Some(1),
        kind: SortKind::Number,
        descending: true,
    };
    assert!(editor.sort(&[by_age], true, Separator::Tab));
    assert_eq!(text(&editor), "name\tage\nCy\t101\nBob\t12\nada\t7\n");
    assert!(editor.text_to_table(Separator::Tab, None));
    assert_eq!(
        cells(&editor, 0),
        [["name", "age"], ["Cy", "101"], ["Bob", "12"], ["ada", "7"]]
    );
    let by_name = SortKey {
        column: Some(0),
        ..SortKey::default()
    };
    editor.sort(&[by_name], true, Separator::Tab);
    assert_eq!(
        cells(&editor, 0),
        [["name", "age"], ["ada", "7"], ["Bob", "12"], ["Cy", "101"]]
    );
    assert!(editor.table_to_text(Separator::Char(';')));
    assert_eq!(text(&editor), "name;age\nada;7\nBob;12\nCy;101\n\n");
}

#[test]
fn a_large_first_letter_is_taken_out_and_put_back() {
    let mut editor = editor(&["Once upon", "a time"]);
    editor.set_caret(at(0, 3));
    let look = DropCapLook {
        kind: DropCap::Drop,
        lines: 3,
        distance: 0,
        font: None,
    };
    assert!(editor.set_drop_cap(Some(&look), 14.0));
    assert_eq!(text(&editor), "O\nnce upon\na time\n");
    assert_eq!(top(&editor, 0).props.frame.as_ref().unwrap().lines, Some(3));
    assert!(editor.set_drop_cap(None, 14.0));
    assert_eq!(text(&editor), "Once upon\na time\n");
    assert!(top(&editor, 0).props.frame.is_none());
    assert_eq!(top(&editor, 0).runs.len(), 1);
}

#[test]
fn a_gesture_is_one_step_and_leaves_nothing_when_it_is_given_up() {
    let mut editor = editor(&["one"]);
    editor.set_caret(at(0, 3));
    editor.insert_text(" two");
    editor.undo();
    editor.begin_gesture();
    for typed in ["a", "ab", "abc"] {
        editor.update_gesture(Action::Typing, |editor| editor.insert_text(typed));
        assert_eq!(text(&editor), format!("one{typed}\n"));
    }
    assert!(editor.cancel_gesture());
    assert_eq!(text(&editor), "one\n");
    assert!(
        editor.redo(),
        "what was undone before can still be done again"
    );
    assert_eq!(text(&editor), "one two\n");

    editor.begin_gesture();
    editor.update_gesture(Action::Typing, |editor| editor.insert_text("x"));
    editor.update_gesture(Action::Typing, |editor| editor.insert_text("xy"));
    assert!(editor.end_gesture());
    assert_eq!(text(&editor), "one twoxy\n");
    editor.undo();
    assert_eq!(text(&editor), "one two\n");
}

#[test]
fn new_rows_are_selected_whole() {
    let mut editor = with_table(2, 3);
    editor.set_caret(Position::new(
        StoryId::BODY,
        Path::top(0).inside(1, 1, 0),
        0,
    ));
    assert!(editor.insert_rows(true));
    let selected = editor.selected_cells().unwrap();
    assert_eq!((selected.rows, selected.columns), ((2, 2), (0, 3)));
    assert!(editor.selection().cells);
}

#[test]
fn paragraphs_and_rows_move_past_each_other() {
    let mut editor = editor(&["one", "two", "three"]);
    editor.select(range((0, 1), (1, 2)));
    assert!(editor.move_paragraphs(true));
    assert_eq!(text(&editor), "three\none\ntwo\n");
    assert_eq!(*editor.selection(), range((1, 1), (2, 2)));
    assert!(!editor.move_paragraphs(true));
    assert!(editor.move_paragraphs(false));
    assert_eq!(text(&editor), "one\ntwo\nthree\n");
    assert!(!editor.move_paragraphs(false));

    let mut editor = with_table(3, 2);
    let before = cells(&editor, 0);
    select_cells(&mut editor, (0, 0), (0, 1));
    assert!(editor.move_paragraphs(true));
    let after = cells(&editor, 0);
    assert_eq!((&after[0], &after[1]), (&before[1], &before[0]));
    assert_eq!(
        editor.selected_cells().map(|cells| cells.rows),
        Some((1, 1))
    );
}

#[test]
fn pictures_have_links() {
    let mut editor = editor(&["one", "two", "three"]);
    editor.set_caret(at(1, 1));
    let resource = editor.add_picture("image/png", PIXEL);
    assert!(editor.insert_picture(Picture {
        resource,
        svg: None,
        width: 914_400,
        height: 914_400,
        name: "Lake".into(),
        description: String::new(),
    }));
    let place = editor.selected_object().unwrap();
    assert_eq!(editor.document().link_at(&place), None);
    assert!(!editor.remove_link() || editor.document().link_at(&place).is_none());
    let mut link = Hyperlink::to("https://example.com/a#part");
    link.tooltip = Some("Go there".into());
    editor.select(Selection::new(place.clone(), place.with_offset(2)));
    assert!(editor.set_link(&link, None));
    assert_eq!(
        text(&editor).matches("example").count(),
        0,
        "the text stays"
    );
    let same = |document: &Document, link: &Hyperlink| {
        let (range, found) = document.link_at(&place).unwrap();
        assert_eq!(range.start, place);
        let parts = |link: &Hyperlink| {
            (
                link.target.clone(),
                link.anchor.clone(),
                link.tooltip.clone(),
            )
        };
        assert_eq!(parts(&found), parts(link));
    };
    same(editor.document(), &link);
    same(&reread(&editor), &link);

    // To a place in the document.
    let target = editor.targets(TargetKind::Bookmark);
    assert!(target.is_empty());
    let inside = Hyperlink {
        anchor: Some("_top".into()),
        ..Hyperlink::default()
    };
    assert!(editor.set_link(&inside, None));
    same(editor.document(), &inside);
    let again = reread(&editor);
    same(&again, &inside);

    // All links of the text in their order.
    editor.set_caret(at(0, 0));
    editor.select(Selection::new(at(0, 0), at(0, 3)));
    editor.set_link(&link, None);
    editor.set_caret(at(2, 5));
    editor.insert_field("HYPERLINK \"https://example.com/field\"", "field");
    let links = editor.document().links(StoryId::BODY);
    let starts: Vec<u32> = links
        .iter()
        .map(|(range, _)| range.start.path.block)
        .collect();
    assert_eq!(starts, [0, 1, 2]);
    assert_eq!(
        links[2].1.target.as_deref(),
        Some("https://example.com/field")
    );
    assert_eq!(editor.document().text_of(&links[2].0), "field");

    editor.select(Selection::new(place.clone(), place.with_offset(2)));
    assert!(editor.remove_link());
    assert_eq!(editor.document().link_at(&place), None);
    assert!(editor.undo());
    same(editor.document(), &inside);
}

#[test]
fn headings_change_their_level() {
    let mut editor = editor(&["Title", "Text"]);
    editor.select(Selection::at(at(0, 0)));
    assert!(editor.change_outline(false));
    let style = |editor: &mut Editor| {
        let id = editor.format().paragraph_style;
        let document = editor.document();
        document
            .styles
            .get(&id.expect("a style"))
            .map(|style| style.name.to_string())
    };
    assert_eq!(style(&mut editor).as_deref(), Some("heading 1"));
    assert!(editor.change_outline(true));
    assert!(editor.change_outline(true));
    assert_eq!(style(&mut editor).as_deref(), Some("heading 3"));
    assert_eq!(*editor.selection(), Selection::at(at(0, 0)));
}

#[test]
fn fields_become_text_and_digits_become_letters() {
    let mut editor = editor(&["page "]);
    editor.select(Selection::at(at(0, 5)));
    editor.insert_field("PAGE", "12");
    assert!(editor.unlink_fields());
    assert_eq!(text(&editor), "page 12\n");
    assert!(editor.document().body().fields(StoryId::BODY).is_empty());
    editor.insert_text(" 2014");
    assert!(editor.toggle_code());
    assert_eq!(text(&editor), "page 12 \u{2014}\n");
    assert!(editor.toggle_code());
    assert_eq!(text(&editor), "page 12 2014\n");
}

#[test]
fn text_that_looks_the_same_is_selected_together() {
    let mut editor = editor(&["bold text bold", "bold"]);
    for (block, from, to) in [(0, 0, 4), (0, 10, 14), (1, 0, 4)] {
        editor.select(range((block, from), (block, to)));
        editor.toggle(Toggle::Bold);
    }
    editor.select(Selection::at(at(0, 12)));
    assert!(editor.select_similar());
    assert_eq!(editor.selection().ranges(editor.document()).len(), 3);
    editor.toggle(Toggle::Bold);
    assert!(editor.select_similar());
    assert_eq!(editor.selection().ranges(editor.document()).len(), 2);
}

#[test]
fn headings_move_with_the_text_under_them() {
    let mut editor = editor(&["One", "a", "Two", "b", "Three", "c"]);
    for (block, style) in [(0, "heading 1"), (2, "heading 2"), (4, "heading 1")] {
        editor.select(Selection::at(at(block, 0)));
        assert!(editor.set_style_by_name(style));
    }
    let outline = |editor: &mut Editor| {
        let headings = editor.headings().into_iter();
        headings
            .map(|heading| (heading.level, heading.text, heading.range.start.path.block))
            .collect::<Vec<_>>()
    };
    let headings = editor.headings();
    assert_eq!(
        outline(&mut editor),
        [
            (1, "One".to_owned(), 0),
            (2, "Two".to_owned(), 2),
            (1, "Three".to_owned(), 4)
        ]
    );
    editor.select(Selection::at(at(3, 1)));
    // Not behind itself, and not into itself.
    assert!(!editor.move_heading(&headings, 0, Some(1)));
    assert!(!editor.move_heading(&headings, 0, Some(2)));
    assert!(editor.move_heading(&headings, 2, Some(0)));
    assert_eq!(text(&editor), "Three\nc\nOne\na\nTwo\nb\n");
    assert_eq!(*editor.selection(), Selection::at(at(5, 1)));
    let headings = editor.headings();
    assert!(editor.move_heading(&headings, 0, None));
    assert_eq!(text(&editor), "One\na\nTwo\nb\nThree\nc\n");
    assert_eq!(*editor.selection(), Selection::at(at(3, 1)));
    let headings = editor.headings();
    assert!(editor.change_heading(&headings, 0, true));
    assert_eq!(
        outline(&mut editor)
            .iter()
            .map(|heading| heading.0)
            .collect::<Vec<_>>(),
        [2, 3, 1]
    );
    assert!(editor.select_heading(&headings, 0));
    assert_eq!(*editor.selection(), range((0, 0), (4, 0)));
    assert!(editor.undo());
    assert!(editor.undo());
    assert_eq!(text(&editor), "Three\nc\nOne\na\nTwo\nb\n");
}

#[test]
fn comments_get_other_text() {
    let mut editor = editor(&["some text"]);
    editor.select(range((0, 0), (0, 4)));
    let id = editor.add_comment("First").expect("a comment");
    let place = editor.place_of_comment(id);
    assert_eq!(editor.comment_text(id).as_deref(), Some("First"));
    assert!(!editor.set_comment_text(id, "First"));
    assert!(editor.set_comment_text(id, "Second\nline"));
    assert_eq!(editor.comment_text(id).as_deref(), Some("Second\nline"));
    assert_eq!(editor.place_of_comment(id), place);
    assert_eq!(editor.document().comments.len(), 1);
    assert!(editor.undo());
    assert_eq!(editor.comment_text(id).as_deref(), Some("First"));
}

#[test]
fn places_are_gone_to_by_their_kind() {
    let mut editor = editor(&["One", "text", "Two"]);
    for block in [0, 2] {
        editor.select(Selection::at(at(block, 0)));
        editor.set_style_by_name("heading 1");
    }
    editor.select(Selection::at(at(1, 2)));
    assert!(editor.insert_note(false, Some("Note")).is_some());
    let note = editor.places(PlaceKind::Footnote);
    assert_eq!(note, [at(1, 2)]);
    editor.select(Selection::at(at(0, 0)));
    assert!(editor.go_to_place(PlaceKind::Heading, true));
    assert_eq!(*editor.selection(), Selection::at(at(2, 0)));
    assert!(!editor.go_to_place(PlaceKind::Heading, true));
    assert!(editor.go_to_place(PlaceKind::Footnote, false));
    assert_eq!(*editor.selection(), Selection::at(at(1, 2)));
    assert!(editor.go_to_numbered(PlaceKind::Section, 0));
    assert_eq!(*editor.selection(), Selection::at(at(0, 0)));
    assert!(!editor.go_to_numbered(PlaceKind::Table, 0));
}

/// A fraction with text in its parts, as Word writes it.
const FRACTION: &str = concat!(
    r#"<m:oMath xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" "#,
    r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
    r#"<m:f><m:fPr><m:ctrlPr><w:rPr><w:rFonts w:ascii="Cambria Math" w:hAnsi="Cambria Math"/></w:rPr></m:ctrlPr></m:fPr>"#,
    r#"<m:num><m:r><w:rPr><w:rFonts w:ascii="Cambria Math" w:hAnsi="Cambria Math"/></w:rPr><m:t>a</m:t></m:r></m:num>"#,
    r#"<m:den><m:r><m:t>b</m:t></m:r></m:den></m:f></m:oMath>"#,
);

#[test]
fn an_equation_is_an_object_of_the_text() {
    let mut editor = editor(&["some text"]);
    let element = Arc::new(ferroui_openxml::Element::parse(FRACTION).unwrap());
    editor.select(range((0, 5), (0, 9)));
    let place = editor.insert_equation(element.clone()).expect("a place");
    assert_eq!(place, at(0, 5));
    assert_eq!(*editor.selection(), Selection::at(place.clone()));
    assert!(editor.document().equation_at(&place).is_some());
    assert!(editor.document().equation_at(&at(0, 4)).is_none());

    // Letters typed in it are undone together, and what is typed elsewhere in it alone.
    for (index, begins) in [true, false, false, true, false].into_iter().enumerate() {
        let mut other = (*element).clone();
        other.set_attr(ferroui_openxml::Ns::NONE, "n", index.to_string());
        if index == 3 {
            editor.interrupt_typing();
        }
        assert!(editor.set_equation(&place, Arc::new(other), Some(begins)));
    }
    let known = |editor: &Editor| {
        let equation = editor.document().equation_at(&at(0, 5)).expect("it");
        equation.element.attr("n").map(str::to_owned)
    };
    assert_eq!(known(&editor).as_deref(), Some("4"));
    editor.undo();
    assert_eq!(known(&editor).as_deref(), Some("2"));
    editor.undo();
    assert_eq!(known(&editor), None);

    let place = editor.isolate_equation(&place).expect("a place");
    assert_eq!(place, at(1, 0));
    assert_eq!(top(&editor, 0).plain_text(), "some ");
    assert!(editor.delete_equation(&place));
    assert!(top(&editor, 1).is_empty());
}

#[test]
fn formatting_reaches_into_equations() {
    let mut editor = editor(&["x"]);
    let element = ferroui_openxml::Element::parse(FRACTION).unwrap();
    editor.insert_equation(Arc::new(element));
    editor.select(range((0, 0), (0, 2)));
    editor.toggle(Toggle::Bold);
    editor.format_text(&RunProps {
        size: Some(40),
        font_ascii: Some(FontRef::Name("Arial".into())),
        ..RunProps::default()
    });
    let equation = editor.document().equation_at(&at(0, 0)).expect("it");
    let text = equation.element.to_xml();
    // The fraction line and both letters.
    assert_eq!(text.matches(r#"<w:sz w:val="40"/>"#).count(), 3, "{text}");
    assert_eq!(text.matches(r#"<m:sty m:val="bi"/>"#).count(), 2, "{text}");
    assert!(!text.contains("Arial"), "{text}");
    let fragment = Fragment::from_equation(equation.element.clone());
    assert!(fragment.equation().is_some());
    assert!(Fragment::from_text("x").equation().is_none());
}

#[test]
fn a_chart_has_a_part_of_its_own() {
    let mut editor = editor(&["text"]);
    let space = |value: &str| {
        const C: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
        let text = format!(
            r#"<c:chartSpace xmlns:c="{C}"><c:style val="{value}"/><c:chart/><c:printSettings/></c:chartSpace>"#
        );
        ferroui_openxml::Element::parse(&text).unwrap()
    };
    let style = |editor: &Editor, place: &Position| {
        let chart = editor.document().chart_at(place).expect("a chart");
        let style = chart.child_val(ferroui_openxml::Ns::C, "style");
        style.map(str::to_owned)
    };
    editor.set_caret(at(0, 2));
    assert!(editor.insert_chart(&space("1"), b"data", "Chart 1"));
    let place = at(0, 2);
    let known = |editor: &Editor| {
        let data = editor.document().chart_workbook(&at(0, 2));
        data.map(|data| data.to_vec())
    };
    assert_eq!(known(&editor).as_deref(), Some(b"data".as_slice()));

    // A change of the looks keeps the data, and a change of the data the rest.
    assert!(editor.set_chart(&place, &editor.document().chart_at(&place).unwrap(), None));
    assert_eq!(known(&editor).as_deref(), Some(b"data".as_slice()));
    assert!(editor.set_chart(&place, &space("2"), Some(b"other")));
    assert_eq!(known(&editor).as_deref(), Some(b"other".as_slice()));
    assert_eq!(style(&editor, &place).as_deref(), Some("2"));
    assert!(editor.undo());
    assert_eq!(style(&editor, &place).as_deref(), Some("1"));
    assert_eq!(known(&editor).as_deref(), Some(b"data".as_slice()));

    // A copy is a chart of its own, and the file has nothing that is not used.
    editor.select(Selection::new(place.clone(), at(0, 3)));
    let copy = editor.copy().expect("a fragment");
    editor.set_caret(at(0, 5));
    assert!(editor.paste(&copy, PasteMode::KeepSource));
    let data = crate::docx::write_bytes(editor.document(), Default::default()).unwrap();
    let package = ferroui_openxml::Package::open(data.clone()).unwrap();
    let count = |folder: &str| {
        let parts = package.parts().iter();
        parts.filter(|part| part.uri().starts_with(folder)).count()
    };
    assert_eq!((count("/word/charts/"), count("/word/embeddings/")), (2, 2));
    let document = crate::docx::read_bytes(data).unwrap();
    for offset in [2, 5] {
        assert!(document.chart_at(&at(0, offset)).is_some());
        let data = document.chart_workbook(&at(0, offset)).expect("its data");
        assert_eq!(&*data, b"data");
    }
}

/// The choices and what they require, from the file of a document.
fn requirements(data: &[u8]) -> Vec<String> {
    use ferroui_openxml::{Ns, Package};
    let package = Package::open(data.to_vec()).unwrap();
    let text = package.part("/word/document.xml").unwrap().element();
    let mut all = Vec::new();
    text.unwrap().visit(&mut |element| {
        if element.is(Ns::MC, "Choice") {
            all.extend(element.attr("Requires").map(str::to_owned));
        }
    });
    all
}

#[test]
fn a_chart_of_office_2016_has_another_part() {
    use ferroui_openxml::{ct, rel, Element, Ns};
    let space = |layout: &str| {
        let ns = Ns::CX.uri();
        let text = format!(
            r#"<cx:chartSpace xmlns:cx="{ns}"><cx:chartData><cx:data id="0"/></cx:chartData><cx:chart><cx:plotArea><cx:plotAreaRegion><cx:series layoutId="{layout}"/></cx:plotAreaRegion></cx:plotArea></cx:chart></cx:chartSpace>"#
        );
        Element::parse(&text).unwrap()
    };
    let older = format!(
        r#"<c:chartSpace xmlns:c="{}"><c:chart/></c:chartSpace>"#,
        Ns::C.uri()
    );
    let older = Element::parse(&older).unwrap();
    let mut editor = editor(&["text"]);
    let place = at(0, 2);
    editor.set_caret(place.clone());
    assert!(editor.insert_chart(&space("waterfall"), b"data", "Chart"));
    let drawing = editor.document().drawing_at(&place).expect("a drawing");
    assert_eq!(&*drawing.name, "Chart 1");
    let file =
        |editor: &Editor| crate::docx::write_bytes(editor.document(), Default::default()).unwrap();
    let part = |data: &[u8]| {
        let document = crate::docx::read_bytes(data.to_vec()).unwrap();
        let resource = document.drawing_at(&at(0, 2))?.chart_resource()?;
        let known = document.resources.get(resource)?.clone();
        let content_type = document.package().part(&known.target)?.content_type();
        assert_eq!(&*document.chart_workbook(&at(0, 2))?, b"data");
        let space = document.chart_at(&at(0, 2))?;
        let data = space.child(Ns::CX, "chartData").unwrap_or(&space);
        let first = data.elements().next()?;
        Some((
            known.relationship.to_string(),
            content_type.to_owned(),
            first.local.to_string(),
        ))
    };
    let extended = Some((
        rel::EXTENDED_CHART.to_owned(),
        ct::EXTENDED_CHART.to_owned(),
        "externalData".to_owned(),
    ));
    let data = file(&editor);
    assert_eq!(requirements(&data), ["cx1"]);
    assert_eq!(part(&data), extended);

    // Another kind of them can need a later version, and the older kinds need none.
    assert!(editor.set_chart(&place, &space("funnel"), Some(b"data")));
    let data = file(&editor);
    assert_eq!(requirements(&data), ["cx2"]);
    assert_eq!(part(&data), extended);
    assert!(editor.set_chart(&place, &older, Some(b"data")));
    let data = file(&editor);
    assert!(requirements(&data).is_empty());
    let (relationship, content_type, _) = part(&data).expect("a chart");
    assert_eq!(relationship, rel::CHART);
    assert_eq!(content_type, ct::CHART);
    assert!(editor.undo());
    assert_eq!(part(&file(&editor)), extended);

    // A copy in another document has its data too.
    editor.select(Selection::new(place.clone(), at(0, 3)));
    let copy = editor.copy().expect("a fragment");
    let mut other = self::editor(&["text"]);
    other.set_caret(place);
    assert!(other.paste(&copy, PasteMode::KeepSource));
    assert_eq!(part(&file(&other)), extended);
}

#[test]
fn a_drawing_that_is_not_known_moves_with_what_is_shown_for_it() {
    use ferroui_openxml::{compatibility::alternate, Element, Ns};
    let drawing = |content: &str| {
        let text = format!(
            r#"<w:drawing xmlns:w="{}" xmlns:wp="{}" xmlns:a="{}"><wp:inline><wp:extent cx="100" cy="100"/><wp:docPr id="1" name="Map"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri="{content}"/></a:graphic></wp:inline></w:drawing>"#,
            Ns::W.uri(),
            Ns::WP.uri(),
            Ns::A.uri()
        );
        Element::parse(&text).unwrap()
    };
    let later = Ns::intern("urn:later", "later");
    let both = alternate(later, drawing("urn:map"), Some(drawing("urn:picture")));
    let mut map = Drawing::from_element(both, Vec::new());
    assert_eq!((map.width, &*map.name), (100, "Map"));
    assert!(map.set_size(200, 300));
    assert_eq!((map.width, map.height), (200, 300));
    let mut seen = Vec::new();
    map.element.visit(&mut |element| {
        seen.extend(element.attr("cx").map(str::to_owned));
        seen.extend(element.attr("uri").map(str::to_owned));
    });
    assert_eq!(seen, ["200", "urn:map", "200", "urn:picture"]);
}

#[test]
fn a_diagram_keeps_its_shapes() {
    use ferroui_openxml::{rel, Element, Ns};
    let mut source = Document::blank();
    let data = r#"<dgm:dataModel xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"><dgm:extLst><a:ext xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" uri="x"><dsp:dataModelExt xmlns:dsp="http://schemas.microsoft.com/office/drawing/2008/diagram" relId="rId77"/></a:ext></dgm:extLst></dgm:dataModel>"#;
    let shapes = r#"<dsp:drawing xmlns:dsp="http://schemas.microsoft.com/office/drawing/2008/diagram"><dsp:spTree/></dsp:drawing>"#;
    let mut ids = Element::new(Ns::DGM, "relIds");
    for (name, relationship, part) in [
        ("dm", rel::DIAGRAM_DATA, data),
        ("drawing", rel::DIAGRAM_PERSIST_LAYOUT, shapes),
    ] {
        let stem = format!("/word/diagrams/{name}");
        let index = source.add_part(
            relationship,
            &stem,
            "xml",
            "application/xml",
            part.as_bytes(),
        );
        ids.set_attr(Ns::R, name, index.to_string());
    }
    let mut editor = Editor::new(source);
    let uri = "http://schemas.openxmlformats.org/drawingml/2006/diagram";
    let drawing = Drawing::graphic("Diagram", "", (914_400, 914_400), uri, ids, Vec::new());
    assert!(editor.insert_drawing(drawing, Action::InsertObject));

    let has_shapes = |document: &Document| {
        let drawing = document.drawing_at(&at(0, 0)).expect("the drawing");
        let ids = drawing.graphic_content().expect("its content");
        document.diagram_shapes(ids).is_some()
    };
    // The name of the relationship follows into the data, also in another document.
    let data = crate::docx::write_bytes(editor.document(), Default::default()).unwrap();
    let document = crate::docx::read_bytes(data).unwrap();
    assert!(has_shapes(&document));
    let mut other = Editor::new(Document::blank());
    let mut editor = Editor::new(document);
    editor.select(Selection::new(at(0, 0), at(0, 1)));
    assert!(other.paste(&editor.copy().expect("a fragment"), PasteMode::KeepSource));
    let data = crate::docx::write_bytes(other.document(), Default::default()).unwrap();
    assert!(has_shapes(&crate::docx::read_bytes(data).unwrap()));
}

#[test]
fn a_cover_page_is_put_before_the_text_and_taken_away() {
    let mut editor = Editor::new(Document::blank());
    editor.insert_text("The text");
    let cover = |text: &str| {
        let mut cover = Editor::new(Document::blank());
        cover.insert_text(text);
        Fragment::new(cover.document().clone(), false)
    };
    assert!(!editor.has_cover());
    assert!(editor.set_cover(Some(&cover("One"))));
    assert!(editor.has_cover());
    let text = |editor: &Editor| editor.document().body().plain_text();
    assert_eq!(text(&editor), "One\n\u{c}\nThe text\n");
    assert_eq!(top(&editor, 1).text, [chars::PAGE_BREAK]);
    // The caret is behind the cover.
    assert_eq!(editor.selection().focus.path, Path::top(2));
    // A new one takes the place of the old one.
    assert!(editor.set_cover(Some(&cover("Two"))));
    assert_eq!(text(&editor), "Two\n\u{c}\nThe text\n");
    assert!(editor.set_cover(None));
    assert_eq!(text(&editor), "The text\n");
    assert!(!editor.set_cover(None));
    editor.undo();
    assert!(editor.has_cover());
}

#[test]
fn a_cover_page_shows_the_properties_of_the_document() {
    let mut editor = Editor::new(Document::blank());
    editor.insert_text("The text");
    let mut cover = Editor::new(Document::blank());
    let words = |property, words| PropertyPrompt::new(property, words);
    cover.insert_property_prompt(&words(DocumentProperty::Title, "[Document title]"));
    cover.insert_text(" by ");
    cover.insert_property_prompt(&PropertyPrompt {
        usual: Some("Ada"),
        ..words(DocumentProperty::Author, "[Author name]")
    });
    cover.insert_text(" in ");
    cover.insert_property_prompt(&PropertyPrompt {
        usual: Some("2024-05-06"),
        picture: Some("yyyy"),
        ..words(DocumentProperty::PublishDate, "[Year]")
    });
    // A box on the page shows one too.
    let look = ShapeLook::default();
    let anchor = Anchor::default();
    cover.insert_box(("rect", "Box"), (9525, 9525), &anchor, &look);
    cover.insert_property_prompt(&PropertyPrompt {
        usual: Some("Ferro"),
        ..words(DocumentProperty::Company, "[Company name]")
    });
    let cover = Fragment::new(cover.document().clone(), false);
    assert!(editor.set_cover(Some(&cover)));
    let company = editor.document().extended.get("Company");
    assert_eq!(company.as_deref(), Some("Ferro"));
    let line = |editor: &Editor| top(editor, 0).plain_text();
    assert_eq!(line(&editor), "[Document title] by Ada in 2024");
    assert_eq!(editor.document().core.creator.as_deref(), Some("Ada"));
    // What is typed there is the property.
    editor.set_caret(at(0, 3));
    editor.insert_text("Report");
    assert_eq!(line(&editor), "Report by Ada in 2024");
    assert_eq!(editor.document().core.title.as_deref(), Some("Report"));
    let again = reread(&editor);
    let all = again.controls(StoryId::BODY);
    let bound = all.iter().filter_map(|placed| placed.control.property());
    assert_eq!(bound.count(), 3);
}

#[test]
fn prompts_keep_their_look_when_they_are_filled() {
    let mut editor = Editor::new(Document::blank());
    let mut large = RunProps {
        bold: Some(true),
        ..RunProps::default()
    };
    large.set_size(60);
    editor.format_text(&large);
    assert!(editor.insert_prompt("Title", "[Title]"));
    // What follows is not in the control.
    editor.insert_text(" and");
    let text = |editor: &Editor| editor.document().body().plain_text();
    assert_eq!(text(&editor), "[Title] and\n");
    let inside = Position::new(StoryId::BODY, Path::top(0), 3);
    assert!(editor.document().control_at(&inside).is_some());
    let behind = Position::new(StoryId::BODY, Path::top(0), 10);
    assert!(editor.document().control_at(&behind).is_none());
    editor.set_caret(inside.clone());
    editor.insert_text("Report");
    assert_eq!(text(&editor), "Report and\n");
    editor.set_caret(inside);
    let format = editor.format();
    assert_eq!(format.run.bold, Some(true));
    assert_eq!(format.run.size, Some(60));
}

#[test]
fn page_numbers_are_taken_out_of_headers() {
    let mut editor = Editor::new(Document::blank());
    let place = PageNumberPlace::Footer(Justification::Center);
    assert!(!editor.remove_page_numbers());
    editor.insert_page_number(place, Some(["Page ", " of "]));
    editor.fill_header(false, &mut |editor| {
        editor.insert_text("Chapter ");
        editor.insert_field("PAGE", "1");
    });
    assert!(editor.remove_page_numbers());
    let story = |editor: &Editor, footer| {
        let story = editor.document().header_of(0, footer, PageKind::Default);
        let content = editor.document().story(story.unwrap()).unwrap();
        content.plain_text()
    };
    assert_eq!(story(&editor, true), "\n");
    assert_eq!(story(&editor, false), "Chapter \n");
    assert!(!editor.remove_page_numbers());
}

#[test]
fn a_table_of_contents_is_taken_away_with_its_title() {
    let mut editor = Editor::new(Document::blank());
    editor.insert_text("One\nTwo");
    editor.set_style_by_name("heading 1");
    editor.set_caret(editor.document().start_of(StoryId::BODY));
    assert!(!editor.remove_contents());
    editor.insert_contents(&ContentsOptions::default(), &NoSource);
    assert!(editor.document().body().blocks.len() > 3);
    assert!(editor.remove_contents());
    assert_eq!(editor.document().body().plain_text(), "One\nTwo\n");
}

#[test]
fn a_style_set_changes_the_styles_and_not_the_text() {
    let mut editor = Editor::new(Document::blank());
    editor.insert_text("Heading");
    editor.set_style_by_name("heading 1");
    let size = |editor: &Editor| {
        let style = editor.document().styles.by_name("heading 1").unwrap();
        (style.props.run.size, style.props.run.color)
    };
    let before = size(&editor);
    for set in StyleSet::all() {
        assert!(editor.set_style_set(set), "{}", set.name);
        assert_eq!(editor.document().body().plain_text(), "Heading\n");
    }
    assert_ne!(size(&editor), before);
    while editor.undo() {}
    for spacing in ParagraphSpacing::ALL {
        editor.set_paragraph_spacing(spacing.after, spacing.line);
        assert_eq!(editor.paragraph_spacing(), (spacing.after, spacing.line));
    }
    let colors = [[1, 2, 3]; 12];
    assert!(editor.set_theme_colors("Mine", &colors));
    assert!(editor.set_theme_fonts("Mine", "One", "Two"));
    assert_eq!(editor.theme_names(), (Some("Mine"), Some("Mine")));
}

#[test]
fn effects_of_text_are_those_of_shapes_with_transparency() {
    let parse = |text: &str| ferroui_openxml::Element::parse(text).unwrap();
    let glow = parse(
        "<a:glow xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" rad=\"63500\">\
         <a:schemeClr val=\"accent1\"><a:alpha val=\"40000\"/></a:schemeClr></a:glow>",
    );
    let mut editor = Editor::new(Document::blank());
    editor.insert_text("Text");
    editor.select(Selection::new(
        editor.document().start_of(StoryId::BODY),
        editor.document().end_of(StoryId::BODY),
    ));
    assert!(editor.set_text_effects(&["glow"], std::slice::from_ref(&glow)));
    let effects = editor.format().run.effects.unwrap();
    let alpha = effects[0]
        .descendant(ferroui_openxml::Ns::W14, "alpha")
        .unwrap();
    assert_eq!(
        alpha.attr_ns(ferroui_openxml::Ns::W14, "val"),
        Some("60000")
    );
    assert_eq!(
        effects[0].attr_ns(ferroui_openxml::Ns::W14, "rad"),
        Some("63500")
    );
    let back = RunProps::drawing_effect(&effects, "glow", "glow").unwrap();
    assert_eq!(back.to_xml(), glow.to_xml());
    editor.set_text_effects(&["glow"], &[]);
    assert!(editor.format().run.effects.is_none_or(|all| all.is_empty()));
}

#[test]
fn counting_again_counts_the_same() {
    let mut editor = Editor::new(Document::blank());
    let mut counter = Counter::default();
    editor.insert_text("One two three\nfour five");
    let count = counter.count(editor.document(), true);
    assert_eq!(count, editor.document().statistics(true));
    assert_eq!((count.words, count.paragraphs), (5, 2));
    editor.insert_table(2, 2);
    editor.insert_text("six");
    let count = counter.count(editor.document(), true);
    assert_eq!(count, editor.document().statistics(true));
    assert_eq!(count.words, 6);
    editor.undo();
    editor.undo();
    let count = counter.count(editor.document(), true);
    assert_eq!(count, editor.document().statistics(true));
}

/// Five paragraphs of text under three headings: `One`, `Two` under it, and `Three`.
fn sections() -> Editor {
    let mut editor = editor(&["One", "a", "Two", "b", "b2", "Three", "c", "c2"]);
    for (block, style) in [(0, "heading 1"), (2, "heading 2"), (5, "heading 1")] {
        editor.select(Selection::at(at(block, 0)));
        assert!(editor.set_style_by_name(style));
    }
    editor
}

#[test]
fn headings_are_folded_without_a_step_to_undo() {
    let mut editor = sections();
    let steps = editor.undo_actions().count();
    let away = |editor: &mut Editor| {
        (0..8)
            .filter(|block| editor.is_folded_away(*block))
            .collect::<Vec<_>>()
    };
    let version = editor.version();
    assert!(!editor.fold(1, true), "text is not folded");
    assert!(editor.fold(2, true));
    assert!(!editor.fold(2, true));
    assert_ne!(editor.version(), version);
    assert_eq!(away(&mut editor), [3, 4]);
    assert!(editor.fold(0, true));
    assert_eq!(away(&mut editor), [1, 2, 3, 4]);
    assert_eq!(editor.section_at(0), 0..5);
    assert_eq!(editor.section_at(3), 3..4);
    assert_eq!(editor.heading_above(4), Some(2));
    assert_eq!(editor.undo_actions().count(), steps);

    assert!(editor.unfold_around(3));
    assert_eq!(away(&mut editor), []);
    assert!(editor.fold_all(true));
    assert_eq!(away(&mut editor), [1, 2, 3, 4, 6, 7]);
    assert!(editor.forget_folds());
    assert!(!editor.forget_folds());
    assert_eq!(away(&mut editor), []);

    // The two parts of a heading are open when it is divided.
    editor.fold(0, true);
    editor.select(Selection::at(at(0, 2)));
    editor.new_paragraph();
    assert_eq!(text(&editor).lines().next(), Some("On"));
    assert!(!editor.is_folded_away(2) || editor.unfold_around(2));
}

#[test]
fn hidden_text_goes_with_its_heading() {
    let mut editor = sections();
    editor.fold(2, true);
    let is_shown = |block: usize| !matches!(block, 3 | 4);
    editor.select(Selection::at(at(5, 0)));
    assert!(editor.move_shown_paragraphs(false, &is_shown));
    assert_eq!(text(&editor), "One\na\nThree\nTwo\nb\nb2\nc\nc2\n");
    assert!(editor.undo());

    editor.select(Selection::at(at(2, 1)));
    assert!(editor.move_shown_paragraphs(true, &is_shown));
    assert_eq!(text(&editor), "One\na\nThree\nTwo\nb\nb2\nc\nc2\n");
    assert!(editor.undo());
    assert!(editor.move_section(5, 0));
    assert_eq!(text(&editor), "Three\nc\nc2\nOne\na\nTwo\nb\nb2\n");
    assert!(editor.undo());

    // The heading under a folded one gets another level with it.
    editor.fold(0, true);
    editor.select(Selection::at(at(0, 0)));
    assert!(editor.change_shown_outline(true, &|block| matches!(block, 0 | 5..)));
    let levels: Vec<u8> = editor.headings().iter().map(|found| found.level).collect();
    assert_eq!(levels, [2, 3, 1]);
    assert!(editor.set_outline(None));
    assert!(editor.set_outline(Some(4)));
    assert_eq!(editor.headings()[0].level, 4);
}

/// The rows of a table: the text of each cell, its width in the grid, and `^` for a lower part of
/// a merged one.
fn drawn(editor: &Editor, block: usize) -> Vec<String> {
    let table = editor.document().body().table(&Path::top(block)).unwrap();
    let rows = table.rows.iter().map(|row| {
        let cells = row.cells.iter().map(|cell| {
            let merge = match cell.props.vertical_merge {
                Some(CellMerge::Restart) => "v",
                Some(CellMerge::Continue) => "^",
                None => "",
            };
            let text = super::table::cell_text(cell);
            format!("{text}{merge}{}", cell.props.span())
        });
        cells.collect::<Vec<_>>().join(" ")
    });
    rows.collect()
}

#[test]
fn a_table_is_drawn_line_by_line() {
    let mut editor = editor(&["text"]);
    assert!(editor.draw_table(&at(0, 2), 300, 4000, 1000));
    editor.insert_text("a");
    let path = Path::top(0);
    let line = |editor: &mut Editor, cells: &[(usize, usize)], line: DrawnLine| {
        editor.divide_cells(StoryId::BODY, &path, cells, line)
    };
    assert!(line(
        &mut editor,
        &[(0, 0)],
        DrawnLine::Vertical { at: 1000 }
    ));
    assert_eq!(drawn(&editor, 0), ["a1 1"]);
    assert!(!line(
        &mut editor,
        &[(0, 0)],
        DrawnLine::Vertical { at: 1050 }
    ));
    // Through the second cell alone, so the first one goes through both rows.
    let across = |row: usize, at: i32, height: i32| DrawnLine::Horizontal { row, at, height };
    assert!(line(&mut editor, &[(0, 1)], across(0, 400, 1000)));
    assert_eq!(drawn(&editor, 0), ["av1 1", "^1 1"]);
    let heights = |editor: &Editor| {
        let table = editor.document().body().table(&Path::top(0)).unwrap();
        let heights = table.rows.iter().map(|row| row.props.height);
        heights.collect::<Vec<_>>()
    };
    assert_eq!(heights(&editor), [Some(400), Some(600)]);
    // A line from top to bottom through a merged cell divides all parts of it.
    assert!(line(
        &mut editor,
        &[(0, 0)],
        DrawnLine::Vertical { at: 500 }
    ));
    assert_eq!(drawn(&editor, 0), ["av1 v1 1", "^1 ^1 1"]);
    // One at the edge between the rows ends a merged cell there.
    assert!(line(&mut editor, &[(0, 1)], across(0, 950, 1000)));
    assert_eq!(drawn(&editor, 0), ["av1 1 1", "^1 1 1"]);
    // One through the lower part of a merged cell.
    assert!(line(&mut editor, &[(0, 0)], across(1, 300, 600)));
    assert_eq!(drawn(&editor, 0), ["av1 1 1", "^1 v1 v1", "1 ^1 ^1"]);
    assert!(editor.undo());
    assert_eq!(drawn(&editor, 0), ["av1 1 1", "^1 1 1"]);

    let grid = |editor: &Editor| {
        let table = editor.document().body().table(&Path::top(0)).unwrap();
        table.grid.clone()
    };
    assert_eq!(grid(&editor), [500, 500, 3000]);
    // The lines are wiped away again.
    let join = |editor: &mut Editor, groups: &[Vec<(usize, usize)>]| {
        editor.join_cells(StoryId::BODY, &path, groups)
    };
    assert!(!join(&mut editor, &[vec![(0, 0)]]));
    assert!(join(
        &mut editor,
        &[vec![(0, 1), (1, 1)], vec![(0, 2), (1, 2)]]
    ));
    assert_eq!(drawn(&editor, 0), ["a1 1 1"]);
    assert!(join(&mut editor, &[vec![(0, 0), (0, 1), (0, 2)]]));
    assert_eq!(drawn(&editor, 0), ["a1"]);
}

#[test]
fn a_line_is_seen_in_a_table_without_lines() {
    let mut editor = editor(&["text"]);
    assert!(editor.draw_table(&at(0, 0), 0, 4000, 1000));
    editor.change_table(|props| props.style = None);
    let line = DrawnLine::Vertical { at: 1000 };
    assert!(editor.divide_cells(StoryId::BODY, &Path::top(0), &[(0, 0)], line));
    let table = editor.document().body().table(&Path::top(0)).unwrap();
    let borders = |cell: usize| table.rows[0].cells[cell].props.borders.clone().unwrap();
    assert!(borders(0).right.as_ref().unwrap().is_visible());
    assert!(borders(1).left.as_ref().unwrap().is_visible());
    assert!(borders(0).left.is_none());
}

/// Where a floating drawing is from its anchor, its size and its rotation.
fn placed(editor: &Editor, at: &Position) -> ([i64; 2], [i64; 2], i32) {
    let drawing = editor.document().drawing_at(at).unwrap();
    let anchor = drawing.anchor.as_ref().unwrap();
    let offset = |place: Place| match place {
        Place::Offset(offset) => offset,
        other => panic!("{other:?} is no offset"),
    };
    (
        [offset(anchor.horizontal.1), offset(anchor.vertical.1)],
        [drawing.width, drawing.height],
        drawing.rotation(),
    )
}

#[test]
fn shapes_become_a_group_and_shapes_again() {
    let mut editor = editor(&["one", "two"]);
    let anchor = |x: i64, y: i64| Anchor {
        horizontal: (HorizontalBase::Column, Place::Offset(x)),
        vertical: (VerticalBase::Paragraph, Place::Offset(y)),
        ..Anchor::default()
    };
    editor.set_caret(at(0, 0));
    assert!(editor.insert_shape("rect", (400, 200), &anchor(1_000, 500), true));
    editor.insert_text("In a box");
    editor.set_caret(at(1, 0));
    assert!(editor.insert_shape("ellipse", (600, 200), &anchor(2_000, 100), false));
    let (one, two) = (at(0, 0), at(1, 0));
    editor.change_drawing(&two, |drawing| {
        drawing.set_rotation(90 * 60_000);
    });
    // Its box is upright now, about the same middle.
    assert_eq!(
        placed(&editor, &two),
        ([2_200, -100], [600, 200], 90 * 60_000)
    );
    assert!(!editor.can_group_objects());
    editor.toggle_object(&one);
    assert_eq!(editor.selected_objects(), [one.clone(), two.clone()]);
    assert!(editor.can_group_objects());
    let before = editor.document().clone();

    // The second paragraph is 1000 below the first, and the text begins at 5000, 5000.
    let members = [
        (one.clone(), [6_000, 5_500, 400, 200]),
        (two.clone(), [7_000, 6_100, 600, 200]),
    ];
    assert!(editor.group_objects(&members));
    assert_eq!(text(&editor), "one\ntwo\n");
    assert_eq!(
        editor.selected_objects().as_slice(),
        std::slice::from_ref(&one)
    );
    // From the left of the box to the right of the upright ellipse.
    assert_eq!(placed(&editor, &one), ([1_000, 500], [1_400, 1_000], 0));
    let again = reread(&editor);
    let group = again.drawing_at(&one).unwrap();
    assert!(group.is_group());
    assert_eq!(group.stories.len(), 1);
    let content = group.graphic_content().unwrap();
    assert_eq!(
        content
            .elements()
            .filter(|part| &*part.local == "wsp")
            .count(),
        2
    );

    assert!(editor.ungroup_object(&one));
    let (first, second) = (at(0, 0), at(0, 1));
    assert_eq!(editor.selected_objects(), [first.clone(), second.clone()]);
    assert_eq!(placed(&editor, &first), ([1_000, 500], [400, 200], 0));
    let (place, size, rotation) = placed(&editor, &second);
    assert_eq!(
        (place, size, rotation),
        ([2_200, 900], [600, 200], 90 * 60_000)
    );
    let story = editor.document().drawing_at(&first).unwrap().stories[0];
    let text = editor.document().story(story).unwrap().plain_text();
    assert_eq!(text, "In a box\n");
    assert!(reread(&editor).drawing_at(&second).is_some());
    assert!(editor.undo());
    assert!(editor.undo());
    assert!(
        Arc::ptr_eq(editor.document().body(), before.body()) || {
            let blocks =
                [editor.document(), &before].map(|document| document.body().blocks.clone());
            blocks[0]
                .iter()
                .zip(&blocks[1])
                .all(|(one, other)| Arc::ptr_eq(one, other))
        }
    );
}

#[test]
fn a_turned_and_stretched_group_is_taken_apart() {
    let mut editor = editor(&["one"]);
    let anchor = Anchor::default();
    for _ in 0..2 {
        editor.set_caret(at(0, 0));
        assert!(editor.insert_shape("rect", (1_000, 1_000), &anchor, false));
    }
    let members = [
        (at(0, 0), [0, 0, 1_000, 1_000]),
        (at(0, 1), [3_000, 0, 1_000, 1_000]),
    ];
    assert!(editor.group_objects(&members));
    editor.change_drawing(&at(0, 0), |drawing| {
        drawing.set_size(8_000, 1_000);
        drawing.set_rotation(90 * 60_000);
    });
    let ([x, y], ..) = placed(&editor, &at(0, 0));
    assert!(editor.ungroup_object(&at(0, 0)));
    // What was at the left is at the top now. It is the last one, as it was put over the other.
    let first = placed(&editor, &at(0, 1));
    assert_eq!(first, ([x, y], [2_000, 1_000], 90 * 60_000));
    let second = placed(&editor, &at(0, 0));
    assert_eq!(second, ([x, y + 6_000], [2_000, 1_000], 90 * 60_000));
}

#[test]
fn text_commands_are_for_the_text_in_selected_shapes() {
    let mut editor = Editor::new(Document::blank());
    editor.insert_text("Around");
    let mut shapes = Vec::new();
    for text in ["One", "Two"] {
        editor.set_caret(editor.document().end_of(StoryId::BODY));
        let style = ShapeLook::plain_text(StoryId::BODY);
        let size = (914_400, 457_200);
        let anchor = Anchor::default();
        let story = editor.insert_box(("rect", "Box"), size, &anchor, &style);
        editor.insert_text(text);
        shapes.push(story.unwrap());
    }
    let second = editor.document().drawing_of(shapes[1]).unwrap();
    editor.set_object_wrap(&second, None);
    let places: Vec<Position> = shapes
        .iter()
        .map(|story| editor.document().drawing_of(*story).unwrap())
        .collect();
    let bold = |editor: &Editor, story: StoryId| {
        let story = editor.document().story(story).unwrap().clone();
        let run = &story.paragraph(&Path::top(0)).unwrap().runs[0];
        run.props.bold == Some(true)
    };

    editor.select_objects(&places[..1]);
    assert!(editor.toggle(Toggle::Bold) && editor.has(Toggle::Bold));
    assert!(bold(&editor, shapes[0]) && !bold(&editor, shapes[1]));
    assert_eq!(editor.selected_objects(), places[..1]);

    // Only one of them is bold, so both become bold.
    editor.select_objects(&places);
    assert!(!editor.has(Toggle::Bold));
    assert!(editor.toggle(Toggle::Bold));
    assert!(shapes.iter().all(|story| bold(&editor, *story)));
    assert!(editor.undo());
    assert_eq!(editor.selected_objects(), places);
    assert!(bold(&editor, shapes[0]) && !bold(&editor, shapes[1]));

    assert!(editor.change_case(Case::Upper));
    assert_eq!(
        editor.document().story(shapes[0]).unwrap().plain_text(),
        "ONE\n"
    );

    // The paragraph around a shape in a line of text is what is lined up.
    let centered = ParagraphProps {
        justification: Some(Justification::Center),
        ..ParagraphProps::default()
    };
    let of = |editor: &Editor, story: StoryId| {
        let story = editor.document().story(story).unwrap().clone();
        let paragraph = story.paragraph(&Path::top(0)).unwrap();
        paragraph.props.justification
    };
    editor.select_objects(&places[..1]);
    assert!(editor.format_paragraphs(&centered));
    assert_eq!(
        editor.format().paragraph.justification,
        centered.justification
    );
    assert_eq!(of(&editor, shapes[0]), centered.justification);
    assert_eq!(of(&editor, StoryId::BODY), None);
    editor.select_objects(&places[1..]);
    assert!(editor.format_paragraphs(&centered));
    assert_eq!(of(&editor, shapes[1]), None);
    assert_eq!(of(&editor, StoryId::BODY), centered.justification);
}

#[test]
fn a_table_is_scaled_and_moved_by_its_handles() {
    let mut editor = with_table(2, 3);
    let table = Path::top(0);
    let grid = [1000, 2000, 3000];
    assert!(editor.scale_table(StoryId::BODY, &table, &grid, 1.5, &[(1, 600)]));
    let known = editor.document().body().table(&table).unwrap();
    assert_eq!(known.grid, [1500, 3000, 4500]);
    assert_eq!(known.rows[1].props.height, Some(600));
    assert_eq!(known.rows[0].props.height, None);

    // With a paragraph to go behind.
    let end = Position::new(StoryId::BODY, Path::top(1), 0);
    editor.set_caret(end.clone());
    editor.insert_text("one");
    editor.new_paragraph();
    editor.insert_text("two");
    let position = TablePosition {
        x: Some(100),
        ..TablePosition::default()
    };
    let moved = editor.place_table(StoryId::BODY, &table, position, Some(2));
    assert_eq!(moved, Some(Path::top(1)));
    let known = editor.document().body().table(&Path::top(1)).unwrap();
    assert_eq!(known.props.position.as_deref(), Some(&position));
    editor.undo();
    let known = editor.document().body().table(&table).unwrap();
    assert!(known.props.position.is_none());
}
