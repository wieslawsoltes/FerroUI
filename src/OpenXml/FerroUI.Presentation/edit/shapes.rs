//! The commands for shapes: their places, their look, and adding and removing them.

use super::{Editor, Merge, Selection};
use crate::model::{Shape, ShapeContent, Sheet};
use crate::render::{LaidShape, LaidSheet};
use ferroui_drawingml::effect::Effects;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::geometry::{GeometryDefinition, PathCommand, PathFill, ShapePath};
use ferroui_drawingml::line::Line;
use ferroui_drawingml::properties::{BlackWhiteMode, Geometry, ShapeStyle};
use ferroui_drawingml::text::{
    Autofit, BodyProperties, ParagraphProperties, TextAlignment, TextAnchor, TextBody, TextWrap,
};
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_geometry::{Matrix, Point};
use ferroui_openxml::units::{emu_to_pixels, pixels_to_emu};
use ferroui_openxml::SmallStr;
use std::rc::Rc;
use std::sync::Arc;

/// A handle at the edge of a shape: where it is from the middle, -1, 0 or 1 in each direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ResizeHandle {
    pub x: i8,
    pub y: i8,
}

impl ResizeHandle {
    /// The handles clockwise from the top left one.
    pub const ALL: [Self; 8] = [
        Self { x: -1, y: -1 },
        Self { x: 0, y: -1 },
        Self { x: 1, y: -1 },
        Self { x: 1, y: 0 },
        Self { x: 1, y: 1 },
        Self { x: 0, y: 1 },
        Self { x: -1, y: 1 },
        Self { x: -1, y: 0 },
    ];
}

/// How a shape is changed while a handle is dragged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResizeOptions {
    pub keeps_ratio: bool,
    pub from_center: bool,
}

/// The part of a matrix that turns and stretches, for directions.
pub(super) fn direction(vector: (f64, f64), matrix: Matrix) -> (f64, f64) {
    (vector.0 * matrix.m11 + vector.1 * matrix.m21, vector.0 * matrix.m12 + vector.1 * matrix.m22)
}

/// A place on a sheet as it is saved in a group: the other way around of what laying out does.
pub(super) fn into_group(transform: &Transform2D, group: &Transform2D) -> Transform2D {
    let to_group = group.child_matrix();
    let Some(back) = to_group.try_invert() else { return *transform };
    let scale = (to_group.m11.abs(), to_group.m22.abs());
    let scale = if transform.is_sideways() { (scale.1, scale.0) } else { scale };
    let part = |length: i64, scale: f64| if scale > 0.0 { (length as f64 / scale).round() as i64 } else { length };
    let (width, height) = (part(transform.bounds.width, scale.0), part(transform.bounds.height, scale.1));
    let center = transform.bounds.to_pixels().center() * back;
    let mut result = *transform;
    result.bounds =
        EmuRect::new(pixels_to_emu(center.x) - width / 2, pixels_to_emu(center.y) - height / 2, width, height);
    result
}

/// The smallest rectangle around two.
pub(super) fn union(one: EmuRect, two: EmuRect) -> EmuRect {
    let (left, top) = (one.x.min(two.x), one.y.min(two.y));
    let right = (one.x + one.width).max(two.x + two.width);
    let bottom = (one.y + one.height).max(two.y + two.height);
    EmuRect::new(left, top, right - left, bottom - top)
}

/// Makes a group as large as its shapes, which stay where they are.
pub(super) fn fit_group(group: &mut Shape) {
    let Some(mut transform) = group.transform() else { return };
    let children = group.children().iter().filter_map(|child| child.transform());
    let Some(inner) = children.map(|child| child.outer_bounds()).reduce(union) else { return };
    let old = transform.children.unwrap_or(transform.bounds);
    if inner == old && transform.children.is_some() {
        return;
    }
    let scale = |outer: i64, inner: i64| if inner == 0 { 1.0 } else { outer as f64 / inner as f64 };
    let scale = (scale(transform.bounds.width, old.width), scale(transform.bounds.height, old.height));
    let center = Point::new(
        emu_to_pixels(inner.x) + emu_to_pixels(inner.width) / 2.0,
        emu_to_pixels(inner.y) + emu_to_pixels(inner.height) / 2.0,
    );
    let center = center * Transform2D { children: Some(old), ..transform }.child_matrix() * transform.matrix();
    let (width, height) =
        ((inner.width as f64 * scale.0).round() as i64, (inner.height as f64 * scale.1).round() as i64);
    transform.bounds =
        EmuRect::new(pixels_to_emu(center.x) - width / 2, pixels_to_emu(center.y) - height / 2, width, height);
    transform.children = Some(inner);
    group.set_transform(Some(transform));
}

