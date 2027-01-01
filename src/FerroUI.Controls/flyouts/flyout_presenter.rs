use crate::primitives::{Popup, TemplatedControlImpl};
use crate::{ContentControl, ContentControlImpl, Control, ControlImpl};
use ferroui_base::input::{
    FocusManager, InputElement, InputElementImpl, InputElementImplExt, Key, KeyEventArgs, KeyModifiers, NavigationMethod,
};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Ref, StyledElementImpl, VisualImpl,
};

/// The control that hosts the content of a flyout.
#[repr(C)]
pub struct FlyoutPresenter {
    base: ContentControl,
}

ferro_class!(FlyoutPresenter: ContentControl);
ferroui_base::ferro_class_info!(FlyoutPresenter { new: FlyoutPresenter::new });
ferro_impl_classes!(
    FlyoutPresenter: FerroObjectImpl,
    StyledElementImpl,
    VisualImpl,
    LayoutableImpl,
    InteractiveImpl,
    ControlImpl,
    TemplatedControlImpl,
    ContentControlImpl
);

#[ferroui_base::ferro_override]
impl InputElementImpl for FlyoutPresenter {
    fn on_key_down(this: &Self, e: &KeyEventArgs) {
        if e.key == Key::Escape {
            let mut host = None;
            let mut parent = this.parent();
            while let Some(current) = parent {
                if let Some(popup) = current.cast::<Popup>() {
                    host = Some(popup);
                    break;
                }
                parent = current.parent();
            }

            if let Some(host) = host {
                if let Some(element) = host.placement_target().and_then(|target| element_to_return_to(&target)) {
                    element.focus_with(NavigationMethod::Directional, KeyModifiers::NONE);
                }
                host.set_is_open(false);
                e.set_handled(true);
            }
        }

        Self::parent_on_key_down(this, e);
    }
}

/// The element that has the focus after a flyout at `target`: the one that had it before, which the focus scope of the target
/// remembers and which need not be the target, and the target where there is none.
fn element_to_return_to(target: &Ref<Control>) -> Option<Ref<InputElement>> {
    let scope = target
        .get_self_and_visual_ancestors()
        .filter_map(|visual| visual.cast::<InputElement>())
        .find(|element| FocusManager::get_is_focus_scope(element));
    let before = scope.and_then(|scope| FocusManager::get_focus_manager(target)?.get_focused_element_in_scope(&scope));
    before.into_iter().chain([target.clone().upcast()]).find(|element| FocusManager::can_focus(element))
}

impl FlyoutPresenter {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self { base: ContentControl::construct() }
    }

    /// Creates a flyout presenter.
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }
}
