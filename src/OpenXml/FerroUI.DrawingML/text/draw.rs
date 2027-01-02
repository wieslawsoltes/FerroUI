//! Drawing a laid out text.

use super::warp::Bender;
use super::{
    Bullet, BulletColor, CharacterProperties, LaidLine, StrikeKind, TextLayout, UnderlineFill, UnderlineKind,
    UnderlineLine, VerticalText,
};
use crate::color::{DrawingColor, SchemeColor, SchemeSlot};
use crate::drawing::{
    fill_brush, rectangle_path, solid_brush, stroke_path, DrawCommand, EffectInput, Group, ImageContent, PaintArea,
    Painter, Scene,
};
use crate::effect::Effects;
use crate::fill::{Fill, RelativeInsets};
use crate::geometry::{PathCommand, PathFill, ShapePath};
use crate::line::{DashKind, Line, LineCap, LineDash};
use crate::properties::Styled;
use ferroui_document_text::{ItemKind, VisualRun};
use ferroui_geometry::{Matrix, Point, Rect};
use ferroui_rendering_contracts::media::text_formatting::GlyphInfo;
use ferroui_rendering_contracts::media::{FillRule, GlyphRun, IImmutableBrush};
use ferroui_rendering_contracts::platform::{IGeometryImpl, IPlatformRenderInterface};
use std::rc::Rc;
use std::sync::Arc;

/// The line of an underline: its thickness beside the one of the font, its dashes, and whether there
/// are two of it or it is a wave.
struct UnderlineForm {
    heavy: bool,
    double: bool,
    wavy: bool,
    dash: Option<DashKind>,
}

impl UnderlineForm {
    fn new(kind: UnderlineKind) -> Self {
        use UnderlineKind as U;
        Self {
            heavy: matches!(
                kind,
                U::Heavy
                    | U::DottedHeavy
                    | U::DashHeavy
                    | U::DashLongHeavy
                    | U::DotDashHeavy
                    | U::DotDotDashHeavy
                    | U::WavyHeavy
            ),
            double: matches!(kind, U::Double | U::WavyDouble),
            wavy: matches!(kind, U::Wavy | U::WavyHeavy | U::WavyDouble),
            dash: match kind {
                U::Dotted | U::DottedHeavy => Some(DashKind::SystemDot),
                U::Dash | U::DashHeavy => Some(DashKind::SystemDash),
                U::DashLong | U::DashLongHeavy => Some(DashKind::LongDash),
                U::DotDash | U::DotDashHeavy => Some(DashKind::SystemDashDot),
                U::DotDotDash | U::DotDotDashHeavy => Some(DashKind::SystemDashDotDot),
                _ => None,
            },
        }
    }
}

fn line_path(from: Point, to: Point, wave: Option<f64>) -> ShapePath {
    let mut commands = vec![PathCommand::MoveTo(from)];
    match wave {
        Some(height) => {
            let step = height * 2.0;
            let count = ((to.x - from.x) / step).round().max(1.0);
            let step = (to.x - from.x) / count;
            for index in 0..count as u32 {
                let x = from.x + f64::from(index) * step;
                let bend = if index % 2 == 0 { -height } else { height };
                commands.push(PathCommand::CubicTo(
                    Point::new(x + step * 0.36, from.y + bend),
                    Point::new(x + step * 0.64, from.y + bend),
                    Point::new(x + step, from.y),
                ));
            }
        }
        None => commands.push(PathCommand::LineTo(to)),
    }
    ShapePath { commands, fill: PathFill::None, is_stroked: true, is_extrusion_allowed: false }
}

/// The colors a text is drawn with, where they do not come from its own properties.
struct TextPainter<'p, 'a> {
    painter: &'p Painter<'a>,
    layout: &'p TextLayout,
    /// The box of the whole text in its own coordinates, which gradients are spread over.
    bounds: Rect,
    bender: Option<Bender>,
}

