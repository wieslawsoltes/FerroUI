//! Scenes in gray, and in black and white.

use super::images::change_pixels;
use super::scene::{DrawCommand, Group, Scene};
use super::solid_brush;
use crate::color::Rgba;
use ferroui_rendering_contracts::media::imaging::Bitmap;
use ferroui_rendering_contracts::media::immutable::{
    ImmutableDashStyle, ImmutableGradientStop, ImmutableImageBrush, ImmutableLinearGradientBrush, ImmutablePen,
    ImmutableRadialGradientBrush, ImmutableSolidColorBrush, ImmutableTransform,
};
use ferroui_rendering_contracts::media::{Color, IBrush, IImmutableBrush, IPen};
use ferroui_rendering_contracts::platform::IPlatformRenderInterface;
use std::rc::Rc;

/// The grays that colors become, from 0 for black to 1 for white: what was black gets the first one,
/// what was white the second one, and the others are between them. What is transparent stays so.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone(pub f64, pub f64);

impl Tone {
    pub const GRAY: Self = Self(0.0, 1.0);
    /// The lighter half of the grays.
    pub const LIGHT: Self = Self(0.5, 1.0);
    /// Light where the color is dark.
    pub const INVERSE: Self = Self(1.0, 0.0);
    pub const BLACK: Self = Self(0.0, 0.0);
    pub const WHITE: Self = Self(1.0, 1.0);

    fn of(self, color: Rgba) -> Rgba {
        let luma = 0.299 * color.red + 0.587 * color.green + 0.114 * color.blue;
        let value = self.0 + (self.1 - self.0) * luma.clamp(0.0, 1.0);
        Rgba { red: value, green: value, blue: value, alpha: color.alpha }
    }
}

/// What the colors of a drawing become.
struct Change<'a> {
    color: &'a dyn Fn(Rgba) -> Rgba,
    /// All colors become the same, apart from how much can be seen through them.
    is_flat: bool,
}

impl Change<'_> {
    fn of(&self, color: Color) -> Color {
        let unit = |channel: u8| f64::from(channel) / 255.0;
        let color = Rgba { red: unit(color.r), green: unit(color.g), blue: unit(color.b), alpha: unit(color.a) };
        (self.color)(color).to_color()
    }
}

/// The grays for each part of a drawing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tones {
    /// What is filled, and the shadows.
    pub fill: Tone,
    /// What is drawn with a pen.
    pub line: Tone,
    /// Letters.
    pub text: Tone,
    pub picture: Tone,
}

impl Tones {
    /// The same grays for everything.
    pub const fn all(tone: Tone) -> Self {
        Self { fill: tone, line: tone, text: tone, picture: tone }
    }
}

impl Scene {
    /// The same scene in other tones.
    pub fn toned(&self, tones: &Tones, render: &dyn IPlatformRenderInterface) -> Scene {
        fn change(tone: &Tone) -> impl Fn(Rgba) -> Rgba + '_ {
            |color| tone.of(color)
        }
        let all = [&tones.fill, &tones.line, &tones.text, &tones.picture];
        let maps = all.map(change);
        let [fill, line, text, picture] =
            std::array::from_fn(|index| Change { color: &maps[index], is_flat: all[index].0 == all[index].1 });
        self.changed([&fill, &line, &text, &picture], render)
    }

    /// The same scene in one color. What can be seen through stays so, as in a shadow.
    pub(super) fn in_color(&self, color: Rgba, render: &dyn IPlatformRenderInterface) -> Scene {
        let map = |own: Rgba| Rgba { alpha: own.alpha * color.alpha, ..color };
        self.changed([&Change { color: &map, is_flat: true }; 4], render)
    }

    /// The same scene with every color changed.
    pub(super) fn with_colors(&self, color: &dyn Fn(Rgba) -> Rgba, render: &dyn IPlatformRenderInterface) -> Scene {
        self.changed([&Change { color, is_flat: false }; 4], render)
    }

    /// The scene with other colors of what is filled, of lines, of letters and of pictures.
    fn changed(&self, changes: [&Change<'_>; 4], render: &dyn IPlatformRenderInterface) -> Scene {
        let [fill, line, text, picture] = changes;
        let mut out = Scene::new();
        for command in self.commands() {
            out.push(match command {
                DrawCommand::Geometry { geometry, brush, pen } => DrawCommand::Geometry {
                    geometry: geometry.clone(),
                    brush: brush.as_ref().map(|brush| toned_brush(brush, fill, render)),
                    pen: pen.as_ref().map(|pen| toned_pen(pen, line, render)),
                },
                DrawCommand::Image { bitmap, opacity, source, target } => DrawCommand::Image {
                    bitmap: toned_bitmap(bitmap, picture, render),
                    opacity: *opacity,
                    source: *source,
                    target: *target,
                },
                DrawCommand::Glyphs { run, brush, source } => DrawCommand::Glyphs {
                    run: run.clone(),
                    brush: toned_brush(brush, text, render),
                    source: source.clone(),
                },
                DrawCommand::Group(group) => DrawCommand::Group(Rc::new(Group {
                    content: Rc::new(group.content.changed(changes, render)),
                    ..Group::clone(group)
                })),
            });
        }
        out
    }
}

