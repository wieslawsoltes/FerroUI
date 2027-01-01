//! Equations from their markup.

use super::values::{Break, Value};
use super::*;
use ferroui_openxml::units::on_off;
use ferroui_openxml::{xml, SmallStr};

/// The most cells of a matrix that are read. Word makes 64 by 64 at most.
const MAX_CELLS: usize = 1 << 16;

impl Math {
    /// Reads `m:oMath` or `m:oMathPara`. Any other element gives an equation without content.
    pub fn read(element: &Element) -> Self {
        let mut math = Self {
            is_display: element.is(Ns::M, "oMathPara"),
            ..Self::default()
        };
        if !math.is_display {
            math.equations.push(Argument::read(element, 0));
            math.kept.shell = shell(element);
            return math;
        }
        math.kept.shell = shell(element);
        for child in element.elements() {
            if child.is(Ns::M, "oMath") {
                math.equations.push(Argument::read(child, 0));
                continue;
            }
            if child.is(Ns::M, "oMathParaPr") {
                for property in child.elements() {
                    match Justification::read(property).filter(|_| property.is(Ns::M, "jc")) {
                        Some(justification) => math.justification = Some(justification),
                        None => math.kept.properties.push(Arc::new(property.clone())),
                    }
                }
                continue;
            }
            math.kept
                .children
                .push((math.equations.len(), Arc::new(child.clone())));
        }
        if math.equations.is_empty() {
            math.equations.push(Argument::default());
        }
        math
    }
}

/// The element without its content, when it has more than its name.
fn shell(element: &Element) -> Option<Arc<Element>> {
    (!element.attributes.is_empty() || !element.declarations.is_empty()).then(|| {
        Arc::new(Element {
            ns: element.ns,
            local: element.local.clone(),
            declarations: element.declarations.clone(),
            attributes: element.attributes.clone(),
            children: Vec::new(),
        })
    })
}

impl Argument {
    fn read(element: &Element, depth: usize) -> Self {
        let mut argument = Self::default();
        for child in element.elements() {
            argument.read_child(child, depth);
        }
        argument
    }

    fn read_child(&mut self, child: &Element, depth: usize) {
        if child.ns == Ns::M {
            match child.local.as_str() {
                "r" => return self.read_run(child),
                "argPr" => {
                    let size = child
                        .child_val(Ns::M, "argSz")
                        .and_then(|size| size.trim().parse::<i8>().ok());
                    self.size = size.unwrap_or(0).clamp(-2, 2);
                    return;
                }
                "ctrlPr" => {
                    self.control = Some(Arc::new(child.clone()));
                    return;
                }
                _ => {}
            }
        }
        let object = (depth + 1 < MAX_DEPTH)
            .then(|| read_object(child, depth + 1))
            .flatten();
        self.items.push(match object {
            Some(object) => Item::Object(Box::new(object)),
            None => Item::Other(Arc::new(child.clone())),
        });
    }

    /// Reads a run. Content that is no text gets a run of its own, which is kept.
    fn read_run(&mut self, element: &Element) {
        let mut run = Run {
            shell: shell(element),
            ..Run::default()
        };
        let mut is_split = false;
        for child in element.elements() {
            match (child.ns, child.local.as_str()) {
                (Ns::M, "rPr") => run.properties = RunProperties::read(child),
                (Ns::M, "t") => run.text.push_str(&child.text()),
                (Ns::W | Ns::A, "rPr") => run.format = Some(Arc::new(child.clone())),
                _ => {
                    self.push_text(&mut run);
                    is_split = true;
                    let mut other = Element {
                        children: Vec::new(),
                        ..element.clone()
                    };
                    other
                        .children
                        .extend(run.properties.write().map(xml::Node::Element));
                    other
                        .children
                        .extend(run.format.as_deref().cloned().map(xml::Node::Element));
                    other.push(child.clone());
                    self.items.push(Item::Other(Arc::new(other)));
                }
            }
        }
        if is_split {
            self.push_text(&mut run);
        } else {
            self.items.push(Item::Run(run));
        }
    }

    /// Adds the text that was read so far as a run.
    fn push_text(&mut self, run: &mut Run) {
        if !run.text.is_empty() {
            self.items.push(Item::Run(run.clone()));
            run.text.clear();
            // Only the first piece begins a line.
            run.properties.line_break = None;
            run.properties.align = false;
        }
    }
}

impl RunProperties {
    fn read(element: &Element) -> Self {
        let mut properties = Self::default();
        for child in element.elements() {
            let flag = || on_off(child.attr("val"));
            match child.local.as_str() {
                "lit" => properties.is_literal = flag(),
                "nor" => properties.is_normal = flag(),
                "aln" => properties.align = flag(),
                "brk" => properties.line_break = Break::read(child),
                "scr" if Alphabet::read(child).is_some() => {
                    properties.alphabet = Alphabet::read(child)
                }
                "sty" if LetterStyle::read(child).is_some() => {
                    properties.style = LetterStyle::read(child)
                }
                _ => properties.other.push(Arc::new(child.clone())),
            }
        }
        properties
    }
}

/// An element of the document that has parts of an equation in it.
fn is_container(element: &Element) -> bool {
    element.ns == Ns::W
        && matches!(
            element.local.as_str(),
            "ins"
                | "del"
                | "moveFrom"
                | "moveTo"
                | "hyperlink"
                | "smartTag"
                | "customXml"
                | "sdt"
                | "fldSimple"
                | "dir"
                | "bdo"
        )
}