impl TextPainter<'_, '_> {
    fn fill_of(&self, properties: &CharacterProperties) -> Option<Fill> {
        let scheme = |color| Some(Fill::Solid(DrawingColor::scheme(color)));
        // A link has its color from the theme, unless the text says that it keeps its own one.
        const KEEP_COLOR: &str = "{A12FA001-AC4F-418D-AE19-62706E023703}";
        if let Some(link) = properties.click.as_ref().filter(|link| !link.keeps_color(KEEP_COLOR)) {
            if link.relationship().is_some() || link.action().is_some() {
                return scheme(SchemeColor::Slot(SchemeSlot::Hyperlink));
            }
        }
        properties.fill.clone().or_else(|| scheme(SchemeColor::Text1))
    }

    fn brush(&self, fill: &Fill, target: Rect) -> Option<Rc<dyn IImmutableBrush>> {
        let colors = self.painter.context.colors(None);
        fill_brush(self.painter, fill, &colors, &PaintArea { target, ..PaintArea::new(self.bounds) })
    }

    /// Draws glyphs with a fill and an outline.
    fn glyphs(&self, scene: &mut Scene, run: &Rc<GlyphRun>, properties: &CharacterProperties) {
        let fill = self.fill_of(properties);
        let line = properties.line.as_ref().filter(|line| line.is_visible());
        match &fill {
            Some(Fill::Solid(color)) if line.is_none() => {
                let color = self.painter.context.resolve(color);
                if color.alpha > 0.0 {
                    scene.glyph_run(run, solid_brush(color), self.painter.render);
                }
                return;
            }
            None | Some(Fill::None) if line.is_none() => return,
            _ => {}
        }
        self.outline(scene, &run.build_geometry_impl_with(self.painter.render), properties);
    }

    /// Draws the outline of letters with a fill and a line.
    fn outline(&self, scene: &mut Scene, geometry: &Arc<dyn IGeometryImpl>, properties: &CharacterProperties) {
        let fill = self.fill_of(properties);
        let line = properties.line.as_ref().filter(|line| line.is_visible());
        let target = geometry.bounds();
        if let Some(brush) = fill.as_ref().and_then(|fill| self.brush(fill, target)) {
            scene.geometry(geometry, Some(brush), None);
        }
        if let Some(line) = line {
            if let Some(brush) = line.fill.as_ref().and_then(|fill| self.brush(fill, target)) {
                scene.geometry(geometry, None, Some(crate::drawing::line_pen(line, &brush)));
            }
        }
    }

    /// Draws the part of a line with one look: what is behind it, the glyphs, and the lines under
    /// and through it.
    fn run(
        &self,
        scene: &mut Scene,
        (index, line): (usize, &LaidLine),
        run: &VisualRun<'_>,
        properties: &CharacterProperties,
    ) {
        let x = line.x + run.x;
        if let (ItemKind::Object(_), Some(object)) = (run.kind, self.layout.paragraphs[line.paragraph].object(run.run))
        {
            let origin = Point::new(x, line.baseline);
            let Some(bender) = &self.bender else { return object.draw(scene, origin) };
            let mut own = Scene::new();
            object.draw(&mut own, origin);
            let bent = letters(&own, self.painter.render)
                .and_then(|outline| bender.geometry(self.painter.render, index, &outline));
            if let Some(bent) = bent {
                self.outline(scene, &bent, properties);
            }
            return;
        }
        if let Some(bender) = &self.bender {
            if let Some(glyphs) = run.glyph_run(0.0) {
                let origin = glyphs.baseline_origin();
                glyphs.set_baseline_origin(Point::new(line.x + origin.x, line.baseline + origin.y));
                self.bent(scene, bender, index, &glyphs, properties);
            }
            return;
        }
        if let Some(color) = &properties.highlight {
            let color = self.painter.context.resolve(color);
            let rect = Rect::new(x, line.baseline - line.ascent, run.width, line.ascent + line.descent);
            let path = crate::drawing::rectangle_path(rect);
            scene.geometry(&path.to_geometry(self.painter.render), Some(solid_brush(color)), None);
        }
        if let Some(glyphs) = run.glyph_run(0.0) {
            let origin = glyphs.baseline_origin();
            let is_upright = matches!(self.layout.vertical, VerticalText::EastAsian | VerticalText::Mongolian)
                && is_ideographic(&glyphs);
            if is_upright {
                self.upright(scene, line, run, &glyphs, properties);
            } else {
                glyphs.set_baseline_origin(Point::new(line.x + origin.x, line.baseline + origin.y));
                self.glyphs(scene, &glyphs, properties);
            }
        }
        if run.width <= 0.0 || matches!(run.kind, ItemKind::Break(_) | ItemKind::Hidden) {
            return;
        }
        let rise = f64::from(run.style.style().rise);
        let baseline = line.baseline - rise;
        let size = run.size;
        let is_link = properties.click.as_ref().is_some_and(|link| link.relationship().is_some());
        let underline = match properties.underline {
            None | Some(UnderlineKind::None) if is_link => Some(UnderlineKind::Single),
            Some(UnderlineKind::None) => None,
            underline => underline,
        };
        if let Some(kind) = underline {
            let form = UnderlineForm::new(kind);
            let thickness = run.face.underline_thickness * size * if form.heavy { 2.0 } else { 1.0 };
            let y = baseline + run.face.underline_position * size;
            self.text_line(scene, run, properties, x, y, thickness, &form);
        }
        let strike = properties.strike.unwrap_or(StrikeKind::None);
        if strike != StrikeKind::None {
            let form = UnderlineForm { heavy: false, double: strike == StrikeKind::Double, wavy: false, dash: None };
            let y = baseline - run.face.strike_position * size;
            let plain = CharacterProperties { underline_fill: None, underline_line: None, ..properties.clone() };
            self.text_line(scene, run, &plain, x, y, run.face.strike_thickness * size, &form);
        }
    }

