//! Not from upstream: the page of WinUI's AnimatedIcon of `ferroui-animated-visuals` (#557), the
//! class of `Pages/AnimatedIconPage.xaml`: the animated visuals WinUI ships in buttons and toggle
//! buttons, a state set by the application, and the fallback icon.

use crate::markup::{content_page_class, xaml_class};
use ferroui_animated_visuals::AnimatedIcon;
use ferroui_base::{ferro_class_info, instantiate, Ref};
use ferroui_controls::primitives::SelectingItemsControl;
use ferroui_controls::{ComboBox, ContentPage};

#[repr(C)]
pub struct AnimatedIconPage {
    base: ContentPage,
}

content_page_class!(AnimatedIconPage);
ferro_class_info!(AnimatedIconPage { new: AnimatedIconPage::new });
xaml_class!(AnimatedIconPage, "/Pages/AnimatedIconPage.xaml");

impl AnimatedIconPage {
    pub fn construct() -> Self {
        Self { base: ContentPage::construct() }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate(Self::construct());
        this.initialize_component();
        let icon = this.find_control::<AnimatedIcon>("StateIcon").expect("AnimatedIconPage StateIcon");
        let choice = this.find_control::<ComboBox>("StateChoice").expect("AnimatedIconPage StateChoice");
        // The state the ComboBox names is the state of the icon.
        let set_state = {
            let icon = icon.downgrade();
            let choice = choice.downgrade();
            move || {
                if let (Some(icon), Some(choice)) = (icon.upgrade(), choice.upgrade()) {
                    let state = ["Normal", "PointerOver", "Pressed"]
                        .get(choice.selected_index().max(0) as usize)
                        .copied()
                        .unwrap_or("Normal");
                    AnimatedIcon::set_state(&icon, state);
                }
            }
        };
        set_state();
        choice.property_changed(move |change| {
            if change.property() == SelectingItemsControl::selected_index_property().as_property() {
                set_state();
            }
        }).detach();
        this
    }
}
