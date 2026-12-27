use super::*;
use crate::animation::{Animatable, DoubleTransition, Transitions};
use crate::data::BindingPriority;
use crate::input::InputElement;
use crate::property_store::StoreLayout;
use crate::styling::test_support::{remove_child, set_child, Class1, TestRoot};
use crate::styling::{testing, Selectors, Setter, Style};
use crate::{ferro_class, ferro_impl_classes, ferro_property, instantiate, FerroObjectImpl, FerroObjectImplExt, Ref, StyledElementImpl, VisualImpl};
use std::cell::RefCell;
use std::rc::Rc;

fn element() -> Ref<Layoutable> {
    Layoutable::new()
}

#[test]
fn sizes_have_an_effect_on_the_layout_alone() {
    let element = element();
    assert_eq!(effects_on(&element, Layoutable::width_property(), |_| false), Some(MEASURE));
    assert_eq!(effects_on(&element, Layoutable::min_height_property(), |_| false), Some(MEASURE));
    assert!(is_validated(Layoutable::width_property()) && !is_validated(Visual::is_visible_property()));
    // What a class reacts to itself, and what descendants inherit, is heard.
    assert_eq!(effects_on(&element, Visual::is_visible_property(), |_| false), None);
    assert_eq!(effects_on(&element, Layoutable::use_layout_rounding_property(), |_| false), None);
}

/// What .NET leaves out of the effects of a write does nothing: those on a measure or an arrangement that is not valid. (`FerroSlots.Changed`)
#[test]
fn what_is_not_valid_does_not_become_it_again() {
    use crate::Size;
    let states: [fn(&Layoutable); 4] = [
        |_| {},
        |element| element.measure(Size::new(10.0, 10.0)),
        |element| {
            element.measure(Size::new(10.0, 10.0));
            element.arrange(crate::Rect::new(0.0, 0.0, 10.0, 10.0));
        },
        |element| {
            element.measure(Size::new(10.0, 10.0));
            element.arrange(crate::Rect::new(0.0, 0.0, 10.0, 10.0));
            element.invalidate_arrange();
        },
    ];
    for (state, prepare) in states.iter().enumerate() {
        for effects in 0..=(MEASURE | ARRANGE | RENDER | COMPOSE) {
            let after = |leave_out: bool| {
                let element = element();
                prepare(&element);
                let is_any = u8::from(element.is_measure_valid()) * MEASURE | u8::from(element.is_arrange_valid()) * ARRANGE;
                // It is in no window.
                apply_effects(&element, if leave_out { effects & is_any } else { effects });
                (element.is_measure_valid(), element.is_arrange_valid())
            };
            assert_eq!(after(false), after(true), "state {state}, effects {effects}");
        }
    }
}

/// A visual that draws a brush.
#[repr(C)]
struct Drawn {
    base: Visual,
}

ferro_class!(Drawn: Visual);
ferro_impl_classes!(Drawn: FerroObjectImpl, StyledElementImpl, VisualImpl);

impl Drawn {
    ferro_property!(fn fill_property() -> StyledProperty<Option<Rc<dyn crate::media::IBrush>>> {
        FerroProperty::register::<Drawn, _>("Fill", None)
    });
}

#[test]
fn a_brush_is_told_but_may_wait() {
    Visual::affects_render::<Drawn>(&[Drawn::fill_property().as_property()]);
    let drawn = instantiate(Drawn { base: Visual::construct() });
    assert_eq!(effects_on(&drawn, Drawn::fill_property(), |_| false), None);
    assert!(may_wait(&drawn, Drawn::fill_property(), |_| false));
    let _hears = Drawn::fill_property().as_property().changed().add_class_handler::<Drawn>(|_, _| {});
    assert!(!may_wait(&drawn, Drawn::fill_property(), |_| false));
}

/// A visual that draws a brush, apart from the one whose property others hear, and has a property a binding would have beside the brush: the number
/// of one of [`BRUSHES`], 0 for none.
#[repr(C)]
struct Painted {
    base: Visual,
}

ferro_class!(Painted: Visual);
ferro_impl_classes!(Painted: FerroObjectImpl, StyledElementImpl, VisualImpl);

type SomeBrush = Option<Rc<dyn crate::media::IBrush>>;

impl Painted {
    ferro_property!(fn paint_property() -> StyledProperty<Option<Rc<dyn crate::media::IBrush>>> {
        FerroProperty::register::<Painted, _>("Paint", None)
    });
    ferro_property!(fn number_property() -> StyledProperty<i32> {
        FerroProperty::register::<Painted, _>("Number", 0)
    });

    fn new() -> Ref<Self> {
        crate::ferro_thread_local! { static IS_DRAWN: Cell<bool> = const { Cell::new(false) }; }
        if !IS_DRAWN.replace(true) {
            Visual::affects_render::<Painted>(&[Painted::paint_property().as_property()]);
        }
        instantiate(Painted { base: Visual::construct() })
    }
}

/// How many listen to a brush that may change.
fn listeners(brush: &Ref<crate::media::SolidColorBrush>) -> usize {
    let brush: &crate::media::Brush = (**brush).upcast();
    brush.visuals().len()
}

#[test]
fn a_brush_is_followed_where_nobody_is_told_of_it() {
    use crate::media::{immutable::ImmutableSolidColorBrush, Colors, SolidColorBrush};
    let questions = count_questions();
    let painted = Painted::new();
    let (first, second) = (SolidColorBrush::new(), SolidColorBrush::new());
    let steps: [(SomeBrush, [usize; 2]); 6] = [
        (Some(Rc::new(ImmutableSolidColorBrush::new(Colors::RED))), [0, 0]),
        (Some((&first).into()), [1, 0]),
        (Some((&second).into()), [0, 1]),
        (Some(Rc::new(ImmutableSolidColorBrush::new(Colors::BLUE))), [0, 0]),
        (Some((&first).into()), [1, 0]),
        (None, [0, 0]),
    ];
    for (brush, listen) in steps {
        painted.set_value(Painted::paint_property(), brush);
        assert_eq!((questions(), [listeners(&first), listeners(&second)]), (1, listen), "settled: the binding was asked");
    }
}

/// A binding with a property beside the one with the brush is told where that has another value, and only there, whether it is asked for each change or
/// for a change of state; and the element listens to the brush it has.
#[test]
fn a_property_beside_a_brush_is_told_where_the_brush_is_another() {
    use crate::media::{immutable::ImmutableSolidColorBrush, Colors, SolidColorBrush};
    crate::ferro_thread_local! {
        static BRUSHES: RefCell<Vec<SomeBrush>> = const { RefCell::new(Vec::new()) };
        static TOLD: RefCell<Vec<(i32, BindingPriority)>> = const { RefCell::new(Vec::new()) };
        static ASKED: Cell<u32> = const { Cell::new(0) };
    }
    fn stands_for(number: &dyn AnyValue, brush: Option<&dyn AnyValue>) -> bool {
        let number = *number.as_any().downcast_ref::<i32>().unwrap();
        brush.is_none_or(|brush| BRUSHES.with(|brushes| brushes.borrow()[number as usize].any_value_eq(brush)))
    }
    fn hears(object: &FerroObject, property: &'static FerroProperty) -> bool {
        ASKED.set(ASKED.get() + 1);
        if !std::ptr::eq(property, Painted::number_property().as_property()) {
            return false;
        }
        let (priority, beside) = (object.value_priority(property), object.value_priority(Painted::paint_property().as_property()));
        let (number, brush) = (object.get_value(Painted::number_property()), object.get_value(Painted::paint_property()));
        let has_same = if priority == BindingPriority::Unset { beside != BindingPriority::LocalValue } else { beside <= priority && stands_for(&number, Some(&brush)) };
        if !has_same {
            TOLD.with(|told| told.borrow_mut().push((number, priority)));
        }
        !has_same
    }
    let run = |seed: u64, hearer: fn(&FerroObject) -> Option<(u64, Marks)>| {
        set_hooks(Box::leak(Box::new(Hooks {
            watch: |_, _| {},
            look: || {},
            is_own: |_| false,
            hears,
            hearer,
            hears_on: |_, property| if std::ptr::eq(property, Painted::number_property().as_property()) { Hears::Unless(Painted::paint_property().as_property(), stands_for) } else { Hears::No },
            hears_inherited: |_, _| true,
            asks_inherited: |_, _| true,
            assets: |_, _| None,
            keys: |_, _| {},
        })));
        let changing = [SolidColorBrush::new(), SolidColorBrush::new()];
        let brushes: Vec<SomeBrush> = vec![None, Some((&changing[0]).into()), Some(Rc::new(ImmutableSolidColorBrush::new(Colors::RED))), Some((&changing[1]).into()), Some(Rc::new(ImmutableSolidColorBrush::new(Colors::BLUE)))];
        BRUSHES.with(|known| known.replace(brushes.clone()));
        let mut chance = seed;
        let mut next = move |count: usize| {
            chance = chance.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
            (chance >> 40) as usize % count
        };
        let root = TestRoot::new();
        // The brush and the number of it, one of them, both the other way round, and those of two brushes.
        for (class, setters) in [("a", &[(0, 1), (1, 1)][..]), ("b", &[(0, 2), (1, 2)]), ("c", &[(1, 3)]), ("d", &[(0, 4)]), ("e", &[(1, 4), (0, 4)]), ("f", &[(0, 3), (1, 1)]), ("g", &[(0, 0), (1, 0)])] {
            let style = Style::with_selector(Selectors::class(Some(Selectors::of_type_info(None, Painted::TYPE)), class));
            for (property, brush) in setters {
                match property {
                    0 => style.add_setter(Setter::new(Painted::paint_property(), brushes[*brush].clone())),
                    _ => style.add_setter(Setter::new(Painted::number_property(), *brush as i32)),
                };
            }
            root.styles().add(&style);
        }
        let element = Painted::new();
        set_child(&root, &element);
        let mut seen = Vec::new();
        for _ in 0..60 {
            match next(12) {
                0 => element.set_value(Painted::paint_property(), brushes[next(5)].clone()),
                1 => element.set_value(Painted::number_property(), next(5) as i32),
                2 | 3 => element.clear_value(Painted::paint_property()),
                4 | 5 => element.clear_value(Painted::number_property()),
                _ => {
                    let class = ["a", "b", "c", "d", "e", "f", "g"][next(7)];
                    if !element.classes().remove(class) {
                        element.classes().add(class);
                    }
                }
            }
            let (number, brush) = (element.get_value(Painted::number_property()), element.get_value(Painted::paint_property()));
            let listens = changing.each_ref().map(listeners);
            assert_eq!(listens, changing.each_ref().map(|one| usize::from(brush == Some(one.into()))), "it listens to the brush it has");
            seen.push((number, listens, TOLD.with(RefCell::take)));
        }
        (seen, ASKED.replace(0))
    };
    let mut less = 0;
    for seed in 1..300 {
        let ((one_by_one, asked), (together, asked_together)) = (run(seed, |_| None), run(seed, |_| Some((1, Marks::default()))));
        let differs = one_by_one.iter().zip(&together).position(|(one, other)| one != other);
        assert_eq!(differs, None, "of seed {seed}: {:?}", differs.map(|at| (&one_by_one[at], &together[at])));
        less += asked - asked_together;
    }
    assert!(less > 1000, "{less} changes were settled together");
}

