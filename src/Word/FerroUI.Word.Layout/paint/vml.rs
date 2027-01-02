//! Painting of VML, the drawing language of older files.

use super::ink::Ground;
use super::Area;
use super::Sheet;
use crate::vml::{
    angle, body_of, box_of_points, fraction, geometry, is_on, length, pair, preset_name,
    type_number, Described,
};
use ferroui_document_text::{LineOptions, ParagraphSource, Run, RunContent, RunStyle};
use ferroui_drawingml::color::{DrawingColor, Rgba, TransformKind};
use ferroui_drawingml::drawing::{fill_brush, line_pen, PaintArea, Scene, ShapeInput};
use ferroui_drawingml::effect::{Effects, OuterShadow};
use ferroui_drawingml::fill::{
    Fill, GradientFill, GradientKind, GradientPath, GradientStop, RelativeInsets, TileFlip,
};
use ferroui_drawingml::geometry::{PathCommand, ShapeGeometry, ShapePath};
use ferroui_drawingml::line::{
    ArrowKind, ArrowSize, CompoundLine, Line, LineCap, LineDash, LineEnd, LineJoin,
};
use ferroui_drawingml::picture::{Alignment, Blip, PictureEffect, PictureFill, PictureMode};
use ferroui_drawingml::properties::{Appearance, Geometry, Styled};
use ferroui_geometry::{Matrix, Point, Rect, Size};
use ferroui_openxml::{Element, Ns};
use ferroui_rendering_contracts::media::{GlyphInfoList, GlyphRun};
use ferroui_rendering_contracts::platform::IGeometryImpl;
use ferroui_rendering_contracts::utilities::ReadOnlyMemory;
use ferroui_word_model::docx::VmlStyle;
use ferroui_word_model::element_story;
use std::rc::Rc;
use std::sync::Arc;

/// The place of a shape and the types it can refer to.
#[derive(Clone, Copy)]
struct Scope<'a> {
    content: &'a Element,
    ground: Ground,
}

impl<'a> Scope<'a> {
    fn describe(&self, shape: &'a Element) -> Described<'a> {
        let wanted = shape.attr("type").and_then(|name| name.strip_prefix('#'));
        let is_type =
            |element: &&Element| element.is(Ns::V, "shapetype") && element.attr("id") == wanted;
        fn find<'a>(
            element: &'a Element,
            is_type: &dyn Fn(&&Element) -> bool,
        ) -> Option<&'a Element> {
            let own = element.elements().find(is_type);
            own.or_else(|| {
                element
                    .elements()
                    .filter(|child| child.is(Ns::V, "group"))
                    .find_map(|group| find(group, is_type))
            })
        }
        Described {
            shape,
            base: wanted.and_then(|_| find(self.content, &is_type)),
        }
    }
}

/// A colour of VML: a number, a name or a change of another colour, with the index of a palette
/// behind it.
fn color(value: &str, base: Option<Rgba>) -> Option<Rgba> {
    let value = value.split('[').next().unwrap_or_default().trim();
    if let Some(digits) = value.strip_prefix('#') {
        let number = u32::from_str_radix(digits, 16).ok()?;
        let number = match digits.len() {
            3 => ((number & 0xF00) * 0x1100) | ((number & 0xF0) * 0x110) | ((number & 0xF) * 0x11),
            _ => number,
        };
        return Some(Rgba::from_rgb(number));
    }
    if let Some((_, change)) = value.split_once(' ') {
        let (name, amount) = change.strip_suffix(')')?.split_once('(')?;
        let part = amount.trim().parse::<f64>().ok()? / 255.0;
        let base = base?;
        let mix = |one: f64| match name {
            "darken" => one * part,
            "lighten" => 1.0 - (1.0 - one) * part,
            _ => one,
        };
        return Some(Rgba {
            red: mix(base.red),
            green: mix(base.green),
            blue: mix(base.blue),
            alpha: base.alpha,
        });
    }
    let name = match value.to_ascii_lowercase().as_str() {
        "window" | "infobackground" => "white".to_owned(),
        "windowtext" | "buttontext" | "infotext" | "menutext" => "black".to_owned(),
        "buttonface" | "3dface" | "threedface" | "menu" => "silver".to_owned(),
        "buttonshadow" | "threedshadow" | "graytext" => "gray".to_owned(),
        name => name.to_owned(),
    };
    let known = ferroui_drawingml::color::preset_color(&name)?;
    Some(Rgba::from_rgb(u32::from_be_bytes([
        0, known.r, known.g, known.b,
    ])))
}

