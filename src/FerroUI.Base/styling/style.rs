use super::theme_candidates::SelectorBound;
use super::{
    DuplicateSetterError, ContainerQuery, ControlTheme, OrSelector, Selector, SelectorMatch, SelectorMatchResult, Setter, StyleBase,
    StyleBaseImpl, StyleBaseImplExt, StyleHostRef, TemplateSelector,
};
use crate::property_store::FrameType;
use crate::{ferro_class, instantiate, FerroObjectImpl, Ref, StyledElement};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Defines a style.
#[repr(C)]
pub struct Style {
    base: StyleBase,
    selector: RefCell<Option<Selector>>,
    /// The selector is in the source of the style (`StyleSource::selector`), and nobody needed it yet.
    has_selector_in_source: Cell<bool>,
    /// What the selector says of the type of the elements it matches, once it is
    /// index-enabled.
    bound: Cell<SelectorBound>,
    index_link: super::selector_candidates::IndexLink,
}

ferro_class!(Style: StyleBase);
crate::ferro_class_info!(Style { new: Style::new });

#[crate::ferro_override]
impl FerroObjectImpl for Style {}

#[crate::ferro_override]
impl StyleBaseImpl for Style {
    fn set_parent(this: &Self, parent: Option<&Ref<StyleBase>>) {
        if let Some(parent) = parent {
            let parent_has_selector = parent.downcast_ref::<Style>().is_some_and(|s| s.own_selector().is_some());
            if parent_has_selector {
                match &*this.own_selector() {
                    None => crate::refuse!(State, return, "Child styles must have a selector."),
                    Some(selector) => selector.validate_nesting_selector(false),
                }
            } else if parent.is::<ControlTheme>() {
                match &*this.own_selector() {
                    None => crate::refuse!(State, return, "Child styles must have a selector."),
                    Some(selector) => selector.validate_nesting_selector(true),
                }
            }
        }

        Self::parent_set_parent(this, parent);
        // Below a container query the style has no type candidate.
        if this.bound.get().type_candidate().is_some() {
            this.index_link.changed();
        }
    }

    /// Returns a string representation of the style.
    fn to_display_string(this: &Self) -> String {
        match &*this.own_selector() {
            Some(selector) => selector.to_string_with_owner(Some(this)),
            None => "Style".to_string(),
        }
    }
}

impl Style {
    /// Creates the class data; see [`FerroObject::construct`](crate::FerroObject::construct).
    pub fn construct() -> Self {
        Self {
            base: StyleBase::construct(),
            selector: RefCell::new(None),
            has_selector_in_source: Cell::new(false),
            bound: Cell::new(SelectorBound::Unknown),
            index_link: Default::default(),
        }
    }

    /// Creates a style without a selector.
    pub fn new() -> Ref<Self> {
        instantiate(Self::construct())
    }

    /// Creates a style with a selector.
    pub fn with_selector(selector: Selector) -> Ref<Self> {
        let style = Self::new();
        style.set_selector(Some(selector));
        style
    }

    /// Creates a style whose selector is built by `selector`.
    pub fn with_selector_fn(selector: impl FnOnce(Option<Selector>) -> Selector) -> Ref<Self> {
        Self::with_selector(selector(None))
    }

    /// A style nested in `parent` that has everything from a table.
    pub(super) fn of_table(source: Rc<dyn super::style_base::StyleSource>, parent: &StyleBase) -> Ref<Self> {
        let style = Self::new();
        style.has_selector_in_source.set(true);
        style.nest_in(parent, source);
        style
    }

    /// The style's selector.
    pub fn selector(&self) -> Option<Selector> {
        self.own_selector().clone()
    }