#[test]
fn a_handler_of_the_property_is_heard_until_it_is_gone() {
    let element = element();
    let before = hearing_version().load(Ordering::Relaxed);
    let guard = Layoutable::max_height_property().as_property().changed().add_class_handler::<Layoutable>(|_, _| {});
    assert_ne!(hearing_version().load(Ordering::Relaxed), before);
    assert_eq!(effects_on(&element, Layoutable::max_height_property(), |_| false), None);
    drop(guard);
    assert_eq!(effects_on(&element, Layoutable::max_height_property(), |_| false), Some(MEASURE));
}

#[test]
fn a_listener_of_the_object_is_told() {
    crate::ferro_thread_local! { static TOLD: Cell<Marks> = const { Cell::new(Marks { low: 0, high: 0 }) }; }
    set_hooks(&Hooks { watch: |_, bits| TOLD.set(bits), look: || {}, is_own: |_| false, hears: |_, _| true, hearer: |_| None, hears_on: |_, _| Hears::Yes, hears_inherited: |_, _| true, asks_inherited: |_, _| true, assets: |_, _| None, keys: |_, _| {} });
    let element = element();
    let id = Layoutable::width_property().as_property().id();
    let guard = element.property_changed_for(id, |_| {});
    assert_eq!(TOLD.get(), Marks::default(), "an object without a record tells nobody");
    element.set_record_number(5);
    drop(guard);
    let _one = element.property_changed_for(id, |_| {});
    assert_eq!(TOLD.get(), Marks::of(id));
    let _all = element.property_changed(|_| {});
    assert_eq!(TOLD.get(), Marks::ALL);
}

#[test]
fn a_change_nobody_hears_has_its_effects_without_being_raised() {
    crate::ferro_thread_local! { static ASKED: Cell<u32> = const { Cell::new(0) }; }
    let element = element();
    let raised = Rc::new(Cell::new(0));
    let set = |value: f64| {
        element.measure(crate::Size::new(100.0, 100.0));
        element.set_value(Layoutable::min_width_property(), value);
        assert!(!element.is_measure_valid(), "the effect is there either way");
    };
    // Without a binding every change is raised.
    set(1.0);
    set_hooks(&Hooks { watch: |_, _| {}, look: || {}, is_own: |_| false, hears: |_, property| { ASKED.set(ASKED.get() + u32::from(!property.is_direct())); false }, hearer: |_| None, hears_on: |_, _| Hears::Yes, hears_inherited: |_, _| true, asks_inherited: |_, _| true, assets: |_, _| None, keys: |_, _| {} });
    set(2.0);
    assert_eq!(ASKED.get(), 1);
    // Whoever listens is told, and the binding is asked once for every change, whoever else hears it.
    let told = raised.clone();
    let one = element.property_changed_for(Layoutable::min_width_property().as_property().id(), move |_| told.set(told.get() + 1));
    set(3.0);
    assert_eq!((raised.get(), ASKED.get()), (1, 2));
    drop(one);
    let told = raised.clone();
    let all = Layoutable::min_width_property().as_property().changed().add_class_handler::<Layoutable>(move |_, _| told.set(told.get() + 1));
    set(4.0);
    assert_eq!((raised.get(), ASKED.get()), (2, 3));
    drop(all);
    set(5.0);
    assert_eq!((raised.get(), ASKED.get()), (2, 4), "what the class knew is looked for again when a handler goes");
}

#[test]
fn the_listener_of_one_property_does_not_make_another_one_heard() {
    let one = Marks::of(29);
    assert!(one.have(29) && !one.have(29 + 64) && !one.have(28) && !one.have(29 + 64 * 31));
    let two = one.and(Marks::of(64 * 3 + 7));
    assert!(two.have(29) && two.have(64 * 3 + 7));
    assert!((0..4096).all(|id| Marks::ALL.have(id)));
    // Of the numbers below 2048 none has the marks of another one.
    assert_eq!((0..2048).filter(|id| one.have(*id)).count(), 1);
}

#[test]
fn whether_a_property_is_heard_is_exact_where_its_marks_are_not() {
    let element = element();
    let property = Layoutable::height_property().as_property();
    let id = property.id();
    // Two others: one with its lower mark, one with its upper one.
    let (lower, upper) = (id ^ 64, id ^ 1);
    let others = [lower, upper].map(|other| element.property_changed_for(other, |_| {}));
    assert!(watched_by(&element).have(id), "the marks say that it may be heard");
    assert!(!is_watched(&element, property), "nobody hears it");
    let one = element.property_changed_for(id, |_| {});
    assert!(is_watched(&element, property));
    drop(one);
    assert!(!is_watched(&element, property), "whoever listened is gone");
    drop(others);
    let transitions = with_transitions(&element);
    transitions.add(transition_of_the_height());
    assert!(is_watched(&element, property), "a transition of it hears it");
    assert!(!is_watched(&element, Layoutable::width_property().as_property()));
    let _all = element.property_changed(|_| {});
    assert!(is_watched(&element, Layoutable::width_property().as_property()), "one for all of them does too");
}

/// Gives an element an empty list of transitions, which it has from then on.
fn with_transitions(element: &Ref<Layoutable>) -> Transitions {
    element.enable_transitions();
    let transitions = Transitions::new();
    let animated: &Animatable = (**element).upcast();
    animated.set_transitions(Some(transitions.clone()));
    transitions
}

fn transition_of_the_height() -> Rc<dyn crate::animation::ITransition> {
    let transition = DoubleTransition::new();
    transition.set_property(Some(Layoutable::height_property()));
    transition.into()
}

#[test]
fn an_object_with_a_transition_hears_the_property_of_it() {
    crate::ferro_thread_local! { static TOLD: Cell<Marks> = const { Cell::new(Marks { low: 0, high: 0 }) }; }
    set_hooks(&Hooks { watch: |_, bits| TOLD.set(bits), look: || {}, is_own: |_| false, hears: |_, _| true, hearer: |_| None, hears_on: |_, _| Hears::Yes, hears_inherited: |_, _| true, asks_inherited: |_, _| true, assets: |_, _| None, keys: |_, _| {} });
    let element = element();
    element.set_record_number(5);
    let transitions = with_transitions(&element);
    assert_eq!((watched_by(&element), TOLD.get()), (Marks::default(), Marks::default()), "a list without transitions starts none");
    transitions.add(transition_of_the_height());
    let height = Marks::of(Layoutable::height_property().as_property().id());
    assert_eq!((watched_by(&element), TOLD.get()), (height, height), "one that comes later is told");
    assert!(is_watched(&element, Layoutable::height_property().as_property()));

    // A brush is no element and may have transitions, too.
    let brush = crate::media::SolidColorBrush::new();
    let animated: &Animatable = (*brush).upcast();
    let of_brush = Transitions::new();
    let transition = DoubleTransition::new();
    transition.set_property(Some(crate::media::Brush::opacity_property()));
    let transition: Rc<dyn crate::animation::ITransition> = transition.into();
    of_brush.add(transition);
    animated.set_transitions(Some(of_brush));
    animated.enable_transitions();
    let opacity = crate::media::Brush::opacity_property().as_property();
    assert_eq!(watched_by((*brush).upcast()), Marks::of(opacity.id()));
    assert!(is_watched((*brush).upcast(), opacity));
}

fn opacity_transition() -> Rc<dyn crate::animation::ITransition> {
    let transition = DoubleTransition::new();
    transition.set_property(Some(Visual::opacity_property()));
    transition.into()
}

#[test]
fn the_meta_word_of_a_slot_is_the_one_the_store_writes() {
    let element = element();
    element.set_width(12.0);
    let layout: StoreLayout = FerroObject::store_layout();
    let object: &FerroObject = (*element).upcast();
    // SAFETY: the offsets are those of the store of the object.
    let (ids, meta, state) = unsafe {
        let at = std::ptr::from_ref(object).cast::<u8>();
        (at.add(layout.ids as usize).cast::<[u16; 8]>().read(), at.add(layout.meta as usize).cast::<[u16; 8]>().read(), at.add(layout.state as usize).cast::<u64>().read())
    };
    let slot = ids.iter().position(|id| u32::from(*id) == Layoutable::width_property().as_property().id()).unwrap();
    assert_eq!(Some(meta[slot]), slot_meta(Layoutable::width_property()));
    assert_eq!(state & 15, 1);
    assert_eq!(slot_meta(Layoutable::margin_property()), None);
}

#[test]
fn a_foreign_property_concerns_the_transitions_alone() {
    let property = FerroProperty::register::<Layoutable, f64>("Foreign", 0.0);
    property.as_property().mark_foreign();
    let element = element();
    assert!(!concerns_classes(&element, property.as_property()) && concerns_classes(&element, Layoutable::width_property().as_property()));
    let transitions = with_transitions(&element);
    assert!(!concerns_classes(&element, property.as_property()));
    transitions.add(transition_of_the_height());
    assert!(!concerns_classes(&element, property.as_property()), "one for another property");
    let transition = DoubleTransition::new();
    transition.set_property(Some(property));
    transitions.add(transition.into());
    assert!(concerns_classes(&element, property.as_property()));
}

#[test]
fn a_value_put_over_that_of_a_style_is_the_one_a_write_leaves() {
    let property = Class1::double_property();
    for (value, is_other) in [(5.0, true), (10.0, false)] {
        let (put, written) = (Styled::new(), Styled::new());
        assert_eq!(put_over(&put.element, property, value), Some((10.0, is_other)));
        written.element.set_value(property, value);
        assert_eq!((put.now(), put.told()), (written.now(), Vec::new()), "the binding tells it");
        // There is a value to replace now.
        assert_eq!(put_over(&put.element, property, 1.0), None);
        for styled in [&put, &written] {
            styled.element.classes().add("on");
            styled.told();
            styled.element.clear_value(property);
        }
        assert_eq!((put.now(), put.told()), (written.now(), written.told()));
    }
}

