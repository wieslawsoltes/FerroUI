//! Shared layout and native WinUI typography without local control style overrides.

use ferroui_base::media::TextWrapping;
use ferroui_controls::primitives::ToggleButton;
use ferroui_controls::{Border, Button, TextBlock};
use ferroui_view::prelude::*;

/// The shell owns the page title in compact navigation; standalone workspaces
/// and expanded navigation keep the same heading in their page content.
#[derive(Clone, Copy)]
pub(crate) struct ShellPageHeader {
    pub visible: Signal<bool>,
    pub title: Memo<&'static str>,
}

/// A stock toggle used for exclusive selection: selecting it again preserves the current page.
pub(crate) fn selection_button<T: Copy + PartialEq + 'static>(
    selected: Signal<T>,
    option: T,
    on_selected: impl Fn() + 'static,
) -> El<ToggleButton> {
    toggle_button()
        .is_checked(move || Some(selected.get() == option))
        .on(Button::click_event(), move |button, _| {
            // ToggleButton toggles before raising Click. Restore its native checked state
            // directly; notifying an unchanged selection would rebuild its dynamic page.
            button.set_current_value(ToggleButton::is_checked_property(), Some(true));
            if selected.get_untracked() == option {
                return;
            }
            selected.set(option);
            on_selected();
        })
}

pub(crate) fn surface() -> El<Border> {
    border()
}

pub(crate) fn subtle_text() -> El<TextBlock> {
    text_block().text_wrapping(TextWrapping::Wrap)
}

pub(crate) fn page_title(title: &'static str) -> El<TextBlock> {
    let shell = use_context::<ShellPageHeader>();
    text_block()
        .text(title)
        .is_visible(move || {
            shell.is_none_or(|header| !header.visible.get() || header.title.get() != title)
        })
        .dynamic_resource(
            ferroui_base::StyledElement::theme_property(),
            "TitleTextBlockStyle",
        )
}

pub(crate) fn page_header(title: &'static str, description: &'static str) -> Element {
    stack_panel()
        .spacing(6.0)
        .child(page_title(title))
        .child(subtle_text().text(description))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn selecting_current_toggle_keeps_checked_without_notifying_or_rebuilding() {
        let callbacks = Rc::new(Cell::new(0));
        let notifications = Rc::new(Cell::new(0));
        let owner = Owner::new_root();
        let (selected, first, second) = owner.with(|| {
            let selected = signal(0u8);
            let notifications = notifications.clone();
            effect(move || {
                selected.get();
                notifications.set(notifications.get() + 1);
            });
            let make = |option| {
                let callbacks = callbacks.clone();
                selection_button(selected, option, move || callbacks.set(callbacks.get() + 1))
                    .into_element()
                    .mount()
                    .cast::<ToggleButton>()
                    .unwrap()
            };
            (selected, make(0), make(1))
        });

        assert_eq!(first.is_checked(), Some(true));
        assert_eq!(second.is_checked(), Some(false));
        first.on_click();
        assert_eq!(first.is_checked(), Some(true));
        assert_eq!(selected.get_untracked(), 0);
        assert_eq!(callbacks.get(), 0);
        assert_eq!(notifications.get(), 1);

        second.on_click();
        assert_eq!(first.is_checked(), Some(false));
        assert_eq!(second.is_checked(), Some(true));
        assert_eq!(selected.get_untracked(), 1);
        assert_eq!(callbacks.get(), 1);
        assert_eq!(notifications.get(), 2);

        second.on_click();
        assert_eq!(second.is_checked(), Some(true));
        assert_eq!(selected.get_untracked(), 1);
        assert_eq!(callbacks.get(), 1);
        assert_eq!(notifications.get(), 2);
        owner.dispose();
    }
}
