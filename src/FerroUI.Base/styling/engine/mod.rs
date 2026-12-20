//! The style engine: what styles give an element is a state that all elements like it share.
//!
//! - [`names`]: classes as bits, element names as numbers.
//! - [`compile`]: a selector against an element, with the condition under which it holds as a formula over classes.
//! - [`set`]: the rules an element matches, the states of such a set (which rules are on, and the value of each
//!   property), and what changes between two states.
//! - This file: the sets by what elements have in common ([`Key`]), and how they are made from the styles.
//! - `property_store::style_part`: the state of one element, and going from one state to another.
//!
//! A set is made once for a key and holds for the generation of the styles: any change of a style, a selector, a
//! collection or a setter that a set was made from begins a new one ([`touched`]). Elements keep the sets they have, as
//! they keep the frames of their styles; the styling system tells them when to look again.
//!
//! What a set can not express (a selector that looks at other elements, an animation, a setter of a direct property) is
//! applied with a frame of its own for each style, `StyleInstance`. Both can be at one element, for different kinds of
//! frames.

mod compile;
mod names;
mod set;

pub(crate) use names::{class_bit, epoch as names_epoch, Mask};
pub(crate) use set::{is_on, Change, Edge, EntryKind, StateRef, StyleSet, Winner};

use super::activators::StyleClassActivator;
use super::{
    ContainerQuery, ControlTheme, IStyle, SelectorMatchResult, Setter, SetterValue, Style, StyleBase, StyleCandidates,
    StyleHostRef, Styles,
};
use crate::controls::Classes;
use crate::data::BindingPriority;
use crate::property_store::{FramePriority, FrameType};
use crate::{FerroObject, Ref, StyledElement, TypeInfo};
use compile::{ClassTest, Open};
use rustc_hash::FxHashMap;
use set::{Rule, RuleEntry};
use smallvec::SmallVec;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What the elements of one set have in common: all that the selectors of their rules read of them, and where their
/// rules come from.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    style_key: usize,
    class: usize,
    name: u32,
    parent_name: u32,
    parent_key: usize,
    /// The numbers of the themes, 0 for none or one that is not asked for.
    theme: u32,
    parent_theme: u32,
    /// The kinds of rules asked for, a bit for each, and whether the last host is the element.
    asked: u32,
    /// The collections of the hosts, the outermost first.
    hosts: SmallVec<[u32; 6]>,
}

enum Found {
    /// The set, `None` where no rule matches.
    Set(Option<Rc<StyleSet>>),
    /// The rules are applied one by one.
    OneByOne,
}

impl Clone for Found {
    fn clone(&self) -> Self {
        match self {
            Found::Set(set) => Found::Set(set.clone()),
            Found::OneByOne => Found::OneByOne,
        }
    }
}

type Foreign = (Rc<dyn IStyle>, Rc<Vec<Rc<dyn IStyle>>>);

#[derive(Default)]
struct Engine {
    generation: (u32, u32, u32),
    sets: FxHashMap<Key, Found>,
    /// The sets by their rules: equal rules are one set.
    by_rules: FxHashMap<usize, SmallVec<[Rc<StyleSet>; 1]>>,
    rules: FxHashMap<(usize, u8), SmallVec<[Rc<Rule>; 1]>>,
    /// Styles that say nothing of their changes, with the children a set was made from.
    foreign: Vec<Foreign>,
}

crate::ferro_thread_local! {
    static ENGINE: RefCell<Engine> = RefCell::new(Engine::default());
    static GENERATION: Cell<u32> = const { Cell::new(1) };
    static NUMBER: Cell<u32> = const { Cell::new(0) };
    static ENABLED: Cell<bool> = const { Cell::new(true) };
}

/// Whether states are shared. Off, every style of an element has a frame.
#[inline]
pub(crate) fn is_enabled() -> bool {
    ENABLED.with(Cell::get)
}

#[cfg(any(test, feature = "testing"))]
pub(crate) fn enable(value: bool) {
    ENABLED.with(|enabled| enabled.set(value));
}

