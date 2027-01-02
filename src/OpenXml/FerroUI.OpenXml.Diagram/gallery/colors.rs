//! The color definitions of the gallery, made from a few roles for each of them.

use super::{definition_root, ColorsKind};
use crate::model::ColorsDefinition;
use ferroui_openxml::{Element, Ns};

/// What the shapes of a definition are colored with. A color is a name of the theme with changes in
/// percent, such as `accent1/tint40`. Several colors with a space between them go over the shapes
/// of a label as `method` says.
struct Roles {
    method: &'static str,
    /// The first shape of a hierarchy, and the assistants below it.
    first: String,
    /// The shapes of the nodes.
    nodes: String,
    /// The deeper shapes of a hierarchy, each level with its own color.
    levels: [String; 3],
    /// Shapes that others show through.
    clear: String,
    /// Shapes for pictures.
    pictures: String,
    /// The arrows and the lines between the nodes.
    between: String,
    /// The lines from a level of a hierarchy to the next one.
    lines: [String; 4],
    /// The outlines of the boxes with a light fill.
    boxes: String,
    /// What is as light as the paper but colored: the boxes that follow a node.
    follows: String,
    /// The color for everything behind the nodes.
    base: &'static str,
    /// The outline of the nodes and the color of the texts in them, or none for that of the style.
    edge: &'static str,
    text: &'static str,
}

/// Adds changes to each of some colors.
fn changed(colors: &str, change: &str) -> String {
    colors
        .split(' ')
        .map(|color| format!("{color}/{change}"))
        .collect::<Vec<_>>()
        .join(" ")
}

impl Roles {
    /// One color for everything.
    fn filled(base: &'static str) -> Self {
        let one = || base.to_owned();
        let with = |change| changed(base, change);
        Self {
            method: "repeat",
            first: one(),
            nodes: one(),
            levels: [one(), one(), one()],
            clear: with("alpha50"),
            pictures: with("tint50"),
            between: with("tint60"),
            lines: [
                with("shade60"),
                with("shade60"),
                with("shade80"),
                with("shade80"),
            ],
            boxes: one(),
            follows: with("alpha90/tint40"),
            base,
            edge: "lt1",
            text: "",
        }
    }

    /// Outlines in one color.
    fn outlined(base: &'static str) -> Self {
        let dark = || changed(base, "shade80");
        Self {
            first: "lt1".to_owned(),
            nodes: "lt1".to_owned(),
            levels: ["lt1", "lt1", "lt1"].map(str::to_owned),
            clear: "lt1/alpha50".to_owned(),
            lines: [dark(), dark(), dark(), dark()],
            boxes: dark(),
            edge: base,
            text: "dk1",
            ..Self::filled(base)
        }
    }

    /// From a darker to a lighter form of one color, and back again for `cycle`.
    fn graded(base: &'static str, method: &'static str, from: &str, to: &str) -> Self {
        let with = |change| changed(base, change);
        let both = format!("{} {}", with(from), with(to));
        Self {
            method,
            first: with("shade80"),
            nodes: both.clone(),
            levels: [with("tint99"), with("tint80"), with("tint70")],
            clear: changed(&both, "alpha50"),
            pictures: format!("{} {}", with("tint50"), with("tint20")),
            between: format!("{} {}", with("shade90"), with("tint70")),
            lines: [
                with("shade80"),
                with("tint99"),
                with("tint80"),
                with("tint70"),
            ],
            boxes: both,
            ..Self::filled(base)
        }
    }

    /// One color that can be seen through more and more.
    fn transparent(base: &'static str) -> Self {
        let with = |change| changed(base, change);
        let both = format!("{} {}", with("alpha90"), with("alpha50"));
        Self {
            first: with("alpha80"),
            nodes: both.clone(),
            levels: [with("alpha70"), with("alpha50"), with("alpha30")],
            clear: format!("{} {}", with("shade80/alpha50"), with("alpha80")),
            lines: [
                with("shade80"),
                with("tint90"),
                with("tint70"),
                with("tint50"),
            ],
            boxes: both,
            ..Self::graded(base, "span", "shade80", "tint70")
        }
    }

