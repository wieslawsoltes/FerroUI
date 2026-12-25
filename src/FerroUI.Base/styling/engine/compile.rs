//! A selector against an element without an activator: the result, and the condition under which it holds, as a formula
//! over the classes of the element and of its templated parent.
//!
//! The walk is that of `Selector::match_`, node for node. What it reads of the element is in the key of a rule set
//! (`super::Facts`): the style key and the name of the element and of its templated parent. A node that reads anything
//! else (other elements, a position, a property, a container) makes the rule *open*: it is matched at each element.

use super::names::{self, Mask};
use crate::styling::{
    ContainerQuery, ControlTheme, NestingSelector, NotSelector, OrSelector, Selector, SelectorMatchResult,
    Style, StyleBase, TemplateSelector, TypeNameAndClassSelector,
};
use crate::StyledElement;
use smallvec::SmallVec;

/// The classes a compound asks for: all of them have to be there.
pub(crate) struct ClassTest {
    /// The classes that have a bit, and the numbers of the others.
    pub mask: Mask,
    pub high: SmallVec<[u32; 2]>,
    /// A class is named twice. The original counts, so this matches only a list that has one twice.
    pub is_twice: bool,
    /// The numbers of all of them, in the order they are named in.
    pub classes: SmallVec<[u32; 2]>,
}

impl ClassTest {
    pub fn new(classes: SmallVec<[u32; 2]>) -> Self {
        let mut test = Self { mask: 0, high: SmallVec::new(), is_twice: false, classes };
        for (index, class) in test.classes.iter().enumerate() {
            test.is_twice |= test.classes[..index].contains(class);
            match names::bit(*class) {
                0 => test.high.push(*class),
                bit => test.mask |= bit,
            }
        }
        test
    }

    /// Whether a list of classes, which may have one twice, has as many of those the selector names as it names.
    pub fn is_met_by(&self, classes: &[String]) -> bool {
        let asked = |class: &&String| names::class_number(class).is_some_and(|class| self.classes.contains(&class));
        classes.iter().filter(asked).count() >= self.classes.len()
    }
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
    /// Told for each element by an activator of its own: the selector looks at other elements, a position, a property or
    /// a container.
    Open,
}

impl PartialEq for When {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (When::Own(a), When::Own(b)) | (When::Parent(a), When::Parent(b)) => a.classes == b.classes,
            (When::All(a), When::All(b)) | (When::Any(a), When::Any(b)) => a == b,
            (When::Not(a), When::Not(b)) => a == b,
            (When::Open, When::Open) => true,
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
            When::Open => unreachable!("an open rule is told by its activator"),
        }
    }

    /// Visits the tests of the formula with whether they ask the templated parent.
    pub fn tests(&self, visit: &mut dyn FnMut(bool, &ClassTest)) {
        match self {
            When::Own(test) => visit(false, test),
            When::Parent(test) => visit(true, test),
            When::All(list) | When::Any(list) => list.iter().for_each(|when| when.tests(visit)),
            When::Not(when) => when.tests(visit),
            When::Open => {}
        }
    }
}

/// The selector reads what is not in the key.
pub(crate) struct Open;

/// What compiling read of an element besides its kind: its name ([`READ_NAME`]), its templated parent ([`READ_PARENT`]).
/// A list made without reading one is the list of every element of the kind (`engine::part`).
pub(crate) const READ_NAME: u8 = 1;
pub(crate) const READ_PARENT: u8 = 2;
pub(crate) const READ_ALL: u8 = READ_NAME | READ_PARENT;

