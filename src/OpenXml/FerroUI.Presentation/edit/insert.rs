//! Pictures, sounds, videos and links.

use super::{Editor, Selection, TextPlace};
use crate::model::{Background, PlaceholderKind as K, Presentation, Shape, ShapeContent, SheetRef};
use crate::show::LinkAction;
use crate::timing::{Effect, MediaCommand, MediaNode, Trigger};
use ferroui_drawingml::drawing::{Image, ImageContent};
use ferroui_drawingml::fill::{Fill, RelativeInsets};
use ferroui_drawingml::geometry::PresetShape;
use ferroui_drawingml::picture::{Blip, PictureEffect, PictureFill};
use ferroui_drawingml::properties::{Geometry, PresetGeometry};
use ferroui_drawingml::text::Hyperlink;
use ferroui_drawingml::transform::EmuRect;
use ferroui_geometry::{Point, Size};
use ferroui_openxml::units::pixels_to_emu;
use ferroui_openxml::{ct, rel, resolve_target};
use ferroui_rendering_contracts::media::imaging::{BitmapEncoderOptions, PngBitmapEncoderOptions};
use std::sync::Arc;

/// The type and the usual extension of an image, from its first bytes.
pub fn image_type(data: &[u8]) -> Option<(&'static str, &'static str)> {
    let starts = |magic: &[u8]| data.starts_with(magic);
    Some(match () {
        _ if starts(b"\x89PNG\r\n\x1a\n") => (ct::PNG, "png"),
        _ if starts(b"\xFF\xD8\xFF") => (ct::JPEG, "jpeg"),
        _ if starts(b"GIF8") => (ct::GIF, "gif"),
        _ if starts(b"BM") => (ct::BMP, "bmp"),
        _ if starts(b"II*\0") || starts(b"MM\0*") => (ct::TIFF, "tiff"),
        _ if starts(b"RIFF") && data.get(8..12) == Some(b"WEBP") => ("image/webp", "webp"),
        _ if starts(b"\x01\0\0\0") && data.get(40..44) == Some(b" EMF") => (ct::EMF, "emf"),
        _ if starts(b"\xD7\xCD\xC6\x9A") => (ct::WMF, "wmf"),
        _ => {
            let head = String::from_utf8_lossy(&data[..data.len().min(1_024)]);
            if !head.contains("<svg") {
                return None;
            }
            (ct::SVG, "svg")
        }
    })
}

/// A sound or a video that is put on a slide.
#[derive(Clone, Debug)]
pub struct MediaFile {
    pub data: Arc<[u8]>,
    /// The extension of its name, such as `mp4`.
    pub extension: String,
    pub content_type: String,
    pub is_video: bool,
    /// The size of its picture in pixels.
    pub size: Size,
    /// A picture of it as a PNG file, which is seen until it plays.
    pub poster: Arc<[u8]>,
}

impl Editor {
    /// The size of an image in EMU, in the resolution it says. `None` when nothing can show it.
    pub fn image_size(&self, data: &Arc<[u8]>) -> Option<(i64, i64)> {
        let (content_type, _) = image_type(data)?;
        let image = Image { data: Arc::clone(data), content_type: content_type.into() };
        let content = self.renderer().images().decode(&image, &**self.renderer().render_interface())?;
        let size = match &content {
            ImageContent::Bitmap(bitmap) => bitmap.size(),
            ImageContent::Vector(_, size) => *size,
        };
        Some((pixels_to_emu(size.width).max(1), pixels_to_emu(size.height).max(1)))
    }

    /// The size a picture on the sheet has without being scaled or cropped, in EMU.
    pub fn picture_size(&self, id: u32) -> Option<(i64, i64)> {
        let sheet = self.sheet();
        let blip = &sheet.shape(id)?.picture_fill()?.blip;
        let relationship =
            sheet.relationships.get(blip.embed.as_deref()?).filter(|relationship| !relationship.external)?;
        let uri = resolve_target(&sheet.uri, &relationship.target);
        self.image_size(&self.document().package().part(&uri)?.data().ok()?)
    }

