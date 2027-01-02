//! A whole shape: its fill, its outline, its content, its depth and its effects.

use super::effects::EffectInput;
use super::images::{Image, ImageCache, ImageContent, ImageSource};
use super::light::{normalized, Lighting, FRONT};
use super::paint::{crop, fill_brush, path_gradient, solid_brush, tile, PaintArea};
use super::scene::{rectangle_path, Group, Layer, Scene};
use super::solid::{Sides, Solid};
use super::stroke::stroke_path;
use crate::color::{ColorContext, Rgba};
use crate::fill::{Fill, RelativeInsets};
use crate::geometry::{build_geometry, PathCommand, PathFill, ShapeGeometry, ShapePath};
use crate::picture::{Blip, PictureEffect, PictureFill, PictureMode};
use crate::properties::{Appearance, Styled, ThemeContext};
use crate::three_d::{without_perspective, Scene3D, Shape3D};
use ferroui_geometry::{Matrix, Point, Rect, Size};
use ferroui_openxml::units::emu_to_pixels;
use ferroui_rendering_contracts::media::effects::{IEffect, ImmutableBlurEffect};
use ferroui_rendering_contracts::media::imaging::BitmapBlendingMode;
use ferroui_rendering_contracts::platform::{IGeometryImpl, IPlatformRenderInterface};
use std::borrow::Cow;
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
        let read = |image: Image| self.images.with_effects(&image, &blip.effects, colors, self.render);
        // The vector form is the better one where there is a reader for it.
        let svg = blip.svg().and_then(|id| self.source.image(id)).and_then(read);
        if svg.as_ref().is_some_and(|content| matches!(content, ImageContent::Vector(..))) {
            return svg;
        }
        blip.embed.as_deref().or(blip.link.as_deref()).and_then(|id| self.source.image(id)).and_then(read)
    }

    /// The size that a picture has where nothing stretches it, in device-independent pixels.
    pub(super) fn natural_size(&self, blip: &Blip, content: &ImageContent) -> Size {
        let image = || self.source.image(blip.embed.as_deref().or(blip.link.as_deref())?);
        match content {
            ImageContent::Vector(_, size) => Some(*size),
            ImageContent::Bitmap(_) => image().and_then(|image| self.images.natural_size(&image, self.render)),
        }
        .unwrap_or_else(|| content.size())
    }

    /// Draws a shape.
    pub fn shape(&self, input: &ShapeInput<'_>) -> Scene {
        let appearance = input.appearance;
        let bounds = Rect::new(0.0, 0.0, input.size.width, input.size.height);
        let fill = appearance.fill.as_ref().filter(|fill| fill.value != Fill::None);
        let line = appearance.line.as_ref().filter(|line| line.value.is_visible());
        let solid = appearance.shape.as_deref().filter(|shape| !shape.is_flat());
        let camera = appearance.scene.as_deref();
        let (elevation, depth) =
            solid.map_or((0.0, 0.0), |shape| (emu_to_pixels(shape.elevation), emu_to_pixels(shape.depth)));
        let seen = camera.map(|camera| Seen::new(camera, bounds, elevation, depth)).unwrap_or_default();
        let lighting = (solid.is_some() || seen.face.is_some())
            .then(|| {
                let material = appearance.shape.as_ref().and_then(|shape| shape.material.as_deref());
                Lighting::new(camera.unwrap_or(&Scene3D::default()), material)
            })
            .flatten();

        // Upright fills need to know how the shape is turned.
        let rotation = Some(input.transform).filter(|matrix| matrix.m12 != 0.0 || matrix.m21 != 0.0);
        let mut face = Scene::new();
        let normal = if seen.is_back { [0.0, 0.0, -1.0] } else { FRONT };
        let lit = |styled: Option<&Fill>, placeholder: Option<Rgba>| match (styled, &lighting) {
            (Some(fill), Some(lighting)) => {
                Some(fill.with_colors(&self.context.colors(placeholder), |color| lighting.face(normal, color)))
            }
            (fill, _) => fill.cloned(),
        };
        let is_wireframe =
            solid.is_some_and(|shape| shape.depth > 0 && shape.material.as_deref() == Some("legacyWireframe"));
        let fill = fill.filter(|_| !is_wireframe).map(|fill| Styled {
            value: lit(Some(&fill.value), fill.placeholder).unwrap_or(Fill::None),
            placeholder: fill.placeholder,
        });
        let bent: Cow<'_, ShapeGeometry> = match seen.bend {
            Some(bend) => {
                let paths = input.geometry.paths.iter().map(|path| path.transformed(bend)).collect();
                Cow::Owned(ShapeGeometry { paths, ..input.geometry.clone() })
            }
            None => Cow::Borrowed(input.geometry),
        };
        let turn = input.transform.m12.atan2(input.transform.m11);
        // An inner shadow is on the fill and below the line.
        let inner = appearance.effects.as_ref().filter(|effects| effects.value.inner_shadow.is_some());
        let mut edges = Scene::new();
        for path in bent.paths.iter().filter(|_| !is_wireframe) {
            if let Some(fill) = fill.as_ref().filter(|_| path.fill != PathFill::None) {
                self.fill_path(&mut face, path, fill, bounds, (rotation, seen.bend));
                // The colors of a picture stay, so that less light is a shadow over it.
                let dark = lighting.as_ref().map_or(0.0, |lighting| 1.0 - lighting.on(normal).0);
                if let (Fill::Picture(_), true) = (&fill.value, dark > 0.0) {
                    let shadow = solid_brush(Rgba { alpha: dark, ..Rgba::BLACK });
                    face.geometry(&path.to_geometry(self.render), Some(shadow), None);
                }
            }
            if let Some(line) = line.filter(|_| path.is_stroked) {
                let colors = self.context.colors(line.placeholder);
                let target = path.bounds().unwrap_or(bounds);
                let area = PaintArea { target, rotation, ..PaintArea::new(bounds) };
                let brush = lit(line.value.fill.as_ref(), line.placeholder);
                if let Some(brush) = brush.and_then(|fill| fill_brush(self, &fill, &colors, &area)) {
                    let scene = if inner.is_some() { &mut edges } else { &mut face };
                    stroke_path(scene, self.render, path, &line.value, &brush);
                }
            }
        }
        if let (Some(effects), Some(fill)) = (inner, &fill) {
            let filled: Vec<&ShapePath> = bent.paths.iter().filter(|path| path.fill != PathFill::None).collect();
            if !filled.is_empty() {
                let alpha = match &fill.value {
                    Fill::Solid(color) => color.resolve(&self.context.colors(fill.placeholder)).alpha,
                    _ => 1.0,
                };
                let outline = build_geometry(self.render, filled, true);
                self.inner_shadow(&mut face, effects, &outline, alpha, turn);
            }
        }
        face.append(&edges);
        if let Some(shape) = solid.filter(|_| !is_wireframe && !seen.is_back) {
            self.bevel(&mut face, (input, &bent.paths), shape, lighting.as_ref(), seen.bend);
        }
        let mut body = Scene::new();
        if let (Some(_), Some(camera)) = (solid.filter(|shape| shape.depth > 0), camera) {
            self.sides(&mut body, input, &seen, (camera, depth), lighting.as_ref(), is_wireframe);
        }
        match seen.flat {
            Some(matrix) => body.transformed(&Rc::new(face), matrix),
            None => body.append(&face),
        }

        // The text has the effects of a shape that is nothing but its text.
        let content = input.content.clone().filter(|_| !(seen.is_back && depth > 0.0));
        let mut content = content.map(|content| match seen.face {
            Some(matrix) => {
                let mut turned = Scene::new();
                turned.bent(&content, matrix, self.render);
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
            let filled: Vec<ShapePath> = input
                .geometry
                .paths
                .iter()
                .filter(|path| path.fill != PathFill::None)
                .map(|path| seen.face.map_or_else(|| path.clone(), |matrix| path.transformed(matrix)))
                .collect();
            let outline = (fill.is_some() && !filled.is_empty()).then(|| build_geometry(self.render, &filled, true));
            let is_solid = solid.is_some();
            body = self.apply_effects(body, &EffectInput { bounds, outline, turn, is_solid, effects });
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
        (rotation, bend): (Option<Matrix>, Option<Matrix>),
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
                let clip = (bend.is_some() || !is_rectangle(path, bounds)).then_some(&geometry);
                self.picture_fill(scene, picture, &colors, bounds, clip, (rotation, bend));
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
        (rotation, bend): (Option<Matrix>, Option<Matrix>),
    ) {
        let Some(content) = self.picture_in(&picture.blip, colors) else { return };
        // An upright picture covers the turned shape.
        let (area, turn_back) = match rotation.and_then(|rotation| Some((rotation, rotation.try_invert()?))) {
            Some((rotation, back)) => (area.transform_to_aabb(rotation), Some(back)),
            None => (area, None),
        };
        let mut drawn = Scene::new();
        if let Some((first, _)) = tile(picture, self.natural_size(&picture.blip, &content), area) {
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
        if let Some(bend) = bend {
            let mut bent = Scene::new();
            bent.bent(&Rc::new(drawn), bend, self.render);
            drawn = bent;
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
    fn sides(
        &self,
        scene: &mut Scene,
        input: &ShapeInput<'_>,
        seen: &Seen,
        (camera, depth): (&Scene3D, f64),
        lighting: Option<&Lighting>,
        is_wireframe: bool,
    ) {
        let (face, back) = (seen.front.unwrap_or(Matrix::IDENTITY), seen.rear.unwrap_or(Matrix::IDENTITY));
        let Appearance { shape, line, fill, .. } = input.appearance;
        let own = shape.as_ref().and_then(|shape| shape.depth_color.as_ref());
        let of_fill = |fill: &Fill, placeholder: Option<Rgba>| {
            let colors = self.context.colors(placeholder);
            match fill {
                Fill::Solid(color) => Some(color.resolve(&colors)),
                Fill::Gradient(gradient) => gradient.stops.last().map(|stop| stop.color.resolve(&colors)),
                _ => None,
            }
        };
        // The sides have the color of the line, where there is one.
        let color = own
            .map(|color| color.resolve(&self.context.colors(None)))
            .or_else(|| {
                let line = line.as_ref().filter(|line| line.value.is_visible())?;
                of_fill(line.value.fill.as_ref()?, line.placeholder)
            })
            .or_else(|| fill.as_ref().and_then(|fill| of_fill(&fill.value, fill.placeholder)))
            .unwrap_or(Rgba { red: 0.6, green: 0.6, blue: 0.6, alpha: 1.0 });
        let solid = Solid::new(&input.geometry.paths, 0.07);
        if is_wireframe {
            let line = crate::line::Line { width: Some(9_525), ..crate::line::Line::default() };
            stroke_path(scene, self.render, &solid.wires(face, back), &line, &solid_brush(color));
            return;
        }
        let sides = Sides {
            face,
            back,
            depth,
            view: camera.axes().map(|axis| axis[2]),
            is_back_seen: seen.is_back,
            color: &|normal, is_curved| lighting.map_or(color, |lighting| lighting.shade(normal, is_curved, color)),
        };
        solid.draw_sides(scene, self.render, &sides);
    }

    /// Draws the light and the dark sides of a bevelled edge, and the contour.
    fn bevel(
        &self,
        scene: &mut Scene,
        (input, paths): (&ShapeInput<'_>, &[ShapePath]),
        shape: &Shape3D,
        lighting: Option<&Lighting>,
        bend: Option<Matrix>,
    ) {
        let filled: Vec<&ShapePath> = paths.iter().filter(|path| path.fill != PathFill::None).collect();
        if filled.is_empty() {
            return;
        }
        let bevel = shape.top_bevel.filter(|bevel| bevel.width > 0 && bevel.height > 0);
        if let (Some(bevel), Some(lighting)) = (bevel, lighting) {
            let color = match &input.appearance.fill {
                Some(Styled { value: Fill::Solid(color), placeholder }) => {
                    color.resolve(&self.context.colors(*placeholder))
                }
                _ => Rgba { red: 0.5, green: 0.5, blue: 0.5, alpha: 1.0 },
            };
            let width = emu_to_pixels(bevel.width).min(input.size.width.min(input.size.height) / 2.0);
            let height = emu_to_pixels(bevel.height);
            let solid = Solid::new(&input.geometry.paths, 0.25);
            let bend = bend.unwrap_or(Matrix::IDENTITY);
            let cover = |normal| lighting.cover(normal, color);
            if !solid.draw_bevel(scene, self.render, (bevel.kind, width, height), bend, &cover) {
                // An edge that is wider than the curves of the outline: light and dark that fade out.
                let outline = build_geometry(self.render, filled.iter().copied(), true);
                let slope = height / width;
                for [x, y] in [[0.0, -1.0], [-1.0, 0.0], [1.0, 0.0], [0.0, 1.0]] {
                    let color = cover(normalized([x * slope, y * slope, 1.0]));
                    let shift = Point::new(-x * width * 0.5, -y * width * 0.5);
                    scene.group(self.inside_shadow(&outline, shift, width * 0.5, color));
                }
            }
        }
        if shape.contour_width > 0 {
            let colors = self.context.colors(None);
            let color = shape.contour_color.as_ref().map_or(Rgba::BLACK, |color| color.resolve(&colors));
            let line = crate::line::Line { width: Some(shape.contour_width), ..crate::line::Line::default() };
            for path in filled {
                stroke_path(scene, self.render, path, &line, &solid_brush(color));
            }
        }
    }
}

/// Where a camera sees a shape.
#[derive(Default)]
struct Seen {
    /// What is seen from the front or from behind: the face or the back.
    face: Option<Matrix>,
    /// The same without its perspective, which `bend` adds before it.
    flat: Option<Matrix>,
    bend: Option<Matrix>,
    front: Option<Matrix>,
    rear: Option<Matrix>,
    is_back: bool,
}

impl Seen {
    fn new(camera: &Scene3D, bounds: Rect, elevation: f64, depth: f64) -> Self {
        let front = camera.projection(bounds, -elevation);
        let rear = camera.projection(bounds, depth - elevation);
        let center = bounds.center();
        let is_back = front.is_some_and(|front| {
            let front = without_perspective(front, center);
            front.m11 * front.m22 - front.m12 * front.m21 < 0.0
        });
        let face = if is_back { rear } else { front };
        let flat = face.map(|face| without_perspective(face, center));
        let bend = face.filter(Matrix::contains_perspective).and_then(|face| Some(face * flat?.try_invert()?));
        Self { face, flat, bend, front, rear, is_back }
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
