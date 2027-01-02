//! Laying out: from the shapes of a sheet to places, outlines and lines of text.

use super::{Behind, Equations, RenderOptions, SheetColors, SlideChart, SlideRenderer};
use crate::model::diagram::shapes_of;
use crate::model::{DiagramFrame, PlaceholderKind, Shape, ShapeContent, Sheet, SheetContext, SheetKind};
use ferroui_drawingml::drawing::{Image, ImageSource, Scene};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::geometry::ShapeGeometry;
use ferroui_drawingml::properties::{Appearance, BlackWhiteMode, Geometry, Styled};
use ferroui_drawingml::table::{TableInput, TableLayout};
use ferroui_drawingml::text::{
    BodyProperties, Field, ListStyle, TextBody, TextInput, TextLayout, TextPosition, TextRange,
};
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_geometry::{Matrix, Point, Rect, Size};
use ferroui_openxml::units::{emu_to_pixels, pixels_to_emu};
use ferroui_openxml::{resolve_target, Package, Relationships};
use ferroui_openxml_diagram::Diagram;
use std::cell::{Cell, OnceCell};
use std::rc::Rc;
use std::sync::Arc;

/// Finds the pictures of a part.
#[derive(Clone)]
pub(super) struct PartImages {
    pub package: Arc<Package>,
    pub uri: Arc<str>,
    pub relationships: Arc<Relationships>,
}

impl PartImages {
    pub fn of_sheet(package: &Arc<Package>, sheet: &Sheet) -> Self {
        Self {
            package: Arc::clone(package),
            uri: Arc::clone(&sheet.uri),
            relationships: Arc::clone(&sheet.relationships),
        }
    }

    pub fn of_part(package: &Arc<Package>, uri: &str) -> Self {
        Self { package: Arc::clone(package), uri: uri.into(), relationships: Arc::new(package.rels(uri).clone()) }
    }
}

impl ImageSource for PartImages {
    fn image(&self, relationship: &str) -> Option<Image> {
        // What comes from the styles of another sheet has the address of the part.
        let uri = if relationship.starts_with('/') {
            relationship.to_owned()
        } else {
            let relationship = self.relationships.get(relationship).filter(|relationship| !relationship.external)?;
            resolve_target(&self.uri, &relationship.target)
        };
        let part = self.package.part(&uri)?;
        Some(Image { data: part.data().ok()?, content_type: part.content_type().into() })
    }
}

/// The text of a shape.
pub struct LaidText {
    pub layout: TextLayout,
    /// The properties of its body with everything that is inherited.
    pub properties: BodyProperties,
    /// What the text inherits beside the styles of its own body.
    pub styles: ListStyle,
    /// From the coordinates of the layout to those of the shape: text is not mirrored with a shape,
    /// and can stay upright in it.
    pub transform: Matrix,
    /// The rectangle for the text, in the coordinates of the layout.
    pub area: Rect,
    /// Whether the text says what an empty placeholder is for.
    pub is_prompt: bool,
}

impl LaidText {
    /// The box around some of the paragraphs, in the coordinates of the shape.
    pub fn paragraph_bounds(&self, paragraphs: std::ops::Range<usize>) -> Rect {
        let layout = &self.layout;
        let lines = layout.lines.iter().filter(|line| paragraphs.contains(&line.paragraph));
        let area = lines.map(|line| Rect::new(line.x + line.line.offset, line.top, line.line.width, line.height));
        let area = area.reduce(|one, two| one.union(two)).unwrap_or_default();
        area.transform_to_aabb(layout.transform * self.transform)
    }

    /// The boxes of some of the characters, in the coordinates of the shape. Their places are in all
    /// of the text, in UTF-16 units.
    pub fn character_bounds(&self, body: &TextBody, characters: std::ops::Range<u32>) -> Vec<Rect> {
        let position = |at: u32| {
            let mut rest = at as usize;
            for (index, paragraph) in body.paragraphs.iter().enumerate() {
                let length = paragraph.text().encode_utf16().count();
                if rest <= length {
                    return TextPosition::new(index, rest);
                }
                rest -= length + 1;
            }
            body.end()
        };
        let range = TextRange::new(position(characters.start), position(characters.end));
        self.layout.selection(range).into_iter().map(|area| area.transform_to_aabb(self.transform)).collect()
    }
}