    /// Draws a line along a run.
    #[allow(clippy::too_many_arguments)]
    fn text_line(
        &self,
        scene: &mut Scene,
        run: &VisualRun<'_>,
        properties: &CharacterProperties,
        x: f64,
        y: f64,
        thickness: f64,
        form: &UnderlineForm,
    ) {
        let fill = match &properties.underline_fill {
            Some(UnderlineFill::Own(fill)) => Some(fill.clone()),
            _ => self.fill_of(properties),
        };
        let mut line = match &properties.underline_line {
            Some(UnderlineLine::Own(own)) => own.clone(),
            _ => Line::default(),
        };
        let fill = line.fill.take().or(fill);
        let Some(fill) = fill.filter(|fill| *fill != Fill::None) else { return };
        line.width.get_or_insert(ferroui_openxml::units::pixels_to_emu(thickness));
        line.cap = Some(LineCap::Flat);
        line.dash = form.dash.map(LineDash::Preset).or(line.dash.take());
        let target = Rect::new(x, y - thickness, run.width, thickness * 2.0);
        let Some(brush) = self.brush(&fill, target) else { return };
        let wave = form.wavy.then_some(thickness * 2.0);
        let offsets: &[f64] = if form.double { &[-1.0, 1.0] } else { &[0.0] };
        for offset in offsets {
            let y = y + offset * thickness;
            let path = line_path(Point::new(x, y), Point::new(x + run.width, y), wave);
            stroke_path(scene, self.painter.render, &path, &line, &brush);
        }
    }

    /// Draws characters that stay upright in lines that go from top to bottom: each one is turned
    /// back about its centre.
    fn upright(
        &self,
        scene: &mut Scene,
        line: &LaidLine,
        run: &VisualRun<'_>,
        glyphs: &Rc<GlyphRun>,
        properties: &CharacterProperties,
    ) {
        let origin = glyphs.baseline_origin();
        let mut x = line.x + origin.x;
        let (ascent, descent) = (run.face.ascent * run.size, run.face.descent * run.size);
        for glyph in glyphs.glyph_list() {
            let single = single_glyph(glyphs, glyph, Point::new(-glyph.glyph_advance / 2.0, (ascent - descent) / 2.0));
            let mut turned = Scene::new();
            self.glyphs(&mut turned, &single, properties);
            let center = Point::new(x + glyph.glyph_advance / 2.0, line.baseline - (ascent - descent) / 2.0);
            let back = Matrix::create_rotation(-std::f64::consts::FRAC_PI_2);
            scene.transformed(&Rc::new(turned), back * Matrix::create_translation(center.x, center.y));
            x += glyph.glyph_advance;
        }
    }

