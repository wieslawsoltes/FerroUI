//! Broken files: nothing in them makes the crate panic, or run without an end.

mod common;

use common::{lay_out, FRAME};
use ferroui_openxml::{Element, Ns, Package};
use ferroui_openxml_diagram::model::{
    ColorsDefinition, Connection, ConnectionKind, DataModel, LayoutDefinition, Point, PointKind,
    StyleDefinition,
};
use ferroui_openxml_diagram::{Diagram, LayoutKind, NodePlace, ShapeChange};
use std::time::{Duration, Instant};

const TEXTS: [(usize, &str); 7] = [
    (0, "A"),
    (1, "B"),
    (1, "C"),
    (2, "D"),
    (0, "E"),
    (1, "F"),
    (0, "G"),
];

fn definition(node: &str) -> LayoutDefinition {
    let text = format!(
        r#"<layoutDef xmlns="http://schemas.openxmlformats.org/drawingml/2006/diagram"
            xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
            >{node}</layoutDef>"#
    );
    LayoutDefinition::parse(text.as_bytes()).unwrap()
}

fn with_definition(node: &str) -> Diagram {
    let mut diagram = Diagram::create(LayoutKind::BasicProcess, &TEXTS);
    diagram.set_layout_definition(definition(node));
    diagram
}

/// Numbers that look random, and are the same in every run.
struct Numbers(u64);

impl Numbers {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % below.max(1)
    }
}

/// Does everything with a diagram that an editor does.
fn use_all(diagram: &mut Diagram) {
    lay_out(diagram, FRAME);
    let outline = diagram.outline();
    for entry in outline.iter().take(3) {
        let id = &*entry.id;
        diagram.add_node(Some(id), NodePlace::After, "new");
        diagram.add_node(Some(id), NodePlace::Above, "new");
        diagram.demote(id);
        diagram.promote(id);
        diagram.move_up(id);
        diagram.move_down(id);
        diagram.set_picture(id, Some("rId1"));
        diagram.set_reversed(true);
        diagram.change_shape(id, ShapeChange::default());
        diagram.delete_node(id);
    }
    lay_out(diagram, FRAME);
    let written = diagram.data.write();
    DataModel::read(&written).unwrap();
}

#[test]
fn nodes_that_hold_themselves_do_not_hang() {
    let mut diagram = Diagram::create(LayoutKind::Hierarchy, &TEXTS);
    let ids: Vec<_> = diagram
        .outline()
        .into_iter()
        .map(|entry| entry.id)
        .collect();
    let data = &mut diagram.data;
    let mut connect = |id: &str, from: usize, to: usize| {
        let (from, to) = (&ids[from], &ids[to]);
        data.connections
            .push(Connection::new(id, ConnectionKind::ParentOf, from, to));
    };
    connect("1", 3, 0);
    connect("2", 1, 1);
    connect("3", 3, 2);
    connect("4", 2, 3);
    use_all(&mut diagram);
}

#[test]
fn data_without_their_points_are_read() {
    let mut diagram = Diagram::create(LayoutKind::OrganizationChart, &TEXTS);
    let count = diagram.data.points.len();
    for index in (0..count).rev().step_by(3) {
        if diagram.data.points[index].kind != PointKind::Document {
            diagram.data.points.remove(index);
        }
    }
    use_all(&mut diagram);
    // Two points with one identifier.
    let mut diagram = Diagram::create(LayoutKind::Hierarchy, &TEXTS);
    let twice = diagram.data.points.clone();
    diagram.data.points.extend(twice);
    use_all(&mut diagram);
    // Only the document.
    let mut diagram = Diagram::create(LayoutKind::BasicVenn, &TEXTS);
    diagram.data.points.truncate(1);
    diagram.data.connections.clear();
    use_all(&mut diagram);
    assert!(DataModel::parse(b"<a/>").is_err());
    assert!(DataModel::parse(b"").is_err());
    assert!(LayoutDefinition::parse(b"<a/>").is_err());
    assert!(StyleDefinition::parse(b"<a/>").is_err());
    assert!(ColorsDefinition::parse(b"<a/>").is_err());
}