/// A place after a handle was moved by a distance on the sheet, in the directions of the shape.
/// The second value is how much wider and higher the shape is.
fn dragged(transform: &Transform2D, handle: ResizeHandle, moved: (f64, f64), options: ResizeOptions) -> (f64, f64) {
    // Into the directions of the shape before it is turned.
    let turn = -transform.rotation_degrees().to_radians();
    let own = (moved.0 * turn.cos() - moved.1 * turn.sin(), moved.0 * turn.sin() + moved.1 * turn.cos());
    let size = transform.size();
    let times = if options.from_center { 2.0 } else { 1.0 };
    let scale = |length: f64, moved: f64, side: i8| match (side, length > 0.0) {
        (0, _) | (_, false) => 1.0,
        _ => (length + moved * f64::from(side) * times) / length,
    };
    let (mut x, mut y) = (scale(size.width, own.0, handle.x), scale(size.height, own.1, handle.y));
    if options.keeps_ratio {
        let both = match (handle.x, handle.y) {
            (0, _) => y,
            (_, 0) => x,
            _ if (x.abs() - 1.0).abs() > (y.abs() - 1.0).abs() => x,
            _ => y,
        };
        let sign = |value: f64| if value < 0.0 { -1.0 } else { 1.0 };
        (x, y) = (both.abs() * sign(x), both.abs() * sign(y));
    }
    (x, y)
}

fn scaled(transform: &Transform2D, handle: ResizeHandle, scale: (f64, f64), from_center: bool) -> Transform2D {
    let length = |length: i64, scale: f64| (length as f64 * scale.abs()).round() as i64;
    let size = (length(transform.bounds.width, scale.0), length(transform.bounds.height, scale.1));
    // The flips are on the screen, and the handles too: the fixed point is where the other handle is.
    let fixed = |side: i8, flips: bool| {
        let side = if flips { -side } else { side };
        if from_center {
            0.5
        } else {
            0.5 - f64::from(side) / 2.0
        }
    };
    let fixed = Point::new(fixed(handle.x, transform.flips_horizontally), fixed(handle.y, transform.flips_vertically));
    let mut result = *transform;
    let at = |transform: &Transform2D, fixed: Point| {
        let size = transform.size();
        Point::new(size.width * fixed.x, size.height * fixed.y) * transform.matrix()
    };
    let before = at(transform, fixed);
    (result.bounds.width, result.bounds.height) = size;
    // Over the other edge a shape is mirrored.
    result.flips_horizontally ^= scale.0 < 0.0;
    result.flips_vertically ^= scale.1 < 0.0;
    let after = at(&result, fixed);
    result.bounds.x += pixels_to_emu(before.x - after.x);
    result.bounds.y += pixels_to_emu(before.y - after.y);
    result
}

impl Shape {
    /// A shape as it is drawn by hand: in the colors of the theme, with its text in the middle.
    pub fn drawn(geometry: Geometry, bounds: EmuRect) -> Self {
        let mut shape = Self::new(geometry, bounds);
        shape.style = Some(Arc::new(ShapeStyle::new_shape()));
        let mut text = TextBody::new("");
        text.properties = Arc::new(BodyProperties { anchor: Some(TextAnchor::Center), ..BodyProperties::default() });
        let centered = ParagraphProperties { alignment: Some(TextAlignment::Center), ..ParagraphProperties::default() };
        text.change_paragraphs(text.all(), |own| own.clone_from(&centered));
        shape.text = Some(Arc::new(text));
        shape
    }

