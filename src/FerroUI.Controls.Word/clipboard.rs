//! Copying and pasting between documents, and with other programs: text and pictures.

use crate::canvas::WordCanvas;
use crate::charts;
use crate::diagrams;
use crate::exchange;
use crate::look;
use crate::session::WordSession;
use ferroui_base::input::platform::{ClipboardExtensions, IClipboard};
use ferroui_base::input::{
    DataFormat, DataFormatOf, DataTransfer, DataTransferExtensions, DataTransferItem, DragDrop,
    DragDropEffects, DragEventArgs,
};
use ferroui_base::media::imaging::Bitmap;
use ferroui_base::platform::storage::IStorageItem;
use ferroui_base::threading::Dispatcher;
use ferroui_base::{Matrix, Visual};
use ferroui_controls::TopLevel;
use ferroui_drawingml::drawing::{Image, ImageContent, Scene};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::picture::{Blip, PictureFill};
use ferroui_openxml::{ct, units::pixels_to_emu};
use ferroui_openxml_encryption::embedded::EmbeddedFile;
use ferroui_word_layout::{bitmap_png, scene_bitmap};
use ferroui_word_model::edit::{Action, Editor, Fragment, PasteMode, Picture};
use ferroui_word_model::{docx, Object};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

/// Kinds of picture files with their names and extensions: first those that can be made of every
/// object.
const PICTURE_KINDS: [(&str, &str, &str); 8] = [
    (ct::PNG, "PNG Picture", "png"),
    (ct::SVG, "SVG Picture", "svg"),
    (ct::JPEG, "JPEG Picture", "jpg"),
    (ct::GIF, "GIF Picture", "gif"),
    (ct::BMP, "Bitmap", "bmp"),
    (ct::TIFF, "TIFF Picture", "tiff"),
    (ct::EMF, "Enhanced Metafile", "emf"),
    (ct::WMF, "Windows Metafile", "wmf"),
];

/// How something is pasted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PasteOption {
    /// With the styles of this document.
    #[default]
    Destination,
    /// As it looked where it was copied.
    Source,
    /// As the text around it, but for what makes words stand out.
    Merge,
    Text,
}

impl PasteOption {
    fn mode(self) -> PasteMode {
        match self {
            Self::Destination => PasteMode::UseDestination,
            Self::Source => PasteMode::KeepSource,
            Self::Merge => PasteMode::Merge,
            Self::Text => PasteMode::TextOnly,
        }
    }
}

/// Parts of a document as a file of their own. The second one ends with a whole paragraph.
const PART: &str = "ferroui.word.part";
const WHOLE: &str = "ferroui.word.paragraphs";

fn format_of(is_whole: bool) -> DataFormatOf<Rc<[u8]>> {
    DataFormat::create_bytes_application_format(if is_whole { WHOLE } else { PART })
}

fn open(data: &[u8], is_whole: bool) -> Option<Fragment> {
    Some(Fragment::new(docx::read_bytes(data).ok()?, is_whole))
}

/// A picture of the clipboard or of a drop, as a file.
pub(crate) fn png(bitmap: &Bitmap) -> Option<Arc<[u8]>> {
    bitmap_png(bitmap).map(Arc::from)
}

fn clipboard_of(visual: &Visual) -> Option<Rc<dyn IClipboard>> {
    TopLevel::get_top_level(Some(visual)).and_then(|top_level| top_level.clipboard())
}

impl WordSession {
    /// The size of a picture in EMU; absent when the data is none.
    pub(crate) fn picture_size(&self, data: &Arc<[u8]>) -> Option<(i64, i64)> {
        let (content_type, _) = ct::of_image(data)?;
        let image = Image {
            data: Arc::clone(data),
            content_type: content_type.into(),
        };
        let painter = self.painter();
        let content = painter
            .images()
            .decode(&image, &**painter.render_interface())?;
        let size = match &content {
            ImageContent::Bitmap(bitmap) => bitmap.size(),
            ImageContent::Vector(_, size) => *size,
        };
        Some((
            pixels_to_emu(size.width).max(1),
            pixels_to_emu(size.height).max(1),
        ))
    }

