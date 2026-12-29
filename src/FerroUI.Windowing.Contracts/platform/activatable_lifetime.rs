//! UI-agnostic application activation lifetime contracts (`IActivatableLifetime`,
//! `ActivatableLifetimeBase`, `ActivatedEventArgs`, `ActivationKind`,
//! `FileActivatedEventArgs`, `ProtocolActivatedEventArgs`).

use crate::storage::IStorageItem;
use ferroui_platform_core::threading::Dispatcher;
use ferroui_platform_core::utilities::HandlerList;
use ferroui_platform_core::{Disposable, IDisposable};
use std::rc::{Rc, Weak};
use url::Url;

/// The kind of an application activation or deactivation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ActivationKind {
    /// When the application is passed a URI to open one or more files (for
    /// example on iOS and macOS).
    File = 10,

    /// When the application is passed a URI to open (deep linking).
    OpenUri = 20,

    /// When the application is asked to reopen. An example of this is on
    /// macOS when all the windows are closed, the application continues to
    /// run in the background, and the user clicks the application's dock
    /// icon.
    Reopen = 30,

    /// When the application enters or leaves a background state. An example
    /// is when on macOS the user hides or shows an application (not a
    /// window), which is equivalent to the application moving into or out
    /// of the background on a mobile platform.
    Background = 40,
}

/// The arguments of an activation in which the application is passed one or
/// more files to open. Convert them to [`ActivatedEventArgs`] to raise the event.
#[derive(Clone)]
pub struct FileActivatedEventArgs {
    files: Rc<[Rc<dyn IStorageItem>]>,
}

impl FileActivatedEventArgs {
    /// Creates the arguments with the files the application was activated with.
    pub fn new(files: Vec<Rc<dyn IStorageItem>>) -> Self {
        Self { files: files.into() }
    }

    /// The kind of activation: [`ActivationKind::File`].
    pub fn kind(&self) -> ActivationKind {
        ActivationKind::File
    }

    /// The files the application was activated with.
    pub fn files(&self) -> &[Rc<dyn IStorageItem>] {
        &self.files
    }
}

/// The arguments of an activation in which the application is passed a URI
/// to open. Convert them to [`ActivatedEventArgs`] to raise the event.
#[derive(Clone)]
pub struct ProtocolActivatedEventArgs {
    uri: Url,
}

impl ProtocolActivatedEventArgs {
    /// Creates the arguments with the URI the application was activated with.
    pub fn new(uri: Url) -> Self {
        Self { uri }
    }

    /// The kind of activation: [`ActivationKind::OpenUri`].
    pub fn kind(&self) -> ActivationKind {
        ActivationKind::OpenUri
    }

    /// The URI the application was activated with.
    pub fn uri(&self) -> &Url {
        &self.uri
    }
}

/// Event arguments for the activated and deactivated events of an
/// activatable lifetime.
///
/// The arguments of the more specific activations are reached through the
/// `as_*` methods.
#[derive(Clone)]
pub struct ActivatedEventArgs {
    kind: ActivationKind,
    protocol: Option<ProtocolActivatedEventArgs>,
    file: Option<FileActivatedEventArgs>,
}

impl ActivatedEventArgs {
    /// Creates the arguments of an activation of the given kind.
    pub fn new(kind: ActivationKind) -> Self {
        Self { kind, protocol: None, file: None }
    }

    /// The kind of activation.
    pub fn kind(&self) -> ActivationKind {
        self.kind
    }

    /// The arguments as those of a protocol activation, if that is what they are.
    pub fn as_protocol_activated(&self) -> Option<&ProtocolActivatedEventArgs> {
        self.protocol.as_ref()
    }

    /// The arguments as those of a file activation, if that is what they are.
    pub fn as_file_activated(&self) -> Option<&FileActivatedEventArgs> {
        self.file.as_ref()
    }
}

impl From<ProtocolActivatedEventArgs> for ActivatedEventArgs {
    fn from(value: ProtocolActivatedEventArgs) -> Self {
        Self { kind: value.kind(), protocol: Some(value), file: None }
    }
}

impl From<FileActivatedEventArgs> for ActivatedEventArgs {
    fn from(value: FileActivatedEventArgs) -> Self {
        Self { kind: value.kind(), protocol: None, file: Some(value) }
    }
}

