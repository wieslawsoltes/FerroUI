//! Helpers for tests of styling, for this crate and the crates built on it
//! (the port of the reference test suite's `StyleHelpers`), and the members
//! of styling the benchmarks of the framework reach (upstream's benchmark
//! project reaches them through its access to the internals).

use crate::property_store::FrameType;
use crate::styling::{ControlTheme, Selector, SelectorMatchResult, Setter, SetterValue, Style, StyleBase, StyleHostRef};
use crate::{BoxedValue, FerroObject, ObjectType, Ref, StyledElement, Upcast};

/// Attaches a style to an element outside of a styling pass, with the
/// element itself as the style host unless one is given
/// (`StyleHelpers.TryAttach`).
pub fn try_attach<T: ObjectType + Upcast<StyledElement>>(
    style: &Style,
    element: &Ref<T>,
    host: Option<StyleHostRef>,
) -> SelectorMatchResult {
    let element: Ref<StyledElement> = element.clone().upcast();
    let host = host.unwrap_or_else(|| StyleHostRef::Element(element.clone()));
    style.try_attach(&element, Some(&host), FrameType::Style)
}

/// The behaviour of a kind of selector (the abstract members of `Selector`),
/// for a selector class declared outside this crate.
pub use super::selector::SelectorNode;

/// A selector of a kind declared outside this crate.
pub fn selector(node: impl SelectorNode) -> Selector {
    Selector::new(node)
}

/// `target.GetValueStore().BeginStyling()`: starts a styling pass over the
/// values of an object; pending reevaluations are flushed when the outermost
/// pass ends.
pub fn begin_styling(target: &FerroObject) {
    target.values().begin_styling();
}

/// `target.GetValueStore().EndStyling()`.
pub fn end_styling(target: &FerroObject) {
    target.values().end_styling(target);
}

/// Which of the two engines applies styles on this thread from now on: the one that shares states, or the one that
/// makes a frame for each style of an element. For tests that compare them, and for benchmarks.
pub fn use_new_engine(value: bool) {
    super::engine::enable(value);
}

/// How often an element went to another state since the last call, and how often by looks because it had frames of
/// styles, values that a look changes, or setters with other values.
pub fn take_going_counts() -> [u32; 5] {
    crate::property_store::take_going_counts()
}

/// The frames of styles that an element has, and the rules of its set.
pub fn frames_and_rules(element: &FerroObject) -> (usize, usize, usize) {
    crate::property_store::frames_and_rules(&element.values())
}

/// The rules a control theme gives an element, as text in their order: as its theme, or as the theme of its templated parent.
pub fn theme_rules_as_text(theme: &ControlTheme, element: &StyledElement, is_of_parent: bool) -> Vec<String> {
    let type_ = if is_of_parent { FrameType::TemplatedParentTheme } else { FrameType::Theme };
    super::engine::table::rules_as_text(theme, element, type_)
}

/// How many of the styles nested in a style are objects.
pub fn made_styles(style: &StyleBase) -> usize {
    let mut count = 0;
    style.made_children(&mut |child| count += 1 + child.as_object().and_then(|child| child.downcast_ref()).map_or(0, made_styles));
    count
}

/// A setter as text: its property and what it gives `element`.
pub fn setter_as_text(setter: &Setter, element: &StyledElement) -> String {
    let property = setter.property().map_or("none", |property| property.name());
    let given = match (setter.value(), setter.property()) {
        (Some(SetterValue::BindingBase(binding)), Some(of)) if binding.is_resource_reference() => {
            let found = binding.resolve_resource(element, of, &mut crate::data::ResourceFound::default());
            format!("resource {:?}", found.map(|found| found.as_ref().map(value_as_text)))
        }
        (Some(SetterValue::Value(value)), _) => value_as_text(&value),
        (Some(SetterValue::BindingBase(_) | SetterValue::Binding(_)), _) => "binding".to_string(),
        (Some(SetterValue::Template(_)), _) => "template".to_string(),
        (None, _) => "none".to_string(),
    };
    format!("{property} = {given}")
}

/// A value as text, without where it is.
pub fn value_as_text(value: &BoxedValue) -> String {
    let text = format!("{:?}", &**value);
    let text = if text.contains("0x") { String::new() } else { text };
    format!("{} {text}", value.type_name())
}
