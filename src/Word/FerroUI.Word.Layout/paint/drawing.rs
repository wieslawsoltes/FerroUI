//! Pictures, shapes, groups and text boxes.

use super::ink::Ground;
use super::{DocumentChart, Sheet};
use crate::context::Rgb;
use crate::flow::Content;
use crate::units::emu;
use ferroui_drawingml::color::{ColorMap, Rgba, SchemeSlot};
use ferroui_drawingml::drawing::{Scene, ShapeInput};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::picture::PictureFill;
use ferroui_drawingml::properties::{Appearance, Geometry, ShapeProperties, ShapeStyle, Styled};
use ferroui_drawingml::text::{Autofit, BodyProperties, TextAnchor, VerticalText};
use ferroui_drawingml::theme::Theme as DrawingTheme;
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_geometry::{Matrix, Rect, Size};
use ferroui_openxml::{Element, Ns};
use ferroui_word_model::docx::drawing_content;
use ferroui_word_model::*;
use rustc_hash::FxHashMap;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// The drawings that were painted, by the address of their object.
pub(crate) type Drawings = RefCell<FxHashMap<usize, DrawingScene>>;

pub(crate) struct DrawingScene {
    /// Keeps the address from being used again.
    _object: Arc<Object>,
    size: (f64, f64),
    ground: Ground,
    theme: usize,
    marks: bool,
    stories: Vec<Option<Arc<Story>>>,
    scene: Rc<Scene>,
    pub boxes: Rc<Vec<BoxAt>>,
    pub chart: Option<Rc<DocumentChart>>,
}

/// The text of a shape at its place in the drawing.
#[derive(Clone)]
pub(crate) struct BoxAt {
    pub story: StoryId,
    /// From the corner of the text to the corner of the drawing.
    pub matrix: Matrix,
    /// The room of the lines.
    pub width: f64,
    /// The room of the text on the shape, with its margins, before the shape is turned.
    pub area: Rect,
    /// From the corner of the shape to the corner of the drawing.
    pub shape: Matrix,
}

/// The theme of a document for its drawings, and what its names of colors stand for.
pub fn document_theme(document: &Document) -> (DrawingTheme, ColorMap) {
    (read_theme(&document.theme), color_map(&document.settings))
}

pub(crate) fn read_theme(theme: &Theme) -> DrawingTheme {
    match &*theme.element.local {
        "" => DrawingTheme::office(),
        _ => DrawingTheme::read(theme.element.clone()),
    }
}

/// The names of the scheme as the settings of a document map them.
pub(crate) fn color_map(settings: &Settings) -> ColorMap {
    let slot = |color: ThemeColor, usual: SchemeSlot| match settings.color_mapping(color) {
        "dark1" => SchemeSlot::Dark1,
        "light1" => SchemeSlot::Light1,
        "dark2" => SchemeSlot::Dark2,
        "light2" => SchemeSlot::Light2,
        name => SchemeSlot::from_name(name).unwrap_or(usual),
    };
    let usual = ColorMap::default();
    ColorMap {
        background1: slot(ThemeColor::Background1, usual.background1),
        text1: slot(ThemeColor::Text1, usual.text1),
        background2: slot(ThemeColor::Background2, usual.background2),
        text2: slot(ThemeColor::Text2, usual.text2),
        others: usual.others,
    }
}

/// How a shape is turned and how large it is, without its place.
fn placed(own: Option<Transform2D>, size: (f64, f64)) -> Transform2D {
    let bounds = EmuRect::from_pixels(Rect::new(0.0, 0.0, size.0, size.1));
    Transform2D {
        bounds,
        ..own.unwrap_or_default()
    }
}

impl crate::page::Layout {
    /// The text boxes of a drawing on a page, where they were painted or will be.
    pub(crate) fn boxes(
        &self,
        page: usize,
        painter: &super::PagePainter,
        object: &Arc<Object>,
        size: (f64, f64),
    ) -> Rc<Vec<BoxAt>> {
        // The drawing is taken as it was painted.
        let (ground, marks) = painter
            .drawings
            .borrow()
            .get(&(Arc::as_ptr(object) as usize))
            .map(|known| (known.ground, known.marks))
            .unwrap_or_default();
        let options = super::PaintOptions {
            marks,
            ..super::PaintOptions::default()
        };
        self.sheet(page, painter, options)
            .boxes_of(object, size, ground)
    }
}

