use super::activators::{ClassMatch, StyleClassActivator};
use super::selector_candidates::CandidateType;
use super::{Selector, SelectorMatch, SelectorMatchResult, SelectorNode, Style, StyleBase};
use crate::{StyledElement, TypeIdentity, TypeInfo};
use std::any::Any;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

/// A selector that matches a control's type, name and/or style classes.
///
/// This selector is used for both type-based and class/name-based matching:
/// the three kinds of condition are merged into one selector when they are
/// chained.
pub(crate) struct TypeNameAndClassSelector {
    previous: Option<Selector>,
    classes: RefCell<Rc<ClassMatch>>,
    target_type: Option<&'static TypeInfo>,
    /// The class to match, by its identity alone ([`of_identity`](Self::of_identity)): the
    /// selector then has no `target_type` of its own and does not keep the class in the
    /// executable.
    target_identity: Option<&'static TypeIdentity>,
    /// The class to match, by its name alone ([`of_type_name`](Self::of_type_name)): a selector
    /// written as text for a class that is not known yet, which is every class no object of was
    /// made in an application that keeps no tables of types.
    target_name: Option<&'static str>,
    /// The class of `target_identity` or of `target_name`, once it was found initialised.
    identity_type: Cell<Option<&'static TypeInfo>>,
    is_concrete_type: Cell<bool>,
    name: RefCell<Option<String>>,
    /// The style engine was given the name (`engine::names`), which it keeps for the life of the thread.
    name_given: Cell<bool>,
    selector_string: OnceCell<String>,
}

/// The name of a class a selector knows by name, kept for the life of the process: one copy a
/// name, however many selectors name it.
fn class_name(name: &str) -> &'static str {
    static NAMES: std::sync::Mutex<std::collections::BTreeSet<&'static str>> =
        std::sync::Mutex::new(std::collections::BTreeSet::new());
    let mut names = NAMES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    match names.get(name) {
        Some(known) => known,
        None => {
            let kept: &'static str = Box::leak(name.to_owned().into_boxed_str());
            names.insert(kept);
            kept
        }
    }
}

impl TypeNameAndClassSelector {
    fn new(previous: Option<Selector>, target_type: Option<&'static TypeInfo>, is_concrete_type: bool) -> Self {
        Self {
            previous,
            classes: RefCell::new(ClassMatch::new(Rc::from(Vec::new()))),
            target_type,
            target_identity: None,
            target_name: None,
            identity_type: Cell::new(None),
            is_concrete_type: Cell::new(is_concrete_type),
            name: RefCell::new(None),
            name_given: Cell::new(false),
            selector_string: OnceCell::new(),
        }
    }

    pub fn of_type(previous: Option<Selector>, target_type: &'static TypeInfo) -> Self {
        Self::new(previous, Some(target_type), true)
    }

    pub fn is(previous: Option<Selector>, target_type: &'static TypeInfo) -> Self {
        Self::new(previous, Some(target_type), false)
    }

    /// A selector for the class with the identity `identity`: that class exactly, or with
    /// `derived` also the classes derived from it. It matches what [`of_type`](Self::of_type)
    /// and [`is`](Self::is) match with the `TypeInfo` of the class, without naming it.
    pub fn of_identity(previous: Option<Selector>, identity: &'static TypeIdentity, derived: bool) -> Self {
        let mut result = Self::new(previous, None, !derived);
        result.target_identity = Some(identity);
        result
    }

    /// A selector for the class named `name`: that class exactly, or with `derived` also the
    /// classes derived from it. It matches what [`of_type`](Self::of_type) and [`is`](Self::is)
    /// match with the `TypeInfo` of the class, for a class whose `TypeInfo` cannot be looked up
    /// when the selector is made. Two classes of one name are both matched.
    pub fn of_type_name(previous: Option<Selector>, name: &str, derived: bool) -> Self {
        let mut result = Self::new(previous, None, !derived);
        result.target_name = Some(class_name(name));
        result
    }

