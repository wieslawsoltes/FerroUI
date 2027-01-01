use super::{
    AutomationControlType, AutomationPeer, AutomationPeerImpl, AutomationPeerImplExt, ControlAutomationPeer, ControlAutomationPeerImpl,
};
use crate::automation::provider::{
    install_text_caret_ops, ITextProvider, ITextProvider2, IValueProvider, ProviderError, ProviderAdapter,
};
use crate::automation::{ElementNotEnabledError, ValuePatternIdentifiers};
use crate::TextBox;
use ferroui_base::{
    ferro_class, instantiate, BoxedValue, FerroObjectImpl, FerroObjectImplExt, FerroPropertyChangedEventArgs, Ref,
};
use ferroui_base::data::core::ValueType;
use std::rc::Rc;

/// An automation peer which represents a [`TextBox`].
#[repr(C)]
pub struct TextBoxAutomationPeer {
    base: ControlAutomationPeer,
}

ferro_class! {
    TextBoxAutomationPeer: ControlAutomationPeer, virtuals TextBoxAutomationPeerImpl: ControlAutomationPeerImpl {
        /// Called when a property of the owning text box has changed.
        fn owner_property_changed(this, e: &FerroPropertyChangedEventArgs<'_>);
    }
}
ferroui_base::ferro_class_info!(TextBoxAutomationPeer {
    interfaces: [
        Rc<dyn IValueProvider> => ProviderAdapter::as_value_provider,
        Rc<dyn ITextProvider> => ProviderAdapter::as_text_provider,
        Rc<dyn ITextProvider2> => ProviderAdapter::as_text_provider2,
    ]
});

#[ferroui_base::ferro_override]
impl FerroObjectImpl for TextBoxAutomationPeer {
    fn constructed(this: &Self) {
        Self::parent_constructed(this);
        // The caret of the text box reaches a native screen reader (#430).
        install_text_caret_ops();

        let weak = this.to_ref().downgrade();
        this.owner().property_changed(move |e| {
            if let Some(this) = weak.upgrade() {
                this.owner_property_changed(e);
            }
        }).detach();
    }
}

ferroui_base::ferro_impl_classes!(TextBoxAutomationPeer: ControlAutomationPeerImpl);

ferroui_base::ferro_overrides! { impl AutomationPeerImpl for TextBoxAutomationPeer {
    fn get_provider_core(this: &Self, provider_type: ValueType) -> Option<BoxedValue> {
        // A password box offers neither its value nor its text (`plain_text_automation`).
        let discloses_text = provider_type == ValueType::of::<Rc<dyn IValueProvider>>()
            || provider_type == ValueType::of::<Rc<dyn ITextProvider>>()
            || provider_type == ValueType::of::<Rc<dyn ITextProvider2>>();
        if discloses_text && this.accessible_text_owner().is_none() {
            None
        } else {
            Self::parent_get_provider_core(this, provider_type)
        }
    }

    fn get_or_create_children_core(this: &Self) -> Rc<Vec<Ref<AutomationPeer>>> {
        // Check the current owner even before this peer's property observer runs. A peer
        // may already have cached normal template children when PasswordChar changes.
        if this.accessible_text_owner().is_none() {
            Rc::default()
        } else {
            Self::parent_get_or_create_children_core(this)
        }
    }

    fn get_automation_control_type_core(_this: &Self) -> AutomationControlType {
        AutomationControlType::Edit
    }

    fn get_placeholder_text_core(this: &Self) -> Option<String> {
        this.owner().placeholder_text()
    }
} }

ferroui_base::ferro_overrides! { impl TextBoxAutomationPeerImpl for TextBoxAutomationPeer {
    fn owner_property_changed(this: &Self, e: &FerroPropertyChangedEventArgs<'_>) {
        if e.property() == TextBox::password_char_property().as_property() {
            this.invalidate_children();
            this.publish_masking_change(e.get_old_value::<char>().is_some_and(|old| old != '\0'));
        }
        if e.property() == TextBox::text_property().as_property() && this.accessible_text_owner().is_some() {
            this.raise_property_changed_event(
                ValuePatternIdentifiers::value_property(),
                e.get_old_value::<Option<String>>().flatten().map(|value| Rc::new(value) as BoxedValue),
                e.get_new_value::<Option<String>>().map(|value| Rc::new(value) as BoxedValue),
            );
        }
    }
} }

impl IValueProvider for ProviderAdapter<TextBoxAutomationPeer> {
    fn peer(&self) -> Ref<AutomationPeer> {
        self.0.clone().upcast()
    }

    fn is_read_only(&self) -> bool {
        self.0.is_read_only()
    }

    fn value(&self) -> Option<String> {
        self.0.value()
    }

    fn set_value(&self, value: Option<&str>) -> Result<(), ProviderError> {
        self.0.set_value(value).map_err(Into::into)
    }
}

impl TextBoxAutomationPeer {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    pub fn construct(owner: &TextBox) -> Self {
        Self { base: ControlAutomationPeer::construct(owner) }
    }

    /// Initializes a new peer of `owner`.
    pub fn new(owner: &TextBox) -> Ref<Self> {
        instantiate(Self::construct(owner))
    }

    /// Gets the owning text box.
    pub fn owner(&self) -> Ref<TextBox> {
        ControlAutomationPeer::owner(self).cast().expect("The owner of the peer is a text box.")
    }

    /// Whether the text box is read-only (the value provider contract).
    pub fn is_read_only(&self) -> bool {
        self.owner().is_read_only()
    }

    // RevealPassword changes rendering, not the confidentiality of the password field.
    pub(crate) fn accessible_text_owner(&self) -> Option<Ref<TextBox>> {
        let owner = self.try_owner()?.cast::<TextBox>()?;
        (owner.password_char() == '\0').then_some(owner)
    }

    /// Tells the platforms that the disclosed value changed because masking started or ended.
    ///
    /// A platform keeps the last value it was told: the cached value of iOS, the text node of
    /// the browser, the node caches of Android and AT-SPI clients. Text set before the mask must
    /// not survive there. The old value is never sent, because it is the text being hidden.
    fn publish_masking_change(&self, was_masked: bool) {
        let Some(owner) = self.try_owner().and_then(|owner| owner.cast::<TextBox>()) else { return };
        let is_masked = owner.password_char() != '\0';
        if was_masked == is_masked || owner.text().unwrap_or_default().is_empty() {
            return;
        }
        let value = self.value().map(|value| Rc::new(value) as BoxedValue);
        self.raise_property_changed_event(ValuePatternIdentifiers::value_property(), None, value);
    }

    /// The text of an ordinary text box; password fields never disclose a value.
    /// This guard also covers provider handles retained before entering password mode.
    pub fn value(&self) -> Option<String> {
        self.accessible_text_owner().and_then(|owner| owner.text())
    }

    /// Sets the text of the text box (the value provider contract).
    pub fn set_value(&self, value: Option<&str>) -> Result<(), ElementNotEnabledError> {
        self.owner().set_current_value(TextBox::text_property(), value.map(str::to_owned));
        Ok(())
    }
}
