//! A selector that is data against an element: what [`compile::evaluate`] gives for the selector its steps stand for,
//! without the selector.
//!
//! The walk is the same: the last compound first, its conditions from the left to the right, then what a combinator leads
//! to. A step that reads more than the facts of an element makes the style open, where its selector is built.

use super::compile::{self, all, read, ClassTest, Match, Open, When, READ_NAME, READ_PARENT};
use super::names;
use crate::styling::style_table::{Rows, SelectorStep};
use crate::styling::{ControlTheme, SelectorMatchResult};
use crate::StyledElement;
use smallvec::SmallVec;

/// The style that `^` stands for: a style of the table, the theme itself where that is the first.
#[derive(Clone, Copy)]
pub(in crate::styling) struct NestedIn<'a> {
    pub theme: &'a ControlTheme,
    pub rows: &'a Rows,
    pub row: u32,
}

/// The selector `steps` of a style nested in `above`, for the element or (`at_parent`) its templated parent.
pub(in crate::styling) fn evaluate(steps: &[SelectorStep], element: &StyledElement, at_parent: bool, above: NestedIn) -> Result<Match, Open> {
    use SelectorMatchResult::*;
    let is_combinator = |step: &SelectorStep| matches!(step, SelectorStep::Template | SelectorStep::Child | SelectorStep::Descendant);
    let start = steps.iter().rposition(is_combinator).map_or(0, |at| at + 1);
    let mut conditions = Vec::new();
    let result = compound(&steps[start..], element, at_parent, above, &mut conditions)?;
    if result < Sometimes {
        return Ok((result, None));
    }
    let when = all(conditions);
    let Some(combinator) = start.checked_sub(1) else { return Ok((result, when)) };
    if at_parent || !matches!(steps[combinator], SelectorStep::Template) {
        return Err(Open);
    }
    read(READ_PARENT);
    let (other, other_when) = match element.templated_parent().and_then(|parent| parent.cast::<StyledElement>()) {
        Some(parent) => evaluate(&steps[..combinator], &parent, true, above)?,
        None => (NeverThisInstance, None),
    };
    Ok(match result.min(other) {
        AlwaysThisType => (AlwaysThisInstance, None),
        NeverThisType => (NeverThisInstance, None),
        Sometimes => (Sometimes, all(when.into_iter().chain(other_when).collect())),
        result => (result, None),
    })
}

fn compound(
    steps: &[SelectorStep],
    element: &StyledElement,
    at_parent: bool,
    above: NestedIn,
    conditions: &mut Vec<When>,
) -> Result<SelectorMatchResult, Open> {
    let mut result = SelectorMatchResult::AlwaysThisType;
    let mut rest = steps;
    while let Some(first) = rest.first() {
        // A type, a name and classes that follow each other are one node of a selector.
        let is_named = |step: &SelectorStep| matches!(step, SelectorStep::Class(_) | SelectorStep::Name(_));
        let begins_named = is_named(first) || matches!(first, SelectorStep::OfType(_) | SelectorStep::Is(_));
        let count = 1 + if begins_named { rest[1..].iter().take_while(|step| is_named(step)).count() } else { 0 };
        let (own, when) = match begins_named {
            true => named(&rest[..count], element, at_parent),
            false => node(first, element, at_parent, above)?,
        };
        if own < SelectorMatchResult::Sometimes {
            return Ok(own);
        }
        conditions.extend(when);
        result = result.min(own);
        rest = &rest[count..];
    }
    Ok(result)
}

