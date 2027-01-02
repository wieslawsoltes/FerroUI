//! Shapes that are selected and changed in a group.

use super::*;
use ferroui_openxml::{Element, Ns};

/// A rectangle with a text, an ellipse at its right and a group of two squares below them, all in
/// one group at 1000, 1000 of the first paragraph.
fn grouped() -> (Editor, Position) {
    let mut editor = editor(&["one"]);
    let anchor = Anchor {
        horizontal: (HorizontalBase::Column, Place::Offset(1_000)),
        vertical: (VerticalBase::Paragraph, Place::Offset(1_000)),
        ..Anchor::default()
    };
    let add = |editor: &mut Editor, geometry: &str, with_text: bool| {
        editor.set_caret(at(0, 0));
        assert!(editor.insert_shape(geometry, (1_000, 500), &anchor, with_text));
        if with_text {
            editor.insert_text("In a box");
        }
    };
    add(&mut editor, "rect", false);
    add(&mut editor, "rect", false);
    let squares = [
        (at(0, 0), [3_000, 2_000, 1_000, 500]),
        (at(0, 1), [1_000, 2_000, 1_000, 500]),
    ];
    assert!(editor.group_objects(&squares));
    // The others are in front of it in the text, and behind it on the page.
    add(&mut editor, "ellipse", false);
    add(&mut editor, "rect", true);
    let members = [
        (at(0, 0), [1_000, 1_000, 1_000, 500]),
        (at(0, 1), [3_000, 1_000, 1_000, 500]),
        (at(0, 2), [1_000, 2_000, 3_000, 500]),
    ];
    for (place, order) in [(0, 1), (1, 2), (2, 3)] {
        editor.change_drawing(&at(0, place), |drawing| {
            let anchor = Anchor {
                order,
                ..(**drawing.anchor.as_ref().unwrap()).clone()
            };
            drawing.set_anchor(Some(&anchor));
        });
    }
    assert!(editor.group_objects(&members));
    (editor, at(0, 0))
}

fn places(editor: &Editor, group: &Position) -> Vec<(MemberPath, [i64; 4], i32)> {
    let drawing = editor.document().drawing_at(group).unwrap();
    let members = drawing.members().into_iter();
    let place = |member: Member| {
        let rect = member.rect.map(|value| value.round() as i64);
        (member.path, rect, member.rotation / 60_000)
    };
    members.map(place).collect()
}

fn group_place(editor: &Editor, group: &Position) -> ([i64; 2], [i64; 2], i32) {
    placed(editor, group)
}