/// A shape at its place.
pub struct LaidShape {
    pub shape: Arc<Shape>,
    /// The place in the group around the shape, or on the sheet, with everything that is inherited.
    /// The scale of the group is in it.
    pub transform: Transform2D,
    /// From the coordinates of the shape, whose top left corner is 0, 0, to those around it.
    pub matrix: Matrix,
    pub geometry: Rc<ShapeGeometry>,
    pub appearance: Rc<Appearance>,
    pub text: Option<Rc<LaidText>>,
    pub table: Option<Rc<TableLayout>>,
    /// The shapes of a group or of SmartArt, from the back to the front.
    pub children: Vec<Rc<LaidShape>>,
    /// Whether a show leaves the shape out: it is hidden, or a placeholder with nothing in it.
    pub is_left_out: bool,
    /// From the coordinates around the shape to those of the sheet.
    pub(super) outer: Matrix,
    /// Whether the text has a field, whose value is another one on another slide.
    pub(super) has_fields: bool,
    /// Where the pictures of the shape are, and the one of its fill.
    pub(super) images: Rc<PartImages>,
    pub(super) fill_images: Option<Rc<PartImages>>,
    pub(super) context: Rc<SheetContext>,
    pub(super) background: Rc<Scene>,
    pub(super) colors: SheetColors,
    /// How the shape is drawn when its sheet has no colors.
    pub(super) mode: BlackWhiteMode,
    pub(super) scene: OnceCell<Rc<Scene>>,
    pub(super) chart: OnceCell<Option<Rc<SlideChart>>>,
}

impl LaidShape {
    pub fn size(&self) -> Size {
        self.transform.size()
    }

    /// From the coordinates around the shape, those of its group, to those of the sheet.
    pub fn around(&self) -> Matrix {
        self.outer
    }

    /// What the sheet of the shape takes from others.
    pub fn context(&self) -> &SheetContext {
        &self.context
    }

    /// From the coordinates of the shape to those of the sheet.
    pub fn to_sheet(&self) -> Matrix {
        self.matrix * self.outer
    }

    /// The four corners on the sheet, clockwise from the top left one of the shape.
    pub fn corners(&self) -> [Point; 4] {
        let (size, matrix) = (self.size(), self.to_sheet());
        [(0.0, 0.0), (size.width, 0.0), (size.width, size.height), (0.0, size.height)]
            .map(|(x, y)| Point::new(x, y) * matrix)
    }

    /// The rectangle around the shape on the sheet.
    pub fn bounds(&self) -> Rect {
        Rect::from_size(self.size()).transform_to_aabb(self.to_sheet())
    }
}

/// A sheet with all shapes at their places.
pub struct LaidSheet {
    pub size: Size,
    pub context: Rc<SheetContext>,
    pub options: RenderOptions,
    /// The shapes of the master and of the layout that are seen behind the sheet.
    pub behind: [Rc<[Rc<LaidShape>]>; 2],
    pub shapes: Vec<Rc<LaidShape>>,
    pub(super) background: Rc<Scene>,
    /// The slide that a page of notes shows, and its size.
    pub(super) slide_image: Option<(Rc<Scene>, Size)>,
}

impl LaidSheet {
    /// The shape of an identifier.
    pub fn shape(&self, id: u32) -> Option<&Rc<LaidShape>> {
        fn find(shapes: &[Rc<LaidShape>], id: u32) -> Option<&Rc<LaidShape>> {
            shapes.iter().find_map(|laid| match laid.shape.id == id {
                true => Some(laid),
                false => find(&laid.children, id),
            })
        }
        find(&self.shapes, id)
    }

    /// Whether laying out a sheet would give this one again.
    pub fn is_of(&self, context: &SheetContext, size: (i64, i64), options: RenderOptions) -> bool {
        self.options == options
            && self.size == Size::new(emu_to_pixels(size.0), emu_to_pixels(size.1))
            && self.slide_image.is_none()
            && Arc::ptr_eq(&self.context.sheet, &context.sheet)
            && self.context.is_same(context)
    }