impl super::PagePainter {
    /// The chart in a drawing as it was painted the last time.
    pub fn chart(&self, object: &Arc<Object>) -> Option<Rc<DocumentChart>> {
        let drawings = self.drawings.borrow();
        drawings.get(&(Arc::as_ptr(object) as usize))?.chart.clone()
    }
}

impl Sheet<'_> {
    /// Draws a drawing with its corner at a place.
    pub fn drawing(
        &self,
        scene: &mut Scene,
        object: &Arc<Object>,
        at: (f64, f64),
        size: (f64, f64),
        ground: Ground,
    ) {
        let Object::Drawing(drawing) = &**object else {
            return;
        };
        let stories = || {
            drawing
                .stories
                .iter()
                .map(|story| self.context.document.story(*story).cloned())
        };
        let same = |known: &DrawingScene| {
            let same_stories =
                known
                    .stories
                    .iter()
                    .zip(stories())
                    .all(|(one, other)| match (one, &other) {
                        (Some(one), Some(other)) => Arc::ptr_eq(one, other),
                        (None, None) => true,
                        _ => false,
                    });
            known.size == size
                && same_stories
                && known.marks == self.options.marks
                && known.ground == ground
                && known.theme == Rc::as_ptr(&self.theme) as usize
        };
        let key = Arc::as_ptr(object) as usize;
        let known = self
            .painter
            .drawings
            .borrow()
            .get(&key)
            .filter(|known| same(known))
            .map(|known| known.scene.clone());
        let drawn = known.unwrap_or_else(|| {
            let around = (self.boxes.take(), self.chart.take());
            let made = Rc::new(self.draw(drawing, size, ground));
            let boxes = Rc::new(self.boxes.replace(around.0));
            let chart = self.chart.replace(around.1);
            let mut drawings = self.painter.drawings.borrow_mut();
            if drawings.len() > 2_000 {
                drawings.clear();
            }
            drawings.insert(
                key,
                DrawingScene {
                    _object: object.clone(),
                    size,
                    ground,
                    theme: Rc::as_ptr(&self.theme) as usize,
                    marks: self.options.marks,
                    stories: stories().collect(),
                    scene: made.clone(),
                    boxes,
                    chart,
                },
            );
            made
        });
        scene.transformed(&drawn, Matrix::create_translation(at.0, at.1));
    }

    /// The text boxes of a drawing of a size.
    fn boxes_of(&self, object: &Arc<Object>, size: (f64, f64), ground: Ground) -> Rc<Vec<BoxAt>> {
        self.drawing(&mut Scene::new(), object, (0.0, 0.0), size, ground);
        let drawings = self.painter.drawings.borrow();
        let known = drawings.get(&(Arc::as_ptr(object) as usize));
        known.map(|known| known.boxes.clone()).unwrap_or_default()
    }

    fn draw(&self, drawing: &Drawing, size: (f64, f64), ground: Ground) -> Scene {
        let mut scene = Scene::new();
        let Some(content) = drawing_content(&drawing.element) else {
            return scene;
        };
        if &*content.local != "drawing" {
            self.vml(&mut scene, content, size, ground);
            return scene;
        }
        let data = content
            .elements()
            .next()
            .and_then(|place| place.child(Ns::A, "graphic"))
            .and_then(|graphic| graphic.child(Ns::A, "graphicData"));
        let Some(data) = data else { return scene };
        for item in data.elements() {
            self.graphic(&mut scene, item, None, size, None);
        }
        scene
    }

    /// Draws a shape, a picture or a group. In a group `outer` is the transform of the group.
    fn graphic(
        &self,
        scene: &mut Scene,
        item: &Element,
        outer: Option<&Transform2D>,
        size: (f64, f64),
        group_fill: Option<&Styled<Fill>>,
    ) {
        let props = |local: &str| item.child_local(local);
        let own = |element: Option<&Element>| {
            element
                .and_then(|element| element.child(Ns::A, "xfrm"))
                .map(Transform2D::read)
        };
        let place = |own: Option<Transform2D>| match outer {
            Some(group) => own.unwrap_or_default().out_of_group(group),
            None => placed(own, size),
        };
        match &*item.local {
            "pic" => {
                let element = props("spPr");
                let transform = place(own(element));
                let properties = element.map(ShapeProperties::read).unwrap_or_default();
                let fill = item.child_local("blipFill").map(PictureFill::read);
                self.shape(scene, &properties, None, fill, &transform, group_fill, None);
            }
            "wsp" | "sp" | "cxnSp" => {
                let element = props("spPr");
                let transform = place(own(element));
                let properties = element.map(ShapeProperties::read).unwrap_or_default();
                let style = props("style").map(ShapeStyle::read);
                let text = props("txbx").and_then(|text| {
                    let story = text
                        .path(crate::paint::W, &["txbxContent"])?
                        .elements()
                        .find_map(element_story)?;
                    let body = props("bodyPr")
                        .map(BodyProperties::read)
                        .unwrap_or_default();
                    Some((story, body))
                });
                self.shape(
                    scene,
                    &properties,
                    style.as_ref(),
                    None,
                    &transform,
                    group_fill,
                    text,
                );
            }
            "wgp" | "grpSp" | "lockedCanvas" => {
                let element = props("grpSpPr");
                let mut transform = place(own(element));
                if transform
                    .children
                    .is_none_or(|children| children.width == 0 || children.height == 0)
                {
                    transform.children = Some(EmuRect {
                        x: 0,
                        y: 0,
                        ..transform.bounds
                    });
                }
                let properties = element.map(ShapeProperties::read).unwrap_or_default();
                let fill = match &properties.fill {
                    Some(Fill::Group) | None => group_fill.cloned(),
                    Some(fill) => Some(Styled {
                        value: fill.clone(),
                        placeholder: None,
                    }),
                };
                for child in item.elements() {
                    self.graphic(scene, child, Some(&transform), size, fill.as_ref());
                }
            }
            "wpc" => {
                let background = ShapeProperties {
                    fill: props("bg").and_then(Fill::find),
                    line: props("whole")
                        .and_then(|whole| whole.child(Ns::A, "ln"))
                        .map(|line| Arc::new(ferroui_drawingml::line::Line::read(line))),
                    ..ShapeProperties::default()
                };
                self.shape(
                    scene,
                    &background,
                    None,
                    None,
                    &placed(None, size),
                    None,
                    None,
                );
                let bounds = EmuRect::from_pixels(Rect::new(0.0, 0.0, size.0, size.1));
                let canvas = Transform2D {
                    children: Some(bounds),
                    ..Transform2D::new(bounds)
                };
                for child in item
                    .elements()
                    .filter(|child| !matches!(&*child.local, "bg" | "whole" | "extLst"))
                {
                    self.graphic(scene, child, Some(&canvas), size, None);
                }
            }
            "chart" if matches!(item.ns, Ns::C | Ns::CX) => {
                let (size, matrix) = match outer {
                    Some(frame) => (frame.size(), frame.matrix()),
                    None => (Size::new(size.0, size.1), Matrix::IDENTITY),
                };
                self.chart(scene, item, size, matrix);
            }
            "relIds" => {
                let bounds = EmuRect::from_pixels(Rect::new(0.0, 0.0, size.0, size.1));
                let frame = outer.copied().unwrap_or(Transform2D::new(bounds));
                self.diagram(scene, item, &frame);
            }
            // A chart or a diagram in a group.
            "graphicFrame" => {
                let own = props("xfrm").map(Transform2D::read);
                let frame = Transform2D {
                    children: None,
                    ..place(own)
                };
                let data = item
                    .child(Ns::A, "graphic")
                    .and_then(|graphic| graphic.child(Ns::A, "graphicData"));
                for child in data.into_iter().flat_map(Element::elements) {
                    self.graphic(scene, child, Some(&frame), size, None);
                }
            }
            "contentPart" if item.ns == Ns::W14 => {
                let own = props("xfrm").map(Transform2D::read);
                let frame = Transform2D {
                    children: None,
                    ..place(own)
                };
                self.content_part(scene, item, &frame);
            }
            "AlternateContent" => {
                let chosen = ferroui_openxml::compatibility::select(item, |ns| ns != Ns::NONE);
                for child in chosen.into_iter().flat_map(Element::elements) {
                    self.graphic(scene, child, outer, size, group_fill);
                }
            }
            _ => {}
        }
    }

    /// Draws one shape with its text.
    #[allow(clippy::too_many_arguments)] // What a shape says, and what it is in.
    fn shape(
        &self,
        scene: &mut Scene,
        properties: &ShapeProperties,
        style: Option<&ShapeStyle>,
        picture: Option<PictureFill>,
        transform: &Transform2D,
        group_fill: Option<&Styled<Fill>>,
        text: Option<(StoryId, BodyProperties)>,
    ) {
        let size = transform.size();
        let rectangle;
        let geometry = match &properties.geometry {
            Some(geometry) => geometry,
            None => {
                rectangle = Geometry::rectangle();
                &rectangle
            }
        };
        let geometry = geometry.evaluate(size);
        let matrix = transform.matrix();
        self.with_shapes(|painter, _| {
            let mut appearance =
                Appearance::resolve(&[properties], style, group_fill, painter.context);
            if let Some(picture) = picture {
                if appearance
                    .fill
                    .as_ref()
                    .is_some_and(|fill| fill.value != Fill::None)
                {
                    // The colour behind the transparent parts of a picture.
                    let below = Appearance {
                        fill: appearance.fill.take(),
                        ..Appearance::default()
                    };
                    let input = ShapeInput {
                        size,
                        geometry: &geometry,
                        appearance: &below,
                        content: None,
                        transform: matrix,
                    };
                    scene.transformed(&Rc::new(painter.shape(&input)), matrix);
                }
                appearance.fill = Some(Styled {
                    value: Fill::from(picture),
                    placeholder: None,
                });
            }
            let ground = self.shape_ground(&appearance, style, painter.context);
            let flipped = transform.flips_horizontally || transform.flips_vertically;
            // Text is never mirrored.
            let upright = Transform2D {
                flips_horizontally: false,
                flips_vertically: false,
                ..*transform
            };
            let content = text.and_then(|(story, body)| {
                let area = geometry.text_rectangle;
                self.text_box(story, &body, area, ground, upright.matrix())
            });
            let input = ShapeInput {
                size,
                geometry: &geometry,
                appearance: &appearance,
                content: content.clone().filter(|_| !flipped),
                transform: matrix,
            };
            scene.transformed(&Rc::new(painter.shape(&input)), matrix);
            if let Some(content) = content.filter(|_| flipped) {
                scene.transformed(&content, upright.matrix());
            }
        });
    }

    /// The colour behind the text of a shape, and the one its style gives to the text.
    fn shape_ground(
        &self,
        appearance: &Appearance,
        style: Option<&ShapeStyle>,
        context: ferroui_drawingml::properties::ThemeContext<'_>,
    ) -> Ground {
        let bytes = |color: Rgba| -> Rgb {
            let color = color.to_color();
            [color.r, color.g, color.b]
        };
        let color = appearance.fill.as_ref().and_then(|fill| match &fill.value {
            Fill::Solid(color) => Some(bytes(color.resolve(&context.colors(fill.placeholder)))),
            _ => None,
        });
        let text = style
            .and_then(|style| style.font_color.as_ref())
            .map(|color| bytes(context.resolve(color)));
        Ground {
            color,
            text: text.filter(|text| *text != [0, 0, 0]),
        }
    }

    /// The text of a shape in a part of it. `place` leads from the shape to the drawing.
    pub(super) fn text_box(
        &self,
        story: StoryId,
        body: &BodyProperties,
        area: Rect,
        ground: Ground,
        place: Matrix,
    ) -> Option<Rc<Scene>> {
        let (side, level) = BodyProperties::INSETS;
        let inset = |value: Option<i64>, usual: i64| emu(value.unwrap_or(usual));
        let left = area.x + inset(body.left, side);
        let top = area.y + inset(body.top, level);
        let width = (area.width - inset(body.left, side) - inset(body.right, side)).max(1.0);
        let height = (area.height - inset(body.top, level) - inset(body.bottom, level)).max(1.0);
        let turned = match body.vertical.unwrap_or(VerticalText::Horizontal) {
            VerticalText::Horizontal => None,
            VerticalText::Rotated270 => Some(false),
            _ => Some(true),
        };
        let (line, room) = if turned.is_some() {
            (height, width)
        } else {
            (width, height)
        };
        let content: Rc<Content> = self.context.story(story, None).content(self.context, line);
        let free = room - content.height;
        let shift = match body.anchor.unwrap_or(TextAnchor::Top) {
            TextAnchor::Center => free / 2.0,
            TextAnchor::Bottom => free,
            _ => 0.0,
        };
        // Text that is too high starts at the top, and is cut at the bottom.
        let shift = shift.max(0.0);
        let turn = match turned {
            None => Matrix::create_translation(left, top + shift),
            Some(true) => Matrix::new(0.0, 1.0, -1.0, 0.0, left + width - shift, top),
            Some(false) => Matrix::new(0.0, -1.0, 1.0, 0.0, left + shift, top + height),
        };
        self.boxes.borrow_mut().push(BoxAt {
            story,
            matrix: turn * place,
            width: line,
            area,
            shape: place,
        });
        let mut scene = Scene::new();
        let stands = matches!(
            body.vertical,
            Some(VerticalText::EastAsian | VerticalText::Mongolian)
        );
        let outer = self.upright.replace(stands);
        match turned {
            None => self.story(&mut scene, story, (left, top + shift), line, ground),
            Some(_) => {
                let mut text = Scene::new();
                self.story(&mut text, story, (0.0, 0.0), line, ground);
                scene.transformed(&Rc::new(text), turn);
            }
        }
        self.upright.set(outer);
        if free < -1.0 && body.autofit != Some(Autofit::Shape) {
            let mut clipped = Scene::new();
            let rect = Rect::new(area.x, area.y, area.width, area.height);
            super::text::clipped(
                &mut clipped,
                scene,
                self.ink.render.create_rectangle_geometry(rect),
            );
            scene = clipped;
        }
        (!scene.is_empty()).then(|| Rc::new(scene))
    }

    /// The picture of a bullet.
    pub fn picture_bullet(&self, scene: &mut Scene, element: &Element, rect: Rect) -> bool {
        let mut found = None;
        element.visit(&mut |element| {
            if matches!(&*element.local, "imagedata" | "blip") && found.is_none() {
                found = element
                    .attributes
                    .iter()
                    .find(|attribute| matches!(&*attribute.local, "id" | "embed"));
            }
        });
        let Some(id) = found.map(|attribute| attribute.value.clone()) else {
            return false;
        };
        self.image(scene, &id, rect)
    }

    /// An image over a rectangle; returns whether it could be read.
    pub fn image(&self, scene: &mut Scene, id: &str, rect: Rect) -> bool {
        use ferroui_drawingml::drawing::ImageContent;
        self.with_shapes(|painter, source| {
            let image = ferroui_drawingml::drawing::ImageSource::image(source, id);
            let Some(content) =
                image.and_then(|image| painter.images.decode(&image, painter.render))
            else {
                return false;
            };
            match content {
                ImageContent::Bitmap(bitmap) => {
                    let size = bitmap.size();
                    scene.image(&bitmap, Rect::new(0.0, 0.0, size.width, size.height), rect);
                }
                ImageContent::Vector(vector, Size { width, height, .. }) => {
                    let matrix = Matrix::create_scale(
                        rect.width / width.max(1e-6),
                        rect.height / height.max(1e-6),
                    ) * Matrix::create_translation(rect.x, rect.y);
                    scene.transformed(&vector, matrix);
                }
            }
            true
        })
    }
}
