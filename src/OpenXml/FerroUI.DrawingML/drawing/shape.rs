//! A whole shape: its fill, its outline, its content, its depth and its effects.

use super::effects::EffectInput;
use super::images::{Image, ImageCache, ImageContent, ImageSource};
use super::paint::{crop, fill_brush, path_gradient, solid_brush, tile, PaintArea};
use super::scene::{rectangle_path, Group, Layer, Scene};
use super::stroke::stroke_path;
use crate::color::{ColorContext, Rgba};
use crate::fill::{Fill, RelativeInsets};
use crate::geometry::{build_geometry, PathCommand, PathFill, ShapeGeometry, ShapePath};
use crate::picture::{Blip, PictureEffect, PictureFill, PictureMode};
use crate::properties::{Appearance, Styled, ThemeContext};
use crate::three_d::{Scene3D, Shape3D};
use ferroui_geometry::{Matrix, Point, Rect, Size};
use ferroui_openxml::units::emu_to_pixels;
use ferroui_rendering_contracts::media::effects::{IEffect, ImmutableBlurEffect};
use ferroui_rendering_contracts::media::imaging::BitmapBlendingMode;
use ferroui_rendering_contracts::platform::{IGeometryImpl, IPlatformRenderInterface};
use std::rc::Rc;
use std::sync::Arc;

/// What shapes are drawn with: a render backend, the images of the part they are in, and the theme.
#[derive(Clone, Copy)]
pub struct Painter<'a> {
    pub render: &'a dyn IPlatformRenderInterface,
    pub images: &'a ImageCache,
    pub source: &'a dyn ImageSource,
    pub context: ThemeContext<'a>,
}

/// A shape to draw, in coordinates whose origin is its top left corner.
#[derive(Clone)]
pub struct ShapeInput<'a> {
    pub size: Size,
    pub geometry: &'a ShapeGeometry,
    pub appearance: &'a Appearance,
    /// The text of the shape or the children of a group, over its fill. Effects apply to it too
    /// when the shape itself has neither a fill nor a line.
    pub content: Option<Rc<Scene>>,
    /// The transform from the shape to the slide, for what does not turn with the shape.
    pub transform: Matrix,
}

