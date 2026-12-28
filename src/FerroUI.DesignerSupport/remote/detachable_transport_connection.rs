use ferroui_remote_protocol::{
    message_handler, Delegate, Error, ExceptionHandler, HandlerToken, IFerroRemoteTransportConnection, Message,
    MessageHandler, Task,
};
use ferroui_remote_protocol::designer::{DesignFrameMessage, DesignFrameReceivedMessage};
use ferroui_remote_protocol::viewport::{FrameMessage, FrameReceivedMessage};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};

/// A connection around another one that can be cut off from it: after
/// `dispose` the messages of the inner connection no longer reach the
/// handlers of this one, and what is sent goes nowhere. The previewer gives
/// one to each window, so that the window it replaces stops listening to the
/// connection of the session.
pub(crate) struct DetachableTransportConnection {
    inner: Mutex<Option<Arc<dyn IFerroRemoteTransportConnection>>>,
    revision: Option<i64>,
    last_frame: AtomicI64,
    // The handler added to the inner connection (`FireOnMessage` as a
    // delegate, which `Dispose` removes).
    inner_token: HandlerToken,
    on_message: Mutex<Delegate<Message>>,
    // `OnException { add {} remove {} }`: the handlers are accepted and
    // never called.
    on_exception: Mutex<Delegate<Error>>,
}

impl DetachableTransportConnection {
    pub(crate) fn new(inner: Arc<dyn IFerroRemoteTransportConnection>, revision: Option<i64>) -> Arc<DetachableTransportConnection> {
        Arc::new_cyclic(|this: &Weak<DetachableTransportConnection>| {
            let this = this.clone();
            let inner_token = inner.on_message(message_handler(move |transport, obj| {
                if let Some(this) = this.upgrade() {
                    this.fire_on_message(transport, obj);
                }
            }));
            DetachableTransportConnection {
                inner: Mutex::new(Some(inner)),
                revision,
                last_frame: AtomicI64::new(-1),
                inner_token,
                on_message: Mutex::new(Delegate::new()),
                on_exception: Mutex::new(Delegate::new()),
            }
        })
    }

    fn inner(&self) -> Option<Arc<dyn IFerroRemoteTransportConnection>> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    #[cfg(feature = "previewer")]
    pub(crate) fn announced_frame(&self) -> Option<(i64, i64)> {
        let sequence = self.last_frame.load(Ordering::Acquire);
        self.revision.filter(|_| sequence >= 0).map(|revision| (revision, sequence))
    }

    pub(crate) fn fire_on_message(&self, transport: &dyn IFerroRemoteTransportConnection, obj: &Message) {
        if let Some(ack) = obj.downcast_ref::<DesignFrameReceivedMessage>() {
            if self.revision == Some(ack.revision) {
                let received: Message = Arc::new(FrameReceivedMessage { sequence_id: ack.sequence_id });
                self.fire_on_message(transport, &received);
            }
            return;
        }
        let handlers = self.on_message.lock().unwrap_or_else(PoisonError::into_inner).snapshot();
        for handler in &handlers {
            handler(transport, obj);
        }
    }
}

impl IFerroRemoteTransportConnection for DetachableTransportConnection {
    fn dispose(&self) {
        let inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(inner) = inner {
            inner.remove_on_message(self.inner_token);
        }
    }

    /// The original returns no task at all once the connection is detached;
    /// here the task of a message that goes nowhere is a completed one.
    fn send(&self, data: Message) -> Task {
        let Some(inner) = self.inner() else { return Task::completed(); };
        let data = if let (Some(revision), Some(frame)) = (self.revision, data.downcast_ref::<FrameMessage>()) {
            self.last_frame.store(frame.sequence_id, Ordering::Release);
            Arc::new(DesignFrameMessage { revision, frame: frame.clone() }) as Message
        } else { data };
        inner.send(data)
    }

    fn on_message(&self, handler: MessageHandler) -> HandlerToken {
        self.on_message.lock().unwrap_or_else(PoisonError::into_inner).add(handler)
    }

