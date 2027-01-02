//! The lines of a paragraph: grounds, glyphs, and the lines under and through them.

use super::ink::{Ground, Side};
use super::{upright, PaintOptions, Sheet};
use crate::context::{Look, Rgb};
use crate::flow::ParagraphBox;
use crate::lines::LineBox;
use crate::objects::{Area, Inline, Piece, RubyBox};
use crate::shape::{author_color, Shape, ShapeRun};
use crate::units::{eighths, points};
use ferroui_document_text::{Face, ItemKind, LineEnd, VisualRun};
use ferroui_drawingml::drawing::{Group, Scene};
use ferroui_geometry::{Matrix, Point, Rect};
use ferroui_rendering_contracts::media::text_formatting::GlyphInfo;
use ferroui_rendering_contracts::media::{GlyphInfoList, GlyphRun, IBrush};
use ferroui_rendering_contracts::utilities::ReadOnlyMemory;
use ferroui_word_model::*;
use std::rc::Rc;
use std::sync::Arc;

/// The lines of a paragraph as they were painted last.
pub(crate) struct LinesScene {
    first: usize,
    last: usize,
    options: PaintOptions,
    ground: Ground,
    upright: bool,
    scene: Rc<Scene>,
    /// The heights of lines with revisions, from the origin of the paragraph.
    changes: Rc<Vec<(f64, f64)>>,
}

/// The ground behind the fields of forms.
const FORM_GROUND: Rgb = [0xD9; 3];

/// A line under or through text, over one or more runs.
#[derive(Clone, Copy, PartialEq)]
struct Stroke {
    left: f64,
    right: f64,
    y: f64,
    width: f64,
    kind: UnderlineKind,
    color: Rgb,
}

/// The lines that are collected along one line of text.
#[derive(Default)]
struct Strokes(Vec<Stroke>);

impl Strokes {
    fn add(&mut self, stroke: Stroke) {
        if stroke.right <= stroke.left {
            return;
        }
        if let Some(last) = self.0.last_mut() {
            let joins = (last.right - stroke.left).abs() < 0.05
                && (last.kind, last.color) == (stroke.kind, stroke.color);
            if joins {
                // One line under text of several sizes stands below the largest of them.
                last.right = stroke.right;
                last.y = last.y.max(stroke.y);
                last.width = last.width.max(stroke.width);
                return;
            }
        }
        self.0.push(stroke);
    }
}

