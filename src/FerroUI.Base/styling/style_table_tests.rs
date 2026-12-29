//! A control theme whose styles are data beside the same theme of objects: they give every element the same rules, whatever part of the steps of the
//! styles an element looked at (`engine::table::First`).

use super::*;
use crate::layout::Layoutable;
use crate::property_store::FrameType;
use crate::styling::engine::table::{rules_as_text, WALKED};
use crate::styling::test_support::*;
use crate::styling::Selectors;
use crate::{ObjectType, TypeInfo};

/// The setters of the style with this number.
struct Numbered(usize);

impl StyleData for Numbered {
    fn setters(&'static self, add: &mut dyn FnMut(Option<Rc<Setter>>)) {
        setters(self.0).into_iter().for_each(|setter| add(Some(setter)));
    }

    fn selector(&self, steps: &'static [SelectorStep]) -> Option<Selector> {
        BUILT.set(BUILT.get() + 1);
        selector(steps)
    }
}

fn setters(number: usize) -> Vec<Rc<Setter>> {
    let mut setters = vec![Setter::new(Class1::foo_property(), format!("{number}"))];
    if number.is_multiple_of(3) {
        setters.push(Setter::new(Class1::double_property(), number as f64));
    }
    setters
}

fn selector(steps: &[SelectorStep]) -> Option<Selector> {
    steps.iter().fold(None, |before, step| {
        Some(match *step {
            SelectorStep::Nesting => Selectors::nesting(before),
            SelectorStep::Class(name) => Selectors::class(before, name),
            SelectorStep::Name(name) => Selectors::name(before, name),
            SelectorStep::Template => Selectors::template(before),
            SelectorStep::Child => Selectors::child(before),
            SelectorStep::Descendant => Selectors::descendant(before),
            SelectorStep::OfType(identity) => Selectors::of_type_identity(before, identity),
            SelectorStep::Is(identity) => Selectors::is_type_identity(before, identity),
            SelectorStep::NthChild(step, offset) => Selectors::nth_child(before, step, offset),
            SelectorStep::NthLastChild(step, offset) => Selectors::nth_last_child(before, step, offset),
            SelectorStep::PropertyEquals { property, value } => Selectors::property_equals_untyped(before, property(), value()),
            SelectorStep::Not { argument } => Selectors::not(before, selector(argument).expect("an argument")),
            SelectorStep::Or { alternatives } => Selectors::or(alternatives.iter().filter_map(|steps| selector(steps))),
        })
    })
}

type Steps = &'static [SelectorStep];

/// A theme of the rows, each with its steps and the number of the one it is nested in, as data and as objects.
fn themes(target: &'static TypeInfo, rows: &[(Steps, u32)]) -> [Ref<ControlTheme>; 2] {
    let (table, objects) = (ControlTheme::with_target_type(target), ControlTheme::with_target_type(target));
    let data = |number| Box::leak(Box::new(Numbered(number)));
    let styles = StyleTable::new(&table, data(0), true);
    setters(0).into_iter().for_each(|setter| objects.setters().add(setter));
    let mut made: Vec<Ref<StyleBase>> = vec![objects.clone().upcast()];
    for (at, (steps, parent)) in rows.iter().enumerate() {
        assert_eq!(styles.nest(StyleRow { data: data(at + 1), steps, parent: *parent, has_setters: true }) as usize, at + 1);
        let style = Style::with_setters(selector(steps).expect("a selector"), setters(at + 1));
        made[*parent as usize].children().add(style.clone());
        made.push(style.upcast());
    }
    [table, objects]
}

fn identity<T: ObjectType>() -> &'static TypeIdentity {
    T::IDENTITY
}

/// The selectors that themes have, and others: chosen by chance, with the parts that an element is.
struct Chance(u64);

impl Chance {
    fn below(&mut self, count: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize % count
    }

    fn class(&mut self) -> SelectorStep {
        SelectorStep::Class(["a", "b", ":over"][self.below(3)])
    }

    fn type_(&mut self) -> SelectorStep {
        let identity = [identity::<Class1>(), identity::<Class2>(), identity::<Class3>(), identity::<StyledAsClass1>()][self.below(4)];
        if self.below(3) == 0 { SelectorStep::Is(identity) } else { SelectorStep::OfType(identity) }
    }

    /// A type with a name or classes, or without.
    fn part(&mut self, to: &mut Vec<SelectorStep>) {
        to.push(self.type_());
        if self.below(3) > 0 {
            to.push(SelectorStep::Name(["one", "two", "three"][self.below(3)]));
        }
        if self.below(4) == 0 {
            to.push(self.class());
        }
    }

    fn steps(&mut self) -> Steps {
        if self.below(8) == 0 {
            let alternatives: Vec<Steps> = (0..2 + self.below(2)).map(|_| self.chain()).collect();
            return Box::leak(Box::new([SelectorStep::Or { alternatives: Box::leak(alternatives.into()) }]));
        }
        self.chain()
    }