    /// Whether two pages of notes show the slide in the same way. It is true for all other sheets.
    pub fn has_same_slide_image(&self, other: &Self) -> bool {
        match (&self.slide_image, &other.slide_image) {
            (Some(one), Some(two)) => Rc::ptr_eq(&one.0, &two.0),
            (one, two) => one.is_none() && two.is_none(),
        }
    }

    /// Whether the same is behind the shapes of two sheets.
    pub fn has_same_behind(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.background, &other.background)
            && self
                .behind
                .iter()
                .zip(&other.behind)
                .all(|(one, two)| Rc::ptr_eq(one, two) || one.is_empty() && two.is_empty())
    }
}

/// What all shapes of a sheet are laid out with.
struct Frame<'a> {
    renderer: &'a SlideRenderer,
    context: Rc<SheetContext>,
    images: Rc<PartImages>,
    options: RenderOptions,
    background: Rc<Scene>,
    /// Whether placeholders of the sheet take the place of text that is missing: on slides.
    is_slide: bool,
}

/// Where a shape is in.
struct Around<'a> {
    matrix: Matrix,
    fill: Option<Styled<Fill>>,
    /// What the group or the frame around the shape says about its tones.
    mode: Option<BlackWhiteMode>,
    /// The laid out shapes of an earlier state.
    previous: &'a [Rc<LaidShape>],
}

impl SlideRenderer {
    /// Lays out a sheet of a size in EMU. `previous` is the same sheet before a change, whose
    /// shapes are used again where they are the same.
    pub fn lay_out(
        &self,
        context: SheetContext,
        size: (i64, i64),
        options: RenderOptions,
        previous: Option<&LaidSheet>,
    ) -> LaidSheet {
        let pixels = Size::new(emu_to_pixels(size.0), emu_to_pixels(size.1));
        let previous = previous.filter(|previous| {
            previous.size == pixels && previous.options == options && previous.context.is_same(&context)
        });
        let sheet = &context.sheet;
        let background = previous
            .filter(|previous| previous.context.sheet.background == sheet.background)
            .map(|previous| Rc::clone(&previous.background))
            .unwrap_or_else(|| Rc::new(self.background(&context, pixels, options.colors)));
        let mut behind: [Rc<[Rc<LaidShape>]>; 2] = [Rc::new([]), Rc::new([])];
        if sheet.shows_master_shapes() {
            if context.layout.as_ref().is_none_or(|layout| layout.shows_master_shapes()) {
                behind[0] = self.behind(&context, SheetKind::Master, options, &background);
            }
            behind[1] = self.behind(&context, SheetKind::Layout, options, &background);
        }
        let last = previous.map(|previous| &previous.behind[1]);
        let context = Rc::new(context);
        let frame = Frame {
            renderer: self,
            images: Rc::new(PartImages::of_sheet(&context.package, &context.sheet)),
            context: Rc::clone(&context),
            options,
            is_slide: matches!(context.sheet.kind, SheetKind::Slide | SheetKind::Notes),
            background: Rc::clone(&background),
        };
        let around = Around {
            matrix: Matrix::IDENTITY,
            fill: None,
            mode: None,
            previous: previous
                .filter(|previous| Rc::ptr_eq(&previous.background, &background))
                .map_or(&[][..], |previous| &previous.shapes),
        };
        if !context.sheet.controls.is_empty() {
            // The pictures of the controls are of this slide and not of the layout.
            let around = Around {
                matrix: Matrix::IDENTITY,
                fill: None,
                mode: None,
                previous: last.map_or(&[][..], |last| last),
            };
            let controls = context.sheet.controls.iter().map(|control| frame.shape(control, &around));
            let list: Vec<_> = behind[1].iter().cloned().chain(controls).collect();
            let is_same = |last: &&Rc<[Rc<LaidShape>]>| {
                last.len() == list.len() && last.iter().zip(&list).all(|(one, two)| Rc::ptr_eq(one, two))
            };
            behind[1] = last.filter(is_same).cloned().unwrap_or_else(|| list.into());
        }
        let shapes = context.sheet.shapes.iter().map(|shape| frame.shape(shape, &around)).collect();
        LaidSheet { size: pixels, context, options, behind, shapes, background, slide_image: None }
    }

