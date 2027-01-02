//! Changes of the nodes and of the looks of a diagram.

mod common;

use common::{bounds, lay_out, shape_of, FRAME};
use ferroui_openxml::schema::validate;
use ferroui_openxml::{ct, rel, Element, Ns, Package};
use ferroui_openxml_diagram::model::{ConnectionKind, DataModel, HierarchyBranch, PointKind};
use ferroui_openxml_diagram::{ColorsKind, Diagram, LayoutKind, NodePlace, ShapeChange, StyleKind};
use std::collections::HashSet;

fn diagram(kind: LayoutKind) -> Diagram {
    Diagram::create(
        kind,
        &[(0, "A"), (1, "B"), (1, "C"), (2, "D"), (1, "E"), (0, "F")],
    )
}

/// The outline with a tab for each level, and a star before an assistant.
fn outline(diagram: &Diagram) -> Vec<String> {
    let line = |entry: &ferroui_openxml_diagram::OutlineEntry| {
        let star = if entry.is_assistant { "*" } else { "" };
        format!("{}{star}{}", "-".repeat(entry.level), entry.text)
    };
    diagram.outline().iter().map(line).collect()
}

fn id(diagram: &Diagram, text: &str) -> String {
    let outline = diagram.outline();
    outline
        .iter()
        .find(|entry| entry.text == text)
        .unwrap()
        .id
        .to_string()
}

/// The data hold together: every connection is between points, every node and every transition has
/// its connection, and the presentation points are those of the layout.
#[track_caller]
fn check(diagram: &Diagram) {
    let data = &diagram.data;
    let ids: HashSet<&str> = data.points.iter().map(|point| &*point.id).collect();
    assert_eq!(
        ids.len(),
        data.points.len(),
        "two points have one identifier"
    );
    let mut parents = HashSet::new();
    for connection in &data.connections {
        assert!(!ids.contains(&*connection.id));
        assert!(ids.contains(&*connection.source));
        assert!(ids.contains(&*connection.destination));
        if connection.kind == ConnectionKind::ParentOf {
            assert!(
                parents.insert(&*connection.destination),
                "a node with two parents"
            );
            for transition in [
                &connection.parent_transition,
                &connection.sibling_transition,
            ] {
                let point = data.point(transition.as_ref().unwrap()).unwrap();
                assert_eq!(point.connection.as_ref(), Some(&connection.id));
            }
        } else {
            assert_eq!(connection.layout.as_deref(), Some(diagram.layout.id()));
        }
    }
    let nodes = data.points.iter().filter(|point| point.is_node());
    assert_eq!(nodes.count(), parents.len());
    assert!(data
        .points
        .iter()
        .any(|point| point.kind == PointKind::Presentation));
    let issues = validate(&data.write(), 5);
    assert!(issues.is_empty(), "{issues:?}");
    // What is written is read again as the same.
    assert!(DataModel::read(&data.write()).unwrap() == *data);
    let layout = lay_out(diagram, FRAME);
    assert!(layout
        .sources
        .iter()
        .all(|source| source.presentation.is_some()));
    // The presentation points that are made again are the same.
    let mut again = diagram.clone();
    again.set_layout_definition(diagram.layout.clone());
    assert!(again.data.points == data.points);
}

#[test]
fn a_new_diagram_has_the_nodes_of_its_outline() {
    let diagram = diagram(LayoutKind::Hierarchy);
    assert_eq!(outline(&diagram), ["A", "-B", "-C", "--D", "-E", "F"]);
    check(&diagram);
    // No line is more than one level deeper than the one before it.
    let deep = Diagram::create(LayoutKind::Hierarchy, &[(3, "A"), (9, "B"), (0, "C")]);
    assert_eq!(outline(&deep), ["A", "-B", "C"]);
    let empty = Diagram::create(LayoutKind::BasicProcess, &[]);
    assert!(empty.outline().is_empty());
    assert!(lay_out(&empty, FRAME).shapes.is_empty());
}

#[test]
fn nodes_are_added_at_every_place() {
    let mut diagram = diagram(LayoutKind::OrganizationChart);
    let c = id(&diagram, "C");
    diagram
        .add_node(Some(&c), NodePlace::After, "after")
        .unwrap();
    diagram
        .add_node(Some(&c), NodePlace::Before, "before")
        .unwrap();
    diagram
        .add_node(Some(&c), NodePlace::Above, "above")
        .unwrap();
    diagram
        .add_node(Some(&c), NodePlace::Below, "below")
        .unwrap();
    diagram
        .add_node(Some(&c), NodePlace::Assistant, "help")
        .unwrap();
    diagram.add_node(None, NodePlace::After, "last").unwrap();
    assert_eq!(
        outline(&diagram),
        [
            "A", "-B", "-before", "-above", "--C", "---*help", "---D", "---below", "-after", "-E",
            "F", "last"
        ]
    );
    check(&diagram);
    assert_eq!(
        diagram.add_node(Some("nothing"), NodePlace::After, ""),
        None
    );
}

