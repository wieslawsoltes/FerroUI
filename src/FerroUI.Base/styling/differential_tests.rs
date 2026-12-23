//! The two engines beside each other: the same trees, styles and histories, chosen by chance, at the engine that shares
//! states and at the one with a frame for each style. Everything that can be seen is compared: the changes that are
//! told, with their old and new value and priority, in their order, what a handler reads while they are told, and after
//! each step the value, priority and base value of every property.
//!
//! And the two forms of what a template gives an element (`property_store::template_part`): the same histories with the
//! values and bindings of a template given as such and as entries of the element, at the engine that shares states.
//!
//! And the two ways to the resources of setters (`engine::found`, with a language binding): each element looks up its own,
//! and elements that find the same share them. A change of resources or of a theme variant is told in the order in which
//! the setters first gave the element a value, whatever its classes and its own values did since.
//!
//! `FERROUI_STYLE_SEEDS=<first>..<last>` runs other seeds, as many as there is time for; `FERROUI_STYLE_SEED=<seed>`
//! prints the log of one (`FERROUI_STYLE_TEMPLATES=entries` or `list`: with templates, `FERROUI_STYLE_RESOURCES=element` or
//! `shared`: with resources).

use super::test_support::*;
use super::*;
use crate::reactive::{IObserver, LightweightSubject};
use crate::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

crate::ferro_property!(fn inherited() -> AttachedProperty<i32> {
    FerroProperty::register_attached_with::<Class1, StyledElement, _>("DiffInherited", StyledPropertyOptions::new(1).inherits(true))
});
crate::ferro_property!(fn coerced() -> AttachedProperty<i32> {
    FerroProperty::register_attached_with::<Class1, StyledElement, _>(
        "DiffCoerced",
        StyledPropertyOptions::new(2).coerce(|_, value| if value > 50 { 50 } else { value }),
    )
});
crate::ferro_property!(fn plain() -> AttachedProperty<i32> {
    FerroProperty::register_attached::<Class1, StyledElement, _>("DiffPlain", 3)
});
crate::ferro_property!(fn other() -> AttachedProperty<i32> {
    FerroProperty::register_attached::<Class1, StyledElement, _>("DiffOther", 4)
});
crate::ferro_property!(fn large() -> AttachedProperty<Thickness> {
    FerroProperty::register_attached::<Class1, StyledElement, _>("DiffLarge", Thickness::uniform(5.0))
});

crate::ferro_property!(fn anything() -> AttachedProperty<Option<BoxedValue>> {
    FerroProperty::register_attached::<Class1, StyledElement, _>("DiffAnything", None)
});

const PROPERTIES: usize = 5;
/// The property that templates alone give, after those of the styles.
const ANYTHING: usize = 5;

struct Chance(u64);

impl Chance {
    fn below(&mut self, count: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize % count
    }

    /// Once in `count` times.
    fn one_in(&mut self, count: usize) -> bool {
        self.below(count) == 0
    }
}

struct Built(i32);

impl ITemplate for Built {
    fn build(&self) -> BoxedValue {
        Rc::new(self.0)
    }
}

fn int_property(index: usize) -> &'static StyledProperty<i32> {
    match index {
        0 => plain(),
        1 => other(),
        2 => inherited(),
        _ => coerced(),
    }
}

fn class(index: usize) -> &'static str {
    ["a", "b", "c", ":p", ":q", ":r"][index]
}

struct World {
    chance: RefCell<Chance>,
    log: RefCell<Vec<String>>,
    elements: RefCell<Vec<Ref<StyledElement>>>,
    subjects: Vec<LightweightSubject<BoxedValue>>,
    themes: Vec<Ref<ControlTheme>>,
    styles: RefCell<Vec<Ref<Style>>>,
    /// What handlers do: at an element, when a property changes, a class goes on or off or a value is written.
    reactions: Vec<(usize, usize, usize, usize)>,
    depth: Cell<usize>,
    steps: Cell<usize>,
    /// So many changes were told in the step.
    told: Cell<usize>,
    templates: Templates,
    resources: Resources,
}

/// Whether setters look up resources, and who does.
#[derive(Clone, Copy, PartialEq)]
enum Resources {
    No,
    ByElement,
    Shared,
}