#[test]
fn definitions_that_repeat_themselves_end() {
    let start = Instant::now();
    // A loop that is in itself.
    let itself = r#"<layoutNode name="a"><alg type="lin"/><forEach name="again" axis="root ch"
        ptType="all node"><layoutNode name="b"><alg type="hierRoot"/><shape type="rect"/>
        <forEach ref="again"/></layoutNode></forEach></layoutNode>"#;
    lay_out(&with_definition(itself), FRAME);
    // Without layout nodes.
    let nothing = r#"<layoutNode name="a"><forEach name="again" axis="self"><forEach ref="again"/>
        <forEach ref="again"/></forEach></layoutNode>"#;
    lay_out(&with_definition(nothing), FRAME);
    // A loop for a loop that is not there, and one with a step that does not go on.
    let missing = r#"<layoutNode name="a"><alg type="snake"/><forEach ref="none"/>
        <forEach axis="ch" ptType="node" step="0" cnt="-4"><layoutNode name="b"/></forEach>
        </layoutNode>"#;
    lay_out(&with_definition(missing), FRAME);
    // All of all of all.
    let all = r#"axis="root des" ptType="all all""#;
    let mut many =
        r#"<layoutNode name="b"><alg type="sp"/><shape type="rect"/></layoutNode>"#.to_owned();
    for _ in 0..5 {
        many = format!("<forEach {all}>{many}</forEach>");
    }
    let many = format!(r#"<layoutNode name="a"><alg type="snake"/>{many}</layoutNode>"#);
    lay_out(&with_definition(&many), FRAME);
    assert!(
        start.elapsed() < Duration::from_secs(60),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn a_definition_that_is_too_deep_is_an_error() {
    let mut element = Element::new(Ns::DGM, "layoutNode");
    for _ in 0..3_000 {
        element = Element::new(Ns::DGM, "layoutNode").with_child(element);
    }
    let root = Element::new(Ns::DGM, "layoutDef").with_child(element);
    assert!(LayoutDefinition::read(root).is_err());
}

#[test]
fn a_very_deep_outline_is_laid_out() {
    let texts: Vec<(usize, &str)> = (0..300).map(|level| (level, "A")).collect();
    for kind in [
        LayoutKind::Hierarchy,
        LayoutKind::OrganizationChart,
        LayoutKind::BasicProcess,
    ] {
        let mut diagram = Diagram::create(kind, &texts);
        use_all(&mut diagram);
    }
}

#[test]
fn many_nodes_are_laid_out() {
    let texts: Vec<(usize, &str)> = (0..200).map(|index| (index % 3, "A node")).collect();
    let start = Instant::now();
    for &kind in LayoutKind::ALL {
        lay_out(&Diagram::create(kind, &texts), FRAME);
    }
    assert!(
        start.elapsed() < Duration::from_secs(120),
        "{:?}",
        start.elapsed()
    );
}

/// The same definitions with other numbers, names and kinds in them.
#[test]
fn wrong_values_in_a_definition_do_no_harm() {
    const VALUES: [&str; 16] = [
        "",
        "0",
        "-1",
        "1e308",
        "NaN",
        "INF",
        "-INF",
        "99999999999",
        "w",
        "h",
        "self",
        "des",
        "node",
        "fromT",
        "none",
        "ch des par",
    ];
    fn attributes(element: &Element) -> usize {
        element.attributes.len() + element.elements().map(attributes).sum::<usize>()
    }
    fn change(element: &mut Element, at: &mut usize, value: &str) {
        for attribute in &mut element.attributes {
            if *at == 0 {
                attribute.value = value.into();
            }
            *at = at.wrapping_sub(1);
        }
        element
            .elements_mut()
            .for_each(|child| change(child, at, value));
    }
    /// Takes an element away, and puts it behind itself once more when `is_twice`.
    fn remove(element: &mut Element, at: &mut usize, is_twice: bool) {
        let mut index = 0;
        while index < element.children.len() {
            if *at == 0 && is_twice {
                let child = element.children[index].clone();
                element.children.insert(index, child);
            } else if *at == 0 {
                element.children.remove(index);
            }
            *at = at.wrapping_sub(1);
            index += 1;
        }
        element
            .elements_mut()
            .for_each(|child| remove(child, at, is_twice));
    }
    let mut numbers = Numbers(7);
    for &kind in LayoutKind::ALL {
        let whole = kind.definition();
        let count = attributes(whole.element());
        let diagram = Diagram::create(kind, &TEXTS);
        for _ in 0..12 {
            let mut element = Element::clone(whole.element());
            for _ in 0..1 + numbers.next(6) {
                let value = VALUES[numbers.next(VALUES.len())];
                change(&mut element, &mut numbers.next(count), value);
                if numbers.next(4) == 0 {
                    remove(&mut element, &mut numbers.next(count), numbers.next(2) == 0);
                }
            }
            let Ok(definition) = LayoutDefinition::read(element) else {
                continue;
            };
            let mut changed = diagram.clone();
            changed.set_layout_definition(definition);
            let layout = lay_out(&changed, FRAME);
            for shape in &layout.shapes {
                let bounds = shape.properties.transform.unwrap().bounds;
                assert!(bounds.width >= 0 && bounds.height >= 0, "{kind:?}");
            }
        }
    }
}

#[test]
fn wrong_values_in_the_data_do_no_harm() {
    const NAMES: [&str; 9] = [
        "custScaleX",
        "custScaleY",
        "custLinFactX",
        "custLinFactNeighborY",
        "custSzX",
        "custAng",
        "custRadScaleRad",
        "custRadScaleInc",
        "custT",
    ];
    const VALUES: [&str; 8] = [
        "",
        "-5",
        "0",
        "NaN",
        "1e99",
        "-99999999999999999999",
        "inf",
        "100000",
    ];
    let mut numbers = Numbers(3);
    for &kind in LayoutKind::ALL {
        let mut diagram = Diagram::create(kind, &TEXTS);
        for point in &mut diagram.data.points {
            if point.kind == PointKind::Presentation {
                let name = NAMES[numbers.next(NAMES.len())];
                point.set_property(name, Some(VALUES[numbers.next(VALUES.len())]));
            }
        }
        lay_out(&diagram, FRAME);
        for frame in [
            (0, 0),
            (-5, 10),
            (1, i64::MAX),
            (i64::MAX, i64::MAX),
            (i64::MIN, 1),
        ] {
            lay_out(&diagram, frame);
        }
    }
}

#[test]
fn a_package_without_the_parts_gives_an_error() {
    let mut diagram = Diagram::create(LayoutKind::BasicProcess, &TEXTS);
    let mut package = Package::new();
    let source = "/word/document.xml";
    let layout = lay_out(&diagram, FRAME);
    let ids = diagram.add_to(&mut package, source, "/word/diagrams", &layout);
    let empty = Package::new();
    assert!(Diagram::read(&empty, source, &ids).is_err());
    assert!(Diagram::read(&package, source, &Element::new(Ns::DGM, "relIds")).is_err());
    assert!(diagram
        .update(&mut Package::new(), source, &ids, &layout)
        .is_err());
    package
        .part_mut("/word/diagrams/data1.xml")
        .unwrap()
        .set_data(b"<broken".to_vec());
    assert!(Diagram::read(&package, source, &ids).is_err());
    // A point without an identifier is not a node.
    diagram.data.points.push(Point::new("", PointKind::Node));
    use_all(&mut diagram);
}
