//! The shortest histories in which the engines once differed, each named after what holds in both. The engine with frames, the one that shares states and,
//! with a language binding, the one that shares resources too run each case, and tell the same.

use super::*;
use crate::controls::ResourceDictionary;
use crate::layout::Layoutable;
use crate::reactive::{Disposable, IObserver, Observable};

/// A control below a root, with a part of its template that says what it is told.
struct Part {
    root: Ref<TestRoot>,
    control: Ref<Class2>,
    part: Ref<Class1>,
    told: Rc<RefCell<Vec<String>>>,
}

impl Part {
    fn new() -> Self {
        Self::of_template(|_| {})
    }

    /// `give` gives the part what the template has for it, before it has its templated parent.
    fn of_template(give: impl FnOnce(&Class1)) -> Self {
        let (root, control, part) = (TestRoot::new(), Class2::new(), Class1::new());
        let told: Rc<RefCell<Vec<String>>> = Rc::default();
        let log = told.clone();
        part.property_changed(move |change| {
            if (0..4).any(|index| int_property(index).as_property().id() == change.property().id()) {
                let (old, new) = (change.get_old_value::<i32>(), change.get_new_value::<i32>());
                log.borrow_mut().push(format!("{} {} to {new} {:?}", change.property().name(), old.unwrap_or(-1), change.priority()));
            }
        })
        .detach();
        give(&part);
        control.logical_children().add(part.clone().upcast::<StyledElement>());
        part.set_templated_parent(control.clone().upcast::<FerroObject>());
        Self { root, control, part, told }
    }

