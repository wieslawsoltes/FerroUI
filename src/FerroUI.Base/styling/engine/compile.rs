//! A selector against an element without an activator: the result, and the condition under which it holds, as a formula
//! over the classes of the element and of its templated parent.
//!
//! The walk is that of `Selector::match_`, node for node. What it reads of the element is in the key of a rule set
//! (`super::set::Key`): the style key and the name of the element and of its templated parent. A node that reads anything
//! else (other elements, a position, a property, a container) makes the rule *open*: it is not shared.

use super::names::{self, Mask};
use crate::styling::{
    ContainerQuery, ControlTheme, NestingSelector, NotSelector, OrSelector, Selector, SelectorMatchResult,
    Style, StyleBase, TemplateSelector, TypeNameAndClassSelector,
};
use crate::StyledElement;
use std::rc::Rc;

/// The classes a compound asks for: all of them have to be there.
pub(crate) struct ClassTest {
    /// The classes as bits; of no use when `exact`.
    pub mask: Mask,
    /// A class has no bit, or is named twice (the original counts, and then never matches).
    pub exact: bool,
    pub names: Rc<[String]>,
}

/// When a rule is on.
pub(crate) enum When {
    /// The classes of the element.
    Own(ClassTest),
    /// The classes of its templated parent.
    Parent(ClassTest),
    All(Vec<When>),
    Any(Vec<When>),
    Not(Box<When>),
}

impl PartialEq for When {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (When::Own(a), When::Own(b)) | (When::Parent(a), When::Parent(b)) => a.names == b.names,
            (When::All(a), When::All(b)) | (When::Any(a), When::Any(b)) => a == b,
            (When::Not(a), When::Not(b)) => a == b,
            _ => false,
        }
    }
}

impl When {
    /// The value of the formula, where `has(is_parent, test)` says whether the classes are there.
    pub fn holds(&self, has: &dyn Fn(bool, &ClassTest) -> bool) -> bool {
        match self {
            When::Own(test) => has(false, test),
            When::Parent(test) => has(true, test),
            When::All(all) => all.iter().all(|when| when.holds(has)),
            When::Any(any) => any.iter().any(|when| when.holds(has)),
            When::Not(when) => !when.holds(has),
        }
    }

    /// Visits the tests of the formula with whether they ask the templated parent.
    pub fn tests(&self, visit: &mut dyn FnMut(bool, &ClassTest)) {
        match self {
            When::Own(test) => visit(false, test),
            When::Parent(test) => visit(true, test),
            When::All(list) | When::Any(list) => list.iter().for_each(|when| when.tests(visit)),
            When::Not(when) => when.tests(visit),
        }
    }
}

/// The selector reads what is not in the key.
pub(crate) struct Open;

/// The result of a selector and, for `Sometimes`, its condition.
pub(crate) type Match = (SelectorMatchResult, Option<When>);

fn all(mut conditions: Vec<When>) -> Option<When> {
    match conditions.len() {
        0 => None,
        1 => conditions.pop(),
        _ => Some(When::All(conditions)),
    }
}

/// `Selector::match_` with `subscribe`, for the element or (`at_parent`) its templated parent.
pub(crate) fn evaluate(
    selector: &Selector,
    element: &StyledElement,
    at_parent: bool,
    parent: Option<&StyleBase>,
) -> Result<Match, Open> {
    if selector.node::<OrSelector>().is_some() && !parent.is_some_and(|parent| parent.is::<ContainerQuery>()) {
        return node(selector, element, at_parent, parent, true);
    }
    part(selector, element, at_parent, parent)
}

/// `Selector::match_` for a selector that another one refers to.
fn part(selector: &Selector, element: &StyledElement, at_parent: bool, parent: Option<&StyleBase>) -> Result<Match, Open> {
    let mut conditions = Vec::new();
    let mut combinator = None;
    let result = compound(selector, element, at_parent, parent, &mut conditions, &mut combinator)?;
    let when = if result == SelectorMatchResult::Sometimes { all(conditions) } else { None };
    if result < SelectorMatchResult::Sometimes {
        return Ok((result, None));
    }
    let Some(combinator) = combinator else { return Ok((result, when)) };
    let (other, other_when) = part(combinator, element, at_parent, parent)?;
    Ok(match result.min(other) {
        SelectorMatchResult::AlwaysThisType => (SelectorMatchResult::AlwaysThisInstance, None),
        SelectorMatchResult::NeverThisType => (SelectorMatchResult::NeverThisInstance, None),
        SelectorMatchResult::Sometimes => {
            (SelectorMatchResult::Sometimes, all(when.into_iter().chain(other_when).collect()))
        }
        result => (result, None),
    })
}

