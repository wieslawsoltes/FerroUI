//! Slides in the middle of their animations.

use super::lay_out::{LaidShape, LaidSheet};
use super::SlideRenderer;
use crate::model::{Shape, ShapeContent};
use crate::timing::{Base, Change, ChartStep, State, Target};
use crate::transition::Frame;
use ferroui_drawingml::color::{DrawingColor, Rgba, TransformKind};
use ferroui_drawingml::drawing::{Group, Layer, Scene};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::geometry::{build_geometry, PathCommand, PathFill, ShapePath};
use ferroui_drawingml::line::Line;
use ferroui_drawingml::text::{CharacterProperties, TextBody, TextPosition, TextRange, UnderlineKind};
use ferroui_geometry::{Matrix, Point, Rect, Size};
use ferroui_rendering_contracts::media::imaging::BitmapBlendingMode;
use rustc_hash::FxHashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

/// What everything on a slide that is animated looks like.
pub type States = FxHashMap<Target, State>;

/// How a shape of a slide looks at a moment of its animations.
#[derive(Clone, Debug, PartialEq)]
pub enum ShapeLook {
    /// As it is without them.
    Plain,
    /// It is not seen.
    Gone,
    /// As it is without them, but moved, turned or larger by a transform on the slide, and with an
    /// opacity. A compositor shows that without drawing the shape again.
    Posed { transform: Matrix, opacity: f64 },
    /// Drawn in the states of the shape and of its parts.
    Drawn(Vec<(Target, State)>),
}

/// A color as one of a document.
pub(super) fn drawing_color(color: Rgba) -> DrawingColor {
    let part = |part: f64| (part.clamp(0.0, 1.0) * 255.0).round() as u32;
    let result = DrawingColor::rgb(part(color.red) << 16 | part(color.green) << 8 | part(color.blue));
    match color.alpha < 1.0 {
        true => result.with(TransformKind::Alpha, (color.alpha * 100_000.0).round() as i32),
        false => result,
    }
}

/// A rectangle as an outline.
pub(super) fn outline(areas: impl IntoIterator<Item = Rect>) -> ShapePath {
    let mut commands = Vec::new();
    for area in areas {
        let corners = [area.top_right(), area.bottom_right(), area.bottom_left()];
        commands.push(PathCommand::MoveTo(area.top_left()));
        commands.extend(corners.map(PathCommand::LineTo));
        commands.push(PathCommand::Close);
    }
    ShapePath { commands, fill: PathFill::Normal, is_stroked: false, is_extrusion_allowed: false }
}

fn paragraph_range(target: &Target) -> Option<Range<usize>> {
    match target {
        Target::Paragraphs(_, first, last) => Some(*first as usize..*last as usize + 1),
        _ => None,
    }
}

impl SlideRenderer {
    /// Where a target of a slide is before it is animated.
    pub fn base(&self, sheet: &LaidSheet, target: &Target) -> Base {
        let Some(laid) = target.shape().and_then(|shape| sheet.shape(shape)) else {
            return Base { center: Point::new(0.5, 0.5), width: 1.0, height: 1.0, rotation: 0.0 };
        };
        let area = self.area_of(laid, target);
        let center = area.center() * laid.to_sheet();
        Base {
            center: Point::new(center.x / sheet.size.width, center.y / sheet.size.height),
            width: area.width / sheet.size.width,
            height: area.height / sheet.size.height,
            rotation: laid.transform.rotation_degrees(),
        }
    }