fn drawing_color(color: Rgba, opacity: f64) -> DrawingColor {
    let bytes = color.to_color();
    let plain = DrawingColor::rgb(u32::from_be_bytes([0, bytes.r, bytes.g, bytes.b]));
    if opacity >= 1.0 {
        plain
    } else {
        plain.with(
            TransformKind::Alpha,
            (opacity.max(0.0) * 100_000.0).round() as i32,
        )
    }
}

fn mix(one: Rgba, other: Rgba, part: f64) -> Rgba {
    let mix = |one: f64, other: f64| one + (other - one) * part;
    Rgba {
        red: mix(one.red, other.red),
        green: mix(one.green, other.green),
        blue: mix(one.blue, other.blue),
        alpha: 1.0,
    }
}

fn solid(color: Rgba, opacity: f64) -> Fill {
    Fill::Solid(drawing_color(color, opacity))
}

fn fill_of(shape: Described<'_>, usual: bool) -> Option<Fill> {
    let on = shape.part("fill", "on").or_else(|| shape.attr("filled"));
    if !is_on(on, usual) {
        return None;
    }
    let value = shape
        .part("fill", "color")
        .or_else(|| shape.attr("fillcolor"));
    let first = value
        .and_then(|value| color(value, None))
        .unwrap_or(Rgba::WHITE);
    let part = |name: &str| shape.part("fill", name);
    let opacity = part("opacity").and_then(fraction).unwrap_or(1.0);
    let kind = part("type").unwrap_or("solid");
    if matches!(kind, "frame" | "tile" | "pattern") {
        let picture = shape.child("fill").and_then(|fill| {
            fill.attributes
                .iter()
                .find(|attribute| &*attribute.local == "id" && attribute.ns != Ns::NONE)
        });
        let Some(picture) = picture else {
            return Some(solid(first, opacity));
        };
        let mut blip = Blip::embedded(&*picture.value);
        if opacity < 1.0 {
            blip.effects
                .push(PictureEffect::Opacity((opacity * 100_000.0) as i32));
        }
        let second = part("color2")
            .and_then(|value| color(value, Some(first)))
            .unwrap_or(Rgba::WHITE);
        if kind == "pattern" {
            // The black dots of the pattern take the first colour.
            blip.effects.push(PictureEffect::Duotone(
                drawing_color(first, 1.0),
                drawing_color(second, 1.0),
            ));
        }
        let mut fill = PictureFill::stretched(blip);
        if kind != "frame" {
            fill.mode = Some(PictureMode::Tile {
                offset: (0, 0),
                scale: (100_000, 100_000),
                flip: TileFlip::None,
                alignment: Alignment::TopLeft,
            });
        }
        return Some(Fill::from(fill));
    }
    if !kind.starts_with("gradient") {
        return Some(solid(first, opacity));
    }
    let second = part("color2")
        .and_then(|value| color(value, Some(first)))
        .unwrap_or(Rgba::WHITE);
    let second_opacity = part("opacity2").and_then(fraction).unwrap_or(1.0);
    // The colours from the first one (0) to the second one (1).
    let mut ramp: Vec<(f64, Rgba)> = part("colors")
        .unwrap_or_default()
        .split(';')
        .filter_map(|stop| {
            let (place, value) = stop.trim().split_once(' ')?;
            Some((fraction(place)?, color(value, Some(first))?))
        })
        .collect();
    if ramp.len() < 2 {
        ramp = vec![(0.0, first), (1.0, second)];
    }
    let focus = part("focus")
        .and_then(fraction)
        .unwrap_or(0.0)
        .clamp(-100.0, 100.0);
    // Without a unit the focus is a percentage.
    let focus = if focus.abs() > 1.0 {
        focus / 100.0
    } else {
        focus
    };
    let stop = |place: f64, at: f64| GradientStop {
        position: (place * 100_000.0).round() as i32,
        color: {
            let index = ramp
                .partition_point(|(known, _)| *known < at)
                .clamp(1, ramp.len() - 1);
            let ((low, one), (high, other)) = (ramp[index - 1], ramp[index]);
            let share = ((at - low) / (high - low).max(1e-9)).clamp(0.0, 1.0);
            drawing_color(
                mix(one, other, share),
                opacity + (second_opacity - opacity) * at,
            )
        },
    };
    let turned = part("angle").and_then(angle).unwrap_or(0.0);
    let is_radial = matches!(kind, "gradientRadial" | "gradientCenter");
    // The second colour stands at the focus, or the first one where the focus is negative. Past
    // half a turn a gradient with two sides is inside out, and one around a place always.
    let middle = focus.abs();
    let is_two_sided = (0.25..=0.75).contains(&middle);
    let is_inside_out = is_radial || is_two_sided && turned.rem_euclid(360.0) >= 180.0;
    let value = |at: f64| {
        if (focus < 0.0) != is_inside_out {
            1.0 - at
        } else {
            at
        }
    };
    let mut stops = Vec::new();
    for (at, _) in &ramp {
        if middle > 0.0 {
            stops.push(stop(at * middle, value(*at)));
        }
    }
    for (at, _) in ramp.iter().rev() {
        if middle < 1.0 {
            stops.push(stop(1.0 - at * (1.0 - middle), value(*at)));
        }
    }
    let gradient = match is_radial {
        true => {
            let (x, y) = pair(part("focusposition"), (0.0, 0.0));
            let parts = part("focusposition").map(|list| {
                let mut parts = list.split(',').map(|part| fraction(part).unwrap_or(0.0));
                (parts.next().unwrap_or(0.0), parts.next().unwrap_or(0.0))
            });
            let (x, y) = parts.unwrap_or((x, y));
            let inset = |value: f64| (value * 100_000.0).round() as i32;
            let fill_to = RelativeInsets {
                left: inset(x),
                top: inset(y),
                right: inset(1.0 - x),
                bottom: inset(1.0 - y),
            };
            // A path gradient begins at the focus.
            stops
                .iter_mut()
                .for_each(|stop| stop.position = 100_000 - stop.position);
            GradientKind::Path {
                path: GradientPath::Rectangle,
                fill_to,
            }
        }
        false => {
            // The angle turns against the clock.
            GradientKind::Linear {
                angle: ((90.0 - turned).rem_euclid(360.0) * 60_000.0) as i32,
                is_scaled: true,
            }
        }
    };
    stops.sort_by_key(|stop| stop.position);
    Some(Fill::Gradient(Box::new(GradientFill {
        stops,
        kind: gradient,
        flip: TileFlip::None,
        rotates_with_shape: Some(is_on(part("rotate"), false)),
        tile: RelativeInsets::ZERO,
    })))
}

