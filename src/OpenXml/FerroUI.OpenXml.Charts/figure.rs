//! Shapes, pictures and groups outside of slides: the ones on a worksheet, and those that are drawn
//! into a chart. They take nothing from a layout, so their own markup and the theme are all there is.

use ferroui_document_text::TextContext;
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::diagram::{read_drawing, DiagramShape};
use ferroui_drawingml::drawing::{Painter, Scene, ShapeInput};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::geometry::ShapeGeometry;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::picture::PictureFill;
use ferroui_drawingml::properties::{Appearance, FontIndex, Geometry, ShapeProperties, ShapeStyle, Styled};
use ferroui_drawingml::text::{
    BodyProperties, CharacterProperties, Field, ListStyle, ParagraphProperties, TextBody, TextFont, TextInput, TextLayout,
};
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_geometry::{Matrix, Point, Rect, Size};
use ferroui_openxml::{Element, SmallStr};
use std::rc::Rc;
use std::sync::Arc;

/// What a [`Figure`] is.
#[derive(Clone, Debug)]
pub enum FigureKind {
    Shape,
    Connector,
    Picture(Box<PictureFill>),
    Group(Vec<Figure>),
    /// The `a:graphicData` of a chart or a diagram.
    Graphic(Arc<Element>),
}

/// `sp`, `cxnSp`, `pic`, `grpSp` or `graphicFrame` of a drawing of a worksheet, a chart or a diagram.
#[derive(Clone, Debug)]
pub struct Figure {
    pub kind: FigureKind,
    /// The number in the drawing; 0 in a diagram.
    pub id: u32,
    pub name: SmallStr,
    pub properties: ShapeProperties,
    pub style: Option<ShapeStyle>,
    pub text: Option<TextBody>,
    /// The place of the text where it is not the one of the shape. It is in the same coordinates.
    pub text_transform: Option<Transform2D>,
    /// The formula of the cell with the text of the shape.
    pub text_link: Option<SmallStr>,
    /// The place in the drawing, or in the group around it.
    pub transform: Transform2D,
    pub is_hidden: bool,
}

impl Figure {
    pub fn read(element: &Element) -> Option<Self> {
        let kind = match &*element.local {
            "sp" => FigureKind::Shape,
            "cxnSp" => FigureKind::Connector,
            "pic" => {
                let fill = element.child_local("blipFill").map(PictureFill::read);
                FigureKind::Picture(Box::new(fill.unwrap_or_else(|| PictureFill::stretched(Default::default()))))
            }
            "grpSp" => FigureKind::Group(element.elements().filter_map(Self::read).collect()),
            "graphicFrame" => {
                let data = element.child_local("graphic").and_then(|graphic| graphic.child_local("graphicData"));
                FigureKind::Graphic(Arc::new(data.cloned().unwrap_or_default()))
            }
            // The choice of newer versions, or what older ones show in its place.
            "AlternateContent" => {
                let choices = element.elements().flat_map(Element::elements);
                return choices.filter_map(Self::read).next();
            }
            _ => return None,
        };
        let about = element.elements().find(|child| child.local.starts_with("nv"));
        let about = about.and_then(|about| about.child_local("cNvPr"));
        let properties = element.child_local(if matches!(kind, FigureKind::Group(_)) { "grpSpPr" } else { "spPr" });
        let properties = properties.map(ShapeProperties::read).unwrap_or_default();
        let transform = element.child_local("xfrm").map(Transform2D::read).or(properties.transform);
        Some(Self {
            kind,
            id: about.and_then(|about| about.attr("id")?.parse().ok()).unwrap_or(0),
            name: about.and_then(|about| about.attr("name")).unwrap_or_default().into(),
            properties,
            style: element.child_local("style").map(ShapeStyle::read),
            text: element.child_local("txBody").map(TextBody::read),
            text_transform: None,
            text_link: element.attr("textlink").filter(|link| !link.is_empty()).map(SmallStr::from),
            transform: transform.unwrap_or_default(),
            is_hidden: about.is_some_and(|about| matches!(about.attr("hidden"), Some("1" | "true"))),
        })
    }

    /// A picture that fills a rectangle.
    pub fn picture(fill: PictureFill) -> Self {
        Self {
            kind: FigureKind::Picture(Box::new(fill)),
            id: 0,
            name: SmallStr::default(),
            properties: ShapeProperties::default(),
            style: None,
            text: None,
            text_transform: None,
            text_link: None,
            transform: Transform2D::default(),
            is_hidden: false,
        }
    }

    /// The shapes that a diagram was saved with (`dsp:drawing`).
    pub fn of_diagram(drawing: &Element) -> Vec<Self> {
        Self::of_shapes(read_drawing(drawing))
    }