impl Painter<'_> {
    /// The image of a picture with the effects on its colors. `None` when it is missing or cannot
    /// be read.
    pub fn picture(&self, blip: &Blip) -> Option<ImageContent> {
        self.picture_in(blip, &self.context.colors(None))
    }

    /// A picture whose effects have the colors of a style of the theme.
    pub fn picture_in(&self, blip: &Blip, colors: &ColorContext<'_>) -> Option<ImageContent> {
        // The vector form is the better one where there is a reader for it.
        let svg = blip.svg().and_then(|id| self.source.image(id)).and_then(|image| {
            self.images.decode(&image, self.render).filter(|content| matches!(content, ImageContent::Vector(..)))
        });
        if svg.is_some() {
            return svg;
        }
        let image: Image = blip.embed.as_deref().or(blip.link.as_deref()).and_then(|id| self.source.image(id))?;
        self.images.with_effects(&image, &blip.effects, colors, self.render)
    }

    /// Draws a shape.
    pub fn shape(&self, input: &ShapeInput<'_>) -> Scene {
        let appearance = input.appearance;
        let bounds = Rect::new(0.0, 0.0, input.size.width, input.size.height);
        let fill = appearance.fill.as_ref().filter(|fill| fill.value != Fill::None);
        let line = appearance.line.as_ref().filter(|line| line.value.is_visible());
        let flat = appearance.shape.as_deref().is_none_or(Shape3D::is_flat);
        let camera = appearance.scene.as_deref();

        let mut body = Scene::new();
        let projection = camera.and_then(|camera| camera.projection(bounds, 0.0));
        let geometry: std::borrow::Cow<'_, ShapeGeometry> = match &projection {
            Some(matrix) => std::borrow::Cow::Owned(projected(input.geometry, *matrix)),
            None => std::borrow::Cow::Borrowed(input.geometry),
        };
        // The face as it is seen, which the fill is spread over.
        let face = projection.map_or(bounds, |matrix| bounds.transform_to_aabb(matrix));
        if let (false, Some(shape)) = (flat, appearance.shape.as_deref()) {
            self.depth(&mut body, input, shape, camera, bounds);
        }
        // Upright fills need to know how the shape is turned.
        let rotation = Some(input.transform).filter(|matrix| matrix.m12 != 0.0 || matrix.m21 != 0.0);
        for path in &geometry.paths {
            if let Some(fill) = fill.filter(|_| path.fill != PathFill::None) {
                self.fill_path(&mut body, path, fill, face, rotation);
            }
            if let Some(line) = line.filter(|_| path.is_stroked) {
                let colors = self.context.colors(line.placeholder);
                let target = path.bounds().unwrap_or(bounds);
                let area = PaintArea { target, rotation, ..PaintArea::new(face) };
                if let Some(brush) = line.value.fill.as_ref().and_then(|fill| fill_brush(self, fill, &colors, &area)) {
                    stroke_path(&mut body, self.render, path, &line.value, &brush);
                }
            }
        }
        if let (false, Some(shape)) = (flat, appearance.shape.as_deref()) {
            self.bevel(&mut body, &geometry, shape, camera);
        }

        // The text has the effects of a shape that is nothing but its text.
        let mut content = input.content.clone().map(|content| match projection {
            Some(matrix) => {
                let mut turned = Scene::new();
                turned.transformed(&content, affine(matrix, bounds.center()));
                Rc::new(turned)
            }
            None => content,
        });
        if body.is_empty() {
            if let Some(content) = content.take() {
                body.append(&content);
            }
        }
        if let Some(effects) = appearance.effects.as_ref().filter(|_| !body.is_empty()) {
            let filled: Vec<&ShapePath> = geometry.paths.iter().filter(|path| path.fill != PathFill::None).collect();
            let outline = (fill.is_some() && !filled.is_empty()).then(|| build_geometry(self.render, filled, true));
            let turn = input.transform.m12.atan2(input.transform.m11);
            body = self.apply_effects(body, &EffectInput { bounds, outline, turn, effects });
        }
        if let Some(content) = content {
            body.append(&content);
        }
        body
    }

    fn fill_path(
        &self,
        scene: &mut Scene,
        path: &ShapePath,
        fill: &Styled<Fill>,
        bounds: Rect,
        rotation: Option<Matrix>,
    ) {
        let Some(target) = path.bounds() else { return };
        let geometry = path.to_geometry(self.render);
        let colors = self.context.colors(fill.placeholder);
        let shade = match path.fill {
            PathFill::Lighten => Some(Rgba { alpha: 0.4, ..Rgba::WHITE }),
            PathFill::LightenLess => Some(Rgba { alpha: 0.2, ..Rgba::WHITE }),
            PathFill::Darken => Some(Rgba { alpha: 0.4, ..Rgba::BLACK }),
            PathFill::DarkenLess => Some(Rgba { alpha: 0.2, ..Rgba::BLACK }),
            PathFill::None | PathFill::Normal => None,
        };
        match (&fill.value, shade) {
            (Fill::Solid(color), Some(shade)) => {
                let color = color.resolve(&colors);
                let mix = |from: f64, to: f64| from + (to - from) * shade.alpha;
                let color = Rgba {
                    red: mix(color.red, shade.red),
                    green: mix(color.green, shade.green),
                    blue: mix(color.blue, shade.blue),
                    alpha: color.alpha,
                };
                scene.geometry(&geometry, Some(solid_brush(color)), None);
                return;
            }
            (Fill::Picture(picture), _) => {
                let rotation = rotation.filter(|_| picture.rotates_with_shape == Some(false));
                let clip = (!is_rectangle(path, bounds)).then_some(&geometry);
                self.picture_fill(scene, picture, &colors, bounds, clip, rotation);
            }
            (value, _) => {
                let area = PaintArea { bounds, target, rotation, outline: Some(path) };
                let image = match value {
                    Fill::Gradient(gradient) => path_gradient(self, gradient, &colors, &area),
                    _ => None,
                };
                if let Some((bitmap, source)) = image {
                    let mut drawn = Scene::new();
                    drawn.image(&bitmap, source, bounds);
                    if is_rectangle(path, bounds) {
                        scene.append(&drawn);
                    } else {
                        let (clip, content) = (Some(Arc::clone(&geometry)), Rc::new(drawn));
                        scene.group(Group { clip, content, ..Group::default() });
                    }
                } else if let Some(brush) = fill_brush(self, value, &colors, &area) {
                    scene.geometry(&geometry, Some(brush), None);
                }
            }
        }
        if let Some(shade) = shade {
            scene.geometry(&geometry, Some(solid_brush(shade)), None);
        }
    }

    /// Draws a picture over an area, inside `clip`.
    fn picture_fill(
        &self,
        scene: &mut Scene,
        picture: &PictureFill,
        colors: &ColorContext<'_>,
        area: Rect,
        clip: Option<&Arc<dyn IGeometryImpl>>,
        rotation: Option<Matrix>,
    ) {
        let Some(content) = self.picture_in(&picture.blip, colors) else { return };
        // An upright picture covers the turned shape.
        let (area, turn_back) = match rotation.and_then(|rotation| Some((rotation, rotation.try_invert()?))) {
            Some((rotation, back)) => (area.transform_to_aabb(rotation), Some(back)),
            None => (area, None),
        };
        let mut drawn = Scene::new();
        if let Some((first, _)) = tile(picture, content.size(), area) {
            self.tiles(&mut drawn, picture, &content, colors, first, area);
        } else {
            let insets = match picture.mode {
                Some(PictureMode::Stretch(insets)) => insets,
                _ => RelativeInsets::ZERO,
            };
            place(&mut drawn, self.render, &content, picture.crop, insets.within(area));
        }
        let opacity = picture.blip.opacity();
        let radius = picture.blip.effects.iter().find_map(|effect| match effect {
            PictureEffect::Blur(radius) => Some(emu_to_pixels(*radius)),
            _ => None,
        });
        let effect = radius
            .filter(|radius| *radius > 0.0)
            .map(|radius| Rc::new(ImmutableBlurEffect::new(radius)) as Rc<dyn IEffect>);
        if let Some(back) = turn_back {
            let mut turned = Scene::new();
            turned.transformed(&Rc::new(drawn), back);
            drawn = turned;
        }
        if clip.is_none() && opacity >= 1.0 && effect.is_none() {
            scene.append(&drawn);
            return;
        }
        scene.group(Group {
            clip: clip.cloned(),
            layer: (opacity < 1.0).then_some(Layer { blend: BitmapBlendingMode::SourceOver, opacity }),
            effect,
            content: Rc::new(drawn),
            ..Group::default()
        });
    }

    fn tiles(
        &self,
        scene: &mut Scene,
        picture: &PictureFill,
        content: &ImageContent,
        colors: &ColorContext<'_>,
        first: Rect,
        area: Rect,
    ) {
        if let ImageContent::Bitmap(_) = content {
            let fill = Fill::Picture(Box::new(PictureFill { crop: picture.crop, ..picture.clone() }));
            // The brush covers a rectangle at the origin: where a tile begins does not depend on
            // how a backend places an absolute rectangle then.
            let local = Rect::new(0.0, 0.0, area.width, area.height);
            if let Some(brush) = fill_brush(self, &fill, colors, &PaintArea::new(local)) {
                let mut tiled = Scene::new();
                tiled.geometry(&rectangle_path(local).to_geometry(self.render), Some(brush), None);
                scene.transformed(&Rc::new(tiled), Matrix::create_translation(area.x, area.y));
            }
            return;
        }
        // The commands of a vector image are drawn for every tile, up to a number that no real
        // document has.
        const MAXIMUM: f64 = 64.0;
        let count = |from: f64, to: f64, size: f64| (((to - from) / size).ceil()).clamp(0.0, MAXIMUM) as i32;
        let start = |first: f64, from: f64, size: f64| first - ((first - from) / size).ceil() * size;
        let (left, top) = (start(first.x, area.x, first.width), start(first.y, area.y, first.height));
        for row in 0..count(top, area.bottom(), first.height) {
            for column in 0..count(left, area.right(), first.width) {
                let target = Rect::new(
                    left + f64::from(column) * first.width,
                    top + f64::from(row) * first.height,
                    first.width,
                    first.height,
                );
                place(scene, self.render, content, picture.crop, target);
            }
        }
    }

    /// Draws what is behind the face of a shape that has a depth.
    fn depth(
        &self,
        scene: &mut Scene,
        input: &ShapeInput<'_>,
        shape: &Shape3D,
        camera: Option<&Scene3D>,
        bounds: Rect,
    ) {
        let Some(camera) = camera else { return };
        let depth = emu_to_pixels(shape.depth);
        let (Some(front), Some(back)) =
            (camera.projection(bounds, 0.0).or(Some(Matrix::IDENTITY)), camera.projection(bounds, depth))
        else {
            return;
        };
        let center = bounds.center();
        let (from, to) = (center * front, center * back);
        let length = f64::hypot(to.x - from.x, to.y - from.y);
        if depth <= 0.0 || length < 0.5 {
            return;
        }
        let colors: ColorContext<'_> = self.context.colors(None);
        let color = match (&shape.depth_color, &input.appearance.fill) {
            (Some(color), _) => color.resolve(&colors),
            (None, Some(Styled { value: Fill::Solid(color), placeholder })) => {
                color.resolve(&self.context.colors(*placeholder))
            }
            _ => Rgba { red: 0.6, green: 0.6, blue: 0.6, alpha: 1.0 },
        };
        // The sides are darker than the face: less light falls on them.
        let side = |factor: f64| {
            solid_brush(Rgba {
                red: color.red * factor,
                green: color.green * factor,
                blue: color.blue * factor,
                alpha: color.alpha,
            })
        };
        let paths = |matrix: Matrix| {
            let geometry = projected(input.geometry, matrix);
            let filled: Vec<ShapePath> = geometry
                .paths
                .into_iter()
                .filter(|path| path.is_extrusion_allowed && path.fill != PathFill::None)
                .collect();
            build_geometry(self.render, &filled, true)
        };
        let steps = length.ceil().min(96.0);
        for step in (1..=steps as u32).rev() {
            let t = f64::from(step) / steps;
            let Some(matrix) = camera.projection(bounds, depth * t) else { break };
            scene.geometry(&paths(matrix), Some(side(0.78 - 0.18 * t)), None);
        }
    }

    /// Draws the light and the dark sides of a bevelled edge, and the contour.
    fn bevel(&self, scene: &mut Scene, geometry: &ShapeGeometry, shape: &Shape3D, camera: Option<&Scene3D>) {
        let filled: Vec<&ShapePath> = geometry.paths.iter().filter(|path| path.fill != PathFill::None).collect();
        if filled.is_empty() {
            return;
        }
        let outline = build_geometry(self.render, filled, true);
        if let Some(bevel) = shape.top_bevel.filter(|bevel| bevel.width > 0 && bevel.height > 0) {
            let light = camera.map_or(Point::new(0.0, -1.0), Scene3D::light_vector);
            let width = emu_to_pixels(bevel.width);
            let shift = width * 0.5;
            let strength = (emu_to_pixels(bevel.height) / width).clamp(0.3, 1.0);
            let lit = Rgba { alpha: 0.55 * strength, ..Rgba::WHITE };
            let dark = Rgba { alpha: 0.45 * strength, ..Rgba::BLACK };
            let toward = |factor: f64| Point::new(-light.x * shift * factor, -light.y * shift * factor);
            scene.group(self.inside_shadow(&outline, toward(-1.0), width, dark));
            scene.group(self.inside_shadow(&outline, toward(1.0), width, lit));
        }
        if shape.contour_width > 0 {
            let colors = self.context.colors(None);
            let color = shape.contour_color.as_ref().map_or(Rgba::BLACK, |color| color.resolve(&colors));
            let line = crate::line::Line { width: Some(shape.contour_width), ..crate::line::Line::default() };
            for path in geometry.paths.iter().filter(|path| path.fill != PathFill::None) {
                stroke_path(scene, self.render, path, &line, &solid_brush(color));
            }
        }
    }
}

