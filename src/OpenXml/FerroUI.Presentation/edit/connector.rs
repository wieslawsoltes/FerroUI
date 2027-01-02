//! Lines between shapes: where they start and end, and the way around corners they take.

use super::shapes::direction;
use super::{Editor, Selection};
use crate::model::{Connection, Shape, ShapeContent};
use crate::render::{LaidShape, LaidSheet};
use ferroui_drawingml::geometry::PresetShape;
use ferroui_drawingml::properties::{Geometry, PresetGeometry};
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_geometry::{Matrix, Point, Rect};
use ferroui_openxml::units::pixels_to_emu;
use ferroui_openxml::SmallStr;
use std::rc::Rc;

/// The forms of a connector.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConnectorKind {
    Straight,
    Elbow,
    Curved,
}

/// Where a connector starts or ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConnectorEnd {
    /// On the sheet, in pixels.
    pub point: Point,
    /// The site of another shape it holds on to.
    pub connection: Option<Connection>,
}

/// How far a connector goes away from a shape before it turns: a quarter of an inch.
const STUB: f64 = 24.0;
/// The smallest extent of a connector with corners, for its adjust values are parts of it.
const SMALLEST: f64 = 4.0 / 3.0;

impl ConnectorKind {
    fn of(geometry: &Geometry) -> Self {
        let Geometry::Preset(preset) = geometry else { return ConnectorKind::Straight };
        let name = preset.shape.name();
        match () {
            _ if name.starts_with("bent") => ConnectorKind::Elbow,
            _ if name.starts_with("curved") => ConnectorKind::Curved,
            _ => ConnectorKind::Straight,
        }
    }

    fn geometry(self, corners: u8, adjusts: Vec<f64>) -> Geometry {
        let name = match self {
            ConnectorKind::Straight => "straightConnector1".to_owned(),
            ConnectorKind::Elbow => format!("bentConnector{corners}"),
            ConnectorKind::Curved => format!("curvedConnector{corners}"),
        };
        let adjusts = adjusts.into_iter().enumerate();
        let adjusts = adjusts.map(|(index, value)| (SmallStr::new(&format!("adj{}", index + 1)), value)).collect();
        match PresetShape::from_name(&name) {
            Some(shape) => Geometry::Preset(PresetGeometry { shape, adjusts }),
            None => Geometry::of_name("line"),
        }
    }
}

/// An end with the direction a line leaves it in, when a shape says one.
#[derive(Clone, Copy, Debug)]
struct Port {
    point: Point,
    direction: Option<(f64, f64)>,
}

/// The nearest of the four directions, in quarter turns clockwise from the right.
fn quarters(direction: (f64, f64)) -> i32 {
    (direction.1.atan2(direction.0) / std::f64::consts::FRAC_PI_2).round() as i32 & 3
}

fn rounded(rect: Rect) -> EmuRect {
    EmuRect::new(pixels_to_emu(rect.x), pixels_to_emu(rect.y), pixels_to_emu(rect.width), pixels_to_emu(rect.height))
}

/// A line straight from one point to another one.
pub(super) fn straight(start: Point, end: Point) -> Transform2D {
    Transform2D {
        bounds: rounded(Rect::new(
            start.x.min(end.x),
            start.y.min(end.y),
            (end.x - start.x).abs(),
            (end.y - start.y).abs(),
        )),
        flips_horizontally: end.x < start.x,
        flips_vertically: end.y < start.y,
        ..Transform2D::default()
    }
}

