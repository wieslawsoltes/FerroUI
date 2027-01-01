//! Small things that several controls need.

use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::{Color, IBrush};
use ferroui_base::reactive::{Disposable, IDisposable, Subscription};
use ferroui_base::utilities::HandlerList;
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
