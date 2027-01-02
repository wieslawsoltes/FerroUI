//! What is hard to use for someone in a document, and what it says beside its text.

use super::*;
use crate::docx::{read_bytes, write_bytes};
use ferroui_openxml::properties::CustomValue;

fn kinds(editor: &mut Editor) -> Vec<IssueKind> {
    let issues = editor.accessibility_issues();
    issues.iter().map(|issue| issue.kind).collect()
}

/// A document that has a title, so that nothing is wrong with it.
fn titled(text: &[&str]) -> Editor {
    let mut editor = editor(text);
    editor.document.core.title = Some("A title".into());
    editor
}

/// Finds the only issue of a kind and does something about it.
fn mend(editor: &mut Editor, kind: IssueKind, mend: Mend, text: &str) {
    let issues = editor.accessibility_issues();
    let mut issues = issues.iter().filter(|issue| issue.kind == kind);
    let issue = issues.next().expect("an issue");
    assert!(issues.next().is_none());
    assert!(kind.mends().contains(&mend));
    assert!(editor.mend(issue, mend, text), "{mend:?}");
    assert!(!kinds(editor).contains(&kind));
    editor.undo();
    assert!(kinds(editor).contains(&kind));
    editor.redo();
}

fn picture(editor: &mut Editor) -> Picture {
    let resource = editor.add_picture("image/png", vec![1, 2, 3]);
    Picture {
        resource,
        svg: None,
        width: 1_000_000,
        height: 1_000_000,
        name: "House".into(),
        description: String::new(),
    }
}

#[test]
fn contrast_is_the_one_of_the_guidelines() {
    assert!((contrast([0; 3], [255; 3]) - 21.0).abs() < 1e-9);
    assert!((contrast([255; 3], [0x76; 3]) - 4.54).abs() < 0.01);
}

#[test]
fn objects_need_a_description_and_a_line() {
    let mut editor = titled(&["", "", ""]);
    let new = picture(&mut editor);
    assert!(editor.insert_picture(new.clone()));
    assert_eq!(kinds(&mut editor), [IssueKind::NoDescription]);
    mend(
        &mut editor,
        IssueKind::NoDescription,
        Mend::Describe,
        "A house",
    );
    let at = editor.selected_object().unwrap();
    assert_eq!(
        &*editor.document().drawing_at(&at).unwrap().description,
        "A house"
    );
    assert!(editor.set_object_wrap(&at, Some((TextWrap::TopBottom, false))));
    mend(&mut editor, IssueKind::Floating, Mend::InLine, "");
    editor.set_caret(super::at(1, 0));
    assert!(editor.insert_picture(new));
    mend(&mut editor, IssueKind::NoDescription, Mend::Decorative, "");
    // A text box is read as its text, and an empty one is only a shape.
    editor.set_caret(super::at(2, 0));
    let anchor = Anchor::default();
    assert!(editor.insert_shape("rect", (900_000, 900_000), &anchor, true));

    assert!(kinds(&mut editor).contains(&IssueKind::NoDescription));
    assert!(editor.insert_text("Words"));
    assert!(!kinds(&mut editor).contains(&IssueKind::NoDescription));
}

#[test]
fn tables_need_a_header_and_simple_cells() {
    let mut editor = with_table(3, 3);
    editor.document.core.title = Some("A title".into());
    editor.set_caret(Position::new(
        StoryId::BODY,
        Path::top(0).inside(0, 0, 0),
        0,
    ));
    editor.change_table(|props| {
        props.look = Some(TableLook {
            first_row: false,
            ..TableLook::default()
        });
    });
    let issues = editor.accessibility_issues();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].name, "00 | 01 | 02");
    mend(&mut editor, IssueKind::NoHeaderRow, Mend::HeaderRow, "");
    assert_eq!(table(&editor, 0).rows[0].props.header, Some(true));
    select_cells(&mut editor, (1, 0), (1, 1));
    assert!(editor.merge_cells());
    assert_eq!(kinds(&mut editor), [IssueKind::ComplexTable]);
}

#[test]
fn pale_text_is_found_on_what_is_behind_it() {
    let mut editor = titled(&["pale and dark", "x"]);
    let color = |rgb: [u8; 3]| RunProps {
        color: Some(Color::Rgb(rgb)),
        ..RunProps::default()
    };
    let part = range((0, 0), (0, 4)).range();
    assert!(editor.format_range(&part, &color([0x99; 3])));
    assert!(editor.format_range(&range((0, 5), (0, 13)).range(), &color([0; 3])));
    let issues = editor.accessibility_issues();
    assert_eq!(issues.len(), 1);
    assert_eq!(
        (&issues[0].range, &*issues[0].name),
        (&Some(part.clone()), "pale")
    );
    // Large text needs less, and black behind it is enough for both.
    let large = RunProps {
        size: Some(40),
        ..RunProps::default()
    };
    editor.format_range(
        &part,
        &RunProps {
            color: color([0x90; 3]).color,
            ..large
        },
    );
    assert_eq!(kinds(&mut editor), []);
    editor.undo();
    let dark = Shading {
        pattern: ShadingPattern::Clear,
        color: Color::Auto,
        fill: Color::Rgb([0; 3]),
    };
    editor.set_caret(at(0, 1));
    editor.format_paragraphs(&ParagraphProps {
        shading: Some(dark),
        ..ParagraphProps::default()
    });
    let issues = editor.accessibility_issues();
    assert_eq!((issues.len(), &*issues[0].name), (1, "and dark"));
    mend(
        &mut editor,
        IssueKind::LowContrast,
        Mend::AutomaticColor,
        "",
    );
}

