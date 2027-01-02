use super::definition::GeometryDefinition;
use super::*;

const WIDTH: f64 = 914_400.0;
const HEIGHT: f64 = 609_600.0;

fn preset(name: &str, adjusts: &[(&str, f64)]) -> ShapeGeometry {
    PresetShape::from_name(name).unwrap().definition().evaluate(WIDTH, HEIGHT, adjusts)
}

fn end_points(path: &ShapePath) -> Vec<Point> {
    path.commands
        .iter()
        .filter_map(|command| match *command {
            PathCommand::MoveTo(to) | PathCommand::LineTo(to) | PathCommand::CubicTo(_, _, to) => Some(to),
            PathCommand::Close => None,
        })
        .collect()
}

fn assert_near(actual: Point, x: f64, y: f64) {
    assert!((actual.x - x).abs() < 1.0 && (actual.y - y).abs() < 1.0, "{actual:?} is not ({x}, {y})");
}

/// `ST_ShapeType` has 187 names and `ST_TextShapeType` 41, one of which is no warp.
#[test]
fn every_preset_has_a_finite_outline() {
    assert_eq!(PresetShape::all().len(), 187);
    assert_eq!(TextWarp::all().len(), 40);
    let definitions = PresetShape::all()
        .map(|shape| (shape.name(), shape.definition()))
        .chain(TextWarp::all().map(|warp| (warp.name(), warp.definition())));
    for (name, definition) in definitions {
        for (width, height) in [(WIDTH, HEIGHT), (HEIGHT, WIDTH), (WIDTH, 0.0), (0.0, 0.0)] {
            let geometry = definition.evaluate(width, height, &[]);
            assert!(!geometry.paths.is_empty(), "{name} has no path");
            for path in &geometry.paths {
                assert!(matches!(path.commands.first(), Some(PathCommand::MoveTo(_))), "{name} begins without a point");
                for point in end_points(path) {
                    assert!(point.x.is_finite() && point.y.is_finite(), "{name} at {width} x {height}: {point:?}");
                }
            }
        }
    }
}

/// An outline stays near its shape: only callouts and arrows reach out of it.
#[test]
fn outlines_stay_near_their_shape() {
    for shape in PresetShape::all() {
        let name = shape.name();
        if name.contains("allout") || name == "swooshArrow" {
            continue;
        }
        for path in shape.definition().evaluate(WIDTH, HEIGHT, &[]).paths {
            let bounds = path.bounds().unwrap();
            let slack = WIDTH * 0.12;
            assert!(
                bounds.x >= -slack
                    && bounds.y >= -slack
                    && bounds.x + bounds.width <= WIDTH + slack
                    && bounds.y + bounds.height <= HEIGHT + slack,
                "{name}: {bounds:?}"
            );
        }
    }
}

#[test]
fn names_find_their_preset() {
    for shape in PresetShape::all() {
        assert_eq!(PresetShape::from_name(shape.name()), Some(shape));
    }
    for warp in TextWarp::all() {
        assert_eq!(TextWarp::from_name(warp.name()), Some(warp));
    }
    assert_eq!(PresetShape::from_name("textPlain"), None);
    assert!(PresetShape::from_name("bentConnector3").unwrap().is_connector());
    assert!(!PresetShape::from_name("flowChartConnector").unwrap().is_connector());
}

#[test]
fn a_rectangle_is_four_lines() {
    let geometry = preset("rect", &[]);
    assert_eq!(geometry.paths.len(), 1);
    let points = end_points(&geometry.paths[0]);
    for (point, (x, y)) in points.iter().zip([(0.0, 0.0), (WIDTH, 0.0), (WIDTH, HEIGHT), (0.0, HEIGHT)]) {
        assert_near(*point, x, y);
    }
    assert!(geometry.paths[0].is_closed());
    assert_eq!(geometry.connections.len(), 4);
    assert_eq!(geometry.connections[0].angle, 270.0);
}