#[test]
fn a_member_is_changed_in_its_group() {
    let (mut editor, group) = grouped();
    assert_eq!(
        group_place(&editor, &group),
        ([1_000, 1_000], [3_000, 1_500], 0)
    );
    assert_eq!(
        places(&editor, &group),
        [
            (vec![0], [0, 0, 1_000, 500], 0),
            (vec![1], [2_000, 0, 1_000, 500], 0),
            (vec![2, 0], [0, 1_000, 1_000, 500], 0),
            (vec![2, 1], [2_000, 1_000, 1_000, 500], 0),
        ]
    );
    // One in the inner group gets another color, and nothing moves.
    let fill = |color: &str| {
        let color = Element::new(Ns::A, "srgbClr").with_attr("val", color);
        Element::new(Ns::A, "solidFill").with_child(color)
    };
    editor.select_members(&group, &[vec![2, 1]]);
    let before = places(&editor, &group);
    assert!(editor.change_selected(|drawing| {
        drawing.set_look(&["solidFill"], Some(fill("FF0000")));
        drawing.rename("Red one");
    }));
    assert_eq!(places(&editor, &group), before);
    let red = |editor: &Editor, path: &[u32]| {
        let drawing = editor.document().drawing_at(&group).unwrap();
        let member = drawing.member(path).unwrap();
        let fill = member
            .part("spPr")
            .unwrap()
            .child(Ns::A, "solidFill")
            .cloned();
        fill.is_some_and(|fill| fill.descendant(Ns::A, "srgbClr").is_some())
    };
    assert!(red(&editor, &[2, 1]) && !red(&editor, &[2, 0]));
    let drawing = editor.selected_drawing().unwrap();
    assert_eq!((&*drawing.name, drawing.width), ("Red one", 1_000));

    // A wider one makes both groups wider, and a move to the left moves them too.
    editor.change_selected(|drawing| {
        drawing.set_size(2_000, 500);
    });
    assert_eq!(
        group_place(&editor, &group),
        ([1_000, 1_000], [4_000, 1_500], 0)
    );
    editor.change_drawing(&group, |drawing| {
        assert!(drawing.place_members(&[(vec![2, 0], [-500.0, 1_000.0, 1_000.0, 500.0], 0)]));
    });
    assert_eq!(
        group_place(&editor, &group),
        ([500, 1_000], [4_500, 1_500], 0)
    );
    assert_eq!(
        places(&editor, &group),
        [
            (vec![0], [500, 0, 1_000, 500], 0),
            (vec![1], [2_500, 0, 1_000, 500], 0),
            (vec![2, 0], [0, 1_000, 1_000, 500], 0),
            (vec![2, 1], [2_500, 1_000, 2_000, 500], 0),
        ]
    );
    // What is selected is still there after an undo, and in a file.
    assert!(editor.undo());
    assert_eq!(
        group_place(&editor, &group),
        ([1_000, 1_000], [4_000, 1_500], 0)
    );
    assert_eq!(editor.selected_members().unwrap().1, [vec![2, 1]]);
    let again = Editor::new(reread(&editor));
    assert_eq!(places(&again, &group), places(&editor, &group));
    assert!(red(&again, &[2, 1]));
    // Text that is selected is no member.
    editor.select(range((0, 0), (0, 3)));
    assert!(editor.selected_members().is_none());
}

#[test]
fn members_of_a_turned_group_stay_where_they_are_seen() {
    let (mut editor, group) = grouped();
    editor.change_drawing(&group, |drawing| {
        drawing.set_rotation(90 * 60_000);
    });
    let (corner, size, _) = group_place(&editor, &group);
    editor.select_members(&group, &[vec![0]]);
    // Out to the top of the group, which is to the right on the page.
    editor.change_drawing(&group, |drawing| {
        drawing.place_members(&[(vec![0], [0.0, -1_000.0, 1_000.0, 500.0], 0)]);
    });
    let (moved, grown, rotation) = group_place(&editor, &group);
    assert_eq!((grown, rotation), ([size[0], size[1] + 1_000], 90 * 60_000));
    // The left edge on the page is the lower one of the group, which has not moved.
    assert_eq!(moved, corner);
    // One is turned about its middle.
    editor.change_selected(|drawing| {
        drawing.set_rotation(45 * 60_000);
    });
    let places = places(&editor, &group);
    assert_eq!(places[0].2, 45);
    let [x, y, width, height] = places[0].1;
    assert_eq!((width, height), (1_000, 500));
    let (_, group_size, _) = group_place(&editor, &group);
    // The upright box around it is 1061 wide and high, and the group goes as far.
    assert_eq!(x + width / 2, 530);
    assert_eq!(y + height / 2, 530);
    assert!(
        (group_size[1] - size[1] - 1_000 - 280).abs() <= 2,
        "{group_size:?}"
    );
}