    pub fn for_name(previous: Option<Selector>, name: &str) -> Self {
        let result = Self::new(previous, None, false);
        result.set_name(name);
        result
    }

    pub fn for_class(previous: Option<Selector>, class_name: &str) -> Self {
        let result = Self::new(previous, None, false);
        result.add_class(class_name);
        result
    }

    /// A node with the same conditions that shares no state with this one.
    pub(super) fn duplicate(&self) -> Self {
        Self {
            previous: self.previous.clone(),
            classes: RefCell::new(self.classes.borrow().clone()),
            target_type: self.target_type,
            target_identity: self.target_identity,
            target_name: self.target_name,
            identity_type: Cell::new(self.identity_type.get()),
            is_concrete_type: Cell::new(self.is_concrete_type.get()),
            name: RefCell::new(self.name.borrow().clone()),
            name_given: Cell::new(false),
            selector_string: OnceCell::new(),
        }
    }

    /// The type this node itself requires, if it requires one.
    pub(super) fn own_candidate_type(&self) -> Option<CandidateType> {
        self.target_identity
            .map(CandidateType::Identity)
            .or_else(|| self.target_name.map(CandidateType::Name))
            .or_else(|| self.target_type.map(CandidateType::Type))
    }

    /// The class a node names by its identity, once the class is initialised.
    fn identity_type(&self) -> Option<&'static TypeInfo> {
        let found = self
            .identity_type
            .get()
            .or_else(|| self.target_identity?.registered_type())
            .or_else(|| TypeInfo::find_by_name(self.target_name?));
        self.identity_type.set(found);
        found
    }

    /// The name of the class this node itself requires.
    fn own_target_name(&self) -> Option<&'static str> {
        let named = self.target_identity.map(TypeIdentity::name).or(self.target_name);
        named.or_else(|| self.target_type.map(TypeInfo::name))
    }

    /// The name of the control to match.
    #[allow(dead_code)]
    pub fn name(&self) -> Option<String> {
        self.name.borrow().clone()
    }

    pub fn set_name(&self, name: &str) {
        *self.name.borrow_mut() = Some(name.to_string());
        self.name_given.set(false);
    }

    /// Gives the name to `give` once: the style engine keeps the names it was given.
    pub(crate) fn give_name(&self, give: impl FnOnce(&str)) {
        if !self.name_given.replace(true) {
            if let Some(name) = self.name.borrow().as_deref() {
                give(name);
            }
        }
    }

    /// Whether the selector matches the target type exactly, as opposed to
    /// the target type and the types derived from it.
    pub fn is_concrete_type(&self) -> bool {
        self.is_concrete_type.get()
    }

    /// The style classes to match.
    #[allow(dead_code)]
    pub fn classes(&self) -> Rc<[String]> {
        self.classes.borrow().names().clone()
    }

    /// The classes to match, with their bits.
    pub(crate) fn class_match(&self) -> Rc<ClassMatch> {
        self.classes.borrow().clone()
    }

    pub fn add_class(&self, name: &str) {
        let mut classes = self.classes.borrow_mut();
        let mut list: Vec<String> = classes.names().to_vec();
        list.push(name.to_string());
        *classes = ClassMatch::new(Rc::from(list));
    }

    /// Tests what does not change while an element is styled, the type and the name: whether the selector has a name,
    /// or the result where they do not match.
    pub(super) fn match_fixed(&self, control: &StyledElement) -> Result<bool, SelectorMatchResult> {
        if let Some(name) = self.target_name {
            let control_type = control.style_key();
            let matches = if self.is_concrete_type() {
                control_type.name() == name
            } else {
                control_type.is_or_derives_from_named(name)
            };
            if !matches {
                return Err(SelectorMatchResult::NeverThisType);
            }
        } else if let Some(identity) = self.target_identity {
            let control_type = control.style_key();
            let matches = if self.is_concrete_type() {
                control_type.identity().is_some_and(|own| std::ptr::eq(own, identity))
            } else {
                control_type.derives_from(identity)
            };
            if !matches {
                return Err(SelectorMatchResult::NeverThisType);
            }
        } else if let Some(target_type) = SelectorNode::target_type(self) {
            let control_type = control.style_key();

            if self.is_concrete_type() {
                if control_type != target_type {
                    return Err(SelectorMatchResult::NeverThisType);
                }
            } else if !target_type.is_assignable_from(control_type) {
                return Err(SelectorMatchResult::NeverThisType);
            }
        }

        let name = self.name.borrow();
        if let Some(name) = &*name {
            if !control.has_name(name) {
                return Err(SelectorMatchResult::NeverThisInstance);
            }
        }
        Ok(name.is_some())
    }

    fn build_selector_string(&self, owner: Option<&Style>) -> String {
        let mut builder = String::new();

        if let Some(previous) = &self.previous {
            builder.push_str(&previous.to_string_with_next(owner, true));
        }

        let target_name =
            self.own_target_name().or_else(|| SelectorNode::target_type(self).map(TypeInfo::name));
        #[cfg(feature = "language-binding")]
        let target_name = target_name.map(name_alone);
        if let Some(target_name) = target_name {
            if self.is_concrete_type() {
                builder.push_str(target_name);
            } else {
                builder.push_str(":is(");
                builder.push_str(target_name);
                builder.push(')');
            }
        }

        if let Some(name) = &*self.name.borrow() {
            builder.push('#');
            builder.push_str(name);
        }

        for c in self.classes.borrow().names().iter() {
            if !c.starts_with(':') {
                builder.push('.');
            }
            builder.push_str(c);
        }

        builder
    }
}

