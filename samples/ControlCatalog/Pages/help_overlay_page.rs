//! Not from upstream: the page of `HelpOverlay` (ferroui-controls-context-help,
//! docs/context-help.md), the class of `Pages/HelpOverlayPage.xaml`. Inspect mode opens the topic
//! of the control the user presses; the overlay follows that control.

use crate::markup::{content_page_class, xaml_class};
use crate::pages::help_card_page::sample_catalog;
use ferroui_base::input::{InputElement, PointerPressedEventArgs};
use ferroui_base::interactivity::RoutingStrategies;
use ferroui_base::{ferro_class_info, instantiate, Ref, Visual};
use ferroui_controls::primitives::ToggleButton;
use ferroui_controls::{CheckBox, ContentPage, Control, Grid};
use ferroui_controls_context_help::{HelpCard, HelpCatalog, HelpOverlay, HelpSession};
use std::cell::RefCell;
use std::rc::Rc;

#[repr(C)]
pub struct HelpOverlayPage {
    base: ContentPage,
}

content_page_class!(HelpOverlayPage);
ferro_class_info!(HelpOverlayPage { new: HelpOverlayPage::new });
xaml_class!(HelpOverlayPage, "/Pages/HelpOverlayPage.xaml");

struct State {
    catalog: HelpCatalog,
    session: RefCell<HelpSession>,
    overlay: Ref<HelpOverlay>,
    card: Ref<HelpCard>,
    surface: Ref<Grid>,
    inspect: Ref<ToggleButton>,
}

impl State {
    /// Shows the current topic of the session over the control it explains, or hides help.
    fn show(&self) {
        let session = self.session.borrow();
        let topic = session.current_id().and_then(|id| self.catalog.get(id)).cloned();
        let target = topic
            .as_ref()
            .and_then(|topic| topic.primary_anchor())
            .and_then(|anchor| self.surface.find_control::<Control>(anchor));
        self.overlay.set_target(target);
        self.card.set_topic(topic);
        self.card.set_can_go_back(session.can_go_back());
        self.card.set_can_go_forward(session.can_go_forward());
        self.overlay.set_is_visible(session.is_visible() && session.current_id().is_some());
    }
}

impl HelpOverlayPage {
    pub fn construct() -> Self {
        Self { base: ContentPage::construct() }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate(Self::construct());
        this.initialize_component();

        let state = Rc::new(State {
            catalog: sample_catalog(),
            session: RefCell::new(HelpSession::default()),
            overlay: this.get_control::<HelpOverlay>("Overlay"),
            card: this.get_control::<HelpCard>("Card"),
            surface: this.get_control::<Grid>("Surface"),
            inspect: this.get_control::<ToggleButton>("InspectButton"),
        });

        // Inspect mode takes the next press on the surface before the control under it.
        {
            let state = state.clone();
            state.clone().surface.add_handler_with(
                InputElement::pointer_pressed_event(),
                move |_, e: &PointerPressedEventArgs| {
                    if state.inspect.is_checked() != Some(true) {
                        return;
                    }
                    let Some(source) = e.source().and_then(|source| source.cast::<Visual>()) else { return };
                    if state.session.borrow_mut().inspect_control(&state.catalog, &source) {
                        e.set_handled(true);
                        state.inspect.set_is_checked(Some(false));
                        state.show();
                    }
                },
                RoutingStrategies::TUNNEL,
                false,
            );
        }
        {
            let state = state.clone();
            state.clone().card.close_requested(move |_, _| {
                state.session.borrow_mut().dismiss();
                state.show();
            });
        }
        {
            let state = state.clone();
            state.clone().card.back_requested(move |_, _| {
                state.session.borrow_mut().back(&state.catalog);
                state.show();
            });
        }
        {
            let state = state.clone();
            state.clone().card.forward_requested(move |_, _| {
                state.session.borrow_mut().forward(&state.catalog);
                state.show();
            });
        }
        {
            let state = state.clone();
            state.clone().card.related_topic_requested(move |_, args| {
                state.session.borrow_mut().open(&state.catalog, args.topic_id());
                state.show();
            });
        }
        {
            let state = state.clone();
            state.clone().card.show_target_requested(move |_, _| {
                if let Some(target) = state.overlay.target() {
                    target.focus();
                }
            });
        }
        let blocking = this.get_control::<CheckBox>("BlockingOption");
        {
            let (state, option) = (state.clone(), blocking.clone());
            blocking.is_checked_changed(move |_, _| state.overlay.set_is_blocking_outside(option.is_checked() == Some(true)));
        }
        this
    }
}