fn read_object(element: &Element, depth: usize) -> Option<MathObject> {
    if is_container(element) {
        return Some(read_container(element, depth));
    }
    if element.ns != Ns::M {
        return None;
    }
    let kind = match element.local.as_str() {
        "acc" => Kind::Accent(AccentProperties::default()),
        "bar" => Kind::Bar(BarProperties::default()),
        "box" => Kind::Box(BoxProperties::default()),
        "borderBox" => Kind::BorderBox(BorderBoxProperties::default()),
        "d" => Kind::Delimiter(DelimiterProperties::default()),
        "eqArr" => Kind::EquationArray(EquationArrayProperties::default()),
        "f" => Kind::Fraction(FractionProperties::default()),
        "func" => Kind::Function,
        "groupChr" => Kind::GroupCharacter(GroupCharacterProperties::default()),
        "limLow" => Kind::LowerLimit,
        "limUpp" => Kind::UpperLimit,
        "m" => Kind::Matrix(Matrix::default()),
        "nary" => Kind::Nary(NaryProperties::default()),
        "phant" => Kind::Phantom(PhantomProperties::default()),
        "rad" => Kind::Radical(RadicalProperties::default()),
        "sPre" => Kind::PreScript,
        "sSub" => Kind::Subscript,
        "sSubSup" => Kind::SubSuperscript(SubSuperscriptProperties::default()),
        "sSup" => Kind::Superscript,
        _ => return None,
    };
    let mut object = MathObject {
        kind,
        arguments: Vec::new(),
        control: None,
        kept: Kept {
            shell: shell(element),
            ..Kept::default()
        },
    };
    let names = object.kind.names();
    let is_list = object.kind.is_list();
    if !is_list {
        object
            .arguments
            .resize_with(names.arguments.len(), Argument::default);
    }
    for child in element.elements() {
        let local = child.local.as_str();
        if child.ns == Ns::M && local == names.properties {
            read_properties(&mut object, child);
        } else if child.ns == Ns::M && local == "mr" {
            read_row(&mut object, child, depth);
        } else if child.ns == Ns::M && is_list && local == "e" {
            if object.arguments.len() < MAX_CELLS {
                object.arguments.push(Argument::read(child, depth));
            }
        } else if let Some(index) = names
            .arguments
            .iter()
            .position(|(name, _)| child.ns == Ns::M && !is_list && *name == local)
        {
            object.arguments[index] = Argument::read(child, depth);
        } else {
            object.kept.children.push((0, Arc::new(child.clone())));
        }
    }
    object.complete();
    Some(object)
}

fn read_row(object: &mut MathObject, element: &Element, depth: usize) {
    let Kind::Matrix(matrix) = &mut object.kind else {
        return;
    };
    let room = MAX_CELLS - object.arguments.len().min(MAX_CELLS);
    let cells = element.children_named(Ns::M, "e").take(room);
    let before = object.arguments.len();
    object
        .arguments
        .extend(cells.map(|cell| Argument::read(cell, depth)));
    matrix.rows.push(object.arguments.len() - before);
}

fn read_properties(object: &mut MathObject, element: &Element) {
    for child in element.elements() {
        if child.is(Ns::M, "ctrlPr") {
            object.control = Some(Arc::new(child.clone()));
            continue;
        }
        let is_known = child.ns == Ns::M
            && match &mut object.kind {
                Kind::Accent(properties) => properties.take(child),
                Kind::Bar(properties) => properties.take(child),
                Kind::Box(properties) => properties.take(child),
                Kind::BorderBox(properties) => properties.take(child),
                Kind::Delimiter(properties) => properties.take(child),
                Kind::EquationArray(properties) => properties.take(child),
                Kind::Fraction(properties) => properties.take(child),
                Kind::GroupCharacter(properties) => properties.take(child),
                Kind::Matrix(matrix) if child.local == "mcs" => {
                    matrix.columns = child
                        .children_named(Ns::M, "mc")
                        .map(read_columns)
                        .collect();
                    true
                }
                Kind::Matrix(matrix) => matrix.spacing.take(child),
                Kind::Nary(properties) => properties.take(child),
                Kind::Phantom(properties) => properties.take(child),
                Kind::Radical(properties) => properties.take(child),
                Kind::SubSuperscript(properties) => properties.take(child),
                Kind::Function
                | Kind::LowerLimit
                | Kind::UpperLimit
                | Kind::PreScript
                | Kind::Subscript
                | Kind::Superscript
                | Kind::Container(_) => false,
            };
        if !is_known {
            object.kept.properties.push(Arc::new(child.clone()));
        }
    }
}

fn read_columns(element: &Element) -> ColumnGroup {
    let properties = element.child(Ns::M, "mcPr");
    let count = properties.and_then(|properties| properties.child_val(Ns::M, "count"));
    ColumnGroup {
        count: count
            .and_then(|count| count.trim().parse().ok())
            .unwrap_or(1)
            .min(MAX_CELLS),
        alignment: properties
            .and_then(|properties| properties.child(Ns::M, "mcJc"))
            .and_then(ColumnAlignment::read),
    }
}

/// The properties that are in front of the content of a container.
fn is_container_property(local: &SmallStr) -> bool {
    matches!(
        local.as_str(),
        "smartTagPr" | "customXmlPr" | "sdtPr" | "sdtEndPr" | "fldData"
    )
}

fn read_container(element: &Element, depth: usize) -> MathObject {
    let mut shell = Element {
        children: Vec::new(),
        ..element.clone()
    };
    let mut argument = Argument::default();
    for child in element.elements() {
        if child.is(Ns::W, "sdtContent") {
            for inner in child.elements() {
                argument.read_child(inner, depth);
            }
            shell.push(Element {
                children: Vec::new(),
                ..child.clone()
            });
        } else if is_container_property(&child.local) {
            shell.push(child.clone());
        } else {
            argument.read_child(child, depth);
        }
    }
    MathObject::new(Kind::Container(Arc::new(shell)), vec![argument])
}