/// The keys of the resources; the last one is of the type of [`large`].
const KEYS: [&str; 4] = ["first", "second", "third", "wide"];

/// A resource that is made for each question.
struct MadeAnew(i32);

impl crate::controls::IDeferredContent for MadeAnew {
    fn build(&self, _: Option<&Rc<dyn crate::metadata::IServiceProvider>>) -> Option<BoxedValue> {
        Some(Rc::new(self.0))
    }
}

/// Whether elements get values as a template gives them, and in which form.
#[derive(Clone, Copy, PartialEq)]
enum Templates {
    No,
    /// Values with the priority of a template, and binding expressions.
    Entries,
    /// The list of the element.
    List,
}

/// The number or the kind of a value of the property for anything.
fn thing(value: Option<&BoxedValue>) -> String {
    let Some(value) = value else { return "null".to_string() };
    let number = (**value).downcast_ref::<i32>().map(|value| value.to_string());
    number.or_else(|| (**value).downcast_ref::<Option<i32>>().map(|value| format!("{value:?}"))).unwrap_or_else(|| "other".to_string())
}

impl World {
    fn below(&self, count: usize) -> usize {
        self.chance.borrow_mut().below(count)
    }

    fn one_in(&self, count: usize) -> bool {
        self.chance.borrow_mut().one_in(count)
    }

    fn say(&self, text: String) {
        self.log.borrow_mut().push(text);
    }

    fn compound(&self, before: Option<Selector>, depth: usize) -> Selector {
        let mut selector = before;
        match self.below(7) {
            0..=2 => selector = Some(Selectors::of_type_info(selector, [Class1::TYPE, Class2::TYPE, Class3::TYPE][self.below(3)])),
            3 | 4 => selector = Some(Selectors::is_type_info(selector, [Class1::TYPE, StyledElement::TYPE][self.below(2)])),
            5 => selector = Some(Selectors::name(selector, ["one", "two"][self.below(2)])),
            _ => {}
        }
        for _ in 0..self.below(3) {
            selector = Some(Selectors::class(selector, class(self.below(6))));
        }
        if depth > 0 && self.one_in(6) {
            let argument = self.compound(None, 0);
            selector = Some(Selectors::not(selector, argument));
        }
        if self.one_in(14) {
            selector = Some(Selectors::property_equals(selector, plain(), 10));
        }
        if self.one_in(14) {
            selector = Some(Selectors::nth_child(selector, 2, 1));
        }
        selector.unwrap_or_else(|| Selectors::class(None, class(self.below(6))))
    }

    /// A compound behind a combinator, which has something of its own.
    fn control(&self, before: Option<Selector>) -> Selector {
        let selector = Selectors::is_type_info(before, [Class1::TYPE, Class3::TYPE, StyledElement::TYPE][self.below(3)]);
        if self.one_in(2) { Selectors::class(Some(selector), class(self.below(6))) } else { selector }
    }

    /// A selector of a style in a collection, or, `nested`, of one in another style.
    fn selector(&self, nested: bool, in_theme: bool) -> Selector {
        let mut selector = if nested { Some(Selectors::nesting(None)) } else { None };
        if nested {
            for _ in 0..self.below(2) {
                selector = Some(Selectors::class(selector, class(self.below(6))));
            }
        } else {
            selector = Some(self.compound(None, 1));
        }
        if self.one_in(4) {
            selector = Some(Selectors::template(selector));
            return self.control(selector);
        }
        if !in_theme && self.one_in(7) {
            selector = Some(if self.one_in(2) { Selectors::child(selector) } else { Selectors::descendant(selector) });
            return self.control(selector);
        }
        let selector = selector.expect("a selector");
        if !nested && self.one_in(8) {
            return Selectors::or([selector, self.compound(None, 0)]);
        }
        selector
    }

