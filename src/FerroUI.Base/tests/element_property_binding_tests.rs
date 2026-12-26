//! One-way bindings to a property of a named element (`#name.Property`) have a light expression: against the general one, on
//! random histories, both give the same values and tell the same changes in the same order.

use super::*;
use crate::controls::{INameScope, NameScope, NameScopeRef};
use crate::data::core::{BindingExpression, BindingExpressionOptions, ElementPropertyBindingExpression, TargetTypeConverter};
use crate::data::{
    BindingBase, BindingExpressionBase, BindingMode, BindingPriority, CompiledBinding, CompiledBindingPath, CompiledBindingPathBuilder,
};
use crate::*;
use std::cell::RefCell;
use std::rc::Rc;

test_class!(Named: FerroObject);

impl Named {
    ferro_property!(pub fn number_property() -> StyledProperty<f64> {
        FerroProperty::register::<Named, _>("Number", 0.0)
    });

    ferro_property!(pub fn text_property() -> StyledProperty<Option<String>> {
        FerroProperty::register::<Named, _>("Text", None)
    });
}

test_class!(Bound: FerroObject);

impl Bound {
    ferro_property!(pub fn size_property() -> StyledProperty<f64> {
        FerroProperty::register_with::<Bound, _>("Size", StyledPropertyOptions::new(1.0).validate(|value| *value < 6.0))
    });

    ferro_property!(pub fn title_property() -> StyledProperty<Option<String>> {
        FerroProperty::register::<Bound, _>("Title", Some(s("title")))
    });

    ferro_property!(pub fn count_property() -> StyledProperty<i32> {
        FerroProperty::register::<Bound, _>("Count", 0)
    });

    // The type of the source with a value for none, as a gesture has the offset of what it scrolls.
    ferro_property!(pub fn limit_property() -> StyledProperty<Option<f64>> {
        FerroProperty::register::<Bound, _>("Limit", None)
    });
}

/// The general expression of a one-way binding to the path.
struct General(CompiledBindingPath, BindingPriority);

impl BindingBase for General {
    fn create_instance(
        &self,
        target: &FerroObject,
        target_property: Option<&'static FerroProperty>,
        _anchor: Option<&Ref<FerroObject>>,
    ) -> Rc<dyn BindingExpressionBase> {
        let mut nodes = Vec::new();
        assert!(self.0.build_expression(&mut nodes));
        let options = BindingExpressionOptions {
            mode: BindingMode::OneWay,
            priority: self.1,
            target_property,
            target_type_converter: Some(TargetTypeConverter::get_default_converter()),
            ..Default::default()
        };
        BindingExpression::new(Some(Rc::new(target.to_ref()) as BoxedValue), nodes, options)
    }
}

fn path(scope: &Rc<NameScope>, property: &'static FerroProperty) -> CompiledBindingPath {
    let scope: Rc<dyn INameScope> = scope.clone();
    CompiledBindingPathBuilder::new().element_name(NameScopeRef(scope), "part").ferro_property(property).build()
}

fn binding(path: CompiledBindingPath, priority: BindingPriority, is_light: bool) -> Rc<dyn BindingBase> {
    if !is_light {
        return Rc::new(General(path, priority));
    }
    let binding = CompiledBinding::new(path);
    binding.set_priority(priority);
    binding
}

/// A debug build with hot reload has the general expression for every binding: that one can be paused and resumed.
const HAS_LIGHT: bool = !cfg!(all(debug_assertions, feature = "hot-reload"));

fn is_light(expression: &Rc<dyn BindingExpressionBase>) -> bool {
    let any: &dyn std::any::Any = &**expression;
    any.is::<ElementPropertyBindingExpression>()
}

fn shown(value: &dyn std::any::Any) -> String {
    match (value.downcast_ref::<f64>(), value.downcast_ref::<Option<f64>>()) {
        (Some(number), _) => number.to_string(),
        (_, Some(limit)) => format!("{limit:?}"),
        _ => format!("{:?}", value.downcast_ref::<Option<String>>()),
    }
}

struct Case {
    scope: Rc<NameScope>,
    source: Option<Ref<Named>>,
    target: Ref<Bound>,
    told: Rc<RefCell<Vec<String>>>,
    size: Option<Rc<dyn BindingExpressionBase>>,
    title: Option<Rc<dyn BindingExpressionBase>>,
    limit: Option<Rc<dyn BindingExpressionBase>>,
    priority: BindingPriority,
    is_light: bool,
}