    /// The area of a target in the coordinates of its shape.
    fn area_of(&self, laid: &LaidShape, target: &Target) -> Rect {
        let text = laid.text.as_ref();
        let area = match (target, text, &laid.shape.text) {
            (Target::Paragraphs(_, first, last), Some(text), _) => {
                text.paragraph_bounds(*first as usize..*last as usize + 1)
            }
            (Target::Characters(_, start, end), Some(text), Some(body)) => {
                let boxes = text.character_bounds(body, *start..*end);
                boxes.into_iter().reduce(|one, two| one.union(two)).unwrap_or_default()
            }
            (Target::Chart(_, step), ..) => self.chart(laid).map(|chart| chart.area_of(*step)).unwrap_or_default(),
            (Target::Diagram(_, point), ..) => {
                let child = laid.children.iter().find(|child| child.shape.diagram_point() == Some(point));
                child.map(|child| Rect::from_size(child.size()).transform_to_aabb(child.matrix)).unwrap_or_default()
            }
            _ => Rect::default(),
        };
        if area.width > 0.0 && area.height > 0.0 {
            area
        } else {
            Rect::from_size(laid.size())
        }
    }

    /// A slide at a moment of its animations.
    pub fn animated_frame(&self, sheet: &LaidSheet, states: &States) -> Frame {
        if states.is_empty() {
            return self.frame(sheet);
        }
        let mut content = Scene::new();
        for laid in sheet.behind.iter().flat_map(|shapes| shapes.iter()) {
            if !laid.is_left_out {
                content.transformed(&self.scene(laid), laid.to_sheet());
            }
        }
        for laid in sheet.shapes.iter().filter(|laid| !laid.is_left_out) {
            self.animated_shape(&mut content, sheet, laid, states);
        }
        Frame::new(Rc::clone(&sheet.background), Rc::new(content))
    }

    /// How a shape of a slide looks in the states of the slide.
    pub fn look_of(&self, sheet: &LaidSheet, laid: &LaidShape, states: &States) -> ShapeLook {
        if states.is_empty() {
            return ShapeLook::Plain;
        }
        let mut own = Vec::new();
        laid.shape.visit(&mut |shape| {
            let of_shape = states.iter().filter(|(target, _)| target.shape() == Some(shape.id));
            own.extend(of_shape.map(|(target, state)| (target.clone(), state.clone())));
        });
        let id = laid.shape.id;
        let whole = own.iter().find(|(target, _)| *target == Target::Shape(id)).map(|(_, state)| state);
        match (whole, own.len()) {
            (_, 0) => ShapeLook::Plain,
            (Some(state), _) if state.is_gone() => ShapeLook::Gone,
            (Some(state), 1) if state.reveal.is_none() && !state.is_recolored() => {
                let matrix = laid.to_sheet();
                match matrix.try_invert() {
                    Some(inverse) => {
                        let posed = pose(Rect::from_size(laid.size()), matrix, state, sheet.size);
                        ShapeLook::Posed { transform: inverse * posed, opacity: state.opacity }
                    }
                    None => ShapeLook::Gone,
                }
            }
            _ => ShapeLook::Drawn(own),
        }
    }

    /// The shape in the states of [`ShapeLook::Drawn`], where it is on its slide.
    pub fn drawn_look(&self, sheet: &LaidSheet, laid: &Rc<LaidShape>, states: &[(Target, State)]) -> Scene {
        let mut scene = Scene::new();
        self.animated_shape(&mut scene, sheet, laid, &states.iter().cloned().collect());
        scene
    }

