//! A selector against an element without an activator: the result, and the condition under which it holds, as a formula
//! over the classes of the element and of its templated parent.
//!
//! The walk is that of `Selector::match_`, node for node. What it reads of the element is in the key of a rule set
//! (`super::Facts`): the style key and the name of the element and of its templated parent. A node that reads anything
//! else (other elements, a position, a property, a container) makes the rule *open*: that node is matched at each element
//! ([`Split`]), and the classes the selector asks for are in the condition of the rule as those of any other one.

use super::names::{self, Mask};
use crate::styling::activators::{AndActivatorBuilder, PropertyEqualsActivator};
use crate::styling::{
    ContainerQuery, ControlTheme, ExpectedValue, NestingSelector, NotSelector, OrSelector, Selector, SelectorMatch, SelectorMatchResult,
    Style, StyleBase, TemplateSelector, TypeNameAndClassSelector,
};
use crate::{FerroProperty, StyledElement};
use smallvec::SmallVec;

/// The classes a compound asks for: all of them have to be there.
#[derive(Clone)]
pub(crate) struct ClassTest {
    /// The classes that have a bit, and the numbers of the others.
    pub mask: Mask,
    pub high: SmallVec<[u32; 2]>,
    /// A class is named twice. The original counts, so this matches only a list that has one twice.
    pub is_twice: bool,
    /// The numbers of all of them, in the order they are named in.
    pub classes: SmallVec<[u32; 2]>,
    /// The [marks](names::text_mark) of their texts.
    pub marks: u64,
}

