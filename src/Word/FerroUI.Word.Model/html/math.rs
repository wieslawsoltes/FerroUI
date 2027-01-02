//! Equations: MathML, which browsers show, and Office Math as Word writes it into its pages.

use super::tree::{Element as Tag, Kind, NodeId, Tree};
use super::write::escape;
use ferroui_openxml::xml::Node;
use ferroui_openxml::{Element, Ns};

/// Elements that are deeper in each other are left out.
const MAX_DEPTH: usize = 60;

/// The names of Office Math with capitals in them. Those of pages are in small letters.
const NAMES: [&str; 68] = [
    "accPr",
    "alnScr",
    "argPr",
    "argSz",
    "barPr",
    "baseJc",
    "begChr",
    "borderBox",
    "borderBoxPr",
    "boxPr",
    "cGp",
    "cGpRule",
    "cSp",
    "ctrlPr",
    "degHide",
    "dPr",
    "endChr",
    "eqArr",
    "eqArrPr",
    "fName",
    "fPr",
    "funcPr",
    "groupChr",
    "groupChrPr",
    "hideBot",
    "hideLeft",
    "hideRight",
    "hideTop",
    "limLoc",
    "limLow",
    "limLowPr",
    "limUpp",
    "limUppPr",
    "maxDist",
    "mcJc",
    "mcPr",
    "mPr",
    "naryPr",
    "noBreak",
    "objDist",
    "oMath",
    "oMathPara",
    "oMathParaPr",
    "opEmu",
    "phantPr",
    "plcHide",
    "radPr",
    "rPr",
    "rSp",
    "rSpRule",
    "sepChr",
    "sPre",
    "sPrePr",
    "sSub",
    "sSubPr",
    "sSubSup",
    "sSubSupPr",
    "sSup",
    "sSupPr",
    "strikeBLTR",
    "strikeH",
    "strikeTLBR",
    "strikeV",
    "subHide",
    "supHide",
    "vertJc",
    "zeroAsc",
    "zeroDesc",
];

/// The signs of sums, products and integrals.
const LARGE: &str = "∑∏∐∫∬∭⨌∮∯∰∱∲∳⋀⋁⋂⋃⨀⨁⨂⨄⨆";

fn math(name: &str) -> Element {
    Element::new(Ns::M, name)
}

fn with_value(name: &str, value: &str) -> Element {
    let mut element = math(name);
    element.set_attr(Ns::M, "val", value);
    element
}

fn part(name: &str, children: Vec<Element>) -> Element {
    math(name).with_children(children)
}

/// The Office Math of an element of Word's pages.
pub(super) fn from_office(tree: &Tree<'_>, node: NodeId) -> Option<Element> {
    let mut made = office_elements(tree, node, 0);
    let has_text = |element: &Element| !element.text().is_empty();
    made.pop().filter(has_text)
}

fn office_elements(tree: &Tree<'_>, node: NodeId, depth: usize) -> Vec<Element> {
    let Some(element) = tree.element(node) else {
        return Vec::new();
    };
    if depth > MAX_DEPTH * 4 {
        return Vec::new();
    }
    let inner = |depth: usize| {
        tree.children(node)
            .flat_map(|child| office_elements(tree, child, depth))
            .collect::<Vec<Element>>()
    };
    let Some(name) = element.name.strip_prefix("m:") else {
        // The looks of the text are around it.
        return inner(depth + 1);
    };
    let name = NAMES
        .iter()
        .find(|known| known.eq_ignore_ascii_case(name))
        .copied()
        .unwrap_or(name);
    if !name.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
        return Vec::new();
    }
    let mut made = math(name);
    for (key, value) in &element.attributes {
        if let Some(key) = key.strip_prefix("m:") {
            if key.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
                made.set_attr(Ns::M, key, &**value);
            }
        }
    }
    made = made.with_children(inner(depth + 1));
    if name == "r" {
        let mut text = String::new();
        for child in tree.children(node) {
            let is_props = tree
                .element(child)
                .is_some_and(|element| &*element.name == "m:rpr");
            if !is_props {
                text.push_str(&text_in(tree, child));
            }
        }
        let text = text.replace(['\n', '\r'], " ");
        made.children.retain(|child| match child {
            Node::Element(child) => &*child.local == "rPr",
            Node::Text(_) => false,
        });
        add_text(&mut made, &text);
    }
    vec![made]
}

