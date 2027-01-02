//! Small things that several controls need.

use ferroui_base::interactivity::{Interactive, RoutedEvent, RoutedEventHandlerToken};
use ferroui_base::media::immutable::{ImmutableDashStyle, ImmutablePen, ImmutableSolidColorBrush};
use ferroui_base::media::{Color, IBrush, IImmutableBrush, IPen, PenLineCap, PenLineJoin};
use ferroui_base::reactive::{Disposable, IDisposable, Subscription};
use ferroui_base::threading::Dispatcher;
use ferroui_base::utilities::HandlerList;
use ferroui_base::Visual;
use ferroui_controls::TopLevel;
use std::rc::Rc;

/// Keeps a handler in a list until the subscription is dropped.
pub(crate) fn subscribe<T: ?Sized + 'static>(handlers: &Rc<HandlerList<T>>, handler: Rc<T>) -> Subscription {
    let handlers = Rc::clone(handlers);
    let token = handlers.add(handler);
    let disposable: Rc<dyn IDisposable> = Disposable::create(move || {
        handlers.remove(token);
    });
    disposable.into()
}

/// Keeps the handler of an event of an element until the subscription is dropped.
pub(crate) fn handled<E: 'static>(
    element: &Interactive,
    event: &'static RoutedEvent<E>,
    token: RoutedEventHandlerToken,
) -> Subscription {
    let element = element.to_ref().downgrade();
    let disposable: Rc<dyn IDisposable> = Disposable::create(move || {
        if let Some(element) = element.upgrade() {
            element.remove_handler(event, token);
        }
    });
    disposable.into()
}

pub(crate) fn dashed_pen(color: u32, thickness: f64, dashes: &[f64]) -> Rc<dyn IPen> {
    let brush: Rc<dyn IImmutableBrush> = Rc::new(ImmutableSolidColorBrush::new(Color::from_uint32(color)));
    let dashes = (!dashes.is_empty()).then(|| Rc::new(ImmutableDashStyle::new(Some(dashes), 0.0)));
    Rc::new(ImmutablePen::new(Some(brush), thickness, dashes, PenLineCap::Flat, PenLineJoin::Miter, 10.0))
}

/// A pen with a color `0xAARRGGBB`.
pub(crate) fn pen(color: u32, thickness: f64) -> Rc<dyn IPen> {
    dashed_pen(color, thickness, &[])
}

/// A brush with a color `0xAARRGGBB`.
pub(crate) fn brush(color: u32) -> Rc<dyn IBrush> {
    Rc::new(ImmutableSolidColorBrush::new(Color::from_uint32(color)))
}

/// Opens an address of the web or of mail in the program for it. What a file names is followed only
/// when it is an address of one of these kinds: a workbook can come from anyone.
pub(crate) fn open_address(visual: &Visual, address: &str) -> bool {
    let scheme = address.split_once(':').map(|(scheme, _)| scheme.to_ascii_lowercase());
    if !matches!(scheme.as_deref(), Some("http" | "https" | "mailto")) {
        return false;
    }
    let Ok(url) = address.parse() else {
        return false;
    };
    let Some(top_level) = TopLevel::get_top_level(Some(visual)) else {
        return false;
    };
    let launcher = top_level.launcher();
    Dispatcher::ui_thread().spawn_local(async move {
        launcher.launch_uri_async(&url).await;
    });
    true
}