    #[inline]
    fn own_selector(&self) -> std::cell::Ref<'_, Option<Selector>> {
        if self.has_selector_in_source.get() {
            self.make_selector();
        }
        self.selector.borrow()
    }

    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn make_selector(&self) {
        self.has_selector_in_source.set(false);
        *self.selector.borrow_mut() = self.source().and_then(|source| source.selector());
        self.enable_selector_index();
    }

    pub fn set_selector(&self, value: Option<Selector>) {
        let value = Self::validate_selector(value);
        if let Some(source) = self.source() {
            self.has_selector_in_source.set(false);
            source.selector_changed();
        }
        let previous = self.bound.take();
        if previous.type_candidate().is_some() {
            self.index_link.candidate_changed(true, false);
        }
        *self.selector.borrow_mut() = value;
        self.known().touched();
        if previous != SelectorBound::Unknown {
            self.structure_changed();
        }
        // The style of a class of a host language, which has a type of its own, is one of an application's markup.
        #[cfg(feature = "language-binding")]
        if !std::ptr::eq(self.get_type(), Self::TYPE) {
            self.enable_selector_index();
        }
    }

    /// Enables conservative type indexing for a generated selector. Replacing
    /// the selector automatically returns the style to the ordinary matcher.
    ///
    /// Call it before the style is added to its collection: the collection
    /// counts the style as index-enabled when it is added. A style that is
    /// enabled for the first time while it is already in a collection stays a
    /// candidate for every element until it is added again; one that was
    /// enabled when it was added can be enabled again in place after its
    /// selector was replaced.
    #[doc(hidden)]
    pub fn enable_selector_index(&self) {
        let bound = match self.selector.borrow().as_ref() {
            Some(selector) => match selector.type_candidate() {
                Some(candidate) => SelectorBound::Type(candidate),
                None if selector.begins_with_nesting() => SelectorBound::Parent,
                None => SelectorBound::Unknown,
            },
            None => SelectorBound::Unknown,
        };
        let previous = self.bound.replace(bound);
        if previous != bound {
            let (was, is) = (previous.type_candidate(), bound.type_candidate());
            if was != is {
                self.index_link.candidate_changed(was.is_some(), is.is_some());
            }
            self.structure_changed();
        }
    }

    /// What the index-enabled selector says of the type of the elements it matches.
    pub(super) fn selector_bound(&self) -> SelectorBound {
        self.bound.get()
    }

    pub(super) fn index_link(&self) -> &super::selector_candidates::IndexLink {
        &self.index_link
    }

    /// Whether the selector is index-enabled, whatever the parent is.
    pub(super) fn has_type_candidate(&self) -> bool {
        self.bound.get().type_candidate().is_some()
    }

    pub(super) fn type_candidate(&self) -> Option<super::selector_candidates::TypeCandidate> {
        let candidate = self.bound.get().type_candidate()?;
        // Parent container queries run before the selector's type check.
        if self.parent().is_some_and(|p| p.is::<ContainerQuery>()) {
            return None;
        }
        Some(candidate)
    }

    /// Whether the style, or one below it, may match an element with this style key.
    pub(super) fn may_match(&self, key: &'static crate::TypeInfo) -> bool {
        self.has_children()
            || self.parent().is_some()
            || self.own_selector().as_ref().and_then(Selector::type_candidate).is_none_or(|candidate| candidate.matches(key))
    }

    /// Creates a style with a selector and setters.
    pub fn with_setters(selector: Selector, setters: impl IntoIterator<Item = Rc<Setter>>) -> Ref<Self> {
        let style = Self::with_selector(selector);
        for setter in setters {
            style.add_setter(setter);
        }
        style
    }

    /// As [`try_attach_checked`](Self::try_attach_checked); a duplicate
    /// setter panics with the message of the error.
    #[allow(dead_code)]
    pub(crate) fn try_attach(
        &self,
        target: &StyledElement,
        host: Option<&StyleHostRef>,
        type_: FrameType,
    ) -> SelectorMatchResult {
        match self.try_attach_checked(target, host, type_) {
            Ok(result) => result,
            Err(error) => panic!("{error}"),
        }
    }

    /// Attaches the style to `target` as a style of the tree if it matches, whatever collection
    /// it is in.
    #[doc(hidden)]
    pub fn attach_to(&self, target: &StyledElement) {
        self.try_attach(target, None, FrameType::Style);
    }

    /// Attaches the style to `target` if it matches. A style with two
    /// setters for the same property is an error.
    pub(crate) fn try_attach_checked(
        &self,
        target: &StyledElement,
        host: Option<&StyleHostRef>,
        type_: FrameType,
    ) -> Result<SelectorMatchResult, DuplicateSetterError> {
        let mut result = SelectorMatchResult::NeverThisType;

        if self.has_setters_or_animations() {
            crate::perf_count!(StylesEvaluated);
            let is_host = || host.and_then(StyleHostRef::as_element).is_some_and(|h| std::ptr::eq::<StyledElement>(&**h, target));
            let match_ = self.match_for(target, is_host);

            result = match_.result();

            if match_.is_match() {
                crate::perf_count!(StylesMatched);
                if self.has_source() {
                    self.load_setters();
                    if !self.has_setters_or_animations() {
                        return Ok(result);
                    }
                }
                self.try_attach_instance(target, match_.into_activator(), type_, self.can_share())?;
            }
        }

        Ok(result)
    }

    /// How the style matches `target`, with an activator where that can change. `is_host`: whether the style is in the styles of the
    /// element itself, asked where the style has no selector.
    pub(super) fn match_for(&self, target: &StyledElement, is_host: impl FnOnce() -> bool) -> SelectorMatch {
        let parent = self.parent();
        let parent = parent.as_deref();
        if let Some(selector) = &*self.own_selector() {
            return selector.match_(target, parent, true);
        }
        match parent.and_then(|p| p.downcast_ref::<ContainerQuery>()) {
            _ if !is_host() => SelectorMatch::NEVER_THIS_INSTANCE,
            Some(container) => container.match_for(target, false),
            None => SelectorMatch::ALWAYS_THIS_INSTANCE,
        }
    }

    /// Whether an instance of the style may be given to other elements too.
    fn can_share(&self) -> bool {
        self.own_selector().as_ref().is_none_or(|selector| selector.node::<OrSelector>().is_none())
    }

    fn validate_selector(selector: Option<Selector>) -> Option<Selector> {
        if selector.as_ref().is_some_and(|s| s.node::<TemplateSelector>().is_some()) {
            crate::refuse!(State, return None, "Invalid selector: Template selector must be followed by control selector.");
        }
        selector
    }
}
