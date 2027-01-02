//! Drawings with the strokes of a pen.

use super::*;
use crate::docx::{read_bytes, write_bytes};
use ferroui_openxml::ink::{Ink, InkBrush, InkPoint, InkStroke};
use ferroui_openxml::{ct, Package};

pub(super) fn stroke(points: &[(i32, i32)]) -> Ink {
    let brush = Arc::new(InkBrush::pen([255, 0, 0], 50.0));
    let points = points.iter().map(|&(x, y)| InkPoint::new(x, y)).collect();
    Ink {
        strokes: vec![InkStroke { brush, points }],
    }
}

fn places(ink: &Ink) -> Vec<Vec<(i32, i32)>> {
    let of = |stroke: &InkStroke| stroke.points.iter().map(|at| (at.x, at.y)).collect();
    ink.strokes.iter().map(of).collect()
}

fn ink_at(editor: &Editor, at: &Position) -> Vec<Vec<(i32, i32)>> {
    let document = editor.document();
    places(&document.ink_in(document.drawing_at(at).unwrap()).unwrap())
}

fn offsets(editor: &Editor, at: &Position) -> (Place, Place) {
    let anchor = editor
        .document()
        .drawing_at(at)
        .unwrap()
        .anchor
        .clone()
        .unwrap();
    (anchor.horizontal.1, anchor.vertical.1)
}

/// The parts with ink in a file.
fn parts(editor: &Editor) -> (Vec<u8>, usize) {
    let file = write_bytes(editor.document(), Default::default()).unwrap();
    let package = Package::open(file.clone()).unwrap();
    let inks = package
        .parts()
        .iter()
        .filter(|part| part.content_type() == ct::INK);
    (file, inks.count())
}

