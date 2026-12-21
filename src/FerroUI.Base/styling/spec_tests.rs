//! Replays the vectors of the specification of styles (`formal/style_vectors.txt`, written from
//! `formal/FerroLean/Src/FerroUIBase/StyleCases.lean`): trees, styles and what happens to them, with the value and the
//! priority of every property after each event and the changes that are told. `formal/style_handler_vectors.txt` is the same
//! with handlers that change the element while a change is told (`StyleHandlerCases.lean`).
//!
//! `FERROUI_STYLE_VECTORS` names another file, `FERROUI_STYLE_CASE` one case of it, which is then told step by step.

use super::test_support::*;
use super::*;
use crate::data::BindingPriority;
use crate::layout::Layoutable;
use crate::reactive::{Disposable, IDisposable, IObservable, IObserver};
use crate::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

crate::ferro_property!(fn first() -> AttachedProperty<i32> {
    FerroProperty::register_attached::<Class1, Layoutable, _>("SpecFirst", 100)
});
crate::ferro_property!(fn second() -> AttachedProperty<i32> {
    FerroProperty::register_attached::<Class1, Layoutable, _>("SpecSecond", 101)
});
crate::ferro_property!(fn third() -> AttachedProperty<i32> {
    FerroProperty::register_attached::<Class1, Layoutable, _>("SpecThird", 102)
});
crate::ferro_property!(fn fourth() -> AttachedProperty<i32> {
    FerroProperty::register_attached::<Class1, Layoutable, _>("SpecFourth", 103)
});

/// The properties in the order of their IDs, which is the order values end in.
fn properties() -> [&'static StyledProperty<i32>; 4] {
    let all: [&'static StyledProperty<i32>; 4] = [first(), second(), third(), fourth()];
    assert!(all.windows(2).all(|pair| pair[0].as_property().id() < pair[1].as_property().id()));
    all
}

/// A source of values that a setter binds to: it repeats the last one to whoever comes.
#[derive(Default)]
struct Source {
    value: RefCell<Option<BoxedValue>>,
    observers: RefCell<Vec<(u64, Rc<dyn IObserver<BoxedValue>>)>>,
    next: std::cell::Cell<u64>,
}

struct Shared(Rc<Source>);

impl Source {
    fn set(&self, value: i32) {
        let value: BoxedValue = Rc::new(value);
        *self.value.borrow_mut() = Some(value.clone());
        let observers: Vec<_> = self.observers.borrow().iter().map(|(_, observer)| observer.clone()).collect();
        observers.iter().for_each(|observer| observer.on_next(value.clone()));
    }
}

impl IObservable<BoxedValue> for Shared {
    fn subscribe(&self, observer: Rc<dyn IObserver<BoxedValue>>) -> Rc<dyn IDisposable> {
        let (source, token) = (self.0.clone(), self.0.next.get());
        source.next.set(token + 1);
        source.observers.borrow_mut().push((token, observer.clone()));
        let value = source.value.borrow().clone();
        if let Some(value) = value {
            observer.on_next(value);
        }
        Disposable::create(move || source.observers.borrow_mut().retain(|(known, _)| *known != token))
    }
}

struct Made(i32);

impl ITemplate for Made {
    fn build(&self) -> BoxedValue {
        Rc::new(self.0)
    }
}

/// The words of a line, read from the front.
struct Words<'a>(std::iter::Peekable<std::str::SplitWhitespace<'a>>);

impl<'a> Words<'a> {
    fn of(line: &'a str) -> Self {
        Self(line.split_whitespace().peekable())
    }
    fn word(&mut self) -> &'a str {
        self.0.next().expect("a word")
    }
    fn number(&mut self) -> i32 {
        self.word().parse().expect("a number")
    }
    fn index(&mut self) -> usize {
        self.number() as usize
    }
    fn optional(&mut self) -> Option<usize> {
        match self.word() {
            "-" => None,
            word => Some(word.parse().expect("a number")),
        }
    }
    fn numbers(&mut self) -> Vec<usize> {
        (0..self.index()).map(|_| self.index()).collect()
    }
}

