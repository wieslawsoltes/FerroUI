//! The layout definition (`dgm:layoutDef`, ECMA-376 Part 1, 21.4.2): a small language that says
//! which shapes are made for the points of the data, and where they are.

use super::values::*;
use super::{expect, wrong, Description};
use ferroui_drawingml::xml::{ElementExt, Named};
use ferroui_openxml::{Element, Ns, Result, SmallStr};
use std::sync::Arc;

/// How deep the elements of a definition may be inside each other.
const MAXIMUM_DEPTH: usize = 200;

/// One step of a path through the data: an axis, and what of it counts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxisStep {
    pub axis: AxisKind,
    pub kind: ElementKind,
    /// The first one that counts, from 1; from the end when it is negative.
    pub start: i32,
    /// How many count; 0 for all.
    pub count: u32,
    pub step: i32,
    /// Whether the transition behind the last sibling does not count.
    pub hides_last_transition: bool,
}

impl AxisStep {
    /// Everything of a kind on an axis.
    pub fn new(axis: AxisKind, kind: ElementKind) -> Self {
        Self {
            axis,
            kind,
            start: 1,
            count: 0,
            step: 1,
            hides_last_transition: false,
        }
    }

    /// Reads the attributes of `AG_IteratorAttributes`, which are lists with a value for each step.
    fn read(element: &Element) -> Vec<Self> {
        let list = |name: &str| -> Vec<&str> {
            element
                .attr(name)
                .map(|text| text.split_whitespace().collect())
                .unwrap_or_default()
        };
        let (kinds, hides) = (list("ptType"), list("hideLastTrans"));
        let (starts, counts, steps) = (list("st"), list("cnt"), list("step"));
        let number =
            |list: &[&str], index: usize| list.get(index).and_then(|text| text.parse::<i32>().ok());
        list("axis")
            .into_iter()
            .take(16)
            .enumerate()
            .map(|(index, axis)| Self {
                axis: AxisKind::from_name(axis).unwrap_or(AxisKind::None),
                kind: kinds
                    .get(index)
                    .and_then(|kind| ElementKind::from_name(kind))
                    .unwrap_or(ElementKind::All),
                start: number(&starts, index).unwrap_or(1),
                count: number(&counts, index).unwrap_or(0).max(0) as u32,
                step: number(&steps, index).unwrap_or(1),
                hides_last_transition: !hides
                    .get(index)
                    .is_some_and(|hide| matches!(*hide, "0" | "false")),
            })
            .collect()
    }
}

/// An algorithm with its settings (`dgm:alg`).
#[derive(Clone, Debug, PartialEq)]
pub struct Algorithm {
    pub kind: AlgorithmKind,
    pub parameters: Vec<(ParameterKind, SmallStr)>,
}

impl Algorithm {
    pub fn parameter(&self, kind: ParameterKind) -> Option<&str> {
        self.parameters
            .iter()
            .find(|(known, _)| *known == kind)
            .map(|(_, value)| &**value)
    }
}

/// The shape of a layout node (`dgm:shape`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShapeTemplate {
    /// A preset shape, or `conn`; without one there is no shape.
    pub kind: Option<SmallStr>,
    /// Clockwise, in degrees.
    pub rotation: f64,
    /// The relationship of a picture that fills the shape.
    pub picture: Option<SmallStr>,
    /// Moves the shape forward in the order of the drawing, or backward.
    pub order_offset: i32,
    /// Only the text of the shape is seen.
    pub hides_geometry: bool,
    pub locks_text: bool,
    /// The shape is for a picture of the user.
    pub is_picture_placeholder: bool,
    /// The adjust values, by their number from 1.
    pub adjusts: Vec<(u32, f64)>,
}

/// The layout nodes that a constraint or a rule is about.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub relationship: Relationship,
    pub name: Option<SmallStr>,
    pub kind: ElementKind,
}

/// A measure of layout nodes (`dgm:constr`).
#[derive(Clone, Debug, PartialEq)]
pub struct Constraint {
    pub kind: ConstraintKind,
    pub target: Target,
    /// The measure it depends on, or [`ConstraintKind::None`].
    pub reference_kind: ConstraintKind,
    pub reference: Target,
    pub operator: ConstraintOperator,
    pub value: f64,
    pub factor: f64,
}

/// What may change when the contents do not fit (`dgm:rule`).
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub kind: ConstraintKind,
    pub target: Target,
    /// The last value, when there is one.
    pub value: Option<f64>,
    /// The last factor of the value the constraints give, when there is one.
    pub factor: Option<f64>,
    pub maximum: Option<f64>,
}

/// The variables of a layout node (`dgm:varLst`, `dgm:presLayoutVars`). What is not said comes from
/// the node around it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Variables {
    pub is_organization_chart: Option<bool>,
    pub child_maximum: Option<i32>,
    pub child_preference: Option<i32>,
    pub bullets_enabled: Option<bool>,
    /// Whether the diagram goes from right to left.
    pub is_reversed: Option<bool>,
    pub branch: Option<HierarchyBranch>,
}