impl Sheet<'_> {
    /// Draws a paragraph with its ground and its borders.
    pub fn paragraph(
        &self,
        scene: &mut Scene,
        paragraph: &ParagraphBox,
        corner: (f64, f64),
        ground: Ground,
    ) {
        let node = &paragraph.node;
        let props = node.props();
        let metrics = node.metrics(self.context);
        let resolver = &self.context.resolver;
        let own = props
            .shading
            .as_ref()
            .and_then(|shading| resolver.shade(shading));
        let (x, y) = (corner.0 + paragraph.left, corner.1);
        let width = paragraph.lines.width();
        let start = metrics.start + metrics.first.min(0.0);
        let (mut left, mut right) = (start, width - metrics.end);
        if metrics.right_to_left {
            (left, right) = (metrics.end, width - start);
        }
        let borders = props.borders.as_deref();
        let outset = |border: Option<&Border>| {
            border
                .filter(|border| border.is_visible())
                .map_or(0.0, |border| {
                    points(f64::from(border.space)) + eighths(border.width())
                })
        };
        let mut area = Area {
            left: x + left,
            top: y + paragraph.top,
            right: x + right,
            bottom: y + paragraph.bottom,
        };
        if let Some(borders) = borders {
            area.left -= outset(borders.left.as_ref());
            area.right += outset(borders.right.as_ref());
            if !paragraph.joins_below && paragraph.last < paragraph.lines.lines.len() {
                area.bottom += outset(borders.bottom.as_ref());
            }
        }
        if let Some(own) = own {
            self.ink.fill(scene, area, own);
        }
        let ground = ground.with(own);
        if let Some(borders) = borders {
            let mut draw = |border: &Option<Border>, side: Side, along: (f64, f64), at: f64| {
                let Some(border) = border else { return };
                let color = resolver
                    .rgb(&border.color)
                    .unwrap_or_else(|| ground.readable());
                self.ink.border(scene, border, side, along, at, color);
            };
            draw(
                &borders.left,
                Side::Left,
                (area.top, area.bottom),
                area.left,
            );
            draw(
                &borders.right,
                Side::Right,
                (area.top, area.bottom),
                area.right,
            );
            if !paragraph.joins_above {
                draw(&borders.top, Side::Top, (area.left, area.right), area.top);
            } else {
                draw(
                    &borders.between,
                    Side::Top,
                    (area.left, area.right),
                    area.top,
                );
            }
            if !paragraph.joins_below {
                draw(
                    &borders.bottom,
                    Side::Bottom,
                    (area.left, area.right),
                    area.bottom,
                );
            }
        }
        for bar in &metrics.bars {
            let pen = self.ink.pen(ground.readable(), 1.0, None, false);
            self.ink
                .line(scene, (x + bar, area.top), (x + bar, area.bottom), pen);
        }

        let origin = (self.ink.snap(x), self.ink.snap(y + paragraph.origin));
        node.set_column(self.context, Some(paragraph.lines.width()));
        let shape = node.shape(self.context, self.live);
        let (lines, changes) = self.lines(paragraph, &shape, ground);
        if !lines.is_empty() {
            scene.transformed(&lines, Matrix::create_translation(origin.0, origin.1));
        }
        if !changes.is_empty() {
            self.changes.borrow_mut().extend(
                changes
                    .iter()
                    .map(|(top, bottom)| (origin.1 + top, origin.1 + bottom)),
            );
        }
        if shape.has_objects {
            // Objects change on their own, so they are not kept with the text.
            for line in paragraph.boxes() {
                for run in shape.text.visual_runs(&line.line) {
                    let ItemKind::Object(size) = run.kind else {
                        continue;
                    };
                    let Some((object, _)) =
                        shape.runs.get(run.run).and_then(|run| run.object.as_ref())
                    else {
                        continue;
                    };
                    let corner = (origin.0 + line.left, origin.1 + line.top + line.baseline);
                    if let Some(rect) =
                        crate::objects::inline_rect(self.context, object, size, run.x, corner)
                    {
                        let (at, size) = ((rect.x, rect.y), (rect.width, rect.height));
                        self.drawing(scene, object, at, size, ground);
                    }
                }
            }
        }
    }

    #[allow(clippy::type_complexity)] // The scene and the heights of the changed lines.
    fn lines(
        &self,
        paragraph: &ParagraphBox,
        shape: &Shape,
        ground: Ground,
    ) -> (Rc<Scene>, Rc<Vec<(f64, f64)>>) {
        let upright = self.upright.get();
        let wanted = (paragraph.first, paragraph.last, self.options, ground);
        let mut known = paragraph.lines.scenes.borrow_mut();
        let found = known
            .iter()
            .filter(|known| known.upright == upright)
            .find(|known| (known.first, known.last, known.options, known.ground) == wanted);
        if let Some(found) = found {
            return (found.scene.clone(), found.changes.clone());
        }
        let mut scene = Scene::new();
        let mut changes = Vec::new();
        for (index, line) in paragraph.boxes().iter().enumerate() {
            self.line(&mut scene, shape, line, ground);
            if let Some(label) = shape
                .label
                .as_ref()
                .filter(|_| index == 0 && paragraph.starts())
            {
                let color = label.look.color.unwrap_or_else(|| ground.readable());
                let origin = (paragraph.lines.label, line.top + line.baseline);
                let painted = label.picture.is_some_and(|picture| {
                    let size = label.look.size;
                    self.bullet(
                        &mut scene,
                        picture,
                        Rect::new(origin.0, origin.1 - size * 0.85, size, size),
                    )
                });
                if !painted {
                    let mut strokes = Strokes::default();
                    for run in label.shape.visual_runs(&label.line) {
                        self.glyphs(&mut scene, &run, origin, color, &label.look);
                        self.underline(&mut strokes, &run, origin, color, &label.look);
                    }
                    self.strokes(&mut scene, &strokes);
                }
            }
            let range = line.line.start as usize..line.line.end as usize;
            if self.is_changed(paragraph, shape, line, range) {
                changes.push((line.top, line.bottom()));
            }
        }
        let scene = Rc::new(scene);
        let changes = Rc::new(changes);
        if known.len() >= 2 {
            known.remove(0);
        }
        known.push(LinesScene {
            first: paragraph.first,
            last: paragraph.last,
            options: self.options,
            ground,
            upright,
            scene: scene.clone(),
            changes: changes.clone(),
        });
        (scene, changes)
    }

    /// Whether a line has revisions.
    fn is_changed(
        &self,
        paragraph: &ParagraphBox,
        shape: &Shape,
        line: &LineBox,
        range: std::ops::Range<usize>,
    ) -> bool {
        if self.context.options.markup != crate::context::Markup::All {
            return false;
        }
        let text =
            shape.text.items().iter().filter(|item| {
                (item.start as usize) < range.end && item.end as usize > range.start
            });
        let runs = text.filter_map(|item| shape.runs.get(item.run as usize));
        let paragraph_node = paragraph.node.paragraph();
        let mut changed = runs.into_iter().any(|run| {
            run.revision.is_some()
                || paragraph_node
                    .runs
                    .get(run.run as usize)
                    .is_some_and(|run| run.props.change.is_some())
        });
        changed |= paragraph_node.props.change.is_some();
        changed |=
            line.line.ends == LineEnd::Paragraph && !paragraph_node.mark_revisions.is_empty();
        changed
    }

    fn line(&self, scene: &mut Scene, shape: &Shape, line: &LineBox, ground: Ground) {
        let baseline = line.top + line.baseline;
        let runs: Vec<VisualRun<'_>> = shape.text.visual_runs(&line.line).collect();
        let ground_of = |run: usize| {
            let own = shape.look_at(run).ground;
            own.or_else(|| {
                let run = shape.runs.get(run);
                let is_shaded = self.options.form_shading && run.is_some_and(|run| run.in_form);
                is_shaded.then_some(FORM_GROUND)
            })
        };
        let (top, bottom) = self.text_span(line);
        // The grounds lie below all glyphs, which may reach over their run.
        let mut last: Option<(Area, Rgb)> = None;
        let content_end = line.line.content_end as usize;
        let ends = line.line.ends == LineEnd::Paragraph;
        // Spaces at which a line wraps hang over its end and have neither ground nor underline.
        let trimmed =
            |run: &VisualRun<'_>| !ends && run.start >= content_end && *run.kind != ItemKind::Tab;
        for run in runs.iter().filter(|run| !trimmed(run)) {
            let left = line.left + run.x;
            let area = Area {
                left,
                top,
                right: left + run.width,
                bottom,
            };
            match (&mut last, ground_of(run.run)) {
                (Some((known, color)), Some(new))
                    if *color == new && (known.right - left).abs() < 0.05 =>
                {
                    known.right = area.right;
                }
                (_, new) => {
                    if let Some((area, color)) = last.take() {
                        self.ink.fill(scene, area, color);
                    }
                    last = new.map(|color| (area, color));
                }
            }
        }
        if let Some((area, color)) = last {
            self.ink.fill(scene, area, color);
        }

        let mut strokes = Strokes::default();
        let mut through: Vec<Strokes> = vec![Strokes::default(), Strokes::default()];
        for run in &runs {
            let shape_run = shape.runs.get(run.run);
            let look = shape.look_at(run.run);
            let revision = shape_run.and_then(revision_of);
            let color = match &revision {
                Some(revision) => revision.color,
                None => look
                    .color
                    .unwrap_or_else(|| ground.with(ground_of(run.run)).readable()),
            };
            let origin = (line.left, baseline);
            match run.kind {
                ItemKind::Text { .. } => {
                    self.glyphs(scene, run, origin, color, look);
                    if let Some(mark) = look.props.emphasis {
                        self.emphasis(scene, shape.text.text(), run, origin, color, mark);
                    }
                }
                ItemKind::Tab | ItemKind::TabTo(_) => self.leader(scene, run, origin, color),
                ItemKind::Object(size) => {
                    if let Some((object, inline)) = shape_run.and_then(|run| run.object.as_ref()) {
                        let at = (line.left + run.x, baseline);
                        self.inline(scene, object, inline, at, size.width, look, color);
                    }
                }
                _ => {}
            }
            if self.options.marks {
                self.marks(scene, shape, run, origin, look);
            }
            if trimmed(run) {
                continue;
            }
            self.underline(&mut strokes, run, origin, color, look);
            self.strike(&mut through[0], run, origin, color, look);
            if let Some(revision) = revision {
                let face = run.face;
                let size = look.size;
                let (left, right) = (line.left + run.x, line.left + run.x + run.width);
                let under = baseline + face.underline_position.max(0.08) * size;
                let middle = baseline - face.strike_position * size;
                let width = (size * 0.05).max(0.7);
                let kind = if revision.moved {
                    UnderlineKind::Double
                } else {
                    UnderlineKind::Single
                };
                let y = if revision.removed { middle } else { under };
                through[1].add(Stroke {
                    left,
                    right,
                    y,
                    width,
                    kind,
                    color,
                });
            }
            if let Some(border) = look
                .props
                .border
                .as_ref()
                .filter(|border| border.is_visible())
            {
                self.character_border(scene, shape, &runs, run, line, border, color);
            }
        }
        self.strokes(scene, &strokes);
        through
            .iter()
            .for_each(|strokes| self.strokes(scene, strokes));
        if let Some((glyphs, run)) = shape
            .text
            .hyphen_run(&self.context.text, &line.line, baseline)
        {
            let look = shape.look_at(run);
            let color = look
                .color
                .unwrap_or_else(|| ground.with(look.ground).readable());
            let at = glyphs.baseline_origin();
            glyphs.set_baseline_origin(Point::new(at.x + line.left, at.y));
            self.ink.letters(scene, &glyphs, color);
        }
        if self.options.marks {
            self.end_mark(scene, shape, line);
        }
    }

    /// The top and the bottom of the text of a line, without the room of the spacing.
    fn text_span(&self, line: &LineBox) -> (f64, f64) {
        let text = &line.line;
        let baseline = line.top + line.baseline;
        let top = baseline - f64::from(text.ascent + text.gap);
        let bottom = baseline + f64::from(text.descent);
        (
            top.max(line.top - 0.5),
            bottom.min(line.top + line.height + 0.5),
        )
    }

    /// Draws the glyphs of a run, with the effects of its look.
    fn glyphs(
        &self,
        scene: &mut Scene,
        run: &VisualRun<'_>,
        (x, baseline): (f64, f64),
        color: Rgb,
        look: &Look,
    ) {
        let Some(glyphs) = run.glyph_run(baseline) else {
            return;
        };
        let scale = run.scale();
        let origin = glyphs.baseline_origin();
        glyphs.set_baseline_origin(Point::new(origin.x + x / scale, origin.y));
        let props = &look.props;
        let on = |value: Option<bool>| value == Some(true);
        let special = on(props.outline)
            || on(props.shadow)
            || on(props.emboss)
            || on(props.imprint)
            || props
                .effects
                .as_ref()
                .is_some_and(|effects| !effects.is_empty());
        let draw = |scene: &mut Scene, glyphs: &Rc<GlyphRun>| {
            if special {
                self.effects(scene, glyphs, color, look);
            } else {
                self.ink.letters(scene, glyphs, color);
            }
        };
        if scale == 1.0 && !special && !self.upright.get() {
            draw(scene, &glyphs);
            return;
        }
        let mut text = Scene::new();
        if self.upright.get() {
            upright::glyphs(&mut text, &glyphs, run.size, draw);
        } else {
            draw(&mut text, &glyphs);
        }
        if scale == 1.0 {
            scene.append(&text);
        } else {
            scene.transformed(&Rc::new(text), Matrix::create_scale(scale, 1.0));
        }
    }

    /// Glyphs with an outline, a shadow or the effects of newer files.
    fn effects(&self, scene: &mut Scene, glyphs: &Rc<GlyphRun>, color: Rgb, look: &Look) {
        let props = &look.props;
        let on = |value: Option<bool>| value == Some(true);
        let origin = glyphs.baseline_origin();
        let copy = |scene: &mut Scene, by: f64, color: Rgb| {
            glyphs.set_baseline_origin(Point::new(origin.x + by, origin.y + by));
            scene.glyphs(glyphs.platform_impl(), self.ink.plain_brush(color));
            glyphs.set_baseline_origin(origin);
        };
        let step = (look.size / 24.0).clamp(0.7, 3.0);
        if on(props.emboss) || on(props.imprint) {
            let sign = if on(props.emboss) { 1.0 } else { -1.0 };
            copy(scene, -step * sign, [0xFF, 0xFF, 0xFF]);
            copy(scene, step * sign, [0x80, 0x80, 0x80]);
            let face = if color == [0, 0, 0] {
                [0xF0, 0xF0, 0xF0]
            } else {
                color
            };
            return copy(scene, 0.0, face);
        }
        if on(props.shadow) {
            copy(scene, step * 1.3, [0xA0, 0xA0, 0xA0]);
        }
        if on(props.outline) {
            if let Some(outline) = glyphs.try_build_geometry_impl() {
                let fill: Rc<dyn IBrush> = self.ink.plain_brush([0xFF, 0xFF, 0xFF]);
                let pen = self
                    .ink
                    .pen(color, (look.size / 40.0).max(0.5), None, false);
                return scene.geometry(&outline, Some(fill), Some(pen));
            }
        }
        match props
            .effects
            .as_deref()
            .filter(|effects| !effects.is_empty())
        {
            Some(effects) => self.text_effects(scene, glyphs, color, effects),
            None => copy(scene, 0.0, color),
        }
    }

    fn underline(
        &self,
        strokes: &mut Strokes,
        run: &VisualRun<'_>,
        (x, baseline): (f64, f64),
        color: Rgb,
        look: &Look,
    ) {
        let hidden = look.hidden;
        let Some((kind, own)) = look
            .underline
            .or(hidden.then_some((UnderlineKind::Dotted, None)))
        else {
            return;
        };
        let (left, right) = (x + run.x, x + run.x + run.width);
        let face: &Face = run.face;
        // A superscript has its line under the text beside it.
        let size = look.size;
        let width = (face.underline_thickness * size).max(0.5);
        let position = face.underline_position.max(face.underline_thickness) * size;
        let y = baseline + position;
        let color = own.unwrap_or(color);
        if kind == UnderlineKind::Words {
            for (left, right) in run_words(run) {
                strokes.add(Stroke {
                    left: x + left,
                    right: x + right,
                    y,
                    width,
                    kind: UnderlineKind::Single,
                    color,
                });
            }
            return;
        }
        strokes.add(Stroke {
            left,
            right,
            y,
            width,
            kind,
            color,
        });
    }

    fn strike(
        &self,
        strokes: &mut Strokes,
        run: &VisualRun<'_>,
        (x, baseline): (f64, f64),
        color: Rgb,
        look: &Look,
    ) {
        let props = &look.props;
        let (one, two) = (
            props.strike == Some(true),
            props.double_strike == Some(true),
        );
        if !(one || two) {
            return;
        }
        let rise = f64::from(run.style.style().rise);
        let y = baseline - rise - run.face.strike_position * run.size;
        let width = (run.face.strike_thickness * run.size).max(0.5);
        let kind = if two {
            UnderlineKind::Double
        } else {
            UnderlineKind::Single
        };
        strokes.add(Stroke {
            left: x + run.x,
            right: x + run.x + run.width,
            y,
            width,
            kind,
            color,
        });
    }

    fn strokes(&self, scene: &mut Scene, strokes: &Strokes) {
        for stroke in &strokes.0 {
            let ends = (stroke.left, stroke.right);
            self.ink.underline(
                scene,
                stroke.kind,
                ends,
                stroke.y,
                stroke.width,
                stroke.color,
            );
        }
    }

    /// The border around characters, drawn with the first run that has it.
    #[allow(clippy::too_many_arguments)] // The line with its runs and the border on it.
    fn character_border(
        &self,
        scene: &mut Scene,
        shape: &Shape,
        runs: &[VisualRun<'_>],
        run: &VisualRun<'_>,
        line: &LineBox,
        border: &Border,
        color: Rgb,
    ) {
        let has =
            |run: &VisualRun<'_>| shape.look_at(run.run).props.border.as_ref() == Some(border);
        let Some(at) = runs.iter().position(|other| std::ptr::eq(other, run)) else {
            return;
        };
        if at > 0 && has(&runs[at - 1]) {
            return;
        }
        let right = runs[at..]
            .iter()
            .take_while(|run| has(run))
            .last()
            .map_or(0.0, |run| run.x + run.width);
        let (top, bottom) = self.text_span(line);
        let area = Area {
            left: line.left + run.x,
            top,
            right: line.left + right,
            bottom,
        };
        let color = self.context.resolver.rgb(&border.color).unwrap_or(color);
        self.ink.frame(scene, border, area, color);
    }

    /// A row of equal glyphs over a width; they stand in line with those of other lines.
    fn leader(
        &self,
        scene: &mut Scene,
        run: &VisualRun<'_>,
        (x, baseline): (f64, f64),
        color: Rgb,
    ) {
        let code = match run.leader() {
            1 => '.',
            2 => '-',
            3 | 4 => {
                let width = run.face.underline_thickness
                    * run.size
                    * if run.leader() == 4 { 2.0 } else { 1.0 };
                let y = baseline + run.face.underline_position * run.size;
                let ends = (x + run.x, x + run.x + run.width);
                return self
                    .ink
                    .underline(scene, UnderlineKind::Single, ends, y, width, color);
            }
            5 => '\u{B7}',
            _ => return,
        };
        let typeface = &run.face.typeface;
        let Some(glyph) = typeface.character_to_glyph_map().try_get_glyph(code as i32) else {
            return;
        };
        let em = f64::from(typeface.metrics().design_em_height.max(1));
        let advance = f64::from(
            typeface
                .try_get_horizontal_glyph_advance(glyph)
                .unwrap_or(0),
        ) / em
            * run.size;
        if advance <= 0.0 {
            return;
        }
        let first = ((x + run.x + advance * 0.25) / advance).ceil();
        let count = ((x + run.x + run.width) / advance - first).floor();
        if count < 1.0 {
            return;
        }
        let count = (count as usize).min(4000);
        let glyphs: Vec<GlyphInfo> = (0..count)
            .map(|index| GlyphInfo::new(glyph, index as i32, advance))
            .collect();
        let text = vec![code as u16; count];
        let row = GlyphRun::new(
            typeface.clone(),
            run.size,
            ReadOnlyMemory::from_slice(&text),
            GlyphInfoList::from(glyphs),
            Some(Point::new(first * advance, baseline)),
            0,
        );
        self.ink.letters(scene, &row, color);
    }

    #[allow(clippy::too_many_arguments)] // The object with its place and its look.
    fn inline(
        &self,
        scene: &mut Scene,
        object: &Arc<Object>,
        inline: &Inline,
        (x, baseline): (f64, f64),
        width: f64,
        look: &Look,
        color: Rgb,
    ) {
        match inline {
            Inline::Ruby(ruby) => self.ruby(scene, ruby, (x, baseline), color),
            Inline::Small(small) => {
                let at = Matrix::create_translation(x, baseline);
                let outer = self.upright.replace(self.upright.get() && !small.is_level);
                for (piece, place) in &small.pieces {
                    let mut text = Scene::new();
                    self.piece(&mut text, piece, (0.0, 0.0), color);
                    scene.transformed(&Rc::new(text), *place * at);
                }
                for stroke in &small.strokes {
                    let points: Vec<(f64, f64)> = stroke
                        .points
                        .iter()
                        .map(|(left, down)| (x + left, baseline + down))
                        .collect();
                    let path = self.ink.path(&points, stroke.is_curved);
                    let pen = self.ink.pen(color, stroke.width, None, false);
                    scene.geometry(&path, None, Some(pen));
                }
                self.upright.set(outer);
            }
            Inline::Equation(equation, piece) => {
                if let Some(piece) = equation.piece(self.context, *piece, color) {
                    let at = Matrix::create_translation(x, baseline);
                    scene.transformed(piece.scene(), at);
                }
            }
            Inline::None
                if matches!(**object, Object::Separator | Object::ContinuationSeparator) =>
            {
                let y = baseline - look.size * 0.25;
                self.ink.horizontal(scene, (x, x + width), y, 0.9, color);
            }
            _ => {}
        }
    }

    fn ruby(&self, scene: &mut Scene, ruby: &RubyBox, (x, baseline): (f64, f64), color: Rgb) {
        self.piece(scene, &ruby.base, (x + ruby.base_x, baseline), color);
        self.piece(
            scene,
            &ruby.text,
            (x + ruby.text_x, baseline - ruby.raise),
            color,
        );
    }

    fn piece(&self, scene: &mut Scene, piece: &Piece, origin: (f64, f64), color: Rgb) {
        for run in piece.shape.visual_runs(&piece.line) {
            let Some(look) = piece.looks.get(run.run) else {
                continue;
            };
            self.glyphs(scene, &run, origin, look.color.unwrap_or(color), look);
        }
    }

    /// Dots for spaces and arrows for tabs.
    fn marks(
        &self,
        scene: &mut Scene,
        shape: &Shape,
        run: &VisualRun<'_>,
        (x, baseline): (f64, f64),
        look: &Look,
    ) {
        let color = self.options.mark_color;
        match run.kind {
            ItemKind::Tab | ItemKind::TabTo(_) => {
                let (left, right) = (x + run.x + 1.5, x + run.x + run.width - 1.5);
                let y = baseline - look.size * 0.28;
                let head = (look.size * 0.14).min((right - left) / 2.0);
                if head > 0.3 {
                    let pen = || self.ink.pen(color, 0.8, None, false);
                    self.ink.line(scene, (left, y), (right, y), pen());
                    self.ink
                        .line(scene, (right - head, y - head), (right, y), pen());
                    self.ink
                        .line(scene, (right - head, y + head), (right, y), pen());
                }
            }
            ItemKind::Text { .. } => {
                let text = &shape.text.text()[run.start..run.end];
                let dot = (look.size * 0.1).clamp(1.0, 4.0);
                for (index, unit) in text.iter().enumerate() {
                    if !matches!(*unit, 0x20 | 0xA0 | 0x3000) {
                        continue;
                    }
                    let (from, width) = run.place_of(run.start + index);
                    let middle = x + from + width / 2.0;
                    let y = baseline - look.size * 0.28;
                    let rect = Rect::new(middle - dot / 2.0, y - dot / 2.0, dot, dot);
                    let (geometry, pen) = if *unit == 0xA0 {
                        let rect = rect.inflate(dot * 0.4);
                        (
                            self.ink.render.create_ellipse_geometry(rect),
                            Some(self.ink.pen(color, 0.7, None, false)),
                        )
                    } else {
                        (self.ink.render.create_ellipse_geometry(rect), None)
                    };
                    let brush = pen.is_none().then(|| self.ink.plain_brush(color));
                    scene.geometry(&geometry, brush, pen);
                }
            }
            _ => {}
        }
    }

    /// The sign at the end of a paragraph or a line.
    fn end_mark(&self, scene: &mut Scene, shape: &Shape, line: &LineBox) {
        use ferroui_document_text::BreakKind;
        let (text, name) = match line.line.ends {
            LineEnd::Paragraph => ("\u{B6}", ""),
            LineEnd::Break(BreakKind::Line) => ("\u{21B5}", ""),
            LineEnd::Break(BreakKind::Page) => ("", "Page Break"),
            LineEnd::Break(BreakKind::Column) => ("", "Column Break"),
            _ => return,
        };
        let color = self.options.mark_color;
        let end = line.line.content_end as usize;
        let x = line.left
            + shape
                .text
                .position(
                    &line.line,
                    line.line.end as usize,
                    end < line.line.end as usize,
                )
                .max(shape.text.position(&line.line, end, false));
        let baseline = line.top + line.baseline;
        if name.is_empty() {
            let look = &shape.mark;
            let Some(sign) = self.context.sign(text, look) else {
                return;
            };
            for run in sign.shape.visual_runs(&sign.line) {
                let Some(glyphs) = run.glyph_run(baseline) else {
                    continue;
                };
                let at = glyphs.baseline_origin();
                glyphs.set_baseline_origin(Point::new(at.x + x + 0.5, at.y));
                scene.glyphs(glyphs.platform_impl(), self.ink.plain_brush(color));
            }
            return;
        }
        let right = line.left + f64::from(line.line.available as f32);
        let y = baseline - shape.mark.size * 0.28;
        let pen = self.ink.pen(color, 0.8, Some(&[2.0, 2.0]), false);
        if right > x + 4.0 {
            self.ink.line(scene, (x + 2.0, y), (right, y), pen);
        }
    }
}