fn class_of(key: usize) -> &'static TypeInfo {
    [Class1::TYPE, Class2::TYPE, TestPanel::TYPE, Class3::TYPE][key]
}

/// What happens when a property of an element is told to have a value, once: the event, and the styles it adds.
type Handlers = Rc<RefCell<Vec<(usize, usize, i32, String, Vec<Rc<dyn IStyle>>)>>>;

/// An event that a handler may have happen, too.
fn change(elements: &[Ref<Layoutable>], what: &str, words: &mut Words) {
    let element = &elements[words.index()];
    match what {
        "class+" => element.classes().add(&format!("c{}", words.index())),
        "class-" => {
            element.classes().remove(&format!("c{}", words.index()));
        }
        "set" => element.set_value(properties()[words.index()], words.number()),
        "current" => element.set_current_value(properties()[words.index()], words.number()),
        "clear" => element.clear_value(properties()[words.index()]),
        "style-" => element.styles().remove_at(words.index()),
        _ => panic!("the event {what}"),
    }
}

struct Case {
    elements: Vec<Ref<Layoutable>>,
    /// The same elements, for the handlers.
    all: Rc<RefCell<Vec<Ref<Layoutable>>>>,
    parents: Vec<Option<usize>>,
    sources: Vec<Rc<Source>>,
    themes: HashMap<usize, Ref<ControlTheme>>,
    told: Rc<RefCell<Vec<(usize, usize, i32)>>>,
    handlers: Handlers,
}

impl Case {
    fn selector(&self, words: &mut Words) -> Option<Selector> {
        Some(match words.word() {
            "." => return None,
            "N" => {
                let (class, exact) = (words.optional(), words.word() == "=");
                let (name, classes) = (words.optional(), words.numbers());
                let mut selector = self.selector(words);
                if let Some(class) = class {
                    let class = class_of(class);
                    selector = Some(if exact { Selectors::of_type_info(selector, class) } else { Selectors::is_type_info(selector, class) });
                }
                if let Some(name) = name {
                    selector = Some(Selectors::name(selector, &format!("n{name}")));
                }
                for class in classes {
                    selector = Some(Selectors::class(selector, &format!("c{class}")));
                }
                return selector;
            }
            "P" => {
                let (property, value) = (words.index(), words.number());
                Selectors::property_equals(self.selector(words), properties()[property], value)
            }
            "C" => {
                let (step, offset, from_end) = (words.number(), words.number(), words.number() == 1);
                let before = self.selector(words);
                if from_end { Selectors::nth_last_child(before, step, offset) } else { Selectors::nth_child(before, step, offset) }
            }
            "X" => {
                let argument = self.selector(words).expect("an argument");
                Selectors::not(self.selector(words), argument)
            }
            "O" => Selectors::or([self.selector(words).expect("one"), self.selector(words).expect("another")]),
            "^" => Selectors::nesting(None),
            ">" => Selectors::child(self.selector(words)),
            "_" => Selectors::descendant(self.selector(words)),
            "/" => Selectors::template(self.selector(words)),
            word => panic!("the selector {word}"),
        })
    }

    fn query(words: &mut Words) -> StyleQuery {
        let compare = |words: &mut Words| {
            use StyleQueryComparisonOperator as Operator;
            let operator = [Operator::Equals, Operator::LessThan, Operator::GreaterThan, Operator::LessThanOrEquals, Operator::GreaterThanOrEquals][words.index()];
            (operator, f64::from(words.number()))
        };
        match words.word() {
            "w" => {
                let (operator, value) = compare(words);
                StyleQueries::width(None, operator, value)
            }
            "h" => {
                let (operator, value) = compare(words);
                StyleQueries::height(None, operator, value)
            }
            "&" => StyleQueries::and([Self::query(words), Self::query(words)]),
            "|" => StyleQueries::or([Self::query(words), Self::query(words)]),
            word => panic!("the query {word}"),
        }
    }