    fn animated_shape(&self, scene: &mut Scene, sheet: &LaidSheet, laid: &Rc<LaidShape>, states: &States) {
        let id = laid.shape.id;
        let own: Vec<(&Target, &State)> = states.iter().filter(|(target, _)| target.shape() == Some(id)).collect();
        let has_children = |laid: &LaidShape| {
            let mut found = false;
            laid.shape.visit(&mut |child| {
                found |= child.id != id && states.keys().any(|target| target.shape() == Some(child.id));
            });
            found
        };
        if own.is_empty() {
            if laid.shape.is_group() && has_children(laid) {
                for child in laid.children.iter().filter(|child| !child.is_left_out) {
                    self.animated_shape(scene, sheet, child, states);
                }
            } else {
                scene.transformed(&self.scene(laid), laid.to_sheet());
            }
            return;
        }
        let plain = State::default();
        let whole = states.get(&Target::Shape(id)).unwrap_or(&plain);
        if whole.is_gone() {
            return;
        }
        let changed;
        let laid = if own.iter().any(|(_, state)| state.is_recolored()) {
            changed = self.recolored(sheet, laid, &own);
            &changed
        } else {
            laid
        };
        let has_parts = own.iter().any(|(target, _)| !matches!(target, Target::Shape(_)));
        let area = Rect::from_size(laid.size());
        if !has_parts {
            self.posed(scene, &self.scene(laid), area, laid.to_sheet(), whole, sheet.size);
            return;
        }
        // The shape and the parts of its text, each in its own state, and then all of it together.
        let mut content = Scene::new();
        let (body, _) = self.parts(laid);
        let body_state = states.get(&Target::Body(id)).unwrap_or(&plain);
        match laid.shape.content {
            ShapeContent::Chart { .. } => self.chart_parts(&mut content, sheet, laid, &own),
            ShapeContent::Diagram(_) => self.diagram_parts(&mut content, sheet, laid, states),
            _ => self.posed(&mut content, &Rc::new(body), area, Matrix::IDENTITY, body_state, sheet.size),
        }
        self.text_parts(&mut content, sheet, laid, &own);
        self.posed(scene, &Rc::new(content), area, laid.to_sheet(), whole, sheet.size);
    }

    /// A chart whose parts are in states of their own.
    fn chart_parts(&self, scene: &mut Scene, sheet: &LaidSheet, laid: &LaidShape, own: &[(&Target, &State)]) {
        let Some(chart) = self.chart(laid) else { return };
        let steps: Vec<(ChartStep, &State)> = own
            .iter()
            .filter_map(|(target, state)| match target {
                Target::Chart(_, step) => Some((*step, *state)),
                _ => None,
            })
            .collect();
        let plain = State::default();
        let parts: Vec<ChartStep> = steps.iter().map(|(step, _)| *step).collect();
        for (step, part, area) in self.chart_steps(&chart, &parts) {
            let state = step.map_or(&plain, |step| steps[step].1);
            self.posed(scene, &Rc::new(part), area, Matrix::IDENTITY, state, sheet.size);
        }
    }

    /// SmartArt whose shapes are in states of their own.
    fn diagram_parts(&self, scene: &mut Scene, sheet: &LaidSheet, laid: &LaidShape, states: &States) {
        let plain = State::default();
        for child in laid.children.iter().filter(|child| !child.is_left_out) {
            let target = child.shape.diagram_point().map(|point| Target::Diagram(laid.shape.id, point.clone()));
            let state = target.and_then(|target| states.get(&target)).unwrap_or(&plain);
            self.posed(scene, &self.scene(child), Rect::from_size(child.size()), child.matrix, state, sheet.size);
        }
    }