    /// Adds the data of a picture to the document, when it is one.
    pub(crate) fn add_picture(
        &self,
        editor: &mut Editor,
        data: Arc<[u8]>,
        name: &str,
    ) -> Option<Picture> {
        let (width, height) = self.picture_size(&data)?;
        let (content_type, _) = ct::of_image(&data)?;
        let own = editor.add_picture(content_type, data);
        let is_vector = content_type == ct::SVG;
        // Programs that do not know this kind of vector image see its pixels.
        let resource = if is_vector {
            let data = editor.document().resource_data(own);
            let pixels = data.and_then(|(data, kind)| self.painter().vector_png(data, kind));
            editor.add_picture(ct::PNG, pixels.unwrap_or_else(|| EMPTY_PNG.into()))
        } else {
            own
        };
        Some(Picture {
            resource,
            svg: is_vector.then_some(own),
            width,
            height,
            name: name.to_owned(),
            description: String::new(),
        })
    }

    /// The selected object, and the data and the kind of its picture when it is one.
    #[allow(clippy::type_complexity)] // Used only by the two functions after it.
    fn object_source(&self) -> Option<(Arc<Object>, Option<(Arc<[u8]>, String)>)> {
        self.read(|editor| {
            let document = editor.document();
            let object = look::shown(editor)?;
            let drawing = look::drawing(&object)?;
            let fill = drawing.part("blipFill").map(PictureFill::read);
            let source = fill.as_ref().and_then(|fill| {
                let id = fill.blip.svg().or(fill.blip.embed.as_deref())?;
                document.resource_data(id.parse().ok()?)
            });
            let source = source.map(|(data, content_type)| (data, content_type.to_owned()));
            Some((object, source))
        })
    }

    /// The kinds of files that [`object_picture`](Self::object_picture) makes of the selected
    /// object, with their extensions. The one that a picture has in the document is the first.
    pub fn object_pictures(&self) -> Vec<(&'static str, &'static str)> {
        let Some((_, source)) = self.object_source() else {
            return Vec::new();
        };
        let own = source.and_then(|(_, own)| {
            let mut all = PICTURE_KINDS.iter();
            all.find(|(content_type, ..)| *content_type == own)
        });
        let others = PICTURE_KINDS.iter().take(2).filter(|one| Some(*one) != own);
        let all = own.into_iter().chain(others);
        all.map(|(_, name, extension)| (*name, *extension))
            .collect()
    }

    /// The selected object as a picture file with an extension: the data of a picture as it is in
    /// the document, or a drawing of the object in a PNG or an SVG file.
    pub fn object_picture(&self, extension: &str) -> Option<Arc<[u8]>> {
        let (object, source) = self.object_source()?;
        let mut all = PICTURE_KINDS.iter();
        let (kind, ..) = all.find(|(_, _, one)| one.eq_ignore_ascii_case(extension))?;
        if let Some((data, _)) = source.filter(|(_, own)| own == kind) {
            return Some(data);
        }
        let painter = self.painter();
        let render = &**painter.render_interface();
        let document = self.document();
        let scenes = painter.drawing_scenes(&self.text(), &document, &[object]);
        let (scene, area) = scenes.first()?;
        match *kind {
            ct::PNG => bitmap_png(&scene_bitmap(scene, *area, 2.0, render)).map(Arc::from),
            ct::SVG => {
                let mut at_corner = Scene::new();
                let moved = Matrix::create_translation(-area.x, -area.y);
                at_corner.transformed(&Rc::new(scene.clone()), moved);
                let svg = at_corner.to_svg(area.size(), None, 2.0, render);
                Some(svg.into_bytes().into())
            }
            _ => None,
        }
    }

    /// What a fragment that is one object looks like.
    pub(crate) fn bitmap_of(&self, fragment: &Fragment) -> Option<Bitmap> {
        let object = std::slice::from_ref(fragment.only_drawing()?);
        let painter = self.painter();
        let scenes = painter.drawing_scenes(&self.text(), fragment.document(), object);
        let (scene, area) = scenes.first()?;
        let render = &**painter.render_interface();
        Some(scene_bitmap(scene, *area, 2.0, render))
    }

    /// Puts a picture from a file at the caret. Returns whether the data is a picture.
    pub fn insert_picture(&self, data: Arc<[u8]>, name: &str) -> bool {
        self.edit(|editor| {
            editor.can_edit_selection()
                && self
                    .add_picture(editor, data, name)
                    .is_some_and(|picture| editor.insert_picture(picture))
        })
    }