/// The mark of a collection or a style that a set was made from.
#[derive(Default)]
pub(crate) struct Known {
    number: Cell<u32>,
    is_marked: Cell<bool>,
}

impl Known {
    /// Something of it changed: sets made from it are not given out again.
    #[inline]
    pub(crate) fn touched(&self) {
        if self.is_marked.get() {
            touched();
        }
    }

    #[inline]
    pub(super) fn is_marked(&self) -> bool {
        self.is_marked.get()
    }

    fn mark(&self) -> bool {
        !self.is_marked.replace(true)
    }

    fn number(&self) -> u32 {
        if self.number.get() == 0 {
            self.number.set(NUMBER.with(|number| {
                number.set(number.get() + 1);
                number.get()
            }));
        }
        self.number.get()
    }
}

impl Drop for Known {
    fn drop(&mut self) {
        // The sets hold its setters.
        self.touched();
    }
}

#[cold]
fn touched() {
    let _ = GENERATION.try_with(|generation| generation.set(generation.get().wrapping_add(1)));
    let _ = ENGINE.try_with(|engine| {
        // While a set is made the generation alone says that what is there is old.
        let old = engine.try_borrow_mut().ok().map(|mut engine| std::mem::take(&mut *engine));
        if let Some(old) = old {
            old.forget();
        }
    });
}

fn generation() -> (u32, u32, u32) {
    (GENERATION.with(Cell::get), super::setter::setters_version(), crate::property_store::metadata_generation())
}

impl Engine {
    /// Cuts the links between sets, which hold each other.
    fn forget(self) {
        self.by_rules.values().flatten().for_each(|set| set.forget());
    }

    /// The set with these rules, weakest first; `None` without a rule.
    fn set_of(&mut self, mut rules: Vec<Rc<Rule>>, class: &'static TypeInfo) -> Option<Rc<StyleSet>> {
        if rules.is_empty() {
            return None;
        }
        rules.sort_by_key(|rule| std::cmp::Reverse(rule.rank));
        let hash = rules.iter().fold(class as *const TypeInfo as usize, |hash, rule| {
            hash.rotate_left(5) ^ Rc::as_ptr(rule) as usize
        });
        let known = self.by_rules.entry(hash).or_default();
        if let Some(set) = known.iter().find(|set| std::ptr::eq(set.class, class) && set.same_rules(&rules)) {
            return Some(set.clone());
        }
        let set = StyleSet::new(rules, class);
        known.push(set.clone());
        Some(set)
    }
}

/// Runs `work` with the sets of the generation that is now.
fn with_engine<R>(work: impl FnOnce(&mut Engine) -> R) -> R {
    let old = ENGINE.with(|engine| {
        let mut engine = engine.borrow_mut();
        let now = generation();
        let is_old = engine.generation != now
            || engine.foreign.iter().any(|(style, children)| !Rc::ptr_eq(&style.children(), children));
        is_old.then(|| std::mem::replace(&mut *engine, Engine { generation: now, ..Engine::default() }))
    });
    if let Some(old) = old {
        old.forget();
    }
    ENGINE.with(|engine| work(&mut engine.borrow_mut()))
}

/// The kinds of rules an element asks for.
#[derive(Clone, Copy)]
pub(crate) struct Asked {
    pub theme: bool,
    pub parent_theme: bool,
    pub styles: bool,
}

