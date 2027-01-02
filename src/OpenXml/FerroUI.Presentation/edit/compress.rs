//! Smaller files: pictures with no more pixels than are seen.

use super::Editor;
use crate::model::{ShapeContent, SheetRef};
use crate::render::LaidShape;
use ferroui_drawingml::drawing::{Image, ImageContent, Scene};
use ferroui_drawingml::fill::RelativeInsets;
use ferroui_geometry::{Rect, Size};
use ferroui_openxml::{ct, rel, SmallStr};
use ferroui_rendering_contracts::media::imaging::{
    BitmapEncoderOptions, JpegBitmapEncoderOptions, PngBitmapEncoderOptions,
};
use std::sync::Arc;

/// How pictures are made smaller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompressOptions {
    /// All pictures of the slides, and not only the selected ones.
    pub all: bool,
    /// The pixels for an inch of the slide that are enough; `None` keeps all of them.
    pub resolution: Option<u32>,
    /// What is cut off is not kept.
    pub deletes_cropped: bool,
}

impl Default for CompressOptions {
    /// What PowerPoint does unless it is told something else.
    fn default() -> Self {
        Self { all: false, resolution: Some(220), deletes_cropped: true }
    }
}

/// The quality of photos that are saved again. Less is seen.
const QUALITY: i32 = 88;
const WHOLE: f64 = 100_000.0;

/// A picture with fewer pixels.
struct Smaller {
    data: Arc<[u8]>,
    is_photo: bool,
    crop: RelativeInsets,
    saved: usize,
}