    fn text_parts(&self, scene: &mut Scene, sheet: &LaidSheet, laid: &LaidShape, own: &[(&Target, &State)]) {
        let (Some(text), Some(body)) = (&laid.text, &laid.shape.text) else { return };
        let plain = State::default();
        let mut start = 0;
        for index in 0..text.layout.paragraphs.len() {
            let length = body.paragraphs.get(index).map_or(0, |paragraph| paragraph.text().encode_utf16().count());
            let characters = start..start + length as u32;
            start += length as u32 + 1;
            let of_paragraph = own.iter().find_map(|(target, state)| {
                paragraph_range(target).is_some_and(|range| range.contains(&index)).then_some((*target, *state))
            });
            let (target, state) = of_paragraph.unwrap_or((own[0].0, &plain));
            let all = self.text_scene(laid, Some(index..index + 1));
            let mut parts: Vec<(Range<u32>, &State)> = own
                .iter()
                .filter_map(|(target, state)| match target {
                    Target::Characters(_, first, last) if characters.contains(first) => Some((*first..*last, *state)),
                    _ => None,
                })
                .collect();
            if parts.is_empty() {
                let area =
                    if of_paragraph.is_some() { self.area_of(laid, target) } else { Rect::from_size(laid.size()) };
                self.posed(scene, &Rc::new(all), area, Matrix::IDENTITY, state, sheet.size);
                continue;
            }
            parts.sort_by_key(|(range, _)| range.start);
            let all = Rc::new(all);
            let mut done = characters.start;
            let mut add = |range: Range<u32>, state: &State| {
                let boxes = text.character_bounds(body, range);
                let Some(area) = boxes.iter().copied().reduce(|one, two| one.union(two)) else { return };
                // Letters reach over their boxes, most of all to the top and the bottom.
                let clips = boxes.iter().map(|area| {
                    area.inflate_thickness(ferroui_geometry::Thickness::new(0.0, area.height, 0.0, area.height))
                });
                let clip = build_geometry(&*self.render, [&outline(clips)], true);
                let mut part = Scene::new();
                part.group(Group { clip: Some(clip), content: Rc::clone(&all), ..Group::default() });
                self.posed(scene, &Rc::new(part), area, Matrix::IDENTITY, state, sheet.size);
            };
            for (range, state) in parts {
                if range.start > done {
                    add(done..range.start, &plain);
                }
                done = done.max(range.end);
                add(range, state);
            }
            if done < characters.end {
                add(done..characters.end, &plain);
            }
        }
    }

    /// Adds a part in its state. `area` is where it is in its own coordinates, and `matrix` leads
    /// from them to those of `scene`.
    fn posed(&self, scene: &mut Scene, content: &Rc<Scene>, area: Rect, matrix: Matrix, state: &State, slide: Size) {
        if content.is_empty() || state.is_gone() {
            return;
        }
        let mut group = Group { content: Rc::clone(content), ..Group::default() };
        if let Some((reveal, progress)) = state.reveal {
            let visible = reveal.at(content.bounds(), progress);
            group.clip = visible.clip.map(|clip| build_geometry(&*self.render, [&clip], true));
            if visible.offset.x != 0.0 || visible.offset.y != 0.0 {
                let mut moved = Scene::new();
                moved.transformed(content, Matrix::create_translation(visible.offset.x, visible.offset.y));
                group.content = Rc::new(moved);
            }
        }
        if state.opacity < 1.0 {
            group.layer = Some(Layer { blend: BitmapBlendingMode::SourceOver, opacity: state.opacity });
        }
        group.transform = Some(pose(area, matrix, state, slide));
        scene.group(group);
    }