#[test]
fn nodes_are_deleted_with_or_without_what_is_under_them() {
    let mut diagram = diagram(LayoutKind::BasicProcess);
    let (a, c) = (id(&diagram, "A"), id(&diagram, "C"));
    assert!(diagram.delete_branch(&c));
    assert_eq!(outline(&diagram), ["A", "-B", "-E", "F"]);
    check(&diagram);
    assert!(diagram.delete_node(&a));
    assert_eq!(outline(&diagram), ["B", "-E", "F"]);
    check(&diagram);
    assert!(!diagram.delete_node(&a));
    for text in ["B", "E", "F"] {
        let node = id(&diagram, text);
        assert!(diagram.delete_node(&node));
    }
    assert!(diagram.outline().is_empty());
}

#[test]
fn nodes_change_their_levels_and_keep_the_order_of_the_lines() {
    let mut diagram = diagram(LayoutKind::VerticalBulletList);
    let (c, f) = (id(&diagram, "C"), id(&diagram, "F"));
    assert!(diagram.promote(&c));
    assert_eq!(outline(&diagram), ["A", "-B", "C", "-D", "-E", "F"]);
    check(&diagram);
    assert!(!diagram.promote(&c));
    assert!(diagram.demote(&f));
    assert_eq!(outline(&diagram), ["A", "-B", "C", "-D", "-E", "-F"]);
    assert!(diagram.demote(&c));
    assert_eq!(outline(&diagram), ["A", "-B", "-C", "--D", "--E", "--F"]);
    check(&diagram);
    let a = id(&diagram, "A");
    assert!(!diagram.demote(&a));
}

#[test]
fn nodes_move_among_those_of_their_level() {
    let mut diagram = diagram(LayoutKind::BasicBlockList);
    let c = id(&diagram, "C");
    assert!(diagram.move_up(&c));
    assert_eq!(outline(&diagram), ["A", "-C", "--D", "-B", "-E", "F"]);
    assert!(!diagram.move_up(&c));
    assert!(diagram.move_down(&c) && diagram.move_down(&c));
    assert_eq!(outline(&diagram), ["A", "-B", "-E", "-C", "--D", "F"]);
    assert!(!diagram.move_down(&c));
    check(&diagram);
}

#[test]
fn texts_keep_their_looks() {
    let mut diagram = diagram(LayoutKind::BasicProcess);
    let f = id(&diagram, "F");
    let bold = Element::parse(
        r#"<dgm:t xmlns:dgm="http://schemas.openxmlformats.org/drawingml/2006/diagram"
            xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:bodyPr/><a:lstStyle/>
            <a:p><a:r><a:rPr lang="en-US" b="1"/><a:t>old</a:t></a:r></a:p></dgm:t>"#,
    );
    let bold = ferroui_drawingml::text::TextBody::read(&bold.unwrap());
    assert!(diagram.set_text_body(&f, bold));
    assert!(diagram.set_text(&f, "new\nlines"));
    let text = diagram.text(&f).unwrap();
    assert_eq!(text.text(), "new\nlines");
    assert_eq!(text.paragraphs[0].runs[0].properties.bold, Some(true));
    check(&diagram);
    assert!(diagram.set_text(&f, ""));
    assert_eq!(diagram.data.point(&f).unwrap().property("phldr"), Some("1"));
    assert!(diagram.set_text(&f, "full"));
    assert_eq!(diagram.data.point(&f).unwrap().property("phldr"), None);
    assert!(!diagram.set_text("nothing", ""));
}

#[test]
fn the_looks_change_and_the_nodes_stay() {
    let mut diagram = diagram(LayoutKind::BasicProcess);
    let before = outline(&diagram);
    for &kind in LayoutKind::ALL {
        diagram.set_layout(kind);
        assert_eq!(outline(&diagram), before);
        check(&diagram);
    }
    diagram.set_layout(LayoutKind::BasicCycle);
    diagram.set_style(StyleKind::Intense);
    let green = ColorsKind::all()
        .find(|kind| kind.accent() == Some(6))
        .unwrap();
    diagram.set_colors(green);
    let document = diagram.data.document().unwrap();
    assert_eq!(
        document.property("loTypeId"),
        Some(&*LayoutKind::BasicCycle.id())
    );
    assert_eq!(document.property("loCatId"), Some("cycle"));
    assert_eq!(
        document.property("qsTypeId"),
        Some(&*StyleKind::Intense.id())
    );
    assert_eq!(document.property("csTypeId"), Some(&*green.id()));
    assert_eq!(document.property("csCatId"), Some("accent6"));
    check(&diagram);
}