    /// Shows another picture in the selected one. Returns whether the data is a picture.
    pub fn replace_picture(&self, data: Arc<[u8]>) -> bool {
        self.edit(|editor| {
            let Some(at) = editor.selected_object() else {
                return false;
            };
            let picture = self.add_picture(editor, data, "");
            picture.is_some_and(|picture| editor.replace_picture(&at, &picture))
        })
    }

    /// Puts a picture into the selected node of a SmartArt graphic. Returns whether the data is a
    /// picture.
    pub fn set_node_picture(&self, data: Arc<[u8]>) -> bool {
        self.edit(|editor| {
            let picture = self.add_picture(editor, data, "");
            picture.is_some_and(|picture| diagrams::set_picture(editor, picture.resource))
        })
    }

    /// Fills the selected shape, or the selected part of a chart, with a picture. Returns whether
    /// the data is a picture.
    pub fn fill_with_picture(&self, data: Arc<[u8]>) -> bool {
        self.edit(|editor| {
            editor.change(Action::Object, |editor| {
                let Some(picture) = self.add_picture(editor, data, "") else {
                    return false;
                };
                let is_chart = charts::formatted_part(editor).is_some();
                let name = match is_chart {
                    true => Editor::chart_picture(picture.resource),
                    false => picture.resource.to_string(),
                };
                let fill = PictureFill {
                    rotates_with_shape: Some(true),
                    ..PictureFill::stretched(Blip::embedded(name))
                };
                look::set_fill(editor, &Fill::Picture(Box::new(fill)))
            })
        })
    }

    /// Puts some files at the caret: pictures as they are, and others as embedded objects. Returns
    /// whether one could be read.
    fn insert_files(&self, files: &[Rc<dyn IStorageItem>]) -> bool {
        let mut is_inserted = false;
        for file in files {
            let Some(path) = file.try_get_local_path() else {
                continue;
            };
            let Ok(data) = std::fs::read(&path) else {
                continue;
            };
            let name = Path::new(&path)
                .file_stem()
                .map(|name| name.to_string_lossy().into_owned());
            let data: Arc<[u8]> = data.into();
            is_inserted |= self.insert_picture(Arc::clone(&data), &name.unwrap_or_default())
                || self.insert_object(&EmbeddedFile::new(&file.name(), data));
        }
        is_inserted
    }

    pub fn paste_fragment(&self, fragment: &Fragment, option: PasteOption) -> bool {
        self.edit(|editor| editor.paste(fragment, option.mode()))
    }
}

/// An image of one clear pixel.
const EMPTY_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];

pub(crate) fn register_drops() {
    DragDrop::drag_over_event()
        .add_class_handler::<WordCanvas>(|canvas, e| {
            let accepts = canvas.accepts(e);
            e.set_drag_effects(if accepts {
                DragDropEffects::COPY
            } else {
                DragDropEffects::NONE
            });
            e.set_handled(true);
        })
        .detach();
    DragDrop::drop_event()
        .add_class_handler::<WordCanvas>(|canvas, e| {
            if canvas.accepts(e) {
                canvas.drop_data(e);
                e.set_handled(true);
            }
        })
        .detach();
}

impl WordCanvas {
    /// Puts something on the clipboard, in the form of this program and as text, which can be
    /// another one than the fragment has.
    pub(crate) fn keep(&self, fragment: Option<Fragment>, text: Option<&str>) -> bool {
        let (Some(session), Some(fragment)) = (self.session(), fragment.map(Rc::new)) else {
            return false;
        };
        session.set_clip(Some(Rc::clone(&fragment)));
        let Some(clipboard) = clipboard_of(self) else {
            return true;
        };
        let data = DataTransfer::new();
        let item = DataTransferItem::new();
        let text = text.map_or_else(|| fragment.text(), str::to_owned);
        if !text.is_empty() {
            item.set_text(Some(&text));
        }
        exchange::offer(&item, &fragment, &session);
        let format = format_of(fragment.is_whole());
        item.set_with(&format, move || {
            docx::write_bytes(&fragment.to_document(), Default::default())
                .ok()
                .map(Rc::from)
        });
        data.add(item);
        Dispatcher::ui_thread().spawn_local(async move {
            // A clipboard that another program holds is not an error of this one: the fragment is
            // kept in the session and can be pasted here.
            let _ = clipboard.set_data_async(Some(data)).await;
        });
        true
    }