fn text_in(tree: &Tree<'_>, node: NodeId) -> String {
    match &tree.nodes[node as usize].kind {
        Kind::Text(text) => text.to_string(),
        Kind::Element(_) => tree.text_of(node),
    }
}

/// Puts the font of equations and the text into a run.
fn add_text(run: &mut Element, text: &str) {
    let mut font = Element::new(Ns::W, "rFonts");
    font.set_attr(Ns::W, "ascii", "Cambria Math");
    font.set_attr(Ns::W, "hAnsi", "Cambria Math");
    run.push(Element::new(Ns::W, "rPr").with_child(font));
    let mut own = math("t").with_text(text);
    if text.starts_with(' ') || text.ends_with(' ') {
        own.set_attr(Ns::XML, "space", "preserve");
    }
    run.push(own);
}

/// The Office Math of a `math` element.
pub(super) fn from_mathml(tree: &Tree<'_>, node: NodeId) -> Option<Element> {
    let children = MathReader { tree }.children(node, 0);
    if children.is_empty() {
        return None;
    }
    let equation = part("oMath", children);
    let is_display = tree
        .element(node)
        .is_some_and(|element| element.attr("display") == Some("block"));
    Some(if is_display {
        math("oMathPara").with_child(equation)
    } else {
        equation
    })
}

struct MathReader<'t> {
    tree: &'t Tree<'t>,
}

/// What an argument of an element becomes: it can be a sign only.
enum Base {
    Sign(char),
    Other,
}