/// The radius of the corners is a part of the shorter side, and no more than half of it.
#[test]
fn the_corner_of_a_round_rectangle_follows_its_adjust_value() {
    let radius = |adjusts: &[(&str, f64)]| match preset("roundRect", adjusts).paths[0].commands[0] {
        PathCommand::MoveTo(point) => point.y,
        _ => unreachable!(),
    };
    assert_eq!(radius(&[]), HEIGHT * 0.16667);
    assert_eq!(radius(&[("adj", 25_000.0)]), HEIGHT * 0.25);
    assert_eq!(radius(&[("adj", 90_000.0)]), HEIGHT * 0.5);
    let handle = &preset("roundRect", &[("adj", 25_000.0)]).handles[0];
    let axis = handle.first.as_ref().unwrap();
    assert_eq!((axis.adjust.as_str(), axis.value, axis.minimum, axis.maximum), ("adj", 25_000.0, 0.0, 50_000.0));
}

#[test]
fn an_ellipse_goes_through_the_middle_of_each_side() {
    let geometry = preset("ellipse", &[]);
    let points = end_points(&geometry.paths[0]);
    let sides = [(0.0, HEIGHT / 2.0), (WIDTH / 2.0, 0.0), (WIDTH, HEIGHT / 2.0), (WIDTH / 2.0, HEIGHT)];
    for (x, y) in sides {
        assert!(points.iter().any(|point| (point.x - x).abs() < 1.0 && (point.y - y).abs() < 1.0), "({x}, {y})");
    }
    assert_near(*points.last().unwrap(), 0.0, HEIGHT / 2.0);
}

/// `arcTo` measures its angles from the centre, so a quarter of the angle of an ellipse that is
/// not a circle ends on the ray of that angle.
#[test]
fn the_angles_of_an_arc_are_those_of_its_rays() {
    let mut definition = GeometryDefinition::default();
    definition.paths.push(PathDefinition {
        fill: PathFill::Normal,
        is_stroked: true,
        is_extrusion_allowed: true,
        width: 0.0,
        height: 0.0,
        commands: vec![
            CommandDefinition::MoveTo((Operand::Number(200.0), Operand::Number(50.0))),
            CommandDefinition::ArcTo {
                width_radius: Operand::Number(100.0),
                height_radius: Operand::Number(50.0),
                start: Operand::Number(0.0),
                sweep: Operand::Number(45.0 * 60_000.0),
            },
        ],
    });
    let geometry = definition.evaluate(200.0, 100.0, &[]);
    let end = *end_points(&geometry.paths[0]).last().unwrap();
    let (x, y) = (end.x - 100.0, end.y - 50.0);
    assert!((x - y).abs() < 1.0e-6, "the end ({x}, {y}) is not on the ray of 45 degrees");
    assert!(((x / 100.0).powi(2) + (y / 50.0).powi(2) - 1.0).abs() < 1.0e-9);
}

/// The file of the standard has no `upArrow`: the generator mirrors `downArrow`.
#[test]
fn the_up_arrow_mirrors_the_down_arrow() {
    for adjusts in [&[][..], &[("adj1", 30_000.0), ("adj2", 70_000.0)][..]] {
        let (up, down) = (preset("upArrow", adjusts), preset("downArrow", adjusts));
        let (up_points, down_points) = (end_points(&up.paths[0]), end_points(&down.paths[0]));
        assert_eq!(up_points.len(), down_points.len());
        for (up, down) in up_points.iter().zip(&down_points) {
            assert_near(*up, down.x, HEIGHT - down.y);
        }
        let (up, down) = (up.text_rectangle, down.text_rectangle);
        assert!((up.y - (HEIGHT - down.y - down.height)).abs() < 1.0 && (up.height - down.height).abs() < 1.0);
    }
    assert_eq!(preset("upArrow", &[]).connections[0].position, Point::new(WIDTH / 2.0, 0.0));
}

#[test]
fn paths_with_a_size_of_their_own_are_stretched() {
    let heart = preset("flowChartProcess", &[]);
    let bounds = heart.paths[0].bounds().unwrap();
    assert!((bounds.width - WIDTH).abs() < 1.0 && (bounds.height - HEIGHT).abs() < 1.0, "{bounds:?}");
}

/// A guide that is defined twice: what is between the definitions reads the first one.
#[test]
fn a_guide_reads_the_latest_definition_before_it() {
    let mut definition = GeometryDefinition::default();
    definition.add_guide("x", "val 10", false).unwrap();
    definition.add_guide("y", "+- x 1 0", false).unwrap();
    definition.add_guide("x", "val 20", false).unwrap();
    definition.add_guide("z", "+- x 1 0", false).unwrap();
    definition.text_rectangle =
        Some([definition.operand("x"), definition.operand("y"), definition.operand("z"), definition.operand("100")]);
    let rectangle = definition.evaluate(1.0, 1.0, &[]).text_rectangle;
    assert_eq!((rectangle.x, rectangle.y, rectangle.width, rectangle.height), (20.0, 11.0, 1.0, 89.0));
}