fn line_of(shape: Described<'_>, usual: bool) -> Option<Line> {
    let on = shape.part("stroke", "on").or_else(|| shape.attr("stroked"));
    if !is_on(on, usual) {
        return None;
    }
    let part = |name: &str| shape.part("stroke", name);
    let value = part("color").or_else(|| shape.attr("strokecolor"));
    let color = value
        .and_then(|value| color(value, None))
        .unwrap_or(Rgba::BLACK);
    let width = part("weight")
        .or_else(|| shape.attr("strokeweight"))
        .and_then(length)
        .unwrap_or(1.0);
    let opacity = part("opacity").and_then(fraction).unwrap_or(1.0);
    let end = |kind: &str, width: &str, length: &str| {
        let kind = match part(kind)? {
            "block" => ArrowKind::Triangle,
            "classic" => ArrowKind::Stealth,
            "diamond" => ArrowKind::Diamond,
            "oval" => ArrowKind::Oval,
            "open" => ArrowKind::Arrow,
            _ => return None,
        };
        let size = |name: &str| match part(name) {
            Some("narrow" | "short") => ArrowSize::Small,
            Some("wide" | "long") => ArrowSize::Large,
            _ => ArrowSize::Medium,
        };
        Some(LineEnd {
            kind,
            width: size(width),
            length: size(length),
        })
    };
    Some(Line {
        width: Some((width * 9_525.0).round() as i64),
        cap: Some(match part("endcap") {
            Some("square") => LineCap::Square,
            Some("round") => LineCap::Round,
            _ => LineCap::Flat,
        }),
        compound: match part("linestyle") {
            Some("thinThin") => Some(CompoundLine::Double),
            Some("thinThick") => Some(CompoundLine::ThinThick),
            Some("thickThin") => Some(CompoundLine::ThickThin),
            Some("thickBetweenThin") => Some(CompoundLine::Triple),
            _ => None,
        },
        fill: Some(solid(color, opacity)),
        dash: part("dashstyle").and_then(dash_of),
        join: Some(match part("joinstyle") {
            Some("miter") => LineJoin::Miter(None),
            Some("bevel") => LineJoin::Bevel,
            _ => LineJoin::Round,
        }),
        head: end("startarrow", "startarrowwidth", "startarrowlength"),
        tail: end("endarrow", "endarrowwidth", "endarrowlength"),
        ..Line::default()
    })
}