#[test]
fn a_value_is_put_over_the_default_and_under_nothing() {
    let element = element();
    assert_eq!(put_over(&element, Layoutable::max_width_property(), 7.0), Some((f64::INFINITY, true)));
    assert_eq!(element.max_width(), 7.0);
    let margin = crate::Thickness::uniform(3.0);
    assert_eq!(put_over(&element, Layoutable::margin_property(), margin), Some((crate::Thickness::default(), true)));
    assert_eq!(element.margin(), margin);
    let alignment = Layoutable::horizontal_alignment_property().as_property();
    let members = alignment.members().unwrap();
    let number = members.number_of(&crate::layout::HorizontalAlignment::Right).unwrap();
    let default = members.number_of(&crate::layout::HorizontalAlignment::Stretch).unwrap();
    assert_eq!(put_member_over(&element, alignment, number), Some((default, true)));
    assert_eq!(element.horizontal_alignment(), crate::layout::HorizontalAlignment::Right);
    // What is inherited has more to it, and a value above the local ones hides this one.
    assert_eq!(put_over(&element, Layoutable::use_layout_rounding_property(), false), None);
    let animated = element.set_value_with_priority(Layoutable::min_width_property(), 4.0, BindingPriority::Animation);
    assert_eq!(put_over(&element, Layoutable::min_width_property(), 2.0), None);
    assert_eq!(element.min_width(), 4.0);
    drop(animated);
}

/// The local values of two properties that are exchanged are those two writes leave: the ones before come back, each value is released once, and who inherits one finds the other one.
#[test]
fn two_values_are_exchanged_where_both_are() {
    let (root, child) = (TestRoot::new(), element());
    set_child(&root, &child);
    let data = crate::StyledElement::data_context_property();
    let place: &'static crate::StyledProperty<crate::Thickness> = FerroProperty::register_with::<crate::Visual, crate::Thickness>("Exchanged", crate::StyledPropertyOptions::new(crate::Thickness::default()));
    let model = |number: i32| Some(Rc::new(number) as crate::BoxedValue);
    let number = |value: &Option<crate::BoxedValue>| value.as_ref().and_then(|value| value.downcast_ref::<i32>().copied());
    let margin = crate::Thickness::uniform;
    let version = || crate::property_store::inherited_version().load(std::sync::atomic::Ordering::Relaxed);
    let refuses = || exchange(&root, data, place, || unreachable!("nothing is done")).is_none();
    // One of the two has no value of its own yet.
    let first = model(1);
    root.set_data_context(first.clone());
    assert!(refuses() && !has_both(&root, data.as_property(), place.as_property()));
    root.set_value(place, margin(1.0));
    assert!(has_both(&root, data.as_property(), place.as_property()));

    let (second, seen) = (model(2), version());
    let before = exchange(&root, data, place, || (second.clone(), margin(2.0))).expect("both have a value");
    assert_eq!((number(&before.0), before.1), (Some(1), margin(1.0)));
    assert_eq!((number(&root.data_context()), root.get_value(place), number(&child.data_context())), (Some(2), margin(2.0), Some(2)));
    assert_ne!(version(), seen);
    drop(before);
    let held = |value: &Option<crate::BoxedValue>| Rc::strong_count(value.as_ref().unwrap());
    assert_eq!((held(&first), held(&second)), (1, 2));

    // Whoever looks at a value has it as long as they look.
    root.with_value(place, |value| assert!(refuses() && *value == margin(2.0)));
    assert!(has_both(&root, data.as_property(), place.as_property()));
    // A value that is checked goes the way that checks it, and so does one under another one.
    root.set_width(5.0);
    assert!(exchange(&root, data, Layoutable::width_property(), || unreachable!("it is checked")).is_none());
    let animated = root.set_value_with_priority(place, margin(9.0), BindingPriority::Animation);
    assert!(refuses() && root.get_value(place) == margin(9.0));
    drop(animated);
    root.clear_value(data);
    assert!(refuses() && held(&second) == 1 && child.data_context().is_none());
}

#[test]
fn a_value_that_is_taken_away_leaves_what_a_clear_leaves() {
    let property = Class1::double_property();
    for is_on in [false, true] {
        let (taken, cleared) = (Styled::new(), Styled::new());
        for styled in [&taken, &cleared] {
            styled.element.set_value(property, 5.0);
            if is_on {
                styled.element.classes().add("on");
            }
            styled.told();
        }
        cleared.element.clear_value(property);
        let is_taken = take_away(&taken.element, property.as_property());
        assert!(is_taken, "{is_on}");
        assert_eq!((taken.now(), taken.told()), (cleared.now(), Vec::new()), "the binding tells it");
        assert!(!take_away(&taken.element, property.as_property()), "there is none any more");
        cleared.told();
        // What the styles give later is told as before.
        for styled in [&taken, &cleared] {
            if is_on {
                styled.element.classes().remove("on");
            } else {
                styled.element.classes().add("on");
            }
        }
        assert_eq!((taken.now(), taken.told()), (cleared.now(), cleared.told()));
    }

    let element = element();
    element.set_max_width(7.0);
    let before = element.values().value_generation();
    assert!(take_away(&element, Layoutable::max_width_property().as_property()));
    assert!(element.max_width().is_infinite() && element.values().value_generation() != before, "who kept the value asks again");
    // There is more to do for what is inherited, below an animation, and for a current value.
    element.set_use_layout_rounding(false);
    element.set_min_width(2.0);
    let animated = element.set_value_with_priority(Layoutable::min_width_property(), 4.0, BindingPriority::Animation);
    element.set_current_value(Layoutable::max_height_property(), 3.0);
    for property in [Layoutable::use_layout_rounding_property().as_property(), Layoutable::min_width_property().as_property(), Layoutable::max_height_property().as_property()] {
        assert!(!take_away(&element, property), "{}", property.name());
    }
    assert_eq!((element.use_layout_rounding(), element.min_width(), element.max_height()), (false, 4.0, 3.0));
    drop(animated);
}

/// A change as it is told: the old value, the new one and its priority.
type Told = (f64, f64, BindingPriority);

/// An element of a class with styles that give `Double` 10, and 20 with the class `on`, and what is told of the property.
struct Styled {
    element: Ref<Class1>,
    told: Rc<RefCell<Vec<Told>>>,
    root: Ref<TestRoot>,
}

impl Styled {
    fn new() -> Self {
        let root = TestRoot::new();
        for (class, value) in [(None, 10.0), (Some("on"), 20.0)] {
            let selector = Selectors::of_type_info(None, Class1::TYPE);
            let selector = class.map_or(selector.clone(), |class| Selectors::class(Some(selector.clone()), class));
            let style = Style::with_selector(selector);
            style.add_setter(Setter::new(Class1::double_property(), value));
            root.styles().add(&style);
        }
        let element = Class1::new();
        set_child(&root, &element);
        let told: Rc<RefCell<Vec<Told>>> = Rc::default();
        let log = told.clone();
        element
            .property_changed_for(Class1::double_property().as_property().id(), move |change| {
                log.borrow_mut().push((change.get_old_value::<f64>().unwrap(), change.get_new_value::<f64>(), change.priority()));
            })
            .detach();
        Self { element, told, root }
    }

    /// The value, who gives it, and whether the element has an effective value for the property: a full look leaves one.
    fn now(&self) -> (f64, BindingPriority, bool) {
        let property = Class1::double_property();
        let values = self.element.values();
        (self.element.double(), values.get_priority(property.as_property()), values.get_effective_value(property.as_property()).is_some())
    }

    fn told(&self) -> Vec<Told> {
        self.told.take()
    }
}

/// While the values of an element are told by looks, as where a state gives a property with a current value another one, nobody waits for a property without a giver: its value stays.
#[test]
fn a_look_changes_only_what_something_gives() {
    let root = TestRoot::new();
    let of_type = || Selectors::of_type_info(None, Class1::TYPE);
    let always = Style::with_selector(of_type());
    always.add_setter(Setter::new(Visual::opacity_property(), 0.5));
    let on = Style::with_selector(Selectors::class(Some(of_type()), "on"));
    on.add_setter(Setter::new(Class1::double_property(), 20.0));
    on.add_setter(Setter::new(Layoutable::height_property(), 7.0));
    root.styles().add(&always);
    root.styles().add(&on);
    let element = Class1::new();
    set_child(&root, &element);
    element.set_current_value(Layoutable::width_property(), 5.0);
    element.set_current_value(Visual::opacity_property(), 0.25);
    element.set_current_value(Layoutable::height_property(), 9.0);
    let asks = |object: &FerroObject| {
        [Layoutable::width_property(), Layoutable::min_width_property(), Visual::opacity_property(), Layoutable::height_property()].map(|property| is_to_come(object, property.as_property()))
    };
    let answers: Rc<RefCell<Vec<[bool; 4]>>> = Rc::default();
    let log = answers.clone();
    element.property_changed_for(Class1::double_property().as_property().id(), move |change| log.borrow_mut().push(asks(change.sender()))).detach();
    assert_eq!(asks(&element), [false; 4], "no state changes");
    element.classes().add("on");
    assert_eq!(answers.take(), [[false, false, true, true]]);
    assert_eq!((element.width(), element.height(), element.double()), (5.0, 7.0, 20.0));
}

/// An element that had a current value goes from its last style by a look at all its values: who hears that one goes knows that another one goes next, and waits for the end of that.
#[test]
fn what_goes_with_the_last_style_is_still_to_come() {
    crate::ferro_thread_local! {
        static ENDS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    }
    let properties = [Layoutable::height_property(), Layoutable::min_width_property()].map(StyledProperty::as_property);
    for has_current in [false, true] {
        let root = TestRoot::new();
        let style = Style::with_selector(Selectors::of_type_info(None, Class1::TYPE));
        style.add_setter(Setter::new(Layoutable::height_property(), 7.0));
        style.add_setter(Setter::new(Layoutable::min_width_property(), 3.0));
        let element = Class1::new();
        if has_current {
            element.set_current_value(Layoutable::height_property(), 9.0);
        }
        root.styles().add(&style);
        set_child(&root, &element);
        assert_eq!((element.height(), element.min_width()), (7.0, 3.0));
        let told: Rc<RefCell<Vec<[bool; 2]>>> = Rc::default();
        for property in properties {
            let log = told.clone();
            element.property_changed_for(property.id(), move |change| log.borrow_mut().push(properties.map(|property| is_to_come(change.sender(), property)))).detach();
        }
        wait_for_state(Some(|going| ENDS.with(|ends| ends.borrow_mut().push(going))));
        remove_child(&root, &element);
        wait_for_state(None);
        assert!(element.height().is_nan() && element.min_width() == 0.0, "{has_current}");
        let told = told.take();
        assert!(told.len() == 2 && told[0].iter().filter(|is| **is).count() == 1 && told[1] == [false; 2], "{has_current}: {told:?}");
        assert_eq!(ENDS.take().last(), Some(&0), "{has_current}: who waits hears of the end");
        assert_eq!((states_going(), properties.map(|property| is_to_come(&element, property))), (0, [false; 2]));
    }
}