    /// Draws glyphs of a text that is bent into a form.
    fn bent(
        &self,
        scene: &mut Scene,
        bender: &Bender,
        index: usize,
        glyphs: &Rc<GlyphRun>,
        properties: &CharacterProperties,
    ) {
        let line = &self.layout.lines[index];
        let origin = glyphs.baseline_origin();
        if bender.follow(index, line.baseline, origin.x).is_none() {
            let letters = glyphs.build_geometry_impl_with(self.painter.render);
            if let Some(bent) = bender.geometry(self.painter.render, index, &letters) {
                self.outline(scene, &bent, properties);
            }
            return;
        }
        let mut x = origin.x;
        for glyph in glyphs.glyph_list() {
            let center = x + glyph.glyph_advance / 2.0;
            let Some(place) = bender.follow(index, line.baseline, center) else { continue };
            let single = single_glyph(glyphs, glyph, Point::new(x, origin.y));
            let is_plain = matches!(self.fill_of(properties), Some(Fill::Solid(_)) | None);
            if is_plain {
                let mut letter = Scene::new();
                self.glyphs(&mut letter, &single, properties);
                scene.transformed(&Rc::new(letter), place);
            } else {
                // Colors that change go over the whole text and do not turn with each letter.
                let turned: Arc<dyn IGeometryImpl> =
                    single.build_geometry_impl_with(self.painter.render).with_transform(place);
                self.outline(scene, &turned, properties);
            }
            x += glyph.glyph_advance;
        }
    }

    fn bullet(&self, scene: &mut Scene, line: &LaidLine) {
        let paragraph = &self.layout.paragraphs[line.paragraph];
        let Some(bullet) = &paragraph.bullet else { return };
        let Some((shaped, bullet_line)) = &bullet.text else {
            if let Some(Bullet::Picture(blip)) = &paragraph.properties.bullet {
                let Some(content) = self.painter.picture(blip) else { return };
                let size = content.size();
                let scale = bullet.size / size.height.max(1.0);
                let target = Rect::new(bullet.x, line.baseline - bullet.size, size.width * scale, bullet.size);
                place_image(scene, self.painter, &content, target);
            }
            return;
        };
        let mut look = CharacterProperties {
            fill: self.fill_of(&bullet.characters),
            line: bullet.characters.line.clone(),
            ..CharacterProperties::default()
        };
        if let Some(BulletColor::Own(color)) = &paragraph.properties.bullet_color {
            look.fill = Some(Fill::Solid(color.clone()));
        }
        for run in shaped.visual_runs(bullet_line) {
            if let Some(glyphs) = run.glyph_run(0.0) {
                let origin = glyphs.baseline_origin();
                glyphs.set_baseline_origin(Point::new(bullet.x + origin.x, line.baseline + origin.y));
                self.glyphs(scene, &glyphs, &look);
            }
        }
    }
}

/// The outline of everything in a scene that is filled.
fn letters(scene: &Scene, render: &dyn IPlatformRenderInterface) -> Option<Arc<dyn IGeometryImpl>> {
    let outline = |command: &DrawCommand| match command {
        DrawCommand::Glyphs { source: Some(source), .. } => Some(source.build_geometry_impl_with(render)),
        DrawCommand::Geometry { geometry, brush: Some(_), .. } => Some(Arc::clone(geometry)),
        DrawCommand::Group(group) => {
            let outline = letters(&group.content, render)?;
            Some(match group.transform {
                Some(transform) => outline.with_transform(transform),
                None => outline,
            })
        }
        _ => None,
    };
    let outlines: Vec<_> = scene.commands().iter().filter_map(outline).collect();
    (!outlines.is_empty()).then(|| render.create_geometry_group(FillRule::NonZero, &outlines))
}

/// One glyph of a run at another place.
fn single_glyph(run: &GlyphRun, glyph: GlyphInfo, origin: Point) -> Rc<GlyphRun> {
    GlyphRun::from_glyphs(
        run.glyph_typeface().clone(),
        run.font_rendering_em_size(),
        run.characters(),
        &[GlyphInfo { glyph_cluster: 0, ..glyph }],
        Some(origin),
        0,
    )
}

