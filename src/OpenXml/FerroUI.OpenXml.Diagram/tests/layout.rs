//! The algorithms, the constraints, the rules and the conditions of layout definitions, which are
//! written here in the language of the specification.

mod common;

use common::{bounds, font_size, lay_out, shape_of};
use ferroui_drawingml::properties::Geometry;
use ferroui_openxml_diagram::model::LayoutDefinition;
use ferroui_openxml_diagram::{Diagram, DiagramLayout, LayoutKind, NodePlace, ShapeChange};

/// A diagram with one root layout node, whose elements are without a prefix.
fn diagram(node: &str, texts: &[(usize, &str)]) -> Diagram {
    let text = format!(
        r#"<layoutDef xmlns="http://schemas.openxmlformats.org/drawingml/2006/diagram"
            xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
            uniqueId="urn:example:test">{node}</layoutDef>"#
    );
    let definition = LayoutDefinition::parse(text.as_bytes()).unwrap();
    let mut diagram = Diagram::create(LayoutKind::BasicProcess, texts);
    diagram.set_layout_definition(definition);
    diagram
}

/// A diagram in a frame whose size is in millimetres.
fn laid(node: &str, texts: &[(usize, &str)], width: i64, height: i64) -> DiagramLayout {
    lay_out(&diagram(node, texts), (width * 36_000, height * 36_000))
}

/// The left, top, width and height of the shapes with a name, in millimetres and with one digit.
fn places(layout: &DiagramLayout, name: &str) -> Vec<[f64; 4]> {
    let of_name = layout
        .shapes
        .iter()
        .zip(&layout.sources)
        .filter(|(_, source)| source.name == name);
    let millimetres = |length: f64| (length / 3_600.0).round() / 10.0;
    let place = of_name.map(|(shape, _)| {
        let bounds = bounds(shape);
        [bounds.x, bounds.y, bounds.width, bounds.height].map(millimetres)
    });
    place.collect()
}

/// The texts of the shapes with a name.
fn texts(layout: &DiagramLayout, name: &str) -> Vec<String> {
    let of_name = layout
        .shapes
        .iter()
        .zip(&layout.sources)
        .filter(|(_, source)| source.name == name);
    of_name
        .map(|(shape, _)| {
            shape
                .text
                .as_ref()
                .map_or(String::new(), |text| text.text())
        })
        .collect()
}

const FOUR: [(usize, &str); 4] = [(0, "A"), (0, "B"), (0, "C"), (0, "D")];

/// A box for each node of the first level, without a text algorithm.
const BOXES: &str = r#"<forEach axis="ch" ptType="node"><layoutNode name="box"><alg type="sp"/>
    <shape type="rect" r:blip=""><adjLst/></shape><presOf axis="self"/></layoutNode></forEach>"#;

fn with_boxes(algorithm: &str, constraints: &str) -> String {
    format!(
        r#"<layoutNode name="root">{algorithm}<shape r:blip=""><adjLst/></shape><presOf/>
        <constrLst>{constraints}</constrLst>{BOXES}</layoutNode>"#
    )
}

#[test]
fn composite_places_its_children_by_their_edges_and_centers() {
    let part = |name: &str| {
        format!(
            r#"<layoutNode name="{name}"><alg type="sp"/><shape type="rect" r:blip=""><adjLst/>
            </shape><presOf/></layoutNode>"#
        )
    };
    let node = format!(
        r#"<layoutNode name="root"><alg type="composite"><param type="ar" val="2"/></alg>
        <shape r:blip=""><adjLst/></shape><presOf/><constrLst>
            <constr type="l" for="ch" forName="a"/>
            <constr type="t" for="ch" forName="a"/>
            <constr type="w" for="ch" forName="a" refType="w" fact="0.2"/>
            <constr type="h" for="ch" forName="a" refType="h" fact="0.5"/>
            <constr type="ctrX" for="ch" forName="b" refType="w" fact="0.5"/>
            <constr type="ctrY" for="ch" forName="b" refType="h" fact="0.5"/>
            <constr type="w" for="ch" forName="b" val="20"/>
            <constr type="h" for="ch" forName="b" val="10"/>
            <constr type="r" for="ch" forName="c" refType="w"/>
            <constr type="b" for="ch" forName="c" refType="h"/>
            <constr type="w" for="ch" forName="c" refType="w" refFor="ch" refForName="a"/>
            <constr type="h" for="ch" forName="c" refType="h" refFor="ch" refForName="b"/>
        </constrLst>{}{}{}</layoutNode>"#,
        part("a"),
        part("b"),
        part("c")
    );
    // The place is twice as wide as high, and in the middle of the frame.
    let layout = laid(&node, &[], 100, 100);
    assert_eq!(places(&layout, "a"), [[0.0, 25.0, 20.0, 25.0]]);
    assert_eq!(places(&layout, "b"), [[40.0, 45.0, 20.0, 10.0]]);
    assert_eq!(places(&layout, "c"), [[80.0, 65.0, 20.0, 10.0]]);
}

