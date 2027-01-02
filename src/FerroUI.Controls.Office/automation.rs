//! Automation of controls that draw what is in them: a peer for the control, and one for each of
//! its parts, so that a screen reader finds the shapes of a slide or the tiles of a gallery.

use crate::automation_text::{AutomationText, PartsText};
use ferroui_base::data::core::ValueType;
use ferroui_base::{ferro_class, instantiate, BoxedValue, FerroObjectImpl, ObjectType, Rect, Ref, WeakRef};
use ferroui_controls::automation::peers::{
    AutomationControlType, AutomationPeer, AutomationPeerImpl, AutomationPeerImplExt, ControlAutomationPeer,
    ControlAutomationPeerImpl,
};
use ferroui_controls::automation::provider::{
    install_text_caret_ops, IInvokeProvider, ISelectionItemProvider, ISelectionProvider, ITextProvider, ITextProvider2,
    IValueProvider, ProviderError,
};
use ferroui_controls::automation::{
    AutomationError, ElementNotEnabledError, SelectionItemPatternIdentifiers, SelectionPatternIdentifiers,
};
use ferroui_controls::Control;
use std::cell::{OnceCell, RefCell};
use std::rc::Rc;

/// The handle through which a peer implements a provider contract. The one of the controls crate
/// cannot be used outside of it.
struct Provider<T: ObjectType>(Ref<T>);

macro_rules! conversions {
    ($($name:ident: $provider:ident),* $(,)?) => {
        impl<T: ObjectType> Provider<T> {
            $(
                fn $name(peer: Ref<T>) -> Rc<dyn $provider>
                where
                    Self: $provider,
                {
                    Rc::new(Self(peer))
                }
            )*
        }
    };
}

conversions! {
    as_invoke_provider: IInvokeProvider,
    as_selection_item_provider: ISelectionItemProvider,
    as_selection_provider: ISelectionProvider,
    as_value_provider: IValueProvider,
}

/// What a part of a control is at the moment.
#[derive(Clone, Debug, PartialEq)]
pub struct PartState {
    pub kind: AutomationControlType,
    pub name: String,
    /// What more there is to say, such as the text that describes a picture.
    pub description: Option<String>,
    /// The text in it.
    pub value: Option<String>,
    /// The place in the control.
    pub bounds: Rect,
    /// Nothing for a part that cannot be selected.
    pub is_selected: Option<bool>,
}

/// How a part gets selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartChoice {
    /// Instead of all others.
    Only,
    Add,
    Remove,
}

/// What a control tells about its parts. Each has a key that stays the same as long as the part is
/// there.
pub trait AutomationParts {
    /// The name of the whole control.
    fn name(&self) -> Option<String>;

    /// The parts in a part, or those of the control, in the order in which they are read.
    fn parts(&self, of: Option<u64>) -> Vec<u64>;

    fn state(&self, part: u64) -> Option<PartState>;

    /// Whether several parts can be selected.
    fn selects_several(&self) -> bool {
        false
    }

    /// Selects a part. The result is whether it could be.
    fn choose(&self, _part: u64, _choice: PartChoice) -> bool {
        false
    }

    /// Replaces the text of a part. The result is whether it could be.
    fn set_value(&self, _part: u64, _value: &str) -> bool {
        false
    }

    /// Whether the text of a part can be replaced.
    fn can_set_value(&self, _part: u64) -> bool {
        false
    }

    fn bring_into_view(&self, _part: u64) {}

    /// The text of the whole control, when there is one that can be read letter by letter.
    fn text(&self) -> Option<Rc<dyn AutomationText>> {
        None
    }
}

/// The automation peer of a control that draws its parts.
#[repr(C)]
pub struct PartsAutomationPeer {
    base: ControlAutomationPeer,
    kind: AutomationControlType,
    parts: Rc<dyn AutomationParts>,
    /// The peers that were asked for, of those parts that are still there.
    peers: RefCell<Vec<Ref<PartAutomationPeer>>>,
    /// The parts and the selected ones, as the client was told.
    told: RefCell<(Vec<u64>, Vec<u64>)>,
    text: OnceCell<Option<Rc<PartsText>>>,
}

ferro_class!(PartsAutomationPeer: ControlAutomationPeer);
ferroui_base::ferro_class_info!(PartsAutomationPeer {
    interfaces: [Rc<dyn ISelectionProvider> => Provider::as_selection_provider],
});