/// How a run with a revision looks.
struct RevisionLook {
    color: Rgb,
    removed: bool,
    moved: bool,
}

fn revision_of(run: &ShapeRun) -> Option<RevisionLook> {
    let WrapKind::Revision(revision) = &run.revision.as_ref()?.kind else {
        return None;
    };
    let (removed, moved) = match revision.kind {
        RevisionKind::Inserted => (false, false),
        RevisionKind::Deleted => (true, false),
        RevisionKind::MovedTo => (false, true),
        RevisionKind::MovedFrom => (true, true),
    };
    let color = if moved {
        [0x00, 0x80, 0x00]
    } else {
        author_color(&revision.author.name)
    };
    Some(RevisionLook {
        color,
        removed,
        moved,
    })
}

/// The words of a run as left and right edges on the line.
fn run_words(run: &VisualRun<'_>) -> Vec<(f64, f64)> {
    let mut words: Vec<(f64, f64)> = Vec::new();
    if !matches!(run.kind, ItemKind::Text { .. }) {
        return words;
    }
    for at in run.start..run.end {
        if matches!(run.unit(at), 0x20 | 0xA0 | 0x3000) {
            continue;
        }
        let (left, width) = run.place_of(at);
        match words.last_mut() {
            Some(last) if (last.1 - left).abs() < 0.05 => last.1 = left + width,
            Some(last) if (last.0 - left - width).abs() < 0.05 => last.0 = left,
            _ => words.push((left, left + width)),
        }
    }
    words
}

/// Adds a scene under a clip.
pub(crate) fn clipped(
    scene: &mut Scene,
    content: Scene,
    clip: Arc<dyn ferroui_rendering_contracts::platform::IGeometryImpl>,
) {
    scene.group(Group {
        clip: Some(clip),
        content: Rc::new(content),
        ..Group::default()
    });
}