    fn setters(&self, words: &mut Words, style: &StyleBase) {
        for _ in 0..words.index() {
            let (property, kind, value) = (properties()[words.index()].as_property(), words.word(), words.number());
            let value = match kind {
                "p" => SetterValue::Value(Rc::new(value)),
                "m" => SetterValue::Template(Rc::new(Made(value))),
                _ => SetterValue::Binding(Rc::new(Shared(self.sources[value as usize].clone()))),
            };
            style.add_setter(Setter::with_value(property, value));
        }
    }

    /// The styles up to the end of their list.
    fn document(&self, words: &mut Words) -> Vec<Rc<dyn IStyle>> {
        let mut styles = Vec::new();
        loop {
            match words.word() {
                "]" => return styles,
                "S" => {
                    words.word();
                    let style = match words.0.peek() {
                        Some(&"-") => {
                            words.word();
                            Style::new()
                        }
                        _ => Style::with_selector(self.selector(words).expect("a selector")),
                    };
                    self.setters(words, &style);
                    self.document(words).into_iter().for_each(|nested| style.children().add(nested));
                    styles.push(style.into());
                }
                "Q" => {
                    words.word();
                    let query = Self::query(words);
                    let query = ContainerQuery::with_query(query, words.optional().map(|name| format!("b{name}")));
                    self.setters(words, &query);
                    self.document(words).into_iter().for_each(|nested| query.children().add(nested));
                    styles.push(query.into());
                }
                word => panic!("the style {word}"),
            }
        }
    }

    fn element(&mut self, words: &mut Words) {
        let at = words.index();
        let element: Ref<Layoutable> = match words.index() {
            0 => Class1::new().upcast(),
            1 => Class2::new().upcast(),
            2 => TestPanel::new().upcast(),
            3 => Class3::new().upcast(),
            _ => TestRoot::new().upcast(),
        };
        if let Some(name) = words.optional() {
            element.set_name(Some(format!("n{name}")));
        }
        self.parents.push(words.optional());
        if let Some(templated) = words.optional() {
            element.set_templated_parent(self.elements[templated].clone().upcast::<FerroObject>());
        }
        if words.word() == "B" {
            let (name, width, height) = (words.optional(), words.number() == 1, words.number() == 1);
            let sizing = match (width, height) {
                (true, true) => ContainerSizing::WidthAndHeight,
                (true, false) => ContainerSizing::Width,
                (false, true) => ContainerSizing::Height,
                _ => ContainerSizing::Normal,
            };
            Container::set_name(&element, name.map(|name| format!("b{name}")));
            Container::set_sizing(&element, sizing);
            Container::set_query_provider_size(&element, f64::from(words.number()), f64::from(words.number()), sizing);
        }
        words.numbers().iter().for_each(|class| element.classes().add(&format!("c{class}")));
        let (told, handlers, all) = (self.told.clone(), self.handlers.clone(), Rc::downgrade(&self.all));
        let ids = properties().map(|property| property.as_property().id());
        element
            .property_changed(move |change| {
                if let Some(property) = ids.iter().position(|id| *id == change.property().id()) {
                    if change.is_effective_value_change() {
                        let value = change.get_new_value::<i32>();
                        told.borrow_mut().push((at, property, value));
                        let known = handlers.borrow().iter().position(|(element, of, to, ..)| (*element, *of, *to) == (at, property, value));
                        let known = known.map(|known| handlers.borrow_mut().remove(known));
                        if let Some((_, _, _, event, styles)) = known {
                            let mut words = Words::of(&event);
                            let what = words.word();
                            let elements = all.upgrade().expect("the elements").borrow().clone();
                            if what == "style+" {
                                elements[words.index()].styles().insert_range(words.index(), styles);
                            } else {
                                self::change(&elements, what, &mut words);
                            }
                        }
                    }
                }
            })
            .detach();
        self.all.borrow_mut().push(element.clone());
        self.elements.push(element);
    }

