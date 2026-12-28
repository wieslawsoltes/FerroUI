//! The two ways of a value through a template binding beside each other: as it is, where both properties are of one type, and opened, converted and boxed
//! again. The same histories, chosen by chance, go both ways, and everything that can be seen is compared: the changes that are told on both objects with
//! their old and new value and priority, in their order, what both have while they are told, what a converter is asked, and after each step the value,
//! priority and base value of both properties.

use super::{TemplateBindingExpression, Way, ALWAYS_CONVERTS, CONVERTED};
use crate::data::converters::{IMultiValueConverter, IValueConverter};
use crate::data::core::{IBindingExpressionSink, SinkRef, UntypedBindingExpression, ValueType};
use crate::data::{BindingBase, BindingError, BindingExpressionBase, BindingMode, BindingPriority, MultiBinding, TemplateBinding};
use crate::layout::HorizontalAlignment;
use crate::media::{immutable::ImmutableSolidColorBrush, Colors, IBrush, SolidColorBrush};
use crate::reactive::IDisposable;
use crate::styling::test_support::Class1;
use crate::utilities::CultureInfo;
use crate::{AttachedProperty, BoxedValue, FerroObject, FerroProperty, Ref, StyledElement, StyledPropertyOptions, StyledValue};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A value type of a program that the bindings know nothing about.
#[derive(Clone, Debug, PartialEq)]
struct Own(i32, String);

/// What another language has for an object: known by nothing but itself.
#[derive(Debug, PartialEq)]
struct Foreign(i32);

crate::styled_value!(shared Own);

type SomeBrush = Option<Rc<dyn IBrush>>;
type Anything = Option<BoxedValue>;

/// The property of the templated parent and the one of the part that follows it.
type Pair = (&'static FerroProperty, &'static FerroProperty);

fn attached<T: StyledValue>(name: &str, options: StyledPropertyOptions<T>) -> &'static AttachedProperty<T> {
    FerroProperty::register_attached_with::<Class1, StyledElement, T>(name, options)
}

fn pair<T: StyledValue>(name: &str, source: StyledPropertyOptions<T>, target: StyledPropertyOptions<T>) -> Pair {
    pair_of(attached(&format!("Way{name}Source"), source), attached(&format!("Way{name}Target"), target))
}

fn pair_of<S: StyledValue, T: StyledValue>(source: &'static AttachedProperty<S>, target: &'static AttachedProperty<T>) -> Pair {
    (source.as_property(), target.as_property())
}

fn red() -> SomeBrush {
    Some(Rc::new(ImmutableSolidColorBrush::new(Colors::RED)))
}

const KINDS: usize = 18;

/// The pairs, made once for each thread, and the values that are chosen from for each side.
struct World {
    pairs: Vec<Pair>,
    brushes: Vec<SomeBrush>,
    elements: Vec<Option<Ref<Class1>>>,
}

crate::ferro_thread_local! {
    static WORLD: Rc<World> = Rc::new(World::new());
}