/// Which of two properties has a current value is asked at once, and says what the two questions for each of them say: the first one where both have, and none where the
/// second one has no value.
#[test]
fn one_question_says_which_of_two_properties_has_a_current_value() {
    let root = TestRoot::new();
    let style = Style::with_selector(Selectors::of_type_info(None, Class1::TYPE));
    style.add_setter(Setter::new(Visual::opacity_property(), 0.5));
    root.styles().add(&style);
    let element = Class1::new();
    set_child(&root, &element);
    let all = [Layoutable::width_property(), Layoutable::height_property(), Visual::opacity_property(), Layoutable::min_width_property()].map(StyledProperty::as_property);
    let compare = |expected: [bool; 4]| {
        assert_eq!(all.map(|property| element.value_is_overridden(property)), expected);
        for (first, second) in all.iter().flat_map(|first| all.iter().map(move |second| (*first, *second))) {
            let is = |property: &'static FerroProperty| element.value_is_overridden(property);
            let known = is(first).then_some(true).or(is(second).then_some(false)).filter(|_| element.is_set(second));
            let answer = current_of(&element, first, second);
            // Two properties may have the same bit: then the first one is found where the second one has no value.
            assert!(answer == known || !element.is_set(second) && is(first) && answer == Some(true), "{} and {}: {answer:?}", first.name(), second.name());
        }
    };
    compare([false; 4]);
    element.set_height(3.0);
    compare([false; 4]);
    element.set_current_value(Layoutable::width_property(), 5.0);
    compare([true, false, false, false]);
    element.set_current_value(Visual::opacity_property(), 0.25);
    compare([true, false, true, false]);
    element.set_current_value(Layoutable::height_property(), 4.0);
    compare([true, true, true, false]);
    element.clear_value(Layoutable::width_property());
    compare([false, true, true, false]);
}

/// A handler has a style give a property its first value while the element is told of another one: who asks then has it already, or hears that it may come, and it is told once. The handler
/// has the rest told by looks, and with a current value of what the state gives all is.
#[test]
fn a_first_value_that_a_handler_brings_is_told_once() {
    for by_looks in [false, true] {
        a_handler_brings_a_first_value(by_looks);
    }
}

fn a_handler_brings_a_first_value(by_looks: bool) {
    let root = TestRoot::new();
    let style = |class: &str, setter: Rc<Setter>| {
        let style = Style::with_selector(Selectors::class(Some(Selectors::of_type_info(None, Class1::TYPE)), class));
        style.add_setter(setter);
        style
    };
    let on = style("on", Setter::new(Class1::double_property(), 20.0));
    on.add_setter(Setter::new(Layoutable::height_property(), 7.0));
    root.styles().add(&on);
    root.styles().add(&style("more", Setter::new(Layoutable::min_width_property(), 3.0)));
    let element = Class1::new();
    set_child(&root, &element);
    element.set_current_value(Layoutable::width_property(), 5.0);
    if by_looks {
        element.set_current_value(Layoutable::height_property(), 9.0);
    }
    let told: Rc<RefCell<Vec<(&str, f64, bool)>>> = Rc::default();
    let log = told.clone();
    let asks = |object: &FerroObject| is_to_come(object, Layoutable::min_width_property().as_property());
    element
        .property_changed_for(Class1::double_property().as_property().id(), move |change| {
            log.borrow_mut().push(("double", change.get_new_value::<f64>(), asks(change.sender())));
            if change.get_new_value::<f64>() != 20.0 {
                return;
            }
            change.sender().downcast_ref::<StyledElement>().unwrap().classes().add("more");
            log.borrow_mut().push(("brought", change.sender().get_value(Layoutable::min_width_property()), asks(change.sender())));
        })
        .detach();
    let log = told.clone();
    element.property_changed_for(Layoutable::min_width_property().as_property().id(), move |change| log.borrow_mut().push(("min width", change.get_new_value::<f64>(), true))).detach();
    element.classes().add("on");
    let told = told.take();
    assert_eq!(told.first(), Some(&("double", 20.0, false)), "{by_looks}: {told:?}");
    assert_eq!(told.iter().filter(|one| one.0 == "min width").collect::<Vec<_>>(), [&("min width", 3.0, true)], "{by_looks}: {told:?}");
    assert!(told.iter().any(|one| one.0 == "brought" && (one.1 == 3.0 || one.2)), "{by_looks}: {told:?}");
    assert_eq!((element.width(), element.min_width(), element.height(), element.double()), (5.0, 3.0, 7.0, 20.0), "{by_looks}");
    element.classes().remove("on");
    element.classes().remove("more");
    assert_eq!((element.width(), element.min_width(), element.double()), (5.0, 0.0, 0.0), "{by_looks}");
}

#[test]
fn a_cleared_local_value_leaves_that_of_the_style_without_a_look() {
    let styled = Styled::new();
    let property = Class1::double_property();
    assert_eq!(styled.now(), (10.0, BindingPriority::Style, false));
    let clears: [fn(&FerroObject); 2] = [
        |element| element.clear_value(Class1::double_property()),
        |element| element.values().clear_local_value(element, Class1::double_property().as_property()),
    ];
    for clear in clears {
        styled.element.set_value(property, 5.0);
        assert_eq!(styled.now(), (5.0, BindingPriority::LocalValue, false));
        clear(&styled.element);
        assert_eq!(styled.now(), (10.0, BindingPriority::Style, false));
        assert_eq!(styled.told(), [(10.0, 5.0, BindingPriority::LocalValue), (5.0, 10.0, BindingPriority::Style)]);
    }
    // The same value: the giver is another one, and nothing is told.
    styled.element.set_value(property, 10.0);
    styled.element.clear_value(property);
    assert_eq!((styled.now(), styled.told()), ((10.0, BindingPriority::Style, false), Vec::new()));
}

#[test]
fn a_cleared_local_value_leaves_what_the_styles_give_by_then() {
    let styled = Styled::new();
    let property = Class1::double_property();
    styled.element.set_value(property, 5.0);
    // The local value hides what the rules do meanwhile.
    styled.element.classes().add("on");
    assert_eq!(styled.now(), (5.0, BindingPriority::LocalValue, false));
    styled.told();
    styled.element.clear_value(property);
    assert_eq!(styled.now(), (20.0, BindingPriority::StyleTrigger, false));
    styled.element.classes().remove("on");
    assert_eq!(styled.now(), (10.0, BindingPriority::Style, false));
    assert_eq!(styled.told(), [(5.0, 20.0, BindingPriority::StyleTrigger), (20.0, 10.0, BindingPriority::Style)]);
    // Without a style the default is what is left.
    styled.element.set_value(property, 5.0);
    styled.root.styles().clear();
    assert_eq!(styled.now().0, 5.0);
    styled.element.clear_value(property);
    assert_eq!(styled.now(), (0.0, BindingPriority::Unset, false));
}

#[test]
fn a_frame_under_a_cleared_local_value_is_looked_at() {
    // A value given at the priority of a template is weaker than a local one and stronger than a style without a condition.
    let styled = Styled::new();
    let property = Class1::double_property();
    let given = styled.element.set_value_with_priority(property, 15.0, BindingPriority::Template);
    styled.element.set_value(property, 5.0);
    styled.told();
    styled.element.clear_value(property);
    assert_eq!((styled.now().0, styled.now().1), (15.0, BindingPriority::Template));
    assert_eq!(styled.told(), [(5.0, 15.0, BindingPriority::Template)]);
    // Without the frame the style gives the value again.
    styled.element.set_value(property, 5.0);
    given.unwrap().dispose();
    styled.element.clear_value(property);
    assert_eq!((styled.now().0, styled.now().1), (10.0, BindingPriority::Style));
}

#[test]
fn a_handler_of_the_cleared_value_may_set_it_again() {
    let styled = Styled::new();
    let property = Class1::double_property();
    styled.element.set_value(property, 5.0);
    styled.told();
    let weak = styled.element.downgrade();
    styled
        .element
        .property_changed_for(property.as_property().id(), move |change| {
            if change.get_new_value::<f64>() == 10.0 {
                weak.upgrade().unwrap().set_value(Class1::double_property(), 7.0);
            }
        })
        .detach();
    styled.element.clear_value(property);
    assert_eq!(styled.now(), (7.0, BindingPriority::LocalValue, false));
    assert_eq!(styled.told(), [(5.0, 10.0, BindingPriority::Style), (10.0, 7.0, BindingPriority::LocalValue)]);
}

#[test]
fn a_local_value_cleared_while_styles_are_applied_stays() {
    // The look at the end of the styles keeps local values, and the one the value would be cleared with does not take place.
    for shares in [false, true] {
        testing::use_new_engine(shares);
        let styled = Styled::new();
        let property = Class1::double_property();
        styled.element.set_value(property, 5.0);
        styled.told();
        testing::begin_styling(&styled.element);
        styled.element.clear_value(property);
        assert_eq!((styled.element.double(), styled.told()), (5.0, Vec::new()));
        testing::end_styling(&styled.element);
        assert_eq!((styled.now().0, styled.now().1, styled.told()), (5.0, BindingPriority::LocalValue, Vec::new()));
        styled.element.clear_value(property);
        assert_eq!((styled.now().0, styled.now().1), (10.0, BindingPriority::Style));
        assert_eq!(styled.told(), [(5.0, 10.0, BindingPriority::Style)]);
    }
}

#[test]
fn an_inherited_value_under_a_cleared_one_is_counted_and_told_below() {
    // What descendants inherit is held by somebody: the holder has to be known before the value may be left to a state.
    let root = TestRoot::new();
    let style = Style::with_selector(Selectors::of_type_info(None, Class1::TYPE));
    style.add_setter(Setter::new(Layoutable::use_layout_rounding_property(), false));
    root.styles().add(&style);
    let (above, below) = (Class1::new(), Layoutable::new());
    set_child(&root, &above);
    set_child(&above, &below);
    assert!(!below.use_layout_rounding());
    above.set_use_layout_rounding(true);
    assert!(below.use_layout_rounding());
    let told: Rc<RefCell<Vec<bool>>> = Rc::default();
    let log = told.clone();
    let _listener = below.property_changed_for(Layoutable::use_layout_rounding_property().as_property().id(), move |change| {
        log.borrow_mut().push(change.get_new_value::<bool>());
    });
    above.clear_value(Layoutable::use_layout_rounding_property());
    assert!(!above.use_layout_rounding() && !below.use_layout_rounding());
    assert_eq!(told.take(), [false]);
}

