//! Small things that several controls need.

use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::{Color, IBrush};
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

pub(crate) fn solid(color: Color) -> Rc<dyn IBrush> {
    Rc::new(ImmutableSolidColorBrush::new(color))
}

/// Opens an address of the web or of mail in the program for it. What a file names is followed only
/// when it is an address of one of these kinds: a presentation can come from anyone.
pub(crate) fn open_address(visual: &Visual, address: &str) -> bool {
    let scheme = address.split_once(':').map(|(scheme, _)| scheme.to_ascii_lowercase());
    if !matches!(scheme.as_deref(), Some("http" | "https" | "mailto")) {
        return false;
    }
    let Ok(url) = address.parse() else { return false };
    let Some(top_level) = TopLevel::get_top_level(Some(visual)) else { return false };
    let launcher = top_level.launcher();
    Dispatcher::ui_thread().spawn_local(async move {
        launcher.launch_uri_async(&url).await;
    });
    true
}