    /// Draws a diagram that is not on a sheet as the sheets with a context would show it. The size is
    /// in pixels. Its nodes do not show what their empty texts are for.
    pub fn draw_diagram_sample(&self, context: &SheetContext, diagram: &Diagram, size: Size) -> Scene {
        let (width, height) = (pixels_to_emu(size.width), pixels_to_emu(size.height));
        let layout = self.lay_out_diagram(diagram, width, height, context);
        let shapes = shapes_of(layout.shapes, &diagram.data, &[]);
        let context = Rc::new(context.clone());
        let frame = Frame {
            renderer: self,
            images: Rc::new(PartImages::of_sheet(&context.package, &context.sheet)),
            context,
            options: RenderOptions::default(),
            is_slide: false,
            background: Rc::default(),
        };
        let mut scene = Scene::new();
        let place = Transform2D::new(EmuRect::new(0, 0, width, height));
        for laid in frame.children(&shapes, &place, Matrix::IDENTITY, (None, None), &[]) {
            scene.transformed(&self.scene(&laid), laid.to_sheet());
        }
        scene
    }

    /// Lays out a changed form of a shape at the same place, for a moment of an animation.
    pub(super) fn lay_out_changed(&self, laid: &LaidShape, shape: Shape, options: RenderOptions) -> Rc<LaidShape> {
        let frame = Frame {
            renderer: self,
            images: Rc::clone(&laid.images),
            context: Rc::clone(&laid.context),
            options,
            is_slide: matches!(laid.context.sheet.kind, SheetKind::Slide | SheetKind::Notes),
            background: Rc::clone(&laid.background),
        };
        frame.shape(&Arc::new(shape), &Around { matrix: laid.outer, fill: None, mode: Some(laid.mode), previous: &[] })
    }

    /// The shapes of a layout or a master behind a sheet: all but the placeholders.
    fn behind(
        &self,
        context: &SheetContext,
        kind: SheetKind,
        options: RenderOptions,
        background: &Rc<Scene>,
    ) -> Rc<[Rc<LaidShape>]> {
        let Some(behind) = context.behind(kind) else { return Rc::new([]) };
        if behind.sheet.shapes.iter().all(|shape| shape.placeholder.is_some()) {
            return Rc::new([]);
        }
        let known = self.behind.borrow().iter().find_map(|known| {
            let is_same = known.kind == kind
                && known.colors == options.colors
                && Arc::ptr_eq(&known.context.sheet, &behind.sheet)
                && known.context.is_same(&behind)
                && (known.fields == options.fields || !known.shapes.iter().any(|laid| laid.has_fields));
            is_same.then(|| Rc::clone(&known.shapes))
        });
        if let Some(known) = known {
            return known;
        }
        let shared = Rc::new(behind);
        let frame = Frame {
            renderer: self,
            images: Rc::new(PartImages::of_sheet(&shared.package, &shared.sheet)),
            context: Rc::clone(&shared),
            options: RenderOptions { shows_prompts: false, ..options },
            is_slide: false,
            background: Rc::clone(background),
        };
        let around = Around { matrix: Matrix::IDENTITY, fill: None, mode: None, previous: &[] };
        let shapes = shared.sheet.shapes.iter().filter(|shape| shape.placeholder.is_none());
        let shapes: Rc<[Rc<LaidShape>]> = shapes.map(|shape| frame.shape(shape, &around)).collect();
        // A shape that shows the background of one slide is not for another one.
        if !shared.sheet.shapes.iter().any(|shape| shape.uses_background) {
            const LIMIT: usize = 32;
            let mut list = self.behind.borrow_mut();
            if list.len() >= LIMIT {
                list.remove(0);
            }
            let (context, RenderOptions { fields, colors, .. }) = (SheetContext::clone(&shared), options);
            list.push(Behind { context, kind, fields, colors, shapes: Rc::clone(&shapes) });
        }
        shapes
    }
}

/// Whether two matrices differ in nothing but the place: what they turn, mirror and stretch is the
/// same.
fn is_moved(one: Matrix, two: Matrix) -> bool {
    let close = |one: f64, two: f64| (one - two).abs() < 1e-9;
    close(one.m11, two.m11) && close(one.m12, two.m12) && close(one.m21, two.m21) && close(one.m22, two.m22)
}