    /// A line or a connector as it is drawn by hand.
    pub fn drawn_line(geometry: Geometry, transform: Transform2D) -> Self {
        let mut shape = Self::connector(geometry, transform);
        shape.style = Some(Arc::new(ShapeStyle::new_line()));
        shape
    }

    /// A freeform as it is drawn by hand, from outlines on the sheet in pixels. One whose outlines are
    /// all open is only a line.
    pub fn drawn_path(path: &[PathCommand]) -> Option<Self> {
        let is_closed = path.iter().any(|command| matches!(command, PathCommand::Close));
        let fill = if is_closed { PathFill::Normal } else { PathFill::None };
        let path = ShapePath { commands: path.to_vec(), fill, is_stroked: true, is_extrusion_allowed: true };
        let bounds = path.bounds()?;
        let emu = |length: f64| pixels_to_emu(length);
        let place = EmuRect::new(emu(bounds.x), emu(bounds.y), emu(bounds.width).max(1), emu(bounds.height).max(1));
        let path = path.map(|point| Point::new(emu(point.x - bounds.x) as f64, emu(point.y - bounds.y) as f64));
        let geometry = GeometryDefinition::of_paths(&[path], place.width as f64, place.height as f64);
        let mut shape = Self::drawn(Geometry::Custom(Arc::new(geometry)), place);
        if !is_closed {
            shape.properties_mut().fill = Some(Fill::None);
            shape.text = None;
        }
        Some(shape)
    }

    /// An empty box for text. One that was made with a click gets as wide as its text.
    pub fn drawn_text_box(bounds: EmuRect, wraps: bool) -> Self {
        let mut text = TextBody::new("");
        text.properties = Arc::new(BodyProperties {
            wrap: Some(if wraps { TextWrap::Square } else { TextWrap::None }),
            autofit: Some(Autofit::Shape),
            ..BodyProperties::default()
        });
        Self::text_box(text, bounds)
    }
}

impl Editor {
    /// The selected shapes as they are laid out. Shapes of a group that is selected itself are not
    /// among them.
    pub fn selected(&self) -> Vec<Rc<LaidShape>> {
        let laid = self.laid();
        self.outermost(&self.state.selection.shapes).into_iter().filter_map(|id| laid.shape(id).cloned()).collect()
    }

    /// The identifiers without those of shapes in groups that are there too.
    fn outermost(&self, shapes: &[u32]) -> Vec<u32> {
        let sheet = self.sheet();
        let is_outer = |id: &&u32| {
            let path = sheet.path(**id);
            !path.iter().rev().skip(1).any(|around| shapes.contains(&around.id))
        };
        shapes.iter().filter(is_outer).copied().collect()
    }

    /// The selected shapes with a look of their own: of groups, the shapes in them.
    pub(super) fn leaves(&self) -> Vec<u32> {
        let sheet = self.sheet();
        let mut leaves = Vec::new();
        // The shapes of SmartArt are not among them: the frame has a fill and a line of its own.
        let mut rest: Vec<&Arc<Shape>> =
            self.state.selection.shapes.iter().rev().filter_map(|id| sheet.shape(*id)).collect();
        while let Some(shape) = rest.pop() {
            if shape.is_group() {
                rest.extend(shape.children().iter().rev());
            } else if !leaves.contains(&shape.id) {
                leaves.push(shape.id);
            }
        }
        leaves
    }

    /// Changes the selected shapes, those in groups one by one.
    pub fn change_shapes(&mut self, name: &'static str, change: impl Fn(&mut Shape, &LaidShape)) -> bool {
        let leaves = self.leaves();
        self.change_these(name, &leaves, change)
    }

    /// The selected shapes that can look different where a sheet has no colors. Tables, charts and
    /// other graphics in a frame have no place for it in a file.
    fn with_tones(&self) -> Vec<u32> {
        let sheet = self.sheet();
        let has_tones = |id: &u32| {
            sheet.shape(*id).is_some_and(|shape| {
                matches!(shape.content, ShapeContent::Shape | ShapeContent::Connector | ShapeContent::Picture(_))
            })
        };
        self.leaves().into_iter().filter(has_tones).collect()
    }