#[ferroui_base::ferro_override]
impl FerroObjectImpl for PartsAutomationPeer {}
#[ferroui_base::ferro_override]
impl ControlAutomationPeerImpl for PartsAutomationPeer {}
#[ferroui_base::ferro_override]
impl AutomationPeerImpl for PartsAutomationPeer {
    fn get_automation_control_type_core(this: &Self) -> AutomationControlType {
        this.kind
    }

    fn get_name_core(this: &Self) -> Option<String> {
        Self::parent_get_name_core(this).filter(|name| !name.is_empty()).or_else(|| this.parts.name())
    }

    fn is_content_element_core(_this: &Self) -> bool {
        true
    }

    fn is_control_element_core(_this: &Self) -> bool {
        true
    }

    fn get_or_create_children_core(this: &Self) -> Rc<Vec<Ref<AutomationPeer>>> {
        Rc::new(this.peers_in(None))
    }

    fn get_provider_core(this: &Self, provider_type: ValueType) -> Option<BoxedValue> {
        if provider_type == ValueType::of::<Rc<dyn ISelectionProvider>>() && !this.has_selection() {
            return None;
        }
        if provider_type == ValueType::of::<Rc<dyn ITextProvider>>() {
            let text: Rc<dyn ITextProvider> = this.text()?;
            return Some(Rc::new(text));
        }
        if provider_type == ValueType::of::<Rc<dyn ITextProvider2>>() {
            let text: Rc<dyn ITextProvider2> = this.text()?;
            return Some(Rc::new(text));
        }
        Self::parent_get_provider_core(this, provider_type)
    }
}

impl PartsAutomationPeer {
    pub fn new(owner: &Control, kind: AutomationControlType, parts: Rc<dyn AutomationParts>) -> Ref<Self> {
        let this = instantiate(Self {
            base: ControlAutomationPeer::construct(owner),
            kind,
            parts,
            peers: RefCell::default(),
            told: RefCell::default(),
            text: OnceCell::new(),
        });
        *this.told.borrow_mut() = this.parts_now();
        // A bridge asks whether there is text when it wraps the peer.
        this.text();
        this
    }

    /// The parts and the selected ones.
    fn parts_now(&self) -> (Vec<u64>, Vec<u64>) {
        let parts = self.parts.parts(None);
        let selected = parts.iter().copied().filter(|part| self.is_selected(*part)).collect();
        (parts, selected)
    }

    /// Tells the client, when there is one, that the parts of a control or the selected ones are
    /// others now.
    pub fn refresh(control: &Control) {
        let peer = ControlAutomationPeer::from_element(control).and_then(|peer| peer.cast::<Self>());
        if let Some(peer) = peer {
            peer.tell();
        }
    }

    fn tell(&self) {
        let (parts, selected) = self.parts_now();
        let (old_parts, old_selected) = self.told.replace((parts.clone(), selected.clone()));
        if old_parts != parts {
            self.forget_lost();
            self.raise_children_changed_event();
        }
        if old_selected == selected {
            return;
        }
        for (one, other, value) in [(&old_selected, &selected, false), (&selected, &old_selected, true)] {
            for part in one.iter().filter(|part| !other.contains(part)) {
                let peer = self.peers.borrow().iter().find(|peer| peer.part == *part).cloned();
                if let Some(peer) = peer {
                    peer.raise_property_changed_event(
                        SelectionItemPatternIdentifiers::is_selected_property(),
                        Some(Rc::new(!value) as BoxedValue),
                        Some(Rc::new(value) as BoxedValue),
                    );
                }
            }
        }
        self.raise_property_changed_event(SelectionPatternIdentifiers::selection_property(), None, None);
    }

    fn text(&self) -> Option<Rc<PartsText>> {
        let text = self.text.get_or_init(|| {
            let source = self.parts.text()?;
            // The caret gets to screen readers this way.
            install_text_caret_ops();
            Some(PartsText::new(&self.to_ref(), source))
        });
        text.clone()
    }

    pub(crate) fn peer_of_part(&self, part: u64) -> Ref<AutomationPeer> {
        self.peer_of(part, None).upcast()
    }

    fn forget_lost(&self) {
        let peers = self.peers.take();
        let left = peers.into_iter().filter(|peer| self.parts.state(peer.part).is_some()).collect();
        *self.peers.borrow_mut() = left;
    }

    fn is_selected(&self, part: u64) -> bool {
        self.parts.state(part).is_some_and(|state| state.is_selected == Some(true))
    }

