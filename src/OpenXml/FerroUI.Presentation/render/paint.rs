//! Painting: the scene of each shape, and of a sheet.

use super::lay_out::{LaidShape, LaidSheet, PartImages};
use super::{SheetColors, SlideRenderer};
use crate::model::{Background, PlaceholderKind, Shape, ShapeContent, SheetContext};
use crate::transition::{Frame, TransitionKind};
use ferroui_document_text::TextContext;
use ferroui_drawingml::color::{DrawingColor, Rgba};
use ferroui_drawingml::drawing::{
    solid_brush, DrawCommand, DrawTarget, Group, ImmediateTarget, NoImages, Painter, Scene, ShapeInput,
};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::geometry::{build_geometry, ShapeGeometry};
use ferroui_drawingml::line::Line;
use ferroui_drawingml::picture::PictureFill;
use ferroui_drawingml::properties::{Appearance, Geometry, Styled};
use ferroui_geometry::{Matrix, PixelSize, Rect, Size, Vector};
use ferroui_openxml::Package;
use ferroui_rendering_contracts::media::imaging::{Bitmap, BitmapInterpolationMode};
use ferroui_rendering_contracts::media::{Color, RenderOptions as MediaOptions};
use ferroui_rendering_contracts::platform::IDrawingContextImpl;
use std::rc::Rc;
use std::sync::Arc;

/// A graphic in a frame, to be drawn from 0, 0 to its size.
pub struct GraphicInput<'a> {
    pub painter: Painter<'a>,
    pub text: &'a TextContext,
    pub package: &'a Package,
    /// The part the relationship of the graphic leads to, such as the one of a chart.
    pub part: Option<String>,
    pub shape: &'a Shape,
    pub context: &'a SheetContext,
    pub size: Size,
}