    /// How the selected shapes look where a sheet has no colors; `None` when they differ.
    pub fn selected_tones(&self) -> Option<BlackWhiteMode> {
        let sheet = self.sheet();
        let mode = |shape: &Arc<Shape>| shape.properties.black_white.unwrap_or(BlackWhiteMode::Automatic);
        let mut modes = self.with_tones().into_iter().filter_map(|id| sheet.shape(id).map(mode));
        let first = modes.next()?;
        modes.all(|mode| mode == first).then_some(first)
    }

    /// Changes how the selected shapes look where a sheet has no colors.
    pub fn set_tones(&mut self, mode: BlackWhiteMode) -> bool {
        let shapes = self.with_tones();
        self.change_these("Grayscale", &shapes, |shape, _| {
            shape.properties_mut().black_white = Some(mode).filter(|mode| *mode != BlackWhiteMode::Automatic);
        })
    }

    pub(super) fn change_these(
        &mut self,
        name: &'static str,
        ids: &[u32],
        change: impl Fn(&mut Shape, &LaidShape),
    ) -> bool {
        self.run(name, None, |editor| {
            let laid = editor.laid();
            let changed = editor.change_sheet(|sheet| {
                let mut count = 0;
                for id in ids {
                    let Some(laid) = laid.shape(*id) else { continue };
                    count += usize::from(sheet.change_shape(*id, |shape| change(shape, laid)).is_some());
                }
                count
            });
            changed.is_some_and(|count| count > 0)
        })
    }

    /// Gives shapes of the sheet other places, which are those of the layout: groups around the
    /// shapes follow, and connectors that hold on to them.
    pub(super) fn set_transforms(&mut self, places: &[(u32, Transform2D)]) {
        self.place_only(places);
        let moved: Vec<u32> = places.iter().map(|(id, _)| *id).collect();
        self.route_connectors(&moved);
    }

    /// Gives shapes other places without a look at the connectors on them.
    pub(super) fn place_only(&mut self, places: &[(u32, Transform2D)]) {
        let laid = self.laid();
        self.change_sheet(|sheet| {
            for (id, place) in places {
                set_place(sheet, &laid, *id, place);
            }
            for (id, _) in places {
                let groups: Vec<u32> = sheet.path(*id).iter().map(|shape| shape.id).collect();
                for group in groups.iter().rev().skip(1) {
                    sheet.change_shape(*group, fit_group);
                }
            }
        });
    }

    /// Moves the selected shapes by a distance on the sheet, in EMU.
    pub fn move_shapes(&mut self, x: i64, y: i64) -> bool {
        self.move_by(x, y, None)
    }

    /// Moves the selected shapes a step with the arrow keys. Steps that follow each other are undone
    /// together.
    pub fn nudge_shapes(&mut self, x: i64, y: i64) -> bool {
        self.move_by(x, y, Some(Merge::Nudging))
    }

    fn move_by(&mut self, x: i64, y: i64, merge: Option<Merge>) -> bool {
        self.run("Move", merge, |editor| {
            let places = editor.selected().into_iter().filter_map(|laid| {
                // The directions in a group that is turned are others than those of the sheet.
                let back = laid.around().try_invert()?;
                let own = direction((x as f64, y as f64), back);
                let mut place = laid.transform;
                place.bounds.x += own.0.round() as i64;
                place.bounds.y += own.1.round() as i64;
                Some((laid.shape.id, place))
            });
            let places: Vec<_> = places.collect();
            editor.set_transforms(&places);
            !places.is_empty() && (x, y) != (0, 0)
        })
    }

    /// Moves a handle of the shape `main` by a distance on the sheet in pixels. The other selected
    /// shapes get as much larger.
    pub fn resize_shapes(
        &mut self,
        main: u32,
        handle: ResizeHandle,
        moved: (f64, f64),
        options: ResizeOptions,
    ) -> bool {
        let selected = self.selected();
        let Some(main) = selected.iter().find(|laid| laid.shape.id == main) else { return false };
        let back = main.around().try_invert().unwrap_or(Matrix::IDENTITY);
        let scale = dragged(&main.transform, handle, direction(moved, back), options);
        self.scale_shapes(&selected, handle, scale, options.from_center)
    }