#[test]
fn a_formula_that_is_wrong_is_reported_and_an_unknown_name_is_zero() {
    let mut definition = GeometryDefinition::default();
    assert!(definition.add_guide("x", "sinh 1 2", false).is_err());
    assert!(definition.add_guide("x", "", false).is_err());
    assert_eq!(definition.operand("nothing"), Operand::Number(0.0));
    assert_eq!(definition.operand("NaN"), Operand::Number(0.0));
    definition.add_guide("quotient", "*/ 1 2 0", false).unwrap();
    definition.text_rectangle = Some([definition.operand("quotient"); 4]);
    assert_eq!(definition.evaluate(1.0, 1.0, &[]).text_rectangle.x, 0.0);
}

#[test]
fn a_dragged_handle_goes_where_the_pointer_is() {
    use crate::properties::Geometry;
    use ferroui_geometry::Size;
    let size = Size::new(200.0, 100.0);
    for (name, handle, to, expected) in [
        ("roundRect", 0, Point::new(25.0, 3.0), Point::new(25.0, 0.0)),
        ("roundRect", 0, Point::new(-30.0, 0.0), Point::new(0.0, 0.0)),
        ("wedgeRectCallout", 0, Point::new(-60.0, 170.0), Point::new(-60.0, 170.0)),
        ("rightArrow", 0, Point::new(140.0, 10.0), Point::new(0.0, 10.0)),
        ("rightArrow", 1, Point::new(140.0, 10.0), Point::new(140.0, 0.0)),
        ("pie", 0, Point::new(100.0, 0.0), Point::new(100.0, 0.0)),
    ] {
        let mut geometry = Geometry::of_name(name);
        let adjusts = geometry.drag_handle(size, handle, to);
        if let Geometry::Preset(preset) = &mut geometry {
            preset.adjusts = adjusts.iter().map(|(name, value)| (name.as_str().into(), *value)).collect();
        }
        let position = geometry.evaluate(size).handles[handle].position;
        let distance = (position.x - expected.x).hypot(position.y - expected.y);
        assert!(distance < 0.5, "{name}: {position:?}, {adjusts:?}");
    }
}

/// Every preset is written as a custom geometry and read again, which has all operations, handles
/// and commands there are in it.
#[test]
fn a_custom_geometry_is_the_same_after_it_is_saved() {
    for shape in PresetShape::all() {
        let definition = shape.definition();
        let element = definition.write();
        assert_eq!(ferroui_openxml::schema::validate(&element, 3), [], "{}", shape.name());
        let read = GeometryDefinition::read(&element);
        let (before, after) = (definition.evaluate(4e5, 3e5, &[]), read.evaluate(4e5, 3e5, &[]));
        assert_eq!(before.handles.len(), after.handles.len(), "{}", shape.name());
        assert_eq!(before.connections.len(), after.connections.len(), "{}", shape.name());
        assert_eq!(before.paths.len(), after.paths.len(), "{}", shape.name());
        for (before, after) in before.paths.iter().zip(&after.paths) {
            assert_eq!((before.fill, before.is_stroked), (after.fill, after.is_stroked));
            let (before, after) = (before.bounds(), after.bounds());
            let edges =
                |rect: Option<Rect>| rect.map_or([0.0; 4], |rect| [rect.x, rect.y, rect.right(), rect.bottom()]);
            for (one, two) in edges(before).into_iter().zip(edges(after)) {
                assert!((one - two).abs() < 2.0, "{}: {before:?} {after:?}", shape.name());
            }
        }
    }
}

#[test]
fn the_text_of_every_shape_has_room() {
    for shape in super::PresetShape::all() {
        let area = shape.definition().evaluate(300.0, 200.0, &[]).text_rectangle;
        assert!(area.width > 10.0 && area.height > 10.0, "{} {area:?}", shape.name());
        assert!(
            ferroui_geometry::Rect::new(0.0, 0.0, 300.0, 200.0).inflate(0.5).contains_rect(area),
            "{}",
            shape.name()
        );
    }
}