/// The outline and the place of a connector between two ends.
fn route(kind: ConnectorKind, start: Port, end: Port) -> (Geometry, Transform2D) {
    let (dx, dy) = (end.point.x - start.point.x, end.point.y - start.point.y);
    if kind == ConnectorKind::Straight {
        return (kind.geometry(1, Vec::new()), straight(start.point, end.point));
    }
    // A loose end goes towards the other one.
    let toward = |x: f64, y: f64| if x.abs() >= y.abs() { (x.signum(), 0.0) } else { (0.0, y.signum()) };
    let leaves = quarters(start.direction.unwrap_or_else(|| toward(dx, dy)));
    let arrives = quarters(end.direction.unwrap_or_else(|| {
        let (x, y) = toward(-dx, -dy);
        // Beside a start that says its direction, the end is across from it.
        match (start.direction, leaves & 1) {
            (Some(_), 0) if dx != 0.0 => (-dx.signum(), 0.0),
            (Some(_), 1) if dy != 0.0 => (0.0, -dy.signum()),
            _ => (x, y),
        }
    }));
    // Turned so that the line leaves to the right, and mirrored so that the end is below.
    let turned = |x: f64, y: f64| match leaves {
        0 => (x, y),
        1 => (y, -x),
        2 => (-x, -y),
        _ => (-y, x),
    };
    let (x, mut y) = turned(dx, dy);
    let mut arrives = (arrives - leaves) & 3;
    let is_mirrored = y < 0.0;
    if is_mirrored {
        y = -y;
        arrives = -arrives & 3;
    }
    // The corners: how far to the right, how far down, and how far to the right again.
    let (corners, places): (u8, Vec<f64>) = match arrives {
        // From the left side of the target.
        2 if x > 0.0 && (x >= STUB || y == 0.0) => (3, vec![x / 2.0]),
        2 => (5, vec![STUB, if y > 2.0 * STUB { y / 2.0 } else { y + STUB }, x - STUB]),
        // Around to its right side.
        0 => (3, vec![x.max(0.0) + STUB]),
        // From above.
        3 if x > 0.0 && y > 0.0 => (2, Vec::new()),
        3 => (4, vec![STUB, if y > 2.0 * STUB { y / 2.0 } else { y - STUB }]),
        // From below.
        _ => (4, vec![if x > 2.0 * STUB { x / 2.0 } else { STUB }, y + STUB]),
    };
    let (width, height) = (x.abs().max(SMALLEST), if corners > 3 { y.max(SMALLEST) } else { y });
    let sign = if x < 0.0 { -1.0 } else { 1.0 };
    let adjusts = places.iter().enumerate().map(|(index, place)| {
        let part = if index == 1 { place / height } else { place * sign / width };
        (part * 100_000.0).round()
    });
    let adjusts: Vec<f64> = adjusts.collect();
    let is_plain = corners == 3 && adjusts == [50_000.0];
    let geometry = kind.geometry(corners, if is_plain { Vec::new() } else { adjusts });
    let center = Point::new(start.point.x + dx / 2.0, start.point.y + dy / 2.0);
    let transform = Transform2D {
        bounds: rounded(Rect::new(center.x - width / 2.0, center.y - height / 2.0, width, height)),
        rotation: leaves * 5_400_000,
        flips_horizontally: x < 0.0,
        flips_vertically: is_mirrored,
        children: None,
    };
    (geometry, transform)
}

/// The place and the direction of a connection site on the sheet.
fn port(laid: &LaidSheet, connection: Connection) -> Option<Port> {
    let shape = laid.shape(connection.shape)?;
    let site = shape.geometry.connections.get(connection.site as usize)?;
    let matrix = shape.to_sheet();
    let (sin, cos) = site.angle.to_radians().sin_cos();
    Some(Port { point: site.position * matrix, direction: Some(direction((cos, sin), matrix)) })
}

impl Port {
    fn transformed(self, matrix: Matrix) -> Self {
        Self { point: self.point * matrix, direction: self.direction.map(|own| direction(own, matrix)) }
    }
}

/// The start and the end of a connector on the sheet.
pub(super) fn ends(connector: &LaidShape) -> [Point; 2] {
    let (size, matrix) = (connector.size(), connector.to_sheet());
    [Point::new(0.0, 0.0) * matrix, Point::new(size.width, size.height) * matrix]
}

impl Editor {
    /// Lets connectors that hold on to shapes follow them.
    pub(super) fn route_connectors(&mut self, moved: &[u32]) {
        let sheet = self.sheet();
        // The shapes of a group move with it.
        let mut all = Vec::new();
        for id in moved {
            if let Some(shape) = sheet.shape(*id) {
                shape.visit(&mut |shape| all.push(shape.id));
            }
        }
        let mut connectors = Vec::new();
        sheet.visit(&mut |shape| {
            let is_held = || shape.connections().iter().flatten().any(|end| all.contains(&end.shape));
            if shape.content == ShapeContent::Connector && is_held() {
                connectors.push(shape.id);
            }
        });
        if connectors.is_empty() {
            return;
        }
        let laid = self.laid();
        for id in connectors {
            let Some(connector) = laid.shape(id) else { continue };
            let own = ends(connector);
            let [start, end] = connector.shape.connections();
            let of = |connection: Option<Connection>, point: Point| {
                connection.and_then(|connection| port(&laid, connection)).unwrap_or(Port { point, direction: None })
            };
            self.place_connector(connector, of(start, own[0]), of(end, own[1]));
        }
    }