fn named(steps: &[SelectorStep], element: &StyledElement, at_parent: bool) -> Match {
    use SelectorMatchResult::*;
    let (mut name, mut classes) = (None, SmallVec::<[u32; 2]>::new());
    let is_type = match steps[0] {
        SelectorStep::OfType(identity) => element.style_key().identity().is_some_and(|own| std::ptr::eq(own, identity)),
        SelectorStep::Is(identity) => element.style_key().derives_from(identity),
        _ => true,
    };
    if !is_type {
        return (NeverThisType, None);
    }
    for step in steps {
        match step {
            SelectorStep::Name(text) => name = Some(*text),
            SelectorStep::Class(text) => classes.push(names::name_class(text)),
            _ => {}
        }
    }
    if let Some(name) = name {
        names::name_element(name);
        read(READ_NAME);
        if !element.has_name(name) {
            return (NeverThisInstance, None);
        }
    }
    if !classes.is_empty() {
        let test = ClassTest::new(classes);
        return (Sometimes, Some(if at_parent { When::Parent(test) } else { When::Own(test) }));
    }
    (if name.is_some() { AlwaysThisInstance } else { AlwaysThisType }, None)
}

fn node(step: &SelectorStep, element: &StyledElement, at_parent: bool, above: NestedIn) -> Result<Match, Open> {
    match *step {
        SelectorStep::Nesting => match above.rows.nested(above.row) {
            None => Ok((compile::theme(above.theme, element), None)),
            // A nested style without a selector: the error is that of the selector.
            Some((steps, _)) if steps.is_empty() => Err(Open),
            Some((steps, row)) => evaluate(steps, element, at_parent, NestedIn { row, ..above }),
        },
        SelectorStep::Not { argument } => Ok(compile::not(evaluate(argument, element, at_parent, above)?)),
        SelectorStep::Or { alternatives } => {
            compile::any(&mut alternatives.iter().map(|steps| evaluate(steps, element, at_parent, above)))
        }
        _ => Err(Open),
    }
}

/// What the engine makes of a theme for an element, a line for each rule or open style, for tests that compare a theme
/// whose styles are data with one of objects.
#[cfg(any(test, feature = "testing"))]
pub(crate) fn rules_as_text(theme: &ControlTheme, element: &StyledElement, type_: crate::property_store::FrameType) -> Vec<String> {
    use super::{Item, Making};
    use super::set::EntryKind;
    fn condition(when: &When) -> String {
        let list = |all: &[When]| all.iter().map(condition).collect::<Vec<_>>().join(", ");
        match when {
            When::Own(test) => format!("own{:?}", test.classes),
            When::Parent(test) => format!("parent{:?}", test.classes),
            When::All(all) => format!("all({})", list(all)),
            When::Any(any) => format!("any({})", list(any)),
            When::Not(when) => format!("not({})", condition(when)),
            When::Open => "open".to_string(),
        }
    }
    let list = theme.known().number();
    let mut making = Making { element, list, is_own: false, items: Vec::new(), foreign: Vec::new(), themes: Vec::new() };
    if making.theme(theme, type_, &mut Vec::new()).is_err() {
        return vec!["one by one".to_string()];
    }
    let selector = |style: &crate::WeakRef<crate::styling::StyleBase>| {
        style.upgrade().expect("the style of a rule").to_display_string()
    };
    let line = |item: &Item| match item {
        Item::Open(open) => format!("{} {:?} open, tests classes above: {}", selector(&open.style), open.type_, open.above_test.is_some()),
        Item::Rule(rule) => {
            let entries = rule.entries.iter().map(|entry| {
                let given = match &entry.kind {
                    EntryKind::Shared { value, plain, .. } => format!("shared, plain: {plain}, {}", crate::styling::testing::value_as_text(value)),
                    EntryKind::Own(setter) => crate::styling::testing::setter_as_text(setter, element),
                };
                format!("{} = {given}", entry.property.name())
            });
            format!(
                "{} {:?} {:?} {:?} when {:?} one instance: {}\n    {}",
                selector(&rule.style), rule.type_, rule.priority, rule.rank, rule.when.as_ref().map(condition), rule.shared.is_some(),
                entries.collect::<Vec<_>>().join("\n    ")
            )
        }
    };
    making.items.iter().map(line).collect()
}