/// The rules of `element`, from its theme, the theme of its templated parent and the styles of `hosts` (the outermost
/// first): a set, `None` without one, or `Err` when they are applied one by one.
pub(crate) fn find(
    element: &StyledElement,
    asked: Asked,
    theme: Option<&Ref<ControlTheme>>,
    parent_theme: Option<&Ref<ControlTheme>>,
    hosts: &[StyleHostRef],
) -> Result<Option<Rc<StyleSet>>, ()> {
    let mut key = key(element, asked, theme, parent_theme, hosts);
    if let Some(found) = with_engine(|engine| engine.sets.get(&key).cloned()) {
        return match found {
            Found::Set(set) => Ok(set),
            Found::OneByOne => Err(()),
        };
    }
    let before = generation();
    let mut making = Making { element, rules: Vec::new(), foreign: Vec::new() };
    let made = making.all(theme, parent_theme, hosts);
    // A selector that was met for the first time may name this element.
    key.name = element_name(element);
    key.parent_name = parent(element).map_or(0, |parent| element_name(&parent));
    if generation() != before || element.style_key() as *const TypeInfo as usize != key.style_key {
        // Code of a style ran and changed one, or the key of the element: the next element asks again.
        return Err(());
    }
    with_engine(|engine| {
        let found = match made {
            Ok(()) => Found::Set(engine.set_of(making.rules, element.get_type())),
            Err(Open) => Found::OneByOne,
        };
        for foreign in making.foreign {
            if !engine.foreign.iter().any(|(known, _)| Rc::ptr_eq(known, &foreign.0)) {
                engine.foreign.push(foreign);
            }
        }
        if engine.sets.len() >= 8192 {
            engine.sets.clear();
        }
        engine.sets.insert(key, found.clone());
        match found {
            Found::Set(set) => Ok(set),
            Found::OneByOne => Err(()),
        }
    })
}

#[inline]
fn element_name(element: &StyledElement) -> u32 {
    element.with_name(|name| name.map_or(0, names::element_name))
}

#[inline]
fn parent(element: &StyledElement) -> Option<Ref<StyledElement>> {
    element.templated_parent().and_then(|parent| parent.cast::<StyledElement>())
}

fn key(
    element: &StyledElement,
    asked: Asked,
    theme: Option<&Ref<ControlTheme>>,
    parent_theme: Option<&Ref<ControlTheme>>,
    hosts: &[StyleHostRef],
) -> Key {
    let (parent_key, parent_name) = match parent(element) {
        Some(parent) => (parent.style_key() as *const TypeInfo as usize, element_name(&parent)),
        None => (0, 0),
    };
    let is_own = hosts.last().and_then(StyleHostRef::as_element).is_some_and(|host| std::ptr::eq::<StyledElement>(&**host, element));
    let number = |theme: Option<&Ref<ControlTheme>>| theme.map_or(0, |theme| theme.known().number());
    Key {
        style_key: element.style_key() as *const TypeInfo as usize,
        class: element.get_type() as *const TypeInfo as usize,
        name: element_name(element),
        parent_name,
        parent_key,
        theme: number(theme),
        parent_theme: number(parent_theme),
        asked: u32::from(asked.theme) | u32::from(asked.parent_theme) << 1 | u32::from(asked.styles) << 2 | u32::from(is_own) << 3,
        hosts: hosts.iter().map(|host| host.styles().known().number()).collect(),
    }
}

/// Marks a style and what is nested in it: a change of any of them is a change of the sets.
pub(super) fn mark(style: &dyn IStyle) {
    if let Some(object) = style.as_object() {
        if let Some(styles) = object.downcast_ref::<Styles>() {
            return mark_all(styles);
        }
        if let Some(base) = object.downcast_ref::<StyleBase>() {
            base.known().mark();
            if !base.has_children() {
                return;
            }
        }
    }
    style.children().iter().for_each(|child| mark(&**child));
}

/// Marks a collection. One that is marked already has every style marked, for each style that came to it since made it
/// say so.
fn mark_all(styles: &Styles) {
    if styles.known().mark() {
        styles.snapshot().iter().for_each(|style| mark(&**style));
    }
}

/// Collects the rules of an element, in the order their frames would be added in.
struct Making<'a> {
    element: &'a StyledElement,
    rules: Vec<Rc<Rule>>,
    foreign: Vec<Foreign>,
}