/// Draws the part of an image that is left of a crop into a rectangle.
pub(crate) fn place(
    scene: &mut Scene,
    render: &dyn IPlatformRenderInterface,
    content: &ImageContent,
    insets: RelativeInsets,
    target: Rect,
) {
    let (source, drawn) = crop(insets, target);
    if drawn.width <= 0.0 || drawn.height <= 0.0 {
        return;
    }
    match content {
        ImageContent::Bitmap(bitmap) => {
            let size = bitmap.pixel_size();
            let (width, height) = (f64::from(size.width), f64::from(size.height));
            let source = Rect::new(source.x * width, source.y * height, source.width * width, source.height * height);
            scene.image(bitmap, source, drawn);
        }
        ImageContent::Vector(commands, size) => {
            let scale_x = drawn.width / (source.width * size.width).max(1e-9);
            let scale_y = drawn.height / (source.height * size.height).max(1e-9);
            let transform = Matrix::create_translation(-source.x * size.width, -source.y * size.height)
                * Matrix::create_scale(scale_x, scale_y)
                * Matrix::create_translation(drawn.x, drawn.y);
            let mut content = Scene::new();
            content.transformed(commands, transform);
            let clip = rectangle_path(drawn).to_geometry(render);
            scene.group(Group { clip: Some(clip), content: Rc::new(content), ..Group::default() });
        }
    }
}