/// The name of a class without what it is in and without its type arguments. A class of a language binding has its whole
/// name (`Shop.Views+Card`), so that a selector by name does not take it for another class.
#[cfg(feature = "language-binding")]
pub(super) fn name_alone(name: &'static str) -> &'static str {
    let name = name.split('[').next().unwrap_or(name);
    name.rsplit(['.', '+']).next().unwrap_or(name)
}

impl SelectorNode for TypeNameAndClassSelector {
    fn in_template(&self) -> bool {
        self.previous.as_ref().is_some_and(Selector::in_template)
    }

    fn is_combinator(&self) -> bool {
        false
    }

    fn target_type(&self) -> Option<&'static TypeInfo> {
        // Deviation (DEVIATIONS.md, Type system): upstream has the type from the start. A class
        // required by its identity is known once it is initialised; before that no element is
        // of the class.
        self.target_type
            .or_else(|| self.identity_type())
            .or_else(|| self.previous.as_ref().and_then(Selector::target_type))
    }

    fn to_string(&self, owner: Option<&Style>) -> String {
        self.selector_string.get_or_init(|| self.build_selector_string(owner)).clone()
    }

    fn evaluate(&self, control: &StyledElement, _parent: Option<&StyleBase>, subscribe: bool) -> SelectorMatch {
        let has_name = match self.match_fixed(control) {
            Ok(has_name) => has_name,
            Err(result) => return SelectorMatch::new(result),
        };

        let classes = self.classes.borrow().clone();
        if !classes.names().is_empty() {
            if subscribe {
                return SelectorMatch::sometimes(StyleClassActivator::new(control, classes));
            }

            if !classes.is_matched_by(&control.classes()) {
                return SelectorMatch::NEVER_THIS_INSTANCE;
            }
        }

        if has_name {
            SelectorMatch::ALWAYS_THIS_INSTANCE
        } else {
            SelectorMatch::ALWAYS_THIS_TYPE
        }
    }

    fn move_previous(&self) -> Option<&Selector> {
        self.previous.as_ref()
    }

    fn move_previous_or_parent(&self) -> Option<&Selector> {
        self.previous.as_ref()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