impl Making<'_> {
    fn all(
        &mut self,
        theme: Option<&Ref<ControlTheme>>,
        parent_theme: Option<&Ref<ControlTheme>>,
        hosts: &[StyleHostRef],
    ) -> Result<(), Open> {
        if let Some(theme) = theme {
            self.theme(theme, FrameType::Theme, &mut Vec::new())?;
        }
        if let Some(theme) = parent_theme {
            self.theme(theme, FrameType::TemplatedParentTheme, &mut Vec::new())?;
        }
        for host in hosts {
            let styles = host.styles();
            mark_all(&styles);
            self.candidates(styles.candidates(self.element), Some(host), FrameType::Style)?;
        }
        Ok(())
    }

    /// `StyledElement::apply_control_theme_visited`.
    fn theme(&mut self, theme: &ControlTheme, type_: FrameType, visited: &mut Vec<usize>) -> Result<(), Open> {
        let address = theme as *const ControlTheme as usize;
        if visited.contains(&address) {
            return Ok(());
        }
        visited.push(address);
        theme.known().mark();
        if let Some(based_on) = theme.based_on() {
            self.theme(&based_on, type_, visited)?;
        }
        let target = theme.target_type().ok_or(Open)?;
        if type_ == FrameType::Theme
            && theme.has_setters_or_animations()
            && target.is_assignable_from(self.element.style_key())
        {
            self.rule(theme, type_, None)?;
        }
        if theme.has_children() {
            theme.children().snapshot().iter().for_each(|child| mark(&**child));
            self.candidates(theme.children().candidates(self.element), None, type_)?;
        }
        Ok(())
    }

    fn candidates(
        &mut self,
        styles: StyleCandidates<'_>,
        host: Option<&StyleHostRef>,
        type_: FrameType,
    ) -> Result<(), Open> {
        for style in styles {
            self.style(&style, host, type_)?;
        }
        Ok(())
    }

    /// `StyledElement::apply_style`.
    fn style(&mut self, style: &Rc<dyn IStyle>, host: Option<&StyleHostRef>, type_: FrameType) -> Result<(), Open> {
        let Some(object) = style.as_object() else {
            let children = style.children();
            self.foreign.push((style.clone(), children.clone()));
            children.iter().for_each(|child| mark(&**child));
            return self.candidates(style.children_for_target(self.element), host, type_);
        };
        if let Some(own) = object.downcast_ref::<Style>() {
            self.own_style(own, host, type_)?;
            if !own.has_children() {
                return Ok(());
            }
        } else if let Some(query) = object.downcast_ref::<ContainerQuery>() {
            return if query.has_children() { Err(Open) } else { Ok(()) };
        }
        self.candidates(style.children_for_target(self.element), host, type_)
    }

    /// `Style::try_attach_checked`.
    fn own_style(&mut self, style: &Style, host: Option<&StyleHostRef>, type_: FrameType) -> Result<(), Open> {
        if !style.has_setters_or_animations() {
            return Ok(());
        }
        let parent = style.parent();
        let (result, when) = match style.selector() {
            Some(selector) => compile::evaluate(&selector, self.element, false, parent.as_deref())?,
            None => {
                let is_host = host.and_then(StyleHostRef::as_element).is_some_and(|host| std::ptr::eq::<StyledElement>(&**host, self.element));
                if !is_host {
                    return Ok(());
                }
                if parent.is_some_and(|parent| parent.is::<ContainerQuery>()) {
                    return Err(Open);
                }
                (SelectorMatchResult::AlwaysThisInstance, None)
            }
        };
        if result < SelectorMatchResult::Sometimes {
            return Ok(());
        }
        self.rule(style, type_, when)
    }

    fn rule(&mut self, style: &StyleBase, type_: FrameType, when: Option<compile::When>) -> Result<(), Open> {
        style.load_setters();
        if !style.has_setters_or_animations() {
            return Ok(());
        }
        let place = (style as *const StyleBase as usize, type_ as u8);
        let known = with_engine(|engine| {
            let known = engine.rules.get(&place)?;
            known.iter().find(|rule| rule.when == when).cloned()
        });
        let rule = match known {
            Some(rule) => rule,
            None => {
                let rule = Rc::new(make_rule(style, type_, when)?);
                with_engine(|engine| engine.rules.entry(place).or_default().push(rule.clone()));
                rule
            }
        };
        self.rules.push(rule);
        Ok(())
    }
}

