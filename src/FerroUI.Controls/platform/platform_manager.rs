use super::IWindowingPlatform;
use ferroui_base::{FerroLocator, LocatorExtensions};

pub use ferroui_windowing_contracts::platform::PlatformManager;

/// For a binding of another language: whether an object of `class` can be made. A window, or another root element, has a part the platform
/// makes; where nothing makes it that is refused, before there is anything of the object.
#[doc(hidden)]
pub fn platform_manager_can_make(class: &'static ferroui_base::TypeInfo) -> bool {
    use crate::{TopLevel, Window};
    use ferroui_base::ObjectType;
    if !class.derives_from(TopLevel::IDENTITY) {
        return true;
    }
    if FerroLocator::current().get_service::<dyn IWindowingPlatform>().is_none() {
        ferroui_base::refuse!(State, return false, "Unable to locate '{}'.", std::any::type_name::<dyn IWindowingPlatform>());
    }
    // The view of an application is made with the part it has there; the platforms have no windows.
    if cfg!(any(target_os = "ios", target_os = "android")) && class.derives_from(Window::IDENTITY) {
        ferroui_base::refuse!(NotSupported, return false, "Specified method is not supported.");
    }
    true
}