    /// Copies what is selected.
    pub fn copy(&self) -> bool {
        let fragment = self.read(|editor| editor.copy()).flatten();
        self.keep(fragment, None)
    }

    pub fn cut(&self) -> bool {
        let fragment = self.edit(|editor| editor.cut_selection()).flatten();
        self.keep(fragment, None)
    }

    /// Pastes what is on the clipboard.
    pub fn paste(&self, option: PasteOption) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let Some(clipboard) = clipboard_of(self) else {
            return session
                .clip()
                .is_some_and(|clip| self.paste_fragment(&clip, option));
        };
        let this = self.to_ref();
        Dispatcher::ui_thread().spawn_local(async move {
            let formats = clipboard.get_data_formats_async().await.unwrap_or_default();
            if option != PasteOption::Text {
                for is_whole in [false, true] {
                    let format = format_of(is_whole);
                    if !formats.contains(&format) {
                        continue;
                    }
                    let Ok(Some(data)) = clipboard.try_get_value_async(&format).await else {
                        continue;
                    };
                    if let Some(fragment) = open(&data, is_whole) {
                        // The fragment itself is better than its file: it knows where it is from.
                        let clip = session.clip().filter(|clip| clip.text() == fragment.text());
                        this.paste_fragment(clip.as_deref().unwrap_or(&fragment), option);
                        return;
                    }
                }
                if let Some(fragment) = exchange::pasted(&clipboard, &formats).await {
                    this.paste_fragment(&fragment, option);
                    return;
                }
                if let Ok(Some(files)) = clipboard.try_get_files_async().await {
                    this.leave_equation(true);
                    if session.insert_files(&files) {
                        return;
                    }
                }
            }
            let text = clipboard.try_get_text_async().await.ok().flatten();
            let text = text.filter(|text| !text.is_empty());
            let mut fragment = text.map(|text| Fragment::from_text(&text));
            if fragment.is_none() && option == PasteOption::Text {
                fragment = exchange::pasted(&clipboard, &formats).await;
            }
            if let Some(fragment) = fragment {
                this.paste_fragment(&fragment, PasteOption::Text);
            } else if let Ok(Some(bitmap)) = clipboard.try_get_bitmap_async().await {
                if let Some(data) = png(&bitmap) {
                    this.leave_equation(true);
                    session.insert_picture(data, "Picture");
                }
            }
        });
        true
    }

    /// Pastes in the place of the selection, also in an equation.
    fn paste_fragment(&self, fragment: &Fragment, option: PasteOption) -> bool {
        if self.paste_in_equation(fragment) {
            return true;
        }
        self.session()
            .is_some_and(|session| session.paste_fragment(fragment, option))
    }

    fn accepts(&self, e: &DragEventArgs) -> bool {
        if self.is_read_only() || self.session().is_none() {
            return false;
        }
        let data = e.data_transfer();
        data.contains(&DataFormat::file())
            || data.contains(&DataFormat::bitmap())
            || data.contains(&DataFormat::text())
            || exchange::is_offered(&**data)
            || [false, true]
                .into_iter()
                .any(|is_whole| data.contains(&format_of(is_whole)))
    }

    /// Puts what is dropped where the pointer is.
    fn drop_data(&self, e: &DragEventArgs) {
        let Some(session) = self.session() else {
            return;
        };
        self.caret_at(e.get_position(self));
        let data = e.data_transfer();
        for is_whole in [false, true] {
            let bytes = data.try_get_value(&format_of(is_whole));
            if let Some(fragment) = bytes.and_then(|bytes| open(&bytes, is_whole)) {
                session.paste_fragment(&fragment, PasteOption::Destination);
                return;
            }
        }
        if data
            .try_get_files()
            .is_some_and(|files| session.insert_files(&files))
        {
            return;
        }
        if let Some(fragment) = exchange::dropped(&**data) {
            session.paste_fragment(&fragment, PasteOption::Destination);
            return;
        }
        if let Some(data) = data.try_get_bitmap().and_then(|bitmap| png(&bitmap)) {
            session.insert_picture(data, "Picture");
        } else if let Some(text) = data.try_get_text() {
            session.paste_fragment(&Fragment::from_text(&text), PasteOption::Text);
        }
    }
}
