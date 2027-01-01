//! New diagrams with every layout, style and set of colors of the gallery.

mod common;

use common::{bounds, font_size, lay_out, FRAME};
use ferroui_openxml::schema::validate;
use ferroui_openxml::Element;
use ferroui_openxml_diagram::{
    drawing, ColorsKind, Diagram, DiagramLayout, LayoutCategory, LayoutKind, StyleKind,
};
use std::collections::HashSet;

/// Layouts whose shapes lie over each other by what they are.
const OVERLAPPING: [LayoutKind; 7] = [
    LayoutKind::BasicVenn,
    LayoutKind::LinearVenn,
    LayoutKind::Gear,
    LayoutKind::TitledMatrix,
    // The point of an arrow goes into the next one.
    LayoutKind::BasicChevronProcess,
    LayoutKind::ClosedChevronProcess,
    LayoutKind::VerticalChevronList,
];

/// How many nodes of the first level a layout shows.
fn most(kind: LayoutKind) -> usize {
    use LayoutKind as K;
    match kind {
        K::TableList | K::BasicRadial | K::DivergingRadial | K::TitledMatrix => 1,
        K::LabeledHierarchy => 1,
        K::Balance => 2,
        K::Gear => 3,
        K::BasicMatrix | K::GridMatrix => 4,
        K::UpwardArrow | K::BasicTarget | K::TargetList | K::StaggeredProcess => 5,
        _ => usize::MAX,
    }
}

/// What is wrong with a layout: shapes with texts that lie over each other, or outside of the frame.
fn faults(layout: &DiagramLayout, overlaps: bool) -> Vec<String> {
    let mut faults = Vec::new();
    let texts: Vec<_> = layout
        .shapes
        .iter()
        .zip(&layout.sources)
        .filter(|(shape, source)| {
            let text = shape.text.as_ref().is_some_and(|text| !text.is_empty());
            text && source.has_text
        })
        .map(|(shape, source)| (bounds(shape), source))
        .collect();
    for (at, (place, source)) in texts.iter().enumerate() {
        let edge = 30_000.0;
        let is_inside = place.x >= -edge
            && place.y >= -edge
            && place.right() <= FRAME.0 as f64 + edge
            && place.bottom() <= FRAME.1 as f64 + edge;
        if !is_inside {
            faults.push(format!("{} is outside: {place:?}", source.name));
        }
        for (other, beside) in &texts[at + 1..] {
            let wide = place.right().min(other.right()) - place.x.max(other.x);
            let high = place.bottom().min(other.bottom()) - place.y.max(other.y);
            // Outlines can lie on each other.
            let is_over = wide > 20_000.0 && high > 20_000.0;
            if is_over && !overlaps && source.point != beside.point {
                let names = (&source.name, &beside.name);
                faults.push(format!(
                    "{names:?} lie over each other: {place:?} {other:?}"
                ));
            }
        }
    }
    faults
}

const WORDS: [&str; 9] = [
    "Plan", "Research", "Build", "Test it", "Sell", "Repair", "Learn", "Again", "End",
];

#[test]
fn each_layout_shows_all_nodes_without_overlaps() {
    let mut all = Vec::new();
    for &kind in LayoutKind::ALL {
        for count in [1, 2, 3, 4, 5, 6, 9] {
            let texts: Vec<(usize, &str)> = WORDS[..count.min(most(kind))]
                .iter()
                .map(|word| (0, *word))
                .collect();
            let mut diagram = Diagram::create(kind, &texts);
            for is_reversed in [false, true] {
                if is_reversed && !diagram.set_reversed(true) {
                    continue;
                }
                let name = format!("{kind:?} with {count} nodes, reversed: {is_reversed}");
                let layout = lay_out(&diagram, FRAME);
                let found = faults(&layout, OVERLAPPING.contains(&kind));
                all.extend(
                    found
                        .into_iter()
                        .take(1)
                        .map(|fault| format!("{name}: {fault}")),
                );
                let shown: HashSet<String> = layout
                    .shapes
                    .iter()
                    .filter_map(|shape| Some(shape.text.as_ref()?.text()))
                    .collect();
                for (_, text) in &texts {
                    if !shown.contains(*text) {
                        all.push(format!("{name}: {text} is not shown"));
                    }
                }
            }
        }
    }
    assert!(all.is_empty(), "{all:#?}");
}

#[test]
fn each_layout_shows_nodes_under_nodes() {
    let texts = [
        (0, "Plan"),
        (1, "Research"),
        (1, "Budget"),
        (2, "Money"),
        (0, "Build"),
        (1, "Design"),
        (0, "Sell"),
        (1, "Shops"),
        (1, "Internet"),
        (1, "Markets"),
    ];
    let mut all = Vec::new();
    for &kind in LayoutKind::ALL {
        let count = match most(kind) {
            1 => 4,
            2 => 6,
            _ => texts.len(),
        };
        let mut diagram = Diagram::create(kind, &texts[..count]);
        for is_reversed in [false, true] {
            if is_reversed && !diagram.set_reversed(true) {
                continue;
            }
            let name = format!("{kind:?}, reversed: {is_reversed}");
            let layout = lay_out(&diagram, FRAME);
            let found = faults(&layout, OVERLAPPING.contains(&kind));
            all.extend(
                found
                    .into_iter()
                    .take(1)
                    .map(|fault| format!("{name}: {fault}")),
            );
            let shown: Vec<String> = layout
                .shapes
                .iter()
                .filter_map(|shape| Some(shape.text.as_ref()?.text()))
                .collect();
            for (_, text) in &texts[..count] {
                let is_shown = shown.iter().any(|shown| shown.contains(text));
                if !is_shown {
                    all.push(format!("{name}: {text} is not shown"));
                }
            }
        }
    }
    assert!(all.is_empty(), "{all:#?}");
}