#[test]
fn members_are_ordered_copied_and_deleted() {
    let (mut editor, group) = grouped();
    let names = |editor: &Editor| -> Vec<String> {
        let drawing = editor.document().drawing_at(&group).unwrap();
        let members = drawing.members().into_iter();
        members.map(|member| member.name.to_string()).collect()
    };
    let all = names(&editor);
    editor.select_members(&group, &[vec![0], vec![1]]);
    assert!(editor.order_members(ObjectOrder::Front));
    assert_eq!(names(&editor), [&*all[2], &all[3], &all[0], &all[1]]);
    assert_eq!(editor.selected_members().unwrap().1, [vec![1], vec![2]]);
    assert!(!editor.order_members(ObjectOrder::Front));
    assert!(editor.order_members(ObjectOrder::Backward));
    assert_eq!(names(&editor), all);

    // A copy floats where the member is.
    editor.select_members(&group, &[vec![1]]);
    let copied = editor.copy().unwrap();
    let copies = copied.document().drawings(StoryId::BODY);
    assert_eq!(copies.len(), 1);
    let copy = copied.document().drawing_at(&copies[0].0).unwrap();
    let anchor = copy.anchor.as_ref().unwrap();
    assert_eq!(anchor.horizontal.1, Place::Offset(3_000));

    // The group is as small as what is left, and the last one is no group.
    assert!(editor.delete_forward(None));
    assert_eq!(
        group_place(&editor, &group),
        ([1_000, 1_000], [3_000, 1_500], 0)
    );
    assert_eq!(names(&editor), [&*all[0], &all[2], &all[3]]);
    assert!(editor.selected_members().is_none());
    editor.select_members(&group, &[vec![1, 0], vec![1, 1]]);
    assert!(editor.delete_forward(None));
    assert_eq!(text(&editor), "one\n");
    let left = editor.document().drawing_at(&group).unwrap();
    assert!(!left.is_group());
    assert_eq!(left.stories.len(), 1);
    assert_eq!(placed(&editor, &group), ([1_000, 1_000], [1_000, 500], 0));
    assert!(editor.undo());
    assert_eq!(names(&editor), [&*all[0], &all[2], &all[3]]);
}

#[test]
fn a_member_gets_a_text_and_a_format_for_it() {
    let (mut editor, group) = grouped();
    let document = editor.document().clone();
    let has = |editor: &Editor, path: &[u32]| {
        let drawing = editor.document().drawing_at(&group).unwrap();
        let member = drawing.member(path).unwrap();
        let story = *member.stories.first()?;
        Some(editor.document().story(story)?.plain_text())
    };
    assert_eq!(has(&editor, &[0]).as_deref(), Some("In a box\n"));
    assert_eq!(has(&editor, &[1]), None);
    // Typing into the selected ellipse.
    editor.select_members(&group, &[vec![1]]);
    assert!(editor.insert_text("New"));
    assert_eq!(has(&editor, &[1]).as_deref(), Some("New\n"));
    assert!(editor.insert_text(" one"));
    assert_eq!(has(&editor, &[1]).as_deref(), Some("New one\n"));
    // Only the text of the selected one gets bold.
    editor.select_members(&group, &[vec![1]]);
    assert!(editor.toggle(Toggle::Bold));
    let is_bold = |editor: &Editor, path: &[u32]| {
        let drawing = editor.document().drawing_at(&group).unwrap();
        let story = drawing.member(path).unwrap().stories[0];
        let paragraph = editor.document().story(story).unwrap();
        let paragraph = paragraph.blocks[0].paragraph().unwrap();
        paragraph.runs[0].props.bold == Some(true)
    };
    assert!(is_bold(&editor, &[1]) && !is_bold(&editor, &[0]));
    let again = Editor::new(reread(&editor));
    assert_eq!(has(&again, &[1]).as_deref(), Some("New one\n"));
    // A link belongs to the member too.
    assert!(editor.set_link(&Hyperlink::to("https://example.com/"), None));
    let drawing = editor.selected_drawing().unwrap();
    assert!(editor.document().drawing_link(&drawing).is_some());
    let group_link = editor.document().drawing_at(&group).unwrap();
    assert!(editor.document().drawing_link(group_link).is_none());
    while editor.undo() {
        if Arc::ptr_eq(
            &document.body().blocks[0],
            &editor.document().body().blocks[0],
        ) {
            return;
        }
    }
    panic!("not as before");
}
