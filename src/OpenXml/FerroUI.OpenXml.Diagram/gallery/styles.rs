//! The style definitions of the gallery: which line, fill and effect of the theme each label has,
//! and how thick and shiny its shapes are.

use super::{definition_root, StyleKind};
use crate::model::StyleDefinition;
use ferroui_openxml::{Element, Ns};

/// A bevel: its width and height in EMU, and its form.
type Bevel = (u32, u32, &'static str);

/// What a shape is made of. Without it a shape is flat.
#[derive(Clone, Copy, Default)]
struct Solid {
    material: &'static str,
    bevel: Option<Bevel>,
    depth: u32,
}

const FLAT: Solid = Solid {
    material: "",
    bevel: None,
    depth: 0,
};

/// The numbers of the line, the fill and the effect in the theme, and the solid.
type Look = (u8, u8, u8, Solid);

struct Looks {
    nodes: Look,
    /// Nodes in a row, whose outline is on that of others.
    aligned: Look,
    clear: Look,
    pictures: Look,
    /// Arrows between the nodes.
    between: Look,
    /// The boxes with a light fill.
    boxes: Look,
    /// What is behind the nodes.
    back: Look,
    /// The line of connectors, and how far the back is behind the page.
    line: u8,
    back_distance: i32,
    /// The color of the texts in the nodes.
    text: &'static str,
    camera: &'static str,
    light: &'static str,
}

const fn solid(material: &'static str, bevel: Bevel, depth: u32) -> Solid {
    Solid {
        material,
        bevel: Some(bevel),
        depth,
    }
}

/// A solid look whose arrows and boxes are thinner than its nodes.
fn solid_looks(fill: u8, nodes: Solid, boxes: Solid, camera: &'static str) -> Looks {
    Looks {
        nodes: (0, fill, 2, nodes),
        aligned: (1, fill, 2, nodes),
        clear: (0, fill, 2, nodes),
        pictures: (0, 1, 0, boxes),
        between: (0, 1, 2, boxes),
        boxes: (1, 1, 2, boxes),
        back: (0, 1, 0, Solid { depth: 0, ..boxes }),
        line: 2,
        back_distance: -152_400,
        text: "lt1",
        camera,
        light: "threePt",
    }
}

fn looks(kind: StyleKind) -> Looks {
    let front = "orthographicFront";
    let simple = Looks {
        nodes: (2, 1, 0, FLAT),
        aligned: (2, 1, 0, FLAT),
        clear: (2, 1, 0, FLAT),
        pictures: (2, 1, 0, FLAT),
        between: (0, 1, 0, FLAT),
        boxes: (2, 1, 0, FLAT),
        back: (0, 1, 0, FLAT),
        line: 2,
        back_distance: 0,
        text: "lt1",
        camera: front,
        light: "threePt",
    };
    match kind {
        StyleKind::Simple => simple,
        StyleKind::WhiteOutline => Looks {
            nodes: (3, 1, 1, FLAT),
            aligned: (2, 1, 1, FLAT),
            clear: (3, 1, 0, FLAT),
            pictures: (3, 1, 1, FLAT),
            between: (0, 1, 1, FLAT),
            ..simple
        },
        StyleKind::Subtle => {
            let edge = solid("dkEdge", (8_200, 38_100, "circle"), 0);
            Looks {
                nodes: (0, 2, 1, edge),
                aligned: (1, 2, 1, FLAT),
                clear: (0, 2, 0, edge),
                pictures: (1, 1, 1, FLAT),
                between: (0, 2, 1, FLAT),
                boxes: (1, 1, 0, FLAT),
                back: (0, 1, 1, FLAT),
                text: "dk1",
                light: "flat",
                ..simple
            }
        }
        StyleKind::Moderate => Looks {
            nodes: (0, 3, 2, FLAT),
            aligned: (1, 3, 2, FLAT),
            clear: (0, 3, 0, FLAT),
            pictures: (0, 1, 2, FLAT),
            between: (0, 3, 2, FLAT),
            boxes: (1, 1, 0, FLAT),
            back: (0, 1, 2, FLAT),
            line: 1,
            ..simple
        },
        StyleKind::Intense => Looks {
            nodes: (0, 3, 3, FLAT),
            aligned: (1, 3, 3, FLAT),
            clear: (0, 3, 3, FLAT),
            pictures: (0, 1, 3, FLAT),
            between: (0, 3, 3, FLAT),
            boxes: (1, 1, 2, FLAT),
            back: (0, 1, 2, FLAT),
            ..simple
        },
        StyleKind::Polished => solid_looks(
            3,
            solid("plastic", (120_900, 88_900, "circle"), 0),
            solid("plastic", (63_500, 31_750, "circle"), 0),
            front,
        ),
        StyleKind::Inset => solid_looks(
            3,
            solid("plastic", (127_000, 25_400, "relaxedInset"), 0),
            solid("matte", (50_800, 19_050, "relaxedInset"), 63_500),
            front,
        ),
        StyleKind::Cartoon => Looks {
            light: "contrasting",
            ..solid_looks(
                2,
                solid("softEdge", (127_000, 63_500, "convex"), 0),
                solid("softEdge", (50_800, 25_400, "convex"), 0),
                front,
            )
        },
        StyleKind::Powder => Looks {
            light: "soft",
            ..solid_looks(
                1,
                solid("powder", (152_400, 50_800, "softRound"), 0),
                solid("powder", (63_500, 25_400, "softRound"), 0),
                front,
            )
        },
        StyleKind::BrickScene => solid_looks(
            1,
            solid("matte", (63_500, 63_500, "artDeco"), 381_000),
            solid("matte", (25_400, 25_400, "artDeco"), 127_000),
            "isometricOffAxis2Left",
        ),
        StyleKind::FlatScene => solid_looks(
            1,
            Solid {
                material: "flat",
                bevel: None,
                depth: 0,
            },
            Solid {
                material: "flat",
                bevel: None,
                depth: 0,
            },
            "perspectiveRelaxedModerately",
        ),
        StyleKind::MetallicScene => solid_looks(
            3,
            solid("metal", (88_900, 88_900, "circle"), 76_200),
            solid("metal", (38_100, 38_100, "circle"), 38_100),
            "perspectiveLeft",
        ),
        StyleKind::SunsetScene => Looks {
            light: "sunset",
            ..solid_looks(
                2,
                solid("warmMatte", (101_600, 50_800, "slope"), 101_600),
                solid("warmMatte", (50_800, 25_400, "slope"), 50_800),
                "perspectiveContrastingRightFacing",
            )
        },
        StyleKind::BirdsEyeScene => Looks {
            light: "soft",
            ..solid_looks(
                1,
                solid("matte", (165_100, 76_200, "coolSlant"), 152_400),
                solid("matte", (63_500, 38_100, "coolSlant"), 50_800),
                "perspectiveRelaxed",
            )
        },
    }
}

fn scene(camera: &str, light: &str) -> Element {
    let camera = Element::new(Ns::A, "camera").with_attr("prst", camera);
    let light = Element::new(Ns::A, "lightRig")
        .with_attr("rig", light)
        .with_attr("dir", "t");
    Element::new(Ns::DGM, "scene3d")
        .with_child(camera)
        .with_child(light)
}

fn shape(solid: Solid, distance: i32) -> Element {
    let mut shape = Element::new(Ns::DGM, "sp3d");
    if distance != 0 {
        shape.set_attr(Ns::NONE, "z", distance.to_string());
    }
    if solid.depth != 0 {
        shape.set_attr(Ns::NONE, "extrusionH", solid.depth.to_string());
    }
    if !solid.material.is_empty() {
        shape.set_attr(Ns::NONE, "prstMaterial", solid.material);
    }
    if let Some((width, height, form)) = solid.bevel {
        shape.push(
            Element::new(Ns::A, "bevelT")
                .with_attr("w", width.to_string())
                .with_attr("h", height.to_string())
                .with_attr("prst", form),
        );
    }
    shape
}

/// Makes the definition for a kind.
pub(super) fn style(kind: StyleKind) -> Option<StyleDefinition> {
    let looks = looks(kind);
    let mut root = definition_root("styleDef", &kind.id(), kind.category(), kind.priority());
    root.push(scene(looks.camera, looks.light));
    let mut add = |names: &str, look: Look, distance: i32, text: &str| {
        for name in names.split(' ') {
            // The colors come from the color definition.
            let none = || {
                let color = Element::new(Ns::A, "scrgbClr");
                color
                    .with_attr("r", "0")
                    .with_attr("g", "0")
                    .with_attr("b", "0")
            };
            let reference = |name: &str, index: u8| {
                let reference = Element::new(Ns::A, name).with_attr("idx", index.to_string());
                reference.with_child(none())
            };
            let mut font = Element::new(Ns::A, "fontRef").with_attr("idx", "minor");
            if !text.is_empty() {
                font.push(Element::new(Ns::A, "schemeClr").with_attr("val", text));
            }
            let style = Element::new(Ns::DGM, "style")
                .with_child(reference("lnRef", look.0))
                .with_child(reference("fillRef", look.1))
                .with_child(reference("effectRef", look.2))
                .with_child(font);
            root.push(
                Element::new(Ns::DGM, "styleLbl")
                    .with_attr("name", name)
                    .with_child(scene("orthographicFront", looks.light))
                    .with_child(shape(look.3, distance))
                    .with_child(Element::new(Ns::DGM, "txPr"))
                    .with_child(style),
            );
        }
    };
    let (text, back) = (looks.text, looks.back_distance);
    add(
        "node0 lnNode1 node1 node2 node3 node4 asst0 asst1 asst2 asst3 asst4",
        looks.nodes,
        0,
        text,
    );
    add("alignNode1", looks.aligned, 0, text);
    add("vennNode1", looks.clear, 0, "tx1");
    add("fgImgPlace1", looks.pictures, -back, "");
    add("alignImgPlace1", looks.pictures, 0, "");
    add("bgImgPlace1", looks.pictures, back, "");
    add("fgSibTrans2D1", looks.between, -back, text);
    add("sibTrans2D1", looks.between, back / 2, text);
    add("bgSibTrans2D1", looks.between, back, text);
    add(
        "parChTrans2D1 parChTrans2D2 parChTrans2D3 parChTrans2D4",
        looks.nodes,
        0,
        text,
    );
    add("sibTrans1D1", (1, 0, 0, FLAT), back / 4, "");
    let lines = "parChTrans1D1 parChTrans1D2 parChTrans1D3 parChTrans1D4";
    add(lines, (looks.line, 0, 0, FLAT), back / 4, "");
    add("callout", (2, 1, 0, FLAT), -back, "");
    add(
        "fgAcc1 conFgAcc1 solidFgAcc1 fgAccFollowNode1 fgAcc0",
        looks.boxes,
        -back,
        "",
    );
    add("fgAcc2 fgAcc3 fgAcc4", looks.boxes, -back, "");
    add(
        "alignAcc1 solidAlignAcc1 alignAccFollowNode1",
        looks.boxes,
        0,
        "",
    );
    add("trAlignAcc1", (1, 1, 0, FLAT), 0, "");
    add("bgAcc1 solidBgAcc1 bgAccFollowNode1", looks.boxes, back, "");
    add("bgShp dkBgShp", looks.back, back, "");
    add("trBgShp", (0, 1, 0, FLAT), back, "");
    add("fgShp", looks.pictures, -back, "");
    add("revTx", (0, 0, 0, FLAT), 0, "");
    StyleDefinition::read(root).ok()
}