    /// A style for the part at the root: what it sets, and on which class.
    fn style(&self, class: Option<&str>, setters: &[(&'static StyledProperty<i32>, i32)]) {
        let of_type = Selectors::of_type::<Class1>();
        let selector = match class {
            Some(class) => of_type.class(class),
            None => of_type,
        };
        self.root.styles().add(Style::with_setters(selector, setters.iter().map(|(property, value)| Setter::new(*property, *value))));
    }

    /// A style for the part at the root that gives a property a resource.
    fn style_of(&self, class: Option<&str>, property: &'static StyledProperty<i32>, key: &'static str) {
        let of_type = Selectors::of_type::<Class1>();
        let selector = class.map_or_else(|| Selectors::of_type::<Class1>(), |class| of_type.class(class));
        self.root.styles().add(Style::with_setters(selector, [Setter::new_binding_base(property.as_property(), Rc::new(ResourceBinding(key)))]));
    }

    fn follows(&self, property: &'static StyledProperty<i32>, key: &'static str) {
        let _ = self.part.bind_binding(property.as_property(), &TemplateResource(key));
    }

    fn attach(&self) {
        self.root.logical_children().add(self.control.clone().upcast::<StyledElement>());
        self.part.apply_styling();
    }

    /// What the part was told since the last call, and what it has now.
    fn is(&self, property: &'static StyledProperty<i32>, value: i32, priority: data::BindingPriority, told: &[&str]) {
        let now = (self.part.get_value(property), self.part.values().get_priority(property.as_property()));
        let told: Vec<String> = told.iter().map(ToString::to_string).collect();
        assert_eq!((self.told.take(), now), (told, (value, priority)));
    }
}

fn resource(of: &ResourceDictionary, key: &'static str, value: i32) {
    of.set(key, Some(Rc::new(value)));
}

fn in_each_engine(case: impl Fn(&Part)) {
    let ways: &[(bool, bool)] = if cfg!(feature = "language-binding") { &[(false, true), (true, true), (true, false)] } else { &[(false, true), (true, true)] };
    for (shares, alone) in ways {
        println!("shares states: {shares}, looks each resource up: {alone}");
        testing::use_new_engine(*shares);
        #[cfg(feature = "language-binding")]
        engine::found::ALONE.with(|by| by.set(*alone));
        case(&Part::new());
    }
}

use data::BindingPriority::{Inherited, StyleTrigger, Template, Unset};

/// The first look at every property gives a property that follows a missing resource its default, over the value of a style.
#[test]
fn a_missing_resource_of_a_template_gives_the_default_over_a_style() {
    in_each_engine(|of| {
        of.style(None, &[(plain(), 10)]);
        of.follows(plain(), "first");
        of.is(plain(), 3, Unset, &[]);
        of.attach();
        of.is(plain(), 3, Template, &[]);
        // The resource comes and goes.
        resource(&of.root.resources(), "first", 1000);
        of.is(plain(), 1000, Template, &["DiffPlain 3 to 1000 Template"]);
        of.root.resources().remove(&"first".into());
        of.is(plain(), 3, Template, &["DiffPlain 1000 to 3 Template"]);
    });
}

/// With several of them each hides the rules of its own property alone, and is told before the rules of the others.
#[test]
fn missing_resources_of_a_template_come_before_the_rules_they_hide() {
    in_each_engine(|of| {
        of.style(None, &[(plain(), 10), (other(), 11), (inherited(), 12)]);
        of.control.set_value(inherited(), 9);
        of.follows(plain(), "first");
        of.follows(inherited(), "second");
        of.is(inherited(), 9, Inherited, &["DiffInherited 1 to 9 Inherited"]);
        of.attach();
        of.is(inherited(), 1, Template, &["DiffInherited 9 to 1 Template", "DiffOther 4 to 11 Style"]);
        of.is(plain(), 3, Template, &[]);
        of.is(other(), 11, data::BindingPriority::Style, &[]);
    });
}

/// The same for a value that the property would inherit, and the theme and the place of the element decide what the resource is.
#[test]
fn a_missing_resource_of_a_template_gives_the_default_over_an_inherited_value() {
    in_each_engine(|of| {
        of.style(None, &[(other(), 10)]);
        of.control.set_value(inherited(), 9);
        of.follows(inherited(), "first");
        of.is(inherited(), 9, Inherited, &["DiffInherited 1 to 9 Inherited"]);
        of.attach();
        of.is(inherited(), 1, Template, &["DiffInherited 9 to 1 Template", "DiffOther 4 to 10 Style"]);
        let has_theme = |variant: ThemeVariant| of.root.set_value(ThemeVariant::actual_theme_variant_property(), Some(variant));
        has_theme(ThemeVariant::light());
        for (variant, value) in [(ThemeVariant::light(), 1001), (ThemeVariant::dark(), 1002)] {
            let dictionary = ResourceDictionary::new();
            resource(&dictionary, "first", value);
            of.root.resources().set_theme_dictionary(variant, &dictionary);
        }
        of.is(inherited(), 1001, Template, &["DiffInherited 1 to 1001 Template"]);
        has_theme(ThemeVariant::dark());
        of.is(inherited(), 1002, Template, &["DiffInherited 1001 to 1002 Template"]);
        // Below another control, with a resource of its own.
        let near = Class2::new();
        resource(&near.resources(), "first", 1003);
        of.root.logical_children().add(near.clone().upcast::<StyledElement>());
        of.control.logical_children().remove(&of.part.clone().upcast::<StyledElement>());
        near.logical_children().add(of.part.clone().upcast::<StyledElement>());
        of.part.apply_styling();
        assert_eq!((of.part.get_value(inherited()), of.part.values().get_priority(inherited().as_property())), (1003, Template));
    });
}

/// A style that has nothing to do with the property brings the look all the same; an element without one has none.
#[test]
fn a_missing_resource_waits_for_the_first_look_at_every_property() {
    in_each_engine(|of| {
        of.follows(plain(), "first");
        of.attach();
        of.is(plain(), 3, Unset, &[]);
        of.style(None, &[(other(), 10)]);
        of.part.apply_styling();
        of.is(plain(), 3, Template, &["DiffOther 4 to 10 Style"]);
    });
}

/// An element that is styled already gets the default when a rule with several setters turns, and not when one with another property alone does.
#[test]
fn a_resource_that_is_missing_after_the_styles_came_waits_for_the_next_look() {
    in_each_engine(|of| {
        of.style(None, &[(inherited(), 20)]);
        of.style(Some("one"), &[(other(), 11)]);
        of.style(Some("two"), &[(other(), 12), (coerced(), 13)]);
        of.attach();
        of.is(inherited(), 20, data::BindingPriority::Style, &["DiffInherited 1 to 20 Style"]);
        of.follows(inherited(), "first");
        of.part.classes().add("one");
        of.is(inherited(), 20, data::BindingPriority::Style, &["DiffOther 4 to 11 StyleTrigger"]);
        of.part.classes().add("two");
        of.is(inherited(), 1, Template, &["DiffOther 11 to 12 StyleTrigger", "DiffCoerced 2 to 13 StyleTrigger", "DiffInherited 20 to 1 Template"]);
        of.is(other(), 12, StyleTrigger, &[]);
    });
}

/// Under a stronger rule it waits, and has its turn when that rule goes off or its style goes: also where a weaker rule gives the same value.
#[test]
fn a_missing_resource_of_a_template_waits_under_a_stronger_rule() {
    in_each_engine(|of| {
        of.style(None, &[(plain(), 10)]);
        of.style(Some("one"), &[(plain(), 10)]);
        of.part.classes().add("one");
        of.follows(plain(), "first");
        of.attach();
        of.is(plain(), 10, StyleTrigger, &["DiffPlain 3 to 10 StyleTrigger"]);
        of.part.classes().remove("one");
        of.is(plain(), 3, Template, &["DiffPlain 10 to 3 Template"]);
        of.part.classes().add("one");
        of.is(plain(), 10, StyleTrigger, &["DiffPlain 3 to 10 StyleTrigger"]);
        of.root.styles().remove_at(1);
        of.part.apply_styling();
        of.is(plain(), 3, Template, &["DiffPlain 10 to 3 Template"]);
    });
}

/// The stronger rule comes in the same step in which the look comes to the resource: the property is told once, with the value of the rule.
#[test]
fn a_rule_that_comes_before_a_missing_resource_of_a_template_is_told_once() {
    in_each_engine(|of| {
        of.part.classes().add("one");
        of.attach();
        of.follows(plain(), "first");
        of.is(plain(), 3, Unset, &[]);
        of.style(Some("one"), &[(plain(), 10)]);
        of.part.apply_styling();
        of.is(plain(), 10, StyleTrigger, &["DiffPlain 3 to 10 StyleTrigger"]);
        of.part.classes().remove("one");
        of.is(plain(), 3, Template, &["DiffPlain 10 to 3 Template"]);
    });
}

/// So does a binding that comes while the stronger rule gives the value: it begins when that rule goes off.
#[test]
fn a_binding_that_comes_under_a_rule_has_its_turn_when_the_rule_goes_off() {
    in_each_engine(|of| {
        resource(&of.root.resources(), "first", 1000);
        of.style(Some("one"), &[(plain(), 10)]);
        of.part.classes().add("one");
        of.attach();
        of.follows(plain(), "first");
        of.is(plain(), 10, StyleTrigger, &["DiffPlain 3 to 10 StyleTrigger"]);
        of.part.classes().remove("one");
        of.is(plain(), 1000, Template, &["DiffPlain 10 to 1000 Template"]);
        of.part.classes().add("one");
        of.is(plain(), 10, StyleTrigger, &["DiffPlain 1000 to 10 StyleTrigger"]);
    });
}

/// The same where the style goes that gave the property its value from the first look on.
#[test]
fn a_missing_resource_of_a_template_has_its_turn_when_the_only_style_goes() {
    in_each_engine(|of| {
        of.style(None, &[(other(), 11)]);
        of.style(Some("one"), &[(plain(), 3)]);
        of.part.classes().add("one");
        of.follows(plain(), "first");
        of.attach();
        of.is(plain(), 3, StyleTrigger, &["DiffOther 4 to 11 Style"]);
        of.root.styles().remove_at(1);
        of.part.apply_styling();
        of.is(plain(), 3, Template, &[]);
        resource(&of.root.resources(), "first", 1000);
        of.is(plain(), 1000, Template, &["DiffPlain 3 to 1000 Template"]);
    });
}

/// An element loses its last rules, and a handler of the first change writes a value: what is left of the look finds what its template gives.
#[test]
fn a_handler_does_not_end_the_values_of_a_template_when_the_last_rules_go() {
    in_each_engine(|of| {
        give(&of.part, other(), 30, false);
        give(&of.part, coerced(), 40, false);
        of.style(None, &[(coerced(), 13)]);
        of.style(Some("one"), &[(other(), 10)]);
        of.part.classes().add("one");
        of.attach();
        let told = ["DiffOther 4 to 30 Template", "DiffCoerced 2 to 40 Template", "DiffOther 30 to 10 StyleTrigger"];
        of.is(coerced(), 40, Template, &told);
        let part = of.part.to_weak();
        of.part
            .property_changed(move |change| {
                if let Some(part) = part.upgrade().filter(|_| change.property().id() == other().as_property().id()) {
                    part.set_value(plain(), 80);
                }
            })
            .detach();
        of.root.logical_children().remove(&of.control.clone().upcast::<StyledElement>());
        of.is(coerced(), 40, Template, &["DiffOther 10 to 30 Template", "DiffPlain 3 to 80 LocalValue"]);
    });
}

/// A handler that writes a value while the value of a template is told leaves that one the strongest: a weaker one of the template has no turn behind it.
#[test]
fn a_handler_does_not_have_the_weaker_value_of_a_template_win() {
    in_each_engine(|of| {
        give(&of.part, plain(), 30, false);
        give(&of.part, plain(), 40, false);
        of.style(Some("one"), &[(plain(), 10), (other(), 11)]);
        of.part.classes().add("one");
        of.attach();
        let told = ["DiffPlain 3 to 30 Template", "DiffPlain 30 to 40 Template", "DiffPlain 40 to 10 StyleTrigger", "DiffOther 4 to 11 StyleTrigger"];
        of.is(plain(), 10, StyleTrigger, &told);
        let part = of.part.to_weak();
        of.part
            .property_changed(move |change| {
                if let Some(part) = part.upgrade().filter(|_| change.property().id() == plain().as_property().id()) {
                    part.set_value(coerced(), 20);
                }
            })
            .detach();
        of.part.classes().remove("one");
        of.is(plain(), 40, Template, &["DiffPlain 10 to 40 Template", "DiffCoerced 2 to 20 LocalValue", "DiffOther 11 to 4 Unset"]);
    });
}

/// The expression of a setter that follows a resource is one the element has: it is the same for each question, and who ends it has the property keep its
/// value until a look at every property asks it, and from that one to the next.
#[test]
fn an_ended_expression_of_a_style_does_not_tell_its_resource() {
    in_each_engine(|of| {
        let resources = of.root.resources();
        resource(&resources, "first", 1000);
        of.style_of(None, plain(), "first");
        of.style(Some("one"), &[(other(), 11), (coerced(), 13)]);
        of.style(Some("two"), &[(other(), 12), (coerced(), 14)]);
        of.attach();
        of.is(plain(), 1000, data::BindingPriority::Style, &["DiffPlain 3 to 1000 Style"]);
        let ask = || expression_of(&of.part, plain().as_property()).expect("the style gives the value");
        let expression = ask();
        assert!(Rc::ptr_eq(&expression, &ask()));
        resource(&resources, "first", 1001);
        of.is(plain(), 1001, data::BindingPriority::Style, &["DiffPlain 1000 to 1001 Style"]);
        expression.dispose();
        resource(&resources, "first", 1002);
        of.is(plain(), 1001, data::BindingPriority::Style, &[]);
        of.part.classes().add("one");
        let told = ["DiffOther 4 to 11 StyleTrigger", "DiffCoerced 2 to 13 StyleTrigger", "DiffPlain 1001 to 1002 Style"];
        of.is(plain(), 1002, data::BindingPriority::Style, &told);
        resource(&resources, "first", 1003);
        of.is(plain(), 1002, data::BindingPriority::Style, &[]);
        of.part.classes().add("two");
        let told = ["DiffOther 11 to 12 StyleTrigger", "DiffCoerced 13 to 14 StyleTrigger", "DiffPlain 1002 to 1003 Style"];
        of.is(plain(), 1003, data::BindingPriority::Style, &told);
    });
}

/// A value set over that of a rule stays when the resource of a rule changes that does not give the property its value.
#[test]
fn a_current_value_stays_when_the_resource_of_a_weaker_rule_changes() {
    in_each_engine(|of| {
        let resources = of.root.resources();
        resource(&resources, "first", 1000);
        resource(&resources, "second", 1001);
        of.style_of(None, plain(), "first");
        of.style_of(Some("one"), plain(), "second");
        of.attach();
        of.is(plain(), 1000, data::BindingPriority::Style, &["DiffPlain 3 to 1000 Style"]);
        of.part.classes().add("one");
        of.is(plain(), 1001, StyleTrigger, &["DiffPlain 1000 to 1001 StyleTrigger"]);
        of.part.set_current_value(plain(), 60);
        of.is(plain(), 60, StyleTrigger, &["DiffPlain 1001 to 60 StyleTrigger"]);
        resource(&resources, "first", 1002);
        of.is(plain(), 60, StyleTrigger, &[]);
        resource(&resources, "second", 1003);
        of.is(plain(), 1003, StyleTrigger, &["DiffPlain 60 to 1003 StyleTrigger"]);
    });
}

/// A look over a value that was set over that of a rule gives the property the value of the next rule of the same priority, and that one is heard from then on.
#[test]
fn the_rule_that_follows_a_current_value_hears_its_resource() {
    in_each_engine(|of| {
        let resources = of.root.resources();
        resource(&resources, "first", 1000);
        resource(&resources, "second", 1001);
        of.style_of(None, plain(), "first");
        of.style_of(None, plain(), "second");
        of.style(Some("one"), &[(other(), 11), (coerced(), 13)]);
        of.attach();
        of.is(plain(), 1001, data::BindingPriority::Style, &["DiffPlain 3 to 1001 Style"]);
        of.part.set_current_value(plain(), 60);
        of.is(plain(), 60, data::BindingPriority::Style, &["DiffPlain 1001 to 60 Style"]);
        of.part.classes().add("one");
        let told = ["DiffOther 4 to 11 StyleTrigger", "DiffCoerced 2 to 13 StyleTrigger", "DiffPlain 60 to 1000 Style"];
        of.is(plain(), 1000, data::BindingPriority::Style, &told);
        resource(&resources, "second", 1002);
        of.is(plain(), 1000, data::BindingPriority::Style, &[]);
        resource(&resources, "first", 1003);
        of.is(plain(), 1003, data::BindingPriority::Style, &["DiffPlain 1000 to 1003 Style"]);
    });
}

/// The same where the stronger rule gives a plain value.
#[test]
fn a_weaker_rule_that_follows_a_current_value_hears_its_resource() {
    in_each_engine(|of| {
        let resources = of.root.resources();
        resource(&resources, "first", 1000);
        of.style_of(None, plain(), "first");
        of.style(None, &[(plain(), 10)]);
        of.style(Some("one"), &[(other(), 11), (coerced(), 13)]);
        of.attach();
        of.is(plain(), 10, data::BindingPriority::Style, &["DiffPlain 3 to 10 Style"]);
        of.part.set_current_value(plain(), 60);
        of.part.classes().add("one");
        let told = ["DiffPlain 10 to 60 Style", "DiffOther 4 to 11 StyleTrigger", "DiffCoerced 2 to 13 StyleTrigger", "DiffPlain 60 to 1000 Style"];
        of.is(plain(), 1000, data::BindingPriority::Style, &told);
        resource(&resources, "first", 1001);
        of.is(plain(), 1001, data::BindingPriority::Style, &["DiffPlain 1000 to 1001 Style"]);
    });
}

/// The same for a property that the elements below inherit: every value of it is one the element holds itself.
#[test]
fn the_rule_that_follows_a_current_value_of_an_inherited_property_hears_its_resource() {
    in_each_engine(|of| {
        let resources = of.root.resources();
        resource(&resources, "first", 1000);
        resource(&resources, "second", 1001);
        of.style_of(None, inherited(), "first");
        of.style_of(None, inherited(), "second");
        of.style(Some("one"), &[(other(), 11), (plain(), 13)]);
        of.attach();
        of.is(inherited(), 1001, data::BindingPriority::Style, &["DiffInherited 1 to 1001 Style"]);
        of.part.set_current_value(inherited(), 60);
        of.is(inherited(), 60, data::BindingPriority::Style, &["DiffInherited 1001 to 60 Style"]);
        of.part.classes().add("one");
        let told = ["DiffOther 4 to 11 StyleTrigger", "DiffPlain 3 to 13 StyleTrigger", "DiffInherited 60 to 1000 Style"];
        of.is(inherited(), 1000, data::BindingPriority::Style, &told);
        resource(&resources, "first", 1003);
        of.is(inherited(), 1003, data::BindingPriority::Style, &["DiffInherited 1000 to 1003 Style"]);
    });
}

/// The same where the weaker rule comes on after the value was set, and no resource was looked for until then.
#[test]
fn a_rule_that_comes_on_under_a_current_value_hears_its_resource() {
    in_each_engine(|of| {
        let resources = of.root.resources();
        resource(&resources, "first", 1000);
        of.style_of(Some("two"), plain(), "first");
        of.style(Some("one"), &[(plain(), 10)]);
        of.part.classes().add("one");
        of.attach();
        of.is(plain(), 10, StyleTrigger, &["DiffPlain 3 to 10 StyleTrigger"]);
        of.part.set_current_value(plain(), 60);
        of.part.classes().add("two");
        of.is(plain(), 1000, StyleTrigger, &["DiffPlain 10 to 60 StyleTrigger", "DiffPlain 60 to 1000 StyleTrigger"]);
        resource(&resources, "first", 1001);
        of.is(plain(), 1001, StyleTrigger, &["DiffPlain 1000 to 1001 StyleTrigger"]);
    });
}

/// A value set over that of a rule that is off by now is replaced by what the resource of that rule becomes: the property has no other giver.
#[test]
fn a_current_value_hears_the_resource_of_its_rule_that_is_off() {
    in_each_engine(|of| {
        let resources = of.root.resources();
        resource(&resources, "first", 1000);
        of.style_of(Some("one"), plain(), "first");
        of.attach();
        of.part.classes().add("one");
        of.part.set_current_value(plain(), 60);
        of.is(plain(), 60, StyleTrigger, &["DiffPlain 3 to 1000 StyleTrigger", "DiffPlain 1000 to 60 StyleTrigger"]);
        of.part.classes().remove("one");
        of.is(plain(), 60, StyleTrigger, &[]);
        resource(&resources, "first", 1001);
        of.is(plain(), 1001, StyleTrigger, &["DiffPlain 60 to 1001 StyleTrigger"]);
    });
}

/// A value at a weaker priority waits for its turn: the rule that gives the value goes on following its resource.
#[test]
fn a_weaker_value_does_not_stop_the_resource_of_the_rule_over_it() {
    in_each_engine(|of| {
        let resources = of.root.resources();
        resource(&resources, "first", 1000);
        of.style_of(Some("one"), plain(), "first");
        of.part.classes().add("one");
        of.attach();
        of.is(plain(), 1000, StyleTrigger, &["DiffPlain 3 to 1000 StyleTrigger"]);
        let weaker = of.part.set_value_with_priority(plain(), 200, Template).expect("a value that can end");
        of.is(plain(), 1000, StyleTrigger, &[]);
        resource(&resources, "first", 1001);
        of.is(plain(), 1001, StyleTrigger, &["DiffPlain 1000 to 1001 StyleTrigger"]);
        of.part.classes().remove("one");
        of.is(plain(), 200, Template, &["DiffPlain 1001 to 200 Template"]);
        weaker.dispose();
        of.is(plain(), 3, Unset, &["DiffPlain 200 to 3 Unset"]);
    });
}

/// The source of a rule that went off before it gave a value goes on: its first value is that of the property, and with the next one the property is looked
/// at, for which the rule gives nothing. When the rule comes on again the property has what the source gave last.
#[test]
fn a_source_whose_rule_is_off_gives_the_property_one_value() {
    in_each_engine(|of| {
        let source = LightweightSubject::<BoxedValue>::new();
        let selector = Selectors::of_type::<Class1>().class("one");
        of.root.styles().add(Style::with_setters(selector, [Setter::new_binding(plain().as_property(), Rc::new(source.clone()))]));
        of.part.classes().add("one");
        of.attach();
        of.part.classes().remove("one");
        of.is(plain(), 3, Unset, &[]);
        source.on_next(Rc::new(100));
        of.is(plain(), 100, StyleTrigger, &["DiffPlain 3 to 100 StyleTrigger"]);
        source.on_next(Rc::new(101));
        of.is(plain(), 3, Unset, &["DiffPlain 100 to 3 Unset"]);
        of.part.classes().add("one");
        of.is(plain(), 101, StyleTrigger, &["DiffPlain 3 to 101 StyleTrigger"]);
        source.on_next(Rc::new(102));
        source.on_next(Rc::new(103));
        of.is(plain(), 103, StyleTrigger, &["DiffPlain 101 to 102 StyleTrigger", "DiffPlain 102 to 103 StyleTrigger"]);
    });
}

/// The trace of a value says of a rule under a local value whether it is on now, not whether it was when a look came to it last.
#[test]
fn the_trace_of_a_value_says_whether_a_rule_under_a_local_value_is_on() {
    in_each_engine(|of| {
        of.style(Some("one"), &[(plain(), 10)]);
        of.attach();
        of.part.set_value(plain(), 90);
        let state = || {
            let trace = crate::diagnostics::PropertyValueTrace::read(&of.part, plain().as_property());
            let of_style = trace.contributors.iter().find(|one| one.priority == StyleTrigger).expect("the style sets the property");
            format!("{:?}", of_style.state)
        };
        assert_eq!(state(), "Inactive");
        of.part.classes().add("one");
        assert_eq!(state(), "Overridden");
        of.part.classes().remove("one");
        assert_eq!(state(), "Inactive");
    });
}

/// A value of a weaker entry that took over from one set by code gives way at the next look, also where its resource changed since.
#[test]
fn a_value_that_the_next_look_replaces_is_replaced_after_its_resource_changed() {
    in_each_engine(|of| {
        let resources = of.root.resources();
        resource(&resources, "first", 1000);
        of.style(Some("one"), &[(other(), 11), (coerced(), 13)]);
        of.follows(plain(), "first");
        give(&of.part, plain(), 300, false);
        of.attach();
        of.is(plain(), 300, Template, &["DiffPlain 3 to 300 Template"]);
        of.part.set_current_value(plain(), 60);
        resource(&resources, "first", 1001);
        resource(&resources, "first", 1002);
        of.is(plain(), 1002, Template, &["DiffPlain 300 to 60 Template", "DiffPlain 60 to 1001 Template", "DiffPlain 1001 to 1002 Template"]);
        of.part.classes().add("one");
        let told = ["DiffOther 4 to 11 StyleTrigger", "DiffCoerced 2 to 13 StyleTrigger", "DiffPlain 1002 to 300 Template"];
        of.is(plain(), 300, Template, &told);
    });
}

/// How many lists of templates were written out since the last call; none, where that is not a matter of the engine that shares states.
fn lists_written() -> u32 {
    let written = crate::property_store::ValueStore::take_lists_written();
    if engine::is_enabled() { written } else { 0 }
}

/// A part whose template gives it one value, and has it follow the control with another.
fn part_with_a_list() -> Part {
    let of = Part::of_template(|part| {
        part.set_template_value(plain(), 300);
        assert!(part.follow_templated_parent(other(), plain()), "a list has it");
    });
    of.is(plain(), 300, Template, &["DiffPlain 3 to 300 Template", "DiffOther 4 to 3 Template"]);
    lists_written();
    of
}

/// The values a template gives stay in their list while a rule stands over them. They are told where a look comes to the template when the rule goes, with
/// what the control has by then.
#[test]
fn a_rule_stands_over_the_values_of_a_template() {
    in_each_engine(|_| {
        let of = part_with_a_list();
        of.style(Some("one"), &[(other(), 11), (coerced(), 13), (plain(), 10)]);
        of.style(Some("two"), &[(plain(), 20)]);
        of.style(None, &[(plain(), 30)]);
        of.attach();
        of.is(plain(), 300, Template, &[]);
        let classes = of.part.classes();
        for value in [91, 92] {
            classes.add("one");
            let under = of.control.get_value(plain());
            let told = [format!("DiffOther {under} to 11 StyleTrigger"), "DiffCoerced 2 to 13 StyleTrigger".into(), "DiffPlain 300 to 10 StyleTrigger".into()];
            of.is(plain(), 10, StyleTrigger, &told.each_ref().map(String::as_str));
            // Nobody hears of the value under the rule.
            of.control.set_value(plain(), value);
            of.is(other(), 11, StyleTrigger, &[]);
            classes.add("two");
            of.is(plain(), 20, StyleTrigger, &["DiffPlain 10 to 20 StyleTrigger"]);
            classes.remove("one");
            let told = [format!("DiffOther 11 to {value} Template"), "DiffCoerced 13 to 2 Unset".into()];
            of.is(other(), value, Template, &told.each_ref().map(String::as_str));
            classes.remove("two");
            of.is(plain(), 300, Template, &["DiffPlain 20 to 300 Template"]);
        }
        of.control.set_value(plain(), 93);
        of.is(other(), 93, Template, &["DiffOther 92 to 93 Template"]);
        assert_eq!(lists_written(), 0);
    });
}

/// The same for a rule whose setter follows a resource, and where the resource changes meanwhile.
#[test]
fn a_rule_with_a_resource_stands_over_the_values_of_a_template() {
    in_each_engine(|_| {
        let of = part_with_a_list();
        let resources = of.root.resources();
        resource(&resources, "first", 1000);
        of.style_of(Some("one"), other(), "first");
        of.style(Some("one"), &[(plain(), 10)]);
        of.attach();
        for value in [1001, 1002] {
            of.part.classes().add("one");
            let told = ["DiffPlain 300 to 10 StyleTrigger".into(), format!("DiffOther 3 to {} StyleTrigger", value - 1)];
            of.is(other(), value - 1, StyleTrigger, &told.each_ref().map(String::as_str));
            resource(&resources, "first", value);
            of.is(other(), value, StyleTrigger, &[&format!("DiffOther {} to {value} StyleTrigger", value - 1)]);
            of.part.classes().remove("one");
            of.is(other(), 3, Template, &["DiffPlain 10 to 300 Template", &format!("DiffOther {value} to 3 Template")]);
        }
        assert_eq!(lists_written(), 0);
    });
}

/// Nobody can tell when the list is written out: also not while a rule stands over a value of it.
#[test]
fn a_list_is_written_out_under_a_rule() {
    in_each_engine(|_| {
        for asks_on in [false, true] {
            let of = part_with_a_list();
            of.style(Some("one"), &[(other(), 11), (plain(), 10)]);
            of.attach();
            of.part.classes().add("one");
            of.is(plain(), 10, StyleTrigger, &["DiffOther 3 to 11 StyleTrigger", "DiffPlain 300 to 10 StyleTrigger"]);
            if asks_on {
                of.part.get_expression(other().as_property());
            }
            of.is(other(), 11, StyleTrigger, &[]);
            of.control.set_value(plain(), 91);
            of.is(other(), 11, StyleTrigger, &[]);
            of.part.set_value(plain(), 90);
            of.is(plain(), 90, data::BindingPriority::LocalValue, &["DiffPlain 10 to 90 LocalValue"]);
            of.part.classes().remove("one");
            of.is(other(), 91, Template, &["DiffOther 11 to 91 Template"]);
            of.part.clear_value(plain());
            of.is(plain(), 300, Template, &["DiffPlain 90 to 300 Template"]);
            of.part.classes().add("one");
            of.is(plain(), 10, StyleTrigger, &["DiffOther 91 to 11 StyleTrigger", "DiffPlain 300 to 10 StyleTrigger"]);
            of.part.set_value(plain(), 90);
            of.part.clear_value(plain());
            of.is(plain(), 10, StyleTrigger, &["DiffPlain 10 to 90 LocalValue", "DiffPlain 90 to 10 StyleTrigger"]);
        }
    });
}

/// An animation, a local value and one that code sets have a say in a property of the list, among rules, while the control changes what the part follows: the
/// property is told what one with an entry for it is, and the list stays as it is.
#[test]
fn what_else_has_a_say_in_a_property_leaves_the_list_of_a_template() {
    use data::BindingPriority::{Animation, LocalValue};
    // Where a frame has its place among the rules, and where a rule comes over a value that code set, the element is told by looks, which take entries.
    let run = |list: bool, by_looks: bool| {
        let of = Part::of_template(|part| {
            give(part, plain(), 300, list);
            if !(list && part.follow_templated_parent(other(), plain())) {
                assert!(!list, "a list has it");
                let binding = data::TemplateBinding::default();
                binding.set_property(Some(plain().as_property()));
                let _ = part.bind_binding(other().as_property(), &binding);
            }
        });
        of.style(Some("one"), &[(other(), 11), (plain(), 10)]);
        of.style(None, &[(plain(), 30), (other(), 31)]);
        of.attach();
        lists_written();
        let mut all = vec![of.told.take()];
        let (classes, control) = (of.part.classes(), &of.control);
        let mut value = 90;
        for property in [plain(), other()] {
            for priority in [Animation, LocalValue].into_iter().chain(by_looks.then_some(StyleTrigger)) {
                for changes in 0..8 {
                    value += 1;
                    let given = of.part.set_value_with_priority(property, value, priority);
                    if changes & 1 != 0 {
                        classes.add("one");
                    }
                    if changes & 2 != 0 {
                        control.set_value(plain(), value + 100);
                    }
                    if changes & 4 != 0 {
                        classes.remove("one");
                    }
                    all.push(vec![format!("{} {:?}", of.part.get_value(property), of.part.values().get_boxed_base_value(property.as_property()).map(|base| (*base).downcast_ref::<i32>().copied()))]);
                    match given {
                        Some(given) => given.dispose(),
                        None => of.part.clear_value(property),
                    }
                    control.set_value(plain(), value + 200);
                    classes.remove("one");
                    // A value set over it stays until something replaces it.
                    of.part.set_current_value(property, value + 300);
                    if changes & 1 != 0 {
                        control.set_value(plain(), value + 400);
                    }
                    if by_looks && changes & 2 != 0 {
                        classes.add("one");
                    }
                    classes.remove("one");
                    of.part.clear_value(property);
                    all.push(of.told.take());
                    all.push(vec![format!("{} {:?}", of.part.get_value(property), of.part.values().get_priority(property.as_property()))]);
                }
            }
        }
        (all, lists_written())
    };
    in_each_engine(|_| {
        for by_looks in [false, true] {
            let ((entries, _), (list, written)) = (run(false, by_looks), run(true, by_looks));
            for (at, (entries, list)) in entries.iter().zip(&list).enumerate() {
                assert_eq!(entries, list, "at {at}");
            }
            assert!(by_looks || written == 0, "the list was written out");
        }
    });
}

/// The states of an element come and go beside a transition that runs: its property has the value of that, the others are told as ever, and nothing needs
/// a look at every value. One that rests has no say, and one that runs stays when the styles of the element go.
#[test]
fn rules_come_and_go_beside_a_transition() {
    use crate::property_store::TransitionRun;
    use data::BindingPriority::Animation;
    in_each_engine(|_| {
        let of = part_with_a_list();
        of.style(Some("one"), &[(other(), 11), (plain(), 10)]);
        of.style(Some("two"), &[(coerced(), 12)]);
        of.attach();
        let (runs, rests) = (TransitionRun::new(plain()), TransitionRun::new(other()));
        let object: &FerroObject = (*of.part).upcast();
        rests.begins(object, 400);
        rests.ends(object);
        runs.begins(object, 500);
        let told = ["DiffOther 3 to 400 Animation", "DiffOther 400 to 3 Template", "DiffPlain 300 to 500 Animation"];
        of.is(plain(), 500, Animation, &told);
        crate::property_store::take_going_counts();
        of.part.classes().add("one");
        of.is(plain(), 500, Animation, &["DiffOther 3 to 11 StyleTrigger"]);
        assert_eq!(of.part.get_base_value(plain()), Some(10));
        runs.goes_on(object, 501);
        of.part.classes().add("two");
        of.is(plain(), 501, Animation, &["DiffPlain 500 to 501 Animation", "DiffCoerced 2 to 12 StyleTrigger"]);
        of.part.classes().remove("two");
        of.is(plain(), 501, Animation, &["DiffCoerced 12 to 2 Unset"]);
        assert_eq!(crate::property_store::take_going_counts()[2], 0, "looks at all");
        of.root.logical_children().clear();
        of.is(plain(), 501, Animation, &["DiffOther 11 to 3 Template"]);
        assert_eq!(of.part.get_base_value(plain()), Some(300));
        runs.ends(object);
        of.is(plain(), 300, Template, &["DiffPlain 501 to 300 Template"]);
        assert_eq!(lists_written(), 0);
    });
}

/// A value set over that of a template stays at every look, as the entry it was set over is still the one that gives the property a value: the element goes
/// from state to state without a look at all its values. A rule for the property is another entry, and replaces it.
#[test]
fn a_current_value_over_that_of_a_template_needs_no_look() {
    in_each_engine(|of| {
        of.style(Some("one"), &[(other(), 11)]);
        of.style(Some("two"), &[(plain(), 10)]);
        give(&of.part, plain(), 300, false);
        of.attach();
        of.is(plain(), 300, Template, &["DiffPlain 3 to 300 Template"]);
        of.part.set_current_value(plain(), 60);
        of.is(plain(), 60, Template, &["DiffPlain 300 to 60 Template"]);
        crate::property_store::take_going_counts();
        of.part.classes().add("one");
        of.is(plain(), 60, Template, &["DiffOther 4 to 11 StyleTrigger"]);
        of.part.classes().remove("one");
        of.is(plain(), 60, Template, &["DiffOther 11 to 4 Unset"]);
        assert_eq!(crate::property_store::take_going_counts()[2], 0, "looks at all");
        of.part.classes().add("two");
        of.is(plain(), 10, StyleTrigger, &["DiffPlain 60 to 10 StyleTrigger"]);
        of.part.classes().remove("two");
        of.is(plain(), 300, Template, &["DiffPlain 10 to 300 Template"]);
    });
}

/// The same for a value that took over from one set by `set_current_value`, while it is the strongest that a look finds.
#[test]
fn a_value_that_took_over_from_a_current_value_needs_no_look() {
    in_each_engine(|of| {
        let source = LightweightSubject::<i32>::new();
        let _binding = of.part.bind(plain(), Rc::new(source.clone()), Template);
        source.on_next(20);
        of.style(Some("one"), &[(other(), 11)]);
        of.attach();
        of.part.set_current_value(plain(), 60);
        source.on_next(30);
        let told = ["DiffPlain 3 to 20 Template", "DiffPlain 20 to 60 Template", "DiffPlain 60 to 30 Template"];
        of.is(plain(), 30, Template, &told);
        crate::property_store::take_going_counts();
        of.part.classes().add("one");
        of.is(plain(), 30, Template, &["DiffOther 4 to 11 StyleTrigger"]);
        of.part.classes().remove("one");
        of.is(plain(), 30, Template, &["DiffOther 11 to 4 Unset"]);
        assert_eq!(crate::property_store::take_going_counts()[2], 0, "looks at all");
    });
}

/// The values of a template are told in their order, also the one over which a rule stands whose binding gives nothing.
#[test]
fn values_of_a_template_are_told_in_order_where_a_rule_gives_none() {
    in_each_engine(|of| {
        give(&of.part, other(), 40, false);
        give(&of.part, plain(), 30, false);
        let source = LightweightSubject::<BoxedValue>::new();
        let selector = Selectors::of_type::<Class1>().class("one");
        of.root.styles().add(Style::with_setters(selector, [Setter::new_binding(other().as_property(), Rc::new(source.clone()))]));
        of.style(Some("one"), &[(plain(), 10), (other(), 11)]);
        of.part.classes().add("one");
        of.attach();
        let told = ["DiffOther 4 to 40 Template", "DiffPlain 3 to 30 Template", "DiffPlain 30 to 10 StyleTrigger", "DiffOther 40 to 11 StyleTrigger"];
        of.is(other(), 11, StyleTrigger, &told);
        of.root.styles().remove_at(1);
        of.is(other(), 40, Template, &["DiffOther 11 to 40 Template", "DiffPlain 10 to 30 Template"]);
    });
}

/// A handler changes the source of a weaker value while the rule over it is about to be told: the property goes to the value of the rule at once.
#[test]
fn a_source_that_a_handler_changes_does_not_come_before_the_rule_that_is_told_next() {
    in_each_engine(|of| {
        let source = LightweightSubject::<i32>::new();
        let _binding = of.part.bind(plain(), Rc::new(source.clone()), Template);
        source.on_next(20);
        of.style(Some("one"), &[(other(), 11), (plain(), 10)]);
        of.attach();
        let handler = source.clone();
        of.part
            .property_changed(move |change| {
                if change.property().id() == other().as_property().id() {
                    handler.on_next(30);
                }
            })
            .detach();
        of.is(plain(), 20, Template, &["DiffPlain 3 to 20 Template"]);
        of.part.classes().add("one");
        of.is(plain(), 10, StyleTrigger, &["DiffOther 4 to 11 StyleTrigger", "DiffPlain 20 to 10 StyleTrigger"]);
    });
}

/// The expression of a template that a rule ended is not begun when a weaker rule goes: it would go on with what it found, also out of the tree.
#[test]
fn a_weaker_rule_that_goes_does_not_begin_the_resource_of_a_template() {
    in_each_engine(|of| {
        resource(&of.root.resources(), "second", 1000);
        of.style_of(None, plain(), "first");
        of.style(Some("one"), &[(plain(), 10)]);
        of.follows(plain(), "second");
        of.attach();
        of.is(plain(), 1000, Template, &["DiffPlain 3 to 1000 Template"]);
        of.part.classes().add("one");
        of.root.styles().remove_at(0);
        of.is(plain(), 10, StyleTrigger, &["DiffPlain 1000 to 10 StyleTrigger"]);
        of.root.logical_children().remove(&of.control.clone().upcast::<StyledElement>());
        of.is(plain(), 3, Template, &["DiffPlain 10 to 3 Template"]);
    });
}

/// An element that notes each change of a value it is told of, also of one under an animation, and that begins its transition again there, as an element does
/// whose brush is on the way to another one.
#[repr(C)]
struct Moving {
    base: StyledElement,
    told: RefCell<Vec<String>>,
    again: RefCell<Option<Rc<crate::property_store::TransitionRun<i32>>>>,
}

ferro_class!(Moving: StyledElement);
ferro_impl_classes!(Moving: StyledElementImpl);

#[crate::ferro_override]
impl FerroObjectImpl for Moving {
    fn on_property_changed_core(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        if (0..4).any(|index| int_property(index).as_property().id() == change.property().id()) {
            let (name, value, is_under) = (change.property().name(), change.get_new_value::<i32>(), !change.is_effective_value_change());
            this.told.borrow_mut().push(format!("{name} {value} {:?}{}", change.priority(), if is_under { " (base)" } else { "" }));
            let again = this.again.borrow().clone().filter(|_| is_under && change.property().id() == plain().as_property().id());
            if let Some(again) = again {
                again.begins(this.upcast(), value + 1000);
            }
        }
        Self::parent_on_property_changed_core(this, change);
    }
}

/// Rules turn while a transition of their property runs, as those of a button that is let go before its brush is that of the pressed one: what comes under the
/// transition is told, and the property is not looked at for it. For an element whose template gives the property a value in its list, for one with a frame, and
/// for one with neither. One of the two transitions begins where its property has no value.
#[test]
fn rules_that_turn_under_a_transition_tell_the_value_under_it() {
    use crate::property_store::{TransitionRun, ValueStore};
    use data::BindingPriority::Animation;
    let run = |given: usize, again: bool| {
        let (root, control) = (TestRoot::new(), Class2::new());
        let part = instantiate(Moving { base: StyledElement::construct(), told: RefCell::default(), again: RefCell::default() });
        if given == 1 {
            part.set_template_value(plain(), 300);
        }
        let _given = (given == 2).then(|| part.set_value_with_priority(plain(), 40, Template));
        control.logical_children().add(part.clone().upcast::<StyledElement>());
        part.set_templated_parent(control.clone().upcast::<FerroObject>());
        let of = |class: &str| Selectors::of_type::<Moving>().class(class);
        root.styles().add(Style::with_setters(Selectors::of_type::<Moving>(), [Setter::new(plain(), 30)]));
        root.styles().add(Style::with_setters(of("one"), [Setter::new(other(), 11), Setter::new(plain(), 10)]));
        root.styles().add(Style::with_setters(of("two"), [Setter::new(plain(), 20)]));
        root.logical_children().add(control.clone().upcast::<StyledElement>());
        part.apply_styling();
        let object: &FerroObject = (*part).upcast();
        let (first, second) = (TransitionRun::new(plain()), TransitionRun::new(other()));
        first.begins(object, 500);
        second.begins(object, 600);
        part.again.replace(again.then(|| first.clone()));
        part.told.take();
        ValueStore::take_looks();
        crate::property_store::take_going_counts();
        let mut all = Vec::new();
        for (class, comes) in [("one", true), ("two", true), ("one", false), ("two", false), ("two", true), ("one", true), ("two", false), ("one", false)] {
            if comes { part.classes().add(class) } else { let _ = part.classes().remove(class); }
            let bases = [plain(), other()].map(|property| part.values().get_boxed_base_value(property.as_property()).map(|base| (*base).downcast_ref::<i32>().copied()));
            assert_eq!(part.values().get_priority(plain().as_property()), Animation);
            all.push(format!("{class} {comes}: {:?}, {} {bases:?}", part.told.take(), part.get_value(plain())));
        }
        let looks = (ValueStore::take_looks(), crate::property_store::take_going_counts()[2]);
        first.ends(object);
        second.ends(object);
        all.push(format!("{:?}, {} {}", part.told.take(), part.get_value(plain()), part.get_value(other())));
        (all, looks)
    };
    for (given, again) in [(0, false), (1, false), (2, false), (0, true), (1, true), (2, true)] {
        testing::use_new_engine(false);
        let (frames, _) = run(given, again);
        testing::use_new_engine(true);
        let (rules, looks) = run(given, again);
        assert_eq!(rules, frames, "{given}, {again}");
        assert!(frames[0].contains("DiffPlain 10 StyleTrigger (base)") && frames[0].contains("DiffOther 11 StyleTrigger (base)"), "{}", frames[0]);
        assert_eq!(looks, (0, 0), "looks at a property, and at all: {given}, {again}");
    }
}

/// The last rules of an element go, and come again: a value they gave ends without a look at its property where nothing else gives one, and what else the element
/// has for the property takes over as with the engine of the original.
#[test]
fn values_that_end_with_the_last_rules_are_told_without_a_look() {
    use crate::property_store::ValueStore;
    let besides: [(&str, fn(&Part)); 5] = [
        ("nothing", |_| {}),
        ("a value of the template", |of| { let _ = of.part.set_value_with_priority(coerced(), 20, Template); }),
        ("a value set over that of the rule", |of| of.part.set_current_value(coerced(), 30)),
        ("a local value", |of| of.part.set_value(coerced(), 40)),
        ("an animation", |of| { let _ = of.part.set_value_with_priority(coerced(), 45, data::BindingPriority::Animation); }),
    ];
    for (beside, give) in besides {
        let seen = RefCell::new(Vec::new());
        in_each_engine(|of| {
            of.control.set_value(inherited(), 9);
            of.style(None, &[(coerced(), 12), (inherited(), 13), (plain(), 10)]);
            of.attach();
            give(of);
            let now = || {
                let values = [coerced(), inherited(), plain()].map(|property| (of.part.get_value(property), of.part.values().get_priority(property.as_property())));
                (of.told.take(), values)
            };
            let mut all = vec![now()];
            ValueStore::take_looks();
            crate::property_store::take_going_counts();
            of.part.invalidate_styles(false);
            let looks = (ValueStore::take_looks(), crate::property_store::take_going_counts()[2]);
            all.push(now());
            of.part.apply_styling();
            all.push(now());
            seen.borrow_mut().push((all, looks));
        });
        let seen = seen.into_inner();
        for (all, looks) in &seen[1..] {
            assert_eq!(*all, seen[0].0, "{beside}");
            if beside == "nothing" {
                assert_eq!(*looks, (0, 0), "looks at a property, and at all");
            }
        }
        assert_eq!(seen[0].0[1].1[1..], [(9, Inherited), (3, Unset)], "{beside}");
    }
}

/// An element makes an entry of its own for each source of a style when the setter is asked, and the source begins then: what a handler of a value before it
/// did, or another source, is found as with the engine of the original. Each entry takes one look at those that are there.
#[test]
fn the_sources_of_a_style_begin_at_their_places() {
    let steps: [(&str, fn(&Part)); 5] = [
        ("nothing", |_| {}),
        ("the styles go", |of| of.root.styles().clear()),
        ("a class with a stronger style", |of| of.part.classes().add("one")),
        ("a local value of the last property", |of| of.part.set_value(other(), 40)),
        ("the element goes", |of| of.root.logical_children().clear()),
    ];
    let mut differ = Vec::new();
    for (step, take) in steps {
        // The engine of the original passes over the setter after a source that has ended (DEVIATIONS.md), so that is the last one.
        for ended in [None, Some((other(), 14))] {
            let ends = ended.map_or("none", |(property, _)| property.as_property().name());
            let seen = RefCell::new(Vec::new());
            in_each_engine(|of| {
                crate::property_store::take_entries_lent();
                let all = begin_three_sources(of, take, ended.map(|(_, value)| value));
                if engine::is_enabled() && step == "nothing" && ended.is_none() {
                    assert_eq!(crate::property_store::take_entries_lent(), 6, "three sources that began twice");
                }
                seen.borrow_mut().push(all);
            });
            let seen = seen.into_inner();
            // A source that has ended begins anew each time it is asked for its value, however often that is.
            let once = |all: &[Begun]| -> Vec<Begun> {
                let of_ended = |line: &str| line.split(' ').next() == Some(ends);
                all.iter()
                    .map(|(told, begun, values)| {
                        let first = |at: usize| !of_ended(&begun[at]) || !begun[..at].contains(&begun[at]);
                        (told.clone(), (0..begun.len()).filter(|at| first(*at)).map(|at| begun[at].clone()).collect(), *values)
                    })
                    .collect()
            };
            for ours in &seen[1..] {
                if once(&seen[0]) != once(ours) {
                    differ.push(format!("{step}, {ends} ends: {:?} originally, {ours:?} here", seen[0]));
                }
            }
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

/// What an element was told, which sources began and ended, and the values of the three properties with their priorities.
type Begun = (Vec<String>, Vec<String>, [(i32, data::BindingPriority); 3]);

/// A style with three sources comes to the part, and `take` is done when the first of them has given its value: what is seen then, out of the tree and
/// back in it. The source that gives `ends` has ended with it.
fn begin_three_sources(of: &Part, take: fn(&Part), ends: Option<i32>) -> Vec<Begun> {
    let begun: Rc<RefCell<Vec<String>>> = Rc::default();
    let source = |property: &'static StyledProperty<i32>, value: i32| {
        let (log, name) = (begun.clone(), property.as_property().name());
        let source = Observable::create(move |observer: Rc<dyn IObserver<BoxedValue>>| {
            log.borrow_mut().push(format!("{name} begins"));
            observer.on_next(Rc::new(value));
            if ends == Some(value) {
                observer.on_completed();
            }
            let log = log.clone();
            Disposable::create(move || log.borrow_mut().push(format!("{name} ends")))
        });
        Setter::new_binding(property.as_property(), source)
    };
    let selector = Selectors::of_type::<Class1>();
    of.root.styles().add(Style::with_setters(selector, [source(coerced(), 12), source(inherited(), 13), source(other(), 14)]));
    of.style(Some("one"), &[(inherited(), 23)]);
    let (weak, met) = (of.part.downgrade(), Cell::new(false));
    let (root, control, told) = (of.root.clone(), of.control.clone(), of.told.clone());
    of.part.property_changed(move |change| {
        if change.property().id() == coerced().as_property().id() && !met.replace(true) {
            take(&Part { root: root.clone(), control: control.clone(), part: weak.upgrade().unwrap(), told: told.clone() });
        }
    })
    .detach();
    of.attach();
    let now = || {
        let values = [coerced(), inherited(), other()].map(|property| (of.part.get_value(property), of.part.values().get_priority(property.as_property())));
        (of.told.take(), begun.take(), values)
    };
    let mut all = vec![now()];
    of.part.invalidate_styles(false);
    all.push(now());
    of.part.apply_styling();
    all.push(now());
    all
}

/// A local value takes the place of one that was set over the value of an animation, and the animation is asked again by the next look at every property.
#[test]
fn an_animation_gives_its_value_again_before_the_rules_that_come_with_the_look() {
    in_each_engine(|of| {
        of.style(Some("one"), &[(coerced(), 12), (other(), 13)]);
        of.attach();
        of.part.set_value(plain(), 80);
        let _runs = of.part.set_value_with_priority(plain(), 200, data::BindingPriority::Animation);
        of.part.set_current_value(plain(), 60);
        // It comes under the animation, and nobody hears of it.
        of.part.set_value(plain(), 81);
        let told = ["DiffPlain 3 to 80 LocalValue", "DiffPlain 80 to 200 Animation", "DiffPlain 200 to 60 Animation"];
        of.is(plain(), 60, data::BindingPriority::Animation, &told);
        of.part.classes().add("one");
        let told = ["DiffPlain 60 to 200 Animation", "DiffCoerced 2 to 12 StyleTrigger", "DiffOther 4 to 13 StyleTrigger"];
        of.is(plain(), 200, data::BindingPriority::Animation, &told);
    });
}

/// A rule ends the expression of the weaker one, also where an animation was over the value of that one before: out of the tree it begins anew.
#[test]
fn an_animation_that_ended_does_not_keep_the_resource_of_a_weaker_rule() {
    in_each_engine(|of| {
        resource(&of.root.resources(), "first", 1000);
        let theme = ControlTheme::for_type::<Class1>();
        theme.add(Setter::new_binding_base(plain().as_property(), Rc::new(ResourceBinding("first"))));
        of.part.set_theme(theme);
        of.style_of(Some("one"), plain(), "second");
        of.attach();
        of.is(plain(), 1000, data::BindingPriority::Style, &["DiffPlain 3 to 1000 Style"]);
        of.part.set_value_with_priority(plain(), 200, data::BindingPriority::Animation).expect("a value that can end").dispose();
        of.is(plain(), 1000, data::BindingPriority::Style, &["DiffPlain 1000 to 200 Animation", "DiffPlain 200 to 1000 Style"]);
        of.part.classes().add("one");
        of.is(plain(), 3, StyleTrigger, &["DiffPlain 1000 to 3 StyleTrigger"]);
        of.root.logical_children().remove(&of.control.clone().upcast::<StyledElement>());
        of.is(plain(), 3, data::BindingPriority::Style, &[]);
    });
}

/// A binding that waited under a rule begins when that rule goes off, and code of its source gives the element a value at a priority it had none of: the
/// element gets a frame while it is on its way to its next state.
#[test]
fn a_binding_that_gives_the_element_another_value_as_it_begins() {
    in_each_engine(|of| {
        let part = of.part.downgrade();
        let source = Observable::create(move |observer: Rc<dyn IObserver<i32>>| {
            if let Some(part) = part.upgrade() {
                let _ = part.set_value_with_priority(coerced(), 20, data::BindingPriority::Style);
            }
            observer.on_next(1000);
            Disposable::empty()
        });
        of.style(Some("one"), &[(other(), 11), (plain(), 10)]);
        of.part.classes().add("one");
        of.attach();
        let _binding = of.part.bind(plain(), source, Template);
        of.is(plain(), 10, StyleTrigger, &["DiffOther 4 to 11 StyleTrigger", "DiffPlain 3 to 10 StyleTrigger"]);
        of.part.classes().remove("one");
        of.told.take();
        of.is(plain(), 1000, Template, &[]);
        of.is(coerced(), 20, data::BindingPriority::Style, &[]);
        of.is(other(), 4, Unset, &[]);
    });
}

/// The same where the code of the source gives the element a class: the style of that class is on when all is told, and not the state the element was going to.
#[test]
fn a_binding_that_gives_the_element_a_class_as_it_begins() {
    in_each_engine(|of| {
        let part = of.part.downgrade();
        let source = Observable::create(move |observer: Rc<dyn IObserver<i32>>| {
            part.upgrade().into_iter().for_each(|part| part.classes().add("two"));
            observer.on_next(1000);
            Disposable::empty()
        });
        of.style(Some("one"), &[(other(), 11), (plain(), 10)]);
        of.style(Some("two"), &[(coerced(), 13)]);
        of.part.classes().add("one");
        of.attach();
        let _binding = of.part.bind(plain(), source, Template);
        of.part.classes().remove("one");
        of.told.take();
        of.is(plain(), 1000, Template, &[]);
        of.is(coerced(), 13, StyleTrigger, &[]);
        of.is(other(), 4, Unset, &[]);
    });
}

/// A binding that has no value leaves the property to the weaker rule, and the value is told where the look comes to that rule.
#[test]
fn a_binding_without_a_value_leaves_the_property_to_the_place_of_the_weaker_rule() {
    in_each_engine(|of| {
        of.style(None, &[(other(), 20), (plain(), 30)]);
        of.style(Some("one"), &[(other(), 11), (plain(), 10)]);
        of.part.classes().add("one");
        of.attach();
        let _binding = of.part.bind(plain(), Observable::create(|_: Rc<dyn IObserver<i32>>| Disposable::empty()), Template);
        of.told.take();
        of.part.classes().remove("one");
        of.is(plain(), 30, data::BindingPriority::Style, &["DiffOther 11 to 20 Style", "DiffPlain 10 to 30 Style"]);
    });
}

/// A handler that reads a value whose change is told after its own reads the one from before, and the layout does not keep that one.
#[test]
fn a_size_that_a_handler_read_before_its_change_was_told_is_the_new_one_after() {
    in_each_engine(|of| {
        let element = Layoutable::new();
        let sizes = [Layoutable::min_width_property(), Layoutable::min_height_property(), Layoutable::max_width_property()];
        let setters = sizes.into_iter().zip([40.0, 8.0, 90.0]).map(|(property, value)| Setter::new(property, value));
        of.root.styles().add(Style::with_setters(Selectors::of_type::<Layoutable>().class("on"), setters));
        let now = |element: &Layoutable| [element.min_width(), element.min_height(), element.max_width()];
        let seen: Rc<RefCell<Vec<[f64; 3]>>> = Rc::default();
        for property in sizes {
            let (log, weak) = (seen.clone(), element.downgrade());
            element.property_changed_for(property.as_property().id(), move |_| log.borrow_mut().push(now(&weak.upgrade().unwrap()))).detach();
        }
        of.root.logical_children().add(element.clone().upcast::<StyledElement>());
        element.apply_styling();
        element.classes().add("on");
        assert_eq!(now(&element), [40.0, 8.0, 90.0]);
        assert_eq!(seen.take(), [[40.0, 0.0, f64::INFINITY], [40.0, 8.0, f64::INFINITY], [40.0, 8.0, 90.0]]);
        element.classes().remove("on");
        assert_eq!(now(&element), [0.0, 0.0, f64::INFINITY]);
        assert_eq!(seen.take().last(), Some(&[0.0, 0.0, f64::INFINITY]));
    });
}

/// A handler that sets a value over one of a style, while the values of the rules are told, leaves those that follow to be told: also one that follows a
/// resource, which the element keeps by itself from then on.
#[test]
fn a_handler_that_sets_a_value_over_a_style_leaves_the_others_to_be_told() {
    in_each_engine(|of| {
        let resources = of.root.resources();
        resource(&resources, "first", 1000);
        resource(&resources, "second", 1001);
        of.style_of(None, other(), "second");
        of.style(None, &[(coerced(), 13)]);
        of.style_of(None, plain(), "first");
        let part = of.part.downgrade();
        of.part
            .property_changed(move |change| {
                if let Some(part) = part.upgrade().filter(|_| change.property().id() == coerced().as_property().id()) {
                    part.set_current_value(plain(), 60);
                }
            })
            .detach();
        of.attach();
        let told = ["DiffPlain 3 to 1000 Style", "DiffCoerced 2 to 13 Style", "DiffPlain 1000 to 60 Style", "DiffOther 4 to 1001 Style"];
        of.is(other(), 1001, data::BindingPriority::Style, &told);
        resource(&resources, "second", 1002);
        of.is(other(), 1002, data::BindingPriority::Style, &["DiffOther 1001 to 1002 Style"]);
    });
}

/// Who listened to the element before its styles came hears of a resource before them, and who came later after them.
#[test]
fn the_styles_hear_of_a_resource_at_their_place_among_those_who_listen() {
    in_each_engine(|of| {
        of.follows(plain(), "first");
        of.style_of(None, other(), "first");
        of.attach();
        of.follows(coerced(), "first");
        of.told.take();
        resource(&of.root.resources(), "first", 40);
        let told = ["DiffPlain 3 to 40 Template", "DiffOther 4 to 40 Style", "DiffCoerced 2 to 40 Template"];
        of.is(plain(), 40, Template, &told);
        for (variant, value) in [(ThemeVariant::light(), 41), (ThemeVariant::dark(), 42)] {
            let dictionary = ResourceDictionary::new();
            resource(&dictionary, "first", value);
            of.root.resources().set_theme_dictionary(variant, &dictionary);
        }
        of.root.resources().remove(&"first".into());
        of.root.set_value(ThemeVariant::actual_theme_variant_property(), Some(ThemeVariant::light()));
        of.told.take();
        of.root.set_value(ThemeVariant::actual_theme_variant_property(), Some(ThemeVariant::dark()));
        let told = ["DiffPlain 41 to 42 Template", "DiffOther 41 to 42 Style", "DiffCoerced 41 to 42 Template"];
        of.is(plain(), 42, Template, &told);
    });
}

/// Styles that an element gets anew hear of a resource after all who listened by then.
#[test]
fn styles_that_come_anew_hear_of_a_resource_after_those_who_listen() {
    in_each_engine(|of| {
        of.style_of(None, other(), "first");
        of.attach();
        of.follows(plain(), "first");
        of.told.take();
        resource(&of.root.resources(), "first", 40);
        of.is(plain(), 40, Template, &["DiffOther 4 to 40 Style", "DiffPlain 3 to 40 Template"]);
        of.root.logical_children().remove(&of.control.clone().upcast::<StyledElement>());
        of.attach();
        of.told.take();
        resource(&of.root.resources(), "first", 41);
        of.is(plain(), 41, Template, &["DiffPlain 40 to 41 Template", "DiffOther 40 to 41 Style"]);
    });
}

/// Who begins to listen while the styles are told of a resource hears of the next change.
#[test]
fn who_listens_because_a_style_changed_hears_of_the_next_change() {
    in_each_engine(|of| {
        of.style_of(None, other(), "first");
        of.attach();
        let (part, calls) = (of.part.downgrade(), Rc::new(Cell::new(None)));
        let heard = calls.clone();
        of.part
            .property_changed(move |change| {
                if heard.get().is_none() && change.property().id() == other().as_property().id() {
                    heard.set(Some(0));
                    let calls = heard.clone();
                    let count = move |_: &crate::controls::ResourcesChangedEventArgs| calls.set(calls.get().map(|calls| calls + 1));
                    part.upgrade().iter().for_each(|part| { part.add_resources_changed_handler(Rc::new(count.clone())); });
                }
            })
            .detach();
        resource(&of.root.resources(), "first", 1000);
        assert_eq!(calls.get(), Some(0));
        resource(&of.root.resources(), "first", 1001);
        assert_eq!(calls.get(), Some(1));
    });
}

/// A handler that hears of a property before the activators of the styles do gives the element a class: the rule that asks for both is on from then on.
#[test]
fn a_class_that_comes_while_a_property_is_told_finds_its_new_value() {
    in_each_engine(|of| {
        let selector = Selectors::of_type::<Class1>().property_equals(plain(), 10).class("one");
        of.root.styles().add(Style::with_setters(selector, [Setter::new(other(), 11)]));
        let (part, seen) = (of.part.downgrade(), Rc::new(Cell::new(0)));
        let sees = seen.clone();
        of.part
            .property_changed(move |change| {
                if let Some(part) = part.upgrade().filter(|_| change.property().id() == plain().as_property().id()) {
                    part.classes().set("one", change.get_new_value::<i32>() == 10);
                    sees.set(part.get_value(other()));
                }
            })
            .detach();
        of.attach();
        for (value, found) in [(10, 11), (9, 4), (10, 11)] {
            of.part.set_value(plain(), value);
            assert_eq!(seen.get(), found);
        }
    });
}

/// The handlers of the collection hear of a class first, then the styles, then the listeners of the classes in the order in which they were added, also
/// those who listened before the styles came. The styles are not among the listeners.
#[test]
fn the_styles_hear_of_a_class_after_the_collection_and_before_the_listeners() {
    testing::use_new_engine(true);
    let of = Part::new();
    of.style(Some("one"), &[(other(), 11)]);
    let classes = of.part.classes();
    let hears = |name: &'static str| {
        let (part, told) = (of.part.downgrade(), of.told.clone());
        move || told.borrow_mut().push(format!("{name} finds {}", part.upgrade().map_or(0, |part| part.get_value(other()))))
    };
    classes.add_listener(Rc::new(hears("the first listener")));
    of.attach();
    classes.add_listener(Rc::new(hears("the second listener")));
    let of_collection = hears("the collection");
    classes.add_collection_changed(Rc::new(move |_| of_collection()));
    assert_eq!(classes.listener_count(), 2);
    classes.add("one");
    let told = ["the collection finds 4", "DiffOther 4 to 11 StyleTrigger", "the first listener finds 11", "the second listener finds 11"];
    of.is(other(), 11, StyleTrigger, &told);
    classes.remove("one");
    let told = ["the collection finds 11", "DiffOther 11 to 4 Unset", "the first listener finds 4", "the second listener finds 4"];
    of.is(other(), 4, Unset, &told);
}

/// The rules an element gets as a part of another control ask the classes of that one, and those it had from the theme of the control before go on asking
/// that one until they go.
#[test]
fn a_part_of_another_control_asks_the_classes_of_that_one() {
    in_each_engine(|of| {
        let of_parent = |class: &str| Selectors::of_type::<Class2>().class(class).template().of_type::<Class1>();
        of.root.styles().add(Style::with_setters(of_parent("c"), [Setter::new(other(), 10)]));
        let theme = ControlTheme::for_type::<Class2>();
        let of_theme = Selectors::nesting(None).class("a").template().of_type::<Class1>();
        theme.children().add(Style::with_setters(of_theme, [Setter::new(plain(), 20)]));
        of.control.set_theme(theme);
        of.control.classes().add("a");
        let next = Class2::new();
        next.classes().add("c");
        of.root.logical_children().add(next.clone().upcast::<StyledElement>());
        of.attach();
        of.is(plain(), 20, StyleTrigger, &["DiffPlain 3 to 20 StyleTrigger"]);
        of.part.set_templated_parent(next.clone().upcast::<FerroObject>());
        of.is(other(), 4, Unset, &[]);
        of.root.logical_children().remove(&of.control.clone().upcast::<StyledElement>());
        of.attach();
        of.is(other(), 10, StyleTrigger, &["DiffOther 4 to 10 StyleTrigger"]);
        next.classes().remove("c");
        of.is(other(), 4, Unset, &["DiffOther 10 to 4 Unset"]);
        of.control.classes().add("c");
        of.is(other(), 4, Unset, &[]);
        of.control.classes().remove("a");
        of.is(plain(), 3, Unset, &["DiffPlain 20 to 3 Unset"]);
        next.classes().add("a");
        of.is(plain(), 3, Unset, &[]);
    });
}