    fn has_selection(&self) -> bool {
        self.parts
            .parts(None)
            .iter()
            .any(|part| self.parts.state(*part).is_some_and(|state| state.is_selected.is_some()))
    }

    fn peers_in(&self, part: Option<u64>) -> Vec<Ref<AutomationPeer>> {
        self.parts.parts(part).into_iter().map(|child| self.peer_of(child, part).upcast()).collect()
    }

    fn peer_of(&self, part: u64, parent: Option<u64>) -> Ref<PartAutomationPeer> {
        if let Some(peer) = self.peers.borrow().iter().find(|peer| peer.part == part) {
            return peer.clone();
        }
        let peer = instantiate(PartAutomationPeer {
            base: AutomationPeer::construct(),
            owner: self.to_ref().downgrade(),
            part,
            parent,
        });
        self.peers.borrow_mut().push(peer.clone());
        peer
    }
}

impl ISelectionProvider for Provider<PartsAutomationPeer> {
    fn peer(&self) -> Ref<AutomationPeer> {
        self.0.clone().upcast()
    }

    fn can_select_multiple(&self) -> bool {
        self.0.parts.selects_several()
    }

    fn is_selection_required(&self) -> bool {
        false
    }

    fn get_selection(&self) -> Vec<Ref<AutomationPeer>> {
        let parts = self.0.parts.parts(None).into_iter().filter(|part| self.0.is_selected(*part));
        parts.map(|part| self.0.peer_of(part, None).upcast()).collect()
    }
}

/// The automation peer of a part of a control.
#[repr(C)]
pub struct PartAutomationPeer {
    base: AutomationPeer,
    owner: WeakRef<PartsAutomationPeer>,
    part: u64,
    parent: Option<u64>,
}

ferro_class!(PartAutomationPeer: AutomationPeer);
ferroui_base::ferro_class_info!(PartAutomationPeer {
    interfaces: [
        Rc<dyn IInvokeProvider> => Provider::as_invoke_provider,
        Rc<dyn ISelectionItemProvider> => Provider::as_selection_item_provider,
        Rc<dyn IValueProvider> => Provider::as_value_provider,
    ],
});

#[ferroui_base::ferro_override]
impl FerroObjectImpl for PartAutomationPeer {}
#[ferroui_base::ferro_override]
impl AutomationPeerImpl for PartAutomationPeer {
    fn bring_into_view_core(this: &Self) {
        if let Some(owner) = this.owner.upgrade() {
            owner.parts.bring_into_view(this.part);
        }
    }

    fn get_accelerator_key_core(_this: &Self) -> Option<String> {
        None
    }

    fn get_access_key_core(_this: &Self) -> Option<String> {
        None
    }

    fn get_automation_control_type_core(this: &Self) -> AutomationControlType {
        this.state().map_or(AutomationControlType::Custom, |state| state.kind)
    }

    fn get_automation_id_core(_this: &Self) -> Option<String> {
        None
    }

    fn get_bounding_rectangle_core(this: &Self) -> Rect {
        let (Some(owner), Some(state)) = (this.control(), this.state()) else { return Rect::default() };
        let Some(root) = owner.visual_root() else { return Rect::default() };
        owner.transform_to_visual(&root).map_or_else(Rect::default, |to_root| state.bounds.transform_to_aabb(to_root))
    }

    fn get_or_create_children_core(this: &Self) -> Rc<Vec<Ref<AutomationPeer>>> {
        Rc::new(this.owner.upgrade().map(|owner| owner.peers_in(Some(this.part))).unwrap_or_default())
    }

    fn get_class_name_core(this: &Self) -> String {
        format!("{:?}", this.get_automation_control_type())
    }

    fn get_labeled_by_core(_this: &Self) -> Option<Ref<AutomationPeer>> {
        None
    }

    fn get_name_core(this: &Self) -> Option<String> {
        this.state().map(|state| state.name)
    }

    fn get_full_description_core(this: &Self) -> Option<String> {
        this.state()?.description
    }

    fn get_parent_core(this: &Self) -> Option<Ref<AutomationPeer>> {
        let owner = this.owner.upgrade()?;
        let peer = this.parent.and_then(|parent| owner.peers.borrow().iter().find(|peer| peer.part == parent).cloned());
        Some(peer.map_or_else(|| owner.clone().upcast(), |peer| peer.upcast()))
    }

    fn has_keyboard_focus_core(this: &Self) -> bool {
        this.control().is_some_and(|control| control.is_focused()) && this.is_chosen()
    }

