//! The bar at the bottom: where one is in the document, and how it is shown.

use crate::ribbon::short;
use crate::Host;
use ferroribbon::controls::{RibbonButton, RibbonStatusBar, RibbonToggleButton, RibbonZoomControl};
use ferroribbon_core::RibbonItemSize;
use ferroui_base::layout::VerticalAlignment;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::{Ref, Thickness};
use ferroui_controls::primitives::ToggleButton;
use ferroui_controls::{Control, TextBlock};
use ferroui_controls_office::icon_text;
use std::cell::Cell;
use std::rc::Rc;

/// What a text says for the state of an editor.
type Say<H> = fn(&H, &<H as Host>::Status) -> String;

/// A text of the bar. It is a button for one with a command.
pub struct StatusText<H: Host> {
    /// What it says, or nothing.
    pub text: fn(&H, &H::Status) -> String,
    pub command: Option<H::Command>,
}

struct Inner<H: Host> {
    host: Rc<H>,
    bar: Ref<RibbonStatusBar>,
    texts: Vec<(Say<H>, Shown)>,
    buttons: Vec<(H::Command, Ref<Control>)>,
    zoom: Ref<RibbonZoomControl>,
    is_waiting: Cell<bool>,
}

enum Shown {
    Text(Ref<TextBlock>),
    Button(Ref<RibbonButton>),
}

impl Shown {
    fn text(&self) -> String {
        match self {
            Self::Text(text) => text.text(),
            Self::Button(button) => button.label(),
        }
        .unwrap_or_default()
    }

    fn set_text(&self, value: &str) {
        if self.text() == value {
            return;
        }
        match self {
            Self::Text(text) => {
                text.set_text(Some(value));
                text.set_is_visible(!value.is_empty());
            }
            Self::Button(button) => {
                button.set_label(Some(value.to_owned()));
                button.set_is_visible(!value.is_empty());
            }
        }
    }
}

/// The bar at the bottom of an editor.
pub struct StatusBar<H: Host>(Rc<Inner<H>>);

impl<H: Host> Clone for StatusBar<H> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<H: Host> StatusBar<H> {
    /// A bar with texts on the left, and on the right commands and the zoom, whose limits are in
    /// percent. A command that says no label has only its icon.
    pub fn new(
        host: &Rc<H>,
        texts: &[StatusText<H>],
        commands: &[(H::Command, bool)],
        zoom_range: (f64, f64),
    ) -> Self {
        let bar = RibbonStatusBar::new();
        let mut shown = Vec::new();
        for text in texts {
            let control = match text.command {
                None => {
                    let text = TextBlock::new();
                    text.set_vertical_alignment(VerticalAlignment::Center);
                    text.set_margin(Thickness::new(10.0, 0.0, 10.0, 0.0));
                    Shown::Text(text)
                }
                Some(command) => {
                    let button = RibbonButton::new();
                    let about = host.about(command);
                    button.set_size(RibbonItemSize::Medium);
                    button.set_screen_tip(Some(Rc::new(short(&about.label))));
                    let host = Rc::clone(host);
                    button.click(move |_, _| host.run(command));
                    Shown::Button(button)
                }
            };
            bar.items().add(Some(match &control {
                Shown::Text(text) => text.clone().upcast::<Control>(),
                Shown::Button(button) => button.clone().upcast(),
            }));
            shown.push((text.text, control));
        }
        let mut buttons = Vec::new();
        for (command, has_label) in commands {
            let button = button(host, *command, *has_label);
            bar.end_items().add(Some(button.clone()));
            buttons.push((*command, button));
        }
        let zoom = RibbonZoomControl::new();
        zoom.set_minimum(zoom_range.0);
        zoom.set_maximum(zoom_range.1);
        let weak = Rc::downgrade(host);
        zoom.value_changed(move |_, percent| {
            let Some(host) = weak.upgrade() else { return };
            let now = host.status().map_or(0.0, |status| host.zoom(&status));
            if (now * 100.0 - percent).abs() > 0.5 {
                host.set_zoom(percent / 100.0);
            }
        });
        let weak = Rc::downgrade(host);
        zoom.zoom_dialog_requested(move |_| {
            if let Some(host) = weak.upgrade() {
                host.fit_zoom();
            }
        });
        bar.end_items().add(Some(zoom.clone().upcast()));
        let this = Self(Rc::new(Inner {
            host: Rc::clone(host),
            bar,
            texts: shown,
            buttons,
            zoom,
            is_waiting: Cell::new(false),
        }));
        let weak = Rc::downgrade(&this.0);
        let refresh: Rc<dyn Fn()> = Rc::new(move || {
            if let Some(inner) = weak.upgrade() {
                inner.refresh_later();
            }
        });
        host.when_changed(Rc::clone(&refresh));
        host.when_moved(refresh);
        this.0.refresh();
        this
    }

    pub fn control(&self) -> Ref<Control> {
        self.0.bar.clone().upcast()
    }

    /// What the texts say, from the left.
    pub fn texts(&self) -> Vec<String> {
        self.0.texts.iter().map(|(_, shown)| shown.text()).collect()
    }
}

fn button<H: Host>(host: &Rc<H>, command: H::Command, has_label: bool) -> Ref<Control> {
    let about = host.about(command);
    let (label, icon) = (short(&about.label), icon_text(about.icon));
    macro_rules! describe {
        ($button:expr) => {{
            let button = $button;
            button.set_screen_tip(Some(Rc::new(label.clone())));
            button.set_label(Some(label));
            button.set_icon(icon.map(|icon| Rc::new(icon) as _));
            button.set_size(RibbonItemSize::Small);
            button.set_show_label(has_label);
            button
        }};
    }
    let host = Rc::downgrade(host);
    if about.is_toggle {
        let button = describe!(RibbonToggleButton::new());
        let own = button.downgrade();
        button.click(move |_, _| {
            let Some(host) = host.upgrade() else { return };
            host.run(command);
            // A click changes the button also when the command did nothing.
            if let (Some(button), Some(status)) = (own.upgrade(), host.status()) {
                button.set_is_checked(Some(host.state(&status, command).is_checked));
            }
        });
        return button.upcast();
    }
    let button = describe!(RibbonButton::new());
    button.click(move |_, _| {
        if let Some(host) = host.upgrade() {
            host.run(command);
        }
    });
    button.upcast()
}

impl<H: Host> Inner<H> {
    /// Shows the state once for all that changes in this moment.
    fn refresh_later(self: &Rc<Self>) {
        if self.is_waiting.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        let refresh = move || {
            if let Some(inner) = weak.upgrade() {
                inner.is_waiting.set(false);
                inner.refresh();
            }
        };
        Dispatcher::ui_thread().post_local(refresh, DispatcherPriority::LOADED);
    }

    fn refresh(&self) {
        let Some(status) = self.host.status() else {
            return;
        };
        for (text, shown) in &self.texts {
            shown.set_text(&text(&self.host, &status));
        }
        for (command, button) in &self.buttons {
            let state = self.host.state(&status, *command);
            if button.is_enabled() != state.is_enabled {
                button.set_is_enabled(state.is_enabled);
            }
            let toggle = button.cast::<ToggleButton>();
            if let Some(toggle) = toggle.filter(|toggle| {
                self.host.about(*command).is_toggle && toggle.is_checked() != Some(state.is_checked)
            }) {
                toggle.set_is_checked(Some(state.is_checked));
            }
        }
        let percent = (self.host.zoom(&status) * 100.0).round();
        if (self.zoom.value() - percent).abs() > 0.5 {
            self.zoom.set_numeric_value(percent);
        }
    }
}