    fn place_connector(&mut self, connector: &Rc<LaidShape>, start: Port, end: Port) {
        let Some(back) = connector.around().try_invert() else { return };
        let old = connector.context().geometry(&connector.shape).unwrap_or_else(|| Geometry::of_name("line"));
        let (mut geometry, transform) = route(ConnectorKind::of(&old), start.transformed(back), end.transformed(back));
        if let (Geometry::Preset(new), Geometry::Preset(old)) = (&mut geometry, &old) {
            // What a user changed about the corner in the middle stays.
            if new.shape == old.shape && new.adjusts.is_empty() {
                new.adjusts.clone_from(&old.adjusts);
            }
            if new.shape.name() == "straightConnector1" {
                new.shape = old.shape;
            }
        }
        let id = connector.shape.id;
        self.change_sheet(|sheet| sheet.change_shape(id, |shape| shape.properties_mut().geometry = Some(geometry)));
        self.place_only(&[(id, transform)]);
    }

    /// Draws a connector and selects it.
    pub fn insert_connector(
        &mut self,
        kind: ConnectorKind,
        start: ConnectorEnd,
        end: ConnectorEnd,
        change: impl FnOnce(&mut Shape),
    ) -> Option<u32> {
        let mut id = None;
        self.run("Insert Line", None, |editor| {
            let laid = editor.laid();
            let of = |end: ConnectorEnd| {
                let port = end.connection.and_then(|connection| port(&laid, connection));
                port.unwrap_or(Port { point: end.point, direction: None })
            };
            let (geometry, transform) = route(kind, of(start), of(end));
            let mut shape = Shape::drawn_line(geometry, transform);
            shape.set_connections([start.connection, end.connection]);
            editor.start_from_default(&mut shape);
            change(&mut shape);
            let label = if kind == ConnectorKind::Straight { "Straight Connector" } else { "Connector" };
            id = editor.change_sheet(|sheet| sheet.add_shape(shape, label));
            editor.state.selection = id.map(Selection::shape).unwrap_or_default();
            id.is_some()
        });
        id
    }

    /// Moves the start or the end of a connector, and lets it hold on to another shape.
    pub fn move_connector_end(&mut self, connector: u32, is_end: bool, to: ConnectorEnd) -> bool {
        self.run("Move", None, |editor| {
            let laid = editor.laid();
            let Some(shape) = laid.shape(connector).filter(|laid| laid.shape.content == ShapeContent::Connector) else {
                return false;
            };
            let mut connections = shape.shape.connections();
            connections[usize::from(is_end)] = to.connection;
            let mut points = ends(shape);
            points[usize::from(is_end)] = to.point;
            let of = |index: usize| {
                let port = connections[index].and_then(|connection| port(&laid, connection));
                port.unwrap_or(Port { point: points[index], direction: None })
            };
            editor.change_sheet(|sheet| {
                sheet.change_shape(connector, |shape| shape.set_connections(connections));
            });
            editor.place_connector(shape, of(0), of(1));
            true
        })
    }

    /// The connectors between two shapes that are selected or hold on to a selected shape.
    fn held_connectors(&self) -> Vec<u32> {
        let selected = self.leaves();
        let mut connectors = Vec::new();
        self.sheet().visit(&mut |shape| {
            let ends = shape.connections();
            let is_chosen = || {
                let holds = |end: &Connection| selected.contains(&end.shape);
                selected.contains(&shape.id) || ends.iter().flatten().any(holds)
            };
            if shape.content == ShapeContent::Connector && ends.iter().all(Option::is_some) && is_chosen() {
                connectors.push(shape.id);
            }
        });
        connectors
    }

    pub fn can_reroute_connectors(&self) -> bool {
        !self.held_connectors().is_empty()
    }

