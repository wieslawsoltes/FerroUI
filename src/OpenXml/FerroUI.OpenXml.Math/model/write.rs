//! Equations as markup.

use super::values::{element as property, Value};
use super::*;
use ferroui_openxml::xml::Node;

impl Math {
    /// The equations as `m:oMath` or `m:oMathPara`.
    pub fn to_element(&self) -> Element {
        if !self.is_display {
            let mut element = start(&self.kept.shell, "oMath");
            // Only one of several equations can be in the text. Their content is put together.
            for equation in &self.equations {
                equation.write(&mut element);
            }
            return element;
        }
        let mut element = start(&self.kept.shell, "oMathPara");
        if self.justification.is_some() || !self.kept.properties.is_empty() {
            let mut properties = Element::new(Ns::M, "oMathParaPr");
            if let Some(justification) = self.justification {
                properties.push(justification.write("jc"));
            }
            properties.children.extend(kept(&self.kept.properties));
            element.push(properties);
        }
        let mut others = self.kept.children.iter().peekable();
        for (index, equation) in self.equations.iter().enumerate() {
            while let Some((_, other)) = others.next_if(|(before, _)| *before <= index) {
                element.push(Element::clone(other));
            }
            let mut child = Element::new(Ns::M, "oMath");
            equation.write(&mut child);
            element.push(child);
        }
        element
            .children
            .extend(others.map(|(_, other)| Node::Element(Element::clone(other))));
        element
    }
}

/// The element to write into, with the attributes the original one had.
fn start(shell: &Option<Arc<Element>>, local: &str) -> Element {
    match shell {
        Some(shell) => Element {
            ns: Ns::M,
            local: local.into(),
            ..Element::clone(shell)
        },
        None => Element::new(Ns::M, local),
    }
}

fn kept(elements: &[Arc<Element>]) -> impl Iterator<Item = Node> + '_ {
    elements
        .iter()
        .map(|element| Node::Element(Element::clone(element)))
}

impl Argument {
    pub(crate) fn write(&self, out: &mut Element) {
        if self.size != 0 {
            out.push(
                Element::new(Ns::M, "argPr").with_child(property("argSz", &self.size.to_string())),
            );
        }
        for item in &self.items {
            out.push(match item {
                Item::Run(run) => run.to_element(),
                Item::Object(object) => object.to_element(),
                Item::Other(element) => Element::clone(element),
            });
        }
        out.children
            .extend(self.control.as_deref().cloned().map(Node::Element));
    }

    fn to_element(&self, local: &str) -> Element {
        let mut element = Element::new(Ns::M, local);
        self.write(&mut element);
        element
    }
}

impl Run {
    fn to_element(&self) -> Element {
        let mut element = start(&self.shell, "r");
        element
            .children
            .extend(self.properties.write().map(Node::Element));
        element
            .children
            .extend(self.format.as_deref().cloned().map(Node::Element));
        let mut text = Element::new(Ns::M, "t");
        if self.text.starts_with(char::is_whitespace) || self.text.ends_with(char::is_whitespace) {
            text.set_attr(Ns::XML, "space", "preserve");
        }
        element.push(text.with_text(self.text.as_str()));
        element
    }
}

impl RunProperties {
    /// `m:rPr`, or nothing when everything is as usual.
    pub(crate) fn write(&self) -> Option<Element> {
        let mut element = Element::new(Ns::M, "rPr");
        if self.is_literal {
            element.push(property("lit", "1"));
        }
        if self.is_normal {
            element.push(property("nor", "1"));
        }
        if let Some(alphabet) = self.alphabet {
            element.push(alphabet.write("scr"));
        }
        if let Some(style) = self.style {
            element.push(style.write("sty"));
        }
        if let Some(line_break) = self.line_break {
            element.push(line_break.write("brk"));
        }
        if self.align {
            element.push(property("aln", "1"));
        }
        element.children.extend(kept(&self.other));
        (!element.children.is_empty()).then_some(element)
    }
}

impl MathObject {
    pub(crate) fn to_element(&self) -> Element {
        if let Kind::Container(shell) = &self.kind {
            return self.container(shell);
        }
        let names = self.kind.names();
        let mut element = start(&self.kept.shell, names.object);
        let mut properties = Element::new(Ns::M, names.properties);
        match &self.kind {
            Kind::Accent(known) => known.write(&mut properties),
            Kind::Bar(known) => known.write(&mut properties),
            Kind::Box(known) => known.write(&mut properties),
            Kind::BorderBox(known) => known.write(&mut properties),
            Kind::Delimiter(known) => known.write(&mut properties),
            Kind::EquationArray(known) => known.write(&mut properties),
            Kind::Fraction(known) => known.write(&mut properties),
            Kind::GroupCharacter(known) => known.write(&mut properties),
            Kind::Matrix(matrix) => {
                matrix.spacing.write(&mut properties);
                if !matrix.columns.is_empty() {
                    properties.push(
                        Element::new(Ns::M, "mcs")
                            .with_children(matrix.columns.iter().map(columns)),
                    );
                }
            }
            Kind::Nary(known) => known.write(&mut properties),
            Kind::Phantom(known) => known.write(&mut properties),
            Kind::Radical(known) => known.write(&mut properties),
            Kind::SubSuperscript(known) => known.write(&mut properties),
            Kind::Function
            | Kind::LowerLimit
            | Kind::UpperLimit
            | Kind::PreScript
            | Kind::Subscript
            | Kind::Superscript
            | Kind::Container(_) => {}
        }
        properties.children.extend(kept(&self.kept.properties));
        properties
            .children
            .extend(self.control.as_deref().cloned().map(Node::Element));
        if !properties.children.is_empty() {
            element.push(properties);
        }
        element.children.extend(
            self.kept
                .children
                .iter()
                .map(|(_, other)| Node::Element(Element::clone(other))),
        );
        if let Kind::Matrix(matrix) = &self.kind {
            let mut cells = self.arguments.iter();
            for count in &matrix.rows {
                let row = cells.by_ref().take(*count).map(|cell| cell.to_element("e"));
                element.push(Element::new(Ns::M, "mr").with_children(row));
            }
            return element;
        }
        for (index, argument) in self.arguments.iter().enumerate() {
            let (name, _) = names.arguments[index.min(names.arguments.len() - 1)];
            element.push(argument.to_element(name));
        }
        element
    }

    fn container(&self, shell: &Element) -> Element {
        let mut element = shell.clone();
        for argument in &self.arguments {
            match element.child_mut(Ns::W, "sdtContent") {
                Some(content) => argument.write(content),
                None => argument.write(&mut element),
            }
        }
        element
    }
}

fn columns(group: &ColumnGroup) -> Element {
    let mut properties =
        Element::new(Ns::M, "mcPr").with_child(property("count", &group.count.to_string()));
    if let Some(alignment) = group.alignment {
        properties.push(alignment.write("mcJc"));
    }
    Element::new(Ns::M, "mc").with_child(properties)
}