    fn setters(&self, style: &StyleBase) {
        let mut used = Vec::new();
        for _ in 0..1 + self.below(3) {
            let property = self.below(PROPERTIES);
            if used.contains(&property) {
                continue;
            }
            used.push(property);
            if self.resources != Resources::No && self.one_in(2) {
                let key = if property == 4 { 3 } else { self.below(3) };
                style.add_setter(Setter::new_binding_base(self.property(property), Rc::new(ResourceBinding(KEYS[key]))));
                continue;
            }
            if property == 4 {
                style.add_setter(Setter::new(large(), Thickness::uniform(self.below(4) as f64)));
                continue;
            }
            let property = int_property(property);
            let value = 10 * (1 + self.below(6)) as i32;
            style.add_setter(match self.below(10) {
                0 => Setter::new_template(property, Rc::new(Built(value))),
                1 => Setter::new_binding(property, Rc::new(self.subjects[self.below(2)].clone())),
                _ => Setter::new(property, value),
            });
        }
    }

    fn style(&self, nested: bool, in_theme: bool, depth: usize) -> Ref<Style> {
        let style = Style::with_selector(self.selector(nested, in_theme));
        self.setters(&style);
        if self.one_in(2) {
            style.enable_selector_index();
        }
        if depth > 0 && self.one_in(4) {
            style.children().add(self.style(true, in_theme, depth - 1));
        }
        self.styles.borrow_mut().push(style.clone());
        style
    }