    fn remove_on_message(&self, token: HandlerToken) {
        self.on_message.lock().unwrap_or_else(PoisonError::into_inner).remove(token);
    }

    fn on_exception(&self, handler: ExceptionHandler) -> HandlerToken {
        self.on_exception.lock().unwrap_or_else(PoisonError::into_inner).add(handler)
    }

    fn remove_on_exception(&self, token: HandlerToken) {
        self.on_exception.lock().unwrap_or_else(PoisonError::into_inner).remove(token);
    }

    fn start(&self) {
        if let Some(inner) = self.inner() {
            inner.start();
        }
    }
}

#[cfg(test)]
mod tests {
    // Not from upstream.
    use super::*;
    use crate::remote::test_connection::TestConnection;
    use ferroui_remote_protocol::viewport::MeasureViewportMessage;
    use ferroui_remote_protocol::exception_handler;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn measure(width: f64) -> Message {
        Arc::new(MeasureViewportMessage { width, height: 0.0 })
    }

    #[test]
    fn messages_and_sends_pass_until_the_connection_is_detached() {
        let inner = TestConnection::new();
        let detachable = DetachableTransportConnection::new(inner.clone(), None);
        let received = Arc::new(AtomicUsize::new(0));
        let counter = received.clone();
        let token = detachable.on_message(message_handler(move |_, _| {
            counter.fetch_add(1, Ordering::SeqCst);
        }));

        inner.raise_message(measure(1.0));
        assert_eq!(1, received.load(Ordering::SeqCst));
        assert!(detachable.send(measure(2.0)).is_completed());
        assert_eq!(1, inner.sent().len());
        detachable.start();
        assert_eq!(1, inner.started());

        // What is fired by hand reaches the handlers too (the messages the
        // previewer replays to a new window).
        detachable.fire_on_message(&*detachable, &measure(3.0));
        assert_eq!(2, received.load(Ordering::SeqCst));

        detachable.dispose();
        assert_eq!(0, inner.message_handlers());
        inner.raise_message(measure(4.0));
        assert_eq!(2, received.load(Ordering::SeqCst));
        assert!(detachable.send(measure(5.0)).is_completed());
        assert_eq!(1, inner.sent().len());
        detachable.start();
        assert_eq!(1, inner.started());
        // The inner connection is not disposed, and a second dispose does nothing.
        detachable.dispose();
        assert_eq!(0, inner.disposed());

        detachable.remove_on_message(token);
        detachable.fire_on_message(&*detachable, &measure(6.0));
        assert_eq!(2, received.load(Ordering::SeqCst));
    }

    #[test]
    fn exception_handlers_are_accepted_and_never_called() {
        let inner = TestConnection::new();
        let detachable = DetachableTransportConnection::new(inner.clone(), None);
        let token = detachable.on_exception(exception_handler(|_, _| panic!("never called")));
        inner.raise_exception(Error::EndOfStream);
        assert_eq!(0, inner.exception_handlers());
        detachable.remove_on_exception(token);
    }

    #[test]
    fn announced_frame_identifies_the_latest_versioned_preview_image() {
        let inner = TestConnection::new();
        let window = DetachableTransportConnection::new(inner.clone(), Some(47));
        assert_eq!(window.announced_frame(), None);
        window.send(Arc::new(FrameMessage { sequence_id: 0, ..Default::default() }));
        assert_eq!(window.announced_frame(), Some((47, 0)));
        window.send(Arc::new(FrameMessage { sequence_id: 1, ..Default::default() }));
        assert_eq!(window.announced_frame(), Some((47, 1)));
        window.dispose();
        window.send(Arc::new(FrameMessage { sequence_id: 2, ..Default::default() }));
        assert_eq!(window.announced_frame(), Some((47, 1)));
        let frames: Vec<DesignFrameMessage> = inner.sent_of();
        assert_eq!(frames.len(), 2);
        assert_eq!((frames[1].revision, frames[1].frame.sequence_id), (47, 1));
    }
}