fn is_valid(name: &str, element: &Element) {
    let issues = validate(element, 5);
    assert!(issues.is_empty(), "{name}: {issues:?}");
}

#[test]
fn the_parts_follow_the_schema() {
    let texts = [(0, "One"), (1, "Two"), (1, ""), (0, "Three")];
    for &kind in LayoutKind::ALL {
        let diagram = Diagram::create(kind, &texts);
        let name = format!("{kind:?}");
        is_valid(&name, &diagram.data.write());
        is_valid(&name, diagram.layout.element());
        let layout = lay_out(&diagram, FRAME);
        is_valid(&name, &drawing::write(&layout.shapes));
    }
    for &kind in StyleKind::ALL {
        is_valid(kind.name(), kind.definition().element());
    }
    for kind in ColorsKind::all() {
        is_valid(&kind.name(), kind.definition().element());
    }
}

#[test]
fn identifiers_are_those_of_office() {
    assert_eq!(
        LayoutKind::BasicProcess.id(),
        "urn:microsoft.com/office/officeart/2005/8/layout/process1"
    );
    for &kind in LayoutKind::ALL {
        assert_eq!(LayoutKind::from_id(&kind.id()), Some(kind));
        // The files of the first versions have a number behind it.
        assert_eq!(LayoutKind::from_id(&format!("{}#2", kind.id())), Some(kind));
        assert_eq!(kind.definition().id(), kind.id());
        assert!(!kind.name().is_empty());
    }
    for &kind in StyleKind::ALL {
        assert_eq!(StyleKind::from_id(&kind.id()), Some(kind));
        assert_eq!(kind.definition().id(), kind.id());
    }
    for kind in ColorsKind::all() {
        assert_eq!(ColorsKind::from_id(&kind.id()), Some(kind));
        assert_eq!(kind.definition().id(), kind.id());
    }
    assert_eq!(LayoutKind::from_id("urn:example"), None);
    assert_eq!(ColorsKind::all().count(), 38);
    for category in LayoutCategory::ALL {
        let count = LayoutKind::ALL
            .iter()
            .filter(|kind| kind.categories().contains(&category));
        assert!(count.count() >= 3, "{category:?}");
    }
}

/// Everything about the looks of the shapes of a diagram.
fn look(diagram: &Diagram) -> String {
    let shapes = lay_out(diagram, FRAME).shapes;
    let looks = shapes
        .iter()
        .map(|shape| format!("{:?} {:?}", shape.properties, shape.style));
    looks.collect()
}

#[test]
fn each_style_and_color_changes_the_shapes() {
    let texts = [(0, "One"), (0, "Two"), (0, "Three")];
    let mut diagram = Diagram::create(LayoutKind::BasicProcess, &texts);
    let mut looks: Vec<(String, String)> = Vec::new();
    for colors in ColorsKind::all() {
        diagram.set_colors(colors);
        looks.push((colors.name(), look(&diagram)));
    }
    diagram.set_colors(ColorsKind::DEFAULT);
    // The first style is that of the diagrams before.
    for &style in &StyleKind::ALL[1..] {
        diagram.set_style(style);
        looks.push((style.name().to_owned(), look(&diagram)));
    }
    for (index, (name, look)) in looks.iter().enumerate() {
        let same = looks[..index].iter().find(|(_, other)| other == look);
        assert!(same.is_none(), "{name} looks like {}", same.unwrap().0);
    }
}

#[test]
fn texts_of_one_kind_are_equally_big() {
    let texts = [
        (0, "A"),
        (0, "A much longer text for the second of the nodes"),
        (0, "B"),
    ];
    let mut all = Vec::new();
    for &kind in LayoutKind::ALL {
        if most(kind) < texts.len() {
            continue;
        }
        let layout = lay_out(&Diagram::create(kind, &texts), FRAME);
        let sizes: Vec<f64> = layout
            .shapes
            .iter()
            .filter(|shape| shape.text.as_ref().is_some_and(|text| !text.is_empty()))
            .map(font_size)
            .collect();
        assert!(sizes.len() >= 3, "{kind:?}");
        if sizes[0] < 5.0 || sizes.iter().any(|size| *size != sizes[0]) {
            all.push(format!("{kind:?}: {sizes:?}"));
        }
    }
    assert!(all.is_empty(), "{all:#?}");
}

#[test]
fn the_block_list_has_the_places_that_word_gives_it() {
    let texts = ["A", "B", "C", "D", "E"].map(|text| (0, text));
    let layout = lay_out(&Diagram::create(LayoutKind::BasicBlockList, &texts), FRAME);
    let places: Vec<[i64; 4]> = layout
        .shapes
        .iter()
        .map(|shape| shape.properties.transform.unwrap().bounds)
        .map(|place| [place.x, place.y, place.width, place.height])
        .collect();
    let (width, height) = (1_714_500, 1_028_700);
    assert_eq!(
        places,
        [
            [0, 485_775, width, height],
            [1_885_950, 485_775, width, height],
            [3_771_900, 485_775, width, height],
            [942_975, 1_685_925, width, height],
            [2_828_925, 1_685_925, width, height],
        ]
    );
}