    /// Gives every selected shape a width or a height in EMU.
    pub fn set_size(&mut self, width: Option<i64>, height: Option<i64>, keeps_ratio: bool) -> bool {
        self.run("Size", None, |editor| {
            let places = editor.selected().into_iter().map(|laid| {
                let old = laid.transform.bounds;
                let part = |new: Option<i64>, old: i64| new.filter(|_| old > 0).map(|new| new as f64 / old as f64);
                let (mut x, mut y) = (part(width, old.width), part(height, old.height));
                if keeps_ratio {
                    (x, y) = (x.or(y), y.or(x));
                }
                let handle = ResizeHandle { x: 1, y: 1 };
                let scale = (x.unwrap_or(1.0), y.unwrap_or(1.0));
                (laid.shape.id, scaled(&laid.transform, handle, scale, false))
            });
            let places: Vec<_> = places.collect();
            editor.resize_to(&places)
        })
    }

    fn scale_shapes(
        &mut self,
        shapes: &[Rc<LaidShape>],
        handle: ResizeHandle,
        scale: (f64, f64),
        from_center: bool,
    ) -> bool {
        let places: Vec<(u32, Transform2D)> =
            shapes.iter().map(|laid| (laid.shape.id, scaled(&laid.transform, handle, scale, from_center))).collect();
        self.run("Resize", None, |editor| editor.resize_to(&places))
    }

    fn resize_to(&mut self, places: &[(u32, Transform2D)]) -> bool {
        self.set_transforms(places);
        let ids: Vec<u32> = places.iter().map(|(id, _)| *id).collect();
        self.fit(&ids);
        !places.is_empty()
    }

    /// Gives one shape a place, as its `transform` in the layout is.
    pub fn set_transform(&mut self, name: &'static str, shape: u32, place: Transform2D) -> bool {
        self.run(name, None, |editor| editor.resize_to(&[(shape, place)]))
    }

    /// Turns the selected shapes, each one around its middle.
    pub fn rotate_shapes(&mut self, degrees: f64) -> bool {
        self.turn_shapes(|old| old + degrees)
    }

    /// Gives the selected shapes a rotation.
    pub fn set_rotation(&mut self, degrees: f64) -> bool {
        self.turn_shapes(|_| degrees)
    }

    fn turn_shapes(&mut self, turned: impl Fn(f64) -> f64) -> bool {
        self.run("Rotate", None, |editor| {
            let selected = editor.selected();
            let places = selected.iter().filter(|laid| !matches!(laid.shape.content, ShapeContent::Table(_)));
            let places: Vec<(u32, Transform2D)> = places
                .map(|laid| {
                    let mut place = laid.transform;
                    place.set_rotation_degrees(turned(place.rotation_degrees()));
                    (laid.shape.id, place)
                })
                .collect();
            editor.set_transforms(&places);
            !places.is_empty()
        })
    }

    /// Mirrors the selected shapes, each one at its middle.
    pub fn flip_shapes(&mut self, is_vertical: bool) -> bool {
        self.run("Flip", None, |editor| {
            let selected = editor.selected();
            let places = selected.iter().filter(|laid| !matches!(laid.shape.content, ShapeContent::Table(_)));
            let places: Vec<(u32, Transform2D)> = places
                .map(|laid| {
                    let mut place = laid.transform;
                    match is_vertical {
                        true => place.flips_vertically ^= true,
                        false => place.flips_horizontally ^= true,
                    }
                    // The mirror picture of a turned shape is turned the other way.
                    place.set_rotation_degrees(-place.rotation_degrees());
                    (laid.shape.id, place)
                })
                .collect();
            editor.set_transforms(&places);
            !places.is_empty()
        })
    }

    /// Deletes what is selected: cells lose their text, a placeholder first its content, and a
    /// chart the selected part of it.
    pub fn delete(&mut self) -> bool {
        if self.state.selection.text.is_some() {
            return self.delete_text(true, false);
        }
        if self.state.selection.cells.is_some() {
            let targets = self.text_targets();
            return self.run("Delete", None, |editor| {
                for (place, range) in &targets {
                    editor.change_body(*place, |body| body.delete(*range));
                }
                !targets.is_empty()
            });
        }
        if let Some(is_done) = self.delete_chart_part() {
            return is_done;
        }
        let shapes = self.state.selection.shapes.clone();
        self.delete_shapes_named("Delete", &shapes)
    }