    fn chain(&mut self) -> Steps {
        let mut steps = vec![SelectorStep::Nesting];
        (0..self.below(3)).for_each(|_| steps.push(self.class()));
        if self.below(6) == 0 {
            let mut argument = Vec::new();
            if self.below(2) == 0 { argument.push(self.class()) } else { self.part(&mut argument) }
            steps.push(SelectorStep::Not { argument: Box::leak(argument.into()) });
        }
        if self.below(10) == 0 {
            steps.push(SelectorStep::PropertyEquals { property: || Layoutable::min_width_property().as_property(), value: || Rc::new(1.0) });
        }
        if self.below(3) > 0 {
            steps.push(SelectorStep::Template);
            self.part(&mut steps);
            if self.below(8) == 0 {
                steps.push([SelectorStep::Child, SelectorStep::Descendant][self.below(2)]);
                self.part(&mut steps);
            }
        }
        Box::leak(steps.into())
    }
}

type Element = Ref<StyledElement>;

/// Elements of every kind: of the class, of one derived from it, of one that is styled as it, of another; each alone, in the template of each, in the
/// template of a part of a template, and below a control without being of its template; with and without a name.
fn elements() -> Vec<Element> {
    let kinds: [fn() -> Element; 4] =
        [|| Class1::new().upcast(), || Class2::new().upcast(), || Class3::new().upcast(), || StyledAsClass1::new().upcast()];
    let names = [None, Some("one"), Some("two"), Some("nobody asks")];
    let mut all = Vec::new();
    let named = |make: fn() -> Element, name: Option<&str>| {
        let element = make();
        element.set_name(name.map(str::to_string));
        element
    };
    for make in kinds {
        for name in names {
            all.push(named(make, name));
            for control in kinds {
                let control = named(control, Some("one"));
                let part = named(make, name);
                part.set_templated_parent(&control);
                // A part of a part has the part as its control, and what a program puts below a control has none.
                let deeper = named(make, name);
                deeper.set_templated_parent(&part);
                let made_by_the_program = named(make, name);
                control.logical_children().add(made_by_the_program.clone());
                // A weak handle is all that a part has of its control.
                KEPT.with(|kept| kept.borrow_mut().push(control));
                all.extend([part, deeper, made_by_the_program]);
            }
        }
    }
    all
}