impl Case {
    fn new(seed: u64, is_light: bool) -> Self {
        let (scope, source, target) = (Rc::new(NameScope::new()), Named::new(), Bound::new());
        scope.register("part", source.clone().upcast());
        // A scope does not hold the element it belongs to.
        if seed % 4 == 0 {
            scope.attached_to(&source.clone().upcast());
        }
        if seed % 5 != 0 {
            scope.complete();
        }
        let told: Rc<RefCell<Vec<String>>> = Rc::default();
        let (log, weak_source, answers) = (told.clone(), source.downgrade(), seed % 2 == 0);
        target
            .property_changed(move |e| {
                let line = format!(
                    "{} {:?} {} {:?} {}",
                    e.property().name(),
                    e.old_value().map(shown),
                    shown(e.new_value()),
                    e.priority(),
                    e.is_effective_value_change()
                );
                log.borrow_mut().push(line);
                // A handler that changes the source while a value of it is told.
                if let Some(source) = weak_source.upgrade().filter(|_| answers && e.property().id() == Bound::size_property().id()) {
                    if source.get_value(Named::number_property()) == 3.0 {
                        source.set_value(Named::number_property(), 2.0);
                    }
                }
            })
            .detach();
        let priority = [BindingPriority::LocalValue, BindingPriority::Template, BindingPriority::Style][seed as usize % 3];
        Self { scope, source: Some(source), target, told, size: None, title: None, limit: None, priority, is_light }
    }

    fn step(&mut self, what: u64, value: u64) {
        let target = &self.target;
        let number = value as f64;
        let source = self.source.as_ref();
        match what {
            0..=2 => source.into_iter().for_each(|source| source.set_value(Named::number_property(), number)),
            3 | 4 => source.into_iter().for_each(|source| source.set_value(Named::text_property(), (value > 1).then(|| format!("text {value}")))),
            5 => source.into_iter().for_each(|source| source.clear_value(Named::number_property())),
            6 => target.set_value(Bound::size_property(), number / 2.0),
            7 => target.clear_value(Bound::size_property()),
            8 => target.set_current_value(Bound::title_property(), Some(s("current"))),
            9 => drop(target.set_value_with_priority(Bound::title_property(), Some(s("animated")), BindingPriority::Animation)),
            10 | 11 => {
                let number = binding(path(&self.scope, Named::number_property().as_property()), self.priority, self.is_light);
                let made = target.bind_binding(Bound::size_property().as_property(), &*number);
                assert!(!is_light(&made) || self.is_light);
                assert!(is_light(&made) || !(HAS_LIGHT && self.is_light) || self.source.is_none());
                self.size = Some(made);
            }
            12 => {
                let text = binding(path(&self.scope, Named::text_property().as_property()), self.priority, self.is_light);
                self.title = Some(target.bind_binding(Bound::title_property().as_property(), &*text));
            }
            13 => self.size.take().into_iter().for_each(|size| size.dispose()),
            14 => self.title.iter().chain(&self.size).chain(&self.limit).for_each(|bound| bound.update_target()),
            16 => {
                let limit = binding(path(&self.scope, Named::number_property().as_property()), self.priority, self.is_light);
                let made = target.bind_binding(Bound::limit_property().as_property(), &*limit);
                assert!(is_light(&made) || !(HAS_LIGHT && self.is_light) || self.source.is_none());
                self.limit = Some(made);
            }
            17 if value < 4 => self.limit.take().into_iter().for_each(|limit| limit.dispose()),
            17 => target.set_current_value(Bound::limit_property(), (value > 5).then_some(number)),
            // The last reference to the named element goes, but for that of the scope where it is not its own.
            15 if value == 0 => self.source = None,
            _ => {}
        }
    }
}

fn run(seed: u64, is_light: bool) -> Vec<String> {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut next = |of: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 16) % of
    };
    let mut case = Case::new(seed, is_light);
    let mut lines = Vec::new();
    for _ in 0..50 {
        let (what, value) = (next(18), next(8));
        case.step(what, value);
        lines.push(format!("{what} {value}"));
        lines.append(&mut case.told.borrow_mut());
        let (size, title) = (case.target.get_value(Bound::size_property()), case.target.get_value(Bound::title_property()));
        lines.push(format!("= {size} {title:?} {:?}", case.target.get_value(Bound::limit_property())));
    }
    lines
}

#[test]
fn the_light_expression_gives_and_tells_what_the_general_one_does() {
    for seed in 1..=600 {
        let (general, light) = (run(seed, false), run(seed, true));
        if let Some(at) = (0..general.len().max(light.len())).find(|at| general.get(*at) != light.get(*at)) {
            let around = |lines: &[String]| lines[at.saturating_sub(6).min(lines.len())..(at + 3).min(lines.len())].join("\n");
            panic!("seed {seed}, line {at}\ngeneral:\n{}\nlight:\n{}", around(&general), around(&light));
        }
    }
}

