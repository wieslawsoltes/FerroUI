//! Copying and pasting between presentations, and with other programs: text and pictures. It is
//! the same for the sheet and for the list of slides.

use crate::canvas::SlideCanvas;
use crate::export::clip_png;
use crate::session::PresentationSession;
use ferroui_base::input::platform::{ClipboardExtensions, IClipboard};
use ferroui_base::input::{
    DataFormat, DataFormatOf, DataTransfer, DataTransferExtensions, DataTransferItem, DragEventArgs,
};
use ferroui_base::media::imaging::{Bitmap, BitmapEncoderOptions, PngBitmapEncoderOptions};
use ferroui_base::platform::storage::IStorageItem;
use ferroui_base::threading::Dispatcher;
use ferroui_base::{Point, Visual};
use ferroui_controls::TopLevel;
use ferroui_presentation::edit::{image_type, Clip, ClipKind, TextSelection};
use ferroui_presentation::model::PasteLook;
use std::io::Read;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

/// How something is pasted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PasteOption {
    /// With the theme of this presentation.
    #[default]
    Destination,
    /// As it looked where it was copied.
    Source,
    Text,
    /// As a picture of it.
    Picture,
}

fn format_of(kind: ClipKind) -> DataFormatOf<Rc<[u8]>> {
    DataFormat::create_bytes_application_format(kind.format())
}

/// A picture of the clipboard or of a drop, as a file.
fn png(bitmap: &Bitmap) -> Option<Arc<[u8]>> {
    let mut data = Vec::new();
    bitmap.save(&mut data, &BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default())).ok()?;
    Some(data.into())
}

fn clipboard_of(visual: &Visual) -> Option<Rc<dyn IClipboard>> {
    TopLevel::get_top_level(Some(visual)).and_then(|top_level| top_level.clipboard())
}

/// Puts a clip on the clipboard, in the form of this program and as text.
pub(crate) fn keep(session: &PresentationSession, visual: &Visual, clip: Option<Clip>) -> bool {
    let Some(clip) = clip.map(Rc::new) else { return false };
    session.set_clip(Some(Rc::clone(&clip)));
    let Some(clipboard) = clipboard_of(visual) else { return true };
    let data = DataTransfer::new();
    let item = DataTransferItem::new();
    let text = clip.text();
    if !text.is_empty() {
        item.set_text(Some(&text));
    }
    let format = format_of(clip.kind());
    item.set_with(&format, move || clip.save().ok().map(Rc::from));
    data.add(item);
    Dispatcher::ui_thread().spawn_local(async move {
        // A clipboard that another program holds is not an error of this one: the clip is kept in
        // the session and can be pasted here.
        let _ = clipboard.set_data_async(Some(data)).await;
    });
    true
}

/// Pastes something that was copied in a presentation.
pub(crate) fn paste_clip(session: &PresentationSession, clip: &Clip, option: PasteOption) -> bool {
    let look = match option {
        PasteOption::Text => return session.edit(|editor| editor.paste_text(&clip.text())),
        PasteOption::Destination => PasteLook::Destination,
        PasteOption::Source => PasteLook::Source,
        PasteOption::Picture => {
            let Some((data, size)) = clip_png(&session.renderer(), clip) else { return false };
            return session.edit(|editor| editor.paste_picture(&data, size)).is_some();
        }
    };
    session.edit(|editor| editor.paste(clip, look))
}