    fn add(&self, parent: usize, at: Option<usize>, child: usize) {
        let (parent, child) = (&self.elements[parent], &self.elements[child]);
        match parent.clone().downcast::<TestPanel>() {
            Ok(panel) => panel.insert_child(at.unwrap_or_else(|| panel.logical_children().count()), child),
            Err(_) => set_child(parent, child),
        }
    }

    fn apply(element: &StyledElement) {
        element.apply_styling();
        element.logical_children().snapshot().iter().for_each(|child| Self::apply(child));
    }

    fn happen(&mut self, words: &mut Words) {
        let what = words.word();
        match what {
            // Everything below the first element is there before it comes into the tree.
            "enter" => {
                for child in 2..self.elements.len() {
                    if let Some(parent) = self.parents[child] {
                        self.add(parent, None, child);
                    }
                }
                self.add(0, None, words.index());
            }
            "insert" => {
                let (parent, at, child) = (words.index(), words.index(), words.index());
                self.add(parent, Some(at), child);
            }
            "leave" => {
                let child = &self.elements[words.index()];
                let parent = child.parent().expect("a parent").downcast::<TestPanel>().ok().expect("a panel");
                parent.remove_child(child);
            }
            "size" => {
                let element = &self.elements[words.index()];
                let sizing = Container::get_sizing(element);
                Container::set_query_provider_size(element, f64::from(words.number()), f64::from(words.number()), sizing);
            }
            "source" => self.sources[words.index()].set(words.number()),
            "theme" => {
                let element = &self.elements[words.index()];
                let theme = words.optional().map(|theme| self.themes[&theme].clone());
                element.set_theme(theme);
            }
            "style+" => {
                let (host, at) = (words.index(), words.index());
                self.elements[host].styles().insert_range(at, self.document(words));
            }
            "apply" => Self::apply(&self.elements[words.index()]),
            _ => change(&self.elements, what, words),
        }
    }

    fn state(&self, element: usize) -> String {
        let element: &FerroObject = &self.elements[element];
        let of = |property: &'static StyledProperty<i32>| {
            let priority = match element.values().get_priority(property.as_property()) {
                BindingPriority::Unset => 99,
                priority => priority as i32,
            };
            let is_current = element.values().is_overridden_current_value(property.as_property());
            format!("{} {} {}", element.get_value(property), priority, i32::from(is_current))
        };
        properties().map(of).join(" ")
    }
}