/// `Selector::match_selector`.
fn compound<'a>(
    selector: &'a Selector,
    element: &StyledElement,
    at_parent: bool,
    parent: Option<&StyleBase>,
    conditions: &mut Vec<When>,
    combinator: &mut Option<&'a Selector>,
) -> Result<SelectorMatchResult, Open> {
    let previous = selector.0.move_previous();
    let mut result = SelectorMatchResult::AlwaysThisType;
    if let Some(previous) = previous.filter(|previous| !previous.is_combinator()) {
        result = compound(previous, element, at_parent, parent, conditions, combinator)?;
        if result < SelectorMatchResult::Sometimes {
            return Ok(result);
        }
    }
    if parent.is_some_and(|parent| parent.is::<ContainerQuery>()) {
        return Err(Open);
    }
    let (own, when) = node(selector, element, at_parent, parent, false)?;
    if own < SelectorMatchResult::Sometimes {
        *combinator = None;
        return Ok(own);
    }
    conditions.extend(when);
    if let Some(previous) = previous.filter(|previous| previous.is_combinator()) {
        *combinator = Some(previous);
    }
    Ok(result.min(own))
}

fn theme(theme: &ControlTheme, element: &StyledElement) -> SelectorMatchResult {
    let target = theme.target_type().unwrap_or_else(|| panic!("ControlTheme has no TargetType."));
    if target.is_assignable_from(element.style_key()) {
        SelectorMatchResult::AlwaysThisType
    } else {
        SelectorMatchResult::NeverThisType
    }
}

/// Whether the argument of `:not()` can be decided for one element and depend on classes for another.
fn varies(argument: &Selector) -> bool {
    let Some(node) = argument.node::<TypeNameAndClassSelector>() else { return true };
    let names_class = !node.classes().is_empty();
    let has_more = node.own_candidate_type().is_some() || node.name().is_some();
    names_class && has_more || argument.0.move_previous().is_some()
}

/// `SelectorNode::evaluate` with `subscribe`. `is_whole`: the node is the selector of the style.
fn node(
    selector: &Selector,
    element: &StyledElement,
    at_parent: bool,
    parent: Option<&StyleBase>,
    is_whole: bool,
) -> Result<Match, Open> {
    use SelectorMatchResult::*;

    if let Some(node) = selector.node::<TypeNameAndClassSelector>() {
        if let Some(name) = node.name() {
            names::name_element(&name);
        }
        let has_name = match node.match_fixed(element) {
            Ok(has_name) => has_name,
            Err(result) => return Ok((result, None)),
        };
        let names = node.classes();
        if !names.is_empty() {
            let mut test = ClassTest { mask: 0, exact: false, names: names.clone() };
            for name in names.iter() {
                match names::name_class(name) {
                    Some(bit) if test.mask & bit == 0 => test.mask |= bit,
                    _ => test.exact = true,
                }
            }
            return Ok((Sometimes, Some(if at_parent { When::Parent(test) } else { When::Own(test) })));
        }
        return Ok((if has_name { AlwaysThisInstance } else { AlwaysThisType }, None));
    }

    if selector.node::<NestingSelector>().is_some() {
        let Some(parent) = parent else { return Err(Open) };
        if let Some(style) = parent.downcast_ref::<Style>() {
            let Some(selector) = style.selector() else { return Err(Open) };
            return part(&selector, element, at_parent, style.parent().as_deref());
        }
        return match parent.downcast_ref::<ControlTheme>() {
            Some(parent) => Ok((theme(parent, element), None)),
            None => Err(Open),
        };
    }

    // A style of which one element is always in the selector and another by a class: the original keeps one instance of
    // it, always on, from the first element that is always in it, and gives it to the others too. Only a style whose
    // selector is an OR itself is kept from that. What an element gets depends on who came first then, and no key
    // tells that: such a style is left to the frames.
    if let Some(node) = selector.node::<NotSelector>() {
        if varies(node.argument()) {
            return Err(Open);
        }
        let (result, when) = part(node.argument(), element, at_parent, parent)?;
        return Ok(match result {
            AlwaysThisInstance => (NeverThisInstance, None),
            AlwaysThisType => (NeverThisType, None),
            NeverThisInstance => (AlwaysThisInstance, None),
            NeverThisType => (AlwaysThisType, None),
            Sometimes => (Sometimes, when.map(|when| When::Not(Box::new(when)))),
        });
    }

    if let Some(node) = selector.node::<OrSelector>() {
        if !is_whole {
            return Err(Open);
        }
        let mut never_this_instance = false;
        let mut any = Vec::new();
        for selector in node.selectors() {
            let (result, when) = part(selector, element, at_parent, parent)?;
            match result {
                AlwaysThisType | AlwaysThisInstance => return Ok((result, None)),
                NeverThisInstance => never_this_instance = true,
                Sometimes => any.extend(when),
                NeverThisType => {}
            }
        }
        return Ok(match any.len() {
            0 => (if never_this_instance { NeverThisInstance } else { NeverThisType }, None),
            1 => (Sometimes, any.pop()),
            _ => (Sometimes, Some(When::Any(any))),
        });
    }

    if let Some(node) = selector.node::<TemplateSelector>() {
        if at_parent {
            return Err(Open);
        }
        return match element.templated_parent().and_then(|parent| parent.cast::<StyledElement>()) {
            Some(templated_parent) => part(node.parent(), &templated_parent, true, parent),
            None => Ok((NeverThisInstance, None)),
        };
    }

    Err(Open)
}