fn dash_of(style: &str) -> Option<LineDash> {
    use ferroui_drawingml::line::DashKind;
    let kind = match style.to_ascii_lowercase().as_str() {
        "solid" => return None,
        "shortdash" => DashKind::SystemDash,
        "shortdot" => DashKind::SystemDot,
        "shortdashdot" => DashKind::SystemDashDot,
        "shortdashdotdot" => DashKind::SystemDashDotDot,
        "dot" => DashKind::Dot,
        "dash" => DashKind::Dash,
        "longdash" => DashKind::LongDash,
        "dashdot" => DashKind::DashDot,
        "longdashdot" => DashKind::LongDashDot,
        "longdashdotdot" => DashKind::LongDashDotDot,
        // Pairs of a dash and a space, in widths of the line.
        list => {
            let parts: Vec<f64> = list
                .split_whitespace()
                .filter_map(|part| part.parse().ok())
                .collect();
            let pairs: Vec<(i32, i32)> = parts
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| ((pair[0] * 100_000.0) as i32, (pair[1] * 100_000.0) as i32))
                .collect();
            return (!pairs.is_empty()).then_some(LineDash::Custom(pairs));
        }
    };
    Some(LineDash::Preset(kind))
}

fn effects_of(shape: Described<'_>) -> Option<Effects> {
    if !shape
        .child("shadow")
        .is_some_and(|_| is_on(shape.part("shadow", "on"), false))
    {
        return None;
    }
    let part = |name: &str| shape.part("shadow", name);
    let fill = shape.attr("fillcolor").and_then(|value| color(value, None));
    let color = part("color")
        .and_then(|value| color(value, fill))
        .unwrap_or(Rgba::from_rgb(0x80_80_80));
    let opacity = part("opacity").and_then(fraction).unwrap_or(1.0);
    let offset = part("offset").map(|list| {
        let mut parts = list.split(',').map(|part| length(part).unwrap_or(0.0));
        (parts.next().unwrap_or(0.0), parts.next().unwrap_or(0.0))
    });
    let (x, y) = offset.unwrap_or((2.0 * 96.0 / 72.0, 2.0 * 96.0 / 72.0));
    let distance = (x.hypot(y) * 9_525.0).round() as i64;
    let direction = (y.atan2(x).to_degrees().rem_euclid(360.0) * 60_000.0).round() as i32;
    let shadow = OuterShadow::new(drawing_color(color, opacity), 0, distance, direction);
    Some(Effects {
        outer_shadow: Some(Box::new(shadow)),
        ..Effects::default()
    })
}

/// The picture of `v:imagedata` with its changes.
fn picture_of(shape: Described<'_>) -> Option<PictureFill> {
    let data = shape.child("imagedata")?;
    let id = data
        .attributes
        .iter()
        .find(|attribute| matches!(&*attribute.local, "id" | "pict") && attribute.ns != Ns::NONE)?;
    let mut blip = Blip::embedded(&*id.value);
    let value = |name: &str| data.attr(name).and_then(fraction);
    let percent = |value: f64| (value * 100_000.0).round().clamp(-100_000.0, 100_000.0) as i32;
    // A gain below 1 is less contrast, and one above 1 more of it.
    let gain = value("gain").unwrap_or(1.0);
    let contrast = if gain <= 1.0 {
        gain - 1.0
    } else {
        1.0 - 1.0 / gain
    };
    let brightness = value("blacklevel").unwrap_or(0.0) * 2.0;
    if contrast != 0.0 || brightness != 0.0 {
        blip.effects.push(PictureEffect::Luminance {
            brightness: percent(brightness),
            contrast: percent(contrast),
        });
    }
    if is_on(data.attr("grayscale"), false) {
        blip.effects.push(PictureEffect::Grayscale);
    }
    if is_on(data.attr("bilevel"), false) {
        blip.effects.push(PictureEffect::BlackAndWhite(50_000));
    }
    if let Some(key) = data.attr("chromakey").and_then(|value| color(value, None)) {
        blip.effects.push(PictureEffect::ColorChange {
            from: drawing_color(key, 1.0),
            to: DrawingColor::rgb(0xFF_FF_FF).with(TransformKind::Alpha, 0),
            uses_alpha: true,
        });
    }
    let mut picture = PictureFill::stretched(blip);
    let side = |name: &str| value(name).map_or(0, |part| (part * 100_000.0).round() as i32);
    picture.crop = RelativeInsets {
        left: side("cropleft"),
        top: side("croptop"),
        right: side("cropright"),
        bottom: side("cropbottom"),
    };
    Some(picture)
}