/// Both engines tell the same and give the same where values are set and cleared over styles that come and go.
#[test]
fn values_cleared_over_styles_are_those_of_an_engine_that_looks() {
    let run = |shares: bool| {
        testing::use_new_engine(shares);
        let styled = Styled::new();
        let property = Class1::double_property();
        let mut seen = Vec::new();
        // Every order of four steps, so that each follows each.
        for order in 0..5_usize.pow(4) {
            for step in 0..4 {
                match order / 5_usize.pow(step) % 5 {
                    0 => styled.element.set_value(property, 5.0),
                    1 => styled.element.clear_value(property),
                    2 => styled.element.classes().add("on"),
                    3 => {
                        styled.element.classes().remove("on");
                    }
                    _ => styled.element.set_current_value(property, 30.0),
                }
                seen.push((styled.now().0, styled.now().1, styled.told()));
            }
        }
        testing::use_new_engine(true);
        seen
    };
    let (looks, shares) = (run(false), run(true));
    let differs = looks.iter().zip(&shares).position(|(looks, shares)| looks != shares);
    assert_eq!(differs, None, "{:?}", differs.map(|at| (&looks[at], &shares[at])));
}

/// Hooks of a binding nobody of which hears anything, that counts what it is asked: not what a measure says of its result, which is a direct property.
fn count_questions() -> impl Fn() -> u32 {
    crate::ferro_thread_local! { static ASKED: Cell<u32> = const { Cell::new(0) }; }
    set_hooks(&Hooks { watch: |_, _| {}, look: || {}, is_own: |_| false, hears: |_, property| { ASKED.with(|asked| asked.set(asked.get() + u32::from(!property.is_direct()))); false }, hearer: |_| None, hears_on: |_, _| Hears::Yes, hears_inherited: |_, _| true, asks_inherited: |_, _| true, assets: |_, _| None, keys: |_, _| {} });
    ASKED.with(|asked| asked.set(0));
    || ASKED.with(|asked| asked.replace(0))
}

#[test]
fn a_style_settles_what_it_changes() {
    let root = TestRoot::new();
    let style = Style::with_selector(Selectors::class(Some(Selectors::of_type_info(None, Class1::TYPE)), ":on"));
    style.add_setter(Setter::new(Layoutable::min_width_property(), 40.0));
    style.add_setter(Setter::new(Visual::opacity_property(), 0.5));
    root.styles().add(&style);
    let element = Class1::new();
    set_child(&root, &element);
    let questions = count_questions();
    for (is_on, width, opacity) in [(true, 40.0, 0.5), (false, 0.0, 1.0)] {
        element.measure(crate::Size::new(100.0, 100.0));
        element.pseudo_classes().set(":on", is_on);
        assert_eq!((element.min_width(), element.opacity()), (width, opacity));
        // The effect is there, and the binding was asked once for each change.
        assert!(!element.is_measure_valid());
        assert_eq!(questions(), 2);
    }
    // A value cleared over the style is settled like any other.
    element.pseudo_classes().set(":on", true);
    element.set_min_width(5.0);
    element.measure(crate::Size::new(100.0, 100.0));
    questions();
    element.clear_value(Layoutable::min_width_property());
    assert_eq!((element.min_width(), element.is_measure_valid(), questions()), (40.0, false, 1));
}

/// What nobody hears is given together at the end of a change of state: after any history the values and the validity of the layout are those of a
/// binding that is asked for each change, and so is all that a handler sees while it is told another one.
#[test]
fn what_is_settled_together_is_what_is_settled_one_by_one() {
    type Seen = Vec<(u32, [f64; 6], bool, bool)>;
    fn now(element: &Class1, by: u32) -> (u32, [f64; 6], bool, bool) {
        let values = [element.min_width(), element.min_height(), element.max_width(), element.margin().left, element.opacity(), element.double()];
        // The layout keeps what it read before. Both ways could have the same old value there, so the store is asked too.
        let sizes = [Layoutable::min_width_property(), Layoutable::min_height_property(), Layoutable::max_width_property()].map(|property| element.get_value(property));
        let (margin, opacity) = (element.get_value(Layoutable::margin_property()).left, element.get_value(Visual::opacity_property()));
        assert_eq!(values[..5], [sizes[0], sizes[1], sizes[2], margin, opacity], "what is kept is what the store has");
        (by, values, element.is_measure_valid(), element.is_arrange_valid())
    }
    crate::ferro_thread_local! { static TOGETHER: Cell<u32> = const { Cell::new(0) }; }
    let properties: [&'static FerroProperty; 6] = [
        Layoutable::min_width_property().as_property(),
        Layoutable::min_height_property().as_property(),
        Layoutable::max_width_property().as_property(),
        Layoutable::margin_property().as_property(),
        Visual::opacity_property().as_property(),
        Class1::double_property().as_property(),
    ];
    let run = |seed: u64, hearer: fn(&FerroObject) -> Option<(u64, Marks)>| -> Seen {
        // The binding hears the maximum of the width: that one is told, whatever goes with it.
        let hears_on = |_: u64, property: &'static FerroProperty| {
            TOGETHER.set(TOGETHER.get() + 1);
            if std::ptr::eq(property, Layoutable::max_width_property().as_property()) { Hears::Yes } else { Hears::No }
        };
        let hears = |_: &FerroObject, property: &'static FerroProperty| std::ptr::eq(property, Layoutable::max_width_property().as_property());
        set_hooks(Box::leak(Box::new(Hooks { watch: |_, _| {}, look: || {}, is_own: |_| false, hears, hearer, hears_on, hears_inherited: |_, _| true, asks_inherited: |_, _| true, assets: |_, _| None, keys: |_, _| {} })));
        let mut chance = seed;
        let mut next = move |count: usize| {
            chance = chance.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
            (chance >> 40) as usize % count
        };
        let root = TestRoot::new();
        for (class, setters) in [("a", &[0, 1, 3][..]), ("b", &[0, 4, 1]), ("c", &[5, 3, 0]), ("d", &[2, 1]), ("e", &[4, 5]), ("f", &[1])] {
            let style = Style::with_selector(Selectors::class(Some(Selectors::of_type_info(None, Class1::TYPE)), class));
            let value = f64::from(class.as_bytes()[0]) - 90.0;
            for property in setters {
                match property {
                    0 => style.add_setter(Setter::new(Layoutable::min_width_property(), value)),
                    1 => style.add_setter(Setter::new(Layoutable::min_height_property(), value)),
                    2 => style.add_setter(Setter::new(Layoutable::max_width_property(), 100.0 * value)),
                    3 => style.add_setter(Setter::new(Layoutable::margin_property(), crate::Thickness::uniform(value))),
                    4 => style.add_setter(Setter::new(Visual::opacity_property(), value / 100.0)),
                    _ => style.add_setter(Setter::new(Class1::double_property(), value)),
                };
            }
            root.styles().add(&style);
        }
        let element = Class1::new();
        set_child(&root, &element);
        let seen: Rc<RefCell<Seen>> = Rc::default();
        let mut listeners = Vec::new();
        let mut class = "a";
        for _ in 0..60 {
            // Often the one before: the element goes back and forth, by a way it knows the second time.
            if next(2) == 0 {
                class = ["a", "b", "c", "d", "e", "f"][next(6)];
            }
            match next(12) {
                0..5 => {
                    if !element.classes().remove(class) {
                        element.classes().add(class);
                    }
                }
                5 => element.set_min_width(7.0),
                6 => element.clear_value(Layoutable::min_width_property()),
                7 => element.set_current_value(Layoutable::min_height_property(), 3.0),
                8 => {
                    listeners.pop();
                }
                9 | 10 => {
                    // One that only looks, or one that gives the element a value, a class or another listener.
                    let (id, does) = (properties[next(6)].id(), next(5));
                    let (weak, log) = (element.downgrade(), seen.clone());
                    listeners.push(element.property_changed_for(id, move |_| {
                        let element = weak.upgrade().unwrap();
                        log.borrow_mut().push(now(&element, id));
                        match does {
                            0 => element.set_margin(crate::Thickness::uniform(2.0)),
                            1 => element.classes().add("f"),
                            2 => {
                                let (weak, log) = (element.downgrade(), log.clone());
                                let id = Layoutable::min_height_property().as_property().id();
                                element.property_changed_for(id, move |_| log.borrow_mut().push(now(&weak.upgrade().unwrap(), id))).detach();
                            }
                            _ => {}
                        }
                    }));
                }
                _ => {
                    element.measure(crate::Size::new(500.0, 500.0));
                    element.arrange(crate::Rect::new(0.0, 0.0, 500.0, 500.0));
                }
            }
            seen.borrow_mut().push(now(&element, 0));
        }
        drop(listeners);
        seen.take()
    };
    let mut turns = 0;
    for seed in 1..300 {
        let one_by_one = run(seed, |_| None);
        assert_eq!(TOGETHER.replace(0), 0);
        crate::property_store::take_turns();
        let together = run(seed, |_| Some((1, Marks::default())));
        assert_ne!(TOGETHER.replace(0), 0);
        turns += crate::property_store::take_turns();
        let differs = one_by_one.iter().zip(&together).position(|(one, other)| one != other).or_else(|| (one_by_one.len() != together.len()).then_some(0));
        assert_eq!(differs, None, "of seed {seed}: {:?}", differs.map(|at| (&one_by_one[at], &together[at])));
    }
    assert!(turns > 100, "{turns} times the way was known");
}