#[test]
fn linear_puts_its_children_in_a_line_and_makes_them_fit() {
    let in_direction = |direction: &str| {
        let algorithm =
            format!(r#"<alg type="lin"><param type="linDir" val="{direction}"/></alg>"#);
        // Squares, which are at first as long as the line.
        let squares = if matches!(direction, "fromL" | "fromR") {
            r#"<constr type="w" for="ch" forName="box" refType="w"/>
            <constr type="h" for="ch" forName="box" refType="w" refFor="ch" refForName="box"/>"#
        } else {
            r#"<constr type="h" for="ch" forName="box" refType="h"/>
            <constr type="w" for="ch" forName="box" refType="h" refFor="ch" refForName="box"/>"#
        };
        places(
            &laid(&with_boxes(&algorithm, squares), &FOUR, 100, 50),
            "box",
        )
    };
    let across = in_direction("fromL");
    assert_eq!(across[0], [0.0, 12.5, 25.0, 25.0]);
    assert_eq!(across[3], [75.0, 12.5, 25.0, 25.0]);
    let back = in_direction("fromR");
    assert_eq!((back[0], back[3]), (across[3], across[0]));
    let down = in_direction("fromT");
    assert_eq!(down[0], [43.8, 0.0, 12.5, 12.5]);
    assert_eq!(down[3], [43.8, 37.5, 12.5, 12.5]);
    assert_eq!(in_direction("fromB")[0], down[3]);

    // Boxes that are smaller than the frame stand in its middle or at an edge.
    let sizes = r#"<constr type="w" for="ch" forName="box" val="10"/>
        <constr type="h" for="ch" forName="box" val="10"/>"#;
    let aligned = |parameters: &str| {
        let algorithm = format!(r#"<alg type="lin">{parameters}</alg>"#);
        places(&laid(&with_boxes(&algorithm, sizes), &FOUR, 100, 50), "box")[0]
    };
    assert_eq!(aligned(""), [30.0, 20.0, 10.0, 10.0]);
    let parameters = r#"<param type="horzAlign" val="l"/><param type="vertAlign" val="b"/>"#;
    assert_eq!(aligned(parameters), [0.0, 40.0, 10.0, 10.0]);
}

#[test]
fn snake_breaks_the_line_where_the_boxes_become_biggest() {
    let sizes = r#"<constr type="w" for="ch" forName="box" refType="w"/>
        <constr type="h" for="ch" forName="box" refType="w" refFor="ch" refForName="box"
            fact="0.5"/>"#;
    let five = [(0, "A"), (0, "B"), (0, "C"), (0, "D"), (0, "E")];
    let snake = |parameters: &str| {
        let algorithm = format!(r#"<alg type="snake">{parameters}</alg>"#);
        places(&laid(&with_boxes(&algorithm, sizes), &five, 90, 30), "box")
    };
    // Three in the first row and two in the second one, where the boxes fill the frame.
    let left = snake(r#"<param type="off" val="off"/>"#);
    assert_eq!(left[0], [0.0, 0.0, 30.0, 15.0]);
    assert_eq!(left[2], [60.0, 0.0, 30.0, 15.0]);
    assert_eq!(left[3], [0.0, 15.0, 30.0, 15.0]);
    assert_eq!(left[4], [30.0, 15.0, 30.0, 15.0]);
    let middle = snake(r#"<param type="off" val="ctr"/>"#);
    assert_eq!(middle[3], [15.0, 15.0, 30.0, 15.0]);
    let back = snake(r#"<param type="off" val="off"/><param type="contDir" val="revDir"/>"#);
    assert_eq!(
        back[3],
        left[2].map(|value| if value == 0.0 { 15.0 } else { value })
    );
    let corner = snake(r#"<param type="off" val="off"/><param type="grDir" val="bR"/>"#);
    assert_eq!(corner[0], [60.0, 15.0, 30.0, 15.0]);
    let columns = snake(r#"<param type="off" val="off"/><param type="flowDir" val="col"/>"#);
    assert_eq!((columns[0], columns[1]), (left[0], left[3]));
    // A fixed number of boxes in a row.
    let fixed = snake(
        r#"<param type="off" val="off"/><param type="bkpt" val="fixed"/>
        <param type="bkPtFixedVal" val="2"/>"#,
    );
    assert_eq!((fixed[0][1], fixed[1][1]), (fixed[0][1], fixed[0][1]));
    assert!(fixed[2][1] > fixed[0][1] && fixed[4][1] > fixed[2][1]);
}

#[test]
fn cycle_puts_its_children_on_a_circle() {
    let sizes = r#"<constr type="w" for="ch" forName="box" val="10"/>
        <constr type="h" for="ch" forName="box" val="10"/>
        <constr type="sibSp" val="30"/><constr type="diam" val="60"/>"#;
    let centers = |parameters: &str, count: usize| -> Vec<(f64, f64)> {
        let algorithm = format!(r#"<alg type="cycle">{parameters}</alg>"#);
        let layout = laid(&with_boxes(&algorithm, sizes), &FOUR[..count], 100, 100);
        let places = places(&layout, "box");
        // Seen from the first one, without the parts of a millimetre.
        let center = |place: &[f64; 4]| (place[0] + place[2] / 2.0, place[1] + place[3] / 2.0);
        places.iter().map(center).collect()
    };
    let four = centers("", 4);
    let radius = (four[2].1 - four[0].1) / 2.0;
    assert!(radius > 20.0);
    let near = |one: f64, other: f64| (one - other).abs() < 0.2;
    assert!(near(four[0].0, 50.0) && near(four[2].0, 50.0), "{four:?}");
    assert!(
        near(four[1].0, 50.0 + radius) && near(four[3].0, 50.0 - radius),
        "{four:?}"
    );
    assert!(
        near(four[1].1, four[3].1) && near(four[1].1, four[0].1 + radius),
        "{four:?}"
    );
    // The other way around, and from the right side.
    let back = centers(r#"<param type="spanAng" val="-360"/>"#, 4);
    assert!(near(back[1].0, 50.0 - radius), "{back:?}");
    let right = centers(r#"<param type="stAng" val="90"/>"#, 4);
    assert!(
        right[0].0 > right[1].0 && near(right[1].0, right[3].0),
        "{right:?}"
    );
    // An arc ends with the last one.
    let arc = centers(
        r#"<param type="stAng" val="270"/><param type="spanAng" val="180"/>"#,
        3,
    );
    assert!(
        near(arc[0].1, arc[2].1) && arc[1].1 < arc[0].1 && arc[2].0 > arc[0].0,
        "{arc:?}"
    );
    // The first one in the middle.
    let middle = centers(r#"<param type="ctrShpMap" val="fNode"/>"#, 4);
    let (x, y) = middle[1..]
        .iter()
        .fold((0.0, 0.0), |sum, at| (sum.0 + at.0, sum.1 + at.1));
    assert!((x / 3.0 - middle[0].0).abs() < 0.5 && (y / 3.0 - middle[0].1).abs() < 0.5);
}

/// A chart with the nodes of two levels.
fn chart(children: &str) -> String {
    format!(
        r#"<layoutNode name="chart"><alg type="hierChild"/><shape r:blip=""><adjLst/></shape>
        <presOf/><constrLst>
            <constr type="w" for="des" forName="box" val="20"/>
            <constr type="h" for="des" forName="box" val="10"/>
            <constr type="sp" for="des" forName="root" val="10"/>
            <constr type="sibSp" val="4"/>
            <constr type="sibSp" for="des" forName="below" val="4"/>
            <constr type="alignOff" for="des" forName="root" val="0.5"/>
        </constrLst>
        <forEach name="deep" axis="ch" ptType="node"><layoutNode name="root">
            <alg type="hierRoot"/><shape r:blip=""><adjLst/></shape><presOf/>
            <layoutNode name="box"><alg type="tx"/><shape type="rect" r:blip=""><adjLst/></shape>
                <presOf axis="self"/></layoutNode>
            <layoutNode name="below">{children}<shape r:blip=""><adjLst/></shape><presOf/>
                <forEach ref="deep"/></layoutNode>
        </layoutNode></forEach></layoutNode>"#
    )
}

#[test]
fn hierarchies_put_children_under_the_middle_of_their_parents() {
    let nodes = [(0, "A"), (1, "B"), (1, "C"), (1, "D"), (2, "E")];
    let layout = laid(&chart(r#"<alg type="hierChild"/>"#), &nodes, 100, 100);
    let boxes = places(&layout, "box");
    assert_eq!(texts(&layout, "box"), ["A", "B", "C", "D", "E"]);
    let [a, b, c, d, e] = boxes[..] else {
        panic!("{boxes:?}")
    };
    assert_eq!(a, [40.0, 25.0, 20.0, 10.0]);
    assert_eq!(
        (b, c, d),
        (
            [16.0, 45.0, 20.0, 10.0],
            [40.0, 45.0, 20.0, 10.0],
            [64.0, 45.0, 20.0, 10.0]
        )
    );
    assert_eq!(e, [64.0, 65.0, 20.0, 10.0]);
    // Children at the right side of their parent, in a column.
    let hanging = r#"<alg type="hierChild"><param type="linDir" val="fromT"/>
        <param type="chAlign" val="l"/></alg>"#;
    let boxes = places(&laid(&chart(hanging), &nodes[..4], 100, 100), "box");
    assert!(
        boxes[1][0] == boxes[2][0] && boxes[2][0] == boxes[3][0],
        "{boxes:?}"
    );
    assert!(
        boxes[2][1] - boxes[1][1] == 14.0 && boxes[3][1] - boxes[2][1] == 14.0,
        "{boxes:?}"
    );
}

#[test]
fn pyramids_have_equally_high_levels() {
    let level = r#"<forEach axis="ch" ptType="node"><layoutNode name="level">
        <alg type="composite"/><shape type="trapezoid" r:blip=""><adjLst/></shape>
        <presOf axis="self"/></layoutNode></forEach>"#;
    let pyramid = |parameters: &str| {
        let node = format!(
            r#"<layoutNode name="root"><alg type="pyra">{parameters}</alg><shape r:blip="">
            <adjLst/></shape><presOf/>{level}</layoutNode>"#
        );
        places(&laid(&node, &FOUR, 80, 40), "level")
    };
    let up = pyramid(r#"<param type="linDir" val="fromB"/>"#);
    let (least, most) = ([30.0, 0.0, 20.0, 10.0], [0.0, 30.0, 80.0, 10.0]);
    assert!(up.contains(&least) && up.contains(&most), "{up:?}");
    let down = pyramid(r#"<param type="linDir" val="fromT"/>"#);
    assert!(down.contains(&[30.0, 30.0, 20.0, 10.0]) && down.contains(&[0.0, 0.0, 80.0, 10.0]));
}

/// Two boxes with something between them.
fn connected(parameters: &str, constraints: &str) -> DiagramLayout {
    let node = format!(
        r#"<layoutNode name="root"><alg type="lin"/><shape r:blip=""><adjLst/></shape><presOf/>
        <constrLst><constr type="w" for="ch" forName="box" val="20"/>
            <constr type="h" for="ch" forName="box" val="20"/>
            <constr type="w" for="ch" forName="arrow" val="10"/></constrLst>
        <forEach axis="ch" ptType="node"><layoutNode name="box"><alg type="sp"/>
            <shape type="rect" r:blip=""><adjLst/></shape><presOf axis="self"/></layoutNode>
        <forEach axis="followSib" ptType="sibTrans" cnt="1"><layoutNode name="arrow">
            <alg type="conn">{parameters}</alg><shape type="conn" r:blip=""><adjLst/></shape>
            <presOf axis="self"/><constrLst>{constraints}</constrLst></layoutNode></forEach>
        </forEach></layoutNode>"#
    );
    laid(&node, &FOUR[..2], 50, 20)
}

#[test]
fn connectors_go_from_the_edge_of_one_shape_to_the_next() {
    let layout = connected(
        "",
        r#"<constr type="connDist"/><constr type="h" val="6"/>
        <constr type="begPad" refType="connDist" fact="0.1"/>
        <constr type="endPad" refType="connDist" fact="0.3"/>"#,
    );
    assert_eq!(
        places(&layout, "box"),
        [[0.0, 0.0, 20.0, 20.0], [30.0, 0.0, 20.0, 20.0]]
    );
    assert_eq!(places(&layout, "arrow"), [[21.0, 7.0, 6.0, 6.0]]);
    let arrow = layout
        .sources
        .iter()
        .position(|source| source.name == "arrow")
        .unwrap();
    let Some(Geometry::Preset(preset)) = &layout.shapes[arrow].properties.geometry else {
        panic!("an arrow is a preset shape");
    };
    assert_eq!(preset.shape.name(), "rightArrow");

    // A line between two named sites.
    let line = r#"<param type="dim" val="1D"/><param type="begPts" val="tCtr"/>
        <param type="endPts" val="bCtr"/>"#;
    let none = r#"<constr type="begPad"/><constr type="endPad"/>"#;
    let layout = connected(line, none);
    assert_eq!(places(&layout, "arrow"), [[10.0, 0.0, 30.0, 20.0]]);
}

fn text_boxes(rules: &str) -> String {
    format!(
        r#"<layoutNode name="root"><alg type="lin"/><shape r:blip=""><adjLst/></shape><presOf/>
        <constrLst><constr type="w" for="ch" forName="box" refType="w"/>
            <constr type="h" for="ch" forName="box" refType="h"/>
            <constr type="primFontSz" for="ch" forName="box" op="equ" val="40"/></constrLst>
        <forEach axis="ch" ptType="node"><layoutNode name="box"><alg type="tx"/>
            <shape type="rect" r:blip=""><adjLst/></shape><presOf axis="desOrSelf" ptType="node"/>
            <constrLst><constr type="lMarg" val="9"/><constr type="rMarg" val="9"/>
                <constr type="tMarg" val="3"/><constr type="bMarg" val="3"/></constrLst>
            <ruleLst>{rules}</ruleLst></layoutNode></forEach></layoutNode>"#
    )
}

#[test]
fn texts_shrink_until_they_fit_and_stay_equal() {
    let rules = r#"<rule type="primFontSz" val="5" fact="NaN" max="NaN"/>"#;
    let short = laid(&text_boxes(rules), &FOUR[..2], 160, 40);
    assert_eq!(font_size(shape_of(&short, "A")), 40.0);
    let long = "A text with many more words than there is a place for in a box of this size";
    let layout = laid(&text_boxes(rules), &[(0, "A"), (0, long)], 160, 40);
    let size = font_size(shape_of(&layout, long));
    assert!((5.0..40.0).contains(&size), "{size}");
    assert_eq!(font_size(shape_of(&layout, "A")), size);
    // The texts of lower levels are smaller, and are in the same shape.
    let layout = laid(&text_boxes(rules), &[(0, "A"), (1, "B"), (2, "C")], 80, 40);
    let text = shape_of(&layout, "A\nB\nC").text.as_ref().unwrap();
    let size = |line: usize| text.paragraphs[line].runs[0].properties.size.unwrap();
    assert!(size(0) > size(1) && size(1) == size(2));
    assert_eq!(text.paragraphs[2].properties.level, Some(2));
    // The margins are in points.
    assert_eq!(text.properties.left, Some(9 * 12_700));
    assert_eq!(text.properties.top, Some(3 * 12_700));
}

#[test]
fn rules_make_shapes_bigger_when_their_texts_do_not_fit() {
    // The height grows at first to the double one, and then the font becomes smaller.
    let node = r#"<layoutNode name="root"><alg type="lin"><param type="linDir" val="fromT"/></alg>
        <shape r:blip=""><adjLst/></shape><presOf/>
        <constrLst><constr type="w" for="ch" forName="box" refType="w"/>
            <constr type="h" for="ch" forName="box" val="12"/>
            <constr type="primFontSz" for="ch" forName="box" val="30"/></constrLst>
        <forEach axis="ch" ptType="node"><layoutNode name="box"><alg type="tx"/>
            <shape type="rect" r:blip=""><adjLst/></shape><presOf axis="self"/>
            <ruleLst><rule type="h" val="INF" fact="NaN" max="NaN"/></ruleLst>
        </layoutNode></forEach></layoutNode>"#;
    let long = "A text that needs several lines in a box that is not wide";
    let layout = laid(node, &[(0, "A"), (0, long)], 60, 200);
    let boxes = places(&layout, "box");
    assert!(
        boxes[0][3] >= 12.0 && boxes[1][3] > 2.0 * boxes[0][3],
        "{boxes:?}"
    );
    assert_eq!(font_size(shape_of(&layout, long)), 30.0);
}

#[test]
fn constraints_take_their_values_from_other_nodes() {
    let node = |constraints: &str| with_boxes(r#"<alg type="lin"/>"#, constraints);
    let boxes = |constraints: &str| places(&laid(&node(constraints), &FOUR[..2], 100, 50), "box");
    // A factor for a reference, and a value without one.
    let both = boxes(
        r#"<constr type="w" for="ch" forName="box" refType="w" fact="0.3"/>
        <constr type="h" for="ch" ptType="node" val="7"/>"#,
    );
    assert_eq!(both, [[20.0, 21.5, 30.0, 7.0], [50.0, 21.5, 30.0, 7.0]]);
    // Limits.
    let limited = boxes(
        r#"<constr type="w" for="ch" forName="box" refType="w" fact="0.3"/>
        <constr type="w" for="ch" forName="box" op="lte" val="25"/>
        <constr type="h" for="ch" forName="box" val="7"/>
        <constr type="h" for="ch" forName="box" op="gte" refType="w" refFor="ch"
            refForName="box" fact="0.4"/>"#,
    );
    assert_eq!(limited[0][2..], [25.0, 10.0]);
    // A reference can come before the value that it needs.
    let later = boxes(
        r#"<constr type="h" for="ch" forName="box" refType="w" refFor="ch" refForName="box"
            fact="0.5"/>
        <constr type="w" for="ch" forName="box" refType="userA"/>
        <constr type="userA" refType="w" fact="0.2"/>"#,
    );
    assert_eq!(later[0][2..], [20.0, 10.0]);
    // References that go around in a circle end.
    boxes(
        r#"<constr type="w" for="ch" forName="box" refType="h" refFor="ch" refForName="box"
            fact="2"/>
        <constr type="h" for="ch" forName="box" refType="w" refFor="ch" refForName="box"
            fact="2"/>"#,
    );
}

/// What a `forEach` runs over, as the texts of a shape for each point.
fn run_over(attributes: &str) -> Vec<String> {
    let nodes = [
        (0, "A"),
        (1, "B"),
        (1, "C"),
        (2, "D"),
        (1, "E"),
        (0, "F"),
        (0, "G"),
    ];
    let node = format!(
        r#"<layoutNode name="root"><alg type="lin"/><shape r:blip=""><adjLst/></shape><presOf/>
        <forEach axis="ch" ptType="node" cnt="1"><forEach axis="ch" ptType="node" st="2" cnt="1">
        <forEach {attributes}><layoutNode name="box"><alg type="tx"/><shape type="rect" r:blip="">
            <adjLst/></shape><presOf axis="self"/></layoutNode></forEach></forEach></forEach>
        </layoutNode>"#
    );
    texts(&laid(&node, &nodes, 100, 50), "box")
}

#[test]
fn for_each_runs_over_all_axes() {
    // Seen from C, which is the second child of A.
    assert_eq!(run_over(r#"axis="self""#), ["C"]);
    assert_eq!(run_over(r#"axis="ch" ptType="node""#), ["D"]);
    assert_eq!(run_over(r#"axis="par" ptType="node""#), ["A"]);
    assert_eq!(run_over(r#"axis="followSib" ptType="node""#), ["E"]);
    assert_eq!(run_over(r#"axis="precedSib" ptType="node""#), ["B"]);
    assert_eq!(run_over(r#"axis="desOrSelf" ptType="node""#), ["C", "D"]);
    assert_eq!(run_over(r#"axis="ancst" ptType="node""#), ["A"]);
    assert_eq!(run_over(r#"axis="ancstOrSelf" ptType="node""#).len(), 2);
    assert_eq!(run_over(r#"axis="root des" ptType="all node""#).len(), 7);
    assert_eq!(
        run_over(r#"axis="root ch" ptType="all node""#),
        ["A", "F", "G"]
    );
    assert_eq!(
        run_over(r#"axis="root ch" ptType="all node" st="1 2""#),
        ["F", "G"]
    );
    assert_eq!(
        run_over(r#"axis="root ch" ptType="all node" cnt="1 1""#),
        ["A"]
    );
    assert_eq!(
        run_over(r#"axis="root ch" ptType="all node" step="1 2""#),
        ["A", "G"]
    );
    assert_eq!(
        run_over(r#"axis="root ch" ptType="all node" st="1 -1""#),
        ["G"]
    );
    assert_eq!(run_over(r#"axis="none""#), [""; 0]);
}

/// Whether a condition is true for the second node of the first level.
fn holds(condition: &str) -> bool {
    let nodes = [(0, "A"), (0, "B"), (1, "C"), (2, "D"), (1, "E"), (0, "F")];
    let node = format!(
        r#"<layoutNode name="root"><varLst><dir val="rev"/></varLst><alg type="lin"/>
        <shape r:blip=""><adjLst/></shape><presOf/>
        <forEach axis="ch" ptType="node" st="2" cnt="1"><choose name="c">
            <if name="a" {condition}><layoutNode name="yes"><alg type="tx"/>
                <shape type="rect" r:blip=""><adjLst/></shape><presOf axis="self"/></layoutNode></if>
            <else name="b"><layoutNode name="no"><alg type="tx"/>
                <shape type="rect" r:blip=""><adjLst/></shape><presOf axis="self"/></layoutNode>
            </else></choose></forEach></layoutNode>"#
    );
    let layout = laid(&node, &nodes, 100, 50);
    let (yes, no) = (texts(&layout, "yes").len(), texts(&layout, "no").len());
    assert_eq!(yes + no, 1);
    yes == 1
}

#[test]
fn conditions_know_all_functions_and_operators() {
    assert!(holds(
        r#"func="cnt" axis="ch" ptType="node" op="equ" val="2""#
    ));
    assert!(holds(
        r#"func="cnt" axis="des" ptType="node" op="gt" val="2""#
    ));
    assert!(holds(
        r#"func="cnt" axis="ch" ptType="node" op="lte" val="2""#
    ));
    assert!(!holds(
        r#"func="cnt" axis="ch" ptType="node" op="lt" val="2""#
    ));
    assert!(holds(
        r#"func="cnt" axis="ch" ptType="node" op="neq" val="3""#
    ));
    assert!(holds(
        r#"func="pos" axis="self" ptType="node" op="equ" val="2""#
    ));
    assert!(holds(
        r#"func="revPos" axis="self" ptType="node" op="equ" val="2""#
    ));
    assert!(holds(
        r#"func="posEven" axis="self" ptType="node" op="equ" val="1""#
    ));
    assert!(holds(
        r#"func="posOdd" axis="self" ptType="node" op="equ" val="0""#
    ));
    assert!(holds(
        r#"func="depth" axis="self" ptType="node" op="gte" val="1""#
    ));
    assert!(holds(
        r#"func="maxDepth" axis="des" ptType="node" op="gte" val="2""#
    ));
    assert!(holds(r#"func="var" arg="dir" op="equ" val="rev""#));
    assert!(!holds(r#"func="var" arg="dir" op="equ" val="norm""#));
    assert!(holds(r#"func="var" arg="orgChart" op="equ" val="0""#));
}

#[test]
fn what_a_user_changed_of_a_shape_counts() {
    let sizes = r#"<constr type="w" for="ch" forName="box" val="10"/>
        <constr type="h" for="ch" forName="box" val="10"/>"#;
    let algorithm = r#"<alg type="lin"><param type="horzAlign" val="l"/></alg>"#;
    let mut diagram = diagram(&with_boxes(algorithm, sizes), &FOUR[..2]);
    let frame = (100 * 36_000, 50 * 36_000);
    let layout = lay_out(&diagram, frame);
    let first = layout.sources[0].presentation.clone().unwrap();
    let change = ShapeChange {
        scale: (2.0, 1.5),
        offset: (0.0, 1.0),
        ..ShapeChange::default()
    };
    assert!(diagram.change_shape(&first, change));
    let boxes = places(&lay_out(&diagram, frame), "box");
    assert_eq!(boxes[0], [0.0, 32.5, 20.0, 15.0]);
    // The next one moves aside.
    assert_eq!(boxes[1], [20.0, 20.0, 10.0, 10.0]);
}

#[test]
fn shapes_lie_in_their_order() {
    let node = r#"<layoutNode name="root"><alg type="composite"/><shape r:blip=""><adjLst/></shape>
        <presOf/>
        <layoutNode name="a"><alg type="sp"/><shape type="rect" r:blip="" zOrderOff="5"><adjLst/>
            </shape><presOf/></layoutNode>
        <layoutNode name="b"><alg type="sp"/><shape type="rect" r:blip=""><adjLst/></shape><presOf/>
            </layoutNode>
        <layoutNode name="c"><alg type="sp"/><shape type="rect" r:blip="" hideGeom="1"><adjLst/>
            </shape><presOf/></layoutNode>
        <layoutNode name="d"><alg type="sp"/><shape type="ellipse" r:blip="" zOrderOff="-9"
            rot="45"><adjLst/></shape><presOf/></layoutNode></layoutNode>"#;
    let layout = laid(node, &[], 50, 50);
    let names: Vec<&str> = layout.sources.iter().map(|source| &*source.name).collect();
    assert_eq!(names, ["d", "b", "a"]);
    assert_eq!(
        layout.shapes[0].properties.transform.unwrap().rotation,
        45 * 60_000
    );
}

#[test]
fn an_assistant_has_its_own_points() {
    let node = r#"<layoutNode name="root"><alg type="lin"/><shape r:blip=""><adjLst/></shape>
        <presOf/><forEach axis="ch" ptType="node"><forEach axis="ch" ptType="asst">
        <layoutNode name="box"><alg type="tx"/><shape type="rect" r:blip=""><adjLst/></shape>
        <presOf axis="self"/></layoutNode></forEach></forEach></layoutNode>"#;
    let mut diagram = diagram(node, &[(0, "A"), (1, "B")]);
    let a = diagram.outline()[0].id.clone();
    diagram
        .add_node(Some(&a), NodePlace::Assistant, "help")
        .unwrap();
    let layout = lay_out(&diagram, (3_600_000, 1_800_000));
    assert_eq!(texts(&layout, "box"), ["help"]);
}

#[test]
fn a_definition_that_does_not_say_what_it_shows_shows_the_same_as_before() {
    let node = |presentation: &str| {
        format!(
            r#"<layoutNode name="root"><alg type="lin"/><shape r:blip=""><adjLst/></shape><presOf/>
            <forEach axis="ch" ptType="node"><layoutNode name="box"><alg type="tx"/>
            <shape type="rect" r:blip=""><adjLst/></shape>{presentation}</layoutNode></forEach>
            </layoutNode>"#
        )
    };
    let nodes = [(0, "A"), (1, "B"), (0, "C")];
    let show = |presentation: &str| {
        let mut before = diagram(&node(presentation), &nodes);
        before.layout = diagram(&node(""), &nodes).layout;
        texts(&lay_out(&before, (3_600_000, 1_800_000)), "box")
    };
    assert_eq!(show(r#"<presOf axis="self"/>"#), ["A", "C"]);
    assert_eq!(
        show(r#"<presOf axis="desOrSelf" ptType="node"/>"#),
        ["A\nB", "C"]
    );
    assert_eq!(show(r#"<presOf axis="des" ptType="node"/>"#), ["B", ""]);
    assert_eq!(show("<presOf/>"), ["", ""]);
}

#[test]
fn shapes_without_a_label_get_one_for_their_kind() {
    let node = r#"<layoutNode name="root"><alg type="hierChild"/><shape r:blip=""><adjLst/></shape>
        <presOf/><forEach axis="des" ptType="node"><layoutNode name="box"><alg type="tx"/>
            <shape type="rect" r:blip=""><adjLst/></shape><presOf axis="self"/></layoutNode>
        <forEach axis="followSib" ptType="sibTrans" cnt="1"><layoutNode name="sign">
            <alg type="tx"/><shape type="mathPlus" r:blip=""><adjLst/></shape><presOf axis="self"/>
            </layoutNode></forEach></forEach></layoutNode>"#;
    let diagram = diagram(node, &[(0, "A"), (1, "B"), (1, "C"), (0, "D")]);
    let labels = diagram.data.points.iter().filter_map(|point| {
        let label = point.property("presStyleLbl")?;
        let index = point.property("presStyleIdx")?;
        Some(format!(
            "{label} {index}/{}",
            point.property("presStyleCnt")?
        ))
    });
    assert_eq!(
        labels.collect::<Vec<_>>(),
        [
            "node1 0/2",
            "sibTrans2D1 0/2",
            "node2 0/2",
            "sibTrans2D1 1/2",
            "node2 1/2",
            "node1 1/2"
        ]
    );
}