    /// The shapes of a diagram that was laid out.
    pub fn of_shapes(shapes: Vec<DiagramShape>) -> Vec<Self> {
        fn figure(shape: DiagramShape) -> Figure {
            let DiagramShape { name, properties, style, text, text_transform, children, .. } = shape;
            let kind = match children.is_empty() {
                true => FigureKind::Shape,
                false => FigureKind::Group(children.into_iter().map(figure).collect()),
            };
            let transform = properties.transform.unwrap_or_default();
            Figure {
                kind,
                name,
                properties,
                style,
                text,
                text_transform,
                transform,
                ..Figure::picture(PictureFill::stretched(Default::default()))
            }
        }
        shapes.into_iter().map(figure).collect()
    }

    /// Every figure in this one, with itself.
    pub fn for_each<'a>(&'a self, visit: &mut dyn FnMut(&'a Figure)) {
        visit(self);
        if let FigureKind::Group(children) = &self.kind {
            children.iter().for_each(|child| child.for_each(visit));
        }
    }
}

/// The text of a figure with its place.
pub struct FigureText {
    pub layout: TextLayout,
    /// The properties of the body, which the layout was made with.
    pub properties: BodyProperties,
    pub styles: ListStyle,
    /// From the coordinates of the text to those of the figure: text in a mirrored shape is not
    /// mirrored with it.
    pub transform: Matrix,
    pub area: Rect,
}

/// Draws the charts, the diagrams and the like that are in a figure, in a rectangle of a size that
/// begins at 0, 0. `None` where it is not known.
pub type DrawGraphic<'a> = dyn Fn(&Element, Size) -> Option<Scene> + 'a;

/// Draws figures.
#[derive(Clone, Copy)]
pub struct FigurePainter<'a> {
    pub painter: Painter<'a>,
    pub text: &'a TextContext,
    /// What texts inherit beside their own list style and the style of their shape.
    pub styles: &'a ListStyle,
    /// The text of a field that is not the saved one; the second argument is the formula of the
    /// cell that the shape shows.
    pub field: &'a dyn Fn(&Field, Option<&str>) -> Option<String>,
    pub graphic: &'a DrawGraphic<'a>,
}

/// The characters that a style of a shape gives.
fn font_of(style: &ShapeStyle) -> ListStyle {
    let fonts = match style.font {
        FontIndex::Major => Some(["+mj-lt", "+mj-ea", "+mj-cs"]),
        FontIndex::Minor => Some(["+mn-lt", "+mn-ea", "+mn-cs"]),
        FontIndex::None => None,
    };
    let font = |index: usize| fonts.map(|fonts| TextFont::new(fonts[index]));
    uniform(CharacterProperties {
        fill: style.font_color.clone().map(Fill::Solid),
        latin: font(0),
        east_asian: font(1),
        complex: font(2),
        ..CharacterProperties::default()
    })
}

fn uniform(characters: CharacterProperties) -> ListStyle {
    ListStyle::uniform(ParagraphProperties { characters: Some(Arc::new(characters)), ..ParagraphProperties::default() })
}

/// What texts inherit that are in no slide: the body font of the theme at a size in points.
pub fn plain_styles(points: f64) -> ListStyle {
    uniform(CharacterProperties {
        size: Some((points * 100.0).round() as i32),
        fill: Some(Fill::Solid(DrawingColor::scheme(ferroui_drawingml::color::SchemeColor::Text1))),
        latin: Some(TextFont::new("+mn-lt")),
        east_asian: Some(TextFont::new("+mn-ea")),
        complex: Some(TextFont::new("+mn-cs")),
        ..CharacterProperties::default()
    })
}

/// A turn or a mirroring about a point.
fn about(center: Point, matrix: Matrix) -> Matrix {
    Matrix::create_translation(-center.x, -center.y) * matrix * Matrix::create_translation(center.x, center.y)
}

