//! Equations. Their groups have the names of the elements of Office Math behind an `m`.

use ferroui_openxml::xml::Node;
use ferroui_openxml::{Element, Ns};

/// Equations with more elements in each other are cut off: others walk through them by calling
/// themselves.
pub(super) const MAX_DEPTH: usize = 60;

/// The values of the kind of letters, by their numbers.
const SCRIPTS: [&str; 6] = [
    "roman",
    "script",
    "fraktur",
    "double-struck",
    "sans-serif",
    "monospace",
];
const STYLES: [&str; 4] = ["p", "b", "i", "bi"];

/// The element a word starts; nothing where it is no word of equations.
pub(super) fn element_of(word: &str) -> Option<&str> {
    let name = match word {
        "moMath" | "moMathPara" | "moMathParaPr" => word.strip_prefix('m'),
        // These would stand for other words of RTF.
        "mmath" | "mmathPict" | "mmathPr" | "mac" => None,
        _ => word.strip_prefix('m').filter(|rest| !rest.is_empty()),
    };
    let first = name?.chars().next()?;
    first.is_ascii_lowercase().then_some(name?)
}

/// Equations while they are read.
#[derive(Debug, Default)]
pub(super) struct MathReader {
    open: Vec<Element>,
}

impl MathReader {
    pub(super) fn depth(&self) -> usize {
        self.open.len()
    }

    pub(super) fn start(&mut self, name: &str) {
        self.open.push(Element::new(Ns::M, name));
    }

    /// The words that are properties of a run.
    pub(super) fn word(&mut self, word: &str, value: Option<i32>) -> bool {
        let Some(run) = self.open.last_mut().filter(|own| &*own.local == "r") else {
            return false;
        };
        let value = |names: &[&str]| {
            let index = usize::try_from(value.unwrap_or(0)).ok()?;
            names.get(index).map(|name| (*name).to_owned())
        };
        let (name, value) = match word {
            "mscr" => ("scr", value(&SCRIPTS)),
            "msty" => ("sty", value(&STYLES)),
            "mnor" => ("nor", None),
            "mlit" => ("lit", None),
            _ => return false,
        };
        let usual = matches!(
            (name, value.as_deref()),
            ("scr", None | Some("roman")) | ("sty", None | Some("i"))
        );
        if !usual {
            let props = match run.child_mut(Ns::M, "rPr") {
                Some(props) => props,
                None => {
                    run.children
                        .insert(0, Node::Element(Element::new(Ns::M, "rPr")));
                    return self.word_again(name, value);
                }
            };
            add_value(props, name, value);
        }
        true
    }

    fn word_again(&mut self, name: &str, value: Option<String>) -> bool {
        if let Some(props) = self
            .open
            .last_mut()
            .and_then(|run| run.child_mut(Ns::M, "rPr"))
        {
            add_value(props, name, value);
        }
        true
    }

    pub(super) fn text(&mut self, text: &str) {
        if let Some(last) = self.open.last_mut() {
            last.children.push(Node::Text(text.into()));
        }
    }

    /// Ends an element, and returns it where it is in no other.
    pub(super) fn end(&mut self) -> Option<Element> {
        let mut element = self.open.pop()?;
        let text: String = element
            .children
            .iter()
            .filter_map(|node| match node {
                Node::Text(text) => Some(text.as_str()),
                Node::Element(_) => None,
            })
            .collect();
        element
            .children
            .retain(|node| matches!(node, Node::Element(_)));
        let in_props = self
            .open
            .last()
            .is_some_and(|parent| parent.local.ends_with("Pr"));
        if &*element.local == "r" {
            let mut shown = Element::new(Ns::M, "t").with_text(text.as_str());
            if text.starts_with(' ') || text.ends_with(' ') {
                shown.set_attr(Ns::XML, "space", "preserve");
            }
            element.push(shown);
        } else if in_props && !element.local.ends_with("Pr") && element.children.is_empty() {
            element.set_attr(Ns::M, "val", text.trim());
        }
        let is_dropped = &*element.local == "ctrlPr";
        match self.open.last_mut() {
            Some(parent) => {
                if !is_dropped {
                    parent.push(element);
                }
                None
            }
            None => Some(element),
        }
    }
}

fn add_value(props: &mut Element, name: &str, value: Option<String>) {
    let mut element = Element::new(Ns::M, name);
    if let Some(value) = value {
        element.set_attr(Ns::M, "val", value);
    }
    props.push(element);
}

/// Writes an equation; `text` writes text so that it can stand in the file.
pub(super) fn write(element: &Element, out: &mut String, text: &dyn Fn(&str, &mut String)) {
    write_element(element, out, text, 0);
}

fn write_element(
    element: &Element,
    out: &mut String,
    text: &dyn Fn(&str, &mut String),
    depth: usize,
) {
    if element.ns != Ns::M || depth > MAX_DEPTH {
        return;
    }
    out.push_str(if depth == 0 { "{\\*\\m" } else { "{\\m" });
    out.push_str(&element.local);
    if &*element.local == "r" {
        let props = element.child(Ns::M, "rPr");
        let value = |name: &str, names: &[&str]| {
            let value = props?.child_val(Ns::M, name)?;
            names.iter().position(|known| *known == value)
        };
        let script = value("scr", &SCRIPTS).unwrap_or(0);
        let style = value("sty", &STYLES).unwrap_or(2);
        out.push_str(&format!("\\mscr{script}\\msty{style}"));
        if props.is_some_and(|props| props.child(Ns::M, "nor").is_some()) {
            out.push_str("\\mnor");
        }
        out.push(' ');
        for shown in element.children_named(Ns::M, "t") {
            text(&shown.text(), out);
        }
    } else {
        if let Some(value) = element
            .attr_ns(Ns::M, "val")
            .or_else(|| element.attr("val"))
        {
            out.push(' ');
            text(value, out);
        }
        for child in element.elements() {
            write_element(child, out, text, depth + 1);
        }
    }
    out.push('}');
}