/// The box of a shape in the coordinates around it: of a group, or in pixels.
fn box_of(shape: &Element, style: &VmlStyle<'_>, grouped: bool) -> Rect {
    if let Some(bounds) = box_of_points(shape) {
        return bounds;
    }
    let side = |name: &str| {
        let value = style.get(name)?;
        if grouped {
            value.trim().parse().ok().or_else(|| length(value))
        } else {
            length(value)
        }
    };
    let at = |name: &str| side(name).unwrap_or(0.0);
    Rect::new(at("left"), at("top"), at("width").abs(), at("height").abs())
}

impl Sheet<'_> {
    /// Draws the shapes of `w:pict` and `w:object` into a box of a size.
    pub(super) fn vml(
        &self,
        scene: &mut Scene,
        content: &Element,
        size: (f64, f64),
        ground: Ground,
    ) {
        let scope = Scope { content, ground };
        for shape in content
            .elements()
            .filter(|child| child.ns == Ns::V && &*child.local != "shapetype")
        {
            self.vml_shape(scene, scope, shape, Rect::new(0.0, 0.0, size.0, size.1));
        }
    }

    /// Draws the gradient, the pattern or the picture behind the text of a page.
    pub(super) fn page_fill(&self, scene: &mut Scene, whole: Area) {
        let background = self.context.document.background.as_ref();
        let Some(shape) = background.and_then(|element| element.child(Ns::V, "background")) else {
            return;
        };
        let described = Described { shape, base: None };
        let Some(fill) = fill_of(described, true) else {
            return;
        };
        let size = Size::new(whole.right - whole.left, whole.bottom - whole.top);
        let appearance = Appearance {
            fill: Some(Styled {
                value: fill,
                placeholder: None,
            }),
            ..Appearance::default()
        };
        let geometry = Geometry::rectangle().evaluate(size);
        let place = Matrix::create_translation(whole.left, whole.top);
        self.vml_draw(scene, &geometry, &appearance, size, None, place);
    }

    /// Draws one shape or group over a rectangle.
    fn vml_shape(&self, scene: &mut Scene, scope: Scope<'_>, shape: &Element, rect: Rect) {
        let described = scope.describe(shape);
        let style = VmlStyle::new(shape.attr("style").unwrap_or_default());
        if style.get("visibility") == Some("hidden") {
            return;
        }
        let size = Size::new(rect.width, rect.height);
        let flip = style.get("flip").unwrap_or_default();
        let (mirrored, upside_down) = (flip.contains('x'), flip.contains('y'));
        let turned = style.get("rotation").and_then(angle).unwrap_or(0.0);
        let place = |flips: bool| {
            let scale = |mirror: bool| if mirror && flips { -1.0 } else { 1.0 };
            Matrix::create_translation(-rect.width / 2.0, -rect.height / 2.0)
                * Matrix::create_scale(scale(mirrored), scale(upside_down))
                * Matrix::create_rotation(turned.to_radians())
                * Matrix::create_translation(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
        };
        if &*shape.local == "group" {
            let (width, height) = pair(shape.attr("coordsize"), (1_000.0, 1_000.0));
            let (left, top) = pair(shape.attr("coordorigin"), (0.0, 0.0));
            let scale = (
                rect.width / width.abs().max(1.0),
                rect.height / height.abs().max(1.0),
            );
            let mut group = Scene::new();
            let known = self.boxes.borrow().len();
            for child in shape
                .elements()
                .filter(|child| child.ns == Ns::V && &*child.local != "shapetype")
            {
                let style = VmlStyle::new(child.attr("style").unwrap_or_default());
                let own = box_of(child, &style, true);
                let inner = Rect::new(
                    (own.x - left) * scale.0,
                    (own.y - top) * scale.1,
                    own.width * scale.0,
                    own.height * scale.1,
                );
                self.vml_shape(&mut group, scope, child, inner);
            }
            for text in &mut self.boxes.borrow_mut()[known..] {
                text.matrix *= place(true);
                text.shape *= place(true);
            }
            scene.transformed(&Rc::new(group), place(true));
            return;
        }
        let number = type_number(described);
        let is_line = &*shape.local == "line";
        // A type without an outline of its own, such as the one of pictures, has no line either.
        let is_picture = number == Some(75) || &*shape.local == "image";
        let mut geometry = geometry(described, size);
        let mut appearance = Appearance {
            fill: fill_of(described, !is_line && !is_picture).map(|fill| Styled {
                value: fill,
                placeholder: None,
            }),
            line: line_of(described, !is_picture).map(|line| Styled {
                value: line,
                placeholder: None,
            }),
            effects: effects_of(described).map(|effects| Styled {
                value: Arc::new(effects),
                placeholder: None,
            }),
            ..Appearance::default()
        };
        let matrix = place(true);
        // The types of shapes that are a text say it once in a file, and not with every shape.
        let is_text = matches!(number, Some(24..=31 | 136..=175));
        if let Some(text) = described
            .child("textpath")
            .filter(|_| is_on(described.part("textpath", "on"), is_text))
        {
            self.vml_word_art(scene, described, text, &geometry, &appearance, size, matrix);
            return;
        }
        if let Some(picture) = picture_of(described) {
            // A picture has the whole box, whatever the outline of its type.
            if let Some(below) = appearance.fill.take() {
                let below = Appearance {
                    fill: Some(below),
                    ..Appearance::default()
                };
                self.vml_draw(scene, &geometry, &below, size, None, matrix);
            }
            geometry = Geometry::rectangle().evaluate(size);
            appearance.fill = Some(Styled {
                value: Fill::from(picture),
                placeholder: None,
            });
        }
        let behind = appearance.fill.as_ref().and_then(|fill| match &fill.value {
            Fill::Solid(color) => self.with_shapes(|painter, _| {
                let color = color.resolve(&painter.context.colors(None)).to_color();
                (color.a > 127).then_some([color.r, color.g, color.b])
            }),
            _ => None,
        });
        let text = shape.child(Ns::V, "textbox").and_then(|text| {
            let story = text
                .child(super::W, "txbxContent")?
                .elements()
                .find_map(element_story)?;
            self.text_box(
                story,
                &body_of(shape, text),
                geometry.text_rectangle,
                scope.ground.with(behind),
                place(false),
            )
        });
        let flipped = mirrored || upside_down;
        self.vml_draw(
            scene,
            &geometry,
            &appearance,
            size,
            text.clone().filter(|_| !flipped),
            matrix,
        );
        if let Some(text) = text.filter(|_| flipped) {
            // Text is never mirrored.
            scene.transformed(&text, place(false));
        }
    }

    fn vml_draw(
        &self,
        scene: &mut Scene,
        geometry: &ShapeGeometry,
        appearance: &Appearance,
        size: Size,
        content: Option<Rc<Scene>>,
        transform: Matrix,
    ) {
        self.with_shapes(|painter, _| {
            let input = ShapeInput {
                size,
                geometry,
                appearance,
                content,
                transform,
            };
            scene.transformed(&Rc::new(painter.shape(&input)), transform);
        });
    }

    /// Text along the outlines of a shape, as in a watermark.
    #[allow(clippy::too_many_arguments)] // What the text says, and how the shape looks.
    fn vml_word_art(
        &self,
        scene: &mut Scene,
        shape: Described<'_>,
        text: &Element,
        geometry: &ShapeGeometry,
        appearance: &Appearance,
        size: Size,
        transform: Matrix,
    ) {
        let style = VmlStyle::new(
            text.attr("style")
                .or_else(|| shape.part("textpath", "style"))
                .unwrap_or_default(),
        );
        let family = style
            .get("font-family")
            .unwrap_or("Arial")
            .trim_matches(['"', '\'']);
        let mut font = RunStyle::new(if family.is_empty() { "Arial" } else { family }, 100.0);
        for spec in &mut font.fonts {
            spec.weight = if matches!(style.get("font-weight"), Some("bold" | "700")) {
                700
            } else {
                400
            };
            spec.italic = style.get("font-style") == Some("italic");
        }
        let font = self.context.text.style(&font);
        let content = text.attr("string").unwrap_or_default();
        let lines: Vec<&str> = content
            .split(['\n', '\r'])
            .filter(|line| !line.is_empty())
            .collect();
        let guides = guides(geometry, number_name(shape), size, lines.len());
        let mut letters = Scene::new();
        self.with_shapes(|painter, _| {
            let colors = painter.context.colors(None);
            let area = PaintArea::new(Rect::new(0.0, 0.0, size.width, size.height));
            let fill = appearance
                .fill
                .as_ref()
                .and_then(|fill| fill_brush(painter, &fill.value, &colors, &area));
            let pen = appearance.line.as_ref().and_then(|line| {
                let brush = fill_brush(painter, line.value.fill.as_ref()?, &colors, &area)?;
                Some(line_pen(&line.value, &brush))
            });
            for (line, (top, bottom)) in lines.iter().zip(&guides) {
                let units: Vec<u16> = line.encode_utf16().collect();
                let run = Run {
                    length: units.len(),
                    style: font.clone(),
                    content: RunContent::Text,
                };
                let shaped =
                    self.context
                        .text
                        .shape(&ParagraphSource::new(&units, &[run], font.clone()));
                let Some(line) = shaped.break_line(&self.context.text, 0, &LineOptions::new(1e9))
                else {
                    continue;
                };
                let (ascent, height) = (
                    f64::from(line.ascent),
                    f64::from(line.ascent + line.descent),
                );
                for run in shaped.visual_runs(&line) {
                    let Some(glyphs) = run.glyph_run(0.0) else {
                        continue;
                    };
                    for (letter, left, width) in letters_of(&glyphs) {
                        let Some(outline) = letter.try_build_geometry_impl() else {
                            continue;
                        };
                        let (from, to) = (left / line.width, (left + width) / line.width);
                        let ends = [top.at(from), top.at(to), bottom.at(from), bottom.at(to)];
                        let half = |one: f64, other: f64| (one + other) / 2.0;
                        let across = (
                            half(ends[1].x - ends[0].x, ends[3].x - ends[2].x) / width,
                            half(ends[1].y - ends[0].y, ends[3].y - ends[2].y) / width,
                        );
                        let (high, low) = (top.at(half(from, to)), bottom.at(half(from, to)));
                        let down = ((low.x - high.x) / height, (low.y - high.y) / height);
                        // The middle of the letter's box stays between the guides.
                        let (x, y) = (left + width / 2.0, -ascent);
                        let matrix = Matrix::create_translation(-x, -y)
                            * Matrix::new(across.0, across.1, down.0, down.1, high.x, high.y);
                        // The pen keeps its width: the letter is already as large as it gets.
                        let outline: Arc<dyn IGeometryImpl> = outline.with_transform(matrix);
                        letters.geometry(
                            &outline,
                            fill.clone().map(|brush| brush as _),
                            pen.clone(),
                        );
                    }
                }
            }
        });
        let effects = Appearance {
            effects: appearance.effects.clone(),
            ..Appearance::default()
        };
        self.vml_draw(
            scene,
            &ShapeGeometry::default(),
            &effects,
            size,
            Some(Rc::new(letters)),
            transform,
        );
    }
}