impl Variables {
    /// Reads the children of `dgm:varLst` or `dgm:presLayoutVars`.
    pub fn read(element: &Element) -> Self {
        let value = |name| element.child(Ns::DGM, name);
        let number = |name| value(name).map(|found: &Element| found.int("val").unwrap_or(-1));
        let flag = |name| value(name).map(|found: &Element| found.flag("val").unwrap_or(false));
        Self {
            is_organization_chart: flag("orgChart"),
            child_maximum: number("chMax"),
            child_preference: number("chPref"),
            bullets_enabled: flag("bulletEnabled"),
            is_reversed: value("dir").map(|found| found.attr("val") == Some("rev")),
            branch: value("hierBranch")
                .map(|found| found.named("val").unwrap_or(HierarchyBranch::Standard)),
        }
    }

    /// Takes what is not said from `other`.
    pub fn inherit(&mut self, other: &Self) {
        self.is_organization_chart = self.is_organization_chart.or(other.is_organization_chart);
        self.child_maximum = self.child_maximum.or(other.child_maximum);
        self.child_preference = self.child_preference.or(other.child_preference);
        self.bullets_enabled = self.bullets_enabled.or(other.bullets_enabled);
        self.is_reversed = self.is_reversed.or(other.is_reversed);
        self.branch = self.branch.or(other.branch);
    }
}

/// A loop over points of the data (`dgm:forEach`).
#[derive(Clone, Debug, PartialEq)]
pub struct ForEach {
    pub name: SmallStr,
    /// The name of the loop that is done here again, with other points.
    pub reference: Option<SmallStr>,
    pub path: Vec<AxisStep>,
    pub items: Vec<LayoutItem>,
}

/// A question about the data (`dgm:if`).
#[derive(Clone, Debug, PartialEq)]
pub struct Condition {
    pub path: Vec<AxisStep>,
    pub function: Function,
    pub argument: VariableKind,
    pub operator: ConditionOperator,
    pub value: SmallStr,
}

/// One of the ways of a [`Choose`]; the last one can be without a condition.
#[derive(Clone, Debug, PartialEq)]
pub struct Branch {
    pub condition: Option<Condition>,
    pub items: Vec<LayoutItem>,
}

/// A choice (`dgm:choose`): the first branch that is true counts.
#[derive(Clone, Debug, PartialEq)]
pub struct Choose {
    pub branches: Vec<Branch>,
}

/// What a layout node, a loop or a branch holds.
#[derive(Clone, Debug, PartialEq)]
pub enum LayoutItem {
    Algorithm(Algorithm),
    Shape(ShapeTemplate),
    /// The points whose texts the node shows (`dgm:presOf`).
    PresentationOf(Vec<AxisStep>),
    Constraints(Vec<Constraint>),
    Rules(Vec<Rule>),
    Variables(Variables),
    ForEach(ForEach),
    Node(LayoutNode),
    Choose(Choose),
}

/// A shape of the layout, or a group of them (`dgm:layoutNode`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayoutNode {
    pub name: SmallStr,
    /// The label that the style and the colors know it by.
    pub style_label: Option<SmallStr>,
    pub child_order: Option<ChildOrder>,
    /// The name of a node that this one follows when a user moves it.
    pub moves_with: Option<SmallStr>,
    pub items: Vec<LayoutItem>,
}

/// The layout part of a diagram.
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutDefinition {
    pub description: Description,
    pub root: LayoutNode,
    element: Arc<Element>,
}

impl LayoutDefinition {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        Self::read(Element::parse_bytes(bytes)?)
    }

    /// Reads `dgm:layoutDef`.
    pub fn read(element: Element) -> Result<Self> {
        expect(&element, "layoutDef")?;
        let root = element
            .child(Ns::DGM, "layoutNode")
            .ok_or_else(|| wrong("a layout definition without a layout node"))?;
        Ok(Self {
            description: Description::read(&element),
            root: read_node(root, 0)?,
            element: Arc::new(element),
        })
    }

    /// The identifier that the presentation points of the data name the layout by.
    pub fn id(&self) -> &str {
        &self.description.id
    }

    /// The element as it was read.
    pub fn element(&self) -> &Arc<Element> {
        &self.element
    }

    /// The example data of the gallery (`dgm:sampData`), when it does not just use the default one.
    pub fn sample_data(&self) -> Option<&Element> {
        self.element
            .child(Ns::DGM, "sampData")?
            .child(Ns::DGM, "dataModel")
    }
}

fn read_node(element: &Element, depth: usize) -> Result<LayoutNode> {
    Ok(LayoutNode {
        name: element.attr("name").unwrap_or_default().into(),
        style_label: element
            .attr("styleLbl")
            .filter(|label| !label.is_empty())
            .map(Into::into),
        child_order: element.named("chOrder"),
        moves_with: element
            .attr("moveWith")
            .filter(|name| !name.is_empty())
            .map(Into::into),
        items: read_items(element, depth + 1)?,
    })
}