/// Only a brush, a pen or a transform may be used without a listener: an element that goes an edge of its styles, inherits a value, gets a listener or a
/// record is not asked, and one of the three is, whatever else is heard on it.
#[test]
fn no_element_is_asked_whether_it_is_used() {
    use crate::media::{used::ASKED, Brush, SolidColorBrush};
    crate::ferro_thread_local! {
        static LOOKS: Cell<u32> = const { Cell::new(0) };
        static TOLD: Cell<Marks> = const { Cell::new(Marks::ALL) };
    }
    set_hooks(&Hooks {
        watch: |_, marks| TOLD.set(marks),
        look: || {},
        is_own: |_| false,
        hears: |_, _| false,
        hearer: |_| {
            LOOKS.set(LOOKS.get() + 1);
            Some((1, Marks::default()))
        },
        hears_on: |_, _| Hears::No,
        hears_inherited: |_, _| true,
        asks_inherited: |_, _| true,
        assets: |_, _| None,
        keys: |_, _| {},
    });
    let root = TestRoot::new();
    let style = Style::with_selector(Selectors::class(Some(Selectors::of_type_info(None, Class1::TYPE)), "on"));
    style.add_setter(Setter::new(Visual::opacity_property(), 0.5));
    root.styles().add(&style);
    let element = Class1::new();
    element.set_record_number(1);
    set_child(&root, &element);
    element.apply_styling();

    LOOKS.set(0);
    for (is_on, opacity) in [(true, 0.5), (false, 1.0)] {
        element.classes().set("on", is_on);
        assert_eq!(element.opacity(), opacity);
        assert!(LOOKS.replace(0) > 0, "who hears the edge is looked up");
    }
    let inherited = FerroProperty::register_with::<Visual, i32>("InheritedUnasked", crate::StyledPropertyOptions::new(0).inherits(true));
    let (above, below) = (Visual::new(), Visual::new());
    above.set_value(inherited, 7);
    below.set_inheritance_parent(above.clone().upcast::<FerroObject>());
    assert_eq!(below.get_value(inherited), 7);
    assert!(LOOKS.replace(0) > 0, "who hears the inherited value is looked up");
    let height = Marks::of(Layoutable::height_property().as_property().id());
    let _listener = element.property_changed_for(Layoutable::height_property().as_property().id(), |_| {});
    assert_eq!((TOLD.get(), watched_by((*element).upcast())), (height, height));
    assert_eq!(ASKED.get(), 0);

    let brush = SolidColorBrush::new();
    let object: &FerroObject = (*brush).upcast();
    object.set_record_number(2);
    let opacity = Marks::of(Brush::opacity_property().as_property().id());
    let _listener = object.property_changed_for(Brush::opacity_property().as_property().id(), |_| {});
    assert_eq!((TOLD.get(), watched_by(object)), (opacity, opacity), "nobody paints with it");
    let _use = Upcast::<Brush>::upcast(&*brush).invalidated(|| {});
    assert_eq!((TOLD.get(), watched_by(object)), (Marks::ALL, Marks::ALL));
    let _other = object.property_changed_for(Brush::opacity_property().as_property().id(), |_| {});
    assert_eq!(TOLD.get(), Marks::ALL, "one more listener takes no mark away");
    assert!(ASKED.get() > 0);
}

/// A part of a template goes the way another element found like any other, and what the template gives it stays.
#[test]
fn a_part_of_a_template_goes_a_known_way() {
    let hears_on = |_: u64, _: &'static FerroProperty| Hears::No;
    set_hooks(Box::leak(Box::new(Hooks { watch: |_, _| {}, look: || {}, is_own: |_| false, hears: |_, _| false, hearer: |_| Some((1, Marks::default())), hears_on, hears_inherited: |_, _| true, asks_inherited: |_, _| true, assets: |_, _| None, keys: |_, _| {} })));
    let root = TestRoot::new();
    // The second rule is for a property the template gives as well, and is stronger as it asks for a class.
    for (class, width, opacity) in [("a", None, 0.5), ("b", Some(40.0), 0.25)] {
        let style = Style::with_selector(Selectors::class(Some(Selectors::of_type_info(None, Class1::TYPE)), class));
        style.add_setter(Setter::new(Visual::opacity_property(), opacity));
        if let Some(width) = width {
            style.add_setter(Setter::new(Layoutable::min_width_property(), width));
        }
        root.styles().add(&style);
    }
    let parts: [Ref<Class1>; 3] = std::array::from_fn(|_| Class1::new());
    crate::property_store::take_turns();
    let mut turns = [0; 3];
    for (part, turns) in parts.iter().zip(&mut turns) {
        part.set_template_value(Layoutable::min_width_property(), 7.0);
        part.set_template_value(Layoutable::min_height_property(), 8.0);
        set_child(&root, part);
        part.apply_styling();
        let now = |part: &Class1| (part.min_width(), part.min_height(), part.opacity());
        for _ in 0..2 {
            for (class, is_on, expected) in [("a", true, (7.0, 8.0, 0.5)), ("a", false, (7.0, 8.0, 1.0)), ("b", true, (40.0, 8.0, 0.25)), ("b", false, (7.0, 8.0, 1.0))] {
                part.classes().set(class, is_on);
                assert_eq!(now(part), expected, "{class}: {is_on}");
            }
        }
        *turns = crate::property_store::take_turns();
    }
    assert!(turns[1] > 0 && turns[2] > 0, "{turns:?} times the way was known");
}

#[test]
fn a_transition_is_asked_for_the_property_that_changes() {
    let element = element();
    let questions = count_questions();
    element.set_min_width(1.0);
    assert_eq!(questions(), 1);
    element.enable_transitions();
    let animated: &Animatable = (*element).upcast();
    animated.set_transitions(Some(Transitions::from_items([opacity_transition()])));
    let starts = |property: &FerroProperty| starts_transition(&element, property);
    assert!(starts(Visual::opacity_property().as_property()) && !starts(Layoutable::min_width_property().as_property()));
    questions();
    element.set_min_width(2.0);
    assert_eq!(questions(), 1, "the change is settled, and the transition is for another property");
    animated.set_transitions(None);
    assert!(!starts(Visual::opacity_property().as_property()));
}

crate::ferro_thread_local! {
    /// What the classes below and those who listen were told: who, the property, the value then, and whether the measure was valid.
    static LAYERS_TOLD: RefCell<Vec<(&'static str, &'static str, String, bool)>> = const { RefCell::new(Vec::new()) };
}

fn note(who: &'static str, element: &Layoutable, property: &'static FerroProperty) {
    let object: &FerroObject = element.upcast();
    let value = object.get_value_untyped(property);
    let value = value.downcast_ref::<f64>().map(|value| format!("{value:?}")).or_else(|| value.downcast_ref::<bool>().map(bool::to_string)).unwrap();
    LAYERS_TOLD.with(|told| told.borrow_mut().push((who, property.name(), value, element.is_measure_valid())));
}

/// A class that reacts to the minimum of the width before its base class does, and to an inherited property.
#[repr(C)]
struct Lowest {
    base: Layoutable,
}
ferro_class!(Lowest: Layoutable);
ferro_impl_classes!(Lowest: StyledElementImpl, VisualImpl, crate::layout::LayoutableImpl);

crate::ferro_overrides! { impl FerroObjectImpl for Lowest {
    inherited_reactions: crate::InheritedReactions::to(|property| matches!(property.name(), "MinWidth" | "UseLayoutRounding").into()).for_every_property();

    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        if matches!(change.property().name(), "MinWidth" | "UseLayoutRounding") {
            note("lowest", this, change.property());
        }
        Self::parent_on_property_changed(this, change);
    }
} }

/// One in between, which reacts to nothing it hears here.
#[repr(C)]
struct Passing {
    base: Lowest,
}
ferro_class!(Passing: Lowest);
ferro_impl_classes!(Passing: StyledElementImpl, VisualImpl, crate::layout::LayoutableImpl);

crate::ferro_overrides! { impl FerroObjectImpl for Passing {
    inherited_reactions: crate::InheritedReactions::to(|property| (property.name() == "Clip").into()).for_every_property();

    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        assert_ne!(change.property().name(), "Clip");
    }
} }

/// One that reacts after its base classes, and gives the element another value then.
#[repr(C)]
struct Highest {
    base: Passing,
}
ferro_class!(Highest: Passing);
ferro_impl_classes!(Highest: StyledElementImpl, VisualImpl, crate::layout::LayoutableImpl);

crate::ferro_overrides! { impl FerroObjectImpl for Highest {
    inherited_reactions: crate::InheritedReactions::to(|property| {
        match property.name() {
            "MinWidth" | "Opacity" => crate::InheritedReaction::Always,
            "MinHeight" => crate::InheritedReaction::While(|object, _| object.downcast_ref::<Layoutable>().is_some_and(|element| element.min_width() > 3.0)),
            _ => crate::InheritedReaction::Never,
        }
    })
    .for_every_property();

    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        match change.property().name() {
            "MinWidth" => {
                note("highest", this, change.property());
                this.set_min_height(change.get_new_value::<f64>() + 1.0);
            }
            "MinHeight" if this.min_width() > 3.0 => note("highest", this, change.property()),
            "Opacity" => note("highest", this, change.property()),
            _ => {}
        }
    }
} }

/// Who is told a change, in which order and with which values, is the same whether every class of the object hears it or only those that react.
#[test]
fn a_change_is_told_to_the_classes_that_react_as_to_all_of_them() {
    let run = |hooks: Option<&'static Hooks>| {
        HOOKS.with(|slot| slot.set(hooks));
        let element = instantiate(Highest { base: Passing { base: Lowest { base: Layoutable::construct() } } });
        let child = instantiate(Lowest { base: Layoutable::construct() });
        let as_object: &FerroObject = (**element).upcast();
        let below: &FerroObject = (**child).upcast();
        below.set_inheritance_parent(Some(as_object.to_ref()));
        let mut hears = vec![Layoutable::min_height_property().as_property().changed().add_class_handler::<Highest>(|element, change| note("handler", element, change.property()))];
        let property = Layoutable::min_width_property().as_property();
        let listener = as_object.property_changed_for(property.id(), move |change| note("listener", change.sender().downcast_ref::<Layoutable>().unwrap(), change.property()));
        for step in 0..3 {
            let step = f64::from(step);
            element.measure(crate::Size::new(100.0, 100.0));
            element.set_min_width(2.0 * step + 1.0);
            element.measure(crate::Size::new(100.0, 100.0));
            element.set_max_width(100.0 + step);
            element.set_opacity(0.5 / (step + 1.0));
            element.set_use_layout_rounding(step == 1.0);
            element.clear_value(Layoutable::min_width_property());
        }
        drop((listener, hears.pop()));
        HOOKS.with(|slot| slot.set(None));
        LAYERS_TOLD.with(RefCell::take)
    };
    static HOOKED: Hooks = Hooks { watch: |_, _| {}, look: || {}, is_own: |_| false, hears: |_, _| false, hearer: |_| Some((1, Marks { low: 0, high: 0 })), hears_on: |_, _| Hears::No, hears_inherited: |_, _| false, asks_inherited: |_, _| false, assets: |_, _| None, keys: |_, _| {} };
    let all = run(None);
    assert!(["lowest", "highest", "handler", "listener"].iter().all(|who| all.iter().any(|told| told.0 == *who)), "{all:?}");
    assert_eq!(run(Some(&HOOKED)), all);
    let layers = |property: &'static FerroProperty| find_layers(Highest::TYPE, property, |_| false).map(|layers| layers.len());
    assert_eq!(layers(Layoutable::min_width_property().as_property()), Some(2));
    assert_eq!(layers(Visual::opacity_property().as_property()), Some(1));
    assert_eq!(layers(Layoutable::max_width_property().as_property()), Some(0));
    // A class that hears a change before the handlers are called has them all called.
    assert_eq!(layers(Animatable::transitions_property().as_property()), None);
}