fn number_name(shape: Described<'_>) -> &'static str {
    type_number(shape).map_or("textPlain", preset_name)
}

/// The glyphs of a run, each on its own, with its left side and its width.
fn letters_of(run: &Rc<GlyphRun>) -> Vec<(Rc<GlyphRun>, f64, f64)> {
    let mut left = run.baseline_origin().x;
    let mut letters = Vec::new();
    for glyph in run.glyph_list() {
        let width = glyph.glyph_advance;
        if width > 0.0 {
            let single = GlyphRun::new(
                run.glyph_typeface().clone(),
                run.font_rendering_em_size(),
                ReadOnlyMemory::empty(),
                GlyphInfoList::from(vec![glyph]),
                Some(Point::new(left, 0.0)),
                0,
            );
            letters.push((single, left, width));
        }
        left += width;
    }
    letters
}

/// A line that text stands on or hangs from.
struct Guide {
    points: Vec<(f64, Point)>,
}

impl Guide {
    fn new(commands: &[PathCommand]) -> Self {
        let mut points: Vec<Point> = Vec::new();
        for command in commands {
            match *command {
                PathCommand::MoveTo(to) | PathCommand::LineTo(to) => points.push(to),
                PathCommand::CubicTo(a, b, to) => {
                    let from = points.last().copied().unwrap_or(a);
                    for step in 1..=16 {
                        let t = f64::from(step) / 16.0;
                        let u = 1.0 - t;
                        let (k0, k1, k2, k3) =
                            (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                        points.push(Point::new(
                            k0 * from.x + k1 * a.x + k2 * b.x + k3 * to.x,
                            k0 * from.y + k1 * a.y + k2 * b.y + k3 * to.y,
                        ));
                    }
                }
                PathCommand::Close => {}
            }
        }
        let mut length = 0.0;
        let mut placed: Vec<(f64, Point)> = Vec::with_capacity(points.len());
        for point in points {
            if let Some((_, last)) = placed.last() {
                length += (point.x - last.x).hypot(point.y - last.y);
            }
            placed.push((length, point));
        }
        if length > 0.0 {
            placed.iter_mut().for_each(|(at, _)| *at /= length);
        }
        Self { points: placed }
    }

    fn shifted(&self, x: f64, y: f64) -> Self {
        let points = self
            .points
            .iter()
            .map(|(at, point)| (*at, Point::new(point.x + x, point.y + y)));
        Self {
            points: points.collect(),
        }
    }

    fn at(&self, place: f64) -> Point {
        let index = self
            .points
            .partition_point(|(at, _)| *at < place)
            .clamp(1, self.points.len().max(2) - 1);
        let (Some((low, one)), Some((high, other))) =
            (self.points.get(index - 1), self.points.get(index))
        else {
            return self
                .points
                .first()
                .map_or(Point::new(0.0, 0.0), |(_, point)| *point);
        };
        let share = (place - low) / (high - low).max(1e-9);
        Point::new(
            one.x + (other.x - one.x) * share,
            one.y + (other.y - one.y) * share,
        )
    }
}

/// The upper and the lower guides of each line of text.
fn guides(geometry: &ShapeGeometry, name: &str, size: Size, lines: usize) -> Vec<(Guide, Guide)> {
    let mut figures: Vec<Guide> = Vec::new();
    for path in &geometry.paths {
        let starts: Vec<usize> = (0..path.commands.len())
            .filter(|index| matches!(path.commands[*index], PathCommand::MoveTo(_)))
            .collect();
        for (index, start) in starts.iter().enumerate() {
            let end = starts
                .get(index + 1)
                .copied()
                .unwrap_or(path.commands.len());
            figures.push(Guide::new(&path.commands[*start..end]));
        }
    }
    let plain = |lines: usize| {
        let level = |y: f64| {
            Guide::new(&[
                PathCommand::MoveTo(Point::new(0.0, y)),
                PathCommand::LineTo(Point::new(size.width, y)),
            ])
        };
        let height = size.height / lines.max(1) as f64;
        (0..lines)
            .map(|line| {
                (
                    level(line as f64 * height),
                    level((line + 1) as f64 * height),
                )
            })
            .collect::<Vec<_>>()
    };
    let is_box = |path: &ShapePath| path.is_closed();
    if figures.is_empty()
        || name == "textPlain" && lines > 1
        || figures.len() == 1 && geometry.paths.iter().all(is_box)
    {
        return plain(lines);
    }
    if figures.len() == 1 {
        // One line is what the text stands on.
        let below = figures.remove(0);
        let height = size.height / 4.0;
        return vec![(below.shifted(0.0, -height), below)];
    }
    let mut pairs = Vec::new();
    let mut figures = figures.into_iter();
    while let (Some(top), Some(bottom)) = (figures.next(), figures.next()) {
        pairs.push((top, bottom));
    }
    pairs
}