    /// The shape with the colors and the form of its text at the moment.
    fn recolored(&self, sheet: &LaidSheet, laid: &LaidShape, own: &[(&Target, &State)]) -> Rc<LaidShape> {
        let theme = laid.context.theme_context();
        let plain = theme.colors(None);
        let changed = |from: Rgba, changes: &[Change]| {
            drawing_color(changes.iter().fold(from, |color, change| change.apply(color, &plain)))
        };
        let solid = |fill: &Fill, placeholder: Option<Rgba>| match fill {
            Fill::Solid(color) => Some(color.resolve(&theme.colors(placeholder))),
            _ => None,
        };
        let white = Rgba { red: 1.0, green: 1.0, blue: 1.0, alpha: 1.0 };
        let mut shape = Shape::clone(&laid.shape);
        let body = own.iter().find(|(target, _)| matches!(target, Target::Body(_)));
        let whole = own.iter().find(|(target, _)| matches!(target, Target::Shape(_)));
        let is_empty = |fill: Option<&Fill>| matches!(fill, None | Some(Fill::None));
        let is_filled = !is_empty(laid.appearance.fill.as_ref().map(|fill| &fill.value));
        let has_line = !is_empty(laid.appearance.line.as_ref().and_then(|line| line.value.fill.as_ref()));
        let and_shape = |changes: &[Change], state: &State, takes_it: bool| -> Vec<Change> {
            changes.iter().chain(state.shape.iter().filter(|_| takes_it)).cloned().collect()
        };
        for (_, state) in body.into_iter().chain(whole) {
            let (fills, lines) = (and_shape(&state.fill, state, is_filled), and_shape(&state.line, state, has_line));
            if !fills.is_empty() {
                let fill = laid.appearance.fill.as_ref();
                let from = fill.and_then(|fill| solid(&fill.value, fill.placeholder)).unwrap_or(white);
                shape.properties_mut().fill = Some(Fill::Solid(changed(from, &fills)));
            }
            if !lines.is_empty() {
                let old = laid.appearance.line.as_ref();
                let from = old.and_then(|line| solid(line.value.fill.as_ref()?, line.placeholder));
                let color = changed(from.unwrap_or(Rgba::BLACK), &lines);
                let line = old.map_or_else(Line::default, |line| line.value.clone());
                shape.properties_mut().line = Some(Arc::new(Line { fill: Some(Fill::Solid(color)), ..line }));
            }
        }
        if let (Some(text), Some(layout)) = (&mut shape.text, &laid.text) {
            let text = Arc::make_mut(text);
            for (target, state) in own {
                let paragraphs = match target {
                    Target::Shape(_) => 0..text.paragraphs.len(),
                    target => paragraph_range(target).unwrap_or(0..0),
                };
                // A shape with a fill keeps the color of its text when it gets another one.
                let is_part = !matches!(target, Target::Shape(_));
                let changes = and_shape(&state.text, state, is_part || !is_filled);
                for index in paragraphs {
                    recolor(text, index, state, !changes.is_empty(), |characters| {
                        let own = characters.fill.as_ref().and_then(|fill| solid(fill, None));
                        let laid = || {
                            let run = layout.layout.paragraphs.get(index)?.runs.first()?;
                            solid(run.fill.as_ref()?, None)
                        };
                        changed(own.or_else(laid).unwrap_or(Rgba::BLACK), &changes)
                    });
                }
            }
        }
        self.lay_out_changed(laid, shape, sheet.options)
    }
}

/// The transform of something at `area` of its own coordinates in its state, where `matrix` leads from them
/// without one.
fn pose(area: Rect, matrix: Matrix, state: &State, slide: Size) -> Matrix {
    let own = area.center();
    let center = own * matrix;
    let offset = (state.offset.x * slide.width, state.offset.y * slide.height);
    if offset == (0.0, 0.0) && state.scale == (1.0, 1.0) && state.rotation == 0.0 {
        return matrix;
    }
    Matrix::create_translation(-own.x, -own.y)
        * Matrix::create_scale(state.scale.0, state.scale.1)
        * Matrix::create_translation(own.x, own.y)
        * matrix
        * Matrix::create_translation(-center.x, -center.y)
        * Matrix::create_rotation(state.rotation.to_radians())
        * Matrix::create_translation(center.x + offset.0, center.y + offset.1)
}

fn recolor(
    text: &mut TextBody,
    paragraph: usize,
    state: &State,
    has_color: bool,
    color: impl Fn(&CharacterProperties) -> DrawingColor,
) {
    let Some(length) = text.paragraphs.get(paragraph).map(|text| text.text().encode_utf16().count()) else { return };
    let range = TextRange::new(TextPosition::new(paragraph, 0), TextPosition::new(paragraph, length));
    text.change_characters(range, |characters| {
        if has_color {
            characters.fill = Some(Fill::Solid(color(characters)));
        }
        characters.bold = state.is_bold.or(characters.bold);
        characters.italic = state.is_italic.or(characters.italic);
        if let Some(is_underlined) = state.is_underlined {
            characters.underline = Some(if is_underlined { UnderlineKind::Single } else { UnderlineKind::None });
        }
    });
}
