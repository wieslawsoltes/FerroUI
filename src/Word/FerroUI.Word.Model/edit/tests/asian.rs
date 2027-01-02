//! Small text over words, enclosed and combined characters, and two lines in one.

use super::*;
use crate::docx::{read_bytes, write_bytes};

fn rubies(editor: &Editor) -> Vec<(String, String)> {
    let text =
        |parts: &[(Arc<str>, Arc<RunProps>)]| parts.iter().map(|(text, _)| &**text).collect();
    let paragraph = top(editor, 0);
    let objects = paragraph.runs.iter().filter_map(|run| run.content.object());
    let rubies = objects.filter_map(|object| match &**object {
        Object::Ruby(ruby) => Some((text(&ruby.base), text(&ruby.text))),
        _ => None,
    });
    rubies.collect()
}

fn code(editor: &Editor) -> String {
    let fields = editor.document().body().fields(StoryId::BODY);
    editor
        .document()
        .body()
        .field_code(&fields[0])
        .trim()
        .to_owned()
}

fn again(editor: &Editor) -> Editor {
    let file = write_bytes(editor.document(), Default::default()).unwrap();
    Editor::new(read_bytes(file).unwrap())
}

#[test]
fn words_get_small_text_over_them() {
    let mut editor = editor(&["read 漢字 and"]);
    editor.select(range((0, 0), (0, 7)));
    let mut guide = editor.phonetic_guide().unwrap();
    let words: Vec<&str> = guide.words.iter().map(|word| &*word.base).collect();
    assert_eq!(words, ["read", " ", "漢", "字"]);
    guide.words[2].guide = "kan".into();
    guide.words[3].guide = "ji".into();
    assert!(editor.set_phonetic_guide(&guide));
    let pair = |base: &str, text: &str| (base.to_owned(), text.to_owned());
    assert_eq!(rubies(&editor), [pair("漢", "kan"), pair("字", "ji")]);
    assert_eq!(text(&editor), "read 漢字 and\n");
    // It is read again from the same text, also from a file.
    let mut read = again(&editor);
    read.select(range((0, 0), (0, 7)));
    assert_eq!(read.phonetic_guide().unwrap(), guide);
    editor.select(range((0, 5), (0, 7)));
    let mut guide = editor.phonetic_guide().unwrap();
    guide.group();
    assert!(editor.set_phonetic_guide(&guide));
    assert_eq!(rubies(&editor), [pair("漢字", "kanji")]);
    guide.split();
    assert_eq!(
        guide.words[0],
        PhoneticWord {
            base: "漢".into(),
            guide: "kan".into()
        }
    );
    // Bold and a size are for what is over the text too, which stays smaller.
    let size = guide.size;
    let look = RunProps {
        bold: Some(true),
        size: Some(40),
        ..RunProps::default()
    };
    assert!(editor.format_text(&look));
    let (_, run) = top(&editor, 0)
        .spans()
        .nth(1)
        .map(|(at, run)| (at, run.clone()))
        .unwrap();
    let Some(Object::Ruby(ruby)) = run.content.object().map(|object| &**object) else {
        panic!("small text")
    };
    assert_eq!(ruby.text[0].1.bold, Some(true));
    assert_eq!(ruby.base[0].1.size, Some(40));
    assert!(ruby.size > size && ruby.size < 30, "{}", ruby.size);
    // Without text over it, it is plain text again.
    guide.group();
    guide.words[0].guide.clear();
    assert!(editor.set_phonetic_guide(&guide));
    assert!(rubies(&editor).is_empty());
    assert_eq!(text(&editor), "read 漢字 and\n");
}

#[test]
fn characters_are_enclosed_and_set_free() {
    let mut editor = editor(&["a5b"]);
    editor.select(range((0, 1), (0, 2)));
    assert_eq!(editor.enclosed_text(), None);
    assert_eq!(editor.selected_characters().as_deref(), Some("5"));
    let mut enclosed = EnclosedText {
        text: "5".into(),
        enclosure: Enclosure::Circle,
        is_enlarged: true,
    };
    assert!(editor.enclose(Some(&enclosed)));
    assert_eq!(code(&editor), "eq \\o\\ac(\u{25CB},5)");
    assert_eq!(text(&editor), "a\u{25CB}5b\n");
    assert_eq!(text(&again(&editor)), text(&editor));
    assert_eq!(editor.enclosed_text().as_ref(), Some(&enclosed));
    enclosed.is_enlarged = false;
    enclosed.enclosure = Enclosure::Square;
    enclosed.text = ",".into();
    assert!(editor.enclose(Some(&enclosed)));
    assert_eq!(code(&editor), "eq \\o\\ac(\u{25A1},\\,)");
    assert_eq!(editor.enclosed_text().as_ref(), Some(&enclosed));
    // The caret behind it is enough.
    let end = editor.selection().range().end;
    editor.set_caret(end);
    assert_eq!(editor.enclosed_text().as_ref(), Some(&enclosed));
    assert!(editor.enclose(None));
    assert_eq!(text(&editor), "a,b\n");
    assert!(!editor.enclose(None));
}

#[test]
fn characters_share_the_place_of_one() {
    let mut editor = editor(&["abcde f"]);
    editor.select(range((0, 0), (0, 6)));
    let size = editor.combined_size();
    let combined = CombinedText {
        text: "abcde".into(),
        font: None,
        size,
    };
    assert!(editor.combine(Some(&combined)));
    assert_eq!(code(&editor), "eq \\o\\ad(\\s\\up 5(abc),\\s\\do 1(de))");
    assert_eq!(editor.combined_text(), Some(combined));
    assert_eq!(text(&editor), "abcde f\n");
    assert!(editor.combine(None));
    assert_eq!(text(&editor), "abcde f\n");
    assert!(editor.document().body().fields(StoryId::BODY).is_empty());
}

#[test]
fn text_goes_into_two_lines_and_out_again() {
    let mut editor = editor(&["two lines in one"]);
    editor.set_caret(at(0, 3));
    assert!(!editor.set_two_lines(None));
    editor.select(range((0, 4), (0, 9)));
    assert!(editor.set_two_lines(Some("round")));
    let layout = editor.east_asian_layout().unwrap();
    assert!(layout.combine && layout.combine_brackets.as_deref() == Some("round"));
    editor.select(range((0, 10), (0, 12)));
    assert!(editor.set_level_text(true));
    let level = editor.east_asian_layout().unwrap();
    assert!(level.vertical && level.vertical_compress && level.id != layout.id);
    // All of it changes with a part of it.
    editor.select(range((0, 5), (0, 6)));
    assert!(editor.set_east_asian_layout(None));
    let left = top(&editor, 0).runs.iter();
    assert_eq!(
        left.filter(|run| run.props.east_asian_layout.is_some())
            .count(),
        1
    );
    editor.select(range((0, 0), (0, 3)));
    assert!(editor.set_fit_width(Some(1000)));
    assert_eq!(again(&editor).fit_width(), Some(1000));
    assert!(editor.set_fit_width(None));
    assert_eq!(editor.fit_width(), None);
}