    fn property(&self, index: usize) -> &'static FerroProperty {
        match index {
            4 => large().as_property(),
            ANYTHING => anything().as_property(),
            index => int_property(index).as_property(),
        }
    }

    /// A value for the property for anything: some mean something to a binding, or are opened by it.
    fn any_value(&self) -> Option<BoxedValue> {
        match self.below(9) {
            0 => None,
            1 => Some(FerroProperty::unset_value()),
            2 => Some(data::BindingOperations::do_nothing()),
            3 => Some(Rc::new(Some(7_i32))),
            4 => Some(Rc::new(None::<i32>)),
            value => Some(Rc::new(value as i32)),
        }
    }

    /// Gives an element what a template gives a part, as the build function of the template does.
    fn build_part(&self, at: usize, element: &StyledElement) {
        let list = self.templates == Templates::List;
        for _ in 0..self.below(8) {
            let index = self.below(PROPERTIES + 1);
            if self.one_in(2) {
                // Of another property of the same type, or of the same.
                let source = match index {
                    4 | ANYTHING => index,
                    _ => self.below(4),
                };
                let (target, source) = (self.property(index), self.property(source));
                self.say(format!(" {at}.{} follows {}", target.name(), source.name()));
                if !(list && element.follow_templated_parent(target, source)) {
                    let binding = data::TemplateBinding::default();
                    binding.set_property(Some(source));
                    let _ = element.bind_binding(target, &binding);
                }
                continue;
            }
            self.say(format!(" {at}.{} is given", self.property(index).name()));
            match index {
                4 => give(element, large(), Thickness::uniform(20.0 + self.below(3) as f64), list),
                ANYTHING => give(element, anything(), self.any_value(), list),
                _ => give(element, int_property(index), 300 + self.below(3) as i32, list),
            }
        }
    }

    /// A step that touches what templates give.
    fn template_step(&self) {
        let elements = self.elements.borrow().clone();
        let parents: Vec<Ref<FerroObject>> = elements.iter().filter_map(|element| element.templated_parent()).collect();
        let at = self.below(elements.len());
        let action = self.below(10);
        self.say(format!("template step {action} at {at}"));
        let element = &elements[at];
        match action {
            0..=4 if !parents.is_empty() => {
                let parent = &parents[self.below(parents.len())];
                match self.below(8) {
                    0 | 1 => parent.set_value(plain(), 400 + self.below(3) as i32),
                    2 => parent.set_value(other(), 410 + self.below(3) as i32),
                    3 => parent.set_value(large(), Thickness::uniform(30.0 + self.below(3) as f64)),
                    4 => parent.clear_value(int_property(self.below(4))),
                    5 => parent.clear_value(large()),
                    _ => parent.set_value(anything(), self.any_value()),
                }
            }
            5 => {
                element.set_value(large(), Thickness::uniform(40.0));
                // The only local value, as often as not.
                if self.one_in(2) {
                    element.clear_value(large());
                }
            }
            6 => element.clear_value(large()),
            7 => {
                let expression = data::BindingOperations::get_binding_expression_base(element, self.property(self.below(PROPERTIES + 1)));
                self.say(format!(" {:?}", expression.map(|expression| (expression.priority(), expression.as_untyped().map(|untyped| untyped.description())))));
            }
            8 => {
                let trace = crate::diagnostics::PropertyValueTrace::read(element, self.property(self.below(PROPERTIES + 1)));
                let givers: Vec<String> = trace.contributors.iter().map(|one| format!("{:?} {:?} {:?}", one.kind, one.state, one.priority)).collect();
                self.say(format!(" {}", givers.join(", ")));
            }
            _ => {
                let parent = if self.one_in(3) { None } else { Some(elements[self.below(elements.len())].clone().upcast::<FerroObject>()) };
                if parent.as_ref().is_none_or(|parent| *parent != element.clone().upcast::<FerroObject>()) {
                    element.set_templated_parent(parent);
                }
            }
        }
    }

    /// Gives a dictionary a resource, or takes one out.
    fn change_resource(&self, of: &crate::controls::ResourceDictionary) {
        let key = self.below(KEYS.len());
        let value = 1000 + self.below(5) as i32;
        match self.below(8) {
            0 => { of.remove(&KEYS[key].into()); }
            1 if key != 3 => {
                of.remove(&KEYS[key].into());
                of.add_not_shared_deferred(KEYS[key], Rc::new(MadeAnew(value)));
            }
            _ if key == 3 => of.set(KEYS[key], Some(Rc::new(Thickness::uniform(f64::from(value))))),
            _ => of.set(KEYS[key], Some(Rc::new(value))),
        }
    }

    /// A change of resources or of a theme variant, at the root or at an element.
    fn resource_step(&self, root: &Ref<TestRoot>) {
        let count = self.elements.borrow().len();
        let element: Ref<StyledElement> = if self.one_in(2) { root.clone().upcast() } else { self.elements.borrow()[self.below(count)].clone() };
        let variant = |index: usize| [ThemeVariant::light(), ThemeVariant::dark()][index].clone();
        match self.below(6) {
            0..=2 => self.change_resource(&element.resources()),
            3 => {
                let of = crate::controls::ResourceDictionary::new();
                self.change_resource(&of);
                element.resources().set_theme_dictionary(variant(self.below(2)), &of);
            }
            4 => element.set_value(ThemeVariant::actual_theme_variant_property(), Some(variant(self.below(2)))),
            _ => element.clear_value(ThemeVariant::actual_theme_variant_property()),
        }
    }

    fn new(seed: u64, templates: Templates, resources: Resources) -> Rc<Self> {
        let mut chance = Chance(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        (0..4).for_each(|_| { chance.below(2); });
        let mut world = World {
            chance: RefCell::new(chance),
            log: RefCell::default(),
            elements: RefCell::default(),
            subjects: (0..2).map(|_| LightweightSubject::new()).collect(),
            themes: Vec::new(),
            styles: RefCell::default(),
            reactions: Vec::new(),
            depth: Cell::new(0),
            steps: Cell::new(0),
            told: Cell::new(0),
            templates,
            resources,
        };
        for _ in 0..3 {
            let theme = ControlTheme::with_target_type([Class1::TYPE, StyledElement::TYPE][world.below(2)]);
            world.setters(&theme);
            for _ in 0..world.below(5) {
                theme.children().add(world.style(true, true, 1));
            }
            if let (Some(base), true) = (world.themes.last(), world.one_in(3)) {
                theme.set_based_on(Some(base.clone()));
            }
            world.themes.push(theme);
        }
        if world.one_in(2) {
            world.reactions = (0..1 + world.below(3))
                .map(|_| {
                    let of_templates = usize::from(templates != Templates::No);
                    (world.below(8), world.below(PROPERTIES + of_templates), world.below(3 + of_templates), world.below(6))
                })
                .collect();
        }
        Rc::new(world)
    }

    fn element(self: &Rc<Self>) -> usize {
        let element: Ref<StyledElement> = match self.below(4) {
            0 => Class1::new().upcast(),
            1 => Class2::new().upcast(),
            2 => Class3::new().upcast(),
            _ => TestPanel::new().upcast(),
        };
        let at = self.elements.borrow().len();
        if self.one_in(3) {
            element.set_name(Some(["one", "two", "three"][self.below(3)].to_string()));
        }
        for _ in 0..self.below(3) {
            element.pseudo_classes().add_pseudo(class(self.below(6)));
        }
        if self.one_in(2) {
            element.set_theme(self.themes[self.below(3)].clone());
        }
        if self.one_in(6) {
            element.set_value(int_property(self.below(4)), 77);
        }
        let weak = Rc::downgrade(self);
        element
            .property_changed(move |change| {
                let Some(world) = weak.upgrade() else { return };
                let Some(property) = world.index_of(change.property()) else { return };
                world.heard(at, property, change);
            })
            .detach();
        self.elements.borrow_mut().push(element);
        at
    }

    fn index_of(&self, property: &FerroProperty) -> Option<usize> {
        (0..=ANYTHING).find(|index| self.property(*index).id() == property.id())
    }

    fn heard(&self, at: usize, property: usize, change: &FerroPropertyChangedEventArgs<'_>) {
        let element = self.elements.borrow()[at].clone();
        let values = if property == 4 {
            format!("{:?} {:?}", change.get_old_value::<Thickness>().map(|value| value.left), change.get_new_value::<Thickness>().left)
        } else if property == ANYTHING {
            let old = change.get_old_value::<Option<BoxedValue>>();
            format!("{:?} {}", old.map(|old| thing(old.as_ref())), thing(change.get_new_value::<Option<BoxedValue>>().as_ref()))
        } else {
            format!("{:?} {:?}", change.get_old_value::<i32>(), change.get_new_value::<i32>())
        };
        // A rule that is on for a value and gives another one, with a weaker one that gives the first, never comes to an end, in none of the ways: such a
        // history says nothing after that.
        self.told.set(self.told.get() + 1);
        assert!(self.told.get() < 1000, "a value that never settles");
        // What a handler reads of the others while this one is told.
        self.say(format!("  {at}.{property}: {values} {:?} sees {}", change.priority(), self.values(&element)));
        if self.depth.get() > 1 {
            return;
        }
        self.depth.set(self.depth.get() + 1);
        for (who, what, action, which) in &self.reactions {
            if (*who, *what) != (at % 8, property) {
                continue;
            }
            self.say(format!("  {at} does {action} {which}"));
            match action {
                0 => {
                    let has = element.classes().contains(class(*which));
                    element.pseudo_classes().set(class(*which), !has);
                }
                1 => element.set_value(int_property(*which % 4), 80 + *which as i32),
                3 => {
                    if let Some(parent) = element.templated_parent() {
                        parent.set_value(int_property(*which % 4), 500 + *which as i32);
                    }
                }
                _ => element.clear_value(int_property(*which % 4)),
            }
        }
        self.depth.set(self.depth.get() - 1);
    }

    fn values(&self, element: &StyledElement) -> String {
        let ints: Vec<String> = (0..4).map(|index| element.get_value(int_property(index)).to_string()).collect();
        let thing = match self.templates {
            Templates::No => String::new(),
            _ => format!(" {}", thing(element.get_value(anything()).as_ref())),
        };
        format!("{} {}{thing}", ints.join(" "), element.get_value(large()).left)
    }

    fn look(&self) {
        for (at, element) in self.elements.borrow().iter().enumerate() {
            let of = |property: &'static FerroProperty| {
                let base = element.values().get_boxed_base_value(property);
                let base = base.map(|base| (*base).downcast_ref::<i32>().copied().unwrap_or(-1));
                format!(
                    "{:?}/{base:?}/{}/{}",
                    element.values().get_priority(property),
                    element.is_set(property),
                    element.values().is_overridden_current_value(property)
                )
            };
            let count = if self.templates == Templates::No { PROPERTIES } else { PROPERTIES + 1 };
            let of: Vec<String> = (0..count).map(|index| of(self.property(index))).collect();
            self.say(format!(" {at} = {} | {}", self.values(element), of.join(" ")));
        }
    }

    /// The styles of each element, for a seed that is told.
    fn say_styles(&self) {
        if std::env::var("FERROUI_STYLE_SEED").is_err() {
            return;
        }
        for (at, element) in self.elements.borrow().iter().enumerate() {
            for frame in element.values().get_store_diagnostic().applied_frames() {
                let values: Vec<String> = frame.values().iter().map(|value| format!("{}", value.property.name())).collect();
                let of = frame.source().and_then(|source| (*source).downcast_ref::<Ref<StyleBase>>().cloned());
                let of = of.map_or(String::new(), |style| format!("{} {:p}", style.to_display_string(), &*style));
                self.say(format!("   {at} has {:?} {} {of}: {}", frame.priority(), frame.is_active(), values.join(" ")));
            }
        }
    }

    fn step(self: &Rc<Self>, root: &Ref<TestRoot>) {
        self.steps.set(self.steps.get() + 1);
        self.told.set(0);
        let count = self.elements.borrow().len();
        let at = self.below(count);
        let element = self.elements.borrow()[at].clone();
        let action = self.below(100);
        self.say(format!("{} at {at}: {action}", self.steps.get()));
        match action {
            0..=39 => {
                let name = class(self.below(6));
                let value = self.one_in(2);
                element.pseudo_classes().set(name, value);
            }
            40..=47 => element.set_value(int_property(self.below(4)), 90 + self.below(4) as i32),
            48..=53 => element.clear_value(int_property(self.below(4))),
            54..=59 => element.set_current_value(int_property(self.below(4)), 60 + self.below(9) as i32),
            60..=64 => element.set_theme(self.themes[self.below(3)].clone()),
            65..=67 => element.clear_value(StyledElement::theme_property()),
            68..=73 => {
                // Out of the tree, and back below another element.
                if let Some(parent) = element.parent() {
                    parent.logical_children().remove(&element);
                    let mut above = self.elements.borrow()[self.below(count)].clone();
                    let mut walk = Some(above.clone());
                    while let Some(current) = walk {
                        if current == element {
                            above = root.clone().upcast();
                            break;
                        }
                        walk = current.parent();
                    }
                    above.logical_children().add(element.clone());
                }
            }
            74..=79 => {
                let styles = if self.one_in(2) { root.styles() } else { element.styles() };
                let place = self.below(styles.count() + 1);
                let style = self.style(false, false, 1);
                styles.insert(place, &style);
            }
            80..=83 => {
                let styles = if self.one_in(2) { root.styles() } else { element.styles() };
                if styles.count() > 0 {
                    styles.remove_at(self.below(styles.count()));
                }
            }
            84..=88 => self.subjects[self.below(2)].on_next(Rc::new(100 + self.below(5) as i32)),
            89..=91 => {
                // The theme of a control changes: the next element that comes gets what it is then.
                let theme = self.themes[self.below(3)].clone();
                theme.children().add(self.style(true, true, 0));
            }
            92..=93 => {
                let styles = self.styles.borrow().clone();
                let style = &styles[self.below(styles.len())];
                if style.parent().is_none() {
                    style.set_selector(Some(self.selector(false, false)));
                }
            }
            94..=96 => {
                let disposable = element.set_value_with_priority(
                    int_property(self.below(4)),
                    200 + self.below(3) as i32,
                    [data::BindingPriority::Template, data::BindingPriority::Style, data::BindingPriority::StyleTrigger, data::BindingPriority::Animation][self.below(4)],
                );
                if self.one_in(2) {
                    element.pseudo_classes().set(class(self.below(6)), true);
                    disposable.into_iter().for_each(|value| value.dispose());
                }
            }
            97 => element.with_styling_update(|| {
                element.pseudo_classes().set(class(self.below(6)), true);
                element.set_theme(self.themes[self.below(3)].clone());
                element.apply_styling();
            }),
            98 => {
                let new = self.element();
                let new = self.elements.borrow()[new].clone();
                if self.one_in(2) {
                    if self.templates != Templates::No {
                        self.build_part(count, &new);
                    }
                    new.set_templated_parent(element.clone().upcast::<FerroObject>());
                }
                element.logical_children().add(new);
            }
            _ => element.coerce_value(coerced()),
        }
        if self.templates != Templates::No && self.one_in(2) {
            self.template_step();
        }
        if self.resources != Resources::No && self.one_in(2) {
            self.resource_step(root);
        }
        let elements = self.elements.borrow().clone();
        elements.iter().filter(|element| element.is_attached_to_logical_tree()).for_each(|element| { element.apply_styling(); });
        self.look();
    }

    fn run(seed: u64, (shares, templates, resources): Run, steps: usize) -> Vec<String> {
        testing::use_new_engine(shares);
        #[cfg(feature = "language-binding")]
        engine::found::ALONE.with(|alone| alone.set(resources == Resources::ByElement));
        // Values end in the order of the numbers of their properties, which the first use gives.
        (0..4).for_each(|index| { int_property(index).as_property().id(); });
        large().as_property().id();
        anything().as_property().id();
        let world = World::new(seed, templates, resources);
        let root = TestRoot::new();
        if resources != Resources::No {
            (0..6).for_each(|_| world.change_resource(&root.resources()));
        }
        for _ in 0..1 + world.below(9) {
            let style = world.style(false, false, 1);
            root.styles().add(&style);
        }
        let first = world.element();
        for _ in 0..3 + world.below(6) {
            let count = world.elements.borrow().len();
            let above = world.elements.borrow()[world.below(count)].clone();
            let new = world.element();
            let new = world.elements.borrow()[new].clone();
            if world.one_in(2) {
                if templates != Templates::No {
                    world.build_part(count, &new);
                }
                new.set_templated_parent(above.clone().upcast::<FerroObject>());
            }
            if world.one_in(6) {
                let style = world.style(false, false, 0);
                new.styles().add(&style);
            }
            above.logical_children().add(new);
        }
        world.say("attached".to_string());
        let first = world.elements.borrow()[first].clone();
        root.logical_children().add(first);
        world.look();
        world.say_styles();
        for _ in 0..steps {
            world.step(&root);
            world.say_styles();
        }
        let log = world.log.take();
        // The two forms of a template tell the same in the same order.
        if templates == Templates::No { by_element(log) } else { log }
    }
}