impl World {
    fn new() -> Self {
        let plain = |value: i32| StyledPropertyOptions::new(value);
        let pairs = vec![
            pair("Number", StyledPropertyOptions::new(f64::NAN), StyledPropertyOptions::new(1.0)),
            pair("Option", StyledPropertyOptions::new(None::<f64>), StyledPropertyOptions::new(Some(5.0))),
            pair("Enum", StyledPropertyOptions::new(HorizontalAlignment::Stretch), StyledPropertyOptions::new(HorizontalAlignment::Left)),
            pair("OptionEnum", StyledPropertyOptions::new(None::<HorizontalAlignment>), StyledPropertyOptions::new(Some(HorizontalAlignment::Left))),
            pair("Text", StyledPropertyOptions::new(String::new()), StyledPropertyOptions::new("start".to_string())),
            pair("OptionText", StyledPropertyOptions::new(None::<String>), StyledPropertyOptions::new(Some("start".to_string()))),
            pair("Brush", StyledPropertyOptions::new(None::<Rc<dyn IBrush>>), StyledPropertyOptions::new(red())),
            pair("Own", StyledPropertyOptions::new(Own(0, String::new())), StyledPropertyOptions::new(Own(1, "one".into()))),
            pair("Anything", StyledPropertyOptions::new(None::<BoxedValue>), StyledPropertyOptions::new(Some(Rc::new(1) as BoxedValue))),
            pair("Truth", StyledPropertyOptions::new(false), StyledPropertyOptions::new(true)),
            pair("Element", StyledPropertyOptions::new(None::<Ref<Class1>>), StyledPropertyOptions::new(None)),
            // What one side does to a value: it changes it, or takes none of some.
            pair("SourceCoerces", plain(0).coerce(|_, value| value.min(50)), plain(1)),
            pair("TargetCoerces", plain(0), plain(1).coerce(|_, value| value.min(50))),
            pair("SourceRefuses", plain(0).validate(|value| *value != 7), plain(1)),
            pair("TargetRefuses", plain(0), plain(1).validate(|value| *value != 7)),
            pair("Inherits", plain(0).inherits(true), plain(1).inherits(true)),
            // Two types: there is one way alone.
            pair_of(attached("WayWideSource", plain(0)), attached("WayWideTarget", StyledPropertyOptions::new(1.0))),
            pair_of(attached("WayLiftedSource", StyledPropertyOptions::new(0.0)), attached("WayLiftedTarget", StyledPropertyOptions::new(None::<f64>))),
        ];
        assert_eq!(pairs.len(), KINDS);
        let changing = SolidColorBrush::new();
        Self {
            pairs,
            brushes: vec![None, red(), red(), Some((&changing).into())],
            elements: vec![None, Some(Class1::new()), Some(Class1::new())],
        }
    }

    /// One of the values of a kind, for the property `of` of its pair.
    fn value(&self, kind: usize, of: &FerroProperty, at: usize) -> BoxedValue {
        let numbers = [0.0, -0.0, f64::NAN, 1.0, f64::INFINITY, 2.5];
        let number = numbers[at % numbers.len()];
        let whole = [0, 1, 7, 49, 50, 51, 70][at % 7];
        let text = ["", "start", "7", "a longer text"][at % 4].to_string();
        let member = [HorizontalAlignment::Stretch, HorizontalAlignment::Left, HorizontalAlignment::Center, HorizontalAlignment::Right][at % 4];
        match kind {
            0 => Rc::new(number),
            1 => Rc::new((at % 7 != 6).then_some(number)),
            2 => Rc::new(member),
            3 => Rc::new((at % 5 != 4).then_some(member)),
            4 => Rc::new(text),
            5 => Rc::new((at % 5 != 4).then_some(text)),
            6 => Rc::new(self.brushes[at % self.brushes.len()].clone()),
            7 => Rc::new(Own(whole, text)),
            8 => Rc::new(self.anything(at)),
            9 => Rc::new(at.is_multiple_of(2)),
            10 => Rc::new(self.elements[at % self.elements.len()].clone()),
            _ if of.property_type() == std::any::TypeId::of::<f64>() => Rc::new(number),
            _ if of.property_type() == std::any::TypeId::of::<Option<f64>>() => Rc::new((at % 7 != 6).then_some(number)),
            _ => Rc::new(whole),
        }
    }

    fn anything(&self, at: usize) -> Anything {
        let value: BoxedValue = match at % 11 {
            0 => return None,
            1 => Rc::new(1),
            2 => Rc::new("start".to_string()),
            3 => Rc::new(Foreign(1)),
            4 => Rc::new(Foreign(2)),
            // One in another: a binding opens it.
            5 => Rc::new(Rc::new(1) as BoxedValue),
            6 => Rc::new(Some(Rc::new(Foreign(1)) as BoxedValue)),
            // Nullables, which it opens too, and the marks that say something to it.
            7 => Rc::new(Some(2.5)),
            8 => Rc::new(None::<f64>),
            9 => FerroProperty::unset_value(),
            _ => crate::data::BindingOperations::do_nothing(),
        };
        Some(value)
    }