#[test]
fn the_direction_changes_the_places() {
    let mut diagram = diagram(LayoutKind::BasicProcess);
    let place = |diagram: &Diagram| {
        let layout = lay_out(diagram, FRAME);
        bounds(shape_of(&layout, "F")).x
    };
    let right = place(&diagram);
    assert!(!diagram.is_reversed() && diagram.set_reversed(true) && diagram.is_reversed());
    assert!(place(&diagram) < right);
    check(&diagram);
    // It stays when the nodes change, and can be taken back.
    diagram.add_node(None, NodePlace::After, "G");
    assert!(diagram.is_reversed());
    diagram.set_layout(LayoutKind::Hierarchy);
    assert!(diagram.is_reversed());
    assert!(diagram.set_reversed(false) && !diagram.is_reversed());
    diagram.set_layout(LayoutKind::BasicVenn);
    assert!(!diagram.can_be_reversed() && !diagram.set_reversed(true));
}

#[test]
fn changes_of_a_shape_stay_with_its_node() {
    let mut diagram = diagram(LayoutKind::BasicProcess);
    let layout = lay_out(&diagram, FRAME);
    let index = layout
        .shapes
        .iter()
        .position(|shape| shape.text.as_ref().is_some_and(|text| text.text() == "F"));
    let before = bounds(shape_of(&layout, "F"));
    let presentation = layout.sources[index.unwrap()].presentation.clone().unwrap();
    let change = ShapeChange {
        scale: (0.5, 0.5),
        angle: 90.0,
        ..ShapeChange::default()
    };
    assert!(diagram.change_shape(&presentation, change));
    let changed = |diagram: &Diagram| {
        let layout = lay_out(diagram, FRAME);
        shape_of(&layout, "F").properties.transform.unwrap()
    };
    let first = changed(&diagram);
    assert_eq!(first.rotation, 90 * 60_000);
    assert!((first.bounds.width as f64) < before.width * 0.8);
    // Another node before it does not take the change.
    let f = id(&diagram, "F");
    diagram.add_node(Some(&f), NodePlace::Before, "new");
    assert_eq!(changed(&diagram).rotation, 90 * 60_000);
    let layout = lay_out(&diagram, FRAME);
    assert_eq!(
        shape_of(&layout, "new")
            .properties
            .transform
            .unwrap()
            .rotation,
        0
    );
    check(&diagram);
    diagram.reset_shapes();
    assert_eq!(changed(&diagram).rotation, 0);
    assert!(!diagram.change_shape(&f, change));
}

#[test]
fn the_children_of_an_organization_chart_hang_as_they_should() {
    let mut diagram = Diagram::create(
        LayoutKind::OrganizationChart,
        &[(0, "A"), (1, "B"), (1, "C"), (1, "D")],
    );
    let a = id(&diagram, "A");
    let places = |diagram: &Diagram| {
        let layout = lay_out(diagram, FRAME);
        ["A", "B", "C", "D"].map(|text| bounds(shape_of(&layout, text)))
    };
    let [top, b, c, d] = places(&diagram);
    assert!(b.y == c.y && c.y == d.y && top.bottom() < b.y);
    assert!((top.center().x - c.center().x).abs() < 10.0);
    assert!(diagram.set_branch_layout(&a, HierarchyBranch::Right));
    assert_eq!(diagram.branch_layout(&a), Some(HierarchyBranch::Right));
    let [top, b, c, d] = places(&diagram);
    assert!(b.x == c.x && c.x == d.x && b.bottom() < c.y && c.bottom() < d.y && b.x > top.x);
    assert!(diagram.set_branch_layout(&a, HierarchyBranch::Left));
    let [top, b, c, d] = places(&diagram);
    assert!(b.x == c.x && c.x == d.x && b.right() < top.right());
    assert!(diagram.set_branch_layout(&a, HierarchyBranch::Hanging));
    let [_, b, c, d] = places(&diagram);
    assert!(b.y == c.y && b.right() < c.x && b.x == d.x && b.bottom() < d.y);
    check(&diagram);
}

#[test]
fn an_assistant_stands_between_the_levels() {
    let mut diagram = Diagram::create(
        LayoutKind::OrganizationChart,
        &[(0, "A"), (1, "B"), (1, "C")],
    );
    let a = id(&diagram, "A");
    diagram
        .add_node(Some(&a), NodePlace::Assistant, "help")
        .unwrap();
    let layout = lay_out(&diagram, FRAME);
    let [top, help, b] = ["A", "help", "B"].map(|text| bounds(shape_of(&layout, text)));
    assert!(top.bottom() < help.y && help.bottom() < b.y);
    assert!(help.right() < top.center().x);
}