/// The engine that shares states or the one with frames, and what the world has.
type Run = (bool, Templates, Resources);

/// Gives a property a value as a template does, in one of the two forms.
fn give<T: StyledValue>(element: &StyledElement, property: &'static StyledProperty<T>, value: T, list: bool) {
    if list {
        element.set_template_value(property, value);
    } else {
        let _ = element.set_value_with_priority(property, value, data::BindingPriority::Template);
    }
}

/// The log with what is told in a step in the order of the elements, each element's as it came. Between a control and
/// the parts of its template the engines differ: the one with frames tells in the order in which they began to listen to
/// the classes of the control, the other one tells the control first (DEVIATIONS.md, Styling).
fn by_element(log: Vec<String>) -> Vec<String> {
    let mut sorted = Vec::with_capacity(log.len());
    let mut told: Vec<(usize, String)> = Vec::new();
    for line in log {
        let is_told = line.starts_with("  ") && !line.starts_with("   ");
        if is_told {
            let element = line.trim_start().split(['.', ' ']).next().and_then(|at| at.parse().ok()).unwrap_or(0);
            told.push((element, line));
            continue;
        }
        told.sort_by_key(|(element, _)| *element);
        sorted.extend(told.drain(..).map(|(_, line)| line));
        sorted.push(line);
    }
    sorted.extend(told.into_iter().map(|(_, line)| line));
    sorted
}

