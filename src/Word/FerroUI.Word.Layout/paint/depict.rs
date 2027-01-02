//! Drawings alone as pictures, for other formats and programs.

use super::{ink, PagePainter, PaintOptions, Sheet};
use crate::context::{Arrangement, Context, Options};
use crate::page::{Layout, EDGE};
use crate::shape::Live;
use crate::units::{emu, twips};
use ferroui_document_text::TextContext;
use ferroui_drawingml::drawing::{Image, ImageContent, Scene};
use ferroui_geometry::{Matrix, PixelSize, Rect, Vector};
use ferroui_openxml::units::pixels_to_emu;
use ferroui_rendering_contracts::media::imaging::{
    Bitmap, BitmapEncoderOptions, PngBitmapEncoderOptions,
};
use ferroui_rendering_contracts::media::Color;
use ferroui_rendering_contracts::platform::IPlatformRenderInterface;
use ferroui_word_model::files::FileFormat;
use ferroui_word_model::{Depiction, Document, Object};
use std::rc::Rc;
use std::sync::Arc;

/// The pixels for each unit in the pictures of drawings, so that they are sharp in print.
const SCALE: f64 = 2.0;
/// The longest side of a picture in pixels.
const MAX_SIDE: f64 = 4_096.0;
/// How far shadows and glows around a drawing are seen.
const MAX_AROUND: f64 = 200.0;

/// A part of a scene as a bitmap, with `scale` pixels for each unit.
pub fn scene_bitmap(
    scene: &Scene,
    area: Rect,
    scale: f64,
    render: &dyn IPlatformRenderInterface,
) -> Bitmap {
    let scale = scale.min(MAX_SIDE / area.width.max(area.height).max(1.0));
    // What is a whole number but for the last digits gets no pixel more.
    let pixels = |length: f64| (length * scale - 1e-3).ceil().clamp(1.0, MAX_SIDE) as i32;
    let size = PixelSize::new(pixels(area.width), pixels(area.height));
    let target = render.create_render_target_bitmap(size, Vector::new(96.0, 96.0));
    let mut context = target.create_drawing_context();
    context.clear(Color::from_argb(0, 0, 0, 0));
    context.set_transform(
        Matrix::create_translation(-area.x, -area.y)
            * Matrix::create_scale(
                f64::from(size.width) / area.width.max(f64::EPSILON),
                f64::from(size.height) / area.height.max(f64::EPSILON),
            ),
    );
    scene.draw_to(&mut *context);
    // The bitmap has its pixels only when the context is finished.
    context.dispose();
    Bitmap::from_impl(target)
}

/// A bitmap as a PNG file.
pub fn bitmap_png(bitmap: &Bitmap) -> Option<Vec<u8>> {
    let mut data = Vec::new();
    let options = BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default());
    bitmap.save(&mut data, &options).ok()?;
    Some(data)
}

impl PagePainter {
    /// What drawings of a document look like, each with the area that it takes from the corner of
    /// the drawing.
    pub fn drawing_scenes(
        &self,
        text: &Rc<TextContext>,
        document: &Document,
        drawings: &[Arc<Object>],
    ) -> Vec<(Scene, Rect)> {
        if drawings.is_empty() {
            return Vec::new();
        }
        let context = Context::new(Rc::clone(text), document, Options::default());
        let live = Live::default();
        let sheet = Sheet {
            painter: self,
            ink: &self.ink,
            context: &context,
            live: &live,
            options: PaintOptions::default(),
            theme: self.theme(&context),
            changes: Default::default(),
            boxes: Default::default(),
            chart: Default::default(),
            depth: Default::default(),
            upright: Default::default(),
        };
        let draw = |object: &Arc<Object>| {
            let mut scene = Scene::new();
            let Object::Drawing(drawing) = &**object else {
                return (scene, Rect::default());
            };
            let size = (emu(drawing.width), emu(drawing.height));
            let (at, ground) = ((0.0, 0.0), ink::Ground::default());
            sheet.drawing(&mut scene, object, at, size, ground);
            let own = Rect::new(0.0, 0.0, size.0.max(1.0), size.1.max(1.0));
            let seen = scene.bounds().intersect(own.inflate(MAX_AROUND));
            (scene, own.union(seen))
        };
        drawings.iter().map(draw).collect()
    }

    /// The start of the text of a document without the page around it, as in a picture of its
    /// file, with its area. It is as wide as the text on the first page, and no higher.
    pub fn text_scene(
        &self,
        text: &Rc<TextContext>,
        document: &Document,
    ) -> Option<(Rc<Scene>, Rect)> {
        let section = document.section_at(0);
        let (size, margins) = (section.size(), section.page_margins());
        let width = twips(size.width - margins.left - margins.right).max(1.0);
        let most = twips(size.height - margins.top.abs() - margins.bottom.abs()).max(1.0);
        let options = Options {
            arrangement: Arrangement::Web {
                width: width + 2.0 * EDGE,
            },
            ..Options::default()
        };
        let mut layout = Layout::new(Rc::clone(text), document, options);
        layout.ensure_page(0);
        let scene = layout.paint(0, self, PaintOptions::default())?;
        let (_, height) = layout.page_size(0);
        // The last part has room below it.
        let below = if layout.page_count() == 1 { EDGE } else { 0.0 };
        let height = (height - EDGE - below).clamp(1.0, most);
        Some((scene, Rect::new(EDGE, EDGE, width, height)))
    }

    /// A vector image as a PNG file, for programs that do not know its kind.
    pub fn vector_png(&self, data: Arc<[u8]>, content_type: &str) -> Option<Vec<u8>> {
        let image = Image {
            data,
            content_type: content_type.into(),
        };
        let render = &**self.render_interface();
        let ImageContent::Vector(scene, size) = self.images.decode(&image, render)? else {
            return None;
        };
        // Sharp on a page, without files that are larger than all others.
        let scale = (1_600.0 / size.width.max(size.height).max(1.0)).clamp(0.25, 4.0);
        bitmap_png(&scene_bitmap(&scene, Rect::from_size(size), scale, render))
    }

    /// Gives the vector images of a document the pixels that other programs show. It is to be
    /// called before the document is written to a file.
    pub fn complete_vectors(&self, document: &mut Document) {
        let pixels: Vec<(u32, Vec<u8>)> = document
            .vectors_without_pixels()
            .into_iter()
            .filter_map(|index| {
                let (data, content_type) = document.resource_data(index)?;
                Some((index, self.vector_png(data, content_type)?))
            })
            .collect();
        document.set_pixels(&pixels);
    }

    /// Puts pictures in place of the drawings that a file of a kind has no words for. Returns
    /// whether there are some.
    pub fn depict(
        &self,
        text: &Rc<TextContext>,
        document: &mut Document,
        format: FileFormat,
    ) -> bool {
        let drawings = document.drawings_without_words(format);
        let scenes = self.drawing_scenes(text, document, &drawings);
        let pictures = drawings.into_iter().zip(&scenes);
        let pictures: Vec<(Arc<Object>, Depiction)> = pictures
            .filter_map(|(object, (scene, area))| {
                let bitmap = scene_bitmap(scene, *area, SCALE, &**self.render_interface());
                let depiction = Depiction {
                    png: bitmap_png(&bitmap)?,
                    area: [area.x, area.y, area.width, area.height].map(pixels_to_emu),
                };
                Some((object, depiction))
            })
            .collect();
        document.depict(&pictures);
        !pictures.is_empty()
    }
}
