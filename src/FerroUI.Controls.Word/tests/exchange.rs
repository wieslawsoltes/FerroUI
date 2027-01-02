//! Copying to and pasting from other programs, and files of other kinds.

use super::{run, settle, stage, Stage};

use ferroui_base::input::{DataFormat, DataTransfer, DataTransferItem};
use ferroui_base::media::imaging::Bitmap;
use ferroui_controls::rich_text::RichTextTransfer;
use ferroui_controls::TopLevel;
use ferroui_openxml_encryption::{decrypt, encrypt};
use ferroui_word_model::edit::Fragment;
use ferroui_word_model::files::{self, FileFormat};
use ferroui_word_model::{html, Content, Document, Object};
use std::path::Path;
use std::rc::Rc;

/// What another program puts on the clipboard.
fn put(stage: &Stage, fill: impl FnOnce(&DataTransferItem)) {
    let top_level = TopLevel::get_top_level(Some(&stage.window)).expect("a window");
    let clipboard = top_level.clipboard().expect("a clipboard");
    let (data, item) = (DataTransfer::new(), DataTransferItem::new());
    fill(&item);
    data.add(item);
    ferroui_base::threading::Dispatcher::ui_thread().spawn_local(async move {
        clipboard
            .set_data_async(Some(data))
            .await
            .expect("the clipboard takes it");
    });
    settle();
}

fn page_format() -> ferroui_base::input::DataFormatOf<String> {
    DataFormat::create_string_platform_format("text/html")
}

impl Stage {
    fn whole_text(&self) -> String {
        self.session.document().body().plain_text()
    }

    /// How many letters are bold, and how many pictures there are.
    fn looks(&self) -> (u32, usize) {
        let (mut bold, mut pictures) = (0, 0);
        self.session
            .document()
            .body()
            .visit_paragraphs(&mut |paragraph| {
                for (_, run) in paragraph.spans() {
                    match &run.content {
                        Content::Object(object) => {
                            pictures += usize::from(matches!(**object, Object::Drawing(_)));
                        }
                        _ if run.props.bold == Some(true) => bold += run.length,
                        _ => {}
                    }
                }
            });
        (bold, pictures)
    }
}

#[test]
#[cfg(all(not(windows), not(target_vendor = "apple")))]
fn pages_and_rich_text_are_pasted_with_their_looks() {
    run(|| {
        let stage = stage();
        put(&stage, |item| {
            item.set_text(Some("plain"));
            item.set(&page_format(), Some("<p>From <b>the web</b>".to_owned()));
        });
        stage.keys("Ctrl+V");
        assert!(
            stage.whole_text().starts_with("From the web"),
            "{}",
            stage.whole_text()
        );
        assert_eq!(stage.looks().0, 7);
        // The Rich Text Format says more than the page beside it.
        put(&stage, |item| {
            let rtf: Rc<[u8]> = Rc::from(&b"{\\rtf1 From {\\b Word}}"[..]);
            item.set(&page_format(), Some("other".to_owned()));
            item.set(&RichTextTransfer::rtf_formats()[1], Some(rtf));
        });
        stage.keys("Ctrl+A");
        stage.keys("Ctrl+V");
        assert!(
            stage.whole_text().starts_with("From Word"),
            "{}",
            stage.whole_text()
        );
        assert_eq!(stage.looks().0, 4);
        // Only the text.
        stage.keys("Ctrl+A");
        stage.editor.canvas().paste(crate::PasteOption::Text);
        settle();
        assert_eq!(stage.looks().0, 0);
    });
}

#[test]
#[cfg(all(not(windows), not(target_vendor = "apple")))]
fn a_picture_of_a_page_is_the_one_that_was_copied() {
    run(|| {
        let stage = stage();
        let red = super::charts::POINT;
        put(&stage, |item| {
            let bitmap = Bitmap::from_stream(&mut std::io::Cursor::new(red.to_vec()));
            item.set_bitmap(Some(Rc::new(bitmap.expect("a picture"))));
            let page = r#"<img src="https://example.com/a.png" alt="A" width="40" height="30">"#;
            item.set(&page_format(), Some(page.to_owned()));
        });
        stage.keys("Ctrl+V");
        assert_eq!(stage.looks().1, 1);
        assert!(!stage.whole_text().contains('A'));
    });
}

