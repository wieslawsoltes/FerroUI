//! Puts a show on the screens: in windows of its own, or over the window where there is only one.

use super::presenter::PresenterView;
use super::session::ShowSession;
use super::view::SlideShowView;
use ferroui_base::media::Brushes;
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::{Rect, Ref, Visual};
use ferroui_controls::platform::Screen;
use ferroui_controls::primitives::OverlayLayer;
use ferroui_controls::{Control, Panel, TopLevel, Window, WindowStartupLocation, WindowState};
use ferroui_presentation::show::ShowKind;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// The screens of a running show. They are closed when the show ends.
pub(crate) struct ShowHost {
    session: Rc<ShowSession>,
    audience: Option<Ref<SlideShowView>>,
    presenter: Option<Ref<PresenterView>>,
    windows: RefCell<Vec<Ref<Window>>>,
    overlay: RefCell<Option<(Ref<OverlayLayer>, Ref<Panel>)>>,
    subscriptions: RefCell<Vec<Subscription>>,
    is_swapped: Cell<bool>,
    done: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl ShowHost {
    /// Shows a session that was not started yet, from a slide. `done` is called when it is over.
    pub fn start(
        owner: &Control,
        session: &Rc<ShowSession>,
        slide: usize,
        has_presenter: bool,
        done: impl FnOnce() + 'static,
    ) -> Option<Rc<Self>> {
        let top_level = TopLevel::get_top_level(Some(owner))?;
        let window = top_level.cast::<Window>();
        let screens = match (&window, top_level.screens()) {
            (Some(_), Some(screens)) => screens.all(),
            _ => Vec::new(),
        };
        // The speaker alone when there is one screen: to practice.
        let has_audience = !has_presenter || screens.len() > 1;
        let this = Rc::new(Self {
            session: Rc::clone(session),
            audience: has_audience.then(SlideShowView::new),
            presenter: has_presenter.then(PresenterView::new),
            windows: RefCell::default(),
            overlay: RefCell::default(),
            subscriptions: RefCell::default(),
            is_swapped: Cell::new(false),
            done: RefCell::new(Some(Box::new(done))),
        });
        if let Some(audience) = &this.audience {
            audience.set_session(Some(session));
        }
        if let Some(presenter) = &this.presenter {
            presenter.set_session(Some(session), has_audience);
        }
        let weak = Rc::downgrade(&this);
        let ended = session.changed(move |change| {
            if change.ended {
                // The one that raised it is still at work.
                let weak = Weak::clone(&weak);
                let close = move || {
                    if let Some(this) = weak.upgrade() {
                        this.close();
                    }
                };
                Dispatcher::ui_thread().post_local(close, DispatcherPriority::INPUT);
            }
        });
        this.subscriptions.borrow_mut().push(ended);

        let contents: Vec<Ref<Control>> = this.contents();
        match window {
            Some(window) => {
                let own = top_level.screens().and_then(|screens| screens.screen_from_visual(&window));
                this.open_windows(&contents, &screens, own.as_deref());
            }
            None => this.open_overlay(&top_level, contents.into_iter().next()?)?,
        }
        session.start(slide);
        this.focus();
        Some(this)
    }

    pub fn session(&self) -> &Rc<ShowSession> {
        &self.session
    }

    #[cfg(test)]
    /// The view for the audience, and the one for the speaker.
    pub fn views(&self) -> (Option<&Ref<SlideShowView>>, Option<&Ref<PresenterView>>) {
        (self.audience.as_ref(), self.presenter.as_ref())
    }

    /// What the one at the computer looks at.
    #[cfg(feature = "macros")]
    pub fn view(&self) -> Option<Ref<Control>> {
        self.contents().into_iter().next()
    }

    /// The speaker first: that is the window with the keys.
    fn contents(&self) -> Vec<Ref<Control>> {
        let presenter = self.presenter.clone().map(|view| view.upcast());
        presenter.into_iter().chain(self.audience.clone().map(|view| view.upcast())).collect()
    }

    fn focus(&self) {
        let view = self.presenter.as_ref().map(|presenter| presenter.view()).or(self.audience.as_ref());
        if let Some(view) = view {
            view.focus();
        }
    }

    fn open_windows(self: &Rc<Self>, contents: &[Ref<Control>], screens: &[Rc<Screen>], own: Option<&Screen>) {
        let is_window = self.session.read(|show| show.settings().kind) == ShowKind::Browsed;
        // The speaker stays where the editor is, and the audience has the other screen. A show
        // without a speaker is where the editor is.
        let is_own = |screen: &&Rc<Screen>| own.is_some_and(|own| std::ptr::eq(&***screen, own));
        let first = screens.iter().find(is_own).or(screens.first());
        let other = screens.iter().find(|screen| !is_own(screen)).or(first);
        for (index, content) in contents.iter().enumerate() {
            let window = Window::new();
            window.set_title(Some("Slide Show".to_owned()));
            window.set_background(Some(Brushes::black()));
            window.set_content(Some(Rc::new(content.clone())));
            let screen = if index == 0 { first } else { other };
            if is_window && contents.len() == 1 {
                let size = self.session.slide_size();
                window.set_width(960.0);
                window.set_height((960.0 * size.height / size.width).round());
                window.set_window_startup_location(WindowStartupLocation::CenterScreen);
            } else {
                if let Some(screen) = screen {
                    window.set_window_startup_location(WindowStartupLocation::Manual);
                    window.set_position(screen.bounds().position());
                }
                window.set_window_state(WindowState::FullScreen);
            }
            let weak = Rc::downgrade(self);
            let closed = window.closing(move |_| {
                if let Some(this) = weak.upgrade().filter(|this| this.done.borrow().is_some()) {
                    this.session.end();
                }
            });
            self.subscriptions.borrow_mut().push(closed);
            window.show();
            self.windows.borrow_mut().push(window);
        }
        if let (Some(presenter), true) = (&self.presenter, contents.len() > 1) {
            let weak = Rc::downgrade(self);
            presenter.set_swap_handler(Some(Rc::new(move || {
                if let Some(this) = weak.upgrade() {
                    this.swap();
                }
            })));
        }
        if let Some(window) = self.windows.borrow().first() {
            window.activate();
        }
    }

    /// Exchanges what the two windows show.
    fn swap(&self) {
        self.is_swapped.set(!self.is_swapped.get());
        let windows = self.windows.borrow();
        let mut contents = self.contents();
        for window in &*windows {
            window.set_content(None);
        }
        if self.is_swapped.get() {
            contents.reverse();
        }
        for (window, content) in windows.iter().zip(contents) {
            window.set_content(Some(Rc::new(content)));
        }
        let keys = windows.get(usize::from(self.is_swapped.get()));
        if let Some(window) = keys {
            window.activate();
        }
        self.focus();
    }

    /// Where an application has one window only, as in a browser, the show is over all of it.
    fn open_overlay(&self, top_level: &TopLevel, content: Ref<Control>) -> Option<()> {
        let layer = OverlayLayer::get_overlay_layer(top_level)?;
        let panel = Panel::new();
        panel.set_z_index(i32::MAX);
        panel.set_background(Some(Brushes::black()));
        panel.children().add(content);
        // The layer gives its children all the space they want, so the panel takes that of the layer.
        let fit = |panel: &Panel, bounds: Rect| {
            panel.set_width(bounds.width);
            panel.set_height(bounds.height);
        };
        fit(&panel, layer.bounds());
        let weak = panel.downgrade();
        let resized = layer.property_changed_for(Visual::bounds_property().as_property().id(), move |change| {
            if let Some(panel) = weak.upgrade() {
                fit(&panel, change.get_old_and_new_value::<Rect>().1);
            }
        });
        self.subscriptions.borrow_mut().push(resized);
        layer.children().add(&panel);
        *self.overlay.borrow_mut() = Some((layer, panel));
        Some(())
    }

    /// Closes the screens of the show.
    fn close(&self) {
        let Some(done) = self.done.take() else { return };
        self.subscriptions.borrow_mut().clear();
        if let Some(audience) = &self.audience {
            audience.set_session(None);
        }
        if let Some(presenter) = &self.presenter {
            presenter.set_session(None, false);
        }
        if let Some((layer, panel)) = self.overlay.take() {
            panel.children().clear();
            layer.children().remove(&panel);
        }
        for window in self.windows.take() {
            window.set_content(None);
            window.close();
        }
        done();
    }
}