    /// Several accents.
    fn colorful(
        method: &'static str,
        first: &'static str,
        nodes: &'static str,
        levels: [&'static str; 3],
    ) -> Self {
        let base = nodes.split(' ').next().unwrap_or(nodes);
        Self {
            method,
            first: first.to_owned(),
            nodes: nodes.to_owned(),
            levels: levels.map(str::to_owned),
            clear: changed(nodes, "alpha50"),
            pictures: changed(nodes, "tint50"),
            between: nodes.to_owned(),
            lines: [first, levels[0], levels[1], levels[2]].map(str::to_owned),
            boxes: nodes.to_owned(),
            follows: changed(nodes, "tint40/alpha90"),
            ..Self::filled(base)
        }
    }
}

const ACCENTS: [&str; 6] = [
    "accent1", "accent2", "accent3", "accent4", "accent5", "accent6",
];

fn roles(kind: ColorsKind) -> Roles {
    let (group, variant) = kind.parts();
    match (group, variant) {
        (0, 1) => Roles::outlined("dk1"),
        (0, 2) => Roles::outlined("dk2"),
        (0, _) => Roles::filled("dk2"),
        (7, 1) => Roles::colorful(
            "repeat",
            "accent1",
            "accent2 accent3 accent4 accent5 accent6",
            ["accent2", "accent3", "accent4"],
        ),
        (7, 2) => Roles::colorful(
            "span",
            "accent1",
            "accent2 accent3",
            ["accent3", "accent4", "accent5"],
        ),
        (7, 3) => Roles::colorful(
            "span",
            "accent2",
            "accent3 accent4",
            ["accent4", "accent5", "accent6"],
        ),
        (7, 4) => Roles::colorful(
            "span",
            "accent3",
            "accent4 accent5",
            ["accent5", "accent6", "accent1"],
        ),
        (7, _) => Roles::colorful(
            "span",
            "accent4",
            "accent5 accent6",
            ["accent6", "accent1", "accent2"],
        ),
        (group, variant) => {
            let base = ACCENTS[usize::from(group.clamp(1, 6) - 1)];
            match variant {
                1 => Roles::outlined(base),
                2 => Roles::filled(base),
                3 => Roles::graded(base, "span", "shade80", "tint70"),
                4 => Roles::graded(base, "cycle", "shade50", "tint55"),
                _ => Roles::transparent(base),
            }
        }
    }
}

/// `dgm:fillClrLst` or another list from colors in the notation of [`Roles`].
fn list(name: &str, method: &str, colors: &str) -> Element {
    let mut list = Element::new(Ns::DGM, name);
    if colors.is_empty() {
        return list;
    }
    // Methods say how several colors are used; a single one is for all shapes.
    let method = if colors.contains(' ') {
        method
    } else {
        "repeat"
    };
    list.set_attr(Ns::NONE, "meth", method);
    for color in colors.split(' ') {
        let mut parts = color.split('/');
        let name = parts.next().unwrap_or_default();
        let mut color = Element::new(Ns::A, "schemeClr").with_attr("val", name);
        for change in parts {
            let digits = change
                .find(|letter: char| letter.is_ascii_digit())
                .unwrap_or(change.len());
            let (name, percent) = change.split_at(digits);
            color.push(Element::new(Ns::A, name).with_attr("val", format!("{percent}000")));
        }
        list.push(color);
    }
    list
}

/// Makes the definition for a kind.
pub(super) fn colors(kind: ColorsKind) -> Option<ColorsDefinition> {
    let roles = roles(kind);
    let mut root = definition_root("colorsDef", &kind.id(), kind.category(), kind.priority());
    let mut add = |names: &str, fill: &str, line: &str, text: &str| {
        for name in names.split(' ') {
            root.push(
                Element::new(Ns::DGM, "styleLbl")
                    .with_attr("name", name)
                    .with_child(list("fillClrLst", roles.method, fill))
                    .with_child(list("linClrLst", roles.method, line))
                    .with_child(Element::new(Ns::DGM, "effectClrLst"))
                    .with_child(Element::new(Ns::DGM, "txLinClrLst"))
                    .with_child(list("txFillClrLst", roles.method, text))
                    .with_child(Element::new(Ns::DGM, "txEffectClrLst")),
            );
        }
    };
    let (edge, text, base) = (roles.edge, roles.text, roles.base);
    let with = |change| changed(base, change);
    let is_outline = !text.is_empty();
    let outline = |colors: &String| {
        if is_outline {
            edge.to_owned()
        } else {
            colors.clone()
        }
    };
    add("node0 asst0", &roles.first, edge, text);
    add("node1 lnNode1", &roles.nodes, edge, text);
    add("alignNode1", &roles.nodes, &outline(&roles.nodes), text);
    add("vennNode1", &roles.clear, edge, text);
    add("node2 asst1 asst2", &roles.levels[0], edge, text);
    add("node3 asst3", &roles.levels[1], edge, text);
    add("node4 asst4", &roles.levels[2], edge, text);
    add(
        "fgImgPlace1 alignImgPlace1 bgImgPlace1",
        &roles.pictures,
        edge,
        "lt1",
    );
    let on_lines = if is_outline { "dk1" } else { "" };
    add(
        "sibTrans2D1 fgSibTrans2D1 bgSibTrans2D1",
        &roles.between,
        &roles.between,
        on_lines,
    );
    add("sibTrans1D1", &roles.between, &roles.boxes, "tx1");
    add("callout", base, &with("tint50"), "tx1");
    for (index, line) in roles.lines.iter().enumerate() {
        let fill = if index == 0 {
            &roles.first
        } else {
            &roles.levels[index - 1]
        };
        let text = if is_outline { "dk1" } else { "lt1" };
        add(&format!("parChTrans2D{}", index + 1), fill, line, text);
        add(&format!("parChTrans1D{}", index + 1), line, line, "tx1");
    }
    add(
        "fgAcc1 conFgAcc1 alignAcc1 bgAcc1",
        "lt1/alpha90",
        &roles.boxes,
        "dk1",
    );
    add("trAlignAcc1", "lt1/alpha40", base, "dk1");
    add(
        "solidFgAcc1 solidAlignAcc1 solidBgAcc1",
        "lt1",
        &roles.boxes,
        "dk1",
    );
    let following = "fgAccFollowNode1 alignAccFollowNode1 bgAccFollowNode1";
    add(following, &roles.follows, &roles.follows, "dk1");
    add("fgAcc0", "lt1/alpha90", &outline(&roles.first), "dk1");
    add("fgAcc2", "lt1/alpha90", &outline(&roles.levels[0]), "dk1");
    add("fgAcc3", "lt1/alpha90", &outline(&roles.levels[1]), "dk1");
    add("fgAcc4", "lt1/alpha90", &outline(&roles.levels[2]), "dk1");
    add("bgShp", &with("tint40"), base, "dk1");
    add("dkBgShp", &with("shade80"), base, "lt1");
    add("trBgShp", &with("tint50/alpha40"), base, "lt1");
    add("fgShp", &with("tint60"), edge, "dk1");
    add("revTx", "lt1/alpha0", "dk1/alpha0", "tx1");
    ColorsDefinition::read(root).ok()
}