crate::ferro_thread_local! {
    static KEPT: std::cell::RefCell<Vec<Element>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[test]
fn styles_that_are_data_give_every_element_what_objects_give() {
    let elements = elements();
    let mut rules = 0;
    for seed in 1..=400_u64 {
        let mut chance = Chance(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        // One in three is nested in one before it: the same selector at two depths.
        let rows: Vec<(Steps, u32)> = (0..12).map(|at| (chance.steps(), if chance.below(3) == 0 { chance.below(at + 1) as u32 } else { 0 })).collect();
        // The numbers follow the tree, as those of a document do.
        let rows = in_order_of_the_tree(&rows);
        let [table, objects] = themes([Class1::TYPE, Class2::TYPE][chance.below(2)], &rows);
        for (at, element) in elements.iter().enumerate() {
            for type_ in [FrameType::Theme, FrameType::TemplatedParentTheme] {
                let (of_table, of_objects) = (rules_as_text(&table, element, type_), rules_as_text(&objects, element, type_));
                assert_eq!(of_table, of_objects, "seed {seed}, element {at} ({}), {type_:?}", element.get_type().name());
                rules += of_table.len();
            }
        }
    }
    assert!(rules > 20_000, "{rules} rules were compared");
}

/// The rows with each style before those nested in it, and these before the next beside it.
fn in_order_of_the_tree(rows: &[(Steps, u32)]) -> Vec<(Steps, u32)> {
    fn add(rows: &[(Steps, u32)], of: u32, as_: u32, to: &mut Vec<(Steps, u32)>) {
        for (at, (steps, _)) in rows.iter().enumerate().filter(|(_, row)| row.1 == of) {
            to.push((*steps, as_));
            let number = to.len() as u32;
            add(rows, at as u32 + 1, number, to);
        }
    }
    let mut ordered = Vec::with_capacity(rows.len());
    add(rows, 0, 0, &mut ordered);
    ordered
}

#[test]
fn a_name_that_is_given_between_two_trees_is_the_one_that_counts() {
    // `^ /template/ Class3#one` and `^ /template/ Class3#two`.
    let part = |name| -> Steps {
        Box::leak(Box::new([SelectorStep::Nesting, SelectorStep::Template, SelectorStep::OfType(identity::<Class3>()), SelectorStep::Name(name)]))
    };
    let foo = Class1::foo_property();
    let seen = [0, 1].map(|which| {
        let theme = themes(Class1::TYPE, &[(part("one"), 0), (part("two"), 0)])[which].clone();
        let (root, control, below) = (TestRoot::new(), Class1::new(), Class3::new());
        control.set_theme(Some(theme));
        below.set_templated_parent(&control);
        set_child(&control, &below);
        let mut seen = Vec::new();
        for name in ["one", "two", "three", "one"] {
            below.set_name(Some(name.to_string()));
            // A part keeps the rules of the theme of its control when it leaves a tree: they are asked for again.
            below.on_templated_parent_control_theme_changed();
            set_child(&root, &control);
            seen.push(below.get_value(foo));
            remove_child(&root, &control);
        }
        seen
    });
    assert_eq!(seen[0], ["1", "2", "foodefault", "1"]);
    assert_eq!(seen[0], seen[1]);
}

#[test]
fn an_element_walks_through_the_selectors_that_can_be_for_it() {
    let of = |type_, name| -> Steps { Box::leak(Box::new([SelectorStep::Nesting, SelectorStep::Class("a"), SelectorStep::Template, SelectorStep::OfType(type_), SelectorStep::Name(name)])) };
    let own: Steps = Box::leak(Box::new([SelectorStep::Nesting, SelectorStep::Class(":over")]));
    let mut rows = vec![(own, 0); 3];
    rows.extend((0..40).map(|_| (of(identity::<Class2>(), "one"), 0)));
    rows.extend((0..2).map(|_| (of(identity::<Class3>(), "one"), 0)));
    let [table, _] = themes(Class1::TYPE, &rows);
    let (control, part) = (Class1::new(), Class3::new());
    part.set_templated_parent(&control);
    let walked = |element: &StyledElement, type_| {
        WALKED.set(0);
        let _ = rules_as_text(&table, element, type_);
        WALKED.get()
    };
    assert_eq!(walked(&control, FrameType::Theme), 3);
    assert_eq!(walked(&part, FrameType::TemplatedParentTheme), 2);
}

crate::ferro_thread_local! {
    /// How many selectors were built of steps.
    static BUILT: Cell<u32> = const { Cell::new(0) };
}

/// What a control and a part of it tell and have while classes and the property that the styles ask for change, and while they leave and come back.
fn history(theme: &Ref<ControlTheme>, seed: u64) -> Vec<String> {
    let mut chance = Chance(seed);
    let (root, control) = (TestRoot::new(), Class1::new());
    let part: Ref<Class1> = if chance.below(2) == 0 { Class1::new() } else { Class2::new().upcast() };
    part.set_name(Some("one".to_string()));
    part.set_templated_parent(&control);
    set_child(&control, &part);
    control.set_theme(Some(theme.clone()));
    let told: Rc<RefCell<Vec<String>>> = Rc::default();
    for (who, element) in [("control", &control), ("part", &part)] {
        let told = told.clone();
        element.add_property_changed_handler(Rc::new(move |e| {
            let is_asked = [Class1::foo_property().id(), Class1::double_property().id()].contains(&e.property().id());
            if is_asked {
                told.borrow_mut().push(format!("{who} {} {:?}", e.property().name(), e.priority()));
            }
        }));
    }
    for _ in 0..40 {
        let of = [&control, &part][chance.below(2)];
        match chance.below(8) {
            0 if control.parent().is_some() => remove_child(&root, &control),
            0..=2 if control.parent().is_none() => set_child(&root, &control),
            3..=5 => of.set_value(Layoutable::min_width_property(), [0.0, 1.0, 2.0][chance.below(3)]),
            _ => {
                let SelectorStep::Class(class) = chance.class() else { unreachable!() };
                let is_there = chance.below(2) == 0;
                if class.starts_with(':') {
                    of.pseudo_classes().set(class, is_there);
                } else {
                    of.classes().set(class, is_there);
                }
            }
        }
        let values = [&control, &part].map(|element| format!("{:?} {}", element.foo(), element.double()));
        told.borrow_mut().push(values.join(", "));
    }
    told.take()
}

#[test]
fn a_property_that_a_style_asks_for_turns_the_rule_of_data_as_it_turns_that_of_an_object() {
    let (mut asked, mut told) = (0, 0);
    for seed in 1..=600_u64 {
        let mut chance = Chance(seed.wrapping_mul(0xD1B5_4A32_D192_ED03) | 1);
        let asks = |steps: &Steps| steps.iter().any(|step| matches!(step, SelectorStep::PropertyEquals { .. }));
        // Half of the styles ask for a property, some of them inside of others that do.
        let mut row = |wanted: bool| loop {
            let steps = chance.chain();
            if asks(&steps) == wanted {
                break steps;
            }
        };
        let rows: Vec<Steps> = (0..8).map(|at| row(at % 2 == 0)).collect();
        let rows: Vec<(Steps, u32)> = rows.into_iter().enumerate().map(|(at, steps)| (steps, if at % 3 == 2 { at as u32 } else { 0 })).collect();
        let [table, objects] = themes(Class1::TYPE, &rows);
        BUILT.set(0);
        let of_table = history(&table, seed);
        // A child or a descendant is looked for by the selector.
        let is_whole = |step: &SelectorStep| matches!(step, SelectorStep::Child | SelectorStep::Descendant);
        if !rows.iter().any(|(steps, _)| steps.iter().any(is_whole)) {
            assert_eq!(BUILT.get(), 0, "seed {seed}: a selector was built");
            asked += 1;
        }
        assert_eq!(of_table, history(&objects, seed), "seed {seed}");
        told += of_table.len();
    }
    assert!(asked > 100 && told > 25_000, "{asked} themes needed no selector, {told} lines were compared");
}