/// Draws graphics that this crate does not know, or draws charts in another way.
pub trait GraphicRenderer {
    /// The scene of a graphic; `None` when this renderer is not for it.
    fn draw(&self, input: &GraphicInput<'_>) -> Option<Scene>;
}

impl LaidSheet {
    /// The slide in a shape of a page of notes that is the place for it, in the shape's coordinates.
    fn slide_image_in(&self, laid: &LaidShape) -> Option<Scene> {
        let (slide, size) = self.slide_image.as_ref()?;
        let is_place = laid.shape.placeholder.as_ref().is_some_and(|place| place.kind == PlaceholderKind::SlideImage);
        if !is_place || size.width <= 0.0 || size.height <= 0.0 {
            return None;
        }
        let mut scene = Scene::new();
        let own = laid.size();
        let scale = Matrix::create_scale(own.width / size.width, own.height / size.height);
        scene.transformed(slide, scale);
        Some(scene)
    }
}

impl SlideRenderer {
    pub(super) fn painter<'a>(&'a self, context: &'a SheetContext, images: &'a PartImages) -> Painter<'a> {
        Painter { render: &*self.render, images: &self.images, source: images, context: context.theme_context() }
    }

    pub(super) fn background(&self, context: &SheetContext, size: Size, colors: SheetColors) -> Scene {
        if colors != SheetColors::Own {
            let mut paper = Scene::new();
            let white = solid_brush(Rgba { red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0 });
            paper.geometry(&self.render.create_rectangle_geometry(Rect::from_size(size)), Some(white), None);
            return paper;
        }
        let Some(fill) = context.background() else { return Scene::new() };
        let sheets = [Some(&context.sheet), context.layout.as_ref(), context.master.as_ref()];
        let sheet = sheets.into_iter().flatten().find(|sheet| sheet.background.is_some());
        let images = match sheet {
            Some(sheet) if matches!(sheet.background, Some(Background::Own { .. })) => {
                PartImages::of_sheet(&context.package, sheet)
            }
            _ => PartImages {
                package: Arc::clone(&context.package),
                uri: Arc::clone(&context.theme_uri),
                relationships: Arc::new(context.package.rels(&context.theme_uri).clone()),
            },
        };
        self.painter(context, &images).shape(&ShapeInput {
            size,
            geometry: &Geometry::rectangle().evaluate(size),
            appearance: &Appearance { fill: Some(fill), ..Appearance::default() },
            content: None,
            transform: Matrix::IDENTITY,
        })
    }

    /// What is drawn for a shape, in its own coordinates. It is made once.
    pub fn scene(&self, laid: &LaidShape) -> Rc<Scene> {
        let make = || {
            if !laid.is_toned() {
                return self.draw_shape(laid, None);
            }
            let mut scene = self.toned_body(laid);
            if laid.text.as_ref().is_some_and(|text| !text.is_prompt) {
                scene.append(&self.text_scene(laid, None));
            }
            scene
        };
        Rc::clone(laid.scene.get_or_init(|| Rc::new(make())))
    }

    /// The scene of a shape without its text, and the one of its text: what an editor draws while
    /// the text changes, and a show that lets paragraphs appear one by one.
    pub fn parts(&self, laid: &LaidShape) -> (Scene, Rc<Scene>) {
        let text = self.text_scene(laid, None);
        let body = if laid.is_toned() { self.toned_body(laid) } else { self.draw_shape(laid, Some(Scene::new())) };
        (body, Rc::new(text))
    }

    /// The text of a shape in the coordinates of the shape. `paragraphs` are the ones to draw.
    pub fn text_scene(&self, laid: &LaidShape, paragraphs: Option<std::ops::Range<usize>>) -> Scene {
        let Some(text) = &laid.text else { return Scene::new() };
        let matrix = text.transform * laid.to_sheet();
        let painter = self.painter(&laid.context, &laid.images);
        let turn = matrix.m12.atan2(matrix.m11);
        let scene = match paragraphs {
            Some(paragraphs) => painter.text_part(&text.layout, turn, paragraphs),
            None => painter.text(&text.layout, turn),
        };
        let scene = if laid.is_toned() { self.toned_text(laid, &scene) } else { scene };
        if text.transform.is_identity() {
            return scene;
        }
        let mut turned = Scene::new();
        turned.transformed(&Rc::new(scene), text.transform);
        turned
    }

    /// The frame of a shape in a look.
    pub(super) fn frame_of(&self, laid: &LaidShape, appearance: &Appearance) -> Scene {
        let images = laid.fill_images.as_deref().unwrap_or(&laid.images);
        let (size, geometry, transform) = (laid.size(), &*laid.geometry, laid.to_sheet());
        self.painter(&laid.context, images).shape(&ShapeInput { size, geometry, appearance, content: None, transform })
    }

    pub(super) fn draw_shape(&self, laid: &LaidShape, text: Option<Scene>) -> Scene {
        let (shape, context) = (&*laid.shape, &*laid.context);
        let painter = self.painter(context, laid.fill_images.as_deref().unwrap_or(&laid.images));
        let transform = laid.to_sheet();
        let input = ShapeInput {
            size: laid.size(),
            geometry: &laid.geometry,
            appearance: &laid.appearance,
            content: None,
            transform,
        };
        match &shape.content {
            ShapeContent::Shape => {
                let text = text.unwrap_or_else(|| {
                    let is_shown = laid.text.as_ref().is_some_and(|text| !text.is_prompt);
                    if is_shown {
                        self.text_scene(laid, None)
                    } else {
                        Scene::new()
                    }
                });
                let content = (!text.is_empty()).then(|| Rc::new(text));
                let mut scene = Scene::new();
                if shape.uses_background {
                    self.background_in(&mut scene, laid);
                    let appearance = Appearance { fill: None, ..Appearance::clone(&laid.appearance) };
                    scene.append(&painter.shape(&ShapeInput { appearance: &appearance, content, ..input }));
                    return scene;
                }
                painter.shape(&ShapeInput { content, ..input })
            }
            ShapeContent::Connector => {
                let appearance = Appearance { fill: None, ..Appearance::clone(&laid.appearance) };
                painter.shape(&ShapeInput { appearance: &appearance, ..input })
            }
            ShapeContent::Picture(picture) => self.picture(laid, picture, &laid.geometry, &laid.appearance),
            ShapeContent::Object { picture: Some(picture), .. } => {
                let Some(fill) = picture.picture_fill().cloned() else { return Scene::new() };
                let appearance = context.appearance(picture, None);
                self.picture(laid, &fill, &Geometry::rectangle().evaluate(laid.size()), &appearance)
            }
            ShapeContent::Group(_) | ShapeContent::Diagram(_) => {
                let mut content = Scene::new();
                for child in laid.children.iter().filter(|child| !child.is_left_out) {
                    content.transformed(&self.scene(child), child.matrix);
                }
                // A group has no outline of its own, so its effects are those of its shapes.
                let mut appearance = Appearance { effects: laid.appearance.effects.clone(), ..Appearance::default() };
                if matches!(shape.content, ShapeContent::Diagram(_)) {
                    (appearance.fill, appearance.line) = (laid.appearance.fill.clone(), laid.appearance.line.clone());
                }
                let content = Some(Rc::new(content));
                painter.shape(&ShapeInput { appearance: &appearance, content, ..input })
            }
            ShapeContent::Table(_) => match &laid.table {
                Some(table) => painter.table(table, transform.m12.atan2(transform.m11)),
                None => Scene::new(),
            },
            ShapeContent::Chart { relationship, .. } => {
                let input = self.graphic_input(laid, context.sheet.resolve(relationship));
                let other = self.graphics.iter().find_map(|renderer| renderer.draw(&input));
                other.or_else(|| Some(self.chart(laid)?.drawing.scene())).unwrap_or_else(|| self.unavailable(laid))
            }
            ShapeContent::Graphic { .. } | ShapeContent::Object { picture: None, .. } => {
                let input = self.graphic_input(laid, None);
                let scene = self.graphics.iter().find_map(|renderer| renderer.draw(&input));
                scene.unwrap_or_else(|| self.unavailable(laid))
            }
            ShapeContent::Other(_) => Scene::new(),
        }
    }

    fn graphic_input<'a>(&'a self, laid: &'a LaidShape, part: Option<String>) -> GraphicInput<'a> {
        GraphicInput {
            painter: self.painter(&laid.context, &laid.images),
            text: &self.text,
            package: &laid.context.package,
            part,
            shape: &laid.shape,
            context: &laid.context,
            size: laid.size(),
        }
    }

    fn picture(
        &self,
        laid: &LaidShape,
        picture: &PictureFill,
        geometry: &ShapeGeometry,
        appearance: &Appearance,
    ) -> Scene {
        let painter = self.painter(&laid.context, &laid.images);
        if painter.picture(&picture.blip).is_none() {
            return self.unavailable(laid);
        }
        let input = ShapeInput { size: laid.size(), geometry, appearance, content: None, transform: laid.to_sheet() };
        let mut scene = Scene::new();
        // A picture with transparent parts can have a fill behind it.
        if appearance.fill.as_ref().is_some_and(|fill| fill.value != Fill::None) {
            let behind = Appearance { fill: appearance.fill.clone(), ..Appearance::default() };
            let source = laid.fill_images.as_deref().unwrap_or(&laid.images);
            let painter = self.painter(&laid.context, source);
            scene.append(&painter.shape(&ShapeInput { appearance: &behind, ..input.clone() }));
        }
        let fill = Styled { value: Fill::Picture(Box::new(PictureFill::clone(picture))), placeholder: None };
        let appearance = Appearance { fill: Some(fill), ..appearance.clone() };
        scene.append(&painter.shape(&ShapeInput { appearance: &appearance, ..input }));
        scene
    }

    /// A sign in the place of a picture that is missing or that nothing here can read.
    fn unavailable(&self, laid: &LaidShape) -> Scene {
        let painter = self.painter(&laid.context, &laid.images);
        let gray = Styled {
            value: Line {
                width: Some(9_525),
                fill: Some(Fill::Solid(DrawingColor::rgb(0xA6_A6A6))),
                ..Line::default()
            },
            placeholder: None,
        };
        let size = laid.size();
        let frame = Appearance { line: Some(gray.clone()), ..Appearance::default() };
        let input = ShapeInput {
            size,
            geometry: &Geometry::rectangle().evaluate(size),
            appearance: &frame,
            content: None,
            transform: laid.to_sheet(),
        };
        let mut scene = painter.shape(&input);
        let side = (size.width.min(size.height) / 2.0).min(32.0);
        let fill = Some(Styled { value: Fill::Solid(DrawingColor::rgb(0xC0_5050)), placeholder: None });
        let cross = ShapeInput {
            size: Size::new(side, side),
            geometry: &Geometry::of_name("mathMultiply").evaluate(Size::new(side, side)),
            appearance: &Appearance { fill, ..Appearance::default() },
            ..input
        };
        let place = Matrix::create_translation((size.width - side) / 2.0, (size.height - side) / 2.0);
        scene.transformed(&Rc::new(painter.shape(&cross)), place);
        scene
    }

    /// The part of the background behind a shape that is filled with it.
    fn background_in(&self, scene: &mut Scene, laid: &LaidShape) {
        let Some(back) = laid.to_sheet().try_invert() else { return };
        let filled = laid.geometry.paths.iter().filter(|path| path.fill != ferroui_drawingml::geometry::PathFill::None);
        let clip = build_geometry(&*self.render, filled, true);
        let mut content = Scene::new();
        content.transformed(&laid.background, back);
        scene.group(Group { clip: Some(clip), content: Rc::new(content), ..Group::default() });
    }

    /// Draws a sheet, from 0, 0 to its size.
    pub fn draw(&self, sheet: &LaidSheet, target: &mut dyn DrawTarget) {
        self.draw_behind(sheet, target);
        self.draw_shapes(sheet, 0..sheet.shapes.len(), target);
    }

    /// Draws what is behind the shapes of a sheet: its background and what the master and the
    /// layout show.
    pub fn draw_behind(&self, sheet: &LaidSheet, target: &mut dyn DrawTarget) {
        sheet.background.draw(target);
        sheet.behind.iter().flat_map(|shapes| shapes.iter()).for_each(|laid| self.draw_laid(laid, target));
    }

    /// Draws some of the shapes of a sheet.
    pub fn draw_shapes(&self, sheet: &LaidSheet, shapes: std::ops::Range<usize>, target: &mut dyn DrawTarget) {
        for laid in &sheet.shapes[shapes] {
            if let Some(slide) = sheet.slide_image_in(laid) {
                target.push_transform(laid.to_sheet());
                slide.draw(target);
                target.pop();
            }
            self.draw_laid(laid, target);
        }
    }

    /// Draws a sheet as it is in a show, without what empty placeholders are for.
    pub fn draw_final(&self, sheet: &LaidSheet, target: &mut dyn DrawTarget) {
        self.draw_behind(sheet, target);
        for index in 0..sheet.shapes.len() {
            if !sheet.shapes[index].is_left_out {
                self.draw_shapes(sheet, index..index + 1, target);
            }
        }
    }

    /// Draws a shape where it is on its sheet. A shape that is left out of a show is not drawn.
    pub fn draw_laid(&self, laid: &LaidShape, target: &mut dyn DrawTarget) {
        let is_prompt = laid.text.as_ref().is_some_and(|text| text.is_prompt);
        if laid.is_left_out && !is_prompt {
            return;
        }
        target.push_transform(laid.to_sheet());
        if is_prompt {
            self.parts(laid).1.draw(target);
        } else {
            self.scene(laid).draw(target);
        }
        target.pop();
    }

    /// Draws a sheet into a context of the render backend.
    pub fn draw_to(&self, sheet: &LaidSheet, context: &mut dyn IDrawingContextImpl) {
        self.draw(sheet, &mut ImmediateTarget::new(context));
    }

    /// The painter of a theme without pictures, for what an editor draws itself.
    pub fn plain_painter<'a>(&'a self, context: &'a SheetContext) -> Painter<'a> {
        Painter { render: &*self.render, images: &self.images, source: &NoImages, context: context.theme_context() }
    }

    /// What is behind the shapes of a sheet, and the shapes, as two scenes.
    pub fn frame(&self, sheet: &LaidSheet) -> Frame {
        let mut content = Scene::new();
        for laid in sheet.behind.iter().flat_map(|shapes| shapes.iter()).chain(&sheet.shapes) {
            if let Some(slide) = sheet.slide_image_in(laid) {
                content.transformed(&Rc::new(slide), laid.to_sheet());
            }
            if !laid.is_left_out {
                content.transformed(&self.scene(laid), laid.to_sheet());
            }
        }
        Frame::new(Rc::clone(&sheet.background), Rc::new(content))
    }

    /// Shows a slide where a page of notes has the place for it.
    pub fn with_slide_image(&self, page: LaidSheet, slide: &LaidSheet) -> LaidSheet {
        let mut scene = Scene::new();
        scene.group(Group {
            clip: Some(self.render.create_rectangle_geometry(Rect::from_size(slide.size))),
            content: self.frame(slide).whole,
            ..Group::default()
        });
        LaidSheet { slide_image: Some((Rc::new(scene), slide.size)), ..page }
    }

    /// A scene drawn into a bitmap of `scale` pixels for each unit.
    pub(crate) fn bitmap_of(&self, scene: &Scene, size: Size, scale: f64) -> Bitmap {
        // What is a whole number but for the last digits gets no pixel more.
        let pixels = |length: f64| (length * scale - 1e-3).ceil().clamp(1.0, 8_192.0) as i32;
        let pixel_size = PixelSize::new(pixels(size.width), pixels(size.height));
        let target = self.render.create_render_target_bitmap(pixel_size, Vector::new(96.0, 96.0));
        let mut context = target.create_drawing_context();
        context.clear(Color::from_argb(0, 0, 0, 0));
        context.set_transform(Matrix::create_scale(
            f64::from(pixel_size.width) / size.width,
            f64::from(pixel_size.height) / size.height,
        ));
        let smooth = BitmapInterpolationMode::MediumQuality;
        context.push_render_options(MediaOptions { bitmap_interpolation_mode: smooth, ..MediaOptions::default() });
        scene.draw_to(&mut *context);
        context.pop_render_options();
        // The bitmap has its pixels only when the context is finished.
        context.dispose();
        Bitmap::from_impl(target)
    }

    /// A scene drawn into a bitmap of `scale` pixels for each unit, as a scene: for what is drawn
    /// many times in one frame.
    pub fn flatten(&self, scene: &Scene, size: Size, scale: f64) -> Rc<Scene> {
        let bitmap = self.bitmap_of(scene, size, scale);
        let pixels = bitmap.pixel_size();
        let source = Rect::new(0.0, 0.0, f64::from(pixels.width), f64::from(pixels.height));
        let mut flat = Scene::new();
        flat.image(&Rc::new(bitmap), source, Rect::from_size(size));
        Rc::new(flat)
    }

    /// A slide as pictures of `scale` pixels for each unit, for a transition.
    pub fn flatten_frame(&self, frame: &Frame, kind: TransitionKind, size: Size, scale: f64) -> Frame {
        if !kind.moves_content() {
            return Frame { whole: self.flatten(&frame.whole, size, scale), ..frame.clone() };
        }
        // A background of one color is drawn faster than a picture of it.
        let background = match frame.background.commands() {
            [] | [DrawCommand::Geometry { .. }] => Rc::clone(&frame.background),
            _ => self.flatten(&frame.background, size, scale),
        };
        Frame::new(background, self.flatten(&frame.content, size, scale))
    }
}
