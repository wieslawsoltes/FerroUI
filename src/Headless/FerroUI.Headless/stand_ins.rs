//! What a binding of another language goes on with in a call that needs a platform before there is one.

use crate::headless_platform_render_interface::HeadlessPlatformRenderInterface;
use crate::headless_platform_stubs::{HeadlessCursorFactoryStub, HeadlessFontManagerStub, HeadlessIconLoaderStub};
use ferroui_base::animation::IGlobalClock;
use ferroui_base::input::platform::PlatformHotkeyConfiguration;
use ferroui_base::input::{IKeyboardDevice, KeyboardDevice};
use ferroui_base::media::MediaContext;
use ferroui_base::platform::{IAssetLoader, ICursorFactory, IFontManagerImpl, IPlatformRenderInterface, StandardAssetLoader};
use ferroui_base::ServiceHandle;
use ferroui_controls::platform::IPlatformIconLoader;
use std::any::TypeId;
use std::rc::Rc;

fn handle<T: ?Sized + 'static>(service: Rc<T>) -> Option<ServiceHandle> {
    Some(Rc::new(service))
}

/// A service that does nothing, for a call that is refused because nobody registered one (`ferroui_base::language_binding::set_stand_ins`): each
/// call gets one of its own. `None` for a service that is not one of these.
pub fn stand_in(service: TypeId) -> Option<ServiceHandle> {
    let is = |other: TypeId| service == other;
    if is(TypeId::of::<dyn IPlatformRenderInterface>()) {
        handle::<dyn IPlatformRenderInterface>(HeadlessPlatformRenderInterface::new())
    } else if is(TypeId::of::<dyn IFontManagerImpl>()) {
        handle::<dyn IFontManagerImpl>(Rc::new(HeadlessFontManagerStub::new()))
    } else if is(TypeId::of::<dyn ICursorFactory>()) {
        handle::<dyn ICursorFactory>(Rc::new(HeadlessCursorFactoryStub))
    } else if is(TypeId::of::<dyn IPlatformIconLoader>()) {
        handle::<dyn IPlatformIconLoader>(Rc::new(HeadlessIconLoaderStub))
    } else if is(TypeId::of::<dyn IKeyboardDevice>()) {
        handle::<dyn IKeyboardDevice>(KeyboardDevice::new())
    } else if is(TypeId::of::<dyn IAssetLoader>()) {
        handle::<dyn IAssetLoader>(Rc::new(StandardAssetLoader::new(None)))
    } else if is(TypeId::of::<dyn IGlobalClock>()) {
        handle::<dyn IGlobalClock>(MediaContext::instance().clock())
    } else if is(TypeId::of::<PlatformHotkeyConfiguration>()) {
        handle(Rc::new(PlatformHotkeyConfiguration::default()))
    } else {
        #[cfg(feature = "harfbuzz")]
        if is(TypeId::of::<dyn ferroui_base::platform::ITextShaperImpl>()) {
            return handle::<dyn ferroui_base::platform::ITextShaperImpl>(Rc::new(ferroui_harfbuzz::HarfBuzzTextShaper::new()));
        }
        None
    }
}