fn read_items(element: &Element, depth: usize) -> Result<Vec<LayoutItem>> {
    if depth > MAXIMUM_DEPTH {
        return Err(wrong("a layout definition that is too deep"));
    }
    let mut items = Vec::new();
    for child in element.elements().filter(|child| child.ns == Ns::DGM) {
        items.push(match &*child.local {
            "alg" => {
                let Some(kind) = child.named("type") else {
                    continue;
                };
                let parameters = child.elements().filter_map(|parameter| {
                    Some((parameter.named("type")?, parameter.attr("val")?.into()))
                });
                LayoutItem::Algorithm(Algorithm {
                    kind,
                    parameters: parameters.collect(),
                })
            }
            "shape" => LayoutItem::Shape(read_shape(child)),
            "presOf" => LayoutItem::PresentationOf(AxisStep::read(child)),
            "constrLst" => {
                LayoutItem::Constraints(child.elements().filter_map(read_constraint).collect())
            }
            "ruleLst" => LayoutItem::Rules(child.elements().filter_map(read_rule).collect()),
            "varLst" => LayoutItem::Variables(Variables::read(child)),
            "forEach" => LayoutItem::ForEach(ForEach {
                name: child.attr("name").unwrap_or_default().into(),
                reference: child
                    .attr("ref")
                    .filter(|name| !name.is_empty())
                    .map(Into::into),
                path: AxisStep::read(child),
                items: read_items(child, depth + 1)?,
            }),
            "layoutNode" => LayoutItem::Node(read_node(child, depth)?),
            "choose" => {
                let mut branches = Vec::new();
                for branch in child.elements() {
                    let condition = match &*branch.local {
                        "if" => Some(Condition {
                            path: AxisStep::read(branch),
                            function: branch.named("func").unwrap_or(Function::Count),
                            argument: branch.named("arg").unwrap_or(VariableKind::None),
                            operator: branch.named("op").unwrap_or(ConditionOperator::Equal),
                            value: branch.attr("val").unwrap_or_default().trim().into(),
                        }),
                        "else" => None,
                        _ => continue,
                    };
                    branches.push(Branch {
                        condition,
                        items: read_items(branch, depth + 1)?,
                    });
                }
                LayoutItem::Choose(Choose { branches })
            }
            _ => continue,
        });
    }
    Ok(items)
}

fn read_shape(element: &Element) -> ShapeTemplate {
    let adjusts = element
        .child(Ns::DGM, "adjLst")
        .into_iter()
        .flat_map(Element::elements);
    ShapeTemplate {
        kind: element
            .attr("type")
            .filter(|kind| !matches!(*kind, "" | "none"))
            .map(Into::into),
        rotation: number(element, "rot")
            .filter(|angle| angle.is_finite())
            .unwrap_or(0.0),
        picture: element
            .attr_ns(Ns::R, "blip")
            .filter(|id| !id.is_empty())
            .map(Into::into),
        order_offset: element.int("zOrderOff").unwrap_or(0),
        hides_geometry: element.flag("hideGeom").unwrap_or(false),
        locks_text: element.flag("lkTxEntry").unwrap_or(false),
        is_picture_placeholder: element.flag("blipPhldr").unwrap_or(false),
        adjusts: adjusts
            .filter_map(|adjust| {
                let index = adjust.attr("idx")?.trim().parse().ok()?;
                Some((
                    index,
                    number(adjust, "val").filter(|value| value.is_finite())?,
                ))
            })
            .collect(),
    }
}

/// A number, which can be `INF` or `NaN`.
fn number(element: &Element, name: &str) -> Option<f64> {
    element.attr(name)?.trim().parse().ok()
}

fn read_target(element: &Element, names: [&str; 3]) -> Target {
    Target {
        relationship: element.named(names[0]).unwrap_or(Relationship::Itself),
        name: element
            .attr(names[1])
            .filter(|name| !name.is_empty())
            .map(Into::into),
        kind: element.named(names[2]).unwrap_or(ElementKind::All),
    }
}

fn read_constraint(element: &Element) -> Option<Constraint> {
    Some(Constraint {
        kind: element.named("type")?,
        target: read_target(element, ["for", "forName", "ptType"]),
        reference_kind: element.named("refType").unwrap_or(ConstraintKind::None),
        reference: read_target(element, ["refFor", "refForName", "refPtType"]),
        operator: element.named("op").unwrap_or(ConstraintOperator::None),
        value: number(element, "val")
            .filter(|value| !value.is_nan())
            .unwrap_or(0.0),
        factor: number(element, "fact")
            .filter(|factor| factor.is_finite())
            .unwrap_or(1.0),
    })
}

fn read_rule(element: &Element) -> Option<Rule> {
    let limit = |name| number(element, name).filter(|value| !value.is_nan());
    Some(Rule {
        kind: element.named("type")?,
        target: read_target(element, ["for", "forName", "ptType"]),
        value: limit("val"),
        factor: limit("fact"),
        maximum: limit("max"),
    })
}