impl Editor {
    /// A picture with the pixels that are needed, or `None` when it is as small as it can be.
    fn smaller_picture(&self, laid: &LaidShape, options: CompressOptions) -> Option<Smaller> {
        let ShapeContent::Picture(fill) = &laid.shape.content else { return None };
        if fill.blip.svg().is_some() {
            return None;
        }
        let context = laid.context();
        let uri = context.sheet.resolve(fill.blip.embed.as_deref()?)?;
        let data = self.document().package().part(&uri)?.data().ok()?;
        let (content_type, _) = super::image_type(&data)?;
        // The pictures of a moving one are more than the first one.
        if content_type == ct::GIF {
            return None;
        }
        let renderer = self.renderer();
        let image = Image { data: Arc::clone(&data), content_type: content_type.into() };
        let content = renderer.images().decode(&image, &**renderer.render_interface())?;
        let ImageContent::Bitmap(bitmap) = content else { return None };
        let pixels = bitmap.pixel_size();
        let (width, height) = (f64::from(pixels.width), f64::from(pixels.height));
        // A picture that is smaller than its frame has insets below zero: those stay.
        let crop = fill.crop;
        let cut = |side: i32| if options.deletes_cropped { f64::from(side.max(0)) / WHOLE } else { 0.0 };
        let source = Rect::new(
            width * cut(crop.left),
            height * cut(crop.top),
            (width * (1.0 - cut(crop.left) - cut(crop.right))).max(1.0),
            (height * (1.0 - cut(crop.top) - cut(crop.bottom))).max(1.0),
        );
        // How many of the pixels there are for an inch of the slide.
        let seen = |one: i32, two: i32| (1.0 - f64::from(one + two) / WHOLE).max(0.001);
        let size = laid.size();
        let density = (width * seen(crop.left, crop.right) / (size.width / 96.0).max(0.01))
            .min(height * seen(crop.top, crop.bottom) / (size.height / 96.0).max(0.01));
        let scale = options.resolution.map_or(1.0, |enough| (f64::from(enough) / density).min(1.0));
        let is_cut = source.width < width - 0.5 || source.height < height - 0.5;
        if scale > 0.95 && !is_cut {
            return None;
        }
        let scale = if scale > 0.95 { 1.0 } else { scale };
        let size = Size::new((source.width * scale).round().max(1.0), (source.height * scale).round().max(1.0));
        let mut scene = Scene::new();
        scene.image(&bitmap, source, Rect::from_size(size));
        let is_photo = content_type == ct::JPEG;
        let format = if is_photo {
            BitmapEncoderOptions::Jpeg(JpegBitmapEncoderOptions { quality: QUALITY })
        } else {
            BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default())
        };
        let mut file = Vec::new();
        renderer.bitmap_of(&scene, size, 1.0).save(&mut file, &format).ok()?;
        if file.is_empty() || (file.len() >= data.len() && !is_cut) {
            return None;
        }
        let left_over = |side: i32| if options.deletes_cropped { side.min(0) } else { side };
        // The insets below zero are parts of the whole image, which is another one now.
        let part = |side: i32, one: i32, two: i32| match options.deletes_cropped {
            true => (f64::from(left_over(side)) / (1.0 - cut(one) - cut(two)).max(0.001)).round() as i32,
            false => side,
        };
        let crop = RelativeInsets {
            left: part(crop.left, crop.left, crop.right),
            right: part(crop.right, crop.left, crop.right),
            top: part(crop.top, crop.top, crop.bottom),
            bottom: part(crop.bottom, crop.top, crop.bottom),
        };
        Some(Smaller { saved: data.len().saturating_sub(file.len()), data: file.into(), is_photo, crop })
    }

    /// Gives pictures no more pixels than are seen at a resolution. Returns how many bytes that
    /// saves, or `None` when no picture can be smaller.
    pub fn compress_pictures(&mut self, options: CompressOptions) -> Option<usize> {
        let views: Vec<SheetRef> = match options.all {
            true => (0..self.document().slide_count()).map(SheetRef::Slide).collect(),
            false => vec![self.view()],
        };
        let chosen = (!options.all).then(|| self.leaves());
        let mut saved = None;
        self.run("Compress Pictures", None, |editor| {
            for view in views {
                let Some(sheet) = editor.document().sheet(view) else { continue };
                let mut pictures = Vec::new();
                sheet.visit(&mut |shape| {
                    if matches!(shape.content, ShapeContent::Picture(_)) {
                        pictures.push(shape.id);
                    }
                });
                pictures.retain(|id| chosen.as_ref().is_none_or(|chosen| chosen.contains(id)));
                let Some(laid) = editor.laid_at(view).filter(|_| !pictures.is_empty()) else { continue };
                for id in pictures {
                    let smaller = laid.shape(id).and_then(|laid| editor.smaller_picture(laid, options));
                    let Some(smaller) = smaller else { continue };
                    *saved.get_or_insert(0) += smaller.saved;
                    let (extension, content_type) =
                        if smaller.is_photo { ("jpeg", ct::JPEG) } else { ("png", ct::PNG) };
                    let uri = editor.state.document.add_media(smaller.data, extension, content_type);
                    let state = match options.resolution {
                        Some(0..=110) => Some("email"),
                        Some(..=170) => Some("screen"),
                        Some(..=250) => Some("print"),
                        Some(_) => Some("hqprint"),
                        None => None,
                    };
                    editor.state.document.change_sheet(view, |sheet| {
                        let image = sheet.relate(rel::IMAGE, &uri);
                        sheet.change_shape(id, |shape| {
                            let ShapeContent::Picture(fill) = &mut shape.content else { return };
                            let fill = Arc::make_mut(fill);
                            fill.crop = smaller.crop;
                            fill.blip.embed = Some(image);
                            fill.blip.compression = state.map(SmallStr::new).or(fill.blip.compression.take());
                        });
                    });
                }
            }
            editor.touch();
            saved.is_some()
        });
        saved
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{check, editor};
    use super::*;
    use crate::edit::Selection;
    use ferroui_drawingml::transform::EmuRect;

    /// A picture of 800 by 400 pixels with something in it.
    fn large(editor: &Editor) -> Arc<[u8]> {
        let size = Size::new(800.0, 400.0);
        let mut scene = Scene::new();
        let render = editor.renderer().render_interface();
        for index in 0..40 {
            let color = ferroui_drawingml::color::Rgba::from_rgb(index * 0x05_0A03);
            let brush = ferroui_drawingml::drawing::solid_brush(color);
            let bar = Rect::new(f64::from(index) * 20.0, f64::from(index) * 5.0, 20.0, 200.0);
            scene.geometry(&render.create_rectangle_geometry(bar), Some(brush), None);
        }
        let mut file = Vec::new();
        let options = BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default());
        editor.renderer().bitmap_of(&scene, size, 1.0).save(&mut file, &options).unwrap();
        file.into()
    }

    fn pixels(editor: &Editor, id: u32) -> (i32, i32) {
        let sheet = editor.sheet();
        let fill = sheet.shape(id).unwrap().picture_fill().unwrap();
        let uri = sheet.resolve(fill.blip.embed.as_deref().unwrap()).unwrap();
        let data = editor.document().package().part(&uri).unwrap().data().unwrap();
        let image = Image { data, content_type: ct::PNG.into() };
        let content = editor.renderer().images().decode(&image, &**editor.renderer().render_interface()).unwrap();
        let ImageContent::Bitmap(bitmap) = content else { unreachable!() };
        (bitmap.pixel_size().width, bitmap.pixel_size().height)
    }

    #[test]
    fn a_picture_gets_the_pixels_that_are_seen() {
        let mut editor = editor();
        let file = large(&editor);
        let id = editor.insert_picture(&file, "", None).unwrap();
        let options = CompressOptions { all: true, resolution: Some(96), deletes_cropped: true };
        // It has as many pixels as it takes.
        assert_eq!(editor.compress_pictures(options), None);
        // Half of it is cut off, and what is left is an inch high.
        let crop = RelativeInsets { left: 50_000, ..RelativeInsets::ZERO };
        assert!(editor.crop_picture(crop, EmuRect::new(914_400, 914_400, 914_400, 914_400)));
        assert!(editor.compress_pictures(CompressOptions { deletes_cropped: false, ..options }).is_some());
        assert_eq!(pixels(&editor, id), (192, 96));
        assert_eq!(editor.sheet().shape(id).unwrap().picture_fill().unwrap().crop, crop);
        editor.undo();
        assert_eq!(pixels(&editor, id), (800, 400));
        editor.select(Selection::default());
        assert_eq!(editor.compress_pictures(CompressOptions { all: false, ..options }), None);
        editor.select(Selection::shape(id));
        assert!(editor.compress_pictures(CompressOptions { all: false, ..options }).is_some_and(|saved| saved > 0));
        assert_eq!(pixels(&editor, id), (96, 96));
        assert_eq!(editor.sheet().shape(id).unwrap().picture_fill().unwrap().crop, RelativeInsets::ZERO);
        // The large one is not in the file any more.
        let back = check(&editor);
        let media = back.package().parts().iter().filter(|part| part.uri().starts_with("/ppt/media/"));
        assert_eq!(media.count(), 1);
    }
}