fn compare(seed: u64, steps: usize) -> Result<(), String> {
    compare_runs(seed, steps, ["frames", "states"], [(false, Templates::No, Resources::No), (true, Templates::No, Resources::No)])
}

fn compare_runs(seed: u64, steps: usize, names: [&str; 2], runs: [Run; 2]) -> Result<(), String> {
    let run = |what: Run| {
        std::panic::catch_unwind(|| World::run(seed, what, steps)).map_err(|error| {
            let text = error.downcast_ref::<String>().cloned().or_else(|| error.downcast_ref::<&str>().map(|text| text.to_string()));
            text.unwrap_or_default()
        })
    };
    let (old, new) = (run(runs[0]), run(runs[1]));
    let (old, new) = match (old, new) {
        (Ok(old), Ok(new)) => (old, new),
        (Err(old), Err(new)) if old == new && !old.contains("looks the resource up") => return Ok(()),
        (old, new) => return Err(format!("seed {seed}: {} {:?}, {} {:?}", names[0], old.err(), names[1], new.err())),
    };
    let Some(at) = (0..old.len().max(new.len())).find(|at| old.get(*at) != new.get(*at)) else { return Ok(()) };
    let from = (0..=at.min(old.len() - 1)).rev().find(|line| !old[*line].starts_with(' ')).unwrap_or(0);
    let text = |log: &[String]| log[from..log.len().min(at + 3)].iter().filter(|line| !line.starts_with(" ") || line.starts_with("  ")).chain(log.get(at)).cloned().collect::<Vec<_>>().join("\n");
    let told_by_handlers = if World::new(seed, runs[0].1, runs[0].2).reactions.is_empty() { "" } else { " (with handlers)" };
    Err(format!("seed {seed}{told_by_handlers}, line {at}\n{}:\n{}\n{}:\n{}", names[0], text(&old), names[1], text(&new)))
}

