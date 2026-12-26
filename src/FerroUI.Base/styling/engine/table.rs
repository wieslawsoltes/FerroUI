//! A selector that is data against an element: what [`compile::evaluate`] gives for the selector its steps stand for,
//! without the selector.
//!
//! The walk is the same: the last compound first, its conditions from the left to the right, then what a combinator leads
//! to. A step that reads more than the facts of an element makes the style open, where its selector is built.

use super::compile::{self, all, read, ClassTest, Match, Open, When, READ_NAME, READ_PARENT};
use super::names;
use crate::styling::style_table::{Rows, SelectorStep};
use crate::styling::{ControlTheme, SelectorMatchResult};
use crate::{StyledElement, TypeInfo};
use smallvec::SmallVec;

/// The style that `^` stands for: a style of the table, the theme itself where that is the first.
#[derive(Clone, Copy)]
pub(in crate::styling) struct NestedIn<'a> {
    pub theme: &'a ControlTheme,
    pub rows: &'a Rows,
    pub row: u32,
}

/// Whether a step leads to another element.
fn is_combinator(step: &SelectorStep) -> bool {
    matches!(step, SelectorStep::Template | SelectorStep::Child | SelectorStep::Descendant)
}

/// Where the last compound of a selector begins, which is what it asks of the element itself.
pub(in crate::styling) fn last_compound(steps: &[SelectorStep]) -> usize {
    steps.iter().rposition(is_combinator).map_or(0, |at| at + 1)
}

/// What the selectors of a theme ask of one element first: nearly every nested style is for another part of a template, which the class at the beginning
/// of its last compound says. So an element compares a class for each of these styles, and walks through the steps of those that can be for it.
pub(in crate::styling) struct First<'a> {
    theme: &'a ControlTheme,
    element: &'a StyledElement,
    class: &'static TypeInfo,
    /// Whether the theme is for the class, asked once.
    is_of_theme: Option<bool>,
}

impl<'a> First<'a> {
    pub fn new(theme: &'a ControlTheme, element: &'a StyledElement) -> Self {
        Self { theme, element, class: element.style_key(), is_of_theme: None }
    }

    /// Whether the selector `steps`, whose last compound begins at `last`, of a style nested in the one with the number `parent` is for no element of
    /// the class. [`evaluate`] says so too, and reads no more of the element for it.
    #[inline]
    pub fn rules_out(&mut self, steps: &[SelectorStep], last: usize, parent: u32) -> bool {
        match steps.get(last) {
            Some(SelectorStep::OfType(identity)) => !self.class.identity().is_some_and(|own| std::ptr::eq(own, *identity)),
            Some(SelectorStep::Is(identity)) => !self.class.derives_from(identity),
            // `^` in the theme itself; that of a nested style is the selector of another one.
            Some(SelectorStep::Nesting) if parent == 0 => {
                let is_of_theme = || compile::theme(self.theme, self.element) >= SelectorMatchResult::Sometimes;
                !*self.is_of_theme.get_or_insert_with(is_of_theme)
            }
            Some(SelectorStep::Or { alternatives }) => alternatives.iter().all(|steps| self.rules_out(steps, last_compound(steps), parent)),
            _ => false,
        }
    }

    /// Whether the walk through the steps says the same of a selector that was ruled out, and reads nothing of the element.
    pub fn is_right(&self, steps: &[SelectorStep], above: NestedIn) -> bool {
        let before = compile::begin_reading();
        let matched = evaluate(steps, self.element, false, above);
        compile::end_reading(before) == 0 && matched.is_ok_and(|(result, _)| result < SelectorMatchResult::Sometimes)
    }
}

#[cfg(test)]
crate::ferro_thread_local! {
    /// How many selectors were walked through for an element.
    pub(in crate::styling) static WALKED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// The selector `steps` of a style nested in `above`, for the element or (`at_parent`) its templated parent.
pub(in crate::styling) fn evaluate(steps: &[SelectorStep], element: &StyledElement, at_parent: bool, above: NestedIn) -> Result<Match, Open> {
    use SelectorMatchResult::*;
    let start = last_compound(steps);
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
    let (mut name, mut classes, mut marks) = (None, SmallVec::<[u32; 2]>::new(), 0);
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
            SelectorStep::Class(text) => {
                marks |= names::text_mark(text);
                classes.push(names::name_class(text));
            }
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
        let test = ClassTest::new(classes, marks);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::styling::test_support::Class1;
    use crate::styling::Selectors;

    /// A test of classes is no larger for the marks it has of them, and they are those of the texts however the selector is written.
    #[test]
    fn a_test_of_classes_has_their_marks_in_room_that_was_there() {
        #[allow(dead_code)]
        struct WithoutThem(names::Mask, SmallVec<[u32; 2]>, bool, SmallVec<[u32; 2]>);
        assert_eq!(size_of::<ClassTest>(), size_of::<WithoutThem>());
        let element = Class1::new();
        let texts = [":pointerover", "a-long-name-of-a-class"];
        let marks = names::text_mark(texts[0]) | names::text_mark(texts[1]);
        let selector = texts.iter().fold(None, |selector, class| Some(Selectors::class(selector, class))).expect("a selector");
        let compiled = compile::evaluate(&selector, &element, false, None).ok().and_then(|(_, when)| when);
        for when in [named(&texts.map(SelectorStep::Class), &element, false).1, compiled] {
            let Some(When::Own(test)) = when else { panic!("a test of the classes of the element") };
            assert_eq!((test.marks, test.classes.len()), (marks, 2));
        }
    }
}