    /// Lets the connectors that are selected, or that hold on to the selected shapes, take the
    /// shortest way between their shapes.
    pub fn reroute_connectors(&mut self) -> bool {
        let connectors = self.held_connectors();
        self.run("Reroute Connectors", None, |editor| {
            let laid = editor.laid();
            let mut is_changed = false;
            for id in connectors {
                let Some(connector) = laid.shape(id) else { continue };
                let old = connector.shape.connections();
                let [Some(start), Some(end)] = old else { continue };
                let sites = |shape: u32| {
                    let count = laid.shape(shape).map_or(0, |laid| laid.geometry.connections.len());
                    let all = (0..count as u32).map(move |site| Connection { shape, site });
                    all.filter_map(|connection| Some((connection, port(&laid, connection)?))).collect::<Vec<_>>()
                };
                let (from, to) = (sites(start.shape), sites(end.shape));
                let pairs = from.iter().flat_map(|one| to.iter().map(move |two| (one, two)));
                let length = |one: &Port, two: &Port| (one.point.x - two.point.x).hypot(one.point.y - two.point.y);
                let shortest =
                    pairs.min_by(|one, two| length(&one.0 .1, &one.1 .1).total_cmp(&length(&two.0 .1, &two.1 .1)));
                let Some((one, two)) = shortest else { continue };
                let new = [Some(one.0), Some(two.0)];
                if new == old {
                    continue;
                }
                editor.change_sheet(|sheet| sheet.change_shape(id, |shape| shape.set_connections(new)));
                editor.place_connector(connector, one.1, two.1);
                is_changed = true;
            }
            is_changed
        })
    }

    /// Gives the selected connectors another form.
    pub fn set_connector_kind(&mut self, kind: ConnectorKind) -> bool {
        self.run("Connector Type", None, |editor| {
            let laid = editor.laid();
            let mut is_changed = false;
            for id in editor.leaves() {
                let Some(connector) = laid.shape(id).filter(|laid| laid.shape.content == ShapeContent::Connector)
                else {
                    continue;
                };
                let corners = if kind == ConnectorKind::Straight { 1 } else { 3 };
                let geometry = kind.geometry(corners, Vec::new());
                editor.change_sheet(|sheet| {
                    sheet.change_shape(id, |shape| shape.properties_mut().geometry = Some(geometry));
                });
                let own = ends(connector);
                let connections = connector.shape.connections();
                let of = |index: usize| {
                    let port = connections[index].and_then(|connection| port(&laid, connection));
                    port.unwrap_or(Port { point: own[index], direction: None })
                };
                let (start, end) = (of(0), of(1));
                let changed = editor.laid();
                if let Some(connector) = changed.shape(id) {
                    editor.place_connector(connector, start, end);
                    is_changed = true;
                }
            }
            is_changed
        })
    }

    /// The connection site nearest to a point of the sheet, not farther away than `tolerance`.
    /// `except` is the connector that is dragged.
    pub fn connection_near(&self, point: Point, tolerance: f64, except: Option<u32>) -> Option<ConnectorEnd> {
        let laid = self.laid();
        let mut nearest = None;
        let mut best = tolerance;
        self.each_site(&laid, &mut |shape, site, place| {
            let distance = (place.x - point.x).hypot(place.y - point.y);
            if Some(shape) != except && distance <= best {
                best = distance;
                nearest = Some(ConnectorEnd { point: place, connection: Some(Connection { shape, site }) });
            }
        });
        nearest
    }

    /// The connection sites of the shape at a point, to show them while a connector is drawn.
    pub fn sites_at(&self, point: Point, margin: f64) -> Vec<Point> {
        let laid = self.laid();
        let mut sites: Vec<(u32, Point)> = Vec::new();
        self.each_site(&laid, &mut |shape, _, place| {
            let is_near = laid.shape(shape).is_some_and(|laid| laid.bounds().inflate(margin).contains(point));
            if is_near {
                sites.push((shape, place));
            }
        });
        let front = sites.last().map(|(shape, _)| *shape);
        sites.into_iter().filter(|(shape, _)| Some(*shape) == front).map(|(_, place)| place).collect()
    }