/// An interface for platforms that can activate and deactivate the
/// application, and move it into and out of the background.
pub trait IActivatableLifetime {
    /// Raised when the application is activated for various reasons, as
    /// described by [`ActivationKind`].
    /// Disposing the returned handle unsubscribes.
    fn activated(&self, handler: Rc<dyn Fn(&ActivatedEventArgs)>) -> Rc<dyn IDisposable>;

    /// Raised when the application is deactivated for various reasons, as
    /// described by [`ActivationKind`].
    /// Disposing the returned handle unsubscribes.
    fn deactivated(&self, handler: Rc<dyn Fn(&ActivatedEventArgs)>) -> Rc<dyn IDisposable>;

    /// Tells the application that it should attempt to leave its background
    /// state. Returns true if it will process the request; false otherwise.
    ///
    /// For example on macOS this would be `[NSApp unhide]`.
    fn try_leave_background(&self) -> bool;

    /// Tells the application that it should attempt to enter its background
    /// state. Returns true if it will process the request; false otherwise.
    ///
    /// For example on macOS this would be `[NSApp hide]`.
    fn try_enter_background(&self) -> bool;
}

/// The base of the activatable lifetimes of the platforms: it owns the
/// activated and deactivated events and raises them on the UI thread.
///
/// A platform lifetime holds one of these, forwards its
/// [`IActivatableLifetime`] events to it and provides its own
/// `try_leave_background` / `try_enter_background`; used on its own, both
/// requests are refused.
pub struct ActivatableLifetimeBase {
    this: Weak<ActivatableLifetimeBase>,
    activated: HandlerList<dyn Fn(&ActivatedEventArgs)>,
    deactivated: HandlerList<dyn Fn(&ActivatedEventArgs)>,
}

impl ActivatableLifetimeBase {
    /// Creates a lifetime base without handlers.
    pub fn new() -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            activated: HandlerList::new(),
            deactivated: HandlerList::new(),
        })
    }

    /// Raises the activated event with arguments of the given kind.
    pub fn on_activated_kind(&self, kind: ActivationKind) {
        self.on_activated(ActivatedEventArgs::new(kind))
    }

    /// Raises the activated event.
    pub fn on_activated(&self, event_args: ActivatedEventArgs) {
        Self::raise(&self.activated, event_args)
    }

    /// Raises the deactivated event with arguments of the given kind.
    pub fn on_deactivated_kind(&self, kind: ActivationKind) {
        self.on_deactivated(ActivatedEventArgs::new(kind))
    }

    /// Raises the deactivated event.
    pub fn on_deactivated(&self, event_args: ActivatedEventArgs) {
        Self::raise(&self.deactivated, event_args)
    }

    fn raise(handlers: &HandlerList<dyn Fn(&ActivatedEventArgs)>, event_args: ActivatedEventArgs) {
        let handlers = handlers.snapshot();
        // A send on the UI thread runs the callback before returning.
        let _ = Dispatcher::ui_thread().invoke_local(move || {
            for (_, handler) in handlers.iter() {
                handler(&event_args);
            }
        });
    }

    fn subscribe(
        &self,
        select: fn(&ActivatableLifetimeBase) -> &HandlerList<dyn Fn(&ActivatedEventArgs)>,
        handler: Rc<dyn Fn(&ActivatedEventArgs)>,
    ) -> Rc<dyn IDisposable> {
        let token = select(self).add(handler);
        let weak = self.this.clone();
        Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                select(&this).remove(token);
            }
        })
    }
}

impl IActivatableLifetime for ActivatableLifetimeBase {
    fn activated(&self, handler: Rc<dyn Fn(&ActivatedEventArgs)>) -> Rc<dyn IDisposable> {
        self.subscribe(|this| &this.activated, handler)
    }

    fn deactivated(&self, handler: Rc<dyn Fn(&ActivatedEventArgs)>) -> Rc<dyn IDisposable> {
        self.subscribe(|this| &this.deactivated, handler)
    }

    fn try_leave_background(&self) -> bool {
        false
    }

    fn try_enter_background(&self) -> bool {
        false
    }
}
