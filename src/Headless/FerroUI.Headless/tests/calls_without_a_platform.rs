//! Calls of a binding of another language before there is a platform. That refusals are kept, and what a call goes on with, is one switch for the
//! process, so this is a test program of its own: elsewhere a refusal is a panic.

use ferroui_base::input::{Cursor, StandardCursorType};
use ferroui_base::language_binding::set_stand_ins;
use ferroui_base::media::{FontManager, Geometry, RectangleGeometry};
use ferroui_base::platform::{ICursorFactory, IPlatformRenderInterface};
use ferroui_base::{refusal, FerroLocator, LocatorExtensions, Rect, Ref};
use ferroui_platform_integration::headless::stand_in;
use std::any::TypeId;
use std::rc::Rc;

fn is_refused(call: impl FnOnce()) -> bool {
    let before = refusal::count();
    call();
    let refusal = refusal::take(before);
    assert!(refusal.as_ref().is_none_or(|refusal| refusal.text.starts_with("Unable to locate '")), "{refusal:?}");
    refusal.is_some()
}

/// A service of the headless platform.
fn service<T: ?Sized + 'static>() -> Rc<T> {
    let service = stand_in(TypeId::of::<T>()).expect("the headless platform has it");
    service.downcast_ref::<Rc<T>>().expect("a service is kept as what it is asked for").clone()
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
        assert!(is_refused(|| drop(FontManager::current())));
        assert!(is_refused(|| drop(geometry.platform_impl())));
    }
    assert!(FerroLocator::current().get_service::<FontManager>().is_none());
    // The same objects do what they are for as soon as somebody registers the service.
    FerroLocator::current_mutable()
        .bind::<dyn IPlatformRenderInterface>()
        .to_constant(service::<dyn IPlatformRenderInterface>())
        .bind::<dyn ICursorFactory>()
        .to_constant(service::<dyn ICursorFactory>());
    assert!(!is_refused(|| drop(geometry.platform_impl())));
    assert!(!is_refused(|| drop(Cursor::new(StandardCursorType::Hand))));
}