    fn each_site(&self, laid: &LaidSheet, visit: &mut dyn FnMut(u32, u32, Point)) {
        fn all(shapes: &[Rc<LaidShape>], visit: &mut dyn FnMut(u32, u32, Point)) {
            for laid in shapes.iter().filter(|laid| !laid.shape.is_hidden) {
                if laid.shape.is_group() {
                    all(&laid.children, visit);
                    continue;
                }
                // The shapes of SmartArt are not among them: their numbers are not saved.
                if laid.shape.content == ShapeContent::Connector {
                    continue;
                }
                let matrix = laid.to_sheet();
                for (index, site) in laid.geometry.connections.iter().enumerate() {
                    visit(laid.shape.id, index as u32, site.position * matrix);
                }
            }
        }
        all(&laid.shapes, visit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RIGHT: (f64, f64) = (1.0, 0.0);
    const DOWN: (f64, f64) = (0.0, 1.0);
    const LEFT: (f64, f64) = (-1.0, 0.0);
    const UP: (f64, f64) = (0.0, -1.0);

    /// The corners of a route on the sheet.
    fn corners(start: (f64, f64), leaves: (f64, f64), end: (f64, f64), arrives: (f64, f64)) -> Vec<(i32, i32)> {
        let port =
            |point: (f64, f64), direction| Port { point: Point::new(point.0, point.1), direction: Some(direction) };
        let (geometry, transform) = route(ConnectorKind::Elbow, port(start, leaves), port(end, arrives));
        let outline = geometry.evaluate(transform.size());
        let matrix = transform.matrix();
        let points = outline.paths[0].commands.iter().filter_map(|command| match command {
            ferroui_drawingml::geometry::PathCommand::MoveTo(point)
            | ferroui_drawingml::geometry::PathCommand::LineTo(point) => Some(*point * matrix),
            _ => None,
        });
        points.map(|point| (point.x.round() as i32, point.y.round() as i32)).collect()
    }

    #[test]
    fn lines_go_around_corners() {
        // Towards each other.
        assert_eq!(
            corners((100.0, 100.0), RIGHT, (300.0, 200.0), LEFT),
            [(100, 100), (200, 100), (200, 200), (300, 200)]
        );
        assert_eq!(corners((100.0, 100.0), UP, (300.0, -100.0), DOWN), [(100, 100), (100, 0), (300, 0), (300, -100)]);
        // Once around a corner, in all four directions.
        assert_eq!(corners((100.0, 100.0), RIGHT, (300.0, 200.0), UP), [(100, 100), (300, 100), (300, 200)]);
        assert_eq!(corners((100.0, 100.0), DOWN, (0.0, 200.0), RIGHT), [(100, 100), (100, 200), (0, 200)]);
        assert_eq!(corners((100.0, 100.0), LEFT, (0.0, 0.0), DOWN), [(100, 100), (0, 100), (0, 0)]);
        // Both to the same side.
        assert_eq!(
            corners((100.0, 100.0), RIGHT, (200.0, 300.0), RIGHT),
            [(100, 100), (224, 100), (224, 300), (200, 300)]
        );
        // Away from each other.
        assert_eq!(
            corners((300.0, 100.0), RIGHT, (100.0, 200.0), LEFT),
            [(300, 100), (324, 100), (324, 150), (76, 150), (76, 200), (100, 200)]
        );
        // Every route begins and ends where it should, and leaves in the right direction.
        for leaves in [RIGHT, DOWN, LEFT, UP] {
            for arrives in [RIGHT, DOWN, LEFT, UP] {
                for end in [(300.0, 170.0), (-120.0, 260.0), (-90.0, -130.0), (240.0, -40.0)] {
                    let route = corners((0.0, 0.0), leaves, end, arrives);
                    assert_eq!(route[0], (0, 0), "{leaves:?} {arrives:?} {end:?} {route:?}");
                    assert_eq!(
                        route[route.len() - 1],
                        (end.0 as i32, end.1 as i32),
                        "{leaves:?} {arrives:?} {route:?}"
                    );
                    let first = (route[1].0.signum(), route[1].1.signum());
                    assert_eq!(first, (leaves.0 as i32, leaves.1 as i32), "{arrives:?} {end:?} {route:?}");
                    let (last, before) = (route[route.len() - 1], route[route.len() - 2]);
                    let back = ((before.0 - last.0).signum(), (before.1 - last.1).signum());
                    assert_eq!(back, (arrives.0 as i32, arrives.1 as i32), "{leaves:?} {end:?} {route:?}");
                }
            }
        }
    }
}