#[test]
fn bindings_that_ask_for_more_have_the_general_expression() {
    let (scope, source) = (Rc::new(NameScope::new()), Named::new());
    let bind = |property: &'static FerroProperty, change: &dyn Fn(&CompiledBinding)| {
        let target = Bound::new();
        let binding = CompiledBinding::new(path(&scope, Named::number_property().as_property()));
        change(&binding);
        is_light(&target.bind_binding(property, &*binding))
    };
    let size = Bound::size_property().as_property();
    // The name is not there yet.
    assert!(!bind(size, &|_| {}));
    scope.register("part", source.clone().upcast());
    assert_eq!(HAS_LIGHT, bind(size, &|_| {}));
    assert_eq!(HAS_LIGHT, bind(Bound::limit_property().as_property(), &|_| {}));
    // Another type, another mode, a format, a value for when there is none, a source.
    assert!(!bind(Bound::count_property().as_property(), &|_| {}));
    assert!(!bind(size, &|binding| binding.set_mode(BindingMode::TwoWay)));
    assert!(!bind(size, &|binding| binding.set_mode(BindingMode::OneTime)));
    assert!(!bind(size, &|binding| binding.set_string_format(Some(s("{0}")))));
    assert!(!bind(size, &|binding| binding.set_fallback_value(Some(Rc::new(2.0_f64)))));
    assert!(!bind(size, &|binding| binding.set_target_null_value(Some(Rc::new(2.0_f64)))));
}

#[test]
fn a_binding_to_a_named_element_holds_neither_of_the_two() {
    let (scope, source, target) = (Rc::new(NameScope::new()), Named::new(), Bound::new());
    scope.register("part", source.clone().upcast());
    let number = CompiledBinding::new(path(&scope, Named::number_property().as_property()));
    let made = target.bind_binding(Bound::size_property().as_property(), &*number);
    assert_eq!(HAS_LIGHT, is_light(&made));
    source.set_value(Named::number_property(), 4.0);
    assert_eq!(4.0, target.get_value(Bound::size_property()));

    let weak = target.downgrade();
    drop((target, made));
    assert!(weak.upgrade().is_none());
    source.set_value(Named::number_property(), 5.0);
}

// What is counted is the light expression.
#[cfg(not(all(debug_assertions, feature = "hot-reload")))]
#[test]
fn an_expression_that_has_ended_has_no_handler_at_the_source() {
    let (scope, source, target) = (Rc::new(NameScope::new()), Named::new(), Bound::new());
    scope.register("part", source.clone().upcast());
    let number = CompiledBinding::new(path(&scope, Named::number_property().as_property()));
    let made = target.bind_binding(Bound::size_property().as_property(), &*number);
    assert!(is_light(&made));
    // The handler has a weak reference of the expression, and so has the expression itself.
    let running = Rc::weak_count(&made);
    made.update_target();
    assert_eq!(running, Rc::weak_count(&made));
    made.dispose();
    let ended = Rc::weak_count(&made);
    assert!(ended < running);
    made.update_target();
    assert_eq!(ended, Rc::weak_count(&made));
}

test_class!(Narrow: Bound);

/// What a property has while a binding gives it no value is in one box for all bindings, and they keep nothing of it.
#[test]
fn bindings_without_a_value_give_the_one_box_of_the_default_value() {
    use crate::data::core::UntypedBindingExpression;
    crate::property_store::undisturbed(1, || {
        let scope = Rc::new(NameScope::new());
        scope.complete();
        let property = Bound::title_property().as_property();
        let bound = [Narrow::new(), Narrow::new()].map(|target| {
            let made = target.bind_binding(property, &*binding(path(&scope, Named::text_property().as_property()), BindingPriority::Style, false));
            (target, made)
        });
        let value = |at: usize| {
            let expression: &dyn std::any::Any = &*bound[at].1;
            expression.downcast_ref::<BindingExpression>().expect("the general expression").base().get_value_or_default().expect("the default value")
        };
        let first = value(0);
        assert_eq!(first.downcast_ref::<Option<String>>(), Some(&Some(s("title"))));
        let mut same = false;
        assert_eq!(crate::styling::bench::harness::asked_by(|| same = Rc::ptr_eq(&first, &value(1))), (0, 0));
        assert!(same, "one box for both");
        // Deviation (DEVIATIONS.md, Bindings): the default value is the one there is now.
        Bound::title_property().override_default_value::<Narrow>(Some(s("other")));
        assert_eq!(value(0).downcast_ref::<Option<String>>(), Some(&Some(s("other"))));
    });
}