    fn is_content_element_core(_this: &Self) -> bool {
        true
    }

    fn is_control_element_core(_this: &Self) -> bool {
        true
    }

    fn is_enabled_core(this: &Self) -> bool {
        this.control().is_some_and(|control| control.is_effectively_enabled())
    }

    fn is_keyboard_focusable_core(this: &Self) -> bool {
        this.state().is_some_and(|state| state.is_selected.is_some())
    }

    fn set_focus_core(this: &Self) {
        if let Some(control) = this.control() {
            control.focus();
        }
        this.choose(PartChoice::Only);
    }

    fn show_context_menu_core(_this: &Self) -> bool {
        false
    }

    fn try_set_parent(_this: &Self, _parent: Option<Ref<AutomationPeer>>) -> bool {
        false
    }

    fn is_element_available_core(this: &Self) -> bool {
        this.control().is_some() && this.state().is_some()
    }

    fn get_provider_core(this: &Self, provider_type: ValueType) -> Option<BoxedValue> {
        let state = this.state()?;
        let is_button = state.kind == AutomationControlType::Button;
        let is_there = if provider_type == ValueType::of::<Rc<dyn ISelectionItemProvider>>() {
            state.is_selected.is_some()
        } else if provider_type == ValueType::of::<Rc<dyn IValueProvider>>() {
            state.value.is_some()
        } else {
            is_button || provider_type != ValueType::of::<Rc<dyn IInvokeProvider>>()
        };
        is_there.then(|| Self::parent_get_provider_core(this, provider_type)).flatten()
    }
}

impl PartAutomationPeer {
    pub(crate) fn part(&self) -> u64 {
        self.part
    }

    fn control(&self) -> Option<Ref<Control>> {
        self.owner.upgrade().and_then(|owner| owner.try_owner())
    }

    fn state(&self) -> Option<PartState> {
        self.owner.upgrade()?.parts.state(self.part)
    }

    fn is_chosen(&self) -> bool {
        self.state().is_some_and(|state| state.is_selected == Some(true))
    }

    fn choose(&self, choice: PartChoice) -> bool {
        self.owner.upgrade().is_some_and(|owner| owner.parts.choose(self.part, choice))
    }

    fn try_choose(&self, choice: PartChoice) -> Result<(), AutomationError> {
        self.ensure_enabled()?;
        match self.choose(choice) {
            true => Ok(()),
            false => Err(AutomationError::InvalidOperation("The part cannot be selected.".to_owned())),
        }
    }
}

impl IInvokeProvider for Provider<PartAutomationPeer> {
    fn peer(&self) -> Ref<AutomationPeer> {
        self.0.clone().upcast()
    }

    fn invoke(&self) -> Result<(), ElementNotEnabledError> {
        self.0.ensure_enabled()?;
        self.0.choose(PartChoice::Only);
        Ok(())
    }
}

impl ISelectionItemProvider for Provider<PartAutomationPeer> {
    fn peer(&self) -> Ref<AutomationPeer> {
        self.0.clone().upcast()
    }

    fn is_selected(&self) -> bool {
        self.0.is_chosen()
    }

    fn selection_container(&self) -> Option<Rc<dyn ISelectionProvider>> {
        self.0.owner.upgrade().map(Provider::as_selection_provider)
    }

    fn add_to_selection(&self) -> Result<(), AutomationError> {
        self.0.try_choose(PartChoice::Add)
    }

    fn remove_from_selection(&self) -> Result<(), AutomationError> {
        self.0.try_choose(PartChoice::Remove)
    }

    fn select(&self) -> Result<(), AutomationError> {
        self.0.try_choose(PartChoice::Only)
    }
}

impl IValueProvider for Provider<PartAutomationPeer> {
    fn peer(&self) -> Ref<AutomationPeer> {
        self.0.clone().upcast()
    }

    fn is_read_only(&self) -> bool {
        !self.0.owner.upgrade().is_some_and(|owner| owner.parts.can_set_value(self.0.part))
    }

    fn value(&self) -> Option<String> {
        self.0.state()?.value
    }

    fn set_value(&self, value: Option<&str>) -> Result<(), ProviderError> {
        let owner = self.0.owner.upgrade();
        match owner.is_some_and(|owner| owner.parts.set_value(self.0.part, value.unwrap_or_default())) {
            true => Ok(()),
            false => Err("The text cannot be changed.".into()),
        }
    }
}