impl MathReader<'_> {
    fn tags(&self, node: NodeId) -> Vec<(NodeId, &Tag<'_>)> {
        self.tree
            .children(node)
            .filter_map(|child| Some((child, self.tree.element(child)?)))
            .collect()
    }

    fn text(&self, node: NodeId) -> String {
        let text = self.tree.text_of(node);
        text.split_ascii_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// The elements in a row.
    fn children(&self, node: NodeId, depth: usize) -> Vec<Element> {
        let tags = self.tags(node);
        self.row(&tags, depth)
    }

    fn row(&self, tags: &[(NodeId, &Tag<'_>)], depth: usize) -> Vec<Element> {
        if depth > MAX_DEPTH {
            return Vec::new();
        }
        if let Some(made) = self.fenced(tags, depth) {
            return vec![made];
        }
        let mut made = Vec::new();
        let mut index = 0;
        while let Some((node, tag)) = tags.get(index) {
            index += 1;
            let is_large = match &*tag.name {
                "munder" | "mover" | "munderover" | "msub" | "msup" | "msubsup" | "mo" => {
                    self.large_sign(*node, tag)
                }
                _ => None,
            };
            if let Some(sign) = is_large {
                // What is summed up goes on to the next sign of the row.
                let end = tags[index..]
                    .iter()
                    .position(|(node, tag)| {
                        &*tag.name == "mo"
                            && matches!(
                                &*self.text(*node),
                                "=" | "+"
                                    | "-"
                                    | "−"
                                    | ","
                                    | "<"
                                    | ">"
                                    | "≤"
                                    | "≥"
                                    | "≈"
                                    | "≠"
                                    | "→"
                                    | ";"
                            )
                    })
                    .map_or(tags.len(), |end| index + end);
                let body = self.row(&tags[index..end], depth + 1);
                index = end;
                made.push(self.large(*node, tag, sign, body, depth));
                continue;
            }
            made.extend(self.element(*node, tag, depth));
        }
        join_runs(made)
    }

    /// The elements of an argument.
    fn argument(&self, name: &str, node: Option<&(NodeId, &Tag<'_>)>, depth: usize) -> Element {
        let children = node.map_or_else(Vec::new, |node| {
            self.row(std::slice::from_ref(node), depth + 1)
        });
        part(name, children)
    }

    /// Brackets that grow with what is between them.
    fn fenced(&self, tags: &[(NodeId, &Tag<'_>)], depth: usize) -> Option<Element> {
        let [(first, open), inner @ .., (last, close)] = tags else {
            return None;
        };
        if &*open.name != "mo" || &*close.name != "mo" {
            return None;
        }
        let sign = |node: NodeId, among: &str| {
            let text = self.text(node);
            let mut chars = text.chars();
            let first = chars.next()?;
            (chars.next().is_none() && among.contains(first)).then_some(first)
        };
        let (open, close) = (sign(*first, "([{|‖⟨⌊⌈")?, sign(*last, ")]}|‖⟩⌋⌉")?);
        // Another pair is in the row: these do not belong together.
        let others = inner
            .iter()
            .filter(|(_, tag)| &*tag.name == "mo")
            .any(|(node, _)| sign(*node, "([{|‖⟨⌊⌈)]}⟩⌋⌉").is_some());
        if others {
            return None;
        }
        let body = self.row(inner, depth + 1);
        Some(brackets(
            &open.to_string(),
            &close.to_string(),
            "|",
            vec![body],
        ))
    }

    fn sign_of(&self, node: NodeId, tag: &Tag<'_>) -> Base {
        let text = self.text(node);
        let mut chars = text.chars();
        match (&*tag.name, chars.next(), chars.next()) {
            ("mo" | "mi" | "mtext", Some(sign), None) => Base::Sign(sign),
            ("mrow" | "mstyle" | "mpadded", Some(sign), None) => Base::Sign(sign),
            _ => Base::Other,
        }
    }

    fn large_sign(&self, node: NodeId, tag: &Tag<'_>) -> Option<char> {
        let base = if &*tag.name == "mo" {
            self.sign_of(node, tag)
        } else {
            let first = self.tags(node).into_iter().next()?;
            self.sign_of(first.0, first.1)
        };
        match base {
            Base::Sign(sign) if LARGE.contains(sign) => Some(sign),
            _ => None,
        }
    }

    fn large(
        &self,
        node: NodeId,
        tag: &Tag<'_>,
        sign: char,
        body: Vec<Element>,
        depth: usize,
    ) -> Element {
        let arguments = if &*tag.name == "mo" {
            Vec::new()
        } else {
            self.tags(node)
        };
        let (below, above) = match &*tag.name {
            "munder" | "msub" => (arguments.get(1), None),
            "mover" | "msup" => (None, arguments.get(1)),
            _ => (arguments.get(1), arguments.get(2)),
        };
        let mut props = math("naryPr").with_child(with_value("chr", &sign.to_string()));
        let is_beside = tag.name.starts_with("ms");
        props.push(with_value(
            "limLoc",
            if is_beside { "subSup" } else { "undOvr" },
        ));
        for (name, argument) in [("subHide", below), ("supHide", above)] {
            if argument.is_none() {
                props.push(with_value(name, "1"));
            }
        }
        math("nary").with_children([
            props,
            self.argument("sub", below, depth),
            self.argument("sup", above, depth),
            part("e", body),
        ])
    }

    fn element(&self, node: NodeId, tag: &Tag<'_>, depth: usize) -> Vec<Element> {
        let arguments = self.tags(node);
        let get = |index: usize, name: &str| self.argument(name, arguments.get(index), depth);
        let first = || {
            arguments
                .first()
                .map(|(node, tag)| self.sign_of(*node, tag))
        };
        let second = || arguments.get(1).map(|(node, tag)| self.sign_of(*node, tag));
        let made = match &*tag.name {
            "mi" | "mn" | "mo" | "mtext" | "ms" => return self.run(node, tag),
            "mspace" => return Vec::new(),
            "mfrac" => {
                let is_flat = tag.attr("linethickness").is_some_and(|width| {
                    width.trim().starts_with('0') && !width.contains(['1', '2', '3', '4', '5'])
                });
                let mut made = math("f");
                if is_flat {
                    made.push(math("fPr").with_child(with_value("type", "noBar")));
                } else if tag.attr("bevelled") == Some("true") {
                    made.push(math("fPr").with_child(with_value("type", "skw")));
                }
                made.with_children([get(0, "num"), get(1, "den")])
            }
            "msqrt" => math("rad").with_children([
                math("radPr").with_child(with_value("degHide", "1")),
                math("deg"),
                part("e", self.children(node, depth + 1)),
            ]),
            "mroot" => math("rad").with_children([get(1, "deg"), get(0, "e")]),
            "msup" => math("sSup").with_children([get(0, "e"), get(1, "sup")]),
            "msub" => math("sSub").with_children([get(0, "e"), get(1, "sub")]),
            "msubsup" => math("sSubSup").with_children([get(0, "e"), get(1, "sub"), get(2, "sup")]),
            "mover" => match second() {
                Some(Base::Sign('¯' | '‾' | '_' | '―' | '\u{305}')) => {
                    line_at("top").with_child(get(0, "e"))
                }
                Some(Base::Sign(sign @ ('⏞' | '⏜' | '⎴'))) => {
                    around(sign, "top", "bot").with_child(get(0, "e"))
                }
                Some(Base::Sign(sign))
                    if tag.attr("accent") != Some("false") && !sign.is_alphanumeric() =>
                {
                    math("acc").with_children([
                        math("accPr").with_child(with_value("chr", combining(sign))),
                        get(0, "e"),
                    ])
                }
                _ => math("limUpp").with_children([get(0, "e"), get(1, "lim")]),
            },
            "munder" => match second() {
                Some(Base::Sign('_' | '¯' | '‾' | '―')) => {
                    line_at("bot").with_child(get(0, "e"))
                }
                Some(Base::Sign(sign @ ('⏟' | '⏝' | '⎵'))) => {
                    around(sign, "bot", "top").with_child(get(0, "e"))
                }
                _ => math("limLow").with_children([get(0, "e"), get(1, "lim")]),
            },
            "munderover" => {
                let inner = math("limLow").with_children([get(0, "e"), get(1, "lim")]);
                math("limUpp").with_children([part("e", vec![inner]), get(2, "lim")])
            }
            "mmultiscripts" => {
                let split = arguments
                    .iter()
                    .position(|(_, tag)| &*tag.name == "mprescripts")
                    .unwrap_or(arguments.len());
                let base = if split > 1 {
                    math("sSubSup").with_children([get(0, "e"), get(1, "sub"), get(2, "sup")])
                } else {
                    return match arguments.get(split + 1) {
                        None => self.row(&arguments[..arguments.len().min(1)], depth + 1),
                        Some(_) => vec![math("sPre").with_children([
                            get(split + 1, "sub"),
                            get(split + 2, "sup"),
                            get(0, "e"),
                        ])],
                    };
                };
                if split < arguments.len() {
                    math("sPre").with_children([
                        get(split + 1, "sub"),
                        get(split + 2, "sup"),
                        part("e", vec![base]),
                    ])
                } else {
                    base
                }
            }
            "mfenced" => {
                let open = tag.attr("open").unwrap_or("(").trim();
                let close = tag.attr("close").unwrap_or(")").trim();
                let between = tag.attr("separators").unwrap_or(",").trim();
                let parts = arguments
                    .iter()
                    .map(|one| self.row(std::slice::from_ref(one), depth + 1))
                    .collect();
                let between = between.chars().next().map_or(String::new(), String::from);
                brackets(open, close, &between, parts)
            }
            "mtable" => {
                let rows: Vec<Vec<Element>> = arguments
                    .iter()
                    .filter(|(_, tag)| matches!(&*tag.name, "mtr" | "mlabeledtr"))
                    .map(|(row, _)| {
                        self.tags(*row)
                            .iter()
                            .filter(|(_, tag)| &*tag.name == "mtd")
                            .map(|(cell, _)| part("e", self.children(*cell, depth + 1)))
                            .collect()
                    })
                    .collect();
                let columns = rows.iter().map(Vec::len).max().unwrap_or(0).min(64);
                let align = tag.attr("columnalign").unwrap_or("center");
                let align = align.split_ascii_whitespace().next().unwrap_or("center");
                let align = match align {
                    "left" | "right" => align,
                    _ => "center",
                };
                let column = math("mcPr").with_children([
                    with_value("count", &columns.max(1).to_string()),
                    with_value("mcJc", align),
                ]);
                let columns_of = math("mcs").with_child(math("mc").with_child(column));
                let mut made = math("m").with_child(math("mPr").with_child(columns_of));
                for mut row in rows {
                    row.truncate(columns);
                    row.resize_with(columns, || math("e"));
                    made.push(part("mr", row));
                }
                made
            }
            "menclose" => {
                let notation = tag.attr("notation").unwrap_or("");
                if notation.contains("box") || notation.contains("actuarial") {
                    math("borderBox").with_child(part("e", self.children(node, depth + 1)))
                } else if notation.contains("radical") {
                    return self.element_as_root(node, depth);
                } else {
                    return self.children(node, depth + 1);
                }
            }
            "mphantom" => math("phant").with_children([
                math("phantPr").with_child(with_value("show", "0")),
                part("e", self.children(node, depth + 1)),
            ]),
            "semantics" => {
                return self.row(&arguments[..arguments.len().min(1)], depth + 1);
            }
            "annotation" | "annotation-xml" | "mprescripts" | "none" | "maligngroup"
            | "malignmark" => return Vec::new(),
            _ => {
                let _ = first;
                return self.children(node, depth + 1);
            }
        };
        vec![made]
    }

    fn element_as_root(&self, node: NodeId, depth: usize) -> Vec<Element> {
        vec![math("rad").with_children([
            math("radPr").with_child(with_value("degHide", "1")),
            math("deg"),
            part("e", self.children(node, depth + 1)),
        ])]
    }

    fn run(&self, node: NodeId, tag: &Tag<'_>) -> Vec<Element> {
        let text = self.text(node);
        // The signs that only programs see.
        let text: String = text
            .chars()
            .filter(|char| !matches!(char, '\u{2061}'..='\u{2064}'))
            .collect();
        if text.is_empty() {
            return Vec::new();
        }
        let mut run = math("r");
        let variant = tag.attr("mathvariant").unwrap_or("");
        let style = match (&*tag.name, variant) {
            ("mtext" | "ms", _) => {
                let mut props = math("rPr");
                props.push(math("nor"));
                run.push(props);
                add_text(&mut run, &text);
                return vec![run];
            }
            (_, "normal") => Some("p"),
            (_, "bold") => Some("b"),
            (_, "bold-italic") => Some("bi"),
            (_, "italic") => None,
            // Names with several letters are upright.
            ("mi", _) if text.chars().count() > 1 => Some("p"),
            _ => None,
        };
        let script = match variant {
            "double-struck" | "fraktur" | "script" | "sans-serif" | "monospace" => Some(variant),
            _ => None,
        };
        let mut props = math("rPr");
        if let Some(script) = script {
            props.push(with_value("scr", script));
        }
        if let Some(style) = style {
            props.push(with_value("sty", style));
        }
        if !props.children.is_empty() {
            run.push(props);
        }
        add_text(&mut run, &text);
        vec![run]
    }
}

fn line_at(place: &str) -> Element {
    math("bar").with_child(math("barPr").with_child(with_value("pos", place)))
}

fn around(sign: char, place: &str, other: &str) -> Element {
    math("groupChr").with_child(math("groupChrPr").with_children([
        with_value("chr", &sign.to_string()),
        with_value("pos", place),
        with_value("vertJc", other),
    ]))
}

fn brackets(open: &str, close: &str, between: &str, parts: Vec<Vec<Element>>) -> Element {
    let mut props = math("dPr");
    for (name, sign, usual) in [
        ("begChr", open, "("),
        ("sepChr", between, "|"),
        ("endChr", close, ")"),
    ] {
        if sign != usual && (name != "sepChr" || parts.len() > 1) {
            props.push(with_value(name, sign));
        }
    }
    let mut made = math("d");
    made.push(props);
    let parts = if parts.is_empty() {
        vec![Vec::new()]
    } else {
        parts
    };
    made.with_children(parts.into_iter().map(|inner| part("e", inner)))
}

/// Accents are signs that combine with others.
fn combining(sign: char) -> &'static str {
    match sign {
        '^' | 'ˆ' | '\u{302}' => "\u{302}",
        '~' | '˜' | '\u{303}' => "\u{303}",
        '→' | '⃗' | '⟶' => "\u{20D7}",
        '←' | '\u{20D6}' => "\u{20D6}",
        '↔' | '\u{20E1}' => "\u{20E1}",
        '˙' | '.' | '⋅' | '·' | '\u{307}' => "\u{307}",
        '¨' | '\u{308}' => "\u{308}",
        '…' | '⃛' => "\u{20DB}",
        'ˇ' | '\u{30C}' => "\u{30C}",
        '˘' | '\u{306}' => "\u{306}",
        '´' | '\u{301}' => "\u{301}",
        '`' | '\u{300}' => "\u{300}",
        _ => "\u{302}",
    }
}

/// Runs of the same kind side by side are one.
fn join_runs(elements: Vec<Element>) -> Vec<Element> {
    let mut out: Vec<Element> = Vec::with_capacity(elements.len());
    for element in elements {
        if &*element.local == "r" {
            if let Some(last) = out.last_mut().filter(|last| &*last.local == "r") {
                let props = |run: &Element| run.child(Ns::M, "rPr").cloned();
                if props(last) == props(&element) {
                    let text = last.text() + &element.text();
                    let props = props(last);
                    *last = math("r").with_children(props);
                    add_text(last, &text);
                    continue;
                }
            }
        }
        out.push(element);
    }
    out
}

/// Writes an equation as Word does in its pages.
pub(super) fn to_office(element: &Element, out: &mut String) {
    office_element(element, out, 0);
}

fn office_element(element: &Element, out: &mut String, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    if element.ns != Ns::M {
        // Changes and the like: only what is in them.
        if !matches!(&*element.local, "rPr" | "del" | "moveFrom") {
            for child in element.elements() {
                office_element(child, out, depth + 1);
            }
        }
        return;
    }
    if &*element.local == "t" {
        escape(&element.text(), out);
        return;
    }
    if &*element.local == "ctrlPr" {
        return;
    }
    out.push_str("<m:");
    out.push_str(&element.local);
    for attribute in &element.attributes {
        if attribute.ns == Ns::M {
            out.push_str(" m:");
            out.push_str(&attribute.local);
            out.push_str("=\"");
            escape(&attribute.value, out);
            out.push('"');
        }
    }
    if element.children.is_empty() {
        out.push_str("/>");
        return;
    }
    out.push('>');
    for child in element.elements() {
        office_element(child, out, depth + 1);
    }
    out.push_str("</m:");
    out.push_str(&element.local);
    out.push('>');
}

/// Writes an equation as MathML.
pub(super) fn to_mathml(element: &Element, out: &mut String) {
    let is_display = &*element.local == "oMathPara";
    out.push_str("<math xmlns=\"http://www.w3.org/1998/Math/MathML\"");
    out.push_str(if is_display {
        " display=\"block\">"
    } else {
        ">"
    });
    row(element, out, 0);
    out.push_str("</math>");
}

fn value<'e>(element: &'e Element, props: &str, name: &str) -> Option<&'e str> {
    let found = element.child(Ns::M, props)?.child(Ns::M, name)?;
    Some(found.attr("val").unwrap_or("1"))
}

fn is_on(element: &Element, props: &str, name: &str) -> bool {
    matches!(value(element, props, name), Some("1" | "on" | "true"))
}

/// All that is in an element, in one row.
fn row(element: &Element, out: &mut String, depth: usize) {
    out.push_str("<mrow>");
    for child in element.elements() {
        mathml(child, out, depth + 1);
    }
    out.push_str("</mrow>");
}

fn sign(text: &str, out: &mut String) {
    out.push_str("<mo>");
    escape(text, out);
    out.push_str("</mo>");
}

fn mathml(element: &Element, out: &mut String, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    let argument = |name: &str, out: &mut String| match element.child(Ns::M, name) {
        Some(argument) => row(argument, out, depth),
        None => out.push_str("<mrow></mrow>"),
    };
    let wrap = |tag: &str, arguments: &[&str], out: &mut String| {
        out.push('<');
        out.push_str(tag);
        out.push('>');
        for name in arguments {
            argument(name, out);
        }
        out.push_str("</");
        out.push_str(tag);
        out.push('>');
    };
    if element.ns != Ns::M {
        if !matches!(&*element.local, "rPr" | "del" | "moveFrom") {
            for child in element.elements() {
                mathml(child, out, depth + 1);
            }
        }
        return;
    }
    match &*element.local {
        name if name.ends_with("Pr") => {}
        "r" => run(element, out),
        "f" => match value(element, "fPr", "type") {
            Some("lin") => {
                argument("num", out);
                sign("/", out);
                argument("den", out);
            }
            kind => {
                out.push_str(match kind {
                    Some("noBar") => "<mfrac linethickness=\"0\">",
                    Some("skw") => "<mfrac bevelled=\"true\">",
                    _ => "<mfrac>",
                });
                argument("num", out);
                argument("den", out);
                out.push_str("</mfrac>");
            }
        },
        "rad" => {
            let has_degree = element
                .child(Ns::M, "deg")
                .is_some_and(|degree| !degree.text().is_empty());
            if has_degree && !is_on(element, "radPr", "degHide") {
                wrap("mroot", &["e", "deg"], out);
            } else {
                wrap("msqrt", &["e"], out);
            }
        }
        "sSup" => wrap("msup", &["e", "sup"], out),
        "sSub" => wrap("msub", &["e", "sub"], out),
        "sSubSup" => wrap("msubsup", &["e", "sub", "sup"], out),
        "sPre" => {
            out.push_str("<mmultiscripts>");
            argument("e", out);
            out.push_str("<mprescripts/>");
            argument("sub", out);
            argument("sup", out);
            out.push_str("</mmultiscripts>");
        }
        "nary" => {
            let chr = value(element, "naryPr", "chr").unwrap_or("∫");
            let is_beside = match value(element, "naryPr", "limLoc") {
                Some(place) => place == "subSup",
                None => chr == "∫",
            };
            let below = !is_on(element, "naryPr", "subHide");
            let above = !is_on(element, "naryPr", "supHide");
            let tag = match (is_beside, below, above) {
                (_, false, false) => "",
                (true, true, true) => "msubsup",
                (true, true, false) => "msub",
                (true, false, true) => "msup",
                (false, true, true) => "munderover",
                (false, true, false) => "munder",
                (false, false, true) => "mover",
            };
            if !tag.is_empty() {
                out.push_str(&format!("<{tag}>"));
            }
            sign(chr, out);
            if below {
                argument("sub", out);
            }
            if above {
                argument("sup", out);
            }
            if !tag.is_empty() {
                out.push_str(&format!("</{tag}>"));
            }
            argument("e", out);
        }
        "d" => {
            let open = value(element, "dPr", "begChr").unwrap_or("(");
            let between = value(element, "dPr", "sepChr").unwrap_or("|");
            let close = value(element, "dPr", "endChr").unwrap_or(")");
            out.push_str("<mrow>");
            if !open.is_empty() {
                sign(open, out);
            }
            let parts = element.elements().filter(|child| child.is(Ns::M, "e"));
            for (index, inner) in parts.enumerate() {
                if index > 0 && !between.is_empty() {
                    sign(between, out);
                }
                row(inner, out, depth);
            }
            if !close.is_empty() {
                sign(close, out);
            }
            out.push_str("</mrow>");
        }
        "m" => {
            out.push_str("<mtable>");
            for line in element.elements().filter(|child| child.is(Ns::M, "mr")) {
                out.push_str("<mtr>");
                for cell in line.elements().filter(|child| child.is(Ns::M, "e")) {
                    out.push_str("<mtd>");
                    row(cell, out, depth);
                    out.push_str("</mtd>");
                }
                out.push_str("</mtr>");
            }
            out.push_str("</mtable>");
        }
        "eqArr" => {
            out.push_str("<mtable columnalign=\"left\">");
            for line in element.elements().filter(|child| child.is(Ns::M, "e")) {
                out.push_str("<mtr><mtd>");
                row(line, out, depth);
                out.push_str("</mtd></mtr>");
            }
            out.push_str("</mtable>");
        }
        "acc" => {
            out.push_str("<mover accent=\"true\">");
            argument("e", out);
            sign(
                accent(value(element, "accPr", "chr").unwrap_or("\u{302}")),
                out,
            );
            out.push_str("</mover>");
        }
        "bar" => {
            let is_top = value(element, "barPr", "pos") == Some("top");
            let tag = if is_top { "mover" } else { "munder" };
            out.push_str(&format!("<{tag}>"));
            argument("e", out);
            sign(if is_top { "¯" } else { "_" }, out);
            out.push_str(&format!("</{tag}>"));
        }
        "groupChr" => {
            let chr = value(element, "groupChrPr", "chr").unwrap_or("⏟");
            let is_top = value(element, "groupChrPr", "pos") == Some("top");
            let tag = if is_top { "mover" } else { "munder" };
            out.push_str(&format!("<{tag}>"));
            argument("e", out);
            sign(chr, out);
            out.push_str(&format!("</{tag}>"));
        }
        "limLow" => wrap("munder", &["e", "lim"], out),
        "limUpp" => {
            out.push_str("<mover accent=\"false\">");
            argument("e", out);
            argument("lim", out);
            out.push_str("</mover>");
        }
        "func" => {
            argument("fName", out);
            sign("\u{2061}", out);
            argument("e", out);
        }
        "borderBox" => {
            out.push_str("<menclose notation=\"box\">");
            argument("e", out);
            out.push_str("</menclose>");
        }
        "phant" if value(element, "phantPr", "show") == Some("0") => {
            wrap("mphantom", &["e"], out);
        }
        "oMath" => row(element, out, depth),
        _ => {
            for child in element.elements() {
                mathml(child, out, depth + 1);
            }
        }
    }
}

fn accent(sign: &str) -> &str {
    match sign {
        "\u{302}" => "^",
        "\u{303}" => "~",
        "\u{20D7}" => "→",
        "\u{20D6}" => "←",
        "\u{20E1}" => "↔",
        "\u{307}" => "˙",
        "\u{308}" => "¨",
        "\u{20DB}" => "⃛",
        "\u{30C}" => "ˇ",
        "\u{306}" => "˘",
        "\u{301}" => "´",
        "\u{300}" => "`",
        sign => sign,
    }
}

/// Text of an equation: numbers, names and signs are different elements.
fn run(element: &Element, out: &mut String) {
    let text: String = element
        .elements()
        .filter(|child| child.is(Ns::M, "t"))
        .map(Element::text)
        .collect();
    if element
        .child(Ns::M, "rPr")
        .is_some_and(|props| props.child(Ns::M, "nor").is_some())
    {
        out.push_str("<mtext>");
        escape(&text, out);
        out.push_str("</mtext>");
        return;
    }
    let style = value(element, "rPr", "sty").unwrap_or("i");
    let variant = match value(element, "rPr", "scr").unwrap_or("roman") {
        "roman" => match style {
            "p" => "normal",
            "b" => "bold",
            "bi" => "bold-italic",
            _ => "",
        },
        script => script,
    };
    let open = |tag: &str, out: &mut String| {
        out.push('<');
        out.push_str(tag);
        if !variant.is_empty() {
            out.push_str(" mathvariant=\"");
            escape(variant, out);
            out.push('"');
        }
        out.push('>');
    };
    let chars: Vec<char> = text.chars().collect();
    let mut at = 0;
    while at < chars.len() {
        let char = chars[at];
        let start = at;
        at += 1;
        let tag = if char.is_numeric() {
            let is_part = |at: usize| {
                chars.get(at).is_some_and(|char| {
                    char.is_numeric()
                        || matches!(char, '.' | ',')
                            && chars.get(at + 1).is_some_and(|next| next.is_numeric())
                })
            };
            while is_part(at) {
                at += 1;
            }
            "mn"
        } else if char.is_alphabetic() {
            // Upright letters are the name of a function.
            while style == "p" && chars.get(at).is_some_and(|char| char.is_alphabetic()) {
                at += 1;
            }
            "mi"
        } else if char.is_whitespace() {
            out.push_str("<mspace width=\"0.25em\"/>");
            continue;
        } else {
            "mo"
        };
        if tag == "mo" {
            out.push_str("<mo>");
        } else {
            open(tag, out);
        }
        let word: String = chars[start..at].iter().collect();
        escape(&word, out);
        out.push_str("</");
        out.push_str(tag);
        out.push('>');
    }
}