fn make_rule(style: &StyleBase, type_: FrameType, when: Option<compile::When>) -> Result<Rule, Open> {
    style.watch_setters();
    if style.has_animations() {
        return Err(Open);
    }
    let mut entries: Vec<RuleEntry> = Vec::new();
    for setter in style.setters().snapshot().iter() {
        let (property, kind) = match setter.clone().shared_entry() {
            Some(entry) => {
                let property = entry.property();
                let value = entry.get_value_boxed().ok_or(Open)?;
                let plain = value.value_type_id() == property.property_type()
                    && !property.inherits()
                    && property.notifying().is_none()
                    && !property.styled_codec().has_coercion();
                (property, EntryKind::Shared { entry, value, plain })
            }
            None => {
                let setter = setter.clone().as_shared_setter().ok_or(Open)?;
                let property = setter.property().ok_or(Open)?;
                let is_own = !matches!(setter.value(), None | Some(SetterValue::Value(_)))
                    && !property.is_direct()
                    && setter.target().is_none()
                    && crate::ClassBindingManager::is_classes_binding_property(property).is_none();
                if !is_own {
                    return Err(Open);
                }
                (property, EntryKind::Own(setter))
            }
        };
        if entries.iter().any(|known| known.property.id() == property.id()) {
            // The error is that of the frame.
            return Err(Open);
        }
        entries.push(RuleEntry { property, kind });
    }
    let priority = if when.is_some() { BindingPriority::StyleTrigger } else { BindingPriority::Style };
    Ok(Rule {
        style: style.to_ref().downgrade(),
        type_,
        priority,
        rank: FramePriority::new(priority, type_),
        when,
        entries: entries.into(),
    })
}

/// The rules of both: one kind of frames is added to an element that has others.
pub(crate) fn union(one: Option<Rc<StyleSet>>, other: Option<Rc<StyleSet>>) -> Option<Rc<StyleSet>> {
    let (Some(one), Some(other)) = (&one, &other) else { return one.or(other) };
    if let Some(known) = one.known_with(other) {
        return Some(known);
    }
    let rules = one.rules.iter().chain(other.rules.iter()).cloned().collect();
    let set = with_engine(|engine| engine.set_of(rules, one.class)).expect("there are rules");
    one.remember_with(other, set.clone());
    Some(set)
}

/// The set without the rules of a kind.
pub(crate) fn without(set: &Rc<StyleSet>, type_: FrameType) -> Option<Rc<StyleSet>> {
    if let Some(known) = set.known_without(type_) {
        return known;
    }
    let rules = set.rules.iter().filter(|rule| rule.type_ != type_).cloned().collect();
    let rest = with_engine(|engine| engine.set_of(rules, set.class));
    if !rest.as_ref().is_some_and(|rest| Rc::ptr_eq(rest, set)) {
        set.remember_without(type_, rest.clone());
    }
    rest
}

/// The set without the rules of some styles.
pub(crate) fn without_styles(set: &Rc<StyleSet>, styles: &[Ref<StyleBase>]) -> Option<Rc<StyleSet>> {
    let goes = |rule: &Rc<Rule>| styles.iter().any(|style| rule.style.points_to(style));
    if !set.rules.iter().any(goes) {
        return Some(set.clone());
    }
    let rules = set.rules.iter().filter(|rule| !goes(rule)).cloned().collect();
    with_engine(|engine| engine.set_of(rules, set.class))
}

/// The state of an element in a set, by its classes and those of the templated parent the set was applied with.
pub(crate) fn state(set: &Rc<StyleSet>, owner: &FerroObject, parent: Option<&Classes>) -> StateRef {
    let own = owner.downcast_ref::<StyledElement>().and_then(StyledElement::classes_if_created);
    let (own_mask, own_exact) = own.map_or((0, false), Classes::mask);
    let (parent_mask, parent_exact) = if set.parent != 0 || set.exact { parent.map_or((0, false), Classes::mask) } else { (0, false) };
    let has = |is_parent: bool, test: &ClassTest| {
        let classes = if is_parent { parent } else { own };
        classes.is_some_and(|classes| StyleClassActivator::are_classes_matching(&classes.snapshot(), &test.names))
    };
    set.state(own_mask, parent_mask, own_exact || parent_exact, &has)
}