/// A class of a binding, which hears a change after its base classes, and tells those who listen to it in the binding.
#[repr(C)]
struct Listened {
    base: Layoutable,
}
ferro_class!(Listened: Layoutable);
ferro_impl_classes!(Listened: StyledElementImpl, VisualImpl, crate::layout::LayoutableImpl);

crate::ferro_overrides! { impl FerroObjectImpl for Listened {
    fn on_property_changed_core(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed_core(this, change);
        if change.property().name() == "MinWidth" {
            note("class", this, change.property());
            after_handlers(|object, change| note("binding", object.downcast_ref::<Layoutable>().unwrap(), change.property()));
        }
    }
} }

/// Who listens in the binding is told after the handlers of the property and before those who listen to the object, also where a handler gives the property
/// another value: that change is over for all of them then.
#[test]
fn who_listens_in_the_binding_finds_done_what_the_handlers_do() {
    set_hooks(&Hooks { watch: |_, _| {}, look: || {}, is_own: |_| false, hears: |_, _| true, hearer: |_| None, hears_on: |_, _| Hears::Yes, hears_inherited: |_, _| true, asks_inherited: |_, _| true, assets: |_, _| None, keys: |_, _| {} });
    let property = Layoutable::min_width_property().as_property();
    let element = instantiate(Listened { base: Layoutable::construct() });
    let handler = property.changed().add_class_handler::<Listened>(|element, change| {
        note("handler", element, change.property());
        if element.min_width() == 3.0 {
            element.set_min_width(4.0);
        }
    });
    let object: &FerroObject = (**element).upcast();
    let listener = object.property_changed_for(property.id(), move |change| note("listener", change.sender().downcast_ref::<Layoutable>().unwrap(), change.property()));
    let told = || LAYERS_TOLD.with(RefCell::take).iter().map(|told| format!("{} {}", told.0, told.2)).collect::<Vec<_>>();
    element.set_min_width(2.0);
    assert_eq!(told(), ["class 2.0", "handler 2.0", "binding 2.0", "listener 2.0"]);
    element.set_min_width(3.0);
    assert_eq!(told(), ["class 3.0", "handler 3.0", "class 4.0", "handler 4.0", "binding 4.0", "listener 4.0", "binding 4.0", "listener 4.0"]);
    drop((handler, listener));
}

/// The change is told at once, and the binding is asked for it and hears it where the value is an effective one as it does in a slot.
#[test]
fn the_binding_hears_a_change_wherever_the_value_is() {
    crate::ferro_thread_local! { static ASKED: Cell<u32> = const { Cell::new(0) }; }
    // The class is one of the binding, as every one that hears something in it is: then nothing but the answer decides who is told.
    set_hooks(&Hooks { watch: |_, _| {}, look: || {}, is_own: |class| std::ptr::eq(class, Listened::TYPE), hears: |_, _| { ASKED.set(ASKED.get() + 1); true }, hearer: |_| None, hears_on: |_, _| Hears::Yes, hears_inherited: |_, _| true, asks_inherited: |_, _| true, assets: |_, _| None, keys: |_, _| {} });
    let property = Layoutable::min_width_property();
    for is_effective in [false, true] {
        let element = instantiate(Listened { base: Layoutable::construct() });
        element.set_min_width(1.0);
        if is_effective {
            // A local value over one of a style is an effective value.
            element.set_value_with_priority(property, 100.0, BindingPriority::Style);
        }
        let object: &FerroObject = (**element).upcast();
        assert_eq!(object.values().get_effective_value(property.as_property()).is_some(), is_effective);
        LAYERS_TOLD.with(RefCell::take);
        ASKED.set(0);
        let before = crate::property_store::TOLD_WITH_WHAT_FOLLOWS.get();
        element.set_min_width(2.0);
        assert_eq!(crate::property_store::TOLD_WITH_WHAT_FOLLOWS.get(), before);
        assert_ne!(ASKED.get(), 0, "the binding is asked whether it hears it");
        let told: Vec<_> = LAYERS_TOLD.with(RefCell::take).iter().map(|told| format!("{} {}", told.0, told.2)).collect();
        assert_eq!(told, ["class 2.0", "binding 2.0"], "effective {is_effective}");
    }
}

/// A change that a handler passes on to another object is told to all classes of that one.
#[test]
fn a_change_that_is_passed_on_goes_to_every_class() {
    let _ = count_questions();
    let element = instantiate(Highest { base: Passing { base: Lowest { base: Layoutable::construct() } } });
    let other = instantiate(Lowest { base: Layoutable::construct() });
    let to: &FerroObject = (**other).upcast();
    let property = Layoutable::min_width_property().as_property();
    let (old, new): (f64, f64) = (0.0, 1.0);
    let change = FerroPropertyChangedEventArgs::new((**element).upcast(), property, Some(&old), &new, BindingPriority::LocalValue, true);
    let handlers = find_layers(Highest::TYPE, property, |_| false).unwrap();
    let before: fn(&FerroObject, &FerroPropertyChangedEventArgs<'_>) = |object, change| {
        object.downcast_ref::<Layoutable>().unwrap();
        change.next_layer(object);
    };
    change.tell_layers((**element).upcast(), &[before, handlers[1]]);
    assert_eq!(LAYERS_TOLD.with(RefCell::take).iter().map(|told| told.0).collect::<Vec<_>>(), ["lowest"]);
    to.on_property_changed(&change);
    assert_eq!(LAYERS_TOLD.with(RefCell::take).len(), 1);
    assert!(!change.next_layer(to), "nothing is left of the layers");
}

#[test]
fn a_handler_while_a_change_is_settled_finds_the_value() {
    // What asks for the measure of an element while its change is settled reads the new value.
    crate::ferro_thread_local! { static SEEN: RefCell<Vec<f64>> = const { RefCell::new(Vec::new()) }; }
    set_hooks(&Hooks {
        watch: |_, _| {},
        look: || {},
        is_own: |_| false,
        hears: |object, _| {
            let element = object.downcast_ref::<Layoutable>().unwrap();
            SEEN.with(|seen| seen.borrow_mut().push(element.max_width()));
            false
        },
        hearer: |_| None, hears_on: |_, _| Hears::Yes, hears_inherited: |_, _| true, asks_inherited: |_, _| true, assets: |_, _| None, keys: |_, _| {},
    });
    let element = element();
    element.set_max_width(7.0);
    element.set_max_width(7.0);
    element.set_max_width(9.0);
    element.clear_value(Layoutable::max_width_property());
    assert_eq!(SEEN.with(RefCell::take), [7.0, 9.0, f64::INFINITY]);
}

#[test]
fn marks_of_several_properties_miss_none() {
    let mut chance = 7_u64;
    let mut next = || {
        chance = chance.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(1);
        (chance >> 40) as u32 % 5000
    };
    for count in 0..40 {
        let ids: Vec<u32> = (0..count).map(|_| next()).collect();
        let marks = ids.iter().fold(Marks::default(), |all, id| all.and(Marks::of(*id)));
        assert!(ids.iter().all(|id| marks.have(*id)), "one that hears is never left out");
        assert_eq!(marks.and(Marks::default()), marks);
        assert_eq!(marks.and(Marks::ALL), Marks::ALL);
        if count == 0 {
            assert!((0..5000).all(|id| !marks.have(id)));
        }
    }
}

/// The value `construct_in` writes where the object stays is that of `construct`.
#[test]
fn an_element_made_where_it_stays_is_one_that_was_moved_there() {
    fn seen(element: &InputElement) -> (bool, bool, bool, bool, bool, bool, crate::Rect, crate::Size, usize) {
        (
            element.is_effectively_enabled(),
            element.is_focused(),
            element.is_effectively_visible(),
            element.is_initialized(),
            element.is_measure_valid(),
            element.is_arrange_valid(),
            element.bounds(),
            element.desired_size(),
            element.classes().count(),
        )
    }
    let there = instantiate!(InputElement::construct());
    let moved = crate::instantiate(InputElement::construct());
    assert_eq!(seen(&there), seen(&moved));
    // Transitions wait for the tree in both, and a value has its effects.
    for element in [&there, &moved] {
        assert_eq!(watched_by(element), Marks::default());
        element.set_width(7.0);
        element.measure(crate::Size::new(100.0, 100.0));
        assert_eq!(element.desired_size().width, 7.0);
    }
}

/// An element as a binding reads it: by its address and the places alone.
#[derive(Clone, Copy, PartialEq, Debug)]
struct InPlace(*const u8);

impl InPlace {
    const AT: TreePlaces = TreePlaces::ALL;

    fn of(element: &InputElement) -> Self {
        Self(std::ptr::from_ref(element).cast())
    }

    fn word(self, place: u32) -> usize {
        // SAFETY: the element is alive, and has a word at the place.
        unsafe { self.0.add(place as usize).cast::<usize>().read() }
    }

    fn flag(self, place: u32) -> bool {
        // SAFETY: the element is alive, and has a flag at the place.
        unsafe { self.0.add(place as usize).read() != 0 }
    }

    fn above(self, place: u32) -> Option<Self> {
        let counts = self.word(place);
        // SAFETY: a weak reference keeps the counts.
        let is_there = counts != 0 && unsafe { *(counts as *const usize) } != 0;
        is_there.then(|| Self((counts + Self::AT.object as usize) as *const u8))
    }

    fn view(self, place: u32) -> Option<&'static crate::collections::ListView> {
        let list = self.word(place);
        // SAFETY: the element is alive, and has its list as long.
        (list != 0).then(|| unsafe { &*((list + Self::AT.object as usize) as *const crate::collections::ListView) })
    }

    fn below(self, place: u32) -> Vec<Self> {
        let Some(view) = self.view(place) else { return Vec::new() };
        let first = view.items.get() as usize;
        // SAFETY: the list has `count` references from `first` on.
        (0..view.count.get()).map(|i| Self(unsafe { *((first + (i * Self::AT.child) as usize) as *const usize) + Self::AT.object as usize } as *const u8)).collect()
    }
}