/// The seeds of `FERROUI_STYLE_SEEDS`, or 400.
fn seeds() -> std::ops::Range<u64> {
    let seeds = std::env::var("FERROUI_STYLE_SEEDS").ok().and_then(|seeds| {
        let (first, last) = seeds.split_once("..")?;
        Some(first.parse::<u64>().ok()?..last.parse::<u64>().ok()?)
    });
    seeds.unwrap_or(1..400)
}

fn assert_no_seed_differs(compare: impl Fn(u64) -> Result<(), String> + Send) {
    // Values that depend on each other are told within each other, which takes more than the stack of a test.
    let all = move || seeds().filter_map(|seed| compare(seed).err()).collect();
    let wrong: Vec<String> = std::thread::scope(|scope| {
        let thread = std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(scope, all).expect("a thread");
        thread.join().unwrap_or_else(|error| std::panic::resume_unwind(error))
    });
    assert!(wrong.is_empty(), "{} seeds differ:\n{}", wrong.len(), wrong.iter().take(4).cloned().collect::<Vec<_>>().join("\n\n"));
}

/// The list of what a template gives an element and the entries it stands for give and tell the same, in the same order.
#[test]
fn both_forms_of_a_template_give_and_tell_the_same() {
    let of = |templates| (true, templates, Resources::No);
    assert_no_seed_differs(|seed| compare_runs(seed, 40, ["entries", "list"], [of(Templates::Entries), of(Templates::List)]));
}