fn toned_bitmap(bitmap: &Rc<Bitmap>, change: &Change<'_>, render: &dyn IPlatformRenderInterface) -> Rc<Bitmap> {
    change_pixels(bitmap, render, change.color).map_or_else(|| Rc::clone(bitmap), Rc::new)
}

fn toned_pen(pen: &Rc<dyn IPen>, change: &Change<'_>, render: &dyn IPlatformRenderInterface) -> Rc<dyn IPen> {
    let brush = pen.brush().and_then(|brush| toned(&brush, change, render));
    let dashes =
        pen.dash_style().map(|style| Rc::new(ImmutableDashStyle::new(style.dashes().as_deref(), style.offset())));
    let Some(brush) = brush else { return Rc::clone(pen) };
    Rc::new(ImmutablePen::new(Some(brush), pen.thickness(), dashes, pen.line_cap(), pen.line_join(), pen.miter_limit()))
}

fn toned_brush(brush: &Rc<dyn IBrush>, change: &Change<'_>, render: &dyn IPlatformRenderInterface) -> Rc<dyn IBrush> {
    toned(brush, change, render).map_or_else(|| Rc::clone(brush), |brush| brush as Rc<dyn IBrush>)
}

/// A brush with other colors; `None` for one of a kind that no scene is made with.
fn toned(
    brush: &Rc<dyn IBrush>,
    change: &Change<'_>,
    render: &dyn IPlatformRenderInterface,
) -> Option<Rc<dyn IImmutableBrush>> {
    let opacity = brush.opacity();
    let matrix = |transform: Option<Rc<dyn ferroui_rendering_contracts::media::ITransform>>| {
        transform.map(|transform| Rc::new(ImmutableTransform::new(transform.value())))
    };
    let (transform, relative) = (matrix(brush.transform()), matrix(brush.relative_transform()));
    let origin = brush.transform_origin();
    if let Some(solid) = brush.as_solid_color_brush() {
        let color = change.of(solid.color());
        return Some(Rc::new(ImmutableSolidColorBrush::with_opacity(color, opacity)));
    }
    if let Some(gradient) = brush.as_gradient_brush() {
        let stops = gradient.gradient_stops();
        let stops: Vec<_> =
            stops.iter().map(|stop| ImmutableGradientStop::new(stop.offset(), change.of(stop.color()))).collect();
        if change.is_flat && stops.windows(2).all(|pair| pair[0].color().a == pair[1].color().a) {
            let color = stops.first()?.color();
            return Some(Rc::new(ImmutableSolidColorBrush::with_opacity(color, opacity)));
        }
        let spread = gradient.spread_method();
        if let Some(linear) = brush.as_linear_gradient_brush() {
            return Some(Rc::new(ImmutableLinearGradientBrush::new(
                &stops,
                opacity,
                transform,
                Some(origin),
                spread,
                Some(linear.start_point()),
                Some(linear.end_point()),
                relative,
            )));
        }
        let radial = brush.as_radial_gradient_brush()?;
        return Some(Rc::new(ImmutableRadialGradientBrush::new(
            &stops,
            opacity,
            transform,
            Some(origin),
            spread,
            Some(radial.center()),
            Some(radial.gradient_origin()),
            Some(radial.radius_x()),
            Some(radial.radius_y()),
            relative,
        )));
    }
    let (tile, image) = (brush.as_tile_brush()?, brush.as_image_brush()?);
    let bitmap = Rc::new(Bitmap::from_ref(&image.source()?.clone_bitmap_ref()?));
    // A fill of one tone has no pattern or picture either.
    if change.is_flat {
        return Some(solid_brush(Rgba { alpha: opacity, ..(change.color)(Rgba::BLACK) }));
    }
    Some(Rc::new(ImmutableImageBrush::new(
        Some(toned_bitmap(&bitmap, change, render)),
        tile.alignment_x(),
        tile.alignment_y(),
        Some(tile.destination_rect()),
        opacity,
        transform,
        origin,
        Some(tile.source_rect()),
        tile.stretch(),
        tile.tile_mode(),
        relative,
    )))
}