    fn shown(&self, value: &dyn Any) -> String {
        let address = |brush: &SomeBrush| self.brushes.iter().position(|known| match (known, brush) {
            (Some(known), Some(brush)) => Rc::ptr_eq(known, brush),
            (known, brush) => known.is_none() && brush.is_none(),
        });
        macro_rules! by_debug {
            ($($type:ty),*) => { $(if let Some(value) = value.downcast_ref::<$type>() { return format!("{value:?}"); })* };
        }
        by_debug!(f64, Option<f64>, HorizontalAlignment, Option<HorizontalAlignment>, String, Option<String>, Own, bool, i32, Foreign);
        if let Some(brush) = value.downcast_ref::<SomeBrush>() {
            return format!("brush {:?}", address(brush));
        }
        if let Some(element) = value.downcast_ref::<Option<Ref<Class1>>>() {
            return format!("element {:?}", self.elements.iter().position(|known| known == element));
        }
        if let Some(value) = value.downcast_ref::<BoxedValue>() {
            return format!("[{}]", self.shown((**value).as_any()));
        }
        match value.downcast_ref::<Anything>() {
            Some(None) => "null".to_string(),
            Some(Some(value)) => format!("<{}>", self.shown((**value).as_any())),
            None => "?".to_string(),
        }
    }
}

/// Gives a value on as it is, or something else for some, and refuses one in five.
struct Counting {
    said: Rc<RefCell<Vec<String>>>,
    asked: Cell<usize>,
}

impl Counting {
    fn answer(&self, way: &str, value: Option<&BoxedValue>) -> Result<Option<BoxedValue>, BindingError> {
        let shown = WORLD.with(|world| value.map(|value| world.shown((**value).as_any())));
        self.said.borrow_mut().push(format!("  {way} {shown:?}"));
        self.asked.set(self.asked.get() + 1);
        match self.asked.get() % 5 {
            0 => Err(BindingError::message("not this one".to_string())),
            1 => Ok(Some(FerroProperty::unset_value())),
            _ => Ok(value.cloned()),
        }
    }
}

impl IValueConverter for Counting {
    fn convert(&self, value: Option<&BoxedValue>, _: ValueType, _: Option<&BoxedValue>, _: &CultureInfo) -> Result<Option<BoxedValue>, BindingError> {
        self.answer("converts", value)
    }

    fn convert_back(&self, value: Option<&BoxedValue>, _: ValueType, _: Option<&BoxedValue>, _: &CultureInfo) -> Result<Option<BoxedValue>, BindingError> {
        self.answer("converts back", value)
    }
}

/// A number generator (xorshift): the same history for the same seed.
struct Chance(u64);

impl Chance {
    fn below(&mut self, count: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize % count
    }
}