#[test]
#[cfg(all(not(windows), not(target_vendor = "apple")))]
fn copied_text_is_offered_to_other_programs() {
    run(|| {
        let stage = stage();
        stage.write("A word");
        stage.keys("Ctrl+A");
        stage.keys("Ctrl+B");
        stage.keys("Ctrl+C");
        let top_level = TopLevel::get_top_level(Some(&stage.window)).expect("a window");
        let clipboard = top_level.clipboard().expect("a clipboard");
        let seen = Rc::new(std::cell::RefCell::new(None));
        let keep = Rc::clone(&seen);
        ferroui_base::threading::Dispatcher::ui_thread().spawn_local(async move {
            use ferroui_base::input::platform::ClipboardExtensions;
            let page = clipboard.try_get_value_async(&page_format()).await;
            let rtf = &RichTextTransfer::rtf_formats()[0];
            let rtf = clipboard.try_get_value_async(rtf).await;
            *keep.borrow_mut() = Some((page.ok().flatten(), rtf.ok().flatten()));
        });
        settle();
        let (page, rtf) = seen.take().expect("the clipboard answers");
        let page = Fragment::from_html(&page.expect("a page"), None);
        assert!(page.text().starts_with("A word"));
        let rtf = Fragment::from_rtf(&rtf.expect("rich text")).expect("good rich text");
        assert!(rtf.text().starts_with("A word"));
    });
}

#[test]
fn a_password_opens_a_file_and_stays_with_it() {
    run(|| {
        let name = format!("ferroui-word-{}.docx", std::process::id());
        let path = std::env::temp_dir().join(name);
        let stage = stage();
        stage.write("A secret");
        let archive = FileFormat::default().write(&stage.session.document());
        let data = encrypt(&archive.expect("a document"), "carp").expect("encrypted");
        std::fs::write(&path, data).expect("the file is written");
        stage.session.open(Document::blank(), None);
        assert!(stage.editor.open_path(&path));
        settle();
        // The file is opened with the right password, and not before.
        assert_eq!(stage.whole_text(), "\n");
        for (word, text) in [("pike", "\n"), ("carp", "A secret\n")] {
            stage.keys("Ctrl+A");
            stage.write(word);
            stage.keys("Enter");
            settle();
            assert_eq!(stage.whole_text(), text);
        }
        assert_eq!(stage.session.password().as_deref(), Some("carp"));
        assert!(!stage.session.read(|editor| editor.is_changed()));

        stage.editor.canvas().focus();
        stage.write("Not ");
        assert!(stage.run(crate::WordCommand::Save));
        let data = std::fs::read(&path).expect("the file is there");
        assert!(files::read(&data, Some(&path)).is_err());
        let archive = decrypt(&data, "carp").expect("the password is the same");
        let document = files::read(&archive, Some(&path)).expect("the file can be read");
        assert_eq!(document.body().plain_text(), "Not A secret\n");

        // An empty password takes it away.
        assert!(stage.run(crate::WordCommand::PasswordDialog));
        for _ in 0..2 {
            stage.keys("Ctrl+A");
            stage.keys("Delete");
            stage.keys("Tab");
        }
        stage.keys("Enter");
        settle();
        assert!(stage.session.password().is_none());
        assert!(stage.session.read(|editor| editor.is_changed()));
        assert!(stage.run(crate::WordCommand::Save));
        let data = std::fs::read(&path).expect("the file is there");
        assert!(files::read(&data, Some(&path)).is_ok());
        std::fs::remove_file(&path).expect("the file goes");
    });
}

#[test]
fn files_of_other_kinds_are_opened_and_saved() {
    run(|| {
        let folder = std::env::temp_dir().join(format!("ferroui-word-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let stage = stage();
        for (name, data) in [
            ("a.rtf", &b"{\\rtf1 A {\\b file}}"[..]),
            ("a.html", b"<p>A <b>file</b>"),
            ("a.txt", b"A file"),
        ] {
            let path = folder.join(name);
            std::fs::write(&path, data).expect("the file is written");
            assert!(stage.editor.open_path(&path));
            settle();
            assert_eq!(stage.whole_text().trim_end(), "A file", "{name}");
            stage.write("My ");
            stage.editor.run(crate::WordCommand::Save);
            settle();
            assert!(!stage.session.read(|editor| editor.is_changed()), "{name}");
            let data = std::fs::read(&path).expect("the file is there");
            let document = files::read(&data, Some(&path)).expect("the file can be read");
            let text = document.body().plain_text();
            assert_eq!(text.trim_end(), "My A file", "{name}");
            let format = FileFormat::of_path(Path::new(name)).expect("a kind");
            let is_page = html::text_of_file(&data).contains("<html");
            assert_eq!(is_page, format == FileFormat::Html);
        }
        std::fs::remove_dir_all(&folder).expect("the folder goes");
    });
}
