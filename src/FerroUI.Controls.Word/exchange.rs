//! What other programs understand of copied content, web pages and the Rich Text Format, and what
//! the controls for rich text in this one do.

use crate::rich_text;
use crate::session::WordSession;
use ferroui_base::input::platform::{ClipboardExtensions, IClipboard};
use ferroui_base::input::{
    DataFormat, DataFormatOf, DataTransferExtensions, DataTransferItem, IDataTransfer,
};
use ferroui_controls::documents::{DocumentSnapshot, ParagraphSnapshot};
use ferroui_controls::rich_text::RichTextTransfer;
use ferroui_word_model::edit::Fragment;
use ferroui_word_model::files::FileFormat;
use ferroui_word_model::html;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

type Bytes = DataFormatOf<Rc<[u8]>>;

/// Windows keeps pages with a header in front, which counts bytes.
const HAS_HEADER: bool = cfg!(target_os = "windows");

/// What this system calls a page on the clipboard.
const PAGE: &str = if HAS_HEADER {
    "HTML Format"
} else if cfg!(target_vendor = "apple") {
    "public.html"
} else {
    "text/html"
};

fn page_as_bytes() -> Bytes {
    DataFormat::create_bytes_platform_format(PAGE)
}

fn page_as_text() -> DataFormatOf<String> {
    DataFormat::create_string_platform_format(PAGE)
}

/// Makes a fragment with pictures of the drawings that a format has no words for.
fn drawn(
    fragment: &Rc<Fragment>,
    session: &Rc<WordSession>,
    format: FileFormat,
) -> impl Fn() -> Rc<Fragment> {
    let (fragment, session) = (Rc::clone(fragment), Rc::downgrade(session));
    move || {
        let mut document = fragment.to_document();
        // What is on the clipboard may be asked for after the document was closed.
        let session = session.upgrade();
        match session.is_some_and(|session| session.depict(&mut document, format)) {
            true => Rc::new(Fragment::new(document, fragment.is_whole())),
            false => Rc::clone(&fragment),
        }
    }
}

/// Offers a fragment to other programs and to the controls for rich text. It is written only when
/// one asks for it.
pub(crate) fn offer(item: &DataTransferItem, fragment: &Rc<Fragment>, session: &Rc<WordSession>) {
    let content = Rc::clone(fragment);
    item.set_with(&RichTextTransfer::document_format(), move || {
        let mut text = rich_text::from_document(&content.to_document());
        if content.is_whole() {
            // What comes behind it is in a paragraph of its own.
            text.paragraphs.push(ParagraphSnapshot::default());
        }
        Some(text)
    });
    if fragment.only_drawing().is_some() {
        let (fragment, session) = (Rc::clone(fragment), Rc::downgrade(session));
        item.set_with(&DataFormat::bitmap(), move || {
            session.upgrade()?.bitmap_of(&fragment).map(Rc::new)
        });
    }
    for format in RichTextTransfer::rtf_formats() {
        let drawn = drawn(fragment, session, FileFormat::Rtf);
        item.set_with(&format, move || Some(Rc::from(drawn().to_rtf())));
    }
    let drawn = drawn(fragment, session, FileFormat::Html);
    let page = move || drawn().to_html(&html::Options::default());
    if HAS_HEADER {
        let bytes = move || Some(Rc::from(html::to_clipboard(&page())));
        item.set_with(&page_as_bytes(), bytes);
    } else {
        item.set_with(&page_as_text(), move || Some(page()));
    }
}

fn page_of(data: &[u8]) -> String {
    match HAS_HEADER {
        true => html::from_clipboard(data).into_owned(),
        false => html::text_of_file(data).into_owned(),
    }
}

/// The content of a page that was copied. A browser that copies one picture gives the picture and a
/// page with its address: `picture` is then what is seen at the address.
fn read_page(page: &str, picture: Option<Arc<[u8]>>) -> Option<Fragment> {
    let picture = Cell::new(picture);
    let once = |_: &str| Some((picture.take()?.to_vec(), String::from("image/png")));
    let fragment = Fragment::from_html(page, Some(&once));
    (!fragment.is_empty()).then_some(fragment)
}

/// Whether a page may have pictures that are not in it.
fn has_pictures(page: &str) -> bool {
    page.as_bytes()
        .windows(4)
        .any(|part| part.eq_ignore_ascii_case(b"<img"))
}

fn read_rtf(data: &[u8]) -> Option<Fragment> {
    let fragment = Fragment::from_rtf(data).ok()?;
    (!fragment.is_empty()).then_some(fragment)
}

/// The content that a control for rich text in this program has copied.
fn read_rich(text: &DocumentSnapshot) -> Option<Fragment> {
    let fragment = Fragment::new(rich_text::to_document(text), false);
    (!fragment.is_empty()).then_some(fragment)
}

/// Whether there is something that [`dropped`] can take.
pub(crate) fn is_offered(data: &dyn IDataTransfer) -> bool {
    if data.contains(&RichTextTransfer::document_format()) {
        return true;
    }
    let mut rtf = RichTextTransfer::rtf_formats().into_iter();
    rtf.any(|format| data.contains(&format)) || data.contains(&page_as_bytes())
}

/// The content that another program has put on the clipboard. Word processors give the Rich Text
/// Format, which says more than their page, and browsers a page alone.
pub(crate) async fn pasted(
    clipboard: &Rc<dyn IClipboard>,
    formats: &[DataFormat],
) -> Option<Fragment> {
    let own = RichTextTransfer::document_format();
    if formats.contains(&own) {
        if let Ok(Some(text)) = clipboard.try_get_value_async(&own).await {
            if let Some(fragment) = read_rich(&text) {
                return Some(fragment);
            }
        }
    }
    for format in RichTextTransfer::rtf_formats() {
        if !formats.contains(&format) {
            continue;
        }
        if let Ok(Some(data)) = clipboard.try_get_value_async(&format).await {
            if let Some(fragment) = read_rtf(&data) {
                return Some(fragment);
            }
        }
    }
    if !formats.contains(&page_as_bytes()) {
        return None;
    }
    let bytes = clipboard.try_get_value_async(&page_as_bytes()).await;
    let page = match bytes {
        Ok(Some(data)) => page_of(&data),
        _ => {
            let text = clipboard.try_get_value_async(&page_as_text()).await;
            text.ok().flatten()?
        }
    };
    let picture = match has_pictures(&page) {
        true => clipboard.try_get_bitmap_async().await.ok().flatten(),
        false => None,
    };
    read_page(
        &page,
        picture.and_then(|picture| crate::clipboard::png(&picture)),
    )
}

/// The content that was dropped from another program.
pub(crate) fn dropped(data: &dyn IDataTransfer) -> Option<Fragment> {
    let own = data.try_get_value(&RichTextTransfer::document_format());
    if let Some(fragment) = own.and_then(|text| read_rich(&text)) {
        return Some(fragment);
    }
    for format in RichTextTransfer::rtf_formats() {
        let bytes = data.try_get_value(&format);
        if let Some(fragment) = bytes.and_then(|bytes| read_rtf(&bytes)) {
            return Some(fragment);
        }
    }
    let page = match data.try_get_value(&page_as_bytes()) {
        Some(bytes) => page_of(&bytes),
        None => data.try_get_value(&page_as_text())?,
    };
    let picture = has_pictures(&page).then(|| data.try_get_bitmap()).flatten();
    read_page(
        &page,
        picture.and_then(|picture| crate::clipboard::png(&picture)),
    )
}