crate::ferro_thread_local! {
    static READ: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

/// Begins to count what compiling reads; gives what was counted before, for [`end_reading`].
pub(crate) fn begin_reading() -> u8 {
    READ.with(|read| read.replace(0))
}

/// What compiling read since [`begin_reading`], which gave `before`.
pub(crate) fn end_reading(before: u8) -> u8 {
    READ.with(|read| read.replace(before))
}

/// Says that compiling read `what` of the element.
pub(crate) fn read(what: u8) {
    READ.with(|read| read.set(read.get() | what));
}

/// The result of a selector and, for `Sometimes`, its condition.
pub(crate) type Match = (SelectorMatchResult, Option<When>);

pub(super) fn all(mut conditions: Vec<When>) -> Option<When> {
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
    let mut conditions = Vec::new();
    let mut combinator = None;
    let result = compound(selector, element, at_parent, parent, &mut conditions, &mut combinator)?;
    let when = if result == SelectorMatchResult::Sometimes { all(conditions) } else { None };
    if result < SelectorMatchResult::Sometimes {
        return Ok((result, None));
    }
    let Some(combinator) = combinator else { return Ok((result, when)) };
    let (other, other_when) = evaluate(combinator, element, at_parent, parent)?;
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
    let (own, when) = node(selector, element, at_parent, parent)?;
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

pub(super) fn theme(theme: &ControlTheme, element: &StyledElement) -> SelectorMatchResult {
    let Some(target) = theme.target_type() else {
        crate::refuse!(State, return SelectorMatchResult::NeverThisType, "ControlTheme has no TargetType.");
    };
    if target.is_assignable_from(element.style_key()) {
        SelectorMatchResult::AlwaysThisType
    } else {
        SelectorMatchResult::NeverThisType
    }
}

/// The selector that holds where the one with this result does not.
pub(super) fn not((result, when): Match) -> Match {
    use SelectorMatchResult::*;
    match result {
        AlwaysThisInstance => (NeverThisInstance, None),
        AlwaysThisType => (NeverThisType, None),
        NeverThisInstance => (AlwaysThisInstance, None),
        NeverThisType => (AlwaysThisType, None),
        Sometimes => (Sometimes, when.map(|when| When::Not(Box::new(when)))),
    }
}

/// The selector that holds where one of those with these results does, which are asked until one always holds.
pub(super) fn any(matches: &mut dyn Iterator<Item = Result<Match, Open>>) -> Result<Match, Open> {
    use SelectorMatchResult::*;
    let mut never_this_instance = false;
    let mut any = Vec::new();
    for matched in matches {
        let (result, when) = matched?;
        match result {
            AlwaysThisType | AlwaysThisInstance => return Ok((result, None)),
            NeverThisInstance => never_this_instance = true,
            Sometimes => any.extend(when),
            NeverThisType => {}
        }
    }
    Ok(match any.len() {
        0 => (if never_this_instance { NeverThisInstance } else { NeverThisType }, None),
        1 => (Sometimes, any.pop()),
        _ => (Sometimes, Some(When::Any(any))),
    })
}

/// `SelectorNode::evaluate` with `subscribe`.
fn node(selector: &Selector, element: &StyledElement, at_parent: bool, parent: Option<&StyleBase>) -> Result<Match, Open> {
    use SelectorMatchResult::*;

    if let Some(node) = selector.node::<TypeNameAndClassSelector>() {
        node.give_name(names::name_element);
        let has_name = match node.match_fixed(element) {
            Ok(has_name) => {
                if has_name {
                    read(READ_NAME);
                }
                has_name
            }
            Err(result) => {
                // The kind matched and the name did not.
                if result == NeverThisInstance {
                    read(READ_NAME);
                }
                return Ok((result, None));
            }
        };
        let classes = node.class_match();
        if !classes.names().is_empty() {
            let test = ClassTest::new(classes.numbers(names::name_class));
            return Ok((Sometimes, Some(if at_parent { When::Parent(test) } else { When::Own(test) })));
        }
        return Ok((if has_name { AlwaysThisInstance } else { AlwaysThisType }, None));
    }

    if selector.node::<NestingSelector>().is_some() {
        let Some(parent) = parent else { return Err(Open) };
        if let Some(style) = parent.downcast_ref::<Style>() {
            let Some(selector) = style.selector() else { return Err(Open) };
            return evaluate(&selector, element, at_parent, style.parent().as_deref());
        }
        return match parent.downcast_ref::<ControlTheme>() {
            Some(parent) => Ok((theme(parent, element), None)),
            None => Err(Open),
        };
    }

    if let Some(node) = selector.node::<NotSelector>() {
        return Ok(not(evaluate(node.argument(), element, at_parent, parent)?));
    }

    if let Some(node) = selector.node::<OrSelector>() {
        return any(&mut node.selectors().iter().map(|selector| evaluate(selector, element, at_parent, parent)));
    }

    if let Some(node) = selector.node::<TemplateSelector>() {
        if at_parent {
            return Err(Open);
        }
        read(READ_PARENT);
        return match element.templated_parent().and_then(|parent| parent.cast::<StyledElement>()) {
            Some(templated_parent) => evaluate(node.parent(), &templated_parent, true, parent),
            None => Ok((NeverThisInstance, None)),
        };
    }

    Err(Open)
}