    pub(super) fn delete_shapes_named(&mut self, name: &'static str, shapes: &[u32]) -> bool {
        let shapes = self.outermost(shapes);
        let is_slide = self.slide().is_some();
        // The diagram goes on without some of its shapes.
        let diagram = self.diagram_id().filter(|id| !shapes.contains(id));
        self.run(name, None, |editor| {
            let changed = editor.change_sheet(|sheet| {
                let mut count = 0;
                for id in &shapes {
                    count += usize::from(delete_shape(sheet, *id, is_slide));
                }
                clean_up(sheet);
                count
            });
            editor.state.selection = diagram.map(Selection::shape).unwrap_or_default();
            changed.is_some_and(|count| count > 0)
        })
    }

    /// Adds a shape in front of the others and selects it. Returns its identifier.
    pub fn insert_shape(&mut self, name: &'static str, shape: Shape, label: &str) -> Option<u32> {
        let mut id = None;
        self.run(name, None, |editor| {
            id = editor.change_sheet(|sheet| sheet.add_shape(shape, label));
            editor.state.selection = id.map(Selection::shape).unwrap_or_default();
            id.is_some()
        });
        id
    }

    /// The point of the sheet that new things are put at: its middle.
    pub(super) fn middle(&self, size: (i64, i64)) -> EmuRect {
        let (width, height) = self.state.document.sheet_size(self.state.view);
        EmuRect::new((width - size.0) / 2, (height - size.1) / 2, size.0, size.1)
    }

    pub fn set_fill(&mut self, fill: &Fill) -> bool {
        if let Some(is_done) = self.fill_chart(fill) {
            return is_done;
        }
        self.change_shapes("Shape Fill", |shape, _| match &mut shape.content {
            ShapeContent::Connector => {}
            ShapeContent::Table(table) => {
                let range = ferroui_drawingml::table::CellRange {
                    row: 0,
                    column: 0,
                    rows: table.rows.len(),
                    columns: table.columns.len(),
                };
                Arc::make_mut(table).change_cells(range, |_, _, cell| cell.properties_mut().fill = Some(fill.clone()));
            }
            _ => shape.properties_mut().fill = Some(fill.clone()),
        })
    }

    /// Changes the outline of the selected shapes. `change` begins with what the shape says itself.
    pub fn change_line(&mut self, change: impl Fn(&mut Line)) -> bool {
        if let Some(is_done) = self.change_chart_line(&change) {
            return is_done;
        }
        self.change_shapes("Shape Outline", |shape, _| {
            let mut line = shape.properties.line.as_deref().cloned().unwrap_or_default();
            change(&mut line);
            shape.properties_mut().line = Some(Arc::new(line));
        })
    }

    /// Changes the effects of the selected shapes. `change` begins with those that are seen.
    pub fn change_effects(&mut self, change: impl Fn(&mut Effects)) -> bool {
        if let Some(is_done) = self.change_chart_effects(&change) {
            return is_done;
        }
        self.change_shapes("Shape Effects", |shape, laid| {
            let seen = laid.appearance.effects.as_ref().map(|effects| Effects::clone(&effects.value));
            let mut effects = seen.unwrap_or_default();
            change(&mut effects);
            shape.properties_mut().effects = Some(Arc::new(effects));
        })
    }

    /// Gives the selected shapes a style of the gallery. What they had of their own goes.
    pub fn set_style(&mut self, style: &ShapeStyle, line: &ShapeStyle) -> bool {
        self.change_shapes("Shape Styles", |shape, _| {
            if matches!(shape.content, ShapeContent::Table(_)) {
                return;
            }
            let is_line = shape.content == ShapeContent::Connector;
            shape.style = Some(Arc::new(if is_line { line.clone() } else { style.clone() }));
            let properties = shape.properties_mut();
            (properties.fill, properties.line, properties.effects) = (None, None, None);
            (properties.scene, properties.shape) = (None, None);
        })
    }