/// Whether a run is of characters that stay upright in vertical lines.
fn is_ideographic(run: &GlyphRun) -> bool {
    run.characters().span().iter().all(|unit| {
        matches!(unit, 0x2E80..=0x9FFF | 0xAC00..=0xD7FF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF
            | 0xD840..=0xD8BF | 0xDC00..=0xDFFF)
    })
}

pub(crate) fn place_image(scene: &mut Scene, painter: &Painter<'_>, content: &ImageContent, target: Rect) {
    crate::drawing::place(scene, painter.render, content, RelativeInsets::ZERO, target);
}

impl Painter<'_> {
    /// Draws a text that was laid out. `turn` is how far its shape is turned, in radians.
    pub fn text(&self, layout: &TextLayout, turn: f64) -> Scene {
        self.text_part(layout, turn, 0..layout.paragraphs.len())
    }

    /// Draws some of the paragraphs of a text where they are in all of it.
    pub fn text_part(&self, layout: &TextLayout, turn: f64, paragraphs: std::ops::Range<usize>) -> Scene {
        let bounds = layout
            .transform
            .try_invert()
            .map_or_else(Rect::default, |inverse| layout.bounds().transform_to_aabb(inverse));
        let bender = layout.warp.as_ref().and_then(|warp| Bender::new(warp, layout, layout.room, self.render));
        // Text that is stretched into a form fills its room, and one that goes along a path is where its
        // letters are.
        let bounds = match &bender {
            Some(bender) if bender.stretches() => Rect::from_size(layout.room),
            Some(bender) => bender.bounds(layout).unwrap_or(bounds),
            None => bounds,
        };
        let text = TextPainter { painter: self, layout, bounds, bender };
        let mut scene = Scene::new();
        // The text of a line with the same effects has them together: its letters do not shade each
        // other. Every line has its own shadow: a flat one lies at the feet of its letters.
        let mut parts: Vec<(usize, Arc<Effects>, Scene)> = Vec::new();
        let lines = layout.lines.iter().enumerate();
        for (index, line) in lines.filter(|(_, line)| paragraphs.contains(&line.paragraph)) {
            if line.is_first {
                text.bullet(&mut scene, line);
            }
            let paragraph = &layout.paragraphs[line.paragraph];
            for run in paragraph.shaped.visual_runs(&line.line) {
                let Some(properties) = paragraph.runs.get(run.run) else { continue };
                let target = match properties.effects.as_ref().filter(|effects| !effects.is_empty()) {
                    Some(effects) => {
                        let known = |part: &(usize, Arc<Effects>, Scene)| part.0 == index && part.1 == *effects;
                        let place = parts.iter().position(known).unwrap_or_else(|| {
                            parts.push((index, Arc::clone(effects), Scene::new()));
                            parts.len() - 1
                        });
                        &mut parts[place].2
                    }
                    None => &mut scene,
                };
                text.run(target, (index, line), &run, properties);
            }
        }
        for (_, effects, mut body) in parts {
            // The effects are around the letters themselves, not around their lines.
            let bounds = body.bounds();
            let outline = effects.inner_shadow.as_ref().and_then(|_| letters(&body, self.render));
            let effects = &Styled { value: effects, placeholder: None };
            if let Some(outline) = &outline {
                self.inner_shadow(&mut body, effects, outline, 1.0, turn);
            }
            let input = EffectInput { bounds, outline, turn, is_solid: false, effects };
            scene.append(&self.apply_effects(body, &input));
        }
        if layout.is_cut {
            // The lines go as far to the sides as they do without it.
            let all = scene.bounds();
            let seen = Rect::new(all.x, all.y, all.width, (layout.room.height - all.y).max(0.0));
            let clip = Some(rectangle_path(seen).to_geometry(self.render));
            let mut cut = Scene::new();
            cut.group(Group { clip, content: Rc::new(scene), ..Group::default() });
            scene = cut;
        }
        let mut result = Scene::new();
        if layout.transform == Matrix::IDENTITY {
            result.append(&scene);
        } else {
            result.group(Group { transform: Some(layout.transform), content: Rc::new(scene), ..Group::default() });
        }
        result
    }
}
