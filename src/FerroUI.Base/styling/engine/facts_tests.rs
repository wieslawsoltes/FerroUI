//! What the rules of an element are looked for by (`Facts`) is worked out once for a question, and anew behind a list that had to be made: what ran for
//! it can have changed the name, the templated parent or the style key of the element.

use super::FACTS_ASKED;
use crate::layout::LayoutableImpl;
use crate::styling::test_support::*;
use crate::styling::{ControlTheme, Selector, SelectorStep, Selectors, Setter, Style, StyleData, StyleTable};
use crate::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

crate::ferro_thread_local! {
    static ACTION: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
    static KEY: Cell<Option<&'static TypeInfo>> = const { Cell::new(None) };
}

/// The setter of a theme, in the making of which other code runs.
struct Acting;

impl StyleData for Acting {
    fn setters(&'static self, add: &mut dyn FnMut(Option<Rc<Setter>>)) {
        if let Some(action) = ACTION.take() {
            action();
        }
        add(Some(Setter::new(Class1::foo_property(), "theme".to_string())));
    }

    fn selector(&self, _: &'static [SelectorStep]) -> Option<Selector> {
        None
    }
}

/// An element whose class for styles is what [`KEY`] says.
#[repr(C)]
struct Shifting {
    base: Class1,
}

ferro_class!(Shifting: Class1);
ferro_impl_classes!(Shifting: FerroObjectImpl, VisualImpl, LayoutableImpl);

crate::ferro_overrides! { impl StyledElementImpl for Shifting {
    fn style_key_override(_this: &Self) -> &'static TypeInfo {
        KEY.get().unwrap_or(Class1::TYPE)
    }
} }

fn theme() -> Ref<ControlTheme> {
    let theme = ControlTheme::with_target_type(Class1::TYPE);
    StyleTable::new(&theme, &Acting, true);
    theme
}

fn style(selector: Selector, value: f64) -> Ref<Style> {
    Style::with_setters(selector, [Setter::new(Class1::double_property(), value)])
}

fn of(type_: &'static TypeInfo) -> Option<Selector> {
    Some(Selectors::is_type_info(None, type_))
}

fn values(element: &StyledElement) -> (String, f64) {
    (element.get_value(Class1::foo_property()), element.get_value(Class1::double_property()))
}

/// A tree whose styles are for a name, for a part of a template and for a class.
fn root() -> Ref<TestRoot> {
    let root = TestRoot::new();
    root.styles().add(style(Selectors::name(of(Class1::TYPE), "late"), 2.0));
    root.styles().add(style(Selectors::is_type_info(Some(Selectors::template(of(Class3::TYPE))), Class1::TYPE), 3.0));
    root.styles().add(style(Selectors::name(of(Class2::TYPE), "shifted"), 4.0));
    root
}

fn attach<T: ObjectType + Upcast<StyledElement> + Upcast<Visual>>(root: &Ref<TestRoot>, element: &Ref<T>) -> (String, f64) {
    set_child(root, element);
    values(&element.clone().upcast())
}

#[test]
fn a_name_that_an_element_gets_while_its_theme_is_made_counts_for_the_lists_behind() {
    let (root, theme) = (root(), theme());
    let themed = |name: Option<&str>| {
        let element = Class1::new();
        element.set_theme(Some(theme.clone()));
        element.set_name(name.map(str::to_string));
        element
    };
    let named = themed(None);
    let it = named.clone();
    ACTION.set(Some(Box::new(move || it.set_name(Some("late".to_string())))));
    assert_eq!(attach(&root, &named), ("theme".to_string(), 2.0));
    assert!(ACTION.take().is_none(), "the theme was made for the element");
    // Nobody who asks later takes what was made for the other name.
    assert_eq!(attach(&root, &themed(None)), ("theme".to_string(), 0.0));
    assert_eq!(attach(&root, &themed(Some("late"))), ("theme".to_string(), 2.0));
    assert_eq!(attach(&root, &themed(Some("other"))), ("theme".to_string(), 0.0));
}

#[test]
fn a_templated_parent_that_an_element_gets_while_its_theme_is_made_counts_for_the_lists_behind() {
    let (root, theme, control) = (root(), theme(), Class3::new());
    let themed = || {
        let element = Class1::new();
        element.set_theme(Some(theme.clone()));
        element
    };
    let part = themed();
    let (it, of) = (part.clone(), control.clone());
    ACTION.set(Some(Box::new(move || it.set_templated_parent(&of))));
    assert_eq!(attach(&root, &part), ("theme".to_string(), 3.0));
    assert!(ACTION.take().is_none(), "the theme was made for the element");
    assert_eq!(attach(&root, &themed()), ("theme".to_string(), 0.0));
    let part = themed();
    part.set_templated_parent(&control);
    assert_eq!(attach(&root, &part), ("theme".to_string(), 3.0));
}

#[test]
fn a_style_key_that_changes_while_a_theme_is_made_is_asked_again() {
    let (root, theme) = (root(), theme());
    let themed = || {
        let element = instantiate(Shifting { base: Class1::construct() });
        element.set_theme(Some(theme.clone()));
        element.set_name(Some("shifted".to_string()));
        element
    };
    ACTION.set(Some(Box::new(|| KEY.set(Some(Class2::TYPE)))));
    assert_eq!(attach(&root, &themed()), ("theme".to_string(), 4.0));
    assert!(ACTION.take().is_none(), "the theme was made for the element");
    assert_eq!(attach(&root, &themed()), ("theme".to_string(), 4.0));
    KEY.set(None);
    assert_eq!(attach(&root, &themed()), ("theme".to_string(), 0.0));
}

#[test]
fn the_facts_of_an_element_are_worked_out_once_and_behind_each_list_that_is_made() {
    let root = TestRoot::new();
    let hosts: Vec<Ref<TestPanel>> = (0..3).map(|_| TestPanel::new()).collect();
    for host in &hosts {
        host.styles().add(style(Selectors::is_type_info(None, Class1::TYPE), 1.0));
    }
    set_child(&root, &hosts[0]);
    hosts.windows(2).for_each(|pair| pair[0].add_child(&pair[1]));
    let asked = |add: &dyn Fn(&TestPanel)| {
        FACTS_ASKED.set(0);
        add(&hosts[2]);
        FACTS_ASKED.get()
    };
    // Where one like it may have asked, for the question itself, and behind each of the three lists.
    let (first, second, third) = (Class1::new(), Class2::new(), Class1::new());
    assert_eq!(asked(&|host| host.add_child(&first)), 1 + 1 + 3);
    // Another kind, for which each list has to be made too.
    assert_eq!(asked(&|host| host.add_child(&second)), 1 + 1 + 3);
    assert_eq!(asked(&|host| host.add_child(&third)), 1);
}