/// What a binding reads in place is what the elements say, after every step of a random history: elements come, go, move and change their
/// parent, lists change at once or without a word, and parents end while their children live.
#[test]
fn the_trees_are_read_where_they_are() {
    let mut chance = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = move |below: usize| {
        chance = chance.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
        (chance >> 33) as usize % below.max(1)
    };
    let mut all: Vec<Ref<InputElement>> = (0..24).map(|_| InputElement::new()).collect();
    // In one of the two trees: an element that left the visual tree is still below its logical parent.
    fn is_above(one: &Ref<InputElement>, other: &crate::StyledElement) -> bool {
        let visual = other.downcast_ref::<Visual>().and_then(Visual::visual_parent).map(|above| above.upcast::<crate::StyledElement>());
        std::ptr::addr_eq(other, &**one) || visual.into_iter().chain(other.parent()).any(|above| is_above(one, &above))
    }
    for step in 0..6000 {
        let (parent, child) = (all[next(all.len())].clone(), all[next(all.len())].clone());
        let list = parent.visual_children();
        let version = list.view().version.get();
        let before = list.snapshot();
        match next(12) {
            0..=4 if !is_above(&child, &parent) => {
                if let Some(old) = child.visual_parent() {
                    old.visual_children().remove(&child.clone().upcast());
                }
                if let Some(old) = child.parent() {
                    old.logical_children().remove(&child.clone().upcast());
                }
                list.insert(next(list.count() + 1), child.clone().upcast());
                parent.logical_children().add(child.clone().upcast());
            }
            5 if !list.is_empty() => list.remove_at(next(list.count())),
            6 if list.count() > 1 => list.move_item(next(list.count()), next(list.count())),
            7 if list.count() > 1 => {
                let order: Vec<usize> = (0..list.count()).rev().collect();
                list.reorder_without_notify(&order);
            }
            8 if next(6) == 0 => list.clear(),
            9 => list.set_capacity(list.count() + next(9)),
            10 => child.set_templated_parent((next(2) == 0).then(|| parent.clone().upcast::<FerroObject>())),
            11 => {
                // An element ends: those below it are in no tree, and what they have above them is gone.
                let place = next(all.len());
                all[place] = InputElement::new();
            }
            _ => child.set_is_enabled(!child.is_enabled()),
        }
        assert!(*before == *list.snapshot() || list.view().version.get() != version, "step {step}");
        for element in &all {
            let (at, is) = (InPlace::of(element), InPlace::AT);
            let same = |one: Option<InPlace>, other: Option<*const u8>| assert_eq!(one.map(|one| one.0), other, "step {step}");
            same(at.above(is.visual_parent), element.visual_parent().map(|above| std::ptr::from_ref(&*above).cast()));
            same(at.above(is.parent), element.parent().map(|above| std::ptr::from_ref(&*above).cast()));
            same(at.above(is.templated_parent), element.templated_parent().map(|above| std::ptr::from_ref(&*above).cast()));
            let visuals: Vec<InPlace> = element.visual_children_snapshot().map_or(Vec::new(), |all| all.iter().map(|one| InPlace(std::ptr::from_ref(&**one).cast())).collect());
            let logicals: Vec<InPlace> = element.logical_children_snapshot().map_or(Vec::new(), |all| all.iter().map(|one| InPlace(std::ptr::from_ref(&**one).cast())).collect());
            assert_eq!((at.below(is.visual_children), at.below(is.logical_children)), (visuals, logicals), "step {step}");
            assert_eq!(
                (at.flag(is.is_effectively_visible), at.flag(is.is_effectively_enabled), at.flag(is.has_mirror_transform), at.flag(is.is_initialized)),
                (element.is_effectively_visible(), element.is_effectively_enabled(), element.has_mirror_transform(), element.is_initialized())
            );
            assert_eq!((at.word(is.logical_root) != 0, at.word(is.presentation_source) != 0), (element.is_attached_to_logical_tree(), element.is_attached_to_visual_tree()));
            // SAFETY: the element is alive, and has its number at the place.
            assert_eq!(unsafe { at.0.add(is.number as usize).cast::<u32>().read() }, element.record_number());
        }
    }
}

/// A cell with an object starts with the address of the counts of the object, as a weak reference does, and with 0 where there is none: a binding finds
/// the object of a `ferro_cells!` there.
#[test]
fn a_cell_with_an_object_starts_with_its_address() {
    let (cell, element) = (crate::utilities::OptionCell::<Ref<InputElement>>::new(), InputElement::new());
    // SAFETY: the cell is alive, and two words long.
    let first = || unsafe { std::ptr::from_ref(&cell).cast::<usize>().read_volatile() };
    assert_eq!(first(), 0);
    cell.set(Some(element.clone()));
    assert_eq!(first() + TreePlaces::ALL.object as usize, std::ptr::from_ref(&*element) as usize);
    cell.set(None);
    assert_eq!(first(), 0);
}

/// The places of a class are found by the name of the member, one in a box with both of its places.
#[test]
fn a_cell_is_found_by_its_member() {
    struct Boxed {
        _other: u64,
        is_on: Cell<bool>,
    }
    struct Holder {
        _other: u64,
        size: Cell<crate::Size>,
        state: Box<Boxed>,
    }
    impl Holder {
        fn size(&self) -> crate::Size {
            self.size.get()
        }
        fn is_on(&self) -> bool {
            self.state.is_on.get()
        }
    }
    crate::ferro_cells!(Holder { size } state: Boxed { is_on });
    let holder = Holder { _other: 1, size: Cell::new(crate::Size::new(3.0, 4.0)), state: Box::new(Boxed { _other: 2, is_on: Cell::new(true) }) };
    let (size, is_on) = (CellPlace::of(Holder::CELLS, "size"), CellPlace::of(Holder::CELLS, "is_on"));
    let at = std::ptr::from_ref(&holder).cast::<u8>();
    // SAFETY: the object is alive, and has the cells at their places.
    let read = unsafe {
        let boxed = at.add(is_on.place as usize).cast::<*const u8>().read();
        (at.add(size.place as usize).cast::<crate::Size>().read(), boxed.add(is_on.inner as usize).cast::<bool>().read())
    };
    assert_eq!((read, size.inner), ((holder.size(), holder.is_on()), 0));
}

/// Who goes through a list finds every change of it by the version, and no change of where the items are.
#[test]
fn a_list_that_changed_has_another_version() {
    let list = crate::collections::FerroList::from_items([1, 2, 3]);
    let changed = |change: &dyn Fn()| {
        let before = list.view().version.get();
        change();
        // SAFETY: the list has `count` items from `items` on.
        let shown = unsafe { std::slice::from_raw_parts(list.view().items.get().cast::<i32>(), list.view().count.get() as usize) };
        assert_eq!(shown, list.snapshot().as_slice());
        list.view().version.get() != before
    };
    assert!(changed(&|| list.add(4)) && changed(&|| list.move_item(0, 2)) && changed(&|| list.set(1, 9)) && changed(&|| list.remove_at(0)));
    assert!(changed(&|| { list.reorder_without_notify(&[2, 0, 1]); }) && changed(&|| list.add_range(0..20)) && changed(&|| { list.replace_all([5, 6]); }));
    assert!(!changed(&|| list.set_capacity(100)) && !changed(&|| { list.replace_all([5, 6]); }) && !changed(&|| list.set(0, 5)));
    // A change that is refused, while somebody has the list as it was: the items are in another place, and nothing changed.
    let kept = list.snapshot();
    assert!(!changed(&|| assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| list.insert(7, 1))).is_err())));
    drop(kept);
    assert!(changed(&|| list.clear()) && !changed(&|| list.clear()));
}

#[test]
fn a_class_knows_the_size_of_its_virtual_table() {
    assert_eq!(Layoutable::TYPE.table_size(), Some(std::mem::size_of::<<Layoutable as crate::ObjectType>::VTable>()));
    // A table starts with the one of the class above.
    let mut class = InputElement::TYPE;
    while let Some(above) = class.base_type() {
        assert!(class.table_size() >= above.table_size() && above.table_size().is_some(), "{}", class.name());
        class = above;
    }
    // One made at run time has the table of the class it derives from.
    assert_eq!(crate::TypeInfo::new("Made", Some(Layoutable::TYPE)).table_size(), None);
}

/// The binding has a reference to what is above an element until it is told: once for the first change of either tree after it said so, before anybody else
/// hears of it, and not for a change that leaves what is there.
#[test]
fn the_binding_hears_first_that_another_element_is_above() {
    crate::ferro_thread_local! {
        static HEARD: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
    }
    fn heard() -> Vec<&'static str> {
        HEARD.with(|heard| std::mem::take(&mut *heard.borrow_mut()))
    }
    set_moved(|element| {
        let what = if element.parent().is_some() { "below" } else { "alone" };
        HEARD.with(|heard| heard.borrow_mut().push(what));
    });
    let (one, other, child) = (TestRoot::new(), TestRoot::new(), Class1::new());
    let element: &StyledElement = (*child).upcast();
    // SAFETY: the element has the byte.
    let marks = unsafe { &*std::ptr::from_ref(element).byte_add(TreePlaces::ALL.tree_marks as usize).cast::<Cell<u8>>() };
    let know = |_: &StyledElement| marks.set(marks.get() | TreePlaces::ABOVE_KNOWN);
    let is_known = |_: &StyledElement| marks.get() & TreePlaces::ABOVE_KNOWN != 0;
    let object: &FerroObject = element.upcast();
    let _parent = object.property_changed(|change| {
        if change.property().id() == StyledElement::parent_property().id() {
            HEARD.with(|heard| heard.borrow_mut().push("told"));
        }
    });
    set_child(&one, &child);
    assert_eq!(heard(), ["told"], "the binding had nothing of it");
    know(element);
    remove_child(&one, &child);
    assert_eq!(heard(), ["alone", "told"], "both trees changed, and the binding was told once");
    know(element);
    set_child(&other, &child);
    assert_eq!((heard(), is_known(element)), (vec!["below", "told"], false));
    // The visual tree alone: its change is told too, and one that leaves what is there is none.
    let visual: Ref<Visual> = child.clone().upcast();
    let above: Ref<Visual> = other.clone().upcast();
    know(element);
    above.visual_children().move_item(0, 0);
    assert!(heard().is_empty() && is_known(element));
    above.visual_children().remove(&visual);
    assert_eq!((heard(), is_known(element)), (vec!["below"], false));
    above.visual_children().add(visual);
    assert!(heard().is_empty());
}
