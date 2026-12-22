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

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_base::input::{Cursor, StandardCursorType};
    use ferroui_base::language_binding::set_stand_ins;
    use ferroui_base::media::{Geometry, RectangleGeometry};
    use ferroui_base::{refusal, FerroLocator, LocatorExtensions, Rect, Ref, Upcast};

    fn is_refused(call: impl FnOnce()) -> bool {
        let before = refusal::count();
        call();
        let refusal = refusal::take(before);
        assert!(refusal.as_ref().is_none_or(|refusal| refusal.text.starts_with("Unable to locate '")), "{refusal:?}");
        refusal.is_some()
    }

    /// Calls of an application that never set a platform up: each is refused, and what was made for one is not there for the next.
    #[test]
    fn a_call_without_a_platform_is_refused_each_time() {
        let _scope = FerroLocator::enter_scope();
        refusal::hear();
        set_stand_ins(stand_in);
        let geometry = RectangleGeometry::with_rect(Rect::new(0.0, 0.0, 10.0, 10.0));
        let geometry: Ref<Geometry> = geometry.upcast();
        for _ in 0..2 {
            assert!(is_refused(|| drop(Cursor::new(StandardCursorType::Hand))));
            assert!(is_refused(|| drop(Cursor::default_cursor())));
            assert!(is_refused(|| drop(ferroui_base::media::FontManager::current())));
            assert!(is_refused(|| drop(geometry.platform_impl())));
        }
        assert!(FerroLocator::current().get_service::<ferroui_base::media::FontManager>().is_none());
        // The same objects do what they are for as soon as somebody registers the service.
        FerroLocator::current_mutable()
            .bind::<dyn IPlatformRenderInterface>()
            .to_constant(HeadlessPlatformRenderInterface::new())
            .bind::<dyn ICursorFactory>()
            .to_constant(Rc::new(HeadlessCursorFactoryStub));
        assert!(!is_refused(|| drop(geometry.platform_impl())));
        assert!(!is_refused(|| drop(Cursor::new(StandardCursorType::Hand))));
    }
}