/// Whether two shapes differ in nothing but their place.
fn is_same_look(one: &Shape, two: &Shape) -> bool {
    let same = |one: &Option<Arc<TextBody>>, two: &Option<Arc<TextBody>>| match (one, two) {
        (Some(one), Some(two)) => Arc::ptr_eq(one, two),
        (None, None) => true,
        _ => false,
    };
    let content = match (&one.content, &two.content) {
        (ShapeContent::Shape, ShapeContent::Shape) | (ShapeContent::Connector, ShapeContent::Connector) => true,
        (ShapeContent::Picture(one), ShapeContent::Picture(two)) => Arc::ptr_eq(one, two),
        (ShapeContent::Table(one), ShapeContent::Table(two)) => Arc::ptr_eq(one, two),
        // A change of the chart in the part comes with a new element, which says the same.
        (ShapeContent::Chart { element: one, .. }, ShapeContent::Chart { element: two, .. }) => Arc::ptr_eq(one, two),
        (ShapeContent::Diagram(one), ShapeContent::Diagram(two)) => Arc::ptr_eq(one, two),
        (ShapeContent::Group(one), ShapeContent::Group(two)) => {
            one.len() == two.len() && one.iter().zip(two).all(|(one, two)| Arc::ptr_eq(one, two))
        }
        _ => false,
    };
    content
        && same(&one.text, &two.text)
        && one.placeholder == two.placeholder
        && one.style == two.style
        && one.is_hidden == two.is_hidden
        && !one.uses_background
        && !two.uses_background
        && (Arc::ptr_eq(&one.properties, &two.properties) || {
            let (one, two) = (&one.properties, &two.properties);
            one.geometry == two.geometry
                && one.fill == two.fill
                && one.line == two.line
                && one.effects == two.effects
                && one.scene == two.scene
                && one.shape == two.shape
        })
}

impl LaidShape {
    /// The same shape at another place, with what was laid out and drawn for it.
    fn moved(&self, shape: &Arc<Shape>, transform: Transform2D, outer: Matrix) -> Rc<Self> {
        let matrix = transform.matrix();
        let inner = matrix * outer;
        Rc::new(Self {
            shape: Arc::clone(shape),
            matrix,
            transform,
            geometry: Rc::clone(&self.geometry),
            appearance: Rc::clone(&self.appearance),
            text: self.text.clone(),
            table: self.table.clone(),
            children: self.children.iter().map(|child| child.moved(&child.shape, child.transform, inner)).collect(),
            is_left_out: self.is_left_out,
            outer,
            has_fields: self.has_fields,
            images: Rc::clone(&self.images),
            fill_images: self.fill_images.clone(),
            context: Rc::clone(&self.context),
            background: Rc::clone(&self.background),
            colors: self.colors,
            mode: self.mode,
            scene: self.scene.clone(),
            chart: self.chart.clone(),
        })
    }
}