/// Pastes what is on the clipboard.
pub(crate) fn paste(session: &Rc<PresentationSession>, visual: &Visual, option: PasteOption) {
    let Some(clipboard) = clipboard_of(visual) else {
        if let Some(clip) = session.clip() {
            paste_clip(session, &clip, option);
        }
        return;
    };
    let session = Rc::clone(session);
    Dispatcher::ui_thread().spawn_local(async move {
        let formats = clipboard.get_data_formats_async().await.unwrap_or_default();
        if option != PasteOption::Text {
            for kind in ClipKind::ALL {
                let format = format_of(kind);
                if !formats.contains(&format) {
                    continue;
                }
                let Ok(Some(data)) = clipboard.try_get_value_async(&format).await else { continue };
                let Ok(clip) = Clip::open(kind, &*data) else { continue };
                paste_clip(&session, &clip, option);
                return;
            }
            if let Ok(Some(files)) = clipboard.try_get_files_async().await {
                if insert_files(&session, &files, None) {
                    return;
                }
            }
        }
        let text = clipboard.try_get_text_async().await.ok().flatten().filter(|text| !text.is_empty());
        if let Some(text) = text {
            match option {
                PasteOption::Picture => paste_clip(&session, &Clip::of_text(&text), option),
                _ => session.edit(|editor| editor.paste_text(&text)),
            };
        } else if let Ok(Some(bitmap)) = clipboard.try_get_bitmap_async().await {
            if let Some(data) = png(&bitmap) {
                session.edit(|editor| editor.insert_picture(&data, "", None));
            }
        }
    });
}

/// Puts the pictures among some files on the sheet. Returns whether there was one.
fn insert_files(session: &PresentationSession, files: &[Rc<dyn IStorageItem>], at: Option<Point>) -> bool {
    let mut is_inserted = false;
    for file in files {
        let Some(path) = file.try_get_local_path() else { continue };
        let Ok(mut source) = std::fs::File::open(&path) else { continue };
        let mut data = Vec::new();
        if source.read_to_end(&mut data).is_err() || image_type(&data).is_none() {
            continue;
        }
        let data: Arc<[u8]> = data.into();
        let name = Path::new(&path).file_stem().map(|name| name.to_string_lossy().into_owned());
        is_inserted |= session.edit(|editor| editor.insert_picture(&data, &name.unwrap_or_default(), at)).is_some();
    }
    is_inserted
}

impl SlideCanvas {
    /// Copies what is selected on the sheet.
    pub fn copy(&self) -> bool {
        self.session().is_some_and(|session| keep(&session, self, session.read(|editor| editor.copy())))
    }

    pub fn cut(&self) -> bool {
        self.session().is_some_and(|session| keep(&session, self, session.edit(|editor| editor.cut())))
    }

    /// Pastes what is on the clipboard.
    pub fn paste(&self, option: PasteOption) {
        if let Some(session) = self.session() {
            paste(&session, self, option);
        }
    }

    pub(crate) fn accepts(&self, e: &DragEventArgs) -> bool {
        if self.is_read_only() || self.session().is_none() {
            return false;
        }
        let data = e.data_transfer();
        data.contains(&DataFormat::file())
            || data.contains(&DataFormat::bitmap())
            || data.contains(&DataFormat::text())
            || ClipKind::ALL.iter().any(|kind| data.contains(&format_of(*kind)))
    }

    /// Puts what is dropped where the pointer is.
    pub(crate) fn drop_data(&self, e: &DragEventArgs) {
        let Some(session) = self.session() else { return };
        let at = self.to_sheet(e.get_position(self));
        let data = e.data_transfer();
        for kind in ClipKind::ALL {
            let clip = data.try_get_value(&format_of(kind)).and_then(|bytes| Clip::open(kind, &*bytes).ok());
            if let Some(clip) = clip {
                paste_clip(&session, &clip, PasteOption::Destination);
                return;
            }
        }
        if data.try_get_files().is_some_and(|files| insert_files(&session, &files, Some(at))) {
            return;
        }
        if let Some(data) = data.try_get_bitmap().and_then(|bitmap| png(&bitmap)) {
            session.edit(|editor| editor.insert_picture(&data, "", Some(at)));
        } else if let Some(text) = data.try_get_text() {
            session.edit(|editor| {
                let place = editor.selection().text_place();
                if let Some((position, _)) = place.and_then(|place| editor.position_at(place, at)) {
                    editor.set_text_selection(TextSelection::caret(position));
                }
                editor.paste_text(&text)
            });
        }
    }
}