/// Replays one case: what differs, with the event after which it does.
fn replay(lines: &[&str], tells: bool) -> Result<(), String> {
    let mut case = Case {
        elements: Vec::new(),
        all: Rc::default(),
        parents: Vec::new(),
        sources: Vec::new(),
        themes: HashMap::new(),
        told: Rc::default(),
        handlers: Rc::default(),
    };
    let mut at = 1;
    while !lines[at].starts_with('>') {
        let mut words = Words::of(lines[at]);
        match words.word() {
            "element" => case.element(&mut words),
            "source" => {
                let source = Rc::new(Source::default());
                words.word();
                if let Some(value) = words.optional() {
                    source.set(value as i32);
                }
                case.sources.push(source);
            }
            "theme" => {
                let (id, target, based_on) = (words.index(), words.index(), words.optional());
                let theme = case.themes.entry(id).or_insert_with(ControlTheme::new).clone();
                theme.set_target_type(Some(class_of(target)));
                // A theme may be based on one that comes later, and on itself.
                theme.set_based_on(based_on.map(|id| case.themes.entry(id).or_insert_with(ControlTheme::new).clone()));
                case.setters(&mut words, &theme);
                case.document(&mut words).into_iter().for_each(|nested| theme.children().add(nested));
            }
            "themeof" => {
                let element = &case.elements[words.index()];
                element.set_theme(Some(case.themes[&words.index()].clone()));
            }
            "styles" => {
                let host = words.index();
                let styles = case.document(&mut words);
                case.elements[host].styles().add_range(styles);
            }
            "when" => {
                let of = (words.index(), words.index(), words.number());
                let event = words.0.by_ref().collect::<Vec<_>>().join(" ");
                let styles = if event.starts_with("style+ ") {
                    let mut words = Words::of(&event);
                    (0..3).for_each(|_| _ = words.word());
                    case.document(&mut words)
                } else {
                    Vec::new()
                };
                case.handlers.borrow_mut().push((of.0, of.1, of.2, event, styles));
            }
            word => panic!("the line {word}"),
        }
        at += 1;
    }

    case.told.borrow_mut().clear();
    // The root has styles and is not styled itself.
    let mut expected: Vec<String> = (0..case.elements.len()).map(|_| "100 99 0 101 99 0 102 99 0 103 99 0".to_string()).collect();
    while at < lines.len() {
        let event = lines[at].trim_start_matches("> ");
        case.happen(&mut Words::of(event));
        let mut told: HashMap<usize, String> = HashMap::new();
        at += 1;
        while at < lines.len() && !lines[at].starts_with('>') {
            let (element, rest) = lines[at][2..].split_once(' ').expect("an element");
            let element: usize = element.parse().expect("a number");
            if lines[at].starts_with('=') {
                expected[element] = rest.to_string();
            } else {
                told.insert(element, rest.to_string());
            }
            at += 1;
        }
        let heard = std::mem::take(&mut *case.told.borrow_mut());
        for element in 1..case.elements.len() {
            let state = case.state(element);
            let heard: Vec<String> =
                heard.iter().filter(|(at, ..)| *at == element).map(|(_, property, value)| format!("{property} {value}")).collect();
            let heard = heard.join(" ");
            let told = told.get(&element).map_or("", String::as_str);
            if tells {
                println!("{event}\n  {element}: {state}\n  told: {heard}");
            }
            if state != expected[element] {
                return Err(format!("after `{event}` element {element} is\n    {state}\n  and not\n    {}", expected[element]));
            }
            if heard != told {
                return Err(format!("with `{event}` element {element} told\n    {heard}\n  and not\n    {told}"));
            }
        }
    }
    Ok(())
}

const STYLES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../formal/style_vectors.txt");
const HANDLERS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../formal/style_handler_vectors.txt");

#[test]
fn styles_are_what_the_specification_says() {
    replay_all(STYLES, true);
}

#[test]
fn styles_with_frames_of_their_own_are_what_the_specification_says() {
    replay_all(STYLES, false);
}

#[test]
fn handlers_that_change_the_element_are_what_the_specification_says() {
    replay_all(HANDLERS, true);
}

#[test]
fn handlers_at_elements_with_frames_of_their_own_are_what_the_specification_says() {
    replay_all(HANDLERS, false);
}

fn replay_all(known: &str, shares: bool) {
    testing::use_new_engine(shares);
    let file = std::env::var("FERROUI_STYLE_VECTORS").unwrap_or_else(|_| known.to_string());
    let only = std::env::var("FERROUI_STYLE_CASE").ok();
    let text = std::fs::read_to_string(&file).unwrap_or_else(|error| panic!("{file}: {error}"));
    // A checkout on Windows has the vectors with CRLF.
    let text = text.replace("\r\n", "\n");
    let (mut cases, mut wrong) = (0, Vec::new());
    for case in text.split("\nend\n").map(str::trim).filter(|case| !case.is_empty()) {
        let lines: Vec<&str> = case.lines().collect();
        let name = lines[0].trim_start_matches("case ");
        if only.as_deref().is_some_and(|only| only != name) {
            continue;
        }
        cases += 1;
        // A debug check or an error of the engine is a difference of this case, and the others go on.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| replay(&lines, only.is_some())));
        let difference = match result {
            Ok(result) => result.err(),
            Err(error) => Some(error.downcast_ref::<String>().cloned().or_else(|| error.downcast_ref::<&str>().map(|text| text.to_string())).unwrap_or_default()),
        };
        wrong.extend(difference.map(|difference| format!("{name}: {difference}")));
    }
    assert!(cases > 0, "no case in {file}");
    assert!(wrong.is_empty(), "{} of {cases} cases differ:\n{}", wrong.len(), wrong.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
}