impl Frame<'_> {
    fn equations(&self) -> Equations<'_> {
        Equations { math: &self.renderer.math, context: &self.context, shows_empty: self.options.shows_prompts }
    }

    fn shape(&self, shape: &Arc<Shape>, around: &Around<'_>) -> Rc<LaidShape> {
        let old = around.previous.iter().find(|laid| laid.shape.id == shape.id);
        let mode = shape.properties.black_white.or(around.mode);
        let old = old.filter(|old| old.mode == mode.unwrap_or(BlackWhiteMode::Automatic));
        if let Some(old) = old.filter(|old| Arc::ptr_eq(&old.shape, shape) && old.outer == around.matrix) {
            return Rc::clone(old);
        }
        let context = &*self.context;
        let mut transform = context.transform(shape).unwrap_or_default();
        if let ShapeContent::Diagram(_) = shape.content {
            // The shapes in a diagram are placed from its corner.
            transform.children = Some(EmuRect::new(0, 0, transform.bounds.width, transform.bounds.height));
        }
        if let Some(old) = old {
            let (before, now) = (old.transform, transform);
            let is_same = before.size() == now.size()
                && is_same_look(&old.shape, shape)
                && is_moved(old.matrix, now.matrix())
                && is_moved(old.outer, around.matrix);
            if is_same {
                return old.moved(shape, transform, around.matrix);
            }
        }
        let size = transform.size();
        let matrix = transform.matrix();
        let to_sheet = matrix * around.matrix;
        let appearance = context.appearance(shape, around.fill.as_ref());
        let mut geometry = self.geometry(shape, size);
        let mut children = Vec::new();
        let previous = old.map_or(&[][..], |old| &old.children);
        match &shape.content {
            ShapeContent::Group(shapes) => {
                geometry = ShapeGeometry::default();
                let fill = appearance.fill.clone();
                children = self.children(shapes, &transform, to_sheet, (fill, mode), previous);
            }
            ShapeContent::Diagram(frame) => children = self.diagram(frame, &transform, to_sheet, mode, previous),
            _ => {}
        }
        let has_fields = Cell::new(children.iter().any(|child: &Rc<LaidShape>| child.has_fields));
        let field = |field: &Field| {
            has_fields.set(true);
            self.options.fields.text(field)
        };
        let table = match &shape.content {
            ShapeContent::Table(table) => Some(Rc::new(TableLayout::new(
                &self.renderer.text,
                TableInput {
                    table,
                    style: context.table_styles.of(&table.properties).as_deref(),
                    styles: &context.plain_styles(),
                    context: context.theme_context(),
                    field: &field,
                    objects: Some(&self.equations()),
                    previous: old.and_then(|old| old.table.as_deref()),
                },
            ))),
            _ => None,
        };
        let text = self.text(shape, &geometry, size, to_sheet, &field).map(Rc::new);
        // The place for the slide on a page of notes is never empty. One that has a fill or a line on
        // the slide is seen also in a show; one that has them only from its layout is not.
        let has_look = shape.properties.fill.is_some() || shape.properties.line.is_some() || shape.style.is_some();
        let is_plain = !has_look
            || appearance.fill.as_ref().is_none_or(|fill| fill.value == Fill::None)
                && appearance.line.as_ref().is_none_or(|line| !line.value.is_visible());
        let is_empty = is_plain
            && shape.placeholder.as_ref().is_some_and(|place| place.kind != PlaceholderKind::SlideImage)
            && matches!(shape.content, ShapeContent::Shape)
            && shape.text.as_ref().is_none_or(|text| text.is_empty());
        Rc::new(LaidShape {
            shape: Arc::clone(shape),
            transform,
            matrix,
            geometry: Rc::new(geometry),
            text,
            table,
            children,
            is_left_out: shape.is_hidden || (is_empty && self.is_slide),
            outer: around.matrix,
            has_fields: has_fields.get(),
            images: Rc::clone(&self.images),
            fill_images: self.fill_images(shape, &appearance),
            appearance: Rc::new(appearance),
            context: Rc::clone(&self.context),
            background: Rc::clone(&self.background),
            colors: self.options.colors,
            mode: mode.unwrap_or(BlackWhiteMode::Automatic),
            scene: OnceCell::new(),
            chart: OnceCell::new(),
        })
    }

    fn children(
        &self,
        shapes: &[Arc<Shape>],
        group: &Transform2D,
        to_sheet: Matrix,
        (fill, mode): (Option<Styled<Fill>>, Option<BlackWhiteMode>),
        previous: &[Rc<LaidShape>],
    ) -> Vec<Rc<LaidShape>> {
        // A group stretches its shapes, but neither their text nor their lines: they are laid out
        // at the size they have on the sheet.
        let plain = Transform2D {
            bounds: EmuRect::new(0, 0, group.bounds.width, group.bounds.height),
            children: group.children,
            ..Transform2D::default()
        };
        let is_plain = group.children.is_none_or(|children| children == plain.bounds);
        let around = Around { matrix: to_sheet, fill, mode, previous };
        let lay_out = |shape: &Arc<Shape>| {
            if is_plain {
                return self.shape(shape, &around);
            }
            let own = self.context.transform(shape).unwrap_or_default();
            let mut placed = Shape::clone(shape);
            placed.set_transform(Some(own.out_of_group(&plain)));
            let placed = Arc::new(placed);
            // The shape as it is in the document is the one that is looked for the next time.
            let old = previous.iter().find(|laid| laid.shape.id == shape.id);
            if let Some(old) = old.filter(|old| {
                Arc::ptr_eq(&old.shape, shape)
                    && old.outer == to_sheet
                    && old.mode == shape.properties.black_white.or(mode).unwrap_or(BlackWhiteMode::Automatic)
                    && Some(old.transform) == placed.transform()
            }) {
                return Rc::clone(old);
            }
            let fresh = Around { matrix: to_sheet, fill: around.fill.clone(), mode, previous: &[] };
            let mut laid = self.shape(&placed, &fresh);
            if let Some(laid) = Rc::get_mut(&mut laid) {
                laid.shape = Arc::clone(shape);
            }
            laid
        };
        shapes.iter().map(lay_out).collect()
    }

    /// The shapes of SmartArt: those that were saved with it, or else those of its layout.
    fn diagram(
        &self,
        diagram: &DiagramFrame,
        frame: &Transform2D,
        to_sheet: Matrix,
        mode: Option<BlackWhiteMode>,
        previous: &[Rc<LaidShape>],
    ) -> Vec<Rc<LaidShape>> {
        let context = &self.context;
        let mut made = Vec::new();
        if diagram.shapes.is_empty() {
            if let Some(read) = diagram.read(&context.package, &context.sheet) {
                let (width, height) = (frame.bounds.width, frame.bounds.height);
                let layout = self.renderer.lay_out_diagram(&read, width, height, context);
                made = shapes_of(layout.shapes, &read.data, &[]);
            }
        }
        let shapes = if made.is_empty() { &diagram.shapes } else { &made };
        let images = diagram.images.as_deref().map(|uri| PartImages::of_part(&context.package, uri));
        let frame_of_part = Frame {
            renderer: self.renderer,
            context: Rc::clone(&self.context),
            images: images.map_or_else(|| Rc::clone(&self.images), Rc::new),
            options: self.options,
            background: Rc::clone(&self.background),
            is_slide: false,
        };
        frame_of_part.children(shapes, frame, to_sheet, (None, mode), previous)
    }

    fn geometry(&self, shape: &Shape, size: Size) -> ShapeGeometry {
        let geometry = self.context.geometry(shape).unwrap_or_else(|| match shape.content {
            ShapeContent::Connector => Geometry::of_name("line"),
            _ => Geometry::rectangle(),
        });
        geometry.evaluate(size)
    }

    /// Where the picture in the fill of a shape is, when the shape does not have the fill itself.
    fn fill_images(&self, shape: &Shape, appearance: &Appearance) -> Option<Rc<PartImages>> {
        let fill = appearance.fill.as_ref().filter(|fill| matches!(fill.value, Fill::Picture(_)))?;
        if shape.properties.fill.is_some() {
            return None;
        }
        let context = &self.context;
        let [layout, master] = context.bases(shape);
        let has_fill = |shape: Option<&Arc<Shape>>| shape.is_some_and(|shape| shape.properties.fill.is_some());
        let sheet = match (has_fill(layout), has_fill(master), fill.placeholder) {
            (true, ..) => context.layout.as_ref(),
            (_, true, _) => context.master.as_ref(),
            _ => None,
        };
        Some(Rc::new(match sheet {
            Some(sheet) => PartImages::of_sheet(&context.package, sheet),
            None => PartImages::of_part(&context.package, &context.theme_uri),
        }))
    }

    fn text(
        &self,
        shape: &Shape,
        geometry: &ShapeGeometry,
        size: Size,
        to_sheet: Matrix,
        field: &dyn Fn(&Field) -> Option<String>,
    ) -> Option<LaidText> {
        if !matches!(shape.content, ShapeContent::Shape) {
            return None;
        }
        let context = &self.context;
        let empty = TextBody::new("");
        let own = shape.text.as_deref().unwrap_or(&empty);
        let is_layout = self.context.sheet.kind == SheetKind::Layout;
        let can_prompt = self.is_slide || is_layout || shape.diagram_point().is_some();
        let prompt = (self.options.shows_prompts && can_prompt && own.is_empty()).then(|| self.prompt(shape)).flatten();
        let (body, is_prompt) = match &prompt {
            Some(prompt) => (prompt, true),
            None => (own, false),
        };
        let properties = context.body_properties(shape);
        let styles = context.text_styles(shape);
        let mut area = geometry.text_rectangle;
        let mut transform = Matrix::IDENTITY;
        // The text of a shape of SmartArt has a place of its own, which is not turned with the shape.
        let own_place = shape.text_transform.and_then(|place| {
            let back = shape.transform().unwrap_or_default().matrix().try_invert()?;
            Some((Rect::from_size(place.size()), place.matrix() * back))
        });
        if let Some(place) = own_place {
            (area, transform) = place;
        }
        let center = Point::new(size.width / 2.0, size.height / 2.0);
        let about = |matrix: Matrix| {
            Matrix::create_translation(-center.x, -center.y) * matrix * Matrix::create_translation(center.x, center.y)
        };
        let is_mirrored = to_sheet.m11 * to_sheet.m22 - to_sheet.m12 * to_sheet.m21 < 0.0;
        if is_mirrored && own_place.is_none() {
            // Text in a mirrored shape can be read all the same.
            transform = about(Matrix::create_scale(-1.0, 1.0));
            area.x = size.width - area.x - area.width;
        }
        if properties.upright == Some(true) && own_place.is_none() {
            let turn = (transform * to_sheet).m12.atan2((transform * to_sheet).m11);
            if turn != 0.0 {
                transform = about(Matrix::create_rotation(-turn)) * transform;
                // The middle of the text goes around with the shape; only the text stays as it is.
                let middle = area.center() * about(Matrix::create_rotation(turn));
                let is_across = (turn.to_degrees().rem_euclid(180.0) - 90.0).abs() < 45.0;
                let (width, height) = if is_across { (area.height, area.width) } else { (area.width, area.height) };
                area = Rect::new(middle.x - width / 2.0, middle.y - height / 2.0, width, height);
            }
        }
        let input =
            TextInput { body, properties: &properties, styles: &styles, fonts: &context.theme.fonts, area, field };
        let layout = TextLayout::with_objects(&self.renderer.text, input, Some(&self.equations()));
        Some(LaidText { layout, properties, styles, transform, area, is_prompt })
    }

    /// What an empty placeholder asks for.
    fn prompt(&self, shape: &Shape) -> Option<TextBody> {
        if shape.diagram_point().is_some() {
            // Only the shapes of nodes have a text when that is empty.
            let mut text = TextBody::clone(shape.text.as_ref()?);
            text.paragraphs.truncate(1);
            text.insert(TextPosition::default(), "[Text]", None);
            return Some(text);
        }
        let placeholder = shape.placeholder.as_ref()?;
        if self.context.sheet.kind == SheetKind::Layout {
            // What slides with the layout have there.
            let text = match placeholder.kind {
                PlaceholderKind::Picture => "Picture",
                PlaceholderKind::ClipArt => "Online Image",
                PlaceholderKind::Chart => "Chart",
                PlaceholderKind::Table => "Table",
                PlaceholderKind::Diagram => "SmartArt",
                PlaceholderKind::Media => "Media",
                _ => return None,
            };
            return Some(TextBody::new(text));
        }
        let layout = self.context.bases(shape)[0];
        let own = layout.and_then(|layout| {
            let has_own = layout.placeholder.as_ref().is_some_and(|placeholder| placeholder.has_custom_prompt);
            layout.text.as_ref().filter(|_| has_own)
        });
        if let Some(own) = own {
            return Some(TextBody { properties: Arc::default(), ..TextBody::clone(own) });
        }
        let text = match placeholder.kind {
            kind if kind.is_title() => "Click to add title",
            PlaceholderKind::Subtitle => "Click to add subtitle",
            PlaceholderKind::Body if self.context.sheet.kind == SheetKind::Notes => "Click to add notes",
            PlaceholderKind::Body | PlaceholderKind::Object => "Click to add text",
            PlaceholderKind::Picture | PlaceholderKind::ClipArt => "Click to add a picture",
            PlaceholderKind::Chart => "Click to add a chart",
            PlaceholderKind::Table => "Click to add a table",
            PlaceholderKind::Diagram => "Click to add SmartArt",
            PlaceholderKind::Media => "Click to add a video",
            _ => return None,
        };
        Some(TextBody::new(text))
    }
}