    /// Gives the selected shapes another outline.
    pub fn change_geometry(&mut self, geometry: &Geometry) -> bool {
        let ids = self.leaves();
        self.run("Change Shape", None, |editor| {
            let changed = editor.change_shapes("Change Shape", |shape, _| {
                if !matches!(shape.content, ShapeContent::Connector | ShapeContent::Table(_)) {
                    shape.properties_mut().geometry = Some(geometry.clone());
                }
            });
            editor.route_connectors(&ids);
            changed
        })
    }

    /// Sets adjust values of a shape, as its yellow handles do.
    pub fn set_adjusts(&mut self, shape: u32, adjusts: &[(&str, f64)]) -> bool {
        self.run("Adjust Shape", None, |editor| {
            let changed = editor.change_these("Adjust Shape", &[shape], |shape, laid| {
                let geometry = laid.geometry_of_shape();
                let Some(Geometry::Preset(mut preset)) = geometry else { return };
                for (name, value) in adjusts {
                    match preset.adjusts.iter_mut().find(|(known, _)| known == name) {
                        Some((_, known)) => *known = *value,
                        None => preset.adjusts.push((SmallStr::new(name), *value)),
                    }
                }
                shape.properties_mut().geometry = Some(Geometry::Preset(preset));
            });
            editor.fit(&[shape]);
            editor.route_connectors(&[shape]);
            changed
        })
    }

    /// Moves a yellow handle of a shape to a point on the sheet, or as near to it as it can go.
    pub fn drag_adjust(&mut self, shape: u32, handle: usize, to: Point) -> bool {
        let laid = self.laid();
        let Some(laid) = laid.shape(shape) else { return false };
        let Some((geometry, back)) = laid.geometry_of_shape().zip(laid.to_sheet().try_invert()) else { return false };
        let adjusts = geometry.drag_handle(laid.size(), handle, to * back);
        let adjusts: Vec<(&str, f64)> = adjusts.iter().map(|(name, value)| (name.as_str(), *value)).collect();
        !adjusts.is_empty() && self.set_adjusts(shape, &adjusts)
    }

    pub fn rename_shape(&mut self, shape: u32, name: &str) -> bool {
        self.change_these("Rename", &[shape], |shape, _| shape.name = name.into())
    }

    /// Sets what the shapes are for those who do not see them.
    pub fn set_alt_text(&mut self, text: &str) -> bool {
        let selected = self.state.selection.shapes.clone();
        let text = Some(SmallStr::new(text)).filter(|text| !text.is_empty());
        self.change_these("Alt Text", &selected, |shape, _| {
            shape.description.clone_from(&text);
            if text.is_some() {
                shape.set_decorative(false);
            }
        })
    }

    pub fn set_shape_hidden(&mut self, shape: u32, is_hidden: bool) -> bool {
        self.change_these("Selection Pane", &[shape], |shape, _| shape.is_hidden = is_hidden)
    }
}

impl LaidShape {
    /// The outline of the shape before it has a size, with what it inherits.
    fn geometry_of_shape(&self) -> Option<Geometry> {
        self.context().geometry(&self.shape)
    }
}

/// Writes the place of a shape as it is in the layout back to where the shape is saved.
fn set_place(sheet: &mut Sheet, laid: &LaidSheet, id: u32, place: &Transform2D) {
    let path = sheet.path(id);
    let around = path.len().checked_sub(2).map(|index| path[index].id);
    let group = around.and_then(|around| laid.shape(around)).map(|laid| Transform2D {
        bounds: EmuRect::new(0, 0, laid.transform.bounds.width, laid.transform.bounds.height),
        children: laid.transform.children.or(Some(laid.transform.bounds)),
        ..Transform2D::default()
    });
    let place = group.map_or(*place, |group| into_group(place, &group));
    sheet.change_shape(id, |shape| {
        let old = shape.transform();
        if let ShapeContent::Table(table) = &mut shape.content {
            let size = (place.bounds.width, place.bounds.height);
            if old.is_none_or(|old| (old.bounds.width, old.bounds.height) != size) && table.width() > 0 {
                Arc::make_mut(table).resize(size.0, size.1);
            }
        }
        let children = old.and_then(|old| old.children).or_else(|| shape.is_group().then_some(place.bounds));
        shape.set_transform(Some(Transform2D { children, ..place }));
    });
}