/// Elements that share what the setters of resources give, and elements that look each up, have and tell the same.
#[cfg(feature = "language-binding")]
#[test]
fn both_ways_to_the_resources_give_and_tell_the_same() {
    let of = |resources| (true, Templates::No, resources);
    assert_no_seed_differs(|seed| compare_runs(seed, 40, ["by element", "shared"], [of(Resources::ByElement), of(Resources::Shared)]));
}

#[test]
fn both_engines_give_and_tell_the_same() {
    if let Ok(seed) = std::env::var("FERROUI_STYLE_SEED") {
        let seed = seed.parse().expect("a number");
        let templates = match std::env::var("FERROUI_STYLE_TEMPLATES").as_deref() {
            Ok("entries") => Templates::Entries,
            Ok("list") => Templates::List,
            _ => Templates::No,
        };
        let resources = match std::env::var("FERROUI_STYLE_RESOURCES").as_deref() {
            Ok("element") => Resources::ByElement,
            Ok("shared") => Resources::Shared,
            _ => Resources::No,
        };
        let shares = std::env::var("FERROUI_STYLE_ENGINE").as_deref() != Ok("old");
        println!("{}", World::run(seed, (shares, templates, resources), 40).join("\n"));
        return;
    }
    assert_no_seed_differs(|seed| compare(seed, 40));
}

/// Histories in which the engines once differed: setters that are bindings of one source without a value yet, which begin in
/// the order of a look (489, 969); one of them alone in the stronger of two styles that turn together (2379); a handler that
/// writes under an animation while the styles are applied again (2611).
#[test]
fn histories_that_once_differed_do_not() {
    for seed in [489, 969, 2379, 2611] {
        compare(seed, 40).unwrap_or_else(|wrong| panic!("{wrong}"));
    }
}