impl FigurePainter<'_> {
    /// A figure from 0, 0 to a size in device-independent pixels. `to_page` is how it is turned
    /// then, for what does not turn with it, and `group` the fill of the group it is in.
    pub fn scene(&self, figure: &Figure, size: Size, to_page: Matrix, group: Option<&Styled<Fill>>) -> Scene {
        self.scene_with_text(figure, size, to_page, group).0
    }

    /// The same with the text of a shape as it was laid out, for a caret in it.
    pub fn scene_with_text(
        &self,
        figure: &Figure,
        size: Size,
        to_page: Matrix,
        group: Option<&Styled<Fill>>,
    ) -> (Scene, Option<FigureText>) {
        let painter = &self.painter;
        let appearance = Appearance::resolve(&[&figure.properties], figure.style.as_ref(), group, painter.context);
        let geometry = match (&figure.kind, &figure.properties.geometry) {
            (FigureKind::Group(_), _) => ShapeGeometry::default(),
            (_, Some(geometry)) => geometry.evaluate(size),
            (FigureKind::Connector, None) => Geometry::of_name("line").evaluate(size),
            _ => Geometry::rectangle().evaluate(size),
        };
        let shape = |appearance: &Appearance, content: Option<Rc<Scene>>| {
            painter.shape(&ShapeInput { size, geometry: &geometry, appearance, content, transform: to_page })
        };
        let scene = match &figure.kind {
            FigureKind::Shape => {
                let text = self.text_of(figure, &geometry, size, to_page);
                let content = text.as_ref().map(|text| Rc::new(self.text_scene(text, to_page)));
                return (shape(&appearance, content.filter(|content| !content.is_empty())), text);
            }
            FigureKind::Connector => shape(&Appearance { fill: None, ..appearance }, None),
            FigureKind::Picture(picture) => {
                if painter.picture(&picture.blip).is_none() {
                    return (self.unavailable(size), None);
                }
                let mut scene = Scene::new();
                // A picture with transparent parts can have a fill behind it.
                if appearance.fill.as_ref().is_some_and(|fill| fill.value != Fill::None) {
                    let behind = Appearance { fill: appearance.fill.clone(), ..Appearance::default() };
                    scene.append(&shape(&behind, None));
                }
                let fill = Some(Styled { value: Fill::Picture(picture.clone()), placeholder: None });
                scene.append(&shape(&Appearance { fill, ..appearance }, None));
                scene
            }
            FigureKind::Group(children) => {
                let content = self.group(children, figure.transform.children, size, to_page, appearance.fill.as_ref());
                // A group has no outline of its own, so its effects are those of its shapes.
                let appearance = Appearance { effects: appearance.effects, ..Appearance::default() };
                shape(&appearance, Some(Rc::new(content)))
            }
            FigureKind::Graphic(data) => (self.graphic)(data, size).unwrap_or_else(|| self.unavailable(size)),
        };
        (scene, None)
    }

    /// Figures in the coordinates `inner`, which are stretched to a size.
    pub fn group(
        &self,
        figures: &[Figure],
        inner: Option<EmuRect>,
        size: Size,
        to_page: Matrix,
        fill: Option<&Styled<Fill>>,
    ) -> Scene {
        // A group stretches its shapes, but neither their text nor their lines: they are laid out
        // at the size they have on the page.
        let bounds = EmuRect::from_pixels(Rect::from_size(size));
        let around = Transform2D { bounds, children: inner, ..Transform2D::default() };
        let is_plain = inner.is_none_or(|inner| inner == bounds);
        let mut content = Scene::new();
        for figure in figures.iter().filter(|figure| !figure.is_hidden) {
            let place = if is_plain { figure.transform } else { figure.transform.out_of_group(&around) };
            let matrix = place.matrix();
            content.transformed(&Rc::new(self.scene(figure, place.size(), matrix * to_page, fill)), matrix);
        }
        content
    }

    /// The text of a figure of a size, laid out.
    pub fn lay_out_text(&self, figure: &Figure, size: Size, to_page: Matrix) -> Option<FigureText> {
        let geometry = figure
            .properties
            .geometry
            .as_ref()
            .map_or_else(|| Geometry::rectangle().evaluate(size), |geometry| geometry.evaluate(size));
        self.text_of(figure, &geometry, size, to_page)
    }

    fn text_of(&self, figure: &Figure, geometry: &ShapeGeometry, size: Size, to_page: Matrix) -> Option<FigureText> {
        let body = figure.text.as_ref()?;
        let properties = BodyProperties::clone(&body.properties);
        let mut styles = figure.style.as_ref().map(font_of).unwrap_or_default();
        styles.inherit(self.styles);
        let mut area = match &figure.text_transform {
            Some(place) => {
                let (own, text) = (figure.transform.bounds.to_pixels(), place.bounds.to_pixels());
                Rect::new(text.x - own.x, text.y - own.y, text.width, text.height)
            }
            None => geometry.text_rectangle,
        };
        let center = Point::new(size.width / 2.0, size.height / 2.0);
        let mut transform = Matrix::IDENTITY;
        if to_page.m11 * to_page.m22 - to_page.m12 * to_page.m21 < 0.0 {
            // Text in a mirrored shape can be read all the same.
            transform = about(center, Matrix::create_scale(-1.0, 1.0));
            area.x = size.width - area.x - area.width;
        }
        if properties.upright == Some(true) {
            let turned = transform * to_page;
            let turn = turned.m12.atan2(turned.m11);
            if turn != 0.0 {
                transform = about(center, Matrix::create_rotation(-turn)) * transform;
                // The middle of the text goes around with the shape; only the text stays as it is.
                let middle = area.center() * about(center, Matrix::create_rotation(turn));
                let is_across = (turn.to_degrees().rem_euclid(180.0) - 90.0).abs() < 45.0;
                let (width, height) = if is_across { (area.height, area.width) } else { (area.width, area.height) };
                area = Rect::new(middle.x - width / 2.0, middle.y - height / 2.0, width, height);
            }
        }
        let field = |field: &Field| (self.field)(field, figure.text_link.as_deref());
        let fonts = &self.painter.context.theme.fonts;
        let input = TextInput { body, properties: &properties, styles: &styles, fonts, area, field: &field };
        let layout = TextLayout::new(self.text, input);
        Some(FigureText { layout, properties, styles, transform, area })
    }

    /// The text of a figure in the coordinates of the figure.
    pub fn text_scene(&self, text: &FigureText, to_page: Matrix) -> Scene {
        let matrix = text.transform * to_page;
        let scene = self.painter.text(&text.layout, matrix.m12.atan2(matrix.m11));
        if text.transform.is_identity() {
            return scene;
        }
        let mut turned = Scene::new();
        turned.transformed(&Rc::new(scene), text.transform);
        turned
    }

    /// A sign in the place of what is missing or that nothing here can read.
    pub fn unavailable(&self, size: Size) -> Scene {
        let solid = |rgb| Fill::Solid(DrawingColor::rgb(rgb));
        let line = Line { width: Some(9_525), fill: Some(solid(0xA6_A6A6)), ..Line::default() };
        let frame = Appearance { line: Some(Styled { value: line, placeholder: None }), ..Appearance::default() };
        let shape = |geometry: &Geometry, size: Size, appearance: &Appearance| {
            let geometry = &geometry.evaluate(size);
            self.painter.shape(&ShapeInput { size, geometry, appearance, content: None, transform: Matrix::IDENTITY })
        };
        let mut scene = shape(&Geometry::rectangle(), size, &frame);
        let side = (size.width.min(size.height) / 2.0).min(32.0);
        let fill = Some(Styled { value: solid(0xC0_5050), placeholder: None });
        let cross =
            shape(&Geometry::of_name("mathMultiply"), Size::new(side, side), &Appearance { fill, ..Appearance::default() });
        let place = Matrix::create_translation((size.width - side) / 2.0, (size.height - side) / 2.0);
        scene.transformed(&Rc::new(cross), place);
        scene
    }

    /// The shapes that are drawn into a chart (`c:userShapes`), whose size is that of the chart.
    pub fn user_shapes(&self, drawing: &Element, size: Size) -> Scene {
        let mut content = Scene::new();
        for anchor in drawing.elements() {
            let place = |name: &str| {
                let marker = anchor.child_local(name)?;
                let part = |name: &str| marker.child_local(name)?.text().trim().parse::<f64>().ok();
                Some(Point::new(part("x")? * size.width, part("y")? * size.height))
            };
            let Some(from) = place("from") else { continue };
            let end = match &*anchor.local {
                "relSizeAnchor" => place("to"),
                "absSizeAnchor" => anchor.child_local("ext").map(|extent| {
                    let length = |name: &str| {
                        let length = extent.attr(name).and_then(|length| length.parse::<i64>().ok()).unwrap_or(0);
                        ferroui_openxml::units::emu_to_pixels(length)
                    };
                    Point::new(from.x + length("cx"), from.y + length("cy"))
                }),
                _ => None,
            };
            let (Some(end), Some(mut figure)) = (end, anchor.elements().find_map(Figure::read)) else { continue };
            if figure.is_hidden {
                continue;
            }
            let bounds = EmuRect::from_pixels(Rect::new(from.x, from.y, (end.x - from.x).max(0.0), (end.y - from.y).max(0.0)));
            figure.transform = upright_bounds(figure.transform, bounds);
            let matrix = figure.transform.matrix();
            content.transformed(&Rc::new(self.scene(&figure, figure.transform.size(), matrix, None)), matrix);
        }
        content
    }
}

/// The transform of a figure that an anchor gives its place. The anchor of a figure that is turned
/// nearer to a quarter turn than to none is that of the turned figure.
pub fn upright_bounds(transform: Transform2D, anchor: EmuRect) -> Transform2D {
    let bounds = if transform.is_sideways() {
        let (width, height) = (anchor.height, anchor.width);
        EmuRect::new(anchor.x + (anchor.width - width) / 2, anchor.y + (anchor.height - height) / 2, width, height)
    } else {
        anchor
    };
    Transform2D { bounds, ..transform }
}