/// Removes a shape, and the groups that have nothing in them then. A placeholder of a slide that has
/// something in it becomes an empty one.
pub(super) fn delete_shape(sheet: &mut Sheet, id: u32, is_slide: bool) -> bool {
    let Some(shape) = sheet.shape(id).cloned() else { return false };
    if let Some(place) = shape.placeholder.as_ref().filter(|place| is_slide && !place.kind.is_footer()) {
        let has_content =
            !matches!(shape.content, ShapeContent::Shape) || shape.text.as_ref().is_some_and(|text| !text.is_empty());
        if has_content {
            let mut empty = Shape::placeholder(place.clone(), TextBody::new(""));
            (empty.id, empty.name) = (shape.id, shape.name.clone());
            if matches!(shape.content, ShapeContent::Shape) {
                empty.properties = Arc::clone(&shape.properties);
                if let Some(text) = &shape.text {
                    let mut text = TextBody::clone(text);
                    text.delete(text.all());
                    text.paragraphs.truncate(1);
                    empty.text = Some(Arc::new(text));
                }
            }
            for shape in &mut sheet.shapes {
                if shape.id == id {
                    *shape = Arc::new(empty);
                    return true;
                }
            }
        }
    }
    fn remove(shapes: &mut Vec<Arc<Shape>>, id: u32) -> bool {
        if let Some(index) = shapes.iter().position(|shape| shape.id == id) {
            shapes.remove(index);
            return true;
        }
        let Some(index) = shapes.iter().position(|shape| {
            let mut found = false;
            shape.visit(&mut |shape| found |= shape.id == id);
            found
        }) else {
            return false;
        };
        let group = Arc::make_mut(&mut shapes[index]);
        let found = group.parts_mut().is_some_and(|children| remove(children, id));
        if !group.is_group() {
            // A diagram stays without shapes.
            return found;
        }
        match group.children() {
            [] => {
                shapes.remove(index);
            }
            // A group of one is none.
            [_] => {
                let group = shapes.remove(index);
                let place = group.transform().unwrap_or_default();
                let only = group.children().iter().map(|child| ungrouped(child, &place));
                shapes.splice(index..index, only.collect::<Vec<_>>());
            }
            _ => fit_group(Arc::make_mut(&mut shapes[index])),
        }
        found
    }
    remove(&mut sheet.shapes, id)
}

/// A shape of a group at the place it has without the group.
pub(super) fn ungrouped(shape: &Arc<Shape>, group: &Transform2D) -> Arc<Shape> {
    let mut shape = Shape::clone(shape);
    if let Some(own) = shape.transform() {
        let place = own.out_of_group(group);
        if let ShapeContent::Table(table) = &mut shape.content {
            Arc::make_mut(table).resize(place.bounds.width, place.bounds.height);
        }
        shape.set_transform(Some(place));
    }
    Arc::new(shape)
}

/// Takes what belonged to shapes that are not there any more off a sheet: their effects, and the
/// ends of connectors on them.
pub(super) fn clean_up(sheet: &mut Sheet) {
    let mut known = Vec::new();
    let mut loose = Vec::new();
    sheet.visit(&mut |shape| known.push(shape.id));
    sheet.visit(&mut |shape| {
        let ends = shape.connections();
        if ends.iter().flatten().any(|end| !known.contains(&end.shape)) {
            loose.push((shape.id, ends.map(|end| end.filter(|end| known.contains(&end.shape)))));
        }
    });
    for (id, ends) in loose {
        sheet.change_shape(id, |shape| shape.set_connections(ends));
    }
    if let Some(element) = &sheet.timing {
        let mut timing = crate::timing::Timing::read(element);
        let before = timing.clone();
        timing.retain_shapes(&|id| known.contains(&id));
        if timing != before {
            sheet.timing = timing.write(&*sheet).map(Arc::new);
        }
    }
}