/// A package with a document that holds a diagram.
fn package(diagram: &mut Diagram) -> (Package, Element) {
    let mut package = Package::new();
    package.add_part("/word/document.xml", ct::WORD_DOCUMENT, b"<a/>".to_vec());
    let layout = lay_out(diagram, FRAME);
    let ids = diagram.add_to(
        &mut package,
        "/word/document.xml",
        "/word/diagrams",
        &layout,
    );
    (package, ids)
}

#[test]
fn a_diagram_is_saved_and_read_again() {
    let mut first = diagram(LayoutKind::VerticalBlockList);
    let (package, ids) = package(&mut first);
    let mut package = Package::open(package.save().unwrap()).unwrap();
    let source = "/word/document.xml";
    let mut read = Diagram::read(&package, source, &ids).unwrap();
    assert!(read == first);
    assert_eq!(package.parts().len(), 6);
    let f = id(&read, "F");
    read.add_node(Some(&f), NodePlace::After, "G");
    let layout = lay_out(&read, FRAME);
    read.update(&mut package, source, &ids, &layout).unwrap();
    assert_eq!(package.parts().len(), 6);
    assert!(Diagram::read(&package, source, &ids).unwrap() == read);
    // Other programs take the shapes from the drawing.
    let drawing = package
        .part("/word/diagrams/drawing1.xml")
        .unwrap()
        .element()
        .unwrap();
    let shapes = ferroui_openxml_diagram::drawing::read(&drawing);
    assert_eq!(shapes.len(), layout.shapes.len());
    for (one, other) in shapes.iter().zip(&layout.shapes) {
        assert_eq!(one.properties.transform, other.properties.transform);
        assert_eq!(one.text_transform, other.text_transform);
        assert_eq!(one.model_id, other.model_id);
    }
}

#[test]
fn nodes_get_pictures() {
    let mut first = diagram(LayoutKind::PictureCaptionList);
    let (mut package, ids) = package(&mut first);
    let source = "/word/document.xml";
    let picture = first.add_picture(&mut package, source, &ids, "png", b"picture".to_vec());
    let picture = picture.unwrap();
    let a = id(&first, "A");
    assert!(first.can_have_picture(&a) && first.set_picture(&a, Some(&picture)));
    assert_eq!(first.picture(&a), Some(picture.clone()));
    check(&first);
    // The picture goes to the same node of another layout, and waits while there is no place.
    first.set_layout(LayoutKind::VerticalPictureList);
    assert_eq!(first.picture(&a), Some(picture.clone()));
    first.move_down(&a);
    assert_eq!(first.picture(&a), Some(picture.clone()));
    let layout = lay_out(&first, FRAME);
    let filled = layout
        .shapes
        .iter()
        .zip(&layout.sources)
        .filter(|(shape, source)| {
            source.is_picture_placeholder
                && matches!(
                    shape.properties.fill,
                    Some(ferroui_drawingml::fill::Fill::Picture(_))
                )
        });
    assert_eq!(filled.count(), 1);
    first.update(&mut package, source, &ids, &layout).unwrap();
    // The drawing names the picture with the same relationship as the data.
    let uri = |part: &str| package.resolve(part, &picture);
    assert_eq!(
        uri("/word/diagrams/data1.xml").as_deref(),
        Some("/word/media/image1.png")
    );
    assert_eq!(
        uri("/word/diagrams/drawing1.xml"),
        uri("/word/diagrams/data1.xml")
    );
    assert!(package
        .rels("/word/diagrams/drawing1.xml")
        .of_type(rel::IMAGE)
        .is_some());
    assert!(first.set_picture(&a, None));
    assert_eq!(first.picture(&a), None);
    first.set_layout(LayoutKind::BasicProcess);
    assert!(!first.can_have_picture(&a) && !first.set_picture(&a, Some(&picture)));
}

#[test]
fn what_is_not_known_stays_in_the_data() {
    let mut diagram = diagram(LayoutKind::BasicProcess);
    let extension = Element::new(Ns::A, "ext").with_attr("uri", "{1}");
    let list = Element::new(Ns::DGM, "extLst").with_child(extension);
    let f = id(&diagram, "F");
    diagram.data.point_mut(&f).unwrap().extensions = Some(list.clone());
    diagram.data.background = Some(
        Element::new(Ns::DGM, "bg").with_child(
            Element::new(Ns::A, "solidFill")
                .with_child(Element::new(Ns::A, "schemeClr").with_attr("val", "accent2")),
        ),
    );
    let background = diagram.data.background.clone();
    diagram.move_up(&f);
    diagram.set_layout(LayoutKind::BasicCycle);
    assert_eq!(diagram.data.point(&f).unwrap().extensions, Some(list));
    assert_eq!(diagram.data.background, background);
    check(&diagram);
}