/// Whether a path is exactly a rectangle, so that no clip is needed to fill it with a picture.
fn is_rectangle(path: &ShapePath, rect: Rect) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() < 0.01;
    let on_corner = |point: &Point| {
        (near(point.x, rect.x) || near(point.x, rect.right()))
            && (near(point.y, rect.y) || near(point.y, rect.bottom()))
    };
    let corners = path.commands.iter().filter(|command| !matches!(command, PathCommand::Close)).count();
    (4..=5).contains(&corners)
        && path.bounds().is_some_and(|bounds| near(bounds.width, rect.width) && near(bounds.height, rect.height))
        && path.commands.iter().all(|command| match command {
            PathCommand::MoveTo(point) | PathCommand::LineTo(point) => on_corner(point),
            PathCommand::CubicTo(..) => false,
            PathCommand::Close => true,
        })
}

/// The outlines as a camera sees them. A perspective keeps lines straight, and moves the control
/// points of a curve, which is close to the curve it makes.
fn projected(geometry: &ShapeGeometry, matrix: Matrix) -> ShapeGeometry {
    let mut result = geometry.clone();
    for path in &mut result.paths {
        *path = path.transformed(matrix);
    }
    result
}

/// The flat transform that is nearest to a projection at a point.
fn affine(matrix: Matrix, center: Point) -> Matrix {
    if !matrix.contains_perspective() {
        return matrix;
    }
    let (origin, x, y) =
        (center * matrix, Point::new(center.x + 1.0, center.y) * matrix, Point::new(center.x, center.y + 1.0) * matrix);
    Matrix::create_translation(-center.x, -center.y)
        * Matrix::new(x.x - origin.x, x.y - origin.y, y.x - origin.x, y.y - origin.y, origin.x, origin.y)
}
