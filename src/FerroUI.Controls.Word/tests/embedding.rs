//! Files of other programs in the document.

use super::{run, stage, Stage};
use crate::{WordCommand, WordFlyout};
use ferroui_base::media::imaging::Bitmap;
use ferroui_base::PixelRect;
use ferroui_openxml_encryption::embedded::EmbeddedFile;
use ferroui_spreadsheet_xlsx::csv;
use ferroui_word_model::{docx, Document, Object, StoryId};
use std::sync::Arc;

const PAGE: &str = "<p>one two three<p>four";

/// The size of the object in the document in pixels, whether it is an icon, and how many pixels of
/// its picture are dark.
fn seen(stage: &Stage) -> ((i64, i64), bool, usize) {
    let document = stage.session.document();
    let (_, object) = document.drawings(StoryId::BODY).remove(0);
    let Object::Drawing(drawing) = &*object else {
        panic!("another object");
    };
    let info = drawing.embedded(&document).expect("an object");
    let picture = drawing
        .element
        .descendant(ferroui_openxml::Ns::V, "imagedata");
    let picture = picture.and_then(|data| data.attr_ns(ferroui_openxml::Ns::R, "id"));
    let (data, _) = document
        .resource_data(picture.unwrap().parse().unwrap())
        .expect("a picture");
    let bitmap = Bitmap::from_stream(&mut std::io::Cursor::new(data.to_vec())).expect("a picture");
    let size = bitmap.pixel_size();
    let mut pixels = vec![0_u8; (size.width * size.height * 4) as usize];
    bitmap.copy_pixels(PixelRect::from_size(size), &mut pixels, size.width * 4);
    let is_dark = |pixel: &&[u8]| pixel[3] > 200 && pixel[..3].iter().all(|part| *part < 90);
    let dark = pixels.chunks(4).filter(is_dark).count();
    let pixels = |emu: i64| emu / ferroui_openxml::units::EMU_PER_PIXEL;
    let size = (pixels(drawing.width), pixels(drawing.height));
    (size, info.is_icon, dark)
}

fn inserted(name: &str, data: impl Into<Arc<[u8]>>) -> (Stage, EmbeddedFile) {
    let (stage, file) = (stage(), EmbeddedFile::new(name, data));
    assert!(stage.session.insert_object(&file));
    let found = stage.session.read(|editor| editor.selected_file());
    assert_eq!(found.as_ref(), Some(&file));
    (stage, file)
}

fn document(page: &str) -> Document {
    ferroui_word_model::html::read(page, None)
}

#[test]
fn embedded_files_are_seen() {
    run(|| {
        // Of a document the text that is in it is seen, without a page around it.
        let data = docx::write_bytes(&document(PAGE), Default::default()).unwrap();
        let (stage, _) = inserted("Report.docx", data);
        let ((width, height), is_icon, dark) = seen(&stage);
        assert!(!is_icon && dark > 300, "{dark}");
        assert!(
            width > 400 && (30..150).contains(&height),
            "{width} {height}"
        );

        let book = csv::read_csv(b"Name,Sum\nAnn,12\nBen,15\n", "Sums", Default::default());
        let data = ferroui_spreadsheet_xlsx::write(&book, &Default::default()).unwrap();
        let (_, is_icon, dark) = seen(&inserted("Sums.xlsx", data).0);
        assert!(!is_icon && dark > 100, "{dark}");

        // What cannot be read, and files of other programs.
        for (name, data) in [("Broken.docx", &b"PK"[..]), ("Notes <&>.pdf", b"%PDF")] {
            let (stage, _) = inserted(name, data);
            let ((width, height), is_icon, dark) = seen(&stage);
            assert!(is_icon && dark > 100, "{dark}");
            assert!(
                (90..=100).contains(&width) && height < 96,
                "{width} {height}"
            );
        }
    });
}

#[test]
fn an_embedded_file_is_replaced() {
    run(|| {
        let (stage, _) = inserted("a.txt", &b"one"[..]);
        let canvas = stage.editor.canvas();
        let state = |command| {
            let format = canvas.format().expect("a format");
            canvas.state(command, &format).is_enabled
        };
        assert!(state(WordCommand::SaveObject) && state(WordCommand::ReplaceObject));
        let other = EmbeddedFile::new("b.txt", &b"two"[..]);
        assert!(stage.session.replace_object(&other));
        let found = stage.session.read(|editor| editor.selected_file());
        assert_eq!(found, Some(other));
        stage.run(WordCommand::Undo);
        stage.run(WordCommand::Undo);
        assert!(stage.session.document().drawings(StoryId::BODY).is_empty());
        assert!(!state(WordCommand::SaveObject) && state(WordCommand::InsertObject));
        assert!(stage.editor.flyout_menu(WordFlyout::Object).is_some());
    });
}

#[test]
fn the_text_of_a_file_is_inserted() {
    run(|| {
        let stage = stage();
        stage.write("before");
        assert!(stage.session.insert_document(document(PAGE)));
        let text = stage.session.document().body().plain_text();
        assert_eq!(text.trim_end(), "beforeone two three\nfour");
    });
}