impl ClassTest {
    pub fn new(classes: SmallVec<[u32; 2]>, marks: u64) -> Self {
        let mut test = Self { mask: 0, high: SmallVec::new(), is_twice: false, classes, marks };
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
#[derive(Clone)]
pub(crate) enum When {
    /// The classes of the element.
    Own(ClassTest),
    /// The classes of its templated parent.
    Parent(ClassTest),
    All(Vec<When>),
    Any(Vec<When>),
    Not(Box<When>),
    /// Told for each element by an activator of its own: the selector looks at other elements, a position, a property or
    /// a container. It is a condition beside others, or the only one.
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
    /// The value of the formula, where `has(is_parent, test)` says whether the classes are there, and `is_open` what the activator of the rule says.
    pub fn holds(&self, is_open: bool, has: &dyn Fn(bool, &ClassTest) -> bool) -> bool {
        match self {
            When::Own(test) => has(false, test),
            When::Parent(test) => has(true, test),
            When::All(all) => all.iter().all(|when| when.holds(is_open, has)),
            When::Any(any) => any.iter().any(|when| when.holds(is_open, has)),
            When::Not(when) => !when.holds(is_open, has),
            When::Open => is_open,
        }
    }

    /// Whether an activator of each element has a say in it: alone, or beside the classes ([`Split::when`]).
    pub fn is_open(&self) -> bool {
        match self {
            When::Open => true,
            When::All(all) => matches!(all.last(), Some(When::Open)),
            _ => false,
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

/// How a nested style that is data is for the elements like one: with a condition, as a [`Split`], or as its selector says at each of them.
pub(in crate::styling) enum Matched {
    When(Option<When>),
    Split(Split),
    Open,
}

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
        if let Some(classes) = node.class_match() {
            let marks = classes.names().iter().fold(0, |marks, name| marks | names::text_mark(name));
            let test = ClassTest::new(SmallVec::from_slice(classes.numbers(names::name_class)), marks);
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

// --- open selectors ------------------------------------------------------------------------------------------------------

/// Where a node of a selector is asked: at the element, or at its templated parent.
#[derive(Clone, Copy)]
struct At<'a> {
    element: &'a StyledElement,
    is_parent: bool,
    style: Option<&'a StyleBase>,
}

/// Visits the nodes that all have to match for the selector to, in the order in which the original asks them: those of a compound from the left, and after
/// them those of the compound that its combinator leads to. `visit` says whether to go on. Whether all were visited: not where a container has a say in each.
fn walk(selector: &Selector, at: At<'_>, visit: &mut dyn FnMut(&Selector, At<'_>) -> bool) -> bool {
    let mut combinator = None;
    if !walk_compound(selector, at, visit, &mut combinator) {
        return false;
    }
    let Some(combinator) = combinator else { return true };
    if let Some(template) = combinator.node::<TemplateSelector>().filter(|_| !at.is_parent) {
        read(READ_PARENT);
        if let Some(templated_parent) = at.element.templated_parent().and_then(|parent| parent.cast::<StyledElement>()) {
            return walk(template.parent(), At { element: &templated_parent, is_parent: true, ..at }, visit);
        }
    }
    visit(combinator, at)
}

fn walk_compound<'a>(selector: &'a Selector, at: At<'_>, visit: &mut dyn FnMut(&Selector, At<'_>) -> bool, combinator: &mut Option<&'a Selector>) -> bool {
    if at.style.is_some_and(|style| style.is::<ContainerQuery>()) {
        return false;
    }
    if let Some(previous) = selector.0.move_previous() {
        if previous.is_combinator() {
            *combinator = Some(previous);
        } else if !walk_compound(previous, at, visit, combinator) {
            return false;
        }
    }
    // A nested style has the selector of the style that it is in before its own.
    if let Some(style) = selector.node::<NestingSelector>().and(at.style).and_then(|style| style.downcast_ref::<Style>()) {
        if let Some(selector) = style.selector() {
            let above = style.parent();
            return walk(&selector, At { style: above.as_deref(), ..at }, visit);
        }
    }
    visit(selector, at)
}

/// A selector of which some nodes read more than the key of a rule set, and others ask for classes: these are the condition of the rule, and an activator
/// of each element says of the others alone whether they match.
pub(crate) struct Split {
    classes: Vec<When>,
    open: AtEach,
}

/// What is asked at each element.
enum AtEach {
    /// The nodes of the selector without those that are answered with the rule set, a bit for each in the order of the walk.
    Without(u64),
    /// What properties are, those of the element or (`true`) of its templated parent, in the order of the walk: the selector is not needed for it.
    Properties(Box<[AskedProperty]>),
}

/// A property, whether it is that of the templated parent, and what it is to be.
pub(super) type AskedProperty = (&'static FerroProperty, bool, ExpectedValue);

impl Split {
    /// How an open selector is asked at an element like `element`; `None` where it never matches one. Open: as a whole, as no node asks for classes, or
    /// a container has a say.
    pub fn of(selector: &Selector, element: &StyledElement, style: Option<&StyleBase>) -> Result<Option<Split>, Open> {
        let (mut classes, mut closed) = (Vec::new(), 0_u64);
        let (mut place, mut is_never) = (0, false);
        let is_whole = walk(selector, At { element, is_parent: false, style }, &mut |selector, at| {
            if let Ok((result, when)) = node(selector, at.element, at.is_parent, at.style) {
                is_never = result < SelectorMatchResult::Sometimes;
                classes.extend(when);
                closed |= 1 << place;
            }
            place += 1;
            !is_never && place < u64::BITS
        });
        if is_never {
            return Ok(None);
        }
        if is_whole && !classes.is_empty() { Ok(Some(Split { classes, open: AtEach::Without(closed) })) } else { Err(Open) }
    }

    /// That of a selector which asks for classes and properties.
    pub(super) fn of_properties(classes: Vec<When>, properties: Vec<AskedProperty>) -> Self {
        Self { classes, open: AtEach::Properties(properties.into()) }
    }

    /// When the rule is on: its classes are there, and the activator says so where the other nodes do not always match.
    pub fn when(&self, always: bool) -> Option<When> {
        let open = (!always).then_some(When::Open);
        all(self.classes.iter().cloned().chain(open).collect())
    }

    /// Whether the nodes that the rule set does not answer match `element`, with an activator where that can change.
    pub fn match_for(&self, style: &Style, element: &StyledElement) -> SelectorMatch {
        let mut activators = AndActivatorBuilder::new();
        let closed = match &self.open {
            AtEach::Without(closed) => *closed,
            AtEach::Properties(properties) => {
                let parent = element.templated_parent().and_then(|parent| parent.cast::<StyledElement>());
                for (property, is_of_parent, value) in properties {
                    let Some(asked) = (if *is_of_parent { parent.as_deref() } else { Some(element) }) else { return SelectorMatch::NEVER_THIS_INSTANCE };
                    activators.add(Some(PropertyEqualsActivator::new(asked, property, value.clone())));
                }
                return SelectorMatch::sometimes(activators.get());
            }
        };
        let (Some(selector), above) = (style.selector(), style.parent()) else { return SelectorMatch::NEVER_THIS_TYPE };
        let (mut place, mut result) = (0, SelectorMatchResult::AlwaysThisInstance);
        walk(&selector, At { element, is_parent: false, style: above.as_deref() }, &mut |selector, at| {
            let is_closed = closed >> place & 1 != 0;
            place += 1;
            if is_closed {
                return true;
            }
            let matched = selector.0.evaluate(at.element, at.style, true);
            result = result.min(matched.result());
            activators.add(matched.into_activator());
            result >= SelectorMatchResult::Sometimes
        });
        if result == SelectorMatchResult::Sometimes { SelectorMatch::sometimes(activators.get()) } else { SelectorMatch::new(result) }
    }
}