    /// A vector image as a PNG file.
    fn pixels_of(&self, data: &Arc<[u8]>) -> Option<Arc<[u8]>> {
        let (content_type, _) = image_type(data)?;
        let image = Image { data: Arc::clone(data), content_type: content_type.into() };
        let renderer = self.renderer();
        let content = renderer.images().decode(&image, &**renderer.render_interface())?;
        let ImageContent::Vector(scene, size) = content else { return None };
        // Sharp on a slide of its size, without files that are larger than all others.
        let scale = (1_600.0 / size.width.max(size.height).max(1.0)).clamp(0.25, 4.0);
        let mut png = Vec::new();
        let options = BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default());
        renderer.bitmap_of(&scene, size, scale).save(&mut png, &options).ok()?;
        Some(png.into())
    }

    /// A fill with a picture for the sheet that is edited.
    pub(super) fn picture_blip(&mut self, data: &Arc<[u8]>) -> Option<Blip> {
        let (content_type, extension) = image_type(data)?;
        let uri = self.state.document.add_media(Arc::clone(data), extension, content_type);
        let id = self.change_sheet(|sheet| sheet.relate(rel::IMAGE, &uri))?;
        if content_type != ct::SVG {
            return Some(Blip::embedded(id));
        }
        // Readers without this kind of vector image see its pixels.
        let pixels = self.pixels_of(data).unwrap_or_else(|| EMPTY_PNG.into());
        let pixels = self.state.document.add_media(pixels, "png", ct::PNG);
        let fallback = self.change_sheet(|sheet| sheet.relate(rel::IMAGE, &pixels))?;
        let mut blip = Blip::embedded(fallback);
        blip.set_svg(Some(&id));
        Some(blip)
    }

    /// Puts a picture on the sheet: into the selected or the first empty placeholder for one, and
    /// else into the middle, no larger than the slide. `at` is its middle where it was dropped.
    pub fn insert_picture(&mut self, data: &Arc<[u8]>, name: &str, at: Option<Point>) -> Option<u32> {
        let size = self.image_size(data)?;
        self.insert_picture_of_size("Insert Picture", data, size, name, at)
    }

    /// Pastes a drawing of something as a picture, in the size that it had: its file can have any
    /// number of pixels.
    pub fn paste_picture(&mut self, data: &Arc<[u8]>, size: Size) -> Option<u32> {
        self.image_size(data)?;
        let size = (pixels_to_emu(size.width).max(1), pixels_to_emu(size.height).max(1));
        self.insert_picture_of_size("Paste", data, size, "", None)
    }

    fn insert_picture_of_size(
        &mut self,
        step: &'static str,
        data: &Arc<[u8]>,
        size: (i64, i64),
        name: &str,
        at: Option<Point>,
    ) -> Option<u32> {
        let mut id = None;
        self.run(step, None, |editor| {
            let Some(blip) = editor.picture_blip(data) else { return false };
            if let Some(place) = editor.free_placeholder(&[K::Object, K::Picture, K::ClipArt]).filter(|_| at.is_none())
            {
                editor.fill_placeholder(place, size, |shape, crop| {
                    let fill = PictureFill { crop, ..PictureFill::stretched(blip.clone()) };
                    let mut picture = Shape::picture(blip.clone(), EmuRect::default());
                    picture.content = ShapeContent::Picture(Arc::new(fill));
                    picture.properties = Arc::clone(&shape.properties);
                    picture.placeholder = shape.placeholder.clone();
                    picture
                });
                id = Some(place);
            } else {
                let bounds = editor.free_place(size, at);
                let mut shape = Shape::picture(blip, bounds);
                // The name of a file says too little to stand for a description.
                shape.name = name.into();
                id = editor.change_sheet(|sheet| sheet.add_shape(shape, "Picture"));
            }
            editor.state.selection = id.map(Selection::shape).unwrap_or_default();
            id.is_some()
        });
        id
    }

    /// The place for something of a size: as large as it is, but not larger than the slide.
    pub(super) fn free_place(&self, size: (i64, i64), at: Option<Point>) -> EmuRect {
        let sheet = self.document().sheet_size(self.view());
        let scale = (sheet.0 as f64 / size.0 as f64).min(sheet.1 as f64 / size.1 as f64).min(1.0);
        let length = |length: i64| (length as f64 * scale).round() as i64;
        let mut bounds = self.middle((length(size.0), length(size.1)));
        if let Some(at) = at {
            (bounds.x, bounds.y) = (pixels_to_emu(at.x) - bounds.width / 2, pixels_to_emu(at.y) - bounds.height / 2);
        }
        bounds
    }

    /// An empty placeholder of some kinds: the selected one, or the first.
    pub(super) fn free_placeholder(&self, kinds: &[K]) -> Option<u32> {
        let sheet = self.sheet();
        let is_free = |shape: &&Arc<Shape>| {
            shape.placeholder.as_ref().is_some_and(|place| kinds.contains(&place.kind))
                && matches!(shape.content, ShapeContent::Shape)
                && shape.text.as_ref().is_none_or(|text| text.is_empty())
        };
        let selected = self.state.selection.single().and_then(|id| sheet.shape(id)).filter(is_free);
        selected.or_else(|| sheet.shapes.iter().find(is_free)).map(|shape| shape.id)
    }

    /// Puts something into a placeholder. `make` gets the placeholder, and what has to be cut off.
    fn fill_placeholder(&mut self, id: u32, size: (i64, i64), make: impl FnOnce(&Shape, RelativeInsets) -> Shape) {
        let laid = self.laid();
        let Some(place) = laid.shape(id) else { return };
        let bounds = place.transform.bounds;
        let (width, height) = (bounds.width.max(1) as f64, bounds.height.max(1) as f64);
        let (own_width, own_height) = (size.0 as f64, size.1 as f64);
        let is_picture = place.shape.placeholder.as_ref().is_some_and(|place| place.kind == K::Picture);
        let mut crop = RelativeInsets::ZERO;
        let mut inner = None;
        if is_picture {
            // A placeholder for pictures is filled as a whole.
            let (own, wanted) = (own_width / own_height, width / height);
            let part = |rest: f64| ((1.0 - rest) / 2.0 * 100_000.0).round() as i32;
            if own > wanted {
                (crop.left, crop.right) = (part(wanted / own), part(wanted / own));
            } else {
                (crop.top, crop.bottom) = (part(own / wanted), part(own / wanted));
            }
        } else {
            let scale = (width / own_width).min(height / own_height);
            let (new_width, new_height) = ((own_width * scale) as i64, (own_height * scale) as i64);
            inner = Some(EmuRect::new(
                bounds.x + (bounds.width - new_width) / 2,
                bounds.y + (bounds.height - new_height) / 2,
                new_width,
                new_height,
            ));
        }
        let mut shape = make(&place.shape, crop);
        (shape.id, shape.name) = (id, place.shape.name.clone());
        if let Some(bounds) = inner {
            shape.set_transform(Some(ferroui_drawingml::transform::Transform2D::new(bounds)));
        }
        self.change_sheet(|sheet| {
            sheet.change_shape(id, |known| *known = shape);
        });
    }

    /// Shows another picture in the place of the selected one.
    pub fn replace_picture(&mut self, data: &Arc<[u8]>) -> bool {
        let Some(size) = self.image_size(data) else { return false };
        let Some(id) = self.state.selection.single() else { return false };
        self.run("Change Picture", None, |editor| {
            let Some(blip) = editor.picture_blip(data) else { return false };
            let changed = editor.change_sheet(|sheet| {
                sheet.change_shape(id, |shape| {
                    let ShapeContent::Picture(fill) = &mut shape.content else { return false };
                    let effects = fill.blip.effects.clone();
                    let fill = Arc::make_mut(fill);
                    (fill.blip, fill.crop) = (Blip { effects, ..blip }, RelativeInsets::ZERO);
                    // The width stays, and the height follows the new picture.
                    if let Some(mut place) = shape.transform() {
                        let height = place.bounds.width as f64 * size.1 as f64 / size.0 as f64;
                        place.bounds.y += (place.bounds.height - height as i64) / 2;
                        place.bounds.height = height as i64;
                        shape.set_transform(Some(place));
                    }
                    if let Some(zoom) = &mut shape.zoom {
                        // The picture is not one of its slide any more.
                        Arc::make_mut(zoom).has_own_picture = true;
                    }
                    true
                })
            });
            changed.flatten() == Some(true)
        })
    }

    /// Changes the pictures among the selected shapes.
    pub fn change_pictures(&mut self, name: &'static str, change: impl Fn(&mut PictureFill)) -> bool {
        self.change_shapes(name, |shape, _| {
            if let ShapeContent::Picture(fill) = &mut shape.content {
                change(Arc::make_mut(fill));
            }
        })
    }

    /// Sets how much brighter and richer in contrast pictures are, in thousandths of a percent.
    pub fn correct_pictures(&mut self, brightness: i32, contrast: i32) -> bool {
        self.change_pictures("Corrections", |fill| {
            fill.blip.effects.retain(|effect| !matches!(effect, PictureEffect::Luminance { .. }));
            if (brightness, contrast) != (0, 0) {
                fill.blip.effects.push(PictureEffect::Luminance { brightness, contrast });
            }
        })
    }

    /// Cuts the selected picture, which stays where it is: `crop` is what is cut off of the image.
    pub fn crop_picture(&mut self, crop: RelativeInsets, bounds: EmuRect) -> bool {
        let Some(id) = self.state.selection.single() else { return false };
        self.run("Crop", None, |editor| {
            let laid = editor.laid();
            let Some(place) = laid.shape(id).map(|laid| laid.transform) else { return false };
            let changed = editor.change_pictures("Crop", |fill| fill.crop = crop);
            editor.set_transforms(&[(id, ferroui_drawingml::transform::Transform2D { bounds, ..place })]);
            changed
        })
    }

    /// Fills the selected shapes with a picture.
    pub fn fill_with_picture(&mut self, data: &Arc<[u8]>) -> bool {
        self.run("Shape Fill", None, |editor| {
            let Some(blip) = editor.picture_blip(data) else { return false };
            let fill = PictureFill { rotates_with_shape: Some(true), ..PictureFill::stretched(blip) };
            editor.set_fill(&Fill::Picture(Box::new(fill)))
        })
    }

    /// Makes a picture the background of the selected slides, or of the whole presentation.
    pub fn set_background_picture(&mut self, data: &Arc<[u8]>, to_all: bool) -> bool {
        self.run("Format Background", None, |editor| {
            let Some(blip) = editor.picture_blip(data) else { return false };
            let fill = Fill::Picture(Box::new(PictureFill::stretched(blip)));
            let background = Background::Own { fill, effects: Some(Arc::default()), shades_to_title: false };
            editor.set_background(Some(&background), to_all)
        })
    }

    /// Puts a sound or a video on the slide, with the animation that plays it on a click.
    pub fn insert_media(&mut self, file: &MediaFile, name: &str, at: Option<Point>) -> Option<u32> {
        let mut id = None;
        self.run(if file.is_video { "Insert Video" } else { "Insert Audio" }, None, |editor| {
            let Some(blip) = editor.picture_blip(&file.poster) else { return false };
            let document: &mut Presentation = &mut editor.state.document;
            let uri = document.add_media(Arc::clone(&file.data), &file.extension, &file.content_type);
            let kind = if file.is_video { rel::VIDEO } else { rel::AUDIO };
            let Some((link, embedded)) =
                editor.change_sheet(|sheet| (sheet.relate(kind, &uri), sheet.relate(rel::MEDIA, &uri)))
            else {
                return false;
            };
            let size = (pixels_to_emu(file.size.width).max(1), pixels_to_emu(file.size.height).max(1));
            let mut shape = Shape::picture(blip, editor.free_place(size, at));
            shape.set_media(file.is_video, &link, &embedded);
            shape.name = name.into();
            shape.click = Some(Hyperlink::new("", LinkAction::Media.action().as_deref(), None));
            id = editor.change_sheet(|sheet| sheet.add_shape(shape, if file.is_video { "Video" } else { "Audio" }));
            let Some(id) = id else { return false };
            editor.state.selection = Selection::shape(id);
            editor.change_timing("Insert Media", |timing| {
                timing.media.push(MediaNode::new(id, file.is_video));
                timing.interactions.push(crate::timing::Interaction {
                    shape: id,
                    effects: vec![Effect::media(id, MediaCommand::Pause, Trigger::Click)],
                });
            })
        });
        id
    }

    /// Adds a button for the show, such as the one that goes to the next slide.
    pub fn insert_action_button(&mut self, shape: PresetShape, bounds: EmuRect, action: &LinkAction) -> Option<u32> {
        let mut id = None;
        self.run("Insert Shape", None, |editor| {
            let geometry = Geometry::Preset(PresetGeometry { shape, adjusts: Vec::new() });
            let mut button = Shape::drawn(geometry, bounds);
            editor.start_from_default(&mut button);
            id = editor.insert_shape("Insert Shape", button, "Action Button");
            id.is_some() && editor.set_link(Some(action), None, false)
        });
        id
    }

    /// The link of the selected text or shape.
    pub fn link(&self) -> Option<(LinkAction, Option<String>)> {
        let sheet = self.sheet();
        let link = match self.edited_text() {
            Some((place, selection, body)) => {
                let range = selection.to_range();
                let at = if range.is_empty() { body.word_at(range.start) } else { range };
                let _ = place;
                body.characters_in(at).into_iter().find_map(|(_, _, run)| run.click.clone())
            }
            None => self.state.selection.single().and_then(|id| sheet.shape(id)?.click.clone()),
        }?;
        let action = LinkAction::of(&link, &sheet, self.document());
        Some((action, link.tooltip().map(str::to_owned)))
    }

    /// What the selected shape does when the pointer comes over it in the show.
    pub fn hover_link(&self) -> Option<(LinkAction, Option<String>)> {
        let sheet = self.sheet();
        let link = sheet.shape(self.state.selection.single()?)?.hover.clone()?;
        let action = LinkAction::of(&link, &sheet, self.document());
        Some((action, link.tooltip().map(str::to_owned)))
    }

    /// Gives the selected text or the selected shapes a link, or takes it away. `on_hover` is for
    /// shapes that react to the pointer over them.
    pub fn set_link(&mut self, action: Option<&LinkAction>, tooltip: Option<&str>, on_hover: bool) -> bool {
        let text = self.edited_text().filter(|_| !on_hover);
        self.run(if action.is_some() { "Insert Link" } else { "Remove Link" }, None, |editor| {
            let link = match action {
                Some(action) => match editor.hyperlink(action, tooltip) {
                    Some(link) => Some(link),
                    None => return false,
                },
                None => None,
            };
            let Some((place, selection, body)) = text else {
                let shapes = editor.state.selection.shapes.clone();
                let changed = editor.change_sheet(|sheet| {
                    for id in &shapes {
                        sheet.change_shape(*id, |shape| {
                            *if on_hover { &mut shape.hover } else { &mut shape.click } = link.clone();
                        });
                    }
                });
                return changed.is_some() && !shapes.is_empty();
            };
            let range = selection.to_range();
            let range = if !range.is_empty() { range } else { body.word_at(range.start) };
            if range.is_empty() {
                // With nothing to put the link on, its target is the text.
                let Some(LinkAction::Open(target)) = action else { return false };
                return editor.insert_text(target) && {
                    let end = editor.edited_text().map(|(_, selection, _)| selection.focus).unwrap_or_default();
                    let range = ferroui_drawingml::text::TextRange::new(range.start, end);
                    editor.link_text(place, range, link)
                };
            }
            editor.link_text(place, range, link)
        })
    }

    fn link_text(
        &mut self,
        place: TextPlace,
        range: ferroui_drawingml::text::TextRange,
        link: Option<Hyperlink>,
    ) -> bool {
        self.change_body(place, |body| {
            body.change_characters(range, |own| own.click.clone_from(&link));
            if link.is_none() {
                body.change_characters(range, |own| own.hover = None);
            }
        })
        .is_some()
    }

    /// A link for the sheet that is edited, with the relationship it needs.
    pub(super) fn hyperlink(&mut self, action: &LinkAction, tooltip: Option<&str>) -> Option<Hyperlink> {
        let id = match action {
            LinkAction::Open(target) => self.change_sheet(|sheet| sheet.relate_external(rel::HYPERLINK, target))?,
            LinkAction::Program(target) => self.change_sheet(|sheet| sheet.relate_external(rel::HYPERLINK, target))?,
            LinkAction::Slide(index) => {
                let uri = self.document().sheet(SheetRef::Slide(*index))?.uri.clone();
                self.change_sheet(|sheet| sheet.relate(rel::SLIDE, &uri))?
            }
            _ => ferroui_openxml::SmallStr::default(),
        };
        Some(Hyperlink::new(&id, action.action().as_deref(), tooltip.filter(|tooltip| !tooltip.is_empty())))
    }
}

/// An image of one pixel that nothing is seen of.
const EMPTY_PNG: &[u8] = b"\
    \x89PNG\x0d\x0a\x1a\x0a\x00\x00\x00\x0dIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x06\x00\x00\x00\x1f\x15\
    \xc4\x89\x00\x00\x00\x0bIDATx\xdac`\x00\x02\x00\x00\x05\x00\x01\xe9\xfa\xdc\xd8\x00\x00\x00\x00IEND\xaeB\
    `\x82";