/// What is seen of a history, with every value converted on its way or not.
fn history(seed: u64, converts: bool) -> Vec<String> {
    let before = ALWAYS_CONVERTS.with(|always| always.replace(converts));
    let world = WORLD.with(Rc::clone);
    let said = Rc::new(RefCell::new(Vec::new()));
    let mut chance = Chance(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let kind = chance.below(KINDS);
    let (source, target) = world.pairs[kind];
    let (parents, part) = ([Class1::new(), Class1::new()], Class1::new());
    let binding = TemplateBinding::new(source).with_mode([BindingMode::OneWay, BindingMode::TwoWay, BindingMode::TwoWay][chance.below(3)]);
    let binding = match chance.below(4) {
        0 => binding.with_converter(Rc::new(Counting { said: said.clone(), asked: Cell::new(0) })),
        _ => binding,
    };
    said.borrow_mut().push(format!("{} {:?}", source.name(), binding.mode()));

    // Who hears of a change may answer with another one, three times in a history.
    let (answers, answer) = (Rc::new(Cell::new(3)), [0, 1, 2][chance.below(3)]);
    let objects = [&parents[0], &parents[1], &part];
    let weak: [_; 3] = std::array::from_fn(|at| objects[at].downgrade());
    let mut tokens = Vec::new();
    for (at, object) in objects.iter().enumerate() {
        let (said, world, weak, answers) = (said.clone(), world.clone(), weak.clone(), answers.clone());
        tokens.push(object.add_property_changed_handler(Rc::new(move |change| {
            if change.property().id() != source.id() && change.property().id() != target.id() {
                return;
            }
            let boxed = |value: &dyn Any| change.property().routes().route_box_value(value).map(|value| world.shown((*value).as_any()));
            let now = weak.each_ref().map(|object| object.upgrade().map(|object| {
                [source, target].map(|property| world.shown((*object.get_value_untyped(property)).as_any())).join(" ")
            }));
            let told = (change.old_value().and_then(boxed), boxed(change.new_value()));
            said.borrow_mut().push(format!("  {at}.{} {told:?} {:?} sees {now:?}", change.property().name(), change.priority()));
            if answer > 0 && answers.get() > 0 {
                answers.set(answers.get() - 1);
                if let Some(object) = weak[if answer == 1 { 2 } else { 0 }].upgrade() {
                    let property = if answer == 1 { target } else { source };
                    let value = world.value(kind, property, 3 + answers.get());
                    if property.is_valid_value((*value).as_any()) {
                        object.set_current_value_untyped(property, (*value).as_any());
                    }
                }
            }
        })));
    }

    let mut expression = None;
    let mut given: Vec<Rc<dyn IDisposable>> = Vec::new();
    for step in 0..14 {
        let (object, property): (&FerroObject, _) = match chance.below(3) {
            0 => (&part, target),
            _ => (&parents[usize::from(chance.below(6) == 0)], source),
        };
        let value = world.value(kind, property, chance.below(42));
        let is_valid = property.is_valid_value((*value).as_any());
        let what = chance.below(10);
        said.borrow_mut().push(format!("{step}: {what} {} {} {is_valid}", property.name(), world.shown((*value).as_any())));
        match what {
            0..=3 if is_valid => drop(object.set_value_untyped(property, (*value).as_any(), BindingPriority::LocalValue)),
            4 if is_valid => object.set_current_value_untyped(property, (*value).as_any()),
            5 if is_valid && !property.inherits() => {
                let priority = [BindingPriority::Animation, BindingPriority::Style, BindingPriority::Template][chance.below(3)];
                given.extend(object.set_value_untyped(property, (*value).as_any(), priority));
            }
            6 => object.clear_value_untyped(property),
            7 => part.set_templated_parent(match chance.below(4) {
                0 => None,
                1 => Some(parents[1].clone().upcast::<FerroObject>()),
                _ => Some(parents[0].clone().upcast()),
            }),
            8 if !given.is_empty() => given.swap_remove(chance.below(given.len())).dispose(),
            9 if expression.is_some() && chance.below(3) == 0 => {
                let ended: Option<Rc<dyn crate::data::BindingExpressionBase>> = expression.take();
                ended.expect("one is there").dispose();
            }
            _ if expression.is_none() => {
                part.set_templated_parent(&parents[0]);
                expression = Some(part.bind_binding(target, &binding));
            }
            _ => {}
        }
        for (at, object) in objects.iter().enumerate() {
            let shown = [source, target].map(|property| {
                let base = object.values().get_boxed_base_value(property).map(|value| world.shown((*value).as_any()));
                let now = world.shown((*object.get_value_untyped(property)).as_any());
                format!("{now} {base:?} {:?} {}", object.values().get_priority(property), object.values().is_overridden_current_value(property))
            });
            said.borrow_mut().push(format!(" {at} = {}", shown.join(" | ")));
        }
    }
    objects.iter().zip(tokens).for_each(|(object, token)| assert!(object.remove_property_changed_handler(token)));
    ALWAYS_CONVERTS.with(|always| always.set(before));
    let said = said.borrow().clone();
    said
}

#[test]
fn a_value_that_goes_on_as_it_is_says_what_one_says_that_is_converted() {
    let (mut told, mut two_way) = ([0; KINDS], 0);
    for seed in 1..=6_000 {
        let (as_it_is, converted) = (history(seed, false), history(seed, true));
        if let Some(at) = (0..as_it_is.len().max(converted.len())).find(|at| as_it_is.get(*at) != converted.get(*at)) {
            panic!("seed {seed}, after\n{}\nas it is:  {:?}\nconverted: {:?}", as_it_is[..at].join("\n"), as_it_is.get(at), converted.get(at));
        }
        let kind = WORLD.with(|world| world.pairs.iter().position(|(source, _)| as_it_is[0].starts_with(&format!("{} ", source.name()))));
        told[kind.expect("the first line names the source")] += as_it_is.iter().filter(|line| line.contains("Target (")).count();
        two_way += usize::from(as_it_is[0].ends_with("TwoWay"));
    }
    // It was tried: every kind told changes of the part, and most histories were two-way.
    assert!(told.iter().all(|count| *count > 200) && two_way > 3_000, "{told:?} {two_way}");
}

#[test]
fn a_value_goes_through_a_template_binding_in_its_own_box() {
    let world = WORLD.with(Rc::clone);
    // A nullable number, a brush and a value of the program: each has one box from the parent to the expression.
    for kind in [1, 6, 7] {
        let (source, target) = world.pairs[kind];
        let (parent, part) = (Class1::new(), Class1::new());
        part.set_templated_parent(&parent);
        let expression = part.bind_binding(target, &TemplateBinding::new(source).with_mode(BindingMode::TwoWay));
        let given = world.value(kind, source, 3);
        let _style = parent.set_value_untyped(source, (*given).as_any(), BindingPriority::Style);
        let held = expression.as_untyped().expect("an expression of values of any type").base().get_value().expect("a value");
        assert!(held.value_eq(&*given) && (*held).value_type_id() == source.property_type(), "{}", source.name());
        assert!((*part.get_value_untyped(target)).value_eq(&*given), "{}", source.name());
    }
}

/// How many values are converted while a binding starts, the parent gets a value and the part gives one back, and what the parent has then.
fn converted(kind: usize, always: bool) -> (u32, String) {
    let world = WORLD.with(Rc::clone);
    let before = ALWAYS_CONVERTS.with(|it| it.replace(always));
    CONVERTED.with(|count| count.set(0));
    let (source, target) = world.pairs[kind];
    let (parent, part) = (Class1::new(), Class1::new());
    part.set_templated_parent(&parent);
    let expression = part.bind_binding(target, &TemplateBinding::new(source).with_mode(BindingMode::TwoWay));
    let given = world.value(kind, source, 3);
    parent.set_value_untyped(source, (*given).as_any(), BindingPriority::LocalValue);
    if source.property_type() == target.property_type() {
        assert_eq!(world.shown((*part.get_value_untyped(target)).as_any()), world.shown((*given).as_any()), "{}", source.name());
    }
    let back = world.value(kind, target, 1);
    part.set_current_value_untyped(target, (*back).as_any());
    let has = world.shown((*parent.get_value_untyped(source)).as_any());
    expression.dispose();
    ALWAYS_CONVERTS.with(|it| it.set(before));
    (CONVERTED.with(Cell::get), has)
}

#[test]
fn a_value_between_two_properties_of_one_type_is_not_converted() {
    // A number, a nullable one, a member, a text, a brush, a value of the program, and one that is plain between two properties that take any value.
    for kind in [0, 1, 2, 4, 6, 7, 8] {
        let ((as_it_is, has), (always, would_have)) = (converted(kind, false), converted(kind, true));
        assert_eq!((as_it_is, &has), (0, &would_have), "kind {kind}");
        assert!(always >= 2, "kind {kind}: when it starts, and when the parent changes ({always})");
    }
    // Two types are converted.
    assert!(converted(16, false).0 >= 2);
}

#[test]
fn a_value_of_any_type_is_opened_where_it_is_not_plain() {
    let any = |value: BoxedValue| Some(value);
    let values = [
        ("Null", None, false),
        ("Number", any(Rc::new(1)), false),
        ("Foreign", any(Rc::new(Foreign(1))), false),
        // A nullable, a value of any type in another one, and a mark.
        ("Nullable", any(Rc::new(Some(2.5))), true),
        ("Nested", any(Rc::new(Rc::new(1) as BoxedValue)), true),
        ("Unset", any(FerroProperty::unset_value()), true),
    ];
    for (name, value, is_opened) in values {
        let (source, target) = pair(&format!("Box{name}"), StyledPropertyOptions::new(value), StyledPropertyOptions::new(None));
        let (parent, part) = (Class1::new(), Class1::new());
        part.set_templated_parent(&parent);
        CONVERTED.with(|count| count.set(0));
        let expression = part.bind_binding(target, &TemplateBinding::new(source));
        assert_eq!(is_opened, CONVERTED.with(Cell::get) > 0, "{name}");
        // The default value of a property has one box for all objects, and one that goes on as it is stays in it.
        let held = expression.as_untyped().expect("an expression of values of any type").base().get_value().expect("a value");
        assert_eq!(!is_opened, Rc::ptr_eq(&held, &parent.values().shared_value(&parent, source)), "{name}");
    }
}

struct Nobody;

impl IBindingExpressionSink for Nobody {
    fn on_changed(&self, _: &Rc<dyn BindingExpressionBase>, _: bool, _: bool) {}
    fn on_completed(&self, _: &Rc<dyn BindingExpressionBase>) {}
}

/// An expression that gives its value to no property, as each of the bindings of a multi binding, has not decided anything for the property it is given
/// to later.
#[test]
fn a_value_that_goes_to_no_property_decides_nothing() {
    let (source, target) = WORLD.with(|world| world.pairs[0]);
    let (parent, part) = (Class1::new(), Class1::new());
    part.set_templated_parent(&parent);
    parent.set_value_untyped(source, &2.0, BindingPriority::LocalValue);
    let expression = TemplateBindingExpression::new(Some(source), None, None, None, BindingMode::OneWay);
    let sink: Rc<dyn IBindingExpressionSink> = Rc::new(Nobody);
    for (target, is_converted, way) in [(None, 1, None), (Some(target), 0, Some(Way::AsItIs))] {
        CONVERTED.with(|count| count.set(0));
        expression.base.attach(SinkRef::Other(Rc::downgrade(&sink)), None, &part, target, BindingPriority::LocalValue);
        UntypedBindingExpression::start(&*expression, true);
        let given = expression.base.get_value().expect("a value");
        assert_eq!((*given).downcast_ref::<f64>(), Some(&2.0));
        assert_eq!((CONVERTED.with(Cell::get), expression.way.get()), (is_converted, way));
        expression.dispose_expression();
    }
}

/// A template binding among the bindings of a multi binding gives what its property has, and says when that changes.
#[test]
fn a_multi_binding_takes_what_its_template_bindings_give() {
    struct Sum;
    impl IMultiValueConverter for Sum {
        fn convert(&self, values: &[Option<BoxedValue>], _: ValueType, _: Option<&BoxedValue>, _: &CultureInfo) -> Result<Option<BoxedValue>, BindingError> {
            let sum: f64 = values.iter().flatten().filter_map(|value| (**value).downcast_ref::<f64>()).sum();
            Ok(Some(Rc::new(sum)))
        }
    }
    let (source, target) = WORLD.with(|world| world.pairs[0]);
    let (parent, part) = (Class1::new(), Class1::new());
    part.set_templated_parent(&parent);
    parent.set_value_untyped(source, &2.0, BindingPriority::LocalValue);
    let one = || TemplateBinding::new(source) as Rc<dyn BindingBase>;
    let both = MultiBinding::new().with_bindings(vec![one(), one()]).with_converter(Rc::new(Sum));
    let _expression = part.bind_binding(target, &both);
    let has = || (*part.get_value_untyped(target)).downcast_ref::<f64>().copied();
    assert_eq!(has(), Some(4.0));
    parent.set_value_untyped(source, &3.0, BindingPriority::LocalValue);
    assert_eq!(has(), Some(6.0));
}

#[test]
fn a_truth_has_one_box() {
    let (parent, other) = (Class1::new(), Class1::new());
    let (source, _) = WORLD.with(|world| world.pairs[9]);
    for value in [true, false] {
        parent.set_value_untyped(source, &value, BindingPriority::LocalValue);
        other.set_value_untyped(source, &value, BindingPriority::LocalValue);
        let (first, second) = (parent.get_value_untyped(source), other.get_value_untyped(source));
        assert!(Rc::ptr_eq(&first, &second) && first.downcast_ref::<bool>() == Some(&value));
    }
}

/// A text box that corrects its text: who hears that the parent has another value writes the property of the part in the same moment, while that property
/// still tells of the value it was given. What is told, and what both have at the end.
fn corrected((source, target): Pair, values: &[BoxedValue], priority: Option<BindingPriority>, always: bool) -> Vec<String> {
    let before = ALWAYS_CONVERTS.with(|it| it.replace(always));
    let shown = |value: &dyn Any| WORLD.with(|world| world.shown(value));
    let has = move |object: &FerroObject, property: &'static FerroProperty| shown((*object.get_value_untyped(property)).as_any());
    let (parent, part) = (Class1::new(), Class1::new());
    part.set_templated_parent(&parent);
    let expression = part.bind_binding(target, &TemplateBinding::new(source).with_mode(BindingMode::TwoWay));
    // Values that are not equal: the one there is, the one that is given and the one it is corrected to, which for a truth is the first again.
    let mut seen = vec![part.get_value_untyped(target)];
    for value in values {
        if target.is_valid_value((**value).as_any()) && seen.iter().all(|other| !(**other).value_eq(&**value)) {
            seen.push(value.clone());
        }
    }
    let (given, corrected) = (seen[1].clone(), seen.get(2).unwrap_or(&seen[0]).clone());

    let said = Rc::new(RefCell::new(Vec::new()));
    let corrections = Rc::new(Cell::new(0));
    let heard = {
        let (said, corrections, corrected, part) = (said.clone(), corrections.clone(), corrected.clone(), part.downgrade());
        parent.add_property_changed_handler_for(source.id(), Rc::new(move |change| {
            let part = part.upgrade().expect("the part is held");
            said.borrow_mut().push(format!("parent has {}, part {}", has(change.sender(), source), has(&part, target)));
            if corrections.replace(corrections.get() + 1) == 0 {
                part.set_current_value_untyped(target, (*corrected).as_any());
                said.borrow_mut().push(format!("corrected: parent has {}, part {}", has(change.sender(), source), has(&part, target)));
            }
        }))
    };
    let told = {
        let said = said.clone();
        part.add_property_changed_handler_for(target.id(), Rc::new(move |change| said.borrow_mut().push(format!("  part tells of {}", has(change.sender(), target)))))
    };
    let style = match priority {
        Some(priority) => part.set_value_untyped(target, (*given).as_any(), priority),
        None => {
            part.set_current_value_untyped(target, (*given).as_any());
            None
        }
    };
    assert!(corrections.get() >= 2, "{}: heard of the value and of its correction", source.name());
    for (object, property) in [(&part, target), (&parent, source)] {
        assert!((*object.get_value_untyped(property)).value_eq(&*corrected), "{} has {}", property.name(), has(object, property));
    }
    said.borrow_mut().push(format!("parent has {}, part {}", has(&parent, source), has(&part, target)));
    drop(style);
    expression.dispose();
    assert!(parent.remove_property_changed_handler(heard) && part.remove_property_changed_handler(told));
    ALWAYS_CONVERTS.with(|it| it.set(before));
    let said = said.borrow().clone();
    said
}

#[test]
fn a_value_on_its_way_back_may_be_corrected_while_it_is_told() {
    let world = WORLD.with(Rc::clone);
    let text = pair("Corrected", StyledPropertyOptions::new(String::new()), StyledPropertyOptions::new(String::new())).0;
    // Every kind of one type, and a property that the object keeps in a field of its own, which is lent in a box.
    let pairs = (0..16).map(|kind| (kind, world.pairs[kind])).chain([(4, (text, Class1::direct_property().as_property()))]);
    for (kind, pair) in pairs {
        let values: Vec<BoxedValue> = (0..42).map(|at| world.value(kind, pair.1, at)).filter(|value| pair.0.is_valid_value((**value).as_any())).collect();
        // Given in the place of what the binding gives, by the part itself, and by a frame above the one of the binding.
        for priority in [None, Some(BindingPriority::LocalValue), Some(BindingPriority::StyleTrigger)] {
            if priority == Some(BindingPriority::StyleTrigger) && (pair.1.inherits() || pair.1.is_direct()) {
                continue;
            }
            assert_eq!(corrected(pair, &values, priority, false), corrected(pair, &values, priority, true), "{} {priority:?}", pair.1.name());
        }
    }
}