#[test]
fn ink_is_put_over_the_text_and_kept_in_a_file() {
    let mut editor = editor(&["some words", "more"]);
    editor.select(range((0, 2), (1, 1)));
    let ink = stroke(&[(100, 200), (300, 250), (200, 400)]);
    let at = editor
        .insert_ink(&super::at(0, 5), (3_600, 7_200), &ink)
        .unwrap();
    assert_eq!(at, super::at(0, 0));
    // The selection is where it was, and the frame goes around the places of the pen.
    assert_eq!(editor.selection().range(), range((0, 3), (1, 1)).range());
    let drawing = editor.document().drawing_at(&at).unwrap();
    assert!(drawing.is_ink() && drawing.can_be_grouped());
    assert_eq!((drawing.width, drawing.height), (200 * 360, 200 * 360));
    assert_eq!(
        offsets(&editor, &at),
        (Place::Offset(110 * 360), Place::Offset(220 * 360))
    );
    let (file, count) = parts(&editor);
    assert_eq!(count, 1);
    let read = Editor::new(read_bytes(file.clone()).unwrap());
    assert_eq!(ink_at(&read, &at), [[(0, 0), (200, 50), (100, 200)]]);
    assert!(read.document().data_parts().is_empty());
    // Programs that do not know ink get a shape.
    let package = Package::open(file).unwrap();
    let text = package.part("/word/document.xml").unwrap().data().unwrap();
    let text = String::from_utf8(text.to_vec()).unwrap();
    assert!(text.contains(r#"path="m0,0l200,50,100,200e""#), "{text}");
    // An edited file keeps one part, and one without ink has none.
    let mut read = read;
    assert!(read.set_ink(&at, &stroke(&[(0, 0), (10, 10)])));
    assert_eq!(parts(&read).1, 1);
    assert_eq!(read.delete_ink(), 1);
    assert!(!read.has_ink());
    assert_eq!(parts(&read).1, 0);
    assert_eq!(super::text(&read), "some words\nmore\n");
}

#[test]
fn strokes_are_added_to_ink_and_erased_from_it() {
    let mut editor = editor(&["words"]);
    let at = editor
        .insert_ink(&at(0, 0), (0, 0), &stroke(&[(100, 100), (200, 100)]))
        .unwrap();
    // A stroke above and to the left moves the frame, and the others stay where they are.
    let document = editor.document();
    let mut ink = document.ink_in(document.drawing_at(&at).unwrap()).unwrap();
    ink.strokes.extend(stroke(&[(-50, -20), (0, -20)]).strokes);
    assert!(editor.set_ink(&at, &ink));
    assert_eq!(
        ink_at(&editor, &at),
        [[(50, 20), (150, 20)], [(0, 0), (50, 0)]]
    );
    assert_eq!(
        offsets(&editor, &at),
        (Place::Offset(50 * 360), Place::Offset(80 * 360))
    );
    assert!(!editor.erase_ink(&at, (150.0, 100.0), 10.0, true));
    assert!(editor.erase_ink(&at, (150.0, 25.0), 10.0, true));
    assert_eq!(ink_at(&editor, &at), [[(0, 0), (50, 0)]]);
    assert!(editor.erase_ink(&at, (0.0, 0.0), 10.0, true));
    assert_eq!(text(&editor), "words\n");
    // One movement of the eraser is one step.
    assert!(editor.undo());
    assert_eq!(ink_at(&editor, &at).len(), 2);
    assert!(editor.erase_ink(&at, (150.0, 25.0), 10.0, true));
    editor.end_typing();
    assert!(editor.erase_ink(&at, (0.0, 0.0), 10.0, true));
    assert!(editor.undo());
    assert_eq!(ink_at(&editor, &at).len(), 1);
}

#[test]
fn ink_is_seen_as_its_frame_turns_it() {
    let mut editor = editor(&["words"]);
    let at = editor
        .insert_ink(&at(0, 0), (0, 0), &stroke(&[(0, 0), (200, 0), (200, 100)]))
        .unwrap();
    assert!(editor.change_drawing(&at, |drawing| {
        drawing.set_size(400 * 360, 200 * 360);
        drawing.flip(true);
    }));
    assert_eq!(ink_at(&editor, &at), [[(400, 0), (0, 0), (0, 200)]]);
    assert!(editor.change_drawing(&at, |drawing| {
        drawing.flip(true);
        drawing.set_rotation(90 * 60_000);
    }));
    // A quarter around the middle, which is at 200 and 100.
    assert_eq!(
        ink_at(&editor, &at),
        [[(300, -100), (300, 300), (100, 300)]]
    );
    assert_eq!(editor.count_personal(Personal::Ink), 1);
    assert!(editor.remove_personal(Personal::Ink));
    assert!(!editor.has_ink());
}

#[test]
fn ink_goes_into_a_group_and_out_of_it() {
    let mut editor = editor(&["words"]);
    let first = editor
        .insert_ink(&at(0, 0), (0, 0), &stroke(&[(0, 0), (200, 100)]))
        .unwrap();
    editor
        .insert_ink(&at(0, 0), (720_000, 0), &stroke(&[(0, 0), (100, 100)]))
        .unwrap();
    let members = [
        (first.clone(), [720_000, 0, 36_000, 36_000]),
        (first.with_offset(1), [0, 0, 72_000, 36_000]),
    ];
    assert!(editor.group_objects(&members));
    assert_eq!(text(&editor), "words\n");
    let group = editor.document().drawing_at(&first).unwrap();
    assert!(group.is_group() && !group.is_ink());
    assert_eq!(parts(&editor).1, 2);
    let mut read = Editor::new(read_bytes(parts(&editor).0).unwrap());
    assert!(read.ungroup_object(&first));
    // In the order that they lie over each other.
    assert_eq!(ink_at(&read, &first), [[(0, 0), (200, 100)]]);
    assert_eq!(ink_at(&read, &first.with_offset(1)), [[(0, 0), (100, 100)]]);
    assert_eq!(parts(&read).1, 2);
}