#[test]
fn links_headings_and_empty_lines_are_looked_at() {
    let mut editor = editor(&["One", "see here", "Two", "", "", "", "end"]);
    editor.select(range((1, 4), (1, 8)));
    assert!(editor.set_link(&Hyperlink::to("https://example.com/a"), None));
    for (block, level) in [(0, 1), (2, 4)] {
        editor.set_caret(at(block, 0));
        assert!(editor.set_style_by_name(&format!("heading {level}")));
    }
    let found = [
        IssueKind::EmptyParagraphs,
        IssueKind::UnclearLink,
        IssueKind::SkippedLevel,
        IssueKind::NoTitle,
    ];
    assert_eq!(kinds(&mut editor), found);
    mend(&mut editor, IssueKind::NoTitle, Mend::Title, "  The title ");
    assert_eq!(editor.document().core.title.as_deref(), Some("The title"));
    mend(&mut editor, IssueKind::SkippedLevel, Mend::Level, "");
    assert_eq!(editor.headings()[1].level, 2);
    mend(
        &mut editor,
        IssueKind::UnclearLink,
        Mend::LinkText,
        "the plan",
    );
    assert_eq!(top(&editor, 1).plain_text(), "see the plan");
    let (_, link) = editor.document().link_at(&at(1, 6)).unwrap();
    assert_eq!(link.target.as_deref(), Some("https://example.com/a"));
    mend(
        &mut editor,
        IssueKind::EmptyParagraphs,
        Mend::RemoveEmpty,
        "",
    );
    assert_eq!(text(&editor), "One\nsee the plan\nTwo\n\nend\n");
    assert_eq!(kinds(&mut editor), []);
    let long = ["word"; 20];
    assert_eq!(kinds(&mut titled(&long)), [IssueKind::NoHeadings]);
}

#[test]
fn everything_personal_is_found_and_removed() {
    let mut editor = editor(&["hidden and seen", "all hidden", "end"]);
    editor.document.core = Default::default();
    for what in Personal::ALL {
        assert_eq!(editor.count_personal(what), 0, "{what:?}");
        assert!(!editor.remove_personal(what));
    }
    let hide = RunProps {
        vanish: Some(true),
        ..RunProps::default()
    };
    editor.format_range(&range((0, 0), (0, 7)).range(), &hide);
    // With its mark, so that nothing of it is left.
    editor.format_range(&range((1, 0), (2, 0)).range(), &hide);
    editor.select(range((2, 0), (2, 3)));
    editor.add_comment("Is this right?").unwrap();
    editor.set_caret(at(2, 3));
    let new = picture(&mut editor);
    assert!(editor.insert_picture(new));
    let place = editor.selected_object().unwrap();
    assert!(editor.set_object_wrap(&place, Some((TextWrap::TopBottom, false))));
    editor.change_drawing(&place, |drawing| {
        assert!(drawing.set_hidden(true));
    });
    editor.document.core.creator = Some("Ada".into());
    let ink = ink::stroke(&[(0, 0), (100, 50)]);
    assert!(editor.insert_ink(&at(2, 0), (0, 0), &ink).is_some());
    let custom = ("Client".to_owned(), CustomValue::Text("Secret".into()));
    editor.document.custom.items.push(custom);
    let data = ferroui_openxml::Element::new(ferroui_openxml::Ns::NONE, "orders");
    editor.document.set_data_part(data);
    let header = editor.open_header(0, false, PageKind::Default).unwrap();
    editor.set_caret(editor.document().start_of(header));
    assert!(editor.insert_text("Draft"));
    editor.track(true);
    editor.set_caret(at(2, 0));
    editor.insert_text("new ");
    let expected = [1, 1, 1, 1, 2, 1, 1, 1];
    assert_eq!(
        Personal::ALL.map(|what| editor.count_personal(what)),
        expected
    );
    for what in Personal::ALL {
        assert!(editor.remove_personal(what), "{what:?}");
        assert_eq!(editor.count_personal(what), 0, "{what:?}");
    }
    assert_eq!(text(&editor), "and seen\nnew end\n");
    let written = write_bytes(editor.document(), Default::default()).unwrap();
    let mut back = Editor::new(read_bytes(written).unwrap());
    assert_eq!(text(&back), "and seen\nnew end\n");
    for what in Personal::ALL {
        assert_eq!(back.count_personal(what), 0, "{what:?}");
    }
    editor.undo();
    assert_eq!(editor.count_personal(Personal::CustomData), 1);
}
